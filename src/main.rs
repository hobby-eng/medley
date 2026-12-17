//! One entry point. A worker process serves the core before anything else starts; the window
//! process protects itself before the toolkit starts any thread or takes any key.

mod albums;
#[cfg(feature = "books")]
mod books;
mod files;
mod media;
#[cfg(feature = "network")]
mod network;
mod platform;
mod recent;
mod settings;
mod support;
mod workspaces;

use std::error::Error;

// StegoCode's secrets are wiped from memory when freed; a build without StegoCode has none.
#[cfg(feature = "stegocode")]
#[global_allocator]
static ALLOCATOR: secret_protection_core::ZeroingAllocator =
    secret_protection_core::ZeroingAllocator;

#[cfg(feature = "stegocode")]
fn main() -> Result<(), Box<dyn Error>> {
    if let Some(desktop) = stegocode::Desktop::start()? {
        workspaces::viewer::run(desktop)?;
    }
    Ok(())
}

#[cfg(not(feature = "stegocode"))]
fn main() -> Result<(), Box<dyn Error>> {
    // The same toolkit choice StegoCode's start makes, without its worker roles.
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;
    let paths = std::env::args_os()
        .skip(1)
        .map(std::path::PathBuf::from)
        .collect();
    workspaces::viewer::run(paths)?;
    Ok(())
}
