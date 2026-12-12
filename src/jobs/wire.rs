//! Framing for the StegoCode host and its isolated worker. Sensitive fields stay in SPC buffers.

use super::{Inputs, Job, Outcome, OutputFile};
use std::fmt;
use stego_core::protect::Secret;
use stego_core::{
    CARRIERS_MAX, CostModel, FILE_NAME_MAX, Length, Mode, PASSWORD_MAX, SiteRule, WorkFactor,
};

const REQUEST_HEADER: &[u8; 4] = b"SCJ1";
const RESPONSE_HEADER: &[u8; 4] = b"SCR1";
const REPLY_OK: u8 = 0;
const REPLY_ERROR: u8 = 1;
const LAST_OPERATION: u8 = 7;
const LAST_PAYLOAD_KIND: u8 = 2;
const OPTION_LIMIT: usize = 32;
const TUNING_LIMIT: usize = 4096;
const REPORT_LIMIT: usize = 1 << 20;
// The core admits this many UTF-8 bytes before computing the normalized password length.
const PASSWORD_LIMIT: usize = PASSWORD_MAX * 4;
// Keep room for the protection library's page rounding and guard pages on 32-bit systems.
const PAGE_MARGIN: usize = 256 << 10;

#[derive(Debug)]
enum WireError {
    Allocation,
    ExtraBytes,
    InvalidFlag,
    InvalidOption,
    InvalidText,
    TooLarge,
    TooManyFiles,
    Truncated,
    UnknownFrame,
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Allocation => "Could not allocate the worker frame",
            Self::ExtraBytes => "The worker frame has trailing bytes",
            Self::InvalidFlag => "The worker frame has an invalid flag",
            Self::InvalidOption => "The worker frame has an invalid job option",
            Self::InvalidText => "The worker frame has invalid UTF-8 metadata",
            Self::TooLarge => "The worker frame exceeds its size limit",
            Self::TooManyFiles => "The worker frame contains too many files",
            Self::Truncated => "The worker frame is truncated",
            Self::UnknownFrame => "The worker frame has an unknown header or status",
        })
    }
}

impl std::error::Error for WireError {}

/// Borrowed record data and JPEGs from an incoming SPC frame.
pub(super) struct Request<'a> {
    pub(super) job: Job,
    pub(super) budget_mib: u32,
    pub(super) covers: Vec<&'a [u8]>,
    pub(super) additional: Option<&'a [u8]>,
    pub(super) password: &'a [u8],
    pub(super) payload: &'a [u8],
    pub(super) decoy_password: &'a [u8],
    pub(super) decoy_payload: &'a [u8],
    pub(super) payload_name: &'a [u8],
    pub(super) decoy_name: &'a [u8],
}

pub(super) fn pack_request(
    job: &Job,
    inputs: &Inputs,
    limit: usize,
    budget_mib: u32,
) -> Result<Secret, String> {
    encode(limit, |writer| {
        writer.bytes(REQUEST_HEADER)?;
        write_job(writer, job)?;
        writer.bytes(&budget_mib.to_le_bytes())?;
        writer.count(inputs.covers.len())?;
        for cover in &inputs.covers {
            writer.blob(cover, limit)?;
        }
        writer.flag(inputs.additional.is_some())?;
        if let Some(additional) = &inputs.additional {
            writer.blob(additional, limit)?;
        }
        writer.blob(inputs.password.as_bytes(), PASSWORD_LIMIT)?;
        writer.blob(inputs.payload.as_bytes(), limit)?;
        writer.blob(inputs.decoy_password.as_bytes(), PASSWORD_LIMIT)?;
        writer.blob(inputs.decoy_payload.as_bytes(), limit)?;
        writer.blob(inputs.payload_name.as_bytes(), FILE_NAME_MAX)?;
        writer.blob(inputs.decoy_name.as_bytes(), FILE_NAME_MAX)
    })
    .map_err(|error| error.to_string())
}

pub(super) fn unpack_request(bytes: &[u8]) -> Result<Request<'_>, String> {
    read_request(bytes).map_err(|error| error.to_string())
}

fn read_request(bytes: &[u8]) -> Result<Request<'_>, WireError> {
    let mut reader = Reader::new(bytes, REQUEST_HEADER)?;
    let job = read_job(&mut reader)?;
    let budget_mib = u32::try_from(reader.number()?).map_err(|_| WireError::InvalidOption)?;
    let count = reader.count()?;
    let mut covers = Vec::new();
    covers
        .try_reserve_exact(count)
        .map_err(|_| WireError::Allocation)?;
    for _ in 0..count {
        covers.push(reader.blob(bytes.len())?);
    }
    let additional = if reader.flag()? {
        Some(reader.blob(bytes.len())?)
    } else {
        None
    };
    let request = Request {
        job,
        budget_mib,
        covers,
        additional,
        password: reader.blob(PASSWORD_LIMIT)?,
        payload: reader.blob(bytes.len())?,
        decoy_password: reader.blob(PASSWORD_LIMIT)?,
        decoy_payload: reader.blob(bytes.len())?,
        payload_name: reader.blob(FILE_NAME_MAX)?,
        decoy_name: reader.blob(FILE_NAME_MAX)?,
    };
    reader.finish()?;
    Ok(request)
}

pub(super) fn pack_response(
    result: Result<Outcome, String>,
    limit: usize,
) -> Result<Secret, String> {
    encode(limit, |writer| {
        writer.bytes(RESPONSE_HEADER)?;
        match &result {
            Ok(outcome) => {
                writer.byte(REPLY_OK)?;
                writer.blob(outcome.report.as_bytes(), REPORT_LIMIT)?;
                writer.count(outcome.files.len())?;
                for file in &outcome.files {
                    writer.blob(file.name.as_bytes(), FILE_NAME_MAX)?;
                    writer.blob(file.bytes.as_bytes(), limit)?;
                }
                Ok(())
            }
            Err(message) => {
                writer.byte(REPLY_ERROR)?;
                writer.blob(message.as_bytes(), REPORT_LIMIT)
            }
        }
    })
    .map_err(|error| error.to_string())
}

pub(super) fn unpack_response(bytes: &[u8]) -> Result<Result<Outcome, String>, String> {
    read_response(bytes).map_err(|error| error.to_string())
}

fn read_response(bytes: &[u8]) -> Result<Result<Outcome, String>, WireError> {
    let mut reader = Reader::new(bytes, RESPONSE_HEADER)?;
    match reader.byte()? {
        REPLY_OK => {
            let report = reader.text(REPORT_LIMIT)?;
            let count = reader.count()?;
            let mut files = Vec::new();
            files
                .try_reserve_exact(count)
                .map_err(|_| WireError::Allocation)?;
            for _ in 0..count {
                let name = reader.text(FILE_NAME_MAX)?;
                let data = reader.blob(bytes.len())?;
                let mut secret = allocate(data.len())?;
                secret.push(data).map_err(|_| WireError::Allocation)?;
                files.push(OutputFile {
                    name,
                    bytes: secret,
                });
            }
            reader.finish()?;
            Ok(Ok(Outcome { report, files }))
        }
        REPLY_ERROR => {
            let message = reader.text(REPORT_LIMIT)?;
            reader.finish()?;
            Ok(Err(message))
        }
        _ => Err(WireError::UnknownFrame),
    }
}

fn write_job(writer: &mut Writer<'_>, job: &Job) -> Result<(), WireError> {
    validate_job(job)?;
    writer.byte(job.operation)?;
    for option in [job.mode, job.cost, job.site, job.length, job.container] {
        writer.number(option)?;
    }
    for option in [
        &job.rate,
        &job.threshold,
        &job.workers,
        &job.place,
        &job.pim,
        &job.decoy_pim,
    ] {
        writer.blob(option.as_bytes(), OPTION_LIMIT)?;
    }
    writer.blob(job.tuning.as_bytes(), TUNING_LIMIT)?;
    writer.byte(job.memory)?;
    writer.byte(job.decoy_memory)?;
    writer.flag(job.strict)?;
    writer.flag(job.use_decoy)?;
    writer.flag(job.behind)?;
    writer.byte(job.payload_kind)?;
    writer.byte(job.decoy_kind)
}

fn read_job(reader: &mut Reader<'_>) -> Result<Job, WireError> {
    let job = Job {
        operation: reader.byte()?,
        mode: reader.number()?,
        cost: reader.number()?,
        site: reader.number()?,
        length: reader.number()?,
        container: reader.number()?,
        rate: reader.text(OPTION_LIMIT)?,
        threshold: reader.text(OPTION_LIMIT)?,
        workers: reader.text(OPTION_LIMIT)?,
        place: reader.text(OPTION_LIMIT)?,
        pim: reader.text(OPTION_LIMIT)?,
        decoy_pim: reader.text(OPTION_LIMIT)?,
        tuning: reader.text(TUNING_LIMIT)?,
        memory: reader.byte()?,
        decoy_memory: reader.byte()?,
        strict: reader.flag()?,
        use_decoy: reader.flag()?,
        behind: reader.flag()?,
        payload_kind: reader.byte()?,
        decoy_kind: reader.byte()?,
    };
    validate_job(&job)?;
    Ok(job)
}

fn validate_job(job: &Job) -> Result<(), WireError> {
    if job.operation > LAST_OPERATION
        || job.mode >= Mode::ALL.len()
        || job.cost >= CostModel::ALL.len()
        || job.site >= SiteRule::ALL.len()
        || job.length >= Length::ALL.len()
        || u32::from(job.memory) > WorkFactor::MAX_MEMORY_LEVEL
        || u32::from(job.decoy_memory) > WorkFactor::MAX_MEMORY_LEVEL
        || job.payload_kind > LAST_PAYLOAD_KIND
        || job.decoy_kind > LAST_PAYLOAD_KIND
    {
        return Err(WireError::InvalidOption);
    }
    Ok(())
}

fn allocate(length: usize) -> Result<Secret, WireError> {
    crate::security::buffer(length).map_err(|_| WireError::Allocation)
}

fn frame_limit(limit: usize) -> usize {
    // The transport writes the frame length in four bytes.
    limit
        .min(usize::try_from(u32::MAX).unwrap_or(usize::MAX))
        .min(isize::MAX.unsigned_abs() - PAGE_MARGIN)
}

fn encode(
    limit: usize,
    write: impl Fn(&mut Writer<'_>) -> Result<(), WireError>,
) -> Result<Secret, WireError> {
    // Measure the exact output with the same encoder before allocating protected pages.
    let mut counter = Writer {
        remaining: frame_limit(limit),
        buffer: None,
    };
    write(&mut counter)?;
    let length = frame_limit(limit) - counter.remaining;
    let mut frame = allocate(length)?;
    write(&mut Writer {
        remaining: length,
        buffer: Some(&mut frame),
    })?;
    Ok(frame)
}

struct Writer<'a> {
    remaining: usize,
    buffer: Option<&'a mut Secret>,
}

impl Writer<'_> {
    fn bytes(&mut self, value: &[u8]) -> Result<(), WireError> {
        self.remaining = self
            .remaining
            .checked_sub(value.len())
            .ok_or(WireError::TooLarge)?;
        if let Some(buffer) = &mut self.buffer {
            buffer.push(value).map_err(|_| WireError::TooLarge)?;
        }
        Ok(())
    }

    fn byte(&mut self, value: u8) -> Result<(), WireError> {
        self.bytes(&[value])
    }

    fn flag(&mut self, value: bool) -> Result<(), WireError> {
        self.byte(u8::from(value))
    }

    fn number(&mut self, value: usize) -> Result<(), WireError> {
        let word = u32::try_from(value).map_err(|_| WireError::TooLarge)?;
        self.bytes(&word.to_le_bytes())
    }

    fn count(&mut self, value: usize) -> Result<(), WireError> {
        validate_count(value)?;
        self.number(value)
    }

    fn blob(&mut self, value: &[u8], most: usize) -> Result<(), WireError> {
        if value.len() > most {
            return Err(WireError::TooLarge);
        }
        self.number(value.len())?;
        self.bytes(value)
    }
}

struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8], header: &[u8]) -> Result<Self, WireError> {
        if bytes.len() > frame_limit(usize::MAX) {
            return Err(WireError::TooLarge);
        }
        let rest = bytes.strip_prefix(header).ok_or(WireError::UnknownFrame)?;
        Ok(Self { rest })
    }

    fn finish(self) -> Result<(), WireError> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(WireError::ExtraBytes)
        }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], WireError> {
        let (prefix, rest) = self
            .rest
            .split_at_checked(length)
            .ok_or(WireError::Truncated)?;
        self.rest = rest;
        Ok(prefix)
    }

    fn byte(&mut self) -> Result<u8, WireError> {
        let (&value, rest) = self.rest.split_first().ok_or(WireError::Truncated)?;
        self.rest = rest;
        Ok(value)
    }

    fn flag(&mut self) -> Result<bool, WireError> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(WireError::InvalidFlag),
        }
    }

    fn number(&mut self) -> Result<usize, WireError> {
        let bytes = self
            .take(size_of::<u32>())?
            .try_into()
            .map_err(|_| WireError::Truncated)?;
        usize::try_from(u32::from_le_bytes(bytes)).map_err(|_| WireError::TooLarge)
    }

    fn count(&mut self) -> Result<usize, WireError> {
        let count = self.number()?;
        validate_count(count)?;
        Ok(count)
    }

    fn blob(&mut self, most: usize) -> Result<&'a [u8], WireError> {
        let length = self.number()?;
        if length > most {
            return Err(WireError::TooLarge);
        }
        self.take(length)
    }

    fn text(&mut self, most: usize) -> Result<String, WireError> {
        let value = std::str::from_utf8(self.blob(most)?).map_err(|_| WireError::InvalidText)?;
        let mut text = String::new();
        text.try_reserve_exact(value.len())
            .map_err(|_| WireError::Allocation)?;
        text.push_str(value);
        Ok(text)
    }
}

fn validate_count(count: usize) -> Result<(), WireError> {
    if count <= CARRIERS_MAX {
        Ok(())
    } else {
        Err(WireError::TooManyFiles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(value: &[u8]) -> Secret {
        let mut secret = allocate(value.len()).unwrap();
        secret.push(value).unwrap();
        secret
    }

    fn inputs() -> Inputs {
        Inputs {
            covers: vec![b"first synthetic carrier".to_vec()],
            additional: Some(b"second synthetic carrier".to_vec()),
            password: secret(b"public test password"),
            payload: secret(b"public test message"),
            decoy_password: secret(b"public test decoy password"),
            decoy_payload: secret(b"public test decoy message"),
            payload_name: secret(b"public-payload.txt"),
            decoy_name: secret(b"public-decoy.txt"),
        }
    }

    #[test]
    fn request_round_trips_job_options_and_borrows_protected_data() {
        let inputs = inputs();
        let job = Job {
            operation: 2,
            memory: 7,
            decoy_memory: WorkFactor::MAX_MEMORY_LEVEL.try_into().unwrap(),
            pim: "8".into(),
            decoy_pim: "99".into(),
            strict: true,
            ..Job::default()
        };
        let frame = pack_request(&job, &inputs, 4096, 512).unwrap();
        let request = unpack_request(frame.as_bytes()).unwrap();
        assert_eq!(request.job.operation, 2);
        assert_eq!(request.budget_mib, 512);
        assert_eq!(request.job.memory, 7);
        assert_eq!(request.job.decoy_memory, job.decoy_memory);
        assert_eq!(request.job.pim, "8");
        assert_eq!(request.job.decoy_pim, "99");
        assert!(request.job.strict);
        assert_eq!(request.covers, [inputs.covers[0].as_slice()]);
        assert_eq!(request.additional, inputs.additional.as_deref());
        assert_eq!(request.password, inputs.password.as_bytes());
        assert_eq!(request.decoy_password, inputs.decoy_password.as_bytes());
        assert_eq!(request.payload, inputs.payload.as_bytes());
        assert_eq!(request.decoy_payload, inputs.decoy_payload.as_bytes());
        assert_eq!(request.payload_name, inputs.payload_name.as_bytes());
        assert_eq!(request.decoy_name, inputs.decoy_name.as_bytes());
    }

    #[test]
    fn rejects_over_limit_frames_and_invalid_request_layouts() {
        let inputs = inputs();
        let job = Job::default();
        let frame = pack_request(&job, &inputs, 4096, 512).unwrap();
        let length = frame.as_bytes().len();
        assert!(pack_request(&job, &inputs, length, 512).is_ok());
        assert!(pack_request(&job, &inputs, length - 1, 512).is_err());
        assert!(unpack_request(&frame.as_bytes()[..length - 1]).is_err());

        let mut extra = allocate(length + 1).unwrap();
        extra.push(frame.as_bytes()).unwrap();
        extra.push(&[0]).unwrap();
        assert!(unpack_request(extra.as_bytes()).is_err());

        let mut code = frame;
        code.as_mut_bytes()[REQUEST_HEADER.len()] = LAST_OPERATION + 1;
        assert!(unpack_request(code.as_bytes()).is_err());
        assert!(Reader::new(&[2], b"").unwrap().flag().is_err());
    }

    #[test]
    fn replies_preserve_protected_output_bytes_and_failures() {
        let frame = pack_response(
            Ok(Outcome {
                report: "Recovered output".into(),
                files: vec![OutputFile {
                    name: "public.bin".into(),
                    bytes: secret(b"\x00public\xff"),
                }],
            }),
            4096,
        )
        .unwrap();
        let response = unpack_response(frame.as_bytes()).unwrap().unwrap();
        assert_eq!(response.report, "Recovered output");
        assert_eq!(response.files[0].name, "public.bin");
        assert_eq!(response.files[0].bytes.as_bytes(), b"\x00public\xff");

        let refused = pack_response(Err("Public test refusal".into()), 4096).unwrap();
        assert_eq!(
            unpack_response(refused.as_bytes())
                .unwrap()
                .err()
                .as_deref(),
            Some("Public test refusal")
        );
    }
}
