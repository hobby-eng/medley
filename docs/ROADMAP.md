# Roadmap

Implementation stages for [Architecture](ARCHITECTURE.md). Checked tasks are implemented in the Linux beta.
The Linux beta already provides Slint software rendering, SPC startup/worker checks, protected
input buffers, carrier previews and Hide/Read actions. [Implementation status](ARCHITECTURE.md#implementation-status)
lists its limitations. Visual design precedes integration; this plan does not modify the mockup.

## 1. Viewer layout

- [x] Collapsible folder tree on the left; selecting a folder loads its contents centrally.
- [x] Header with the folder name, photo count and view selector; the path in the status line.
- [x] Central thumbnail grid, list, details table and large-photo view; bottom filmstrip in Preview.
- [x] Large view: fit, 100%, zoom steps, scrolling, full screen, previous/next and slideshow.
- [x] Sorting by name, date, size and format; grouping by month or folder; details panel.
- [x] Multiple selection (Ctrl+click, Shift+click, Ctrl+A) for the context menu and batch commands.
- [x] Shared folder/selection state across views; panels that hide for narrow windows.
- [x] Menu bar, context menu and keys from one command list; Open photo in a window of its own.
- [x] Folders of any size: only visible tiles built, thumbnails decoded on several threads and
      kept in the freedesktop thumbnail cache (switch in Settings); no 256 limit.
- [ ] Reduced-scale JPEG decoding for thumbnails, once a decoder in use offers it (zune-jpeg
      0.5.15 does not).
- [x] Public View/Edit navigation; private StegoCode workspace within the same shell.

Acceptance: browsing works with the filmstrip hidden; view changes retain selection; preview and
details match the selected file. Integrate the visual concept before restyling it.

## 2. Modules and process isolation

- [ ] Freeze dependent core format/API contracts; consolidate shared media services.
- [ ] Prototype IPC endpoint transfer and authenticated worker readiness before splitting processes.
- [ ] Add launcher, file broker and isolated media worker; isolate the window after setup.
- [x] Use a new core worker per operation.
- [ ] Add the password-based entry attempt flow.
- [ ] Separate public file access from private publication through a pre-granted directory.
- [ ] Add compile-time workspace registry and session/operation identifiers.

Acceptance: Linux tests cover admission failure, stale/substituted reports, cancellation, crashes,
replacement and publication failure. Secrets never reach the media worker or public file broker.

## 3. StegoCode workspace

The workspace follows the [StegoCode roadmap](https://github.com/hobby-eng/stegocode/blob/main/docs/ROADMAP.md).
Medley takes the screen and its jobs from the StegoCode code rather than keeping a second copy
([open decision 8](ARCHITECTURE.md#open-decisions)).

## 4. Viewer and editor operations

| Group      | Tasks                                                                                                                                                             |
| ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Inspection | Metadata, dimensions, size, camera/lens/exposure/date, estimated JPEG quality, color/orientation, histogram, pixel sample, numeric GPS and segment offsets/sizes. |
| Files      | Copy, move, rename, trash and exact duplicates by SHA-256.                                                                                                        |
| Comparison | Side-by-side/overlay; synchronized zoom and pan.                                                                                                                  |
| Editing    | Coefficient-preserving JPEG rotation/flip where supported; crop presets, resize, brightness, contrast, saturation and arbitrary rotation.                         |
| Cleaning   | Selective removal and presets; allowlist reset; core deviation references.                                                                                        |
| Export     | New files, batch resize/convert/clean and color management including Display P3.                                                                                  |

- [x] Rename one photo or the whole list by a pattern, with a preview and no replaced names.
- [x] Find exact duplicates by SHA-256 and move the extra copies to the trash.
- [x] Open with the desktop's programs; show the file in the file manager.
- [x] Crop presets, resize, turns and flips, colour sliders, sharpening, filters, red eye, auto level.
- [x] Clean metadata byte for byte (JPEG, PNG) as an editor tool.
- [x] Save copies and convert the list in JPEG, PNG, WebP, TIFF, GIF and BMP with size options.
- [ ] Copy and move files; rotate by content (Auto) with the face or scene model.
- [ ] Define cleaning/reset, color/orientation and `plain` contracts in core.
- [ ] Store non-destructive recipes by source fingerprint; preserve originals.
- [ ] Verify claimed reference-tool compatibility; measure 4K performance and decoding memory.

Acceptance: public/synthetic files cover each operation, source preservation, color/orientation and
full-reset admission. Selective cleaning need not satisfy `plain`.

Later: progressive conversion, horizon/red-eye/levels, similar photos, EXIF field editing and
recompressed preparation. Specify and evaluate `fresh`/randomized recompression before recommending it.

Excluded: cloud/accounts, network sharing, generative fills and background removal.

## 4a. Organizing

- [x] Albums and collections as references: a collection holds zero or more albums, albums can
      stand alone and carry categories; files stay where they are. Stored as small text files in
      `~/.local/share/medley`; Medley's renames and moves update them; missing photos are found
      again by name and size.
- [x] Add to album from the context menu (collection, then album); Move files to folder on
      request, with a preview of every move; a Collections panel (F8).
- [ ] Arrange files by collections, with a preview of every move.
- [x] Browse menu: Photos, Albums, Collections, Tags, Dates (years, months, days).
- [ ] Map and People in Browse, with the map and face grouping.
- [x] Favorites: a star on photos, a built-in Favorites collection first in Browse with the
      categories Travel, Family, Nature and New category…; stored only in Medley's lists.
- [x] Selection rows in Edit: Select all, Select none, Invert selection.
- [x] More photo sort orders (path, date modified, pixel size, orientation, aspect ratio);
      albums sorted by name, date, folder and category. GPS position comes with the map.
- [ ] Map of photos with GPS positions; tiles load from the network in the public viewer only.
- [ ] Edit EXIF fields and the GPS position: coordinates or a city from a built-in list.
- [ ] Face grouping and People: YuNet and SFace on `tract` by default; models with non-commercial
      weights only as optional downloads under their own licences.

Next viewer round:

- [x] Group by year, month, day or folder; two-level sorting (Sort by, Then by, each ascending or
      descending) and a filter bar that combines the search text, a tag, a format, a shape, a
      range of dates and a range of file sizes.
- [x] Panel switches (search bar, toolbar, filmstrip, status bar); more photo details (flash,
      exposure bias, artist, copyright, software, comment); Properties.
- [ ] A platform module for system features, Linux first; Send to installed programs and drives;
      Set as desktop background; the image itself on the clipboard (`arboard`).
- [ ] Print through each system's dialog: the XDG portal (`zbus`), PrintDlgEx with GDI, and
      NSPrintOperation; Medley writes the PDF itself.
- [ ] Clean metadata by groups, and a plain JPEG for StegoCode written without re-encoding.
- [ ] An Effects tool; Levels and Curves in one window.
- [ ] A Batch window that chains rename, convert, resize, turn and clean steps.
- [ ] Pixel info; Help with a manual built from feature tags, Support, Report a bug and Check for
      updates through a downloads module.
- [ ] Later: split view of two galleries. To decide: a hex view of files.

Acceptance: synthetic folders cover each command; links survive renames made in Medley; no file
moves without a preview and a confirmation.

## 4b. Formats

Decided codecs for the formats stage; exact versions are pinned when it starts. Medley stays
MIT OR Apache-2.0 and keeps risky C parsers out of the main process.

- [ ] Base: `image` 0.25 for PNG, TIFF, GIF, BMP, ICO, TGA, QOI, OpenEXR, WebP and AVIF (saving
      through `ravif`); JPEG reading with `zune-jpeg`, at reduced scale for first thumbnails.
- [ ] JPEG saving with mozjpeg (IJG, Zlib and BSD-3), which encodes only Medley's own pixels.
- [ ] WebP: `image-webp` to read and save without loss; libwebp (`webp`) only for lossy saving,
      never for reading untrusted files.
- [ ] JPEG XL: `jxl-oxide` to read, `zune-jpegxl` for lossless saving, own thin bindings to libjxl
      (BSD-3) for lossy saving. Not `jpegxl-rs` or `jpegxl-sys`, which are GPL-3.0.
- [ ] RAW (CR3, NEF, ARW, RAF, ORF, RW2, PEF, CR2), DNG and CinemaDNG with `rawler` (LGPL) in an
      isolated helper process; raw data saved as DNG 1.7 with JPEG XL compression.
- [ ] HEIC and HEIF with libheif (`libheif-rs`, LGPL) only in an isolated helper; AVIF offered
      for saving; HEIC saving only through libheif with kvazaar (BSD), never x265 (GPL).
- [ ] Metadata: `kamadak-exif` to read, `little_exif` to write; resizing with
      `fast_image_resize`.
- [ ] Quality settings for every save format: ready levels in Simple, every encoder parameter in
      Advanced; conversion from any supported format to any other.

## 4c. Motion photos and video

Playback and conversion run in an isolated helper process that parses the media and returns
frames and sound; the helper has no access to files beyond the one it plays, the network, the
sound system or the microphone, and Medley plays the sound. StegoCode stays JPEG only.

- [ ] Motion photos: Samsung and Google (MP4 after the JPEG, found through XMP or the Samsung
      trailer) and iPhone Live Photos (photo and MOV linked by their content identifier), played
      in the photo window. HEVC is needed from the start.
- [ ] Video files (MP4, MOV, MKV, WebM, AVI) with thumbnails and an inline player, through the
      system GStreamer (`gstreamer` crates); codecs come from the distribution or the Flatpak
      runtime.
- [ ] Conversion with presets, container, codec, quality, size limit, resolution and frame rate,
      using permissively licensed encoders (SVT-AV1, rav1e, libvpx, OpenH264, VA-API, Opus).

## 5. Private session

These tasks depend on [open decision 8](ARCHITECTURE.md#open-decisions): whether StegoCode stays
reachable only by shortcut in Medley.

- [x] Startup in View; Ctrl+F5 by default; key sequences of up to three steps set in Settings or
      at build time (`MEDLEY_STEGOCODE_KEYS`). Keys are read as layout-independent letters, not
      physical key codes.
- [ ] Enable unlabelled entry only after protection confirmation. Empty input opens an empty
      workspace; a record password opens its result.
- [ ] Clear private state on failed/cancelled entry, inactivity, minimization, lock and exit.
- [ ] Reject stale replies; avoid system dialogs, recent lists and public caches during private work.
- [ ] Request screenshot exclusion where supported; document its limits.

Acceptance: test every entry/close path, cancellation and publication. Compare filesystem/log traces
with and without private entry; account for explicit exports and process starts. Hidden navigation
is not authentication or a stealth guarantee.

## 6. Desktop distribution

Each system gets an installer and a portable build.

- [ ] Flatpak and Snap packages. Inside the sandbox the file dialogs, opening programs and the
      trash go through XDG portals (FileChooser, OpenURI, Trash) instead of Zenity and `gio`; SPC's
      systemd no-swap scope needs session-bus access, `pkexec` memory preparation is unreachable
      and the host's locked-memory limit applies. Every StegoCode protection is checked again
      inside each sandbox; one that cannot be met refuses the operation, never weakens it.
- [ ] Linux installers: `.deb` and `.rpm` packages. Each ships a `.desktop`
      file with the `MimeType` list and icons, so Medley can become the default viewer.
- [ ] Linux portable: AppImage with a pinned runtime, bundled dependencies, reproducible payload and
      signatures, plus a plain archive; runtime dependencies and supported-host tests.
- [ ] Windows: an installer with an uninstaller and file associations for the default-apps
      settings, and a portable zip.
- [ ] macOS: a signed `.app` bundle with `CFBundleDocumentTypes`, delivered in a `.dmg`; the same
      bundle works from any folder.
- [ ] Native IPC, input, protection, cleanup, signing and packaging tests on Windows and macOS.
- [ ] Personal copies, if they still apply after the split: signature verification before
      repacking, manifest-checked identity changes, retained licenses and provenance.

Acceptance: verified artifacts per OS/architecture; runtime evidence separate from cross-compilation.
Installing, upgrading and removing work on each system, and removal leaves no file association
behind. Refuse StegoCode operations without required protections. Test Linux binary portability
before claiming it.

## 7. Audio files

- [ ] Read tags of MP3 and other common audio formats (ID3v1/ID3v2, Vorbis comments, MP4 tags).
- [ ] Show tags in the list and table views; sort and group by artist, album, year and genre.
- [ ] Sort files into folders by their tags, with a preview of the moves before anything changes.

Acceptance: public sample files cover every tag format; moves can be previewed and undone.

## 8. Mobile platforms

- [ ] Evaluate Android isolated services and an iOS design without desktop child processes.
- [ ] Specify touch entry, input protection, file access and background/lock cleanup.
- [ ] Adapt folder/photo navigation; test on native devices.

Acceptance: platform-specific threat models, lifecycle tests and measured protection reports.

## Release signatures

- [ ] Detached ML-DSA-87 and SLH-DSA signatures over `SHA256SUMS`, next to platform signatures and
      provenance, as planned for StegoCode.

Record ciphers belong to stego-core and the [StegoCode roadmap](https://github.com/hobby-eng/stegocode/blob/main/docs/ROADMAP.md).

## Dependency candidates

Review under CORE-25 and pin versions before use. External-file parsers run in the media worker;
package native dependencies per platform. Candidate status does not establish suitability.

| Purpose           | Candidates                                | Evaluation                                  |
| ----------------- | ----------------------------------------- | ------------------------------------------- |
| Display/export    | `image` (used)                            | Formats, progressive JPEG, memory.          |
| Thumbnails/resize | `fast_image_resize`                       | SIMD and linear-light/color handling.       |
| JPEG transforms   | `turbojpeg`, `libjpeg-turbo-rs`           | FFI/Rust, maturity, progressive conversion. |
| Filters           | `imageproc`                               | Quality, speed, memory.                     |
| EXIF reading      | `kamadak-exif`                            | Fields; segment removal remains in core.    |
| EXIF editing      | `little_exif`, `gufo-exif`, `exiftool-rs` | Write coverage and data preservation.       |
| Color             | `moxcms`, `lcms2`                         | Profiles, dependencies, native tests.       |
| Trash             | `trash`                                   | Per-platform behavior.                      |
| Exact duplicates  | `sha2` (used)                             | Shared catalogue hashing.                   |
| Audio tags        | `lofty`                                   | Formats, write safety, maintenance.         |
| Linux packages    | `cargo-deb`, `cargo-generate-rpm`         | Reproducibility, desktop-file handling.     |
| Windows installer | `cargo-wix` (WiX), NSIS, Inno Setup       | Associations, signing, uninstall.           |
