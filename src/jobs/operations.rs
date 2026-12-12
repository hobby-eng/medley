//! Calls the real Core API. Neither this module nor the wire opens a path.

use super::{Outcome, OutputFile, config::password, service::Stop, wire::Request};
use std::fmt::Write as _;
use stego_core::protect;
use stego_core::{
    self as core, Addition, Content, Cover, Fit, Locking, Notice, Password, Random, Reading,
    Settings, StegoError, WorkFactor,
};

const MIB: u64 = 1024 * 1024;
const BASE_WORKER_ROOM: u64 = 32 * MIB;

struct OsRandom;

impl Random for OsRandom {
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), StegoError> {
        getrandom::fill(bytes).map_err(|_| StegoError::Random)
    }
}

pub(super) fn run(
    request: Request<'_>,
    budget: u64,
    frame_bytes: usize,
    stop: &Stop,
) -> Result<Outcome, String> {
    stop.check()?;
    let strict = request.job.strict && (1..=5).contains(&request.job.operation);
    let work = || execute(request, budget.saturating_sub(frame_bytes as u64), stop);
    if strict {
        // The inner result is the operation or its ordinary error. The outer result records
        // whether Core could provide its strict memory guarantees.
        core::strict(|| Ok(work())).map_err(|error| error.to_string())?
    } else {
        work()
    }
}

fn execute(request: Request<'_>, budget: u64, stop: &Stop) -> Result<Outcome, String> {
    let job = &request.job;
    if job.operation == 6 {
        return self_test(core::startup_self_test());
    }
    if job.operation == 7 {
        admit(192 * MIB, budget)?;
        return self_test(core::full_self_test());
    }
    let settings = job.settings()?;
    if request.covers.is_empty() {
        return Err("Add at least one carrier.".into());
    }
    if job.operation == 0 {
        return inspect(&request, &settings, budget, stop);
    }

    let main = (job.operation >= 2).then(|| job.work(false)).transpose()?;
    let second = (job.operation == 4
        || job.operation == 2 && job.use_decoy
        || job.operation == 5 && job.behind)
        .then(|| job.work(true))
        .transpose()?;
    let stretch = main
        .into_iter()
        .chain(second)
        .map(|work| u64::from(work.memory_kib()) * 1024)
        .max()
        .unwrap_or(0);

    // Refuse an impossible stretch before decoding a carrier or constructing password owners.
    admit(stretch.saturating_add(BASE_WORKER_ROOM), budget)?;
    let images = open_photos(&request, &settings, budget, stretch, stop)?;
    let photos = images.covers.iter().collect::<Vec<_>>();

    match job.operation {
        1 => fit(&request, &photos, &settings),
        2 => hide(&request, &photos, &settings, main, second, stop),
        3 | 4 => reveal(&request, &photos, main, second, stop),
        5 => extend(
            &request,
            &photos,
            images.additional.as_ref(),
            &settings,
            main,
            second,
            stop,
        ),
        _ => Err("Unknown operation.".into()),
    }
}

struct Photos {
    covers: Vec<Cover>,
    additional: Option<Cover>,
}

fn open_photos(
    request: &Request<'_>,
    settings: &Settings,
    budget: u64,
    stretch: u64,
    stop: &Stop,
) -> Result<Photos, String> {
    let extra = if request.job.operation == 5 {
        Some(
            request
                .additional
                .ok_or("Choose the replacement or additional photo.")?,
        )
    } else {
        None
    };
    let mut covers = Vec::with_capacity(request.covers.len() + usize::from(extra.is_some()));
    let mut retained = BASE_WORKER_ROOM;
    let mut rest = 0;
    for bytes in request.covers.iter().copied().chain(extra) {
        stop.check()?;
        let estimated = core::memory_estimate(bytes).map_err(|error| error.to_string())?;
        admit(retained.saturating_add(estimated), budget)?;
        let cover = Cover::new(copy_photo(bytes)?).map_err(|error| error.to_string())?;
        let capacity = cover.capacity(settings);
        retained = retained.saturating_add(capacity.photo_bytes);
        rest = rest.max(capacity.memory_bytes.saturating_sub(capacity.photo_bytes));
        covers.push(cover);
    }
    admit(retained.saturating_add(rest.max(stretch)), budget)?;
    let additional = if extra.is_some() { covers.pop() } else { None };
    Ok(Photos { covers, additional })
}

fn copy_photo(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut owned = Vec::new();
    owned
        .try_reserve_exact(bytes.len())
        .map_err(|_| "There is not enough memory to open the photo.")?;
    owned.extend_from_slice(bytes);
    Ok(owned)
}

fn admit(bytes: u64, budget: u64) -> Result<(), String> {
    if bytes <= budget {
        return Ok(());
    }
    Err(format!(
        "This operation needs about {} MiB. About {} MiB are available to the worker. \
         Reduce the memory level, use fewer or smaller photos, or close other applications.",
        bytes.div_ceil(MIB),
        budget / MIB
    ))
}

fn inspect(
    request: &Request<'_>,
    settings: &Settings,
    budget: u64,
    stop: &Stop,
) -> Result<Outcome, String> {
    let mut report = String::new();
    for (index, bytes) in request.covers.iter().enumerate() {
        stop.check()?;
        if let Ok(estimated) = core::memory_estimate(bytes) {
            admit(estimated.saturating_add(BASE_WORKER_ROOM), budget)?;
        }
        let file = core::inspect(bytes);
        let _ = writeln!(
            report,
            "Photo {} · {} · {} bytes",
            index + 1,
            file.format.name(),
            file.file_bytes
        );
        if let Some(photo) = file.photo {
            let _ = writeln!(
                report,
                "  {} × {} px · {} · {} · {} scans",
                photo.width,
                photo.height,
                file.coding.name(),
                photo.subsampling,
                photo.scans
            );
            if let Some(quality) = photo.quality {
                let _ = writeln!(report, "  Estimated quality {quality}");
            }
        }
        match file.usable {
            Err(error) => {
                let _ = writeln!(report, "  Unavailable with the default settings: {error}");
            }
            Ok(()) => {
                let cover = Cover::new(copy_photo(bytes)?).map_err(|error| error.to_string())?;
                let capacity = cover.capacity(settings);
                let _ = writeln!(
                    report,
                    "  Recommended room {} bytes · maximum {} bytes · {} sites",
                    capacity.recommended_bytes, capacity.max_bytes, capacity.sites
                );
                if let Some(hidden) = capacity.hidden_bytes {
                    let _ = writeln!(report, "  Estimated hidden room {hidden} bytes");
                }
                for notice in cover.notices(settings) {
                    let _ = writeln!(report, "  {}", notice_text(notice));
                }
            }
        }
        let _ = writeln!(
            report,
            "  {} JPEG segments{} · {} trailing bytes",
            file.segments.len(),
            if file.truncated { " or more" } else { "" },
            file.trailing_bytes
        );
        let cap = if request.covers.len() == 1 {
            file.segments.len()
        } else {
            24
        };
        for segment in file.segments.iter().take(cap) {
            let _ = writeln!(
                report,
                "    {} · offset {} · {} bytes",
                segment.name, segment.offset, segment.bytes
            );
        }
        if file.segments.len() > cap {
            let _ = writeln!(
                report,
                "  Inspect one photo to list every recorded segment."
            );
        }
    }
    Ok(Outcome::report(report))
}

fn contents(request: &Request<'_>) -> Result<(Content, Option<Content>), String> {
    let main = content(
        request.job.payload_kind,
        request.payload,
        request.payload_name,
    )?;
    let decoy = request
        .job
        .use_decoy
        .then(|| {
            content(
                request.job.decoy_kind,
                request.decoy_payload,
                request.decoy_name,
            )
        })
        .transpose()?;
    Ok((main, decoy))
}

fn content(kind: u8, bytes: &[u8], file_name: &[u8]) -> Result<Content, String> {
    match kind {
        // A mnemonic is exact text in the present Core format.
        0 | 2 => {
            let text = std::str::from_utf8(bytes).map_err(|_| "The text must be valid UTF-8.")?;
            Content::text(text).map_err(|error| error.to_string())
        }
        1 => {
            let name = if file_name.is_empty() {
                "payload.bin"
            } else {
                std::str::from_utf8(file_name).map_err(|_| "The file name must be UTF-8.")?
            };
            Content::file_from(name, bytes).map_err(|error| error.to_string())
        }
        _ => Err("Unknown payload kind.".into()),
    }
}

fn fit(request: &Request<'_>, photos: &[&Cover], settings: &Settings) -> Result<Outcome, String> {
    let (main, decoy) = contents(request)?;
    let estimate =
        core::fit(photos, settings, &main, decoy.as_ref()).map_err(|error| error.to_string())?;
    Ok(Outcome::report(fit_report(&estimate)))
}

fn fit_report(result: &Fit) -> String {
    let mut report = String::new();
    for (kind, room) in [
        Some(("Main", result.secret)),
        result.decoy.map(|room| ("Decoy", room)),
    ]
    .into_iter()
    .flatten()
    {
        let _ = writeln!(
            report,
            "{kind}: {} needed · {} recommended · {} maximum bytes",
            room.needed, room.recommended, room.maximum
        );
        if let Some(index) = room.limiting {
            let _ = writeln!(
                report,
                "  Photo {} first reaches the recommended limit.",
                index + 1
            );
        }
        let result = if room.fits() {
            "Fits at the selected rate."
        } else if room.possible() {
            "Within the maximum, above the recommended rate."
        } else {
            "Too large for this selection."
        };
        let _ = writeln!(report, "  {result}");
    }
    let _ = writeln!(report, "Photos the set can lose: {}", result.may_lose);
    report
}

fn work_password(bytes: &[u8], work: Option<WorkFactor>) -> Result<Password, String> {
    password(
        bytes,
        work.ok_or("A password's memory settings are missing.")?,
    )
}

fn hide(
    request: &Request<'_>,
    photos: &[&Cover],
    settings: &Settings,
    main: Option<WorkFactor>,
    second: Option<WorkFactor>,
    stop: &Stop,
) -> Result<Outcome, String> {
    let (payload, decoy_payload) = contents(request)?;
    let main = work_password(request.password, main)?;
    let decoy = second
        .map(|work| password(request.decoy_password, work))
        .transpose()?;
    let secret = core::Secret {
        content: &payload,
        password: &main,
    };
    let decoy = decoy_payload
        .as_ref()
        .zip(decoy.as_ref())
        .map(|(content, password)| core::Secret { content, password });
    let hidden = core::hide_monitored(photos, settings, secret, decoy, &mut OsRandom, stop)
        .map_err(|error| error.to_string())?;
    let data = hidden.report();
    let mut report = format!(
        "Read-back verified {} photo(s). Main payload: {} bytes.\n",
        data.files.len(),
        data.secret_bytes
    );
    if let Some((bytes, _)) = data.decoy {
        let _ = writeln!(report, "Decoy payload: {bytes} bytes.");
    }
    for (index, file) in data.files.iter().enumerate() {
        let _ = writeln!(
            report,
            "Photo {} · {} coefficient changes · {} chroma changes",
            index + 1,
            file.changes,
            file.chroma_changes
        );
        for notice in &file.notices {
            let _ = writeln!(report, "  {}", notice_text(*notice));
        }
    }
    locking(&mut report, data.locking);
    let files = hidden
        .files()
        .iter()
        .enumerate()
        .map(|(index, bytes)| output_file(format!("photo-{:03}.jpg", index + 1), bytes))
        .collect::<Result<_, _>>()?;
    Ok(Outcome { report, files })
}

fn reveal(
    request: &Request<'_>,
    photos: &[&Cover],
    main: Option<WorkFactor>,
    second: Option<WorkFactor>,
    stop: &Stop,
) -> Result<Outcome, String> {
    let main = work_password(request.password, main)?;
    let reading = if let Some(work) = second {
        let outer = password(request.decoy_password, work)?;
        core::reveal_behind_monitored(photos, &outer, &main, stop)
    } else {
        core::reveal_monitored(photos, &main, stop)
    }
    .map_err(|error| error.to_string())?;

    let mut report = match reading {
        Reading::Complete(result) => {
            let data = result.report();
            let mut report = format!(
                "Recovered {} bytes from {} photo(s). Other sets found: {}.\n",
                data.content_bytes,
                data.files.len(),
                data.other_sets
            );
            locking(&mut report, data.locking);
            let content = result.content();
            let name = match content.kind() {
                core::Kind::Text => "message.txt".to_owned(),
                core::Kind::File => content.name().to_owned(),
            };
            let files = vec![output_file(name, content.bytes())?];
            return Ok(Outcome { report, files });
        }
        Reading::Nothing => {
            "No record opened. Check the photo set, password, PIM and memory level.".into()
        }
        Reading::Incomplete { found, needed } => {
            format!("Opened {found} of {needed} required parts. Add more photos from the same set.")
        }
        Reading::Conflict { photos } => {
            let names = photos
                .iter()
                .map(|index| (index + 1).to_string())
                .collect::<Vec<_>>();
            if names.is_empty() {
                "The opened parts conflict. Try a clean set of photos.".into()
            } else {
                format!(
                    "Parts conflict at photos {}. Check the selection.",
                    names.join(", ")
                )
            }
        }
        Reading::Unsupported => "A record opened in a form this Core version cannot read.".into(),
    };
    report.push('\n');
    Ok(Outcome::report(report))
}

fn extend(
    request: &Request<'_>,
    photos: &[&Cover],
    additional: Option<&Cover>,
    settings: &Settings,
    main: Option<WorkFactor>,
    second: Option<WorkFactor>,
    stop: &Stop,
) -> Result<Outcome, String> {
    let main = work_password(request.password, main)?;
    let outer = second
        .map(|work| password(request.decoy_password, work))
        .transpose()?;
    let addition = Addition {
        photos,
        photo: additional.ok_or("Choose an additional photo.")?,
        password: outer.as_ref().unwrap_or(&main),
        behind: outer.as_ref().map(|_| &main),
        place: request.job.place()?,
    };
    let extended = core::extend_monitored(&addition, settings, &mut OsRandom, stop)
        .map_err(|error| error.to_string())?;
    let data = extended.report();
    let mut report = format!(
        "Read-back verified photo {} · {} parts required · {} distinct parts at hand.\n",
        data.set.number, data.set.needed, data.set.numbers
    );
    if let Some(behind) = data.behind {
        let _ = writeln!(
            report,
            "Inner set: part {} · {} parts required.",
            behind.number, behind.needed
        );
    }
    for notice in &data.file.notices {
        let _ = writeln!(report, "{}", notice_text(*notice));
    }
    let files = vec![output_file(
        format!("photo-{:03}.jpg", data.set.number),
        extended.file(),
    )?];
    Ok(Outcome { report, files })
}

fn output_file(name: String, bytes: &[u8]) -> Result<OutputFile, String> {
    let mut protected = crate::security::buffer(bytes.len())?;
    protected.push(bytes).map_err(|error| error.to_string())?;
    Ok(OutputFile {
        name,
        bytes: protected,
    })
}

fn self_test(test: core::SelfTest) -> Result<Outcome, String> {
    let mut report = String::new();
    for check in test.checks() {
        let _ = writeln!(
            report,
            "{} · {}",
            if check.passed { "Pass" } else { "Fail" },
            check.name
        );
    }
    if test.passed() {
        Ok(Outcome::report(report))
    } else {
        Err(report)
    }
}

fn locking(report: &mut String, status: Locking) {
    let host_frames = protect::unlocked_counts();
    let _ = writeln!(
        report,
        "Core memory checks: secrets locked {} · KDF workspace locked {} · core dumps disabled {}.",
        yes_no(status.secrets),
        yes_no(status.stretch),
        yes_no(status.no_core_dumps)
    );
    if host_frames.buffers != 0 {
        let _ = writeln!(
            report,
            "The worker has used protected buffers beyond its locking budget."
        );
    }
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn notice_text(notice: Notice) -> &'static str {
    match notice {
        Notice::KeepOriginalPrivate => "Keep the original photo private.",
        Notice::KeepNeighboursPrivate => "Keep neighbouring shots from this camera private.",
        Notice::SameLength => "The JPEG keeps its exact length.",
        Notice::NewLength => "The JPEG length and its corresponding offsets change.",
        Notice::RestartPlaces => "The restart positions are regenerated.",
        Notice::StaleRestartPlaces => "The source's stale restart positions are kept.",
        Notice::KeptAsFound => "The source has data whose meaning Core could not verify.",
        Notice::SuspectRecord => {
            "The source has a camera record that could authenticate its image."
        }
        _ => "Core reports an additional JPEG notice.",
    }
}
