//! StegoCode in a process of its own. The key sequence starts this program again, marked as
//! StegoCode's; that process protects itself as StegoCode asks and shows StegoCode's own window,
//! so the photo viewer stays an ordinary program. Meanwhile the viewer's windows hide, its file
//! work and network wait, and the programs it runs for files stop. StegoCode may go on in other
//! processes of its own (its prepared start, its worker), all in the process group it started
//! in: the viewer comes back only when no process of that group runs this program any more.
use crate::workspaces::viewer::{Main, Windows, hold_all_thumbnails};
use slint::{ComponentHandle, PlatformError, Timer, TimerMode};
use std::cell::RefCell;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

/// The mark the viewer gives the process it starts for StegoCode: the viewer's own process
/// number, so the mark counts only in its own child, not in a program that inherited it.
const MARK: &str = "MEDLEY_STEGOCODE";
/// Medley's palette number, which StegoCode opens in.
const THEME: &str = "MEDLEY_STEGOCODE_THEME";

thread_local! {
    /// Photos the next StegoCode opens with in its list of carriers.
    static CARRIERS: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// Gives the next StegoCode these photos as carriers, as Hide in StegoCode… does.
pub fn carry(paths: Vec<PathBuf>) {
    CARRIERS.with(|carriers| *carriers.borrow_mut() = paths);
}

/// The palette of StegoCode nearest to Medley's theme: it has none of its own for Ocean.
fn palette(theme: i32) -> i32 {
    if theme == 5 { 1 } else { theme }
}

/// The palette Medley gave the StegoCode process it started, if any.
pub fn theme() -> Option<i32> {
    std::env::var(THEME).ok()?.parse().ok()
}
/// The program file as the viewer started: a newer build put in its place later is started then.
static PROGRAM: OnceLock<Option<PathBuf>> = OnceLock::new();
/// The first arguments StegoCode's own helpers start with: its memory helpers and its prepared
/// start, as StegoCode 5ffeb8a names them.
const HELPER_ARGUMENTS: [&str; 3] = [
    "--internal-memory-bootstrap",
    "--prepare-memory",
    "--prepared-stego",
];
/// The variable secret-protection-core 0.4.1 gives its worker.
const WORKER: &str = "SECRET_PROTECTION_CORE_WORKER";

/// Whether this process is StegoCode's: the one the viewer starts, or one of StegoCode's own
/// helpers, by the marks the pinned StegoCode and secret-protection-core give them. When their
/// pins move, these marks are checked again.
pub fn is_stegocode_process() -> bool {
    marked_by_parent()
        || std::env::var_os(WORKER).is_some()
        || std::env::args_os()
            .nth(1)
            .is_some_and(|first| HELPER_ARGUMENTS.iter().any(|mark| first == *mark))
}

/// Whether the mark names this process's parent.
fn marked_by_parent() -> bool {
    let mark = std::env::var(MARK).ok().and_then(|v| v.parse::<u32>().ok());
    #[cfg(unix)]
    {
        mark == Some(std::os::unix::process::parent_id())
    }
    #[cfg(not(unix))]
    {
        mark.is_some()
    }
}

/// StegoCode while it runs: the first process, the group it leads, the file it runs and the
/// timer that watches for the end.
#[derive(Default)]
struct Running {
    child: RefCell<Option<Child>>,
    group: RefCell<Option<Group>>,
    /// The first process ended with an error.
    failed: std::cell::Cell<bool>,
    watch: Timer,
}

/// The process group StegoCode started in, the program file its processes run and the name
/// they have.
#[derive(Clone)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
struct Group {
    id: u32,
    program: (u64, u64),
    name: String,
}

/// The device and file number of a file, which name it even when it is replaced or deleted.
#[cfg(unix)]
fn identity(path: &std::path::Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
}

#[cfg(not(unix))]
fn identity(_path: &std::path::Path) -> Option<(u64, u64)> {
    Some((0, 0))
}

/// Whether a process of `group` still runs StegoCode's program, read from `/proc`. A process
/// whose program cannot be read (StegoCode's own are closed to reading, the memory helper runs
/// as another account) counts when its name, which `stat` always gives, is the program file's or
/// pkexec's: a browser that StegoCode's help started stays in the group but does not count.
#[cfg(target_os = "linux")]
fn group_alive(group: Group) -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    entries.flatten().any(|entry| {
        let numbered = entry
            .file_name()
            .to_str()
            .is_some_and(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()));
        if !numbered {
            return false;
        }
        let Some((id, name)) = std::fs::read_to_string(entry.path().join("stat"))
            .ok()
            .and_then(|stat| member(&stat))
        else {
            return false;
        };
        id == group.id
            && match identity(&entry.path().join("exe")) {
                Some(file) => file == group.program,
                None => name == group.name || name == "pkexec",
            }
    })
}

#[cfg(not(target_os = "linux"))]
fn group_alive(_group: Group) -> bool {
    false
}

/// The process group and name of a `/proc/PID/stat` line, unless the process has ended (a
/// zombie). The name, in parentheses, may hold spaces and parentheses, so the fields are read
/// after the last one.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn member(stat: &str) -> Option<(u32, String)> {
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let name = stat.get(open + 1..close)?.to_owned();
    let mut fields = stat[close + 1..].split_whitespace();
    let state = fields.next()?;
    let _parent = fields.next()?;
    let group = fields.next()?.parse().ok()?;
    (state != "Z").then_some((group, name))
}

/// The name a process of this program file has in `/proc`: its first 15 bytes.
fn process_name(program: &std::path::Path) -> String {
    let name = program
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut end = name.len().min(15);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].to_owned()
}

/// Holds or frees the viewer's file work, its network and the programs it runs for files.
fn hold(held: bool) {
    hold_all_thumbnails(held);
    #[cfg(feature = "network")]
    crate::network::hold(held);
    #[cfg(feature = "medical")]
    if held {
        crate::medical::forget();
    }
}

fn enter(ui: &Main, running: &Rc<Running>, windows: &Windows) -> Result<(), String> {
    if running.group.borrow().is_some() {
        return Ok(());
    }
    // A choice made later in a chooser left open would act on the viewer during the session.
    if crate::files::chooser_open() {
        return Err("close the open file dialog first, then open StegoCode again".into());
    }
    let program = PROGRAM
        .get()
        .cloned()
        .flatten()
        .ok_or("Medley's program file is not known")?;
    let file = identity(&program)
        .ok_or("Medley's program file is gone; start Medley again, then open StegoCode")?;
    // Nothing is read from the moment StegoCode may start.
    hold(true);
    let mut command = Command::new(&program);
    // StegoCode takes paths given to it as carriers; a plain open gives none.
    command.args(CARRIERS.with(|carriers| std::mem::take(&mut *carriers.borrow_mut())));
    command
        .env(MARK, std::process::id().to_string())
        .env(
            THEME,
            palette(ui.global::<crate::workspaces::viewer::Theme>().get_v()).to_string(),
        )
        .stdin(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            hold(false);
            return Err(error.to_string());
        }
    };
    *running.group.borrow_mut() = Some(Group {
        id: child.id(),
        program: file,
        name: process_name(&program),
    });
    *running.child.borrow_mut() = Some(child);
    windows.hide_all();
    let _ = ui.hide();
    let (weak, watched, extra) = (ui.as_weak(), Rc::downgrade(running), windows.clone());
    running
        .watch
        .start(TimerMode::Repeated, Duration::from_millis(300), move || {
            let Some(running) = watched.upgrade() else {
                return;
            };
            // The first process is reaped as it ends; StegoCode is open while its group runs.
            let ended = running
                .child
                .borrow_mut()
                .as_mut()
                .map(|child| child.try_wait());
            match ended {
                Some(Ok(None)) => return,
                Some(Ok(Some(status))) => {
                    running.child.borrow_mut().take();
                    running.failed.set(!status.success());
                }
                Some(Err(_)) => {
                    running.child.borrow_mut().take();
                    running.failed.set(true);
                }
                None => {}
            }
            let group = running.group.borrow().clone();
            if group.is_some_and(group_alive) {
                return;
            }
            running.group.borrow_mut().take();
            running.watch.stop();
            let success = !running.failed.replace(false);
            hold(false);
            extra.show_all();
            if let Some(ui) = weak.upgrade() {
                let _ = ui.show();
                if !success {
                    ui.set_browser_status("StegoCode closed with an error.".into());
                }
            }
        });
    Ok(())
}

/// Shows the viewer and opens StegoCode in its own process on the key sequence.
pub(in crate::workspaces) fn show(ui: &Main, windows: Windows) -> Result<(), PlatformError> {
    PROGRAM.get_or_init(|| std::env::current_exe().ok());
    ui.show()?;
    let running = Rc::new(Running::default());
    let weak = ui.as_weak();
    ui.on_enter_private(move || {
        if let Some(ui) = weak.upgrade()
            && let Err(error) = enter(&ui, &running, &windows)
        {
            ui.set_browser_status(format!("Could not open StegoCode: {error}").into());
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_viewer_is_no_stegocode_process() {
        // The tests run as the viewer: unmarked, with test arguments.
        assert!(!is_stegocode_process());
    }

    #[test]
    fn a_stat_line_gives_its_group_unless_the_process_ended() {
        assert_eq!(
            member("123 (medley) S 1 4567 4567 0"),
            Some((4567, "medley".into()))
        );
        assert_eq!(
            member("123 (my (odd) name) R 1 99 99"),
            Some((99, "my (odd) name".into()))
        );
        assert_eq!(member("123 (medley) Z 1 4567 4567"), None);
        assert_eq!(member("garbage"), None);
        assert_eq!(
            process_name(std::path::Path::new("/opt/a-very-long-program-name")),
            "a-very-long-pro"
        );
    }
}
