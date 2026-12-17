//! The order of the list and its filters on the test folder: a sort from the highest value, a
//! second order, groups by year and day, and the filter bar with every kind of filter.
use super::super::{Command, Filters, Main};
use super::{Outcome, names, press};
use slint::{ComponentHandle, Model, platform::Key};

/// The titles of the groups the list shows.
fn group_titles(ui: &Main) -> Vec<String> {
    ui.get_browser_groups()
        .iter()
        .map(|group| group.title.to_string())
        .collect()
}

pub(super) fn check_sorting(ui: &Main) -> Outcome {
    ui.invoke_run(Command::SortName);
    ui.invoke_run(Command::SortDescending);
    assert_eq!(names(ui), ["forest.jpg", "beach.jpg", "beach copy.jpg"]);
    ui.invoke_run(Command::SortAscending);
    assert_eq!(names(ui), ["beach copy.jpg", "beach.jpg", "forest.jpg"]);
    // The two beaches have the same bytes, so the same size; the second order decides.
    ui.invoke_run(Command::SortSize);
    ui.invoke_run(Command::ThenName);
    ui.invoke_run(Command::ThenDescending);
    let order = names(ui);
    let place = |name: &str| order.iter().position(|n| n == name);
    assert!(place("beach.jpg") < place("beach copy.jpg"), "{order:?}");
    assert!(ui.get_browser_then_descending());
    ui.invoke_run(Command::ThenNone);
    assert_eq!(ui.get_browser_then(), -1);
    let order = names(ui);
    let place = |name: &str| order.iter().position(|n| n == name);
    assert!(
        place("beach copy.jpg") < place("beach.jpg"),
        "equal photos follow the name"
    );
    ui.invoke_run(Command::SortName);
    // The photos carry no date taken: they group by the day their files were written, which the
    // rows show; a run across midnight gives two days.
    let dates: Vec<String> = ui
        .get_browser_rows()
        .iter()
        .map(|r| r.date.to_string())
        .collect();
    let distinct = |length: usize| {
        let mut keys: Vec<&str> = dates.iter().map(|d| &d[..length]).collect();
        keys.sort_unstable();
        keys.dedup();
        keys.len()
    };
    ui.invoke_run(Command::GroupYear);
    assert_eq!(ui.get_browser_group(), 1, "the window numbers Year 1");
    let years = group_titles(ui);
    assert_eq!(years.len(), distinct(4), "{years:?}");
    assert!(
        years
            .iter()
            .all(|y| y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit()))
    );
    ui.invoke_run(Command::GroupDay);
    assert_eq!(ui.get_browser_group(), 3, "the window numbers Day 3");
    let days = group_titles(ui);
    assert_eq!(days.len(), distinct(10), "{days:?}");
    assert!(days[0].ends_with(&years[0]), "{days:?}");
    ui.invoke_run(Command::GroupMonth);
    assert_eq!(ui.get_browser_group(), 2);
    ui.invoke_run(Command::GroupFolder);
    assert_eq!(ui.get_browser_group(), 4);
    ui.invoke_run(Command::GroupNone);
    assert_eq!(group_titles(ui), [String::new()]);
    Ok(())
}

pub(super) fn check_filters(ui: &Main) -> Outcome {
    let bar = ui.global::<Filters>();
    press(ui, &[Key::Control, Key::Shift], "F");
    assert!(bar.get_visible(), "Ctrl+Shift+F shows the filter bar");
    bar.set_format(2);
    ui.invoke_browser_filter();
    assert!(names(ui).is_empty(), "no PNG photo");
    assert_eq!(bar.get_total(), 3, "the bar counts out of the whole list");
    ui.invoke_run(Command::ClearFilters);
    assert_eq!((bar.get_format(), names(ui).len()), (0, 3));
    bar.set_shape(2);
    ui.invoke_browser_filter();
    assert!(names(ui).is_empty(), "the photos are landscape");
    bar.set_shape(1);
    ui.invoke_browser_filter();
    assert_eq!(names(ui).len(), 3);
    bar.set_from("2000".into());
    bar.set_until("2001-06".into());
    ui.invoke_browser_filter();
    assert!(names(ui).is_empty(), "no photo of 2000 or 2001");
    bar.set_until("".into());
    bar.set_smallest("lots".into());
    ui.invoke_browser_filter();
    assert_eq!(
        names(ui).len(),
        3,
        "a field that cannot be read filters nothing"
    );
    assert!(bar.get_problem().contains("MiB"));
    bar.set_smallest("1000".into());
    ui.invoke_browser_filter();
    assert!(names(ui).is_empty(), "no photo of a gigabyte");
    ui.invoke_run(Command::ClearFilters);
    assert_eq!(bar.get_problem(), "");
    // beach.jpg, the second photo by name, gets a tag; a search for the forest finds no photo that
    // carries it.
    ui.invoke_browser_select(1);
    ui.invoke_tags_save("Sea".into(), "".into());
    let tags: Vec<String> = bar.get_tags().iter().map(|t| t.to_string()).collect();
    assert_eq!(tags, ["Any", "Sea"]);
    bar.set_tag(1);
    ui.invoke_browser_filter();
    assert_eq!(names(ui), ["beach.jpg"]);
    ui.set_query("forest".into());
    ui.invoke_browser_filter();
    assert!(
        names(ui).is_empty(),
        "the search and the tag apply together"
    );
    ui.set_query("".into());
    ui.invoke_browser_filter();
    // Without the last photo that carries it, the tag is gone: the filter falls back to any tag
    // in the same refresh instead of showing an empty list.
    ui.invoke_remove_tags();
    assert_eq!((bar.get_tag(), names(ui).len()), (0, 3));
    ui.invoke_run(Command::ClearFilters);
    assert_eq!((ui.get_query().as_str(), bar.get_tag()), ("", 0));
    press(ui, &[Key::Control, Key::Shift], "F");
    assert!(!bar.get_visible(), "the same keys hide it again");
    Ok(())
}
