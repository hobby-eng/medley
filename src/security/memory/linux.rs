//! No media, secrets, shell commands or UI in the privileged branch.
#![allow(unsafe_code, reason = "Linux identity and resource-limit calls")]

#[path = "linux/identity.rs"]
mod identity;

use std::{
    ffi::OsString,
    io::{self, IsTerminal},
    os::unix::{ffi::OsStrExt, process::CommandExt},
    process::{Command, Stdio},
};

const MIB: u64 = 1024 * 1024;
const INTERNAL: &str = "--internal-memory-bootstrap";
const ENV_KEYS: &[&str] = &[
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XDG_RUNTIME_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
    "XAUTHORITY",
    "XDG_SESSION_TYPE",
    "LANG",
    "LC_ALL",
];

fn limits() -> Result<libc::rlimit, String> {
    let mut value = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: value is a live writable rlimit.
    if unsafe { libc::getrlimit(libc::RLIMIT_MEMLOCK, &mut value) } != 0 {
        return Err(io::Error::last_os_error().to_string());
    }
    Ok(value)
}

fn set_limit(bytes: u64, hard: u64) -> Result<(), String> {
    let value = libc::rlimit {
        rlim_cur: bytes,
        rlim_max: hard,
    };
    // SAFETY: value is a live read-only rlimit; changes only this process.
    if unsafe { libc::setrlimit(libc::RLIMIT_MEMLOCK, &value) } != 0 {
        return Err(format!(
            "Cannot prepare locked memory: {}",
            io::Error::last_os_error()
        ));
    }
    let actual = limits()?;
    if actual.rlim_cur < bytes || actual.rlim_max < bytes {
        return Err("The locked-memory limit did not read back.".into());
    }
    Ok(())
}

fn amount(text: &str, available: u64) -> Result<u64, String> {
    let mib = text
        .parse::<u64>()
        .map_err(|_| "Use a whole number of MiB.".to_owned())?;
    let bytes = mib.checked_mul(MIB).ok_or("Memory size overflow.")?;
    if !(256..=1_048_576).contains(&mib) || bytes > available.saturating_mul(4) / 5 {
        return Err("Choose at least 256 MiB and at most 80% of currently available memory (maximum 1 TiB).".into());
    }
    Ok(bytes)
}

fn requested(text: &str) -> Result<u64, String> {
    amount(
        text,
        secret_protection_core::available_memory().ok_or("Cannot determine available RAM.")?,
    )
}

pub(super) fn limits_text() -> String {
    match limits() {
        Ok(value) => format!(
            "This window: {} MiB soft / {} MiB hard. The new limit applies only to the new window and its workers.",
            value.rlim_cur / MIB,
            value.rlim_max / MIB
        ),
        Err(error) => error,
    }
}

pub(super) fn check_work(kib: u32) -> Result<(), String> {
    let minimum = u64::from(kib) * 1024 + 32 * MIB;
    if limits()?.rlim_cur < minimum {
        return Err(format!(
            "Locked-memory limit too low: this work factor needs at least {} MiB plus payload buffers. Prepare memory before entering with Ctrl+F5, or use Advanced > Tools > Prepare memory, then use the new window. SPC remains strict.",
            minimum.div_ceil(MIB)
        ));
    }
    Ok(())
}

pub(super) fn dispatch() -> Result<bool, String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    // SAFETY: scalar identity queries.
    let elevated = unsafe {
        libc::getuid() == 0
            || libc::geteuid() == 0
            || libc::getuid() != libc::geteuid()
            || libc::getgid() != libc::getegid()
    };
    if args.first().is_some_and(|a| a == INTERNAL) {
        bootstrap(&args[1..])?;
        return Ok(true);
    }
    if elevated {
        return Err("Do not run the GUI or Core as root. Start Medley as your normal user and choose Prepare memory.".into());
    }
    if args.first().is_some_and(|a| a == "--prepare-memory") {
        if args.len() != 2 {
            return Err("Usage: Medley --prepare-memory MIB".into());
        }
        let text = args[1].to_str().ok_or("Invalid memory size.")?;
        let bytes = requested(text)?;
        launch(bytes / MIB, true, || {})?;
        return Ok(true);
    }
    Ok(false)
}

fn desktop_environment(args: &[OsString]) -> Result<Vec<(OsString, OsString)>, String> {
    if args.len() > ENV_KEYS.len() {
        return Err("Too many desktop environment entries.".into());
    }
    let mut result = Vec::new();
    for arg in args {
        let bytes = arg.as_bytes();
        if bytes.len() > 4096 {
            return Err("Desktop environment entry too long.".into());
        }
        let at = bytes
            .iter()
            .position(|b| *b == b'=')
            .ok_or("Invalid desktop environment entry.")?;
        let key = std::str::from_utf8(&bytes[..at]).map_err(|_| "Invalid environment name.")?;
        if !ENV_KEYS.contains(&key) || result.iter().any(|(k, _)| k == key) {
            return Err("Unexpected or duplicate desktop environment name.".into());
        }
        result.push((
            OsString::from(key),
            std::ffi::OsStr::from_bytes(&bytes[at + 1..]).to_owned(),
        ));
    }
    Ok(result)
}

pub(super) fn launch(mib: u64, terminal: bool, ready: impl FnOnce()) -> Result<(), String> {
    let bytes = requested(&mib.to_string())?;
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    let existing = limits()?;
    let mut env = Vec::new();
    for key in ENV_KEYS {
        if let Some(value) = std::env::var_os(key) {
            let mut entry = OsString::from(format!("{key}="));
            entry.push(value);
            env.push(entry);
        }
    }
    desktop_environment(&env)?;
    let mut command;
    if existing.rlim_max >= bytes {
        // A fresh unprivileged process raises its own soft limit, leaving this window untouched.
        command = Command::new(&executable);
        command.arg(INTERNAL).arg("inherited").arg(mib.to_string());
    } else {
        let (tool, kind) = if terminal
            && io::stdin().is_terminal()
            && std::path::Path::new("/usr/bin/sudo").is_file()
        {
            ("/usr/bin/sudo", "sudo")
        } else if std::path::Path::new("/usr/bin/pkexec").is_file() {
            ("/usr/bin/pkexec", "pkexec")
        } else {
            return Err("No system authorization tool is available. Use a desktop with pkexec, or run --prepare-memory MIB from a terminal with sudo installed.".into());
        };
        command = authorization_command(tool, kind, &executable, mib);
    }
    command.args(env).env_clear().env("PATH", "/usr/bin:/bin");
    for key in ENV_KEYS {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    if !terminal {
        command.stdin(Stdio::null());
    }
    let mut child = command
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot start memory preparation: {e}"))?;
    let mut output = child
        .stdout
        .take()
        .ok_or("No startup confirmation channel.")?;
    let confirmed = super::wait_ready(&mut output);
    if confirmed.is_ok() {
        ready();
    }
    // Keep draining public stdout so a later diagnostic cannot block the new window.
    let _ = std::io::copy(&mut output, &mut std::io::sink());
    let status = child.wait().map_err(|e| e.to_string())?;
    confirmed?;
    if !status.success() {
        return Err("The prepared application stopped unexpectedly.".into());
    }
    Ok(())
}

fn authorization_command(
    tool: &str,
    kind: &str,
    executable: &std::path::Path,
    mib: u64,
) -> Command {
    let mut command = Command::new(tool);
    // pkexec treats an unknown option as its executable; unlike sudo it has no `--` separator.
    command.arg(if kind == "pkexec" {
        "--disable-internal-agent"
    } else {
        "--"
    });
    command
        .arg(executable)
        .arg(INTERNAL)
        .arg(kind)
        .arg(mib.to_string());
    command
}

fn bootstrap(args: &[OsString]) -> Result<(), String> {
    let error = prepared_command(args)?.exec();
    Err(format!("Cannot start the ordinary-user window: {error}"))
}

fn prepared_command(args: &[OsString]) -> Result<Command, String> {
    if args.len() < 2 || args.len() > ENV_KEYS.len() + 2 {
        return Err("Invalid memory-preparation invocation.".into());
    }
    let method = args[0].to_str().ok_or("Invalid authorization method.")?;
    let account = identity::caller(method)?;
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    identity::disable_dumps()?;
    let bytes = requested(args[1].to_str().ok_or("Invalid memory size.")?)?;
    let existing = limits()?;
    if method == "inherited" && existing.rlim_max < bytes {
        return Err("An inherited hard limit cannot be raised without authorization.".into());
    }
    set_limit(bytes, bytes)?;
    // Only fixed OS operations above this point. Environment restoration and exec happen unprivileged.
    if method != "inherited" {
        identity::drop_to(&account)?;
    } else {
        identity::clear_capabilities()?;
    }
    identity::verify(&account)?;
    let desktop = desktop_environment(&args[2..])?;
    let mut command = Command::new(executable);
    command
        .arg(super::PREPARED_ARG)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &account.home)
        .env("USER", &account.name)
        .env("LOGNAME", &account.name)
        .envs(desktop)
        .current_dir(&account.home);
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;
    // Run only in the documented disposable container; never raises the host GUI's limit.
    #[test]
    #[ignore = "requires an isolated root container with CAP_SYS_RESOURCE, SETUID and SETGID"]
    fn privileged_bootstrap_drops_all_ids_and_bounds_inheritance() {
        assert_eq!(
            std::env::var("PHOTOVIEW_CONTAINER_CHECK").as_deref(),
            Ok("1")
        );
        let command = prepared_command(&["pkexec".into(), "256".into(), "LANG=C".into()]).unwrap();
        let current = limits().unwrap();
        assert_eq!((current.rlim_cur, current.rlim_max), (256 * MIB, 256 * MIB));
        assert!(set_limit(512 * MIB, 512 * MIB).is_err());
        assert_eq!(
            command.get_args().next(),
            Some(std::ffi::OsStr::new(super::super::PREPARED_ARG))
        );
        assert!(
            command
                .get_envs()
                .all(|(k, _)| k != "PKEXEC_UID" && k != "SUDO_UID" && k != "LD_PRELOAD")
        );
        // The actual SPC allocator can now lock more than the original 8 MiB.
        let secret = secret_protection_core::Secret::locked(16 * MIB as usize).unwrap();
        assert!(secret.is_locked());
    }

    #[test]
    fn unauthorized_helper_fails_before_changing_limits() {
        // SAFETY: scalar identity query; this test is for the unprivileged suite.
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let before = limits().unwrap();
        assert!(prepared_command(&["pkexec".into(), "256".into()]).is_err());
        assert!(prepared_command(&["sudo".into(), "256".into()]).is_err());
        assert!(prepared_command(&["unknown".into(), "256".into()]).is_err());
        let after = limits().unwrap();
        assert_eq!(
            (before.rlim_cur, before.rlim_max),
            (after.rlim_cur, after.rlim_max)
        );
    }

    #[test]
    fn authorization_tools_receive_their_own_argument_syntax() {
        let executable = std::path::Path::new("/example path/Medley");
        for (tool, kind, prefix) in [
            ("/usr/bin/pkexec", "pkexec", "--disable-internal-agent"),
            ("/usr/bin/sudo", "sudo", "--"),
        ] {
            let command = authorization_command(tool, kind, executable, 1024);
            assert_eq!(command.get_program(), tool);
            assert_eq!(
                command.get_args().collect::<Vec<_>>(),
                [prefix, "/example path/Medley", INTERNAL, kind, "1024"]
            );
        }
    }

    #[test]
    fn inherited_capabilities_are_removed_in_child() {
        const CHILD: &str = "PHOTOVIEW_CAPABILITY_CHECK";
        if std::env::var_os(CHILD).is_some() {
            let before = std::fs::read_to_string("/proc/thread-self/status").unwrap();
            eprintln!(
                "Inherited before cleanup: {}",
                before
                    .lines()
                    .find(|line| line.starts_with("CapInh:"))
                    .unwrap()
            );
            identity::clear_capabilities().unwrap();
            let after = std::fs::read_to_string("/proc/thread-self/status").unwrap();
            for key in ["CapInh:", "CapPrm:", "CapEff:", "CapAmb:"] {
                let value = after
                    .lines()
                    .find_map(|line| line.strip_prefix(key))
                    .unwrap();
                assert_eq!(u64::from_str_radix(value.trim(), 16).unwrap(), 0);
            }
            return;
        }
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "security::memory::linux::tests::inherited_capabilities_are_removed_in_child",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .status()
            .unwrap();
        assert!(status.success());
    }

    #[test]
    fn bounded_memory_request() {
        assert_eq!(amount("1024", 2 * 1024 * MIB).unwrap(), 1024 * MIB);
        for value in ["0", "255", "-1", "1024x", "18446744073709551615", "1048577"] {
            assert!(amount(value, u64::MAX).is_err());
        }
        assert!(amount("1024", 1024 * MIB).is_err());
    }
    #[test]
    fn only_desktop_environment_can_cross_restart() {
        assert!(desktop_environment(&["DISPLAY=:0".into(), "LANG=C".into()]).is_ok());
        for bad in [
            vec!["LD_PRELOAD=/tmp/x".into()],
            vec!["DISPLAY=:0".into(), "DISPLAY=:1".into()],
            vec!["DISPLAY".into()],
            vec![format!("DISPLAY={}", "x".repeat(4096)).into()],
        ] {
            assert!(desktop_environment(&bad).is_err());
        }
    }
}
