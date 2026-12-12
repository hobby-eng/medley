//! Early Linux hardening before Slint starts threads or receives keys.

#![allow(
    unsafe_code,
    reason = "Linux process limits, dumpability and fork use libc"
)]

use secret_protection_core::{NoSwap, core_dumps_off, restart_without_swap};
use std::io;

pub(super) fn enter() -> Result<(), String> {
    let swap = restart_without_swap("STEGOCODE_NO_SWAP");
    if swap != NoSwap::Forbidden {
        return Err(format!("Cannot confirm a no-swap scope: {swap:?}."));
    }
    confirm_untraced()?;
    restrict_dumps().map_err(|error| format!("Cannot disable core dumps: {error}."))?;
    detach_from_previous_memory()
        .map_err(|error| format!("Cannot harden desktop startup: {error}."))?;
    if !core_dumps_off() {
        return Err("Core dump protection did not read back.".into());
    }
    confirm_untraced()?;
    // Establish SPC's fork guard while startup still has one thread.
    drop(super::buffer(1)?);
    Ok(())
}

fn confirm_untraced() -> Result<(), String> {
    let status = std::fs::read_to_string("/proc/self/status")
        .map_err(|error| format!("Cannot check the desktop's tracing state: {error}."))?;
    let tracer = status
        .lines()
        .find_map(|line| line.strip_prefix("TracerPid:"))
        .and_then(|value| value.trim().parse::<u32>().ok());
    match tracer {
        Some(0) => Ok(()),
        Some(_) => Err("The desktop is being traced.".into()),
        None => Err("Cannot confirm that the desktop is untraced.".into()),
    }
}

fn restrict_dumps() -> io::Result<()> {
    let limits = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: these calls take a live read-only structure or scalar arguments.
    if unsafe { libc::setrlimit(libc::RLIMIT_CORE, &limits) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: PR_SET_DUMPABLE takes a scalar flag and no pointers.
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0_usize, 0_usize, 0_usize, 0_usize) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn detach_from_previous_memory() -> io::Result<()> {
    // SAFETY: called in main before the runtime, file picker or worker thread starts.
    // The parent waits and exits. The child starts the UI in its own memory object.
    let child = unsafe { libc::fork() };
    if child < 0 {
        return Err(io::Error::last_os_error());
    }
    if child == 0 {
        return Ok(());
    }
    let mut status = 0;
    loop {
        // SAFETY: status is valid to write and child was created by this function.
        if unsafe { libc::waitpid(child, &mut status, 0) } == child {
            let exit = if libc::WIFEXITED(status) {
                libc::WEXITSTATUS(status)
            } else {
                128 + libc::WTERMSIG(status)
            };
            std::process::exit(exit);
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}
