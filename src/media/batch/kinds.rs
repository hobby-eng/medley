//! The kinds of step a batch offers, in the order its menu shows them, and the output.
use super::super::curves::Curve;
use super::super::edit::{self, Adjust, Area, Axis, Filter, Levels, Turn};
use super::super::effects::{self, Effect};
use super::super::recipe::Step;
use super::super::replace::Replace;
use super::super::text::{Style, TextMark};
use super::{Act, Field, Kind, Now, What, behind};
#[cfg(feature = "subject")]
use crate::media::select::{Found, Hide, Outline, Selection};
use std::sync::Arc;

/// The size of a copy a subject is looked for on, as the editor shows a photo.
#[cfg(feature = "subject")]
const LOOKED_AT: (u32, u32) = (1600, 1200);

const fn number(key: &'static str, label: &'static str, range: (i32, i32), start: i32) -> Field {
    measured(key, label, range, start, "", 1)
}

const fn measured(
    key: &'static str,
    label: &'static str,
    (least, most): (i32, i32),
    start: i32,
    unit: &'static str,
    per: i32,
) -> Field {
    Field {
        key,
        label,
        what: What::Number {
            least,
            most,
            start,
            unit,
            per,
        },
        shown: |_| true,
    }
}

const fn choice(key: &'static str, label: &'static str, options: &'static [&'static str]) -> Field {
    Field {
        key,
        label,
        what: What::Choice(options),
        shown: |_| true,
    }
}

const fn colour(key: &'static str, label: &'static str, start: &'static str) -> Field {
    Field {
        key,
        label,
        what: What::Colour(start),
        shown: |_| true,
    }
}

const fn tick(key: &'static str, label: &'static str, on: bool) -> Field {
    Field {
        key,
        label,
        what: What::Tick(on),
        shown: |_| true,
    }
}

const fn text(
    key: &'static str,
    label: &'static str,
    start: &'static str,
    hint: &'static str,
) -> Field {
    Field {
        key,
        label,
        what: What::Text(start, hint, false),
        shown: |_| true,
    }
}

impl Field {
    /// The field, shown only while `shown` says so.
    const fn only(self, shown: fn(&Act) -> bool) -> Self {
        Self { shown, ..self }
    }
}

/// The kind of this name.
pub fn kind(name: &str) -> Option<&'static Kind> {
    KINDS.iter().chain([&OUTPUT]).find(|kind| kind.name == name)
}

/// Words with their first letter small, to stand after a comma.
fn small(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(letters).collect()
    })
}

/// A number kept as `per` parts of one, as people write it.
pub fn shown(number: i32, per: i32) -> String {
    match per {
        10 => format!("{:.1}", f64::from(number) / 10.0),
        100 => format!("{:.2}", f64::from(number) / 100.0),
        _ => number.to_string(),
    }
}

const SHAPES: &[&str] = &[
    "Square, 1 : 1",
    "5 : 4",
    "4 : 3",
    "3 : 2",
    "16 : 9",
    "Another",
];
const PLACES: &[&str] = &[
    "Top left",
    "Top",
    "Top right",
    "Left",
    "Middle",
    "Right",
    "Bottom left",
    "Bottom",
    "Bottom right",
];
const ROOM: &[&str] = &["A colour", "The photo, blurred", "Clear"];
const CORNERS: &[&str] = &["Cut them off", "A colour", "The photo, blurred", "Clear"];
const CURVES: &[&str] = &[
    "More contrast",
    "Less contrast",
    "Lighter",
    "Darker",
    "Faded blacks",
    "Open the shadows",
];
/// The effects by the names the editor shows.
const EFFECTS: [&str; effects::ALL.len()] = {
    let mut names = [""; effects::ALL.len()];
    let mut i = 0;
    while i < names.len() {
        names[i] = effects::ALL[i].name();
        i += 1;
    }
    names
};

/// Every kind of step, in the menu's order.
pub const KINDS: &[Kind] = &[
    Kind {
        name: "size",
        title: "Resize",
        fields: &[
            choice(
                "how",
                "The new size",
                &[
                    "Longest side",
                    "Shortest side",
                    "Width",
                    "Height",
                    "Fit into a box",
                    "Exactly",
                    "Percent",
                ],
            ),
            measured("side", "Pixels", (16, 16_384), 2048, "px", 1)
                .only(|act| act.number("how") < 4),
            measured("width", "Width", (1, 16_384), 1920, "px", 1)
                .only(|act| matches!(act.number("how"), 4 | 5)),
            measured("height", "Height", (1, 16_384), 1080, "px", 1)
                .only(|act| matches!(act.number("how"), 4 | 5)),
            measured("percent", "Of each side", (1, 400), 50, "%", 1)
                .only(|act| act.number("how") == 6),
            tick("grow", "Make smaller photos larger too", false).only(|act| act.number("how") < 5),
        ],
        says: |act| {
            let how = act.chosen("how");
            match act.number("how") {
                4 | 5 => format!("{how}, {} × {}", act.number("width"), act.number("height")),
                6 => format!("{} %", act.number("percent")),
                _ => format!("{how} {}", act.number("side")),
            }
        },
        make: size,
    },
    Kind {
        name: "turn",
        title: "Rotate",
        fields: &[choice("way", "Rotate", &["Right", "By 180°", "Left"])],
        says: |act| act.chosen("way").into(),
        make: |act, _| {
            Ok(vec![Step::Turn(match act.number("way") {
                1 => Turn::Half,
                2 => Turn::Left,
                _ => Turn::Right,
            })])
        },
    },
    Kind {
        name: "angle",
        title: "Rotate by an angle",
        fields: &[
            measured("angle", "Clockwise", (-1800, 1800), 0, "°", 10),
            choice("behind", "The empty corners", CORNERS),
            colour("colour", "Colour", "#FFFFFF").only(|act| act.number("behind") == 1),
        ],
        says: |act| {
            format!(
                "{}°, {}",
                shown(act.number("angle"), 10),
                small(act.chosen("behind"))
            )
        },
        make: angle,
    },
    Kind {
        name: "flip",
        title: "Flip",
        fields: &[choice("way", "Flip", &["Left to right", "Upside down"])],
        says: |act| act.chosen("way").into(),
        make: |act, _| {
            Ok(vec![Step::Flip(if act.number("way") == 1 {
                Axis::Vertical
            } else {
                Axis::Horizontal
            })])
        },
    },
    Kind {
        name: "canvas",
        title: "Shape",
        fields: &[
            choice("shape", "Width to height", SHAPES),
            number("across", "Width", (1, 100), 2).only(|act| act.number("shape") == 5),
            number("down", "Height", (1, 100), 1).only(|act| act.number("shape") == 5),
            tick("upright", "The other way round for upright photos", true)
                .only(|act| act.number("shape") != 0),
            choice(
                "how",
                "To get there",
                &["Cut the photo", "Add room round it"],
            ),
            choice("behind", "The room shows", ROOM).only(|act| act.number("how") == 1),
            colour("colour", "Colour", "#FFFFFF")
                .only(|act| act.number("how") == 1 && act.number("behind") == 0),
        ],
        says: |act| {
            let shape = match act.number("shape") {
                5 => format!("{} : {}", act.number("across"), act.number("down")),
                _ => act.chosen("shape").to_owned(),
            };
            format!("{shape}, {}", small(act.chosen("how")))
        },
        make: canvas,
    },
    Kind {
        name: "frame",
        title: "Frame",
        fields: &[
            measured("width", "Of the shorter side", (1, 500), 30, "%", 10),
            choice("behind", "The frame shows", ROOM),
            colour("colour", "Colour", "#FFFFFF").only(|act| act.number("behind") == 0),
        ],
        says: |act| {
            format!(
                "{} %, {}",
                shown(act.number("width"), 10),
                small(act.chosen("behind"))
            )
        },
        make: |act, now| {
            let shorter = now.full.0.min(now.full.1);
            let share = u64::from(act.number("width").unsigned_abs());
            let side = u32::try_from((u64::from(shorter) * share + 500) / 1000).unwrap_or(1);
            Ok(vec![Step::Pad([side.max(1); 4], behind(act)?)])
        },
    },
    Kind {
        name: "borders",
        title: "Cut off even borders",
        fields: &[number("tolerance", "How uneven they may be", (0, 100), 24)],
        says: |act| format!("up to {}", act.number("tolerance")),
        make: |act, now| {
            let tolerance = u8::try_from(act.number("tolerance")).unwrap_or(24);
            let (width, height) = (now.image.width(), now.image.height());
            Ok(edit::inside_border(now.image, tolerance)
                .and_then(|rect| Area::from_pixels(rect, width, height))
                .map(Step::Crop)
                .into_iter()
                .collect())
        },
    },
    #[cfg(feature = "subject")]
    Kind {
        name: "background",
        title: "Remove background",
        fields: &[
            choice(
                "model",
                "The model that looks",
                &["Quick", "People", "Best"],
            ),
            choice(
                "behind",
                "In its place",
                &["Nothing, clear", "A colour", "The background, blurred"],
            ),
            tick("trim", "Trim the photo to the subject", false)
                .only(|act| act.number("behind") == 0),
            colour("colour", "Colour", "#FFFFFF").only(|act| act.number("behind") == 1),
            number("blur", "How blurred", (1, 100), 40).only(|act| act.number("behind") == 2),
        ],
        says: |act| format!("{}, {}", act.chosen("model"), small(act.chosen("behind"))),
        make: background,
    },
    Kind {
        name: "auto",
        title: "Auto level",
        fields: &[],
        says: |_| "Stretches each colour".into(),
        make: |_, _| Ok(vec![Step::AutoLevel]),
    },
    Kind {
        name: "light",
        title: "Light and colour",
        fields: &[
            measured("exposure", "Exposure", (-300, 300), 0, "stops", 100),
            number("brightness", "Brightness", (-100, 100), 0),
            number("contrast", "Contrast", (-100, 100), 0),
            number("highlights", "Highlights", (-100, 100), 0),
            number("shadows", "Shadows", (-100, 100), 0),
            measured("gamma", "Gamma", (20, 300), 100, "", 100),
            number("temperature", "Temperature", (-100, 100), 0),
            number("tint", "Tint", (-100, 100), 0),
            number("vibrance", "Vibrance", (-100, 100), 0),
            number("saturation", "Saturation", (-100, 100), 0),
        ],
        says: |act| {
            let changed: Vec<_> = act
                .kind
                .fields
                .iter()
                .enumerate()
                .filter(|(place, field)| {
                    let now = act.value(*place);
                    matches!(&field.what, What::Number { start, .. }
                        if now != Some(&super::Value::Number(*start)))
                })
                .map(|(_, field)| small(field.label))
                .collect();
            match changed.len() {
                0 => "Nothing changed yet".into(),
                1..=3 => changed.join(", "),
                many => format!("{many} settings"),
            }
        },
        make: |act, _| {
            let settings = Adjust {
                brightness: act.number("brightness"),
                contrast: act.number("contrast"),
                saturation: act.number("saturation"),
                gamma: act.number("gamma"),
                exposure: act.number("exposure"),
                highlights: act.number("highlights"),
                shadows: act.number("shadows"),
                temperature: act.number("temperature"),
                tint: act.number("tint"),
                vibrance: act.number("vibrance"),
                ..Adjust::default()
            };
            Ok(some(
                (!settings.is_neutral()).then_some(Step::Adjust(settings)),
            ))
        },
    },
    Kind {
        name: "levels",
        title: "Levels",
        fields: &[
            choice("channel", "Of", &["All colours", "Red", "Green", "Blue"]),
            number("black", "Black point", (0, 254), 0),
            number("white", "White point", (1, 255), 255),
            measured("gamma", "Middle tones", (10, 500), 100, "", 100),
            number("out-black", "Darkest result", (0, 255), 0),
            number("out-white", "Lightest result", (0, 255), 255),
        ],
        says: |act| {
            format!(
                "{} to {}, middle {}",
                act.number("black"),
                act.number("white"),
                shown(act.number("gamma"), 100)
            )
        },
        make: |act, _| {
            let byte = |key| u8::try_from(act.number(key)).unwrap_or(0);
            let levels = Levels {
                channel: byte("channel"),
                black: byte("black"),
                white: byte("white"),
                gamma: u16::try_from(act.number("gamma")).unwrap_or(100),
                out_black: byte("out-black"),
                out_white: byte("out-white"),
            };
            Ok(some((!levels.is_neutral()).then_some(Step::Levels(levels))))
        },
    },
    Kind {
        name: "curve",
        title: "Curve",
        fields: &[
            choice("curve", "Curve", CURVES),
            number("amount", "Strength", (1, 100), 50),
        ],
        says: |act| format!("{}, {} %", act.chosen("curve"), act.number("amount")),
        make: |act, _| {
            // What a whole strength moves each point by.
            let moves: &[(i32, i32)] = match act.number("curve") {
                1 => &[(0, 0), (64, 40), (192, -40), (255, 0)],
                2 => &[(0, 0), (112, 60), (255, 0)],
                3 => &[(0, 0), (144, -60), (255, 0)],
                4 => &[(0, 80), (64, 30), (128, 0), (255, -20)],
                5 => &[(0, 0), (48, 50), (128, 20), (255, 0)],
                _ => &[(0, 0), (64, -40), (192, 40), (255, 0)],
            };
            let amount = act.number("amount");
            let points: Vec<(u8, u8)> = moves
                .iter()
                .map(|(x, by)| {
                    let y = (x + by * amount / 100).clamp(0, 255);
                    (
                        u8::try_from(*x).unwrap_or(u8::MAX),
                        u8::try_from(y).unwrap_or(u8::MAX),
                    )
                })
                .collect();
            Ok(vec![Step::Curves(Curve::new(0, &points))])
        },
    },
    Kind {
        name: "filter",
        title: "Filter",
        fields: &[choice(
            "filter",
            "Filter",
            &["Black and white", "Sepia", "Warm", "Cool", "Negative"],
        )],
        says: |act| act.chosen("filter").into(),
        make: |act, _| {
            Ok(some(
                Filter::from_index(act.number("filter")).map(Step::Filter),
            ))
        },
    },
    Kind {
        name: "effect",
        title: "Effect",
        fields: &[
            choice("effect", "Effect", &EFFECTS),
            number("strength", "Strength", (1, 100), 60),
            number("size", "Size", (1, 100), effects::SIZE as i32)
                .only(|act| Effect::from_index(act.number("effect")).is_some_and(Effect::sized)),
        ],
        says: |act| format!("{}, {} %", act.chosen("effect"), act.number("strength")),
        make: |act, _| {
            let part = |key| u8::try_from(act.number(key)).unwrap_or(50);
            Ok(some(Effect::from_index(act.number("effect")).map(
                |effect| {
                    let size = if effect.sized() {
                        part("size")
                    } else {
                        effects::SIZE
                    };
                    Step::Effect(effect, part("strength"), size)
                },
            )))
        },
    },
    Kind {
        name: "sharpen",
        title: "Sharpen",
        fields: &[number("strength", "Strength", (1, 100), 30)],
        says: |act| format!("{} %", act.number("strength")),
        make: |act, _| {
            Ok(vec![Step::Adjust(Adjust {
                sharpen: act.number("strength"),
                ..Adjust::default()
            })])
        },
    },
    Kind {
        name: "colour",
        title: "Replace colour",
        fields: &[
            colour("from", "This colour", "#FFFFFF"),
            colour("to", "By this one", "#1E88E5"),
            number("tolerance", "And its near shades", (0, 100), 25),
            tick("shading", "Keep light and dark", true),
        ],
        says: |act| format!("{} by {}", act.text("from"), act.text("to")),
        make: |act, _| {
            Ok(vec![Step::Replace(Replace {
                from: act.colour("from")?,
                to: act.colour("to")?,
                tolerance: u8::try_from(act.number("tolerance")).unwrap_or(25),
                keep_shading: act.ticked("shading"),
            })])
        },
    },
    Kind {
        name: "text",
        title: "Text or watermark",
        fields: &[
            Field {
                what: What::Text("", "© {year} Your name, or {date}", true),
                ..text("text", "Text", "", "")
            },
            choice("place", "Place", PLACES),
            measured("size", "Height of the letters", (1, 500), 40, "%", 10),
            colour("colour", "Colour", "#FFFFFF"),
            measured("opacity", "Strength", (1, 100), 60, "%", 1),
            tick("shadow", "A soft shadow", true),
        ],
        says: |act| match act.text("text").lines().next().unwrap_or_default() {
            "" => "No text yet".into(),
            line if line.chars().count() > 28 => {
                format!("{}…", line.chars().take(27).collect::<String>())
            }
            line => line.into(),
        },
        make: |act, now| {
            let words = (now.about.words)(act.text("text"));
            // A mark of the date alone leaves a photo without one as it is.
            if words.trim().is_empty() && !act.text("text").trim().is_empty() {
                return Ok(Vec::new());
            }
            let mark = TextMark {
                text: words,
                size: act.number("size").unsigned_abs() * 1000,
                colour: act.colour("colour")?,
                opacity: u8::try_from(act.number("opacity")).unwrap_or(100),
                place: u8::try_from(act.number("place")).unwrap_or(8),
                at: None,
                shadow: act.ticked("shadow"),
                style: Style::default(),
                font: (now.about.font)()?,
                face: 0,
            };
            Ok(vec![Step::Text(Arc::new(mark.checked()?))])
        },
    },
    Kind {
        name: "flatten",
        title: "Clear parts on a colour",
        fields: &[colour("colour", "Colour", "#FFFFFF")],
        says: |act| act.text("colour").into(),
        make: |act, now| {
            let clear = now.image.color().has_alpha();
            Ok(some(clear.then_some(Step::Flatten(act.colour("colour")?))))
        },
    },
    Kind {
        name: "dpi",
        title: "Set DPI",
        fields: &[measured("dpi", "Dots per inch", (1, 9999), 300, "DPI", 1)],
        says: |act| format!("{} DPI", act.number("dpi")),
        make: |act, _| {
            Ok(some(
                u16::try_from(act.number("dpi")).ok().map(Step::Resolution),
            ))
        },
    },
];

/// Whether the output is written in this format: 0 as the photo, then as the choices go.
fn written(act: &Act, formats: &[i32]) -> bool {
    formats.contains(&act.number("format"))
}

/// What is written of each photo, and under which name.
pub static OUTPUT: Kind = Kind {
    name: "output",
    title: "Files",
    fields: &[
        choice(
            "format",
            "Format",
            &["As the photo", "JPEG", "PNG", "WebP", "TIFF", "GIF", "BMP"],
        ),
        choice(
            "limit",
            "Size of a file",
            &["Best", "No larger than", "Smaller by"],
        ),
        number("quality", "Quality of a JPEG", (1, 100), 92)
            .only(|act| act.number("limit") == 0 && written(act, &[0, 1])),
        measured("most", "No larger than", (1, 65_536), 500, "KB", 1)
            .only(|act| act.number("limit") == 1),
        measured("less", "Smaller by", (1, 99), 50, "%", 1).only(|act| act.number("limit") == 2),
        choice(
            "compression",
            "Compress a PNG",
            &["Balanced", "Fast", "Smallest"],
        )
        .only(|act| act.number("limit") == 0 && written(act, &[0, 2])),
        text("name", "Name", "{name}", "{name}, {n}, {date}, {folder}"),
        number("first", "The first number", (0, 999_999), 1)
            .only(|act| act.text("name").contains("{n}")),
        number("digits", "Digits of a number", (1, 9), 3)
            .only(|act| act.text("name").contains("{n}")),
        tick("camera", "Keep the date and the camera", true),
        tick("author", "Keep the author and ©", false),
        tick("place", "Keep the place (GPS)", false),
        tick("tags", "Keep the tags and the caption", false),
        tick("profile", "Keep the colour profile", true),
    ],
    says: |act| {
        let size = match act.number("limit") {
            1 => format!(", up to {} KB", act.number("most")),
            2 => format!(", {} % smaller", act.number("less")),
            _ if act.number("format") == 1 => format!(", quality {}", act.number("quality")),
            _ => String::new(),
        };
        format!("{}{size}", act.chosen("format"))
    },
    make: |_, _| Ok(Vec::new()),
};

fn some(step: Option<Step>) -> Vec<Step> {
    step.into_iter().collect()
}

fn size(act: &Act, now: &Now<'_>) -> Result<Vec<Step>, String> {
    let (width, height) = now.full;
    let given = |key| act.number(key).unsigned_abs().max(1);
    let wide = |w: u32| (w, edit::keep_ratio(width, height, w));
    let high = |h: u32| (edit::keep_ratio(height, width, h), h);
    let side = given("side");
    let (w, h) = match act.number("how") {
        0 if width >= height => wide(side),
        0 => high(side),
        1 if width >= height => high(side),
        1 | 2 => wide(side),
        3 => high(side),
        4 => {
            let (box_w, box_h) = (given("width"), given("height"));
            let (w, h) = wide(box_w);
            if h <= box_h { (w, h) } else { high(box_h) }
        }
        5 => (given("width"), given("height")),
        _ => {
            let percent = f64::from(act.number("percent"));
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a side of a photo, at most four times as long"
            )]
            let part = |side: u32| ((f64::from(side) * percent / 100.0).round() as u32).max(1);
            (part(width), part(height))
        }
    };
    let grows = w > width || h > height;
    if (w, h) == (width, height) || grows && act.number("how") < 5 && !act.ticked("grow") {
        return Ok(Vec::new());
    }
    if grows {
        edit::check_size(w, h)?;
    }
    Ok(vec![Step::Resize(w, h)])
}

fn angle(act: &Act, _: &Now<'_>) -> Result<Vec<Step>, String> {
    let tenths = i16::try_from(act.number("angle")).unwrap_or(0);
    if tenths == 0 {
        return Ok(Vec::new());
    }
    if act.number("behind") != 0 && tenths % 900 != 0 {
        return Ok(vec![Step::TurnWhole(tenths, behind(act)?)]);
    }
    // Whole quarters first, and the rest cut to the largest area inside.
    let quarters = (f64::from(tenths) / 900.0).round();
    #[expect(clippy::cast_possible_truncation, reason = "from −2 to 2")]
    let quarters = quarters as i16;
    let mut steps = some(match quarters {
        1 => Some(Step::Turn(Turn::Right)),
        -1 => Some(Step::Turn(Turn::Left)),
        2 | -2 => Some(Step::Turn(Turn::Half)),
        _ => None,
    });
    let rest = tenths - quarters * 900;
    if rest != 0 {
        steps.push(Step::Straighten(rest));
    }
    Ok(steps)
}

fn canvas(act: &Act, now: &Now<'_>) -> Result<Vec<Step>, String> {
    let (width, height) = now.full;
    let (across, down) = match act.number("shape") {
        0 => (1, 1),
        1 => (5, 4),
        2 => (4, 3),
        3 => (3, 2),
        4 => (16, 9),
        _ => (
            act.number("across").unsigned_abs().max(1),
            act.number("down").unsigned_abs().max(1),
        ),
    };
    let (across, down) = if act.ticked("upright") && height > width {
        (across.min(down), across.max(down))
    } else {
        (across, down)
    };
    let (w, h, a, d) = (
        u64::from(width),
        u64::from(height),
        u64::from(across),
        u64::from(down),
    );
    let whole = |length: u64| u32::try_from(length.max(1)).unwrap_or(u32::MAX);
    // The photo is wider than the shape, or as wide.
    let wider = w * d >= h * a;
    if act.number("how") == 0 {
        let (new_w, new_h) = if wider {
            (whole(h * a / d).min(width), height)
        } else {
            (width, whole(w * d / a).min(height))
        };
        if (new_w, new_h) == (width, height) {
            return Ok(Vec::new());
        }
        let rect = edit::Rect {
            x: (width - new_w) / 2,
            y: (height - new_h) / 2,
            w: new_w,
            h: new_h,
        };
        return Ok(some(Area::from_pixels(rect, width, height).map(Step::Crop)));
    }
    let (more_w, more_h) = if wider {
        (0, whole((w * d).div_ceil(a)).saturating_sub(height))
    } else {
        (whole((h * a).div_ceil(d)).saturating_sub(width), 0)
    };
    if (more_w, more_h) == (0, 0) {
        return Ok(Vec::new());
    }
    let (left, top) = (more_w / 2, more_h / 2);
    Ok(vec![Step::Pad(
        [left, top, more_w - left, more_h - top],
        behind(act)?,
    )])
}

#[cfg(feature = "subject")]
fn background(act: &Act, now: &Now<'_>) -> Result<Vec<Step>, String> {
    let (most_w, most_h) = LOOKED_AT;
    let photo = if now.image.width() > most_w || now.image.height() > most_h {
        now.image.thumbnail(most_w, most_h).to_rgb8()
    } else {
        now.image.to_rgb8()
    };
    let mask = (now.about.subject)(act.number("model"), &photo)?;
    let found = Found::new(mask).ok_or("No subject was found.")?;
    let blurred = act.number("behind") == 2;
    let selection = Arc::new(Selection {
        outline: Outline::Found(Arc::new(found)),
        feather: 0,
        invert: blurred,
    });
    Ok(match act.number("behind") {
        0 => vec![Step::CutOut(selection, act.ticked("trim"))],
        1 => vec![
            Step::CutOut(selection, false),
            Step::Flatten(act.colour("colour")?),
        ],
        _ => {
            let strength = u8::try_from(act.number("blur")).unwrap_or(40);
            vec![Step::Hide(selection, Hide::Blur, strength)]
        }
    })
}
