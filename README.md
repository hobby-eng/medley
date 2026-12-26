# Medley

> [!WARNING]
> Medley is a beta, not a production release. Edits, conversions and StegoCode output are always
> saved as new files, but keep copies of anything you cannot afford to lose.

One open-source app to view, edit and organize photos, video, music, books and documents, with
batch tools, metadata editing, offline AI and OCR plugins, cloud sync, and built-in steganography
powered by StegoCode.

Today the beta covers photos: it browses folders of any size, shows photos in several views,
reads their metadata, edits them, keeps albums and collections, and saves or converts copies. It
also includes the [StegoCode](https://github.com/hobby-eng/stegocode) workspace for hiding
encrypted text or files in JPEG photos, a map of where photos were taken, a music player, a
reading mode for books and, where FFmpeg is installed, video played in Preview with its sound
(Play or Space, Pause, a bar to go elsewhere, Stop); chosen alone in the list, it plays without
sound in its thumbnail after a second. Rotate shows videos turned, one or many at once, and Save
puts the turn into the files without encoding them again. Other video editing, documents, the plugins and
cloud sync follow the [Roadmap](docs/ROADMAP.md).

[Features](docs/FEATURES.md) · [Architecture](docs/ARCHITECTURE.md) · [Roadmap](docs/ROADMAP.md) ·
[Run on Linux](#run-on-linux)

| Feature                                         | What it does                                                                           |
| ----------------------------------------------- | -------------------------------------------------------------------------------------- |
| [Browsing](#browsing-and-views)                 | Folder tree, grid, list, table, large preview, full screen and slideshow.              |
| [Organizing](#organizing)                       | Two-level sorting, grouping by date or folder, search, filters, selection, duplicates. |
| [Albums and favorites](#albums-and-favorites)   | Albums, collections and a star for favorites; files stay where they are.               |
| [Editing](#editing)                             | Crop, rotate, flip, resize, colours, sharpening, filters, red eye and auto level.      |
| [Saving and converting](#saving-and-converting) | Copies in JPEG, PNG, WebP, TIFF, GIF or BMP, one photo or the whole list.              |
| [Files](#files)                                 | Rename by pattern, clean metadata, open with other programs, show in the file manager. |
| [StegoCode](#stegocode)                         | The full StegoCode workspace: hide and recover a secret in one or several JPEGs.       |

## Run on Linux

Cargo takes [StegoCode](https://github.com/hobby-eng/stegocode) and
[Stego Core](https://github.com/hobby-eng/stego-core) from GitHub at the exact commits that
`Cargo.toml` names, so the first build needs the network once. `rust-toolchain.toml` selects
Rust 1.100.1:

```sh
git clone https://github.com/hobby-eng/medley
cd medley
cargo run --locked --release
```

A build without StegoCode leaves out StegoCode, Stego Core and Secret Protection Core and every
row and key that would open StegoCode; it is a viewer and editor alone:

```sh
cargo run --locked --release --no-default-features
```

Paths given after `--` open in the viewer. File dialogs need Zenity. Open with, Open containing
folder and moving copies to the trash need `gio` and `gdbus` from GLib, which every GNOME and KDE
desktop has. Medley compiles for Windows and macOS, where the system features (file dialogs,
Open with, the trash, Send to, the desktop background) have no backend yet and their menu rows
are hidden; those builds have not been run yet. Each push is built and tested on GitHub for
Linux (x86-64 and ARM), Windows and macOS (Apple silicon and Intel), its programs kept as
artifacts; `scripts/cross-check.sh` lints all of them from Linux before a push.

Releases are planned in two forms for each system. The installer adds Medley to the system with a
menu entry and lets you choose it as the default viewer for photos. The portable version runs from
any folder without installing anything. On Linux that means distribution packages next to the
AppImage; the [roadmap](docs/ROADMAP.md#6-desktop-distribution) lists them.

## Browsing and views

Open a folder with **Ctrl+O** or drop one on the window. Its photos appear as a grid, a list, a
table, one large photo above a filmstrip, or large tiles (**Ctrl+1** to **Ctrl+5**). The folder
tree on the left shows the folders above and inside the open one (**F9** hides it); the details
panel on the right shows the size, format, date taken, camera make and model, GPS latitude and
longitude, artist, copyright and comments; the exposure time, aperture, ISO, exposure bias, flash,
focal length, lens, orientation, software and the file structure sit under More details, which
folds away with its + and − (**Ctrl+I** hides the panel). The View
menu also hides the search bar, the toolbar, the filmstrip and the status bar; Medley remembers
them. **Properties…** (**Alt+Enter**) shows every fact of the file in one window, with its dates,
permissions, owner, coding and colour profile; a click on a value copies it.

The large photo fits the window or shows every pixel (**F**, **1**, **Ctrl+=**, **Ctrl+−**).
Photos up to 40 megapixels show at full resolution, larger ones at 4K size. **F11** shows the photo
full screen and **F5** starts a slideshow; **Space** pauses it and the arrow keys move through the
photos. **Open file…** shows a single photo in a window of its own and leaves the open folder as
it is. **F1** opens the manual and **Ctrl+F1** lists every key; the menus show the keys of their
commands.

Medley reads JPEG, PNG, WebP, TIFF, GIF and BMP, and shows icons (ICO), TGA pictures, SVG
drawings (drawn by resvg; a picture they name outside the file is never read), Photoshop
files (PSD and PSB) by the merged picture Photoshop keeps beside the layers, HEIF pictures from
phones (HEIC) and AVIF through FFmpeg 7.1 or newer where it is installed, DICOM scans by their
first frame (Medley is a viewer and an organizer, not a medical device), fonts (TTF, OTF and TTC)
by a sheet of their letters, and camera raw files (CR2, CR3, NEF, ARW, DNG, ORF, RW2, RAF, PEF and others) by the preview the camera keeps
in them, with the camera's facts; Medley does not develop raw data, and a raw file is never
written. Medical volumes, NIfTI (`.nii`, `.nii.gz`), NRRD (`.nrrd`, `.nhdr`) and MetaImage
(`.mha`, `.mhd`), show their middle slice first, every slice in the brightness the middle one
sets; a build without the `medical` option leaves them out. A TIFF of many pages, an animated GIF,
PNG or WebP, a DICOM file of many frames and a medical volume step through them with Page Down
and Page Up, the wheel or the buttons over the photo, which also play them (Space): an animation
as soon as it shows large, a scan when asked. View, Scan contrast shows a grey scan as its file
says, over its whole range, in the window of bone, lung, brain or soft tissue for a CT, or as you
drag it. View, Three planes cuts a volume, or the files of a DICOM series beside the one chosen,
from below, from the front and from the side through one place, one slice or a thickness by its
brightest (MIP), darkest or mean values, and shows the whole scan seen through from any side.
Tools, Measure and mark draws lengths, angles and
areas over the photo, in millimetres, centimetres or inches where a scan or a volume says how large
its pixels are, and otherwise in pixels or in a scale you set, and arrows and notes; what you draw
stays with Medley, not in the file, and shows again with the photo. It is no tool for diagnosis.
File, Import from hospital disc lists the studies of a disc or a folder and copies those you tick
into a folder of yours; Image, Copy without patient data writes a DICOM file, or many, without the
names, dates and numbers of the patient, with boxes painted over what is written in the picture
itself, as DICOM, PNG, JPEG, GIF or MP4. Settings can add the patient, the study, the series, the
scan type and the body part to Sort by, Group by and the filter bar, and Library, Albums by patient
makes an album of each patient. A folder may hold any number of photos: only
the photos in view are drawn, their thumbnails are made first on several threads, and thumbnails
a few screens away are dropped from memory. Settings can keep thumbnails in the shared cache,
`~/.cache/thumbnails`, which other photo programs on Linux use too, so a folder opens quickly the
next time; the cache is off unless you turn it on. JPEG photos are decoded at full size for their
thumbnails: the JPEG decoder Medley uses has no reduced-size decoding.

## Organizing

Photos sort by name, date taken, date modified, file size, format, path, pixel size, orientation
or aspect ratio, from the Sort button, the View menu or the table headers, from the lowest value
or from the highest; **If equal, by** orders photos that are equal in the first order by a second one.
They group under headings by year, month, day or folder. The search field (**Ctrl+F**) finds names
and tags, and the filter bar (**Ctrl+Shift+F**) narrows the list to a tag, a format, a shape, a
range of dates and a range of file sizes, all together with the search; **View → Clear filters**
empties the search and every filter. Tags and a caption (**Ctrl+T**) are kept beside each photo in
a sidecar file, `photo.jpg.xmp`, which digiKam and darktable read too; the photo itself never
changes.

**Ctrl+click** adds a photo to the selection or takes it out, **Shift+click** selects the run
from the photo clicked before, **Ctrl+A** selects every photo shown, **Ctrl+Shift+I** inverts the
selection and **Esc** clears it; the Edit menu has the same commands, and a search that hides a
photo takes it out of the selection. Converting, renaming, finding duplicates and tags act on the
selected photos; without a selection, tags act on the current photo and the others on every photo
shown.

**Tools → Duplicates → Find exact duplicates** compares the bytes of the listed photos and shows
only the sets of identical files. **Move extra copies to trash…** keeps the copy with the shortest
name in each set and moves the others to the desktop trash, from where they can be restored.

## Albums and favorites

An album lists photos wherever they are: adding a photo to an album never moves or copies the
file. Right-click one or several photos and choose **Add to album**, then a collection and an album
in it, an album that stands alone, or **New album…**. Albums carry categories, which work like tags
for albums, and a collection holds albums. **Move files to folder…** in the same menu moves the
files themselves, after a list of every move; a name that is taken in the folder is never replaced.

The star (**.** or **Add to favorites** in the context menu) puts photos into **Favorites**, a
collection every Medley has, whose albums are its categories: Travel, Family and Nature at first,
and more with **New category…**. **All favorites** shows every photo with a star.

The **Browse** menu lists the albums (sorted by name, date made, folder or category), the
collections, the tags or the dates of the listed photos, a tree of years, months and days, in place
of the photos (**Alt+1** to **Alt+5**); a click shows the photos of a row. The Collections panel on
the left (**F8**) lists Favorites, the collections and the albums.

Medley keeps each album and each collection as a small text file in `~/.local/share/medley`,
readable only by your account; nothing is written into the photos. Renames and moves made in
Medley update the albums. A photo moved elsewhere shows as missing, and **Library → Find missing
photos…** finds it again by its name and size in a folder you choose.

## Editing

**Edit photo…** (**Ctrl+E**) opens the editor. Its tools crop with free or fixed aspect ratios,
turn and mirror, resize, adjust brightness, contrast, saturation, gamma and sharpening with a live
preview, apply black and white, sepia, warm, cool and negative filters, remove red eye and stretch
the levels. **Image → Select → Remove background** finds the subject with a model on your computer,
fetched the first time on a click; what goes is tinted red, an outline drawn on the photo adds a
part or takes one away, and the rest is then cut out, blurred or hidden under squares. Every change
is a step: **Ctrl+Z** and **Ctrl+Y** take steps back and forward, and
**Show original** compares with the file as it is.

Edits change the original only on **Save**, which first moves the original to the desktop's trash,
where it can be restored; **Save a copy…** leaves it as it is. Leaving the editor or choosing
another photo asks before unsaved edits are dropped.

## Saving and converting

**Save a copy…** (**Ctrl+S**) writes the photo with its edits to a new file in JPEG, PNG, WebP,
TIFF, GIF or BMP. JPEG copies take a quality, a largest file size in KB or MB, or a percentage
smaller than the original; PNG copies take a compression level; WebP copies keep every pixel. The
pixel size can stay, fit a longest side or scale by a percentage, and the colour profile can be
kept. Every format takes a largest file size or a percentage smaller, and a copy saved so is
named `small`.

**Tools → Batch actions** takes the selected photos, else every one that shows, through a chain of
steps: **Convert…**, **Resize…**, **Rotate…** and **Add watermark…** open the page with their step,
**Combine steps…** (**Ctrl+B**) with the steps of the last time. **Add step** also has a rotation by
any angle, a shape with the photo cut or room added, a frame, light, levels, curves, filters,
effects, a colour replaced and the background removed. The photo shows before and after them;
**Previous** and **Next** go through the photos, and each can be skipped or get steps of its own.
The last row, **Files**, sets the format, the largest file size, the name, such as `{date}_{n}`, and
what is kept of the metadata. **Save to a folder…** writes new files and never over an existing one;
**Save** puts JPEG and PNG photos in the place of their files, which go to the trash. The steps can
be kept as a preset, in `~/.config/medley/batch-presets.txt`.

## Files

**Rename…** (**F2**) renames one photo; **Tools → Batch actions → Rename…** renames the whole list
from a pattern with `{name}`, `{n}`, `{date}`, `{year}`, `{month}`, `{day}`, `{time}` and
`{folder}`, shows the new names first and refuses names that are taken.

The editor's **Clean metadata** tool lists what the photo carries by group (location, camera and
lens, dates, author, captions, software, maker notes, previews, XMP, colour profile, other) and
saves a copy without the groups you tick, while the image data stays byte for byte; it works for
JPEG and PNG. The camera data block is written again without the chosen tags, and its maker
notes go with any such change, since their offsets would no longer hold. **Save plain JPEG for
StegoCode…** keeps nothing but the image and a basic header, the form StegoCode's
strictest setting takes; a progressive JPEG or one whose colours need its Adobe header is
refused.

The context menu of a photo also offers **Open with** the desktop's programs for the file type,
**Open containing folder**, rotation, tags and copying the file path. **Copy image** (**Ctrl+C**)
puts the photo itself on the clipboard, with the editor's edits. **Send to** hands the selected
photos to what this computer has: e-mail, Telegram, a Bluetooth device, a phone through KDE
Connect or GSConnect, a Dropbox or Google Drive folder, a removable drive or another folder;
Medley itself sends nothing over the network, and copies never replace a file. **Set as desktop
background** works on GNOME and KDE Plasma; Medley copies the photo to
`~/.local/share/backgrounds` first, so the background stays when the photo moves.

## Settings

**Tools → Settings…** (**Ctrl+,**) sets the theme (Graphite, Light, Night or Ocean), the seconds between
slides, whether thumbnails go to the shared cache and the StegoCode key sequence. Medley keeps them in `~/.config/medley/settings.txt`, readable only by your account. The
cache's files name the photos they show and stay after the photos are gone, also for photos on
removable or encrypted drives; with the cache off, thumbnails are made anew each time.

Where Medley may go online, Settings also chooses the service for **Translate online**: DeepL,
Google Cloud Translation or Microsoft Translator with your own key, or a LibreTranslate server at
an address you give. The service's terms show before it is used. The key stays in the system
keyring (through `secret-tool`, from the libsecret-tools package), never in Medley's files, and
**Tools → Translate…** sends the text it holds only on a click on Translate online; its own
Translate keeps the text on the computer.

**Tools → Assistant…** is a conversation with Claude, by Anthropic, with your own key from the
Anthropic Console, which Settings keeps in the system keyring the same way; Medley holds no key
of its own, and Settings names the model asked (`claude-opus-5-5` unless you name another). A
message goes online only on Send, with the conversation so far and the paths of the folder shown
and the file chosen. Claude may read through the same tools as the MCP server below the files of a
folder, a file's facts and the albums, and what they read (names, dates, sizes, places, tags)
goes to Anthropic too; photos themselves are never sent. A change it proposes, such as adding
files to an album, waits for your Allow. Stop ends a message under way, as StegoCode opening
does. A build without the `ai-chat` option holds no assistant code.

## Medley for your assistant (MCP)

`medley --mcp` runs Medley as an MCP server for an assistant of your own: it speaks the Model
Context Protocol on its standard input and output and offers five tools, to list the photos,
books, music and video of a folder (with their dates, sizes, pixel sizes, places and tags, by a
part of the name or a range of days), to read one file's facts, to list the albums and their
files, and to add files to an album as links, which changes only Medley's album list. It never
goes online itself, refuses paths that name another computer (a drive or share mounted on this
one is read as any folder is), and never changes, replaces or deletes the files themselves; the assistant's program asks you before each tool it runs. A listing gives 100 files
unless more are asked for, and reads for at most 20 seconds. An assistant that
reads its servers from a JSON file takes, for example:

```json
{ "mcpServers": { "medley": { "command": "/path/to/medley", "args": ["--mcp"] } } }
```

A build without the `mcp` option holds no MCP code.

## StegoCode

Press **Ctrl+F5** or choose **Tools → StegoCode…** to open StegoCode. Press it again or choose
**Close session** to return to the same photo. Medley asks about unsaved work before leaving. Each
new session starts with an empty carrier list. StegoCode runs in a process of its own, with all its
protections, while the photo viewer stays an ordinary program: the viewer's windows hide and wait
until StegoCode closes.

Ctrl+F5 is only the default. Settings records another sequence of up to three steps, such as
Ctrl+F5 followed by P, each within two seconds; the first step needs Ctrl or Alt. A build can set
its own default:

```sh
MEDLEY_STEGOCODE_KEYS="Ctrl+Shift+K, P" cargo build --locked --release
```

The sequence is a convenience and shows in the Tools menu; it does not protect anything.

Medley builds the [StegoCode](https://github.com/hobby-eng/stegocode) desktop library into its
executable. That library supplies the Slint interface, the session and the protected workers.
After changing StegoCode, rebuild Medley to pick up the change. You can run Medley without
installing a separate StegoCode executable.

On Linux, raising the locked-memory limit starts a prepared process. Save any work first.
The new process starts with an empty viewer and opens StegoCode directly.
StegoCode's memory dialog can instead continue without locked memory, asking for no password:
every other protection stays on, the StegoCode window says that locked memory is off, and the next
StegoCode window asks again.

On Windows and macOS the StegoCode window opens with the system's file dialogs, but secret entry
stays closed: Secret Protection Core cannot yet keep that window's memory out of swap and dumps
there, or keep other programs of the user from reading it.

## Audits

[Audit and verification records](docs/audits/README.md) hold the build and test history from before
Medley and StegoCode became separate programs. Line coverage has not been measured yet.

## License

Either the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your
option. The [third-party notices](THIRD_PARTY_NOTICES.md) list the dependencies; Slint is used under
its royalty-free license.
