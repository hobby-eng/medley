# Medley

> [!WARNING]
> Medley is a prototype, not a production release. Edits and StegoCode output are always saved as
> new files, but keep copies of anything you cannot afford to lose.

Medley is a desktop viewer for photos, and later for other media. It browses folders, shows
photos in several views, reads their metadata and does basic editing. It also includes the
[StegoCode](https://github.com/hobby-eng/stegocode) workspace for hiding encrypted text or files
in JPEG photos, so one program covers both everyday viewing and steganography.

[Architecture](docs/ARCHITECTURE.md) · [Roadmap](docs/ROADMAP.md) · [Run on Linux](#run-on-linux)

| Feature                         | What it does                                                                       |
| ------------------------------- | ---------------------------------------------------------------------------------- |
| [Browsing](#browsing-and-views) | Folder tree, thumbnail grid, list, details table, large preview and slideshow.     |
| [Details](#browsing-and-views)  | Dimensions, file size, format, date, camera data and the structure of a JPEG file. |
| [Editing](#editing)             | Crop, rotate, flip, resize, brightness, metadata cleaning and smaller JPEG copies. |
| [StegoCode](#stegocode)         | The full StegoCode workspace: hide and recover a secret in one or several JPEGs.   |

## Run on Linux

Keep Medley, [StegoCode](https://github.com/hobby-eng/stegocode) and
[Stego Core](https://github.com/hobby-eng/stego-core) in sibling folders. Use a StegoCode checkout
that contains the desktop library in `src/lib.rs`. `rust-toolchain.toml` selects Rust 1.100.1:

```sh
git clone https://github.com/hobby-eng/stego-core
git clone https://github.com/hobby-eng/stegocode
git clone https://github.com/hobby-eng/medley
cd medley
cargo run --locked --release
```

Paths given after `--` open in the viewer. File dialogs require Zenity. Windows and macOS builds
have not been verified yet.

Releases are planned in two forms for each system. The installer adds Medley to the system with a
menu entry and lets you choose it as the default viewer for photos. The portable version runs from
any folder without installing anything. On Linux that means distribution packages next to the
AppImage; the [roadmap](docs/ROADMAP.md#6-desktop-distribution) lists them.

## Browsing and views

The folder tree on the left opens a folder. Its photos appear in the centre as a grid, a list, a
table with more columns, or one large photo above a strip of thumbnails. The details panel on the
right shows what the selected file holds. JPEG and PNG are read today. Sorting and grouping by date,
place or tag are planned, and so is sorting music files into folders by their tags.

## Editing

Edits never change the original. Crop, rotation, resizing, brightness and metadata cleaning are
saved to a new file. A JPEG copy can be saved at a chosen quality, under a target file size, or a
given percentage smaller.

## StegoCode

Press **Ctrl+F5** to open StegoCode. Press it again or choose **Close session** to return to
the same photo. Medley asks about unsaved work before leaving. Each new session starts with
an empty carrier list. The two windows share the theme, detail level and menu visibility.

Medley builds the [StegoCode](https://github.com/hobby-eng/stegocode) desktop library into its
executable. That library supplies the Slint interface, the session and the protected workers.
After changing StegoCode, rebuild Medley to pick up the change. You can run Medley without
installing a separate StegoCode executable.

On Linux, raising the locked-memory limit starts a prepared process. Save any work first.
The new process starts with an empty viewer and opens StegoCode directly.

## Audits

[Audit and verification records](docs/audits/README.md) hold the build and test history from before
Medley and StegoCode became separate programs. Line coverage has not been measured yet.

## License

Either the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your
option. The [third-party notices](THIRD_PARTY_NOTICES.md) list the dependencies; Slint is used under
its royalty-free license.
