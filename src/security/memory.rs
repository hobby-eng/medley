//! Explicit, process-local Linux memlock preparation in this executable.

#[cfg(target_os = "linux")]
#[path = "memory/linux.rs"]
mod linux;

/// Handle startup-only commands before workers or the GUI can start.
pub(crate) fn dispatch() -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        linux::dispatch()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(false)
    }
}

/// Open a new ordinary-user instance. Never transfers photos or secret state.
pub(crate) fn launch(mib: u64, ready: impl FnOnce()) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        linux::launch(mib, false, ready)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (mib, ready);
        Err("Memory preparation is available on Linux only.".into())
    }
}

pub(crate) fn limits_text() -> String {
    #[cfg(target_os = "linux")]
    {
        linux::limits_text()
    }
    #[cfg(not(target_os = "linux"))]
    {
        "Memory preparation is available on Linux only.".into()
    }
}

/// Early lower-bound check. SPC still checks every allocation in the worker.
pub(crate) fn check_work(memory_kib: u32) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        linux::check_work(memory_kib)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = memory_kib;
        Ok(())
    }
}

/// Startup intent only; this flag never bypasses the ordinary protection/worker checks.
pub(crate) const PREPARED_ARG: &str = "--prepared-stego";
const READY: &[u8] = b"PHOTOVIEW-PRIVATE-READY-v1\n";

pub(crate) fn notify_ready() -> Result<(), String> {
    use std::io::Write;
    let mut output = std::io::stdout().lock();
    output
        .write_all(READY)
        .and_then(|()| output.flush())
        .map_err(|e| e.to_string())
}

fn wait_ready(input: &mut impl std::io::Read) -> Result<(), String> {
    let mut marker = [0_u8; READY.len()];
    input.read_exact(&mut marker).map_err(|_| {
        "The protected window could not start. This window is unchanged.".to_owned()
    })?;
    if marker != READY {
        return Err("The new window did not confirm protected startup.".into());
    }
    Ok(())
}

#[cfg(test)]
mod handoff_tests {
    #[test]
    fn readiness_requires_the_complete_marker() {
        assert!(super::wait_ready(&mut &super::READY[..]).is_ok());
        for input in [
            &b""[..],
            &super::READY[..super::READY.len() - 1],
            &b"PHOTOVIEW-PRIVATE-FAILED-v1\n"[..],
        ] {
            assert!(super::wait_ready(&mut &input[..]).is_err());
        }
    }
}
