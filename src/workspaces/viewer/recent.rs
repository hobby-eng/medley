//! File → Recent in the viewer: one list for every window, kept as folders and photos open
//! here. StegoCode opens its files through its own dialogs, so nothing of it is recorded.
use crate::recent::{Item, Kind, Recent};
use std::cell::{Cell, RefCell};
use std::path::Path;

thread_local! {
    /// The list, read from its file on first use.
    static LIST: RefCell<Option<Recent>> = const { RefCell::new(None) };
    /// Settings' Recent files switch.
    static REMEMBER: Cell<bool> = const { Cell::new(true) };
    /// The entries as File → Recent last showed them: a row's index means this entry even when
    /// the list changed since the menu opened.
    static SHOWN: RefCell<Vec<Item>> = const { RefCell::new(Vec::new()) };
}

fn with_list<T>(f: impl FnOnce(&mut Recent) -> T) -> T {
    // Tests start from an empty list, never the person's own.
    let load = || {
        if cfg!(test) {
            Recent::default()
        } else {
            Recent::load()
        }
    };
    LIST.with(|list| f(list.borrow_mut().get_or_insert_with(load)))
}

/// Writes the list; tests never touch the person's own list file.
fn save(list: &Recent) -> Result<(), String> {
    if cfg!(test) { Ok(()) } else { list.save() }
}

/// Settings' switch: off empties the list and removes its file.
pub(super) fn remember(on: bool) -> Result<(), String> {
    REMEMBER.with(|remember| remember.set(on));
    if on {
        return Ok(());
    }
    with_list(|list| {
        list.clear();
        save(list)
    })
}

pub(super) fn remembered() -> bool {
    REMEMBER.with(Cell::get)
}

/// Records a folder or photo the viewer opened; a path given relative to the working folder is
/// kept whole. A list that cannot be written stays in memory.
pub(super) fn opened(kind: Kind, path: &Path) {
    if remembered() {
        let Ok(path) = std::path::absolute(path) else {
            return;
        };
        with_list(|list| {
            if list.add(kind, &path) {
                let _ = save(list);
            }
        });
    }
}

/// The entries, newest first.
fn items() -> Vec<Item> {
    if remembered() {
        with_list(|list| list.items().to_vec())
    } else {
        Vec::new()
    }
}

/// Whether File → Recent has anything to show.
pub(super) fn any() -> bool {
    remembered() && with_list(|list| !list.items().is_empty())
}

/// The rows of File → Recent, which `shown` then answers for by index.
pub(super) fn show() -> Vec<String> {
    let items = items();
    let labels = items.iter().map(label).collect();
    SHOWN.with(|shown| *shown.borrow_mut() = items);
    labels
}

/// The entry of row `index` as File → Recent last showed it.
fn shown(index: usize) -> Option<Item> {
    SHOWN.with(|shown| shown.borrow().get(index).cloned())
}

/// The entry of row `index` when it is still there; one that is gone comes back as `Err` with
/// what to tell, and stays in the list for Remove from list.
pub(super) fn take(index: usize) -> Option<Result<Item, String>> {
    let item = shown(index)?;
    if item.present() {
        return Some(Ok(item));
    }
    let named = crate::files::display::displayable_os(item.path.as_os_str()).into_owned();
    Some(Err(format!("{named} is no longer there.")))
}

/// Whether the entry of row `index` is no longer there.
pub(super) fn gone(index: usize) -> bool {
    shown(index).is_some_and(|item| !item.present())
}

/// Takes the entry of row `index` out of the list.
pub(super) fn forget(index: usize) -> Result<(), String> {
    let Some(item) = shown(index) else {
        return Ok(());
    };
    with_list(|list| {
        if list.remove(&item.path) {
            save(list)
        } else {
            Ok(())
        }
    })
}

/// Empties the list and removes its file.
pub(super) fn clear() -> Result<(), String> {
    with_list(|list| {
        list.clear();
        save(list)
    })
}

/// How a menu row names the entry: the path, the home folder as `~`.
fn label(item: &Item) -> String {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let path = match home.as_deref().map(|home| item.path.strip_prefix(home)) {
        Some(Ok(rest)) if !rest.as_os_str().is_empty() => Path::new("~").join(rest),
        _ => item.path.clone(),
    };
    crate::files::display::displayable_os(path.as_os_str()).into_owned()
}
