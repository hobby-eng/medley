//! End-to-end checks using synthetic JPEGs and public byte fixtures only.
#![allow(
    dead_code,
    reason = "the check reuses the production broker and worker modules"
)]
#[path = "../../stegocode/src/files.rs"]
mod files;
#[path = "../../stegocode/src/jobs.rs"]
mod jobs;
#[path = "../../stegocode/src/security.rs"]
mod security;
use jobs::{Inputs, Job, Session};
use secret_protection_core::Secret;
use std::path::Path;
use stego_core::{Length, Mode, SiteRule};

#[global_allocator]
static ALLOCATOR: secret_protection_core::ZeroingAllocator =
    secret_protection_core::ZeroingAllocator;

fn held(bytes: &[u8]) -> Result<Secret, String> {
    let mut value = Secret::locked(bytes.len()).map_err(|e| e.to_string())?;
    value.push(bytes).map_err(|e| e.to_string())?;
    Ok(value)
}
fn index<T: PartialEq>(all: &[T], value: T) -> Result<usize, String> {
    all.iter()
        .position(|v| *v == value)
        .ok_or("Missing Core option".into())
}
fn config(mode: Mode, operation: u8) -> Result<Job, String> {
    Ok(Job {
        operation,
        strict: true,
        mode: index(&Mode::ALL, mode)?,
        site: index(&SiteRule::ALL, SiteRule::Grow1)?,
        length: index(&Length::ALL, Length::WhenNeeded)?,
        rate: "0.050".into(),
        use_decoy: mode != Mode::Standard,
        payload_kind: 1,
        decoy_kind: 1,
        ..Job::default()
    })
}
fn jpeg(seed: u32) -> Result<Vec<u8>, String> {
    let mut state = seed;
    let image = image::RgbImage::from_fn(1024, 1024, |_, _| {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let b = state.to_le_bytes();
        image::Rgb([b[0], b[1], b[2]])
    });
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95)
        .encode_image(&image)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}
fn check_mode(dir: &Path, mode: Mode) -> Result<(), String> {
    let main = (0..32_u8).collect::<Vec<_>>();
    let decoy = vec![b'a'; 2048];
    let mut inputs = Inputs::empty()?;
    inputs.password = held(b"public-main-fixture-123")?;
    inputs.decoy_password = held(b"public-outer-fixture-456")?;
    let sources = files::Sources {
        covers: vec![dir.join("cover.jpg")],
        payload: Some(dir.join("fixture.bin")),
        decoy: Some(dir.join("decoy.bin")),
        ..Default::default()
    };
    inputs = files::load(&sources, inputs, 2, mode != Mode::Standard, || Ok(()))?;
    let written = Session::start()?.execute(config(mode, 2)?, inputs)?;
    let covers: Vec<Vec<u8>> = written
        .files
        .iter()
        .map(|f| f.bytes.as_bytes().to_vec())
        .collect();
    let mut read = Inputs::empty()?;
    read.covers = covers.clone();
    read.password = held(b"public-main-fixture-123")?;
    read.decoy_password = held(b"public-outer-fixture-456")?;
    let operation = if mode == Mode::Nested { 4 } else { 3 };
    let recovered = Session::start()?.execute(config(mode, operation)?, read)?;
    if recovered.files.len() != 1 || recovered.files[0].bytes.as_bytes() != main {
        return Err(format!("{mode:?}: main payload differs"));
    }
    if mode != Mode::Standard {
        let mut read = Inputs::empty()?;
        read.covers = covers;
        read.password = held(b"public-outer-fixture-456")?;
        let recovered = Session::start()?.execute(config(mode, 3)?, read)?;
        if recovered.files.len() != 1 || recovered.files[0].bytes.as_bytes() != decoy {
            return Err(format!("{mode:?}: decoy differs"));
        }
    }
    let output = dir.join(mode.name());
    files::save(2, &output, &written.files)?;
    if files::save(2, &output, &written.files).is_ok() {
        return Err("Existing output was overwritten".into());
    }
    println!("{mode:?}: file input, hide, read-back and recovery passed");
    Ok(())
}
fn check_threshold() -> Result<(), String> {
    let mut input = Inputs::empty()?;
    input.covers = [11, 12, 13]
        .into_iter()
        .map(jpeg)
        .collect::<Result<Vec<_>, _>>()?;
    input.password = held(b"public-threshold-fixture-789")?;
    input.payload = held(b"public threshold payload")?;
    let mut job = config(Mode::Standard, 2)?;
    job.payload_kind = 0;
    job.threshold = "2".into();
    let written = Session::start()?.execute(job, input)?;
    if written.files.len() != 3 {
        return Err("Threshold write did not return three carriers".into());
    }
    let mut read = Inputs::empty()?;
    read.password = held(b"public-threshold-fixture-789")?;
    read.covers = written
        .files
        .iter()
        .skip(1)
        .map(|f| f.bytes.as_bytes().to_vec())
        .collect();
    let recovered = Session::start()?.execute(config(Mode::Standard, 3)?, read)?;
    if recovered.files.len() != 1
        || recovered.files[0].bytes.as_bytes() != b"public threshold payload"
    {
        return Err("Two-of-three recovery differs".into());
    }
    let mut short = Inputs::empty()?;
    short.password = held(b"public-threshold-fixture-789")?;
    short.covers = vec![written.files[0].bytes.as_bytes().to_vec()];
    let incomplete = Session::start()?.execute(config(Mode::Standard, 3)?, short)?;
    if !incomplete.files.is_empty() {
        return Err("Incomplete set published a payload".into());
    }
    println!("Threshold: 2 of 3 recovered, 1 of 3 produced no payload");
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if jobs::serve_if_worker()? {
        return Ok(());
    }
    security::enter()?;
    let dir = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .ok_or("Pass a new output directory")?;
    std::fs::create_dir(&dir)?;
    std::fs::write(dir.join("cover.jpg"), jpeg(7)?)?;
    std::fs::write(dir.join("fixture.bin"), (0..32_u8).collect::<Vec<_>>())?;
    std::fs::write(dir.join("decoy.bin"), vec![b'a'; 2048])?;
    let mut session = Session::start()?;
    session.execute(
        Job {
            operation: 6,
            ..Default::default()
        },
        Inputs::empty()?,
    )?;
    drop(session);
    for mode in Mode::ALL {
        check_mode(&dir, mode)?;
    }
    check_threshold()?;
    println!("All four Core modes and threshold recovery passed through fresh isolated workers.");
    Ok(())
}
