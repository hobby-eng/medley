use super::*;
use crate::media::batch::{OUTPUT, Value, kind};
use crate::workspaces::viewer::library::jobs::gathered;

fn act(name: &str, values: &[(&str, i32)]) -> Act {
    let mut act = Act::new(kind(name).unwrap());
    for (key, number) in values {
        act.set_named(key, Value::Number(*number));
    }
    act
}

fn output(values: &[(&str, i32)], name: &str) -> Act {
    let mut act = Act::new(&OUTPUT);
    for (key, number) in values {
        act.set_named(key, Value::Number(*number));
    }
    act.set_named("name", Value::Text(name.into()));
    act
}

fn named(path: PathBuf, before: usize) -> Named {
    Named {
        path,
        date: "2026-03-15 10:42".into(),
        before,
    }
}

fn work(paths: &[PathBuf], acts: &[Act], output: Act) -> Work {
    Work {
        items: paths
            .iter()
            .enumerate()
            .map(|(before, path)| Item {
                photo: named(path.clone(), before),
                pixels: 0,
                acts: acts.to_vec(),
            })
            .collect(),
        output,
        over: false,
    }
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_batch_names_its_files_and_never_writes_over_one() {
    let base = crate::files::scratch_folder("batch-writing");
    let (from, to) = (base.join("in"), base.join("out"));
    for folder in [&from, &to] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let mut paths = Vec::new();
    for name in ["a.JPG", "b.png", "c.png", "broken.png"] {
        let path = from.join(name);
        if name == "broken.png" {
            std::fs::write(&path, b"no picture").unwrap();
        } else {
            let format = image::ImageFormat::from_path(&path).unwrap();
            DynamicImage::new_rgb8(60, 40)
                .save_with_format(&path, format)
                .unwrap();
        }
        paths.push(path);
    }
    std::fs::write(to.join("2026-03-15.png"), b"mine").unwrap();
    let (report, _) = gathered();
    let turn = act("turn", &[]);
    let said = save_into(
        &work(&paths, std::slice::from_ref(&turn), output(&[], "{date}")),
        Some(&to),
        &AtomicBool::new(false),
        &report,
    )
    .unwrap();
    assert!(said.starts_with("Saved 3 photos into "), "{said}");
    assert!(said.ends_with("1 photo failed."), "{said}");
    // The photo's own ending stays as it was written.
    assert_eq!(
        names_in(&to),
        [
            "2026-03-15-2.png",
            "2026-03-15-3.png",
            "2026-03-15.JPG",
            "2026-03-15.png"
        ]
    );
    assert_eq!(std::fs::read(to.join("2026-03-15.png")).unwrap(), b"mine");
    let turned = image::open(to.join("2026-03-15-2.png")).unwrap();
    assert_eq!((turned.width(), turned.height()), (40, 60));
    // Another format, numbered.
    let numbered = output(&[("format", 1), ("first", 7), ("digits", 2)], "p{n}");
    save_into(
        &work(&paths[..3], &[], numbered),
        Some(&to),
        &AtomicBool::new(false),
        &report,
    )
    .unwrap();
    let names = names_in(&to);
    for name in ["p07.JPG", "p08.jpg", "p09.jpg"] {
        assert!(names.contains(&name.to_owned()), "{names:?}");
    }
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_name_that_cannot_be_is_refused() {
    let photo = named(PathBuf::from("/x/one.jpg"), 2);
    let name = |name: &str| photo.file_name(&output(&[], name), Format::Jpeg);
    assert_eq!(name("{name} {n} {time}").unwrap(), "one 003 10-42.jpg");
    assert_eq!(name("{folder}-{other}").unwrap(), "x-{other}.jpg");
    let long = "a".repeat(252);
    for bad in ["", "  ", "a/b", ".hidden", "a\nb", &long] {
        assert!(name(bad).is_err(), "{bad:?}");
    }
    assert!(name(&long[..251]).is_ok(), "with its ending in 255 bytes");
    assert_eq!(photo.words("{time}", &output(&[], ""), ":"), "10:42");
}

#[test]
fn a_date_the_list_had_not_read_comes_from_the_file() {
    let base = crate::files::scratch_folder("batch-dated");
    let (from, to) = (base.join("in"), base.join("out"));
    for folder in [&from, &to] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let path = from.join("a.png");
    DynamicImage::new_rgb8(6, 4).save(&path).unwrap();
    let today = listing::modified(&path).unwrap();
    let mut undated = work(&[path], &[], output(&[], "{date}_{name}"));
    undated.items[0].photo.date.clear();
    let (report, _) = gathered();
    save_into(&undated, Some(&to), &AtomicBool::new(false), &report).unwrap();
    assert_eq!(names_in(&to), [format!("{}_a.png", &today[..10])]);
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn names_that_differ_only_in_capitals_are_told_apart() {
    let base = crate::files::scratch_folder("batch-capitals");
    let mut paths = Vec::new();
    for (folder, name) in [("one", "img.png"), ("two", "IMG.PNG")] {
        let folder = base.join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(name);
        DynamicImage::new_rgb8(6, 4)
            .save_with_format(&path, image::ImageFormat::Png)
            .unwrap();
        paths.push(path);
    }
    let to = base.join("out");
    std::fs::create_dir(&to).unwrap();
    let (report, _) = gathered();
    let mut both = work(&paths, &[], output(&[], "{name}"));
    // One lane, so that the first is given its name first.
    both.items[0].acts = vec![act("size", &[("grow", 1), ("side", 6)])];
    save_into(&both, Some(&to), &AtomicBool::new(false), &report).unwrap();
    assert_eq!(names_in(&to), ["IMG-2.PNG", "img.png"]);
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_format_holds_what_the_steps_made() {
    let as_it_is = output(&[], "{name}");
    let solid = DynamicImage::new_rgb8(2, 2);
    let clear = DynamicImage::new_rgba8(2, 2);
    let own = Some(Format::Jpeg);
    assert_eq!(written_as(&as_it_is, own, &solid), Format::Jpeg);
    assert_eq!(written_as(&as_it_is, own, &clear), Format::Png);
    assert_eq!(written_as(&as_it_is, None, &solid), Format::Jpeg);
    assert_eq!(written_as(&as_it_is, None, &clear), Format::Png);
    assert_eq!(
        written_as(&as_it_is, Some(Format::WebP), &clear),
        Format::WebP
    );
    // A format chosen stands: a JPEG shows what is clear as white.
    let jpeg = output(&[("format", 1)], "{name}");
    assert_eq!(written_as(&jpeg, own, &clear), Format::Jpeg);
}

/// Puts a file aside, as the trash would.
fn aside(path: &Path) -> Result<(), String> {
    std::fs::rename(path, path.with_extension("aside")).map_err(|e| e.to_string())
}

#[test]
fn a_photo_its_steps_leave_alone_is_not_written_over() {
    let base = crate::files::scratch_folder("batch-over");
    let path = base.join("a.png");
    DynamicImage::new_rgb8(60, 40).save(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let item = |acts| Item {
        photo: named(path.clone(), 0),
        pixels: 0,
        acts,
    };
    let write = |acts, output: &Act| {
        write_one(
            &item(acts),
            output,
            Place::Own(aside),
            &RefCell::default(),
            &AtomicBool::new(false),
        )
    };
    let small = act("size", &[("side", 2000)]);
    let plain = output(&[], "{name}");
    assert_eq!(write(vec![small.clone()], &plain), Ok(Wrote::Same));
    let under = output(&[("limit", 1), ("most", 100)], "{name}");
    assert_eq!(write(vec![small], &under), Ok(Wrote::Same));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    // One they change takes the file's place, and the file as it was goes to the trash.
    assert_eq!(write(vec![act("turn", &[])], &plain), Ok(Wrote::Over));
    let turned = image::open(&path).unwrap();
    assert_eq!((turned.width(), turned.height()), (40, 60));
    assert_eq!(std::fs::read(base.join("a.aside")).unwrap(), bytes);
    // A format Save does not keep the camera data of is told of, with the way out.
    let bmp = base.join("a.bmp");
    DynamicImage::new_rgb8(6, 4).save(&bmp).unwrap();
    let refused = write_one(
        &Item {
            photo: named(bmp, 0),
            pixels: 0,
            acts: vec![act("turn", &[])],
        },
        &plain,
        Place::Own(aside),
        &RefCell::default(),
        &AtomicBool::new(false),
    );
    assert!(refused.unwrap_err().contains("Save to a folder…"));
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn as_many_photos_as_fit_in_memory_are_worked_on_at_once() {
    let paths = vec![PathBuf::from("/x/a.jpg"); 40];
    let mut some = work(&paths, &[act("turn", &[])], output(&[], "{name}"));
    for item in &mut some.items {
        item.pixels = 24_000_000;
    }
    let cores = std::thread::available_parallelism().unwrap().get();
    assert_eq!(lanes(&some, Some(64 << 30)), 4.min(cores));
    assert_eq!(lanes(&some, Some(1 << 30)), 1);
    assert_eq!(lanes(&some, Some(2_100_000_000)), 2.min(cores));
    // Room round a photo takes memory too.
    for item in &mut some.items {
        item.acts = vec![act("frame", &[("width", 500)])];
    }
    assert_eq!(lanes(&some, Some(2_100_000_000)), 1);
    some.items.truncate(1);
    assert_eq!(lanes(&some, Some(64 << 30)), 1);
    // One whose size the list had not read is measured, and else taken for a large one.
    some.items[0].pixels = 0;
    assert_eq!(some.items[0].largest(), UNKNOWN * 4);
    let grown = act("size", &[("how", 6), ("percent", 300)]);
    let grown = work(&paths, &[grown], output(&[], "{name}"));
    assert_eq!(lanes(&grown, Some(64 << 30)), 1);
}

#[test]
fn what_became_of_the_photos_is_said() {
    let tally = |saved, same, failed: usize| Tally {
        saved,
        same,
        failed: vec![String::new(); failed],
    };
    let folder = Some(Path::new("/out"));
    assert_eq!(
        summary(&tally(1, 0, 0), 1, folder, false),
        "Saved 1 photo into /out."
    );
    assert_eq!(
        summary(&tally(3, 2, 1), 9, None, true),
        "Saved 3 photos; the files as they were are in the trash. 2 photos needed no change. \
         1 photo failed. Stopped with 3 photos left."
    );
    assert_eq!(
        summary(&tally(0, 0, 2), 2, folder, false),
        "Nothing was saved. 2 photos failed."
    );
}
