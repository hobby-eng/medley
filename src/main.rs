//! One entry point for the photo viewer and for StegoCode, which runs in a process of its own:
//! StegoCode's process and its helpers protect themselves before the toolkit starts any thread or
//! takes any key; the viewer's process is an ordinary program.

mod albums;
#[cfg(any(feature = "mcp", feature = "ai-chat"))]
mod assistant;
#[cfg(feature = "books")]
mod books;
#[cfg(any(feature = "books", feature = "faces"))]
mod fields;
mod files;
#[cfg(feature = "mcp")]
mod mcp;
mod media;
#[cfg(feature = "medical")]
mod medical;
#[cfg(feature = "network")]
mod network;
#[cfg(feature = "faces")]
mod people;
mod platform;
mod recent;
mod settings;
mod support;
mod turns;
mod workspaces;

use std::error::Error;

// StegoCode's secrets are wiped from memory when freed; a build without StegoCode has none.
#[cfg(feature = "stegocode")]
#[global_allocator]
static ALLOCATOR: secret_protection_core::ZeroingAllocator =
    secret_protection_core::ZeroingAllocator;

fn main() -> Result<(), Box<dyn Error>> {
    // Medley run again to draw a font's sheet, alone and with little time and memory.
    let mut arguments = std::env::args_os().skip(1);
    let first = arguments.next();
    // Medley as an MCP server for the person's own assistant, on standard input and output.
    #[cfg(feature = "mcp")]
    if first.as_deref() == Some(std::ffi::OsStr::new(mcp::FLAG)) {
        return mcp::serve().map_err(Into::into);
    }
    if first.is_some_and(|first| first == media::font::HELPER) {
        let served = arguments
            .next()
            .ok_or_else(|| "No font was named.".to_owned())
            .and_then(|path| media::font::serve(std::path::Path::new(&path)));
        // The viewer reads the first line said, as it does any program's.
        if let Err(error) = served {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    // StegoCode runs in a process of its own, protected as StegoCode asks: the one the viewer
    // starts for it, and StegoCode's own helpers. The viewer stays an ordinary program.
    #[cfg(feature = "stegocode")]
    if workspaces::stegocode::is_stegocode_process() {
        if let Some(desktop) = stegocode::Desktop::start()? {
            desktop.run_in(workspaces::stegocode::theme())?;
        }
        return Ok(());
    }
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
