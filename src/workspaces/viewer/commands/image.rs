//! Image: turns and flips, the editor's tools, colour adjustments and filters, and the desktop
//! background. A quick step opens the editor with that step done.
use super::keys::{Key, ctrl, ctrl_shift};
use super::{Command, Entry, Help, Menu, Needs, Place, Slot, System, viewer_photo, with_photo};
use slint::ComponentHandle;

const IMAGE: Slot = Slot::Menu(Menu::Image);
const PHOTO: Slot = Slot::Photo;
const ROTATE: Slot = Slot::Sub(Command::Rotate);
const ADJUST: Slot = Slot::Sub(Command::Adjust);

// The editor's tools as `Main.edit-tool` numbers them.
const TOOL_CROP: i32 = 0;
const TOOL_RESIZE: i32 = 2;
const TOOL_COLOURS: i32 = 3;
const TOOL_RED_EYE: i32 = 4;
pub(super) const TOOL_CLEAN: i32 = 5;

/// A step of the editor done at once, as `Main.edit-step` numbers its kind and value: 0 a turn
/// (1 right, 2 half, 3 left), 1 a flip (0 horizontal, 1 vertical), 5 auto level, 6 a filter.
macro_rules! quick {
    ($command:ident, $title:literal, $kind:literal, $value:literal, $places:expr, $keys:expr, $help:expr) => {
        Entry {
            places: $places,
            keys: $keys,
            enabled: with_photo,
            run: |ui, _| ui.invoke_quick_edit($kind, $value),
            help: $help,
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// A tool of the editor, opened on the photo.
macro_rules! tool {
    ($command:ident, $title:literal, $tool:expr, $places:expr, $keys:expr, $help:expr) => {
        Entry {
            places: $places,
            keys: $keys,
            enabled: with_photo,
            run: |ui, _| ui.invoke_open_editor($tool),
            help: $help,
            ..Entry::new(Command::$command, $title)
        }
    };
}

const TURNS: Help = Help::Text(
    "Image, Rotate left, Rotate right, Rotate 180°, Flip horizontal and Flip vertical turn or \
     mirror the photo in the editor; the original changes only through Save a copy.",
);
const ADJUSTS: Help = Help::Text(
    "Image, Adjust opens the editor's colours: brightness and contrast, saturation, gamma and \
     sharpening with a live preview, Auto level, and the filters Black and white, Sepia, Warm, \
     Cool and Negative.",
);

pub(super) const ENTRIES: &[Entry] = &[
    quick!(
        RotateLeft,
        "Rotate left",
        0,
        3,
        &[Place::at(IMAGE, 0, 0), Place::at(ROTATE, 0, 0)],
        &[ctrl(Key::Letter('l'))],
        TURNS
    ),
    quick!(
        RotateRight,
        "Rotate right",
        0,
        1,
        &[Place::at(IMAGE, 0, 1), Place::at(ROTATE, 0, 1)],
        &[ctrl(Key::Letter('r'))],
        Help::With(Command::RotateLeft)
    ),
    quick!(
        RotateHalf,
        "Rotate 180°",
        0,
        2,
        &[Place::at(IMAGE, 0, 2), Place::at(ROTATE, 0, 2)],
        &[],
        Help::With(Command::RotateLeft)
    ),
    quick!(
        FlipHorizontal,
        "Flip horizontal",
        1,
        0,
        &[Place::at(IMAGE, 0, 3), Place::at(ROTATE, 1, 0)],
        &[],
        Help::With(Command::RotateLeft)
    ),
    quick!(
        FlipVertical,
        "Flip vertical",
        1,
        1,
        &[Place::at(IMAGE, 0, 4), Place::at(ROTATE, 1, 1)],
        &[],
        Help::With(Command::RotateLeft)
    ),
    Entry {
        places: &[Place::at(PHOTO, 1, 1)],
        help: Help::With(Command::RotateLeft),
        ..Entry::submenu(Command::Rotate, "Rotate")
    },
    tool!(
        Crop,
        "Crop…",
        TOOL_CROP,
        &[Place::at(IMAGE, 1, 0)],
        &[ctrl_shift(Key::Letter('x'))],
        Help::Text(
            "Image, Crop… opens the editor's crop: drag a box on the photo or type it in pixels, \
             free or at 1:1, 4:3, 3:2 or 16:9, upright or across."
        )
    ),
    tool!(
        Resize,
        "Resize…",
        TOOL_RESIZE,
        &[Place::at(IMAGE, 1, 1)],
        &[ctrl_shift(Key::Letter('r'))],
        Help::Text("Image, Resize… opens the editor's resize, by pixels or by a percentage.")
    ),
    Entry {
        places: &[Place::at(IMAGE, 1, 2)],
        help: ADJUSTS,
        ..Entry::submenu(Command::Adjust, "Adjust")
    },
    tool!(
        Colours,
        "Brightness and contrast…",
        TOOL_COLOURS,
        &[Place::at(ADJUST, 0, 0)],
        &[],
        Help::With(Command::Adjust)
    ),
    tool!(
        Saturation,
        "Saturation…",
        TOOL_COLOURS,
        &[Place::at(ADJUST, 0, 1)],
        &[],
        Help::With(Command::Adjust)
    ),
    tool!(
        Gamma,
        "Gamma…",
        TOOL_COLOURS,
        &[Place::at(ADJUST, 0, 2)],
        &[],
        Help::With(Command::Adjust)
    ),
    tool!(
        Sharpen,
        "Sharpen…",
        TOOL_COLOURS,
        &[Place::at(ADJUST, 0, 3)],
        &[],
        Help::With(Command::Adjust)
    ),
    quick!(
        AutoLevel,
        "Auto level",
        5,
        0,
        &[Place::at(ADJUST, 1, 0)],
        &[],
        Help::With(Command::Adjust)
    ),
    quick!(
        FilterMono,
        "Black and white",
        6,
        0,
        &[Place::at(ADJUST, 2, 0)],
        &[],
        Help::With(Command::Adjust)
    ),
    quick!(
        FilterSepia,
        "Sepia",
        6,
        1,
        &[Place::at(ADJUST, 2, 1)],
        &[],
        Help::With(Command::Adjust)
    ),
    quick!(
        FilterWarm,
        "Warm",
        6,
        2,
        &[Place::at(ADJUST, 2, 2)],
        &[],
        Help::With(Command::Adjust)
    ),
    quick!(
        FilterCool,
        "Cool",
        6,
        3,
        &[Place::at(ADJUST, 2, 3)],
        &[],
        Help::With(Command::Adjust)
    ),
    quick!(
        FilterNegative,
        "Negative",
        6,
        4,
        &[Place::at(ADJUST, 2, 4)],
        &[],
        Help::With(Command::Adjust)
    ),
    tool!(
        RedEye,
        "Remove red eye…",
        TOOL_RED_EYE,
        &[Place::at(IMAGE, 1, 3)],
        &[],
        Help::Text(
            "Image, Remove red eye… opens the editor's red-eye tool: drag a box over an eye to \
             take the red out of it."
        )
    ),
    Entry {
        places: &[Place::at(IMAGE, 2, 0), Place::at(PHOTO, 0, 5)],
        needs: Needs {
            background: true,
            ..Needs::NOTHING
        },
        enabled: viewer_photo,
        run: |ui, _| ui.global::<System>().invoke_act(Command::SetBackground),
        help: Help::Text(
            "Image or a photo's menu, Set as desktop background shows the photo on the desktop of \
             GNOME or KDE Plasma. Medley first copies it to the backgrounds folder of your \
             account, so the background stays when you move or delete the photo.",
        ),
        ..Entry::new(Command::SetBackground, "Set as desktop background")
    },
];
