//! One entry point. A worker process serves the core before anything else starts; the window
//! process protects itself before the toolkit starts any thread or takes any key.

mod files;
mod jobs;
mod security;
mod workspaces;

use std::error::Error;

#[global_allocator]
static ALLOCATOR: secret_protection_core::ZeroingAllocator =
    secret_protection_core::ZeroingAllocator;

fn main() -> Result<(), Box<dyn Error>> {
    if security::memory::dispatch()? {
        return Ok(());
    }
    if jobs::serve_if_worker()? {
        return Ok(());
    }
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let prepared = arguments
        .first()
        .is_some_and(|arg| arg == security::memory::PREPARED_ARG);
    if prepared && arguments.len() != 1 {
        return Err("Invalid prepared startup arguments".into());
    }
    let protection = security::enter();
    let paths = if prepared {
        Vec::new()
    } else {
        arguments
            .into_iter()
            .map(std::path::PathBuf::from)
            .collect()
    };
    workspaces::stegocode::run(protection, paths, prepared)?;
    Ok(())
}
