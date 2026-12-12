//! The account Medley runs as, for checking who owns the folders it keeps private files in.
#![allow(unsafe_code, reason = "the account comes from one system call")]

/// The effective user id of this process.
pub fn effective_uid() -> u32 {
    // SAFETY: geteuid takes no arguments, never fails and touches no memory of the program.
    unsafe { libc::geteuid() }
}
