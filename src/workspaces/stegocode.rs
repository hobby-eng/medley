//! The adapter to the shared StegoCode workspace: the key sequence that opens it, and the viewer
//! kept alive and held while the StegoCode window owns the desktop.
mod host;
pub(in crate::workspaces) mod shortcut;

#[cfg(test)]
pub(in crate::workspaces) use host::check_return;
pub(in crate::workspaces) use host::show;
