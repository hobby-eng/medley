//! Image: turns and flips, the editor's tools, colour adjustments and filters, and the desktop
//! background. A quick step opens the editor with that step done.
use super::keys::{Key, ctrl, ctrl_shift};
use super::{Command, Entry, Help, Needs, System, video, viewer_photo, with_photo};
use slint::ComponentHandle;

// The editor's tools as `Main.edit-tool` numbers them.
const TOOL_CROP: i32 = 0;
const TOOL_RESIZE: i32 = 2;
const TOOL_COLOURS: i32 = 3;
const TOOL_RED_EYE: i32 = 4;
pub(super) const TOOL_CLEAN: i32 = 5;
const TOOL_EFFECTS: i32 = 6;
const TOOL_LEVELS: i32 = 7;
const TOOL_REPLACE: i32 = 8;
const TOOL_PERSPECTIVE: i32 = 9;
/// The editor's Text tool, as ui/editor.slint numbers it; the library reads its settings only
/// while it is open.
pub(crate) const TOOL_TEXT: i32 = 10;
/// The editor's Draw tool, where Add signature lays the signature.
pub(crate) const TOOL_DRAW: i32 = 11;
const TOOL_SELECT: i32 = 12;

/// A step of the editor done at once, as `Main.edit-step` numbers its kind and value: 0 a turn
/// (1 right, 2 half, 3 left), 1 a flip (0 horizontal, 1 vertical), 5 auto level, 6 a filter,
/// 7 a new order of the colours, 8 one channel as grey; 9 lays transparency on a colour, 10 an
/// effect, 11 the resolution in dots per inch.
macro_rules! quick {
    ($command:ident, $title:literal, $kind:literal, $value:literal, $keys:expr, $help:expr) => {
        Entry {
            keys: $keys,
            enabled: with_photo,
            run: |ui, _| ui.invoke_quick_edit($kind, $value),
            help: $help,
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// Quarter turns clockwise: a step of the editor on a photo, or how the videos chosen show.
macro_rules! turn {
    ($command:ident, $title:literal, $quarters:literal, $keys:expr, $help:expr) => {
        Entry {
            keys: $keys,
            enabled: with_photo,
            run: |ui, s| {
                if video(s) {
                    ui.invoke_turn_videos($quarters, false);
                } else {
                    ui.invoke_quick_edit(0, $quarters);
                }
            },
            help: $help,
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// A tool of the editor, opened on the photo.
macro_rules! tool {
    ($command:ident, $title:literal, $tool:expr, $keys:expr, $help:expr) => {
        Entry {
            keys: $keys,
            enabled: with_photo,
            run: |ui, _| ui.invoke_open_editor($tool),
            help: $help,
            ..Entry::new(Command::$command, $title)
        }
    };
}

const TURNS: Help = Help::Text(
    "Image or a photo's menu, Rotate and flip turns the photo left, right or by 180° or \
     mirrors it (Ctrl+L, Ctrl+R) in the editor; the photo changes only through Save. On a video, \
     or several marked ones, Rotate shows them turned at once, in the list and as they play, and \
     from then on, also after they are renamed or moved. Save then puts the turn into the files \
     without encoding them again, so nothing is lost: an MP4 or MOV changes only in the lines \
     that say how it is turned, and turning it back undoes it; an MKV or WebM is written again, \
     the file as it was going to the trash. Save as… writes turned copies; a kind that cannot \
     keep a turn, such as AVI or MPEG, becomes an MKV with the same picture and sound. MKV, \
     WebM and those copies need FFmpeg 6.1 or later, and some older players show them unturned.",
);
const ADJUSTS: Help = Help::Text(
    "Image, Adjust opens the editor's colours with a live preview: exposure in stops, which \
     keeps colours in proportion and rolls bright parts off instead of clipping them; \
     brightness and contrast; highlights and shadows, which recover a bright sky or open dark \
     faces; temperature and tint for the white balance; vibrance, which lifts dull colours more \
     than vivid ones; saturation, gamma and sharpening. Apply makes them one step. Auto level and \
     the filters Black and white, Sepia, Warm, Cool and Negative are there too.",
);

const CHANNELS: Help = Help::Text(
    "Image, Channels works on the photo's colour channels as editor steps, undone like any other. \
     Swap colours puts red, green and blue in another order, such as RGB to BGR, which mends a \
     photo whose red and blue were mixed up. Extract channel keeps one channel, red, green, blue \
     or the transparency, as a grey image. Remove alpha channel… lays a photo with transparency \
     on white, black or grey. Extract channel → Alpha and Remove alpha channel… are greyed out \
     when the photo has no transparency.",
);

/// A step of Channels: `kind` 7 swaps the colours, 8 extracts a channel.
macro_rules! channel {
    ($command:ident, $title:literal, $kind:literal, $value:literal) => {
        quick!(
            $command,
            $title,
            $kind,
            $value,
            &[],
            Help::With(Command::Channels)
        )
    };
}

/// A row of Image → Select: the editor's Select tool with the shape `$shape` chosen.
macro_rules! select {
    ($command:ident, $title:literal, $shape:literal) => {
        Entry {
            enabled: with_photo,
            run: |ui, _| ui.invoke_open_select($shape),
            help: Help::With(Command::Selection),
            ..Entry::new(Command::$command, $title)
        }
    };
}

pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        help: Help::Text(
            "Image, Select opens the editor's Select tool with a box, an ellipse, a freehand \
             lasso or a polygon: drag on the photo (Shift for a square or a circle), or for a \
             polygon click each corner and click the first again or double-click. Soft edge fades the outline's edge by up to a \
             tenth of the photo's shorter side, and Choose the outside turns the selection \
             round. Cut out keeps only the selection and makes the rest transparent, trimmed to \
             it unless you untick Trim; Fill selection lays a colour over it; Copy selection \
             puts the part on the clipboard with a transparent background. Blur and Squares \
             make the selection unreadable, as a face or a number plate, as much as Hide says; \
             the blur takes in nothing from beside it. Cut out, Fill, Blur and Squares are \
             steps that Undo takes back. Save a copy then suggests PNG, which keeps the \
             transparency as WebP and TIFF do; a JPEG puts white there. Pixels that are cut \
             away are cleared, not only hidden. On a photo of more than eight bits a channel, \
             Fill, Blur and Squares write their pixels at eight bits.",
        ),
        ..Entry::submenu(Command::Selection, "Select")
    },
    select!(SelectRectangle, "Rectangle", 0),
    select!(SelectEllipse, "Ellipse", 1),
    select!(SelectLasso, "Freehand lasso", 2),
    select!(SelectPolygon, "Polygon", 3),
    #[cfg(feature = "subject")]
    Entry {
        enabled: with_photo,
        run: |ui, _| ui.invoke_remove_background(),
        help: Help::Text(
            "Image, Select, Remove background finds what the photo shows and tells it apart from \
             what is behind it, on this computer: the editor's Select tool opens, the rest is \
             tinted red, and Cut out makes it transparent. Quick finds any subject in about a \
             second, People finds people with their hair, and Best finds any subject finely, in \
             about 20 seconds and with some 8 GB of memory; each is a model (U²-Net small, MODNet \
             and BiRefNet lite) that the button fetches the first time, checks and keeps in \
             ~/.local/share/medley/models. Nothing of the photo leaves the computer. To mend what \
             was found, choose Add or Take away and draw a box, an ellipse, a lasso or a polygon \
             on the photo; Undo the last change takes that back. Soft edge and Choose the outside \
             work as with any selection, and so do Fill, Blur, Squares and Copy selection: with \
             the outside chosen, Blur softens the background and leaves the subject sharp. The \
             model sees the photo at the size the editor shows it, so the edge on a much larger \
             photo is a few pixels soft.",
        ),
        ..Entry::new(Command::RemoveBackground, "Remove background")
    },
    tool!(
        CutOut,
        "Cut out…",
        TOOL_SELECT,
        &[],
        Help::Text(
            "Image, Cut out… opens the editor's Select tool: outline the part to keep and click \
             Cut out; the rest becomes transparent and the photo is trimmed to the part. Save \
             it as PNG, WebP or TIFF; a JPEG has no transparency. The original stays as it is."
        )
    ),
    tool!(
        Draw,
        "Draw",
        TOOL_DRAW,
        &[],
        Help::Text(
            "Image, Draw opens the editor's Draw tool: drag on the photo freehand with a pen \
             (smooth and even), a brush (soft edge), a pencil (hard edge) or a marker \
             (see-through), or draw a line, an arrow, a box or an ellipse, a box or an ellipse \
             as an outline, filled, or both, so what is under it is covered; in a colour, width \
             and opacity you choose. The eraser takes away the strokes it touches, the photo \
             under them staying. Each stroke is a step that Undo takes back, in the panel too. \
             What is drawn stays an object until the photo is turned, cropped or resized after \
             it: Select chooses a stroke with a click, then a drag moves it, a corner resizes \
             it, and Remove stroke takes it away, each a step of its own. Strokes join the \
             photo's pixels only when it is saved."
        )
    ),
    tool!(
        AddText,
        "Add text…",
        TOOL_TEXT,
        &[],
        Help::Text(
            "Image, Add text… opens the editor's Text tool: one line or several, in any font of \
             the system, bold, italic and underlined as you choose (bold and italic are made \
             when a family has no such face), its lines aligned left, centred, right or \
             justified; its size in the photo's pixels, its colour, opacity and a shadow. A \
             click on the photo places the text there and a drag on its box moves it, or a \
             corner, an edge or the middle holds it. It shows on the photo as you type; Apply \
             text makes it a step that Undo takes back, in the panel too. On a photo of more \
             than eight bits a channel, the pixels under the text are written at eight bits."
        )
    ),
    Entry {
        enabled: with_photo,
        run: |ui, _| ui.invoke_add_watermark(),
        help: Help::Text(
            "Image, Add watermark… opens the Text tool set for a watermark: small, white at 40 % \
             opacity in the bottom right corner, with © when no text was typed yet; change it \
             and Apply text as with Add text.",
        ),
        ..Entry::new(Command::AddWatermark, "Add watermark…")
    },
    Entry {
        enabled: with_photo,
        run: |ui, _| ui.invoke_add_signature(),
        help: Help::Text(
            "Image, Add signature opens your signatures to choose one, or the pad to draw one, \
             and Add to photo lays it on the photo as one stroke of the Draw tool, written as a \
             pen leaves it, at most a quarter of the photo wide and a sixth of it tall, in the \
             bottom right corner, chosen at once: drag it where it belongs, drag a corner to \
             make it larger or smaller, and Delete or Remove stroke takes it away, as any \
             stroke. It is a step that Undo takes back.",
        ),
        ..Entry::new(Command::AddSignature, "Add signature")
    },
    Entry {
        run: |ui, _| ui.invoke_show_signature(0),
        help: Help::Text(
            "Image, Signature… shows your signatures, up to five, each drawn as a pen leaves it: \
             rounded, thinner where the hand moved fast, tapering at both ends. Choose one to \
             change it, draw on the pad, choose its ink (black, blue, dark blue, red, green or \
             violet) and Keep changes, or Delete it; New draws another. Medley keeps them in \
             your account's own settings folder, a file only you can read, and never sends them \
             anywhere. Clear starts the pad again. Add signature lays one on a photo, and \
             the books, on a page of a PDF with Sign page….",
        ),
        ..Entry::new(Command::Signature, "Signature…")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: with_photo,
        run: |ui, _| ui.global::<System>().invoke_act(Command::EditMetadata),
        help: Help::Text(
            "Edit or a photo's menu, Edit metadata… changes a JPEG's or PNG's description, \
             author, copyright, date taken, keywords and place (latitude and longitude): Save \
             writes them into the photo itself, the file as it was going to the trash, and Save \
             as… into a new file where you choose, in the camera data and in XMP as the \
             Metadata Working Group pairs them, the image data byte for byte. The photo's own \
             XMP is updated and keeps every other property and language; the Camera data \
             (EXIF) tab edits the camera data on its own: those fields, then every camera data \
             value the file keeps (camera, lens, exposure, GPS and the rest) in every directory, \
             each in its own type (numbers, fractions such as 28/10, text, or bytes in \
             hexadecimal); the XMP tab does the same for XMP, every property with a value; Other \
             holds what is neither, the JPEG comment and PNG text. Each value that can be written \
             back whole can be changed (not the maker's notes or the thumbnail's), and the \
             fields and values changed are saved together. An \
             emptied camera data tag, comment or PNG text is taken out; an emptied XMP value \
             stays, empty. A value that does not read for its tag keeps the dialog open and says \
             why. IPTC data is kept as it is. Save beside the photo keeps the \
             fields in its sidecar, photo.jpg.xmp, the keywords as its tags, when Medley wrote that sidecar \
             or there is none. The camera maker's own notes are left out of what is \
             saved.",
        ),
        ..Entry::new(Command::EditMetadata, "Edit metadata…")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: with_photo,
        run: |ui, _| ui.global::<System>().invoke_act(Command::SplitScans),
        help: Help::Text(
            "Image, Scans, Split scanned photos… finds the photos laid on a scanner at once, as \
             the areas that differ from the lid's even colour, and writes each, with the \
             editor's edits, into a folder you choose as a new file named after the scan with \
             -part-1 and on; marks under 6 % of the scan's width or height count as dust. The \
             photos need space between them (photos laid edge to edge closer than 1.5 % of the \
             scan count as one) and must leave the scan's corners free; a photo \
             crossed by a band of the lid's colour may come out in pieces. The scan itself is \
             not changed.",
        ),
        ..Entry::new(Command::SplitScans, "Split scanned photos…")
    },
    tool!(
        Perspective,
        "Correct perspective…",
        TOOL_PERSPECTIVE,
        &[],
        Help::Text(
            "Image, Scans, Correct perspective… opens the editor's Perspective tool: drag each of \
             the four corners onto a corner of a page or picture shot at a slant, and Apply \
             perspective makes what is inside a straight rectangle, as long as its longer \
             sides. Undo takes it back."
        )
    ),
    tool!(
        Straighten,
        "Straighten…",
        1,
        &[],
        Help::Text(
            "Image, Scans, Straighten… opens the editor's Rotate tool, where the Straighten \
             slider turns the photo up to 45° either way in tenths of a degree, previewed as \
             you move it, and keeps the largest area of the same shape inside, so no corner is \
             empty; Apply straighten makes it a step that Undo takes back."
        )
    ),
    Entry {
        enabled: with_photo,
        run: |ui, _| ui.invoke_auto_crop(),
        help: Help::Text(
            "Image, Scans, Auto-crop borders… finds an even border around the photo, white, \
             black or grey as a scanner's lid or a frame leaves it, with dust and noise \
             allowed, and puts the editor's crop box inside it for a check; Apply crop cuts it, \
             and Undo takes it back.",
        ),
        ..Entry::new(Command::AutoCrop, "Auto-crop borders…")
    },
    Entry {
        enabled: with_photo,
        run: |ui, _| ui.invoke_show_dpi(),
        help: Help::Text(
            "Image, Set DPI… sets the resolution saved copies record, which sets their print \
             size; the pixels stay as they are, and Undo takes it back. Without it, a copy keeps \
             the resolution of its original, in JPEG and PNG.",
        ),
        ..Entry::new(Command::SetDpi, "Set DPI…")
    },
    tool!(
        ReplaceColour,
        "Replace colour…",
        TOOL_REPLACE,
        &[],
        Help::Text(
            "Image, Adjust, Replace colour… changes one colour of the photo and its near shades \
             to another: click the photo to pick it, or type it as #RRGGBB or three numbers as \
             Pixel info copies them, or click a colour's swatch for the colour panel, as in \
             every colour field of Medley: Simple holds the usual colours, Palette the whole \
             spectrum, a square of colourfulness and brightness beside a strip of hues. \
             Tolerance sets how far a shade may differ, from nearly that colour alone at 0. Keep \
             shading \
             moves each pixel's hue and keeps its light and dark; Flat colour paints the new \
             colour. Show what changes marks the pixels in pink; Apply makes it a step."
        )
    ),
    tool!(
        LevelsCurves,
        "Levels and curves…",
        TOOL_LEVELS,
        &[],
        Help::Text(
            "Image, Adjust, Levels and curves… opens the editor's levels over the histogram of \
             the photo: Input black and Input white set the values that become black and white, \
             Middle tones brightens or darkens what lies between, and Output black and Output \
             white narrow the result (the other way round, they invert it). Curves bends the \
             tones through up to sixteen points: a click adds one, a drag moves it, a double \
             click takes it out. Both work on red, green and blue together or on the one channel \
             the switch names, live in the preview; Apply, in either view, makes both steps, \
             after any colour sliders still open."
        )
    ),
    tool!(
        Effects,
        "Effects…",
        TOOL_EFFECTS,
        &[],
        Help::Text(
            "Image, Effects… opens the editor's effects with a preview of each on the photo: \
             Warmer, Cooler, Darker edges, Blurred edges, Vintage, Lomo, Infrared, Film grain, \
             Fade, Duotone, Pencil sketch, Pixelate, Tilt-shift, Halftone, Coloured edges, Oil \
             paint, Watercolour, Colour pencil and Raindrops. Click one to see it on the photo, \
             set its strength below and apply it; Oil paint, Watercolour and Colour pencil also take a Size for the brush or \
             stroke, and Raindrops an Amount and a Size for the drops. Each is one step that Undo \
             takes back. Effects work on photos of up to 50 megapixels."
        )
    ),
    Entry {
        enabled: with_photo,
        help: CHANNELS,
        ..Entry::submenu(Command::Channels, "Channels")
    },
    Entry {
        enabled: with_photo,
        help: Help::With(Command::Channels),
        ..Entry::submenu(Command::SwapColours, "Swap colours")
    },
    channel!(SwapRbg, "RGB to RBG", 7, 0),
    channel!(SwapBgr, "RGB to BGR", 7, 1),
    channel!(SwapBrg, "RGB to BRG", 7, 2),
    channel!(SwapGrb, "RGB to GRB", 7, 3),
    channel!(SwapGbr, "RGB to GBR", 7, 4),
    Entry {
        enabled: with_photo,
        help: Help::With(Command::Channels),
        ..Entry::submenu(Command::ExtractChannel, "Extract channel")
    },
    channel!(ChannelRed, "Red", 8, 0),
    channel!(ChannelGreen, "Green", 8, 1),
    channel!(ChannelBlue, "Blue", 8, 2),
    Entry {
        enabled: |s| with_photo(s) && s.state.alpha,
        ..channel!(ChannelAlpha, "Alpha", 8, 3)
    },
    Entry {
        enabled: |s| with_photo(s) && s.state.alpha,
        run: |ui, _| ui.invoke_show_flatten(),
        help: Help::With(Command::Channels),
        ..Entry::new(Command::RemoveAlpha, "Remove alpha channel…")
    },
    turn!(
        RotateLeft,
        "Rotate left",
        3,
        &[ctrl(Key::Letter('l'))],
        TURNS
    ),
    turn!(
        RotateRight,
        "Rotate right",
        1,
        &[ctrl(Key::Letter('r'))],
        Help::With(Command::RotateLeft)
    ),
    #[cfg(feature = "faces")]
    Entry {
        enabled: viewer_photo,
        run: |ui, _| ui.invoke_face_act(Command::RotateAuto),
        help: Help::Text(
            "Image, Rotate, Auto by content turns the photo so the faces in it stand upright, \
             judged on this computer by the face models (Tools, Face models…); a photo without \
             a face stays as it is. Save to keep the turn.",
        ),
        ..Entry::new(Command::RotateAuto, "Auto by content")
    },
    turn!(
        RotateHalf,
        "Rotate 180°",
        2,
        &[],
        Help::With(Command::RotateLeft)
    ),
    quick!(
        FlipHorizontal,
        "Flip horizontal",
        1,
        0,
        &[],
        Help::With(Command::RotateLeft)
    ),
    quick!(
        FlipVertical,
        "Flip vertical",
        1,
        1,
        &[],
        Help::With(Command::RotateLeft)
    ),
    Entry {
        help: Help::With(Command::Perspective),
        ..Entry::submenu(Command::Scans, "Scans")
    },
    Entry {
        help: Help::With(Command::Draw),
        ..Entry::submenu(Command::Drawing, "Draw and text")
    },
    Entry {
        help: Help::With(Command::RotateLeft),
        ..Entry::submenu(Command::Rotate, "Rotate and flip")
    },
    tool!(
        Crop,
        "Crop…",
        TOOL_CROP,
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
        &[ctrl_shift(Key::Letter('r'))],
        Help::Text("Image, Resize… opens the editor's resize, by pixels or by a percentage.")
    ),
    Entry {
        help: ADJUSTS,
        ..Entry::submenu(Command::Adjust, "Adjust")
    },
    tool!(
        Colours,
        "Brightness and contrast…",
        TOOL_COLOURS,
        &[],
        Help::With(Command::Adjust)
    ),
    tool!(
        Exposure,
        "Exposure…",
        TOOL_COLOURS,
        &[],
        Help::With(Command::Adjust)
    ),
    tool!(
        HighlightsShadows,
        "Highlights and shadows…",
        TOOL_COLOURS,
        &[],
        Help::With(Command::Adjust)
    ),
    tool!(
        WhiteBalance,
        "White balance…",
        TOOL_COLOURS,
        &[],
        Help::With(Command::Adjust)
    ),
    tool!(
        Vibrance,
        "Vibrance…",
        TOOL_COLOURS,
        &[],
        Help::With(Command::Adjust)
    ),
    tool!(
        Saturation,
        "Saturation…",
        TOOL_COLOURS,
        &[],
        Help::With(Command::Adjust)
    ),
    tool!(
        Gamma,
        "Gamma…",
        TOOL_COLOURS,
        &[],
        Help::With(Command::Adjust)
    ),
    tool!(
        Sharpen,
        "Sharpen…",
        TOOL_COLOURS,
        &[],
        Help::With(Command::Adjust)
    ),
    quick!(
        AutoLevel,
        "Auto level",
        5,
        0,
        &[],
        Help::With(Command::Adjust)
    ),
    quick!(
        FilterMono,
        "Black and white",
        6,
        0,
        &[],
        Help::With(Command::Adjust)
    ),
    quick!(FilterSepia, "Sepia", 6, 1, &[], Help::With(Command::Adjust)),
    quick!(FilterWarm, "Warm", 6, 2, &[], Help::With(Command::Adjust)),
    quick!(FilterCool, "Cool", 6, 3, &[], Help::With(Command::Adjust)),
    quick!(
        FilterNegative,
        "Negative",
        6,
        4,
        &[],
        Help::With(Command::Adjust)
    ),
    tool!(
        RedEye,
        "Remove red eye…",
        TOOL_RED_EYE,
        &[],
        Help::Text(
            "Image, Remove red eye… opens the editor's red-eye tool: drag a box over an eye to \
             take the red out of it."
        )
    ),
    Entry {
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
