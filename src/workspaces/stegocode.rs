//! StegoCode beside the viewer: the key sequence that opens it, and StegoCode in a process of
//! its own while the viewer waits hidden.
mod host;
pub(in crate::workspaces) mod shortcut;

pub(in crate::workspaces) use host::show;
pub use host::{carry, is_stegocode_process, theme};
