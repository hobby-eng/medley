//! One entry point. A worker process serves the core before anything else starts; the window
//! process protects itself before the toolkit starts any thread or takes any key.

mod albums;
mod files;
mod media;
mod platform;
mod settings;
mod workspaces;

use std::error::Error;

#[global_allocator]
static ALLOCATOR: secret_protection_core::ZeroingAllocator =
    secret_protection_core::ZeroingAllocator;

fn main() -> Result<(), Box<dyn Error>> {
    if let Some(desktop) = stegocode::Desktop::start()? {
        workspaces::stegocode::run(desktop)?;
    }
    Ok(())
}
