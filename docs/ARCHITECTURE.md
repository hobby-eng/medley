# Architecture

Target specification. Implementation gaps are listed in [Implementation status](#implementation-status);
work is sequenced in [Roadmap](ROADMAP.md). Requirements below do not imply completed support.

## Product scope

| Area              | Requirement                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Application       | Medley: a viewer and editor for photos, later other media, with the StegoCode workspace included.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Media types       | JPEG, PNG, WebP, TIFF, GIF and BMP, read and written; ICO and TGA, read; Photoshop's PSD and PSB by their merged picture (`media::psd`); camera raw files shown by their embedded preview (`media::raw`), never written; HEIF (HEIC) and AVIF through FFmpeg (`media::heif`); fonts by a sheet of their letters drawn by a helper process (`media::font`); DICOM by its first frame, windowed (`media::dicom`; not a medical device); medical volumes, NIfTI, NRRD and MetaImage, slice by slice from the middle one, in the `medical` module, a build option (`medical::volume` reads one slice of a raw, gzipped or zlib stream, its data file only beside its header); the pages and frames of a picture of many (TIFF, GIF, APNG, animated WebP, DICOM, a medical volume) one by one (`media::frames`); music in Browse → Music; books in Browse → Books; JXL and video later. |
| Startup           | Open View; expose browsing, comparison, editing, inspection and cleaning.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| StegoCode         | Opens from Tools or a key sequence: Ctrl+F5 by default, set at build time or in Settings.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Public identity   | Use the configured viewer identity in titles, executable names, settings paths and desktop metadata.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Desktop platforms | Installer and portable build for Linux, Windows and macOS; on Linux also packages and an AppImage.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Default viewer    | The installer registers the media types Medley reads, so the system can make it the default viewer.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Mobile platforms  | Android and iOS require separate lifecycle and isolation designs; deferred.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| UI stack          | Rust, Slint, software renderer. No web view, TypeScript, JavaScript or browser edition.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Extension model   | Build-time modules, also downloadable as signed plugins; StegoCode is built in, never a plugin.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Distribution      | Official builds per OS and architecture; no password embedded at build time.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |

Hidden navigation and a custom identity reduce casual discovery only. Signatures, release metadata,
code comparison and device inspection can identify the program. They provide no secrecy guarantee.
A live operating system does not establish that execution leaves no traces.

## Components

| Component                      | Responsibility                                                                                                             |
| ------------------------------ | -------------------------------------------------------------------------------------------------------------------------- |
| `stego-core`                   | Record format, embedding, extraction, JPEG container parsing and `inspect()`. Proposed: shared cleaning and recompression. |
| `secret-protection-core` (SPC) | Protected buffers, process isolation, worker transport and file publication.                                               |
| `medley`                       | Application lifecycle, workspaces, UI, file selection, media services and packaging.                                       |
| StegoCode workspace            | The stego screen and its jobs. The same code also runs the standalone [StegoCode](https://github.com/hobby-eng/stegocode). |

The adapter in `src/workspaces/stegocode/` connects Medley to the StegoCode crate, which Cargo
takes from GitHub at an exact commit: it holds the key sequence that opens StegoCode and keeps the
viewer alive while the StegoCode window owns the desktop. The viewer and the editor live in
`src/workspaces/viewer/`: the window, its preferences and windows of single photos in
`viewer.rs`, the photo library and the editor's session in `viewer/library/`.

Target source layout:

```text
src/
  main.rs                 entry point and process-role dispatch
  app.rs                  process startup, replacement and protection checks
  identity.rs             application identity
  workspaces.rs           compile-time registry
  workspaces/viewer/      browsing, comparison and inspection
  workspaces/editor/      edit controls and recipes
  workspaces/stegocode/   adapter for the shared StegoCode workspace
  session.rs              private entry, state and cleanup
  media/                  catalogue, previews, inspection, editing and export
  files/                  file broker, dialogs and publication
  security/               platform adapters over SPC
ui/
  common/                 shared components and themes
  viewer.slint
  editor.slint
  entry.slint
packaging/                per-platform artifacts, identity.toml and signatures
```

JPEG container rules and camera deviations remain in `stego-core`; the viewer reuses `inspect()`.
Display decoding is separate from coefficient decoding. Its decoder must support progressive JPEG
and reduced-resolution decoding where available. Dependency selection remains open. The current
decoder, zune-jpeg 0.5.15 through image 0.25.10, has no reduced-resolution decoding: a JPEG
thumbnail is decoded at full size once and then read from the shared thumbnail cache.

## Workspace contracts

| Workspace | Operations                                                                      | Persistent state                                                         | Processing                                                   |
| --------- | ------------------------------------------------------------------------------- | ------------------------------------------------------------------------ | ------------------------------------------------------------ |
| View      | Folders, thumbnails, zoom, fullscreen, comparison, metadata and JPEG structure. | Recent folders, view preferences; the shared thumbnail cache if chosen.  | Media worker.                                                |
| Edit      | Rotation, crop, resize, brightness, cleaning, reset, recompression and export.  | Edit recipes keyed by source fingerprint. Originals change only on Save. | Media worker.                                                |
| StegoCode | All core operations, Simple/Advanced controls, secret and decoy inputs.         | None by default; session memory is cleared on close.                     | Core worker; media worker receives only public carrier data. |

Registry requirements:

- Represent workspaces as a Rust enum with a property table; register them at compile time.
- Build public navigation from View and Edit only. Always restart in View.
- Route commands to the active workspace; tag private requests with the session identifier.
- Keep workspace state separate. Permit View/Edit imports into StegoCode; do not export private
  state back into those workspaces or their caches.
- Never send passwords or recovered secret content to the media worker.
- On leaving StegoCode, close the private session and return to the originating public workspace.

### Shared control layout

- `Theme` defines control dimensions, spacing and state colours for all three themes.
- `Action` owns a 4 px outer gutter on every side, a 32 px visible button and 14 px horizontal label padding. Adjacent controls retain an 8 px visual gap even in a layout with zero spacing.
- `SmallButton` reuses `Action`; `Picker` uses the same outer gutter and height. Panels must not override these control dimensions.
- Explicit panel borders enclose the complete file area, including its empty state and loaded thumbnails or rows. Secondary actions remain outside the file area.
- Menus and segmented choices remain visually distinct from standalone action buttons.

### Viewer layout

| Region           | Controls and behavior                                                                  |
| ---------------- | -------------------------------------------------------------------------------------- |
| Left pane        | Collapsible folder tree; selecting a folder loads its photos in the central area.      |
| Header           | Current path, folder navigation and central-view selector.                             |
| Central area     | Switch between thumbnail grid, list, details table and large single-photo view.        |
| Large-photo view | Fit, fill, 100%, zoom, pan and fullscreen; previous/next within the current folder.    |
| Bottom strip     | Optional filmstrip; never the only way to browse or select photos.                     |
| Details panel    | Metadata, dimensions, file size, camera data and JPEG structure for the selected item. |

Maintain one folder and selection model across the tree, central views, filmstrip and details.
Changing the view preserves the folder and selection; the preview must match the selected file.

### StegoCode controls

- Expose every supported core operation; Simple mode reduces visible detail, not backend capability.
- Provide separate secret and decoy cards: text/file input, password and work factors.
- Support the complete `WorkFactor` range: PIM **0–1023**, memory levels **0–29**. Read limits and
  memory amounts from the core API, not a shortened GUI list.
- Use numeric PIM entry and a memory selector showing both level and required MiB/GiB/TiB.
- Default the decoy to the secret's settings; allow independent settings in Advanced mode.
  Reading behind a decoy requires both passwords and both work-factor pairs.
- Check available memory before execution. Refuse an unsupported configuration with its reason;
  never silently lower a selected work factor. Reading requires the original values.
- Show capacity using the core's calculation for the selected payloads, mode and recovery threshold.

## Process boundaries

Desktop target: five process roles present in both public and private modes.

| Process      | Authority                                                                                      | Excluded data and work                                           |
| ------------ | ---------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| Launcher     | Start/replace children, transfer IPC endpoints, retain AppImage mount descriptors for the run. | No media parsing or secrets.                                     |
| File broker  | Public file dialogs, selected carrier reads, public exports and system wake requests.          | No passwords or recovered secret bytes.                          |
| Window       | Software rendering, protected secret input and session state; isolate after window setup.      | No unrestricted file access or process creation after isolation. |
| Media worker | Isolated decoding, previews, inspection, cleaning and public export.                           | No secrets; restart after a crash.                               |
| Core worker  | SPC isolation; one entry attempt or core operation, including carrier parsing.                 | No display decoding; no reuse for another operation.             |

Core worker lifecycle:

1. Launcher supplies an idle worker at startup, in either mode.
2. For each attempt or operation, bind its dedicated channel and protection report to the new worker
   and request identifiers. A nonce rejects stale reports; it does not authenticate a process alone.
3. Window sends secrets only after all required protections are confirmed through that channel.
4. End and replace the worker after every operation or entry attempt, including successful entry,
   failure and cancellation. Also replace on session close, hang, protocol error or unconfirmed cleanup.
5. Retain private state in the protected window between operations, never in the reusable worker.

### Linux locked-memory admission

- `Ctrl+F5` checks the default work factor before opening private fields and offers memory
  preparation when the limit is too low. Preparation opens a new ordinary-user instance; the current window and unsaved
  state remain intact. No photos, passwords or job requests cross this boundary.
- The same executable handles `--prepare-memory MIB` and the internal bootstrap. No separately
  installed application helper is required. Ordinary root GUI/worker startup is refused.
- Raise a child process's soft limit without authorization when its inherited hard limit permits.
  Otherwise use the host's `pkexec` (desktop) or `sudo` (interactive terminal). Refusal or a missing
  authorization facility leaves the current window unchanged. No silent privilege fallback.
- Validate 256 MiB–1 TiB, at most 80% of currently available RAM; set and read back both limits to
  the requested size. This is permission to lock memory, not allocation or a guarantee of fit.
- Privileged bootstrap resolves the authenticated caller, disables dumps, sets its own limit,
  restores that account's supplementary groups, drops real/effective/saved UID and GID, and checks
  that effective/permitted/inheritable/ambient capabilities are zero. Regaining root must fail.
- Only then restore the allowlisted desktop environment and re-exec the same program as that
  account. There are no arbitrary executable, PID or media-path parameters. Linux/SPC startup,
  no-swap scope and fresh isolated Core worker checks still apply in the new instance.
- Before a private job, reject a memlock limit smaller than the selected KDF allocation plus
  32 MiB. This lower-bound check does not account for every buffer; SPC still checks allocations.
  The person may instead continue without locked memory for one StegoCode window, with no
  password; the other protections stay, the window reports that locked memory is off, and every
  new window, also inside Medley, requires the lock again.
- No global configuration, installed policy, setuid bit or file capability is written. The helper
  does not implement authorization itself; a Live system must provide the host authorization and
  no-swap facilities. AppImage packaging and Live Ubuntu need separate runtime verification.

The launcher controls replacement; neither the isolated window nor the file broker selects a process
to receive secrets. IPC endpoint transfer and identity verification require a prototype before the
process split. A fresh worker limits persistence across operations; it does not prevent compromise
within an operation or conceal process creation from the OS.

Recovered secret files bypass the public file broker: the protected window publishes them through a
`WritableFolder` capability granted before isolation. Results use new paths without overwriting.

## Private session

| Event                                                  | Required transition                                                                                                                 |
| ------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------- |
| Entry shortcut                                         | Create a temporary session and show an unlabelled input field. Enable input only after window and worker protections are confirmed. |
| Empty input                                            | Open an empty StegoCode workspace.                                                                                                  |
| Matching record password                               | Open the workspace with the recovered result.                                                                                       |
| No match, cancelled entry, focus loss or entry timeout | Close and clear the temporary session.                                                                                              |
| Operation                                              | Use a new core worker; associate requests and responses with the session and operation.                                             |
| Close                                                  | Stop commands, cancel work, clear private state, replace the worker and restore the public workspace.                               |

The entry password opens records in selected photos; it is not an application lock. No verifier is
stored by default. Submitted password checks use the full configured Argon2 work, including failures.
Persistent private settings and their separate entry password remain an open decision.

During a private session:

- Select files through the private workspace's own list; do not invoke system dialogs or recent lists.
- Keep inputs, results, private previews and file choices within the session.
- Request screenshot exclusion where available; do not present it as a capture guarantee.
- Close on the dedicated close control, double Escape outside a secret field, minimization,
  screen lock, inactivity, application exit, or backgrounding on mobile.
- Do not retain the public shortcut-sequence buffer or record private keystrokes.

Cleanup must cover cancellation and errors. Publish a completed result atomically or publish none;
clear fields, results and private previews; end the worker. A missing cleanup confirmation requires
worker replacement, not reuse. Publication cleanup failures must remain visible.

Trace acceptance check: compare application directories, recent lists, affected logs and temporary
files after equivalent runs with and without private entry. Record explicit exports and process-start
records separately. Unexplained differences block the no-private-persistence claim.

## Image processing

| Operation                     | Contract                                                                                                                                                        |
| ----------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Browse/display                | Reduced decoding for thumbnails and fitted views; tiled full-resolution display at 100%. Measure 4K interaction performance.                                    |
| Compare                       | Side-by-side or overlay, synchronized zoom and pan.                                                                                                             |
| Edit                          | Non-destructive recipe; export to a new file, or Save over the original after the original went to the desktop's trash.                                         |
| Inspect                       | Reuse core findings; expose offsets, sizes and camera deviations. Estimate JPEG quality from quantization tables. GPS is numeric here; the map is Browse → Map. |
| Selective cleaning            | Remove selected metadata without recompressing the scan; presets for location, personal data and embedded copies.                                               |
| Full reset                    | Apply an allowlist; discard unknown data. Specify color and orientation handling before implementation.                                                         |
| Progressive conversion        | Preserve DCT coefficients while converting to a supported sequential JPEG. Reader/FFI choice remains open.                                                      |
| Recompression                 | Decode and encode a sequential JPEG satisfying `plain`, with the selected crop/resize, ordinary tool-compatible output and no camera EXIF.                      |
| Private preparation / `fresh` | Prepare and embed inside core-worker memory; write no intermediate carrier file.                                                                                |

Inspection rows contain description, offset, size, removal effect, category and the applicable
`DEVIATIONS.md` reference. Categories cover capture data, embedded images, editor records,
authenticity, maker data, video, trailers, scan data, display requirements and unknown data.
Cleaning must cover EXIF, GPS, XMP, maker notes, thumbnails, MPF previews, trailers and C2PA as selected.

Reset decisions include orientation, ICC/Adobe color interpretation, scan padding (preserved by
default) and output-tool compatibility. Full-reset output must satisfy the new `plain` contract;
selective cleaning may retain segments that do not.

### Proposed `plain` contract

- 8-bit Huffman sequential JPEG, one scan containing all components (1 or 3); no DNL.
- Allow SOI, DQT, SOF0 or SOF1, DHT, optional DRI, SOS and its entropy data, RST markers and EOI.
- No bytes before SOI or after EOI. Resolve color exceptions for JFIF, ICC and Adobe APP14.
- Reject other content with `NotPlain` and the offending structure.
- Apply to admission for new writes; retain reading of previously written records.

These requirements need changes in `stego-core`. SOF0 denotes baseline; SOF1 is extended sequential.
The choice to permit both must remain explicit in implementation and UI wording.

### Carrier comparison limits

An exact original or cleaned carrier permits coefficient comparison. Removing metadata, changing
Huffman tables or restart markers, or converting sequential/progressive representation does not
remove that comparison. A saved prepared photo is itself a possible reference carrier. Before
preparing a cleaned carrier, the private UI must warn about comparison with the exact original or
cleaned copy.

Recompression changes coefficients but has no measured guarantee against detection or linkage to the
original. Random grid shifts, scaling and rounding are experimental and disabled by default. The
planned `fresh` path uses shared recompression with a side-informed method such as SI-UNIWARD;
combining it with random rounding requires separate evaluation. Its architectural guarantee is no
application-written intermediate carrier, not invisibility or absence of OS traces.

Do not offer a cleaned carrier for camera formats known to retain fragments of earlier images until
that data can be removed. Ordinary file deletion is not evidence that all copies are gone.

## Identity and private entry

`identity.toml` supplies the name, identifier, icon, default theme/accent, displayed author/version,
update address and entry configuration. Apply it to titles, About, process/executable names, desktop
metadata, Wayland `app_id`, X11 `WM_CLASS` and settings/data directories. Preserve the real version
and build fingerprint in the advanced report. Personal copies have no update address.

### Shortcut recognition

- Default: Ctrl+F5. A build sets another default in `MEDLEY_STEGOCODE_KEYS`; Settings records a
  sequence of up to three steps. Decided: the first step needs Ctrl or Alt and may not be a
  shortcut Medley or the desktop uses; each next step follows within two seconds.
- Each step contains a non-modifier key press. Ignore releases, modifier-only events and auto-repeat.
- Recognize only in View/Edit, outside editable fields, using physical key codes through a winit
  adapter. Do not install a system-wide keyboard hook.
- After each step, hash the most recent one, two and three steps within the timeout; compare complete
  candidates with the configured fingerprint. A non-match is not a prefix-validity result.
- Clear pending steps on Escape, focus loss, workspace change, before secret entry, or timeout.
  Default inter-step timeout: two seconds; configurable per copy.
- Reject known OS/application conflicts; require a successful local trial. Shortcut steps must not
  trigger public commands or text input; consume a completing match.
- Decided: the sequence is stored readable in `settings.txt` (mode 0600) and shown in the Tools
  menu, so a salted hash would hide nothing. It is not an authentication mechanism.
- Mobile entry uses a corner-tap sequence; gesture handling remains a separate platform task.

### Personal copies

- Keep a 32-byte identity nonce from the system RNG, independent of the shortcut salt. This changes
  the package hash; it does not prevent matching executable code or other unchanged files.
- Support verified AppImage repacking without a compiler and source packaging with an identity file
  (planned command: `cargo xtask package --identity my.toml`).
- Verify the official signature and SHA-256 before repacking. Compare full manifests afterward:
  path mapping, type, permissions, contents and symlink targets.
- Permit only declared identity/icon/AppStream changes, mapped executable renaming, `.desktop`
  fields `Name`, `Icon`, `Exec`, `StartupWMClass`, and the explicitly enabled tail described below.
  Preserve runtime, `AppRun`, libraries and executable code.
- Keep third-party licenses and provenance. Do not impersonate another product or publisher.
  Repacked artifacts need their own signature or an unsigned label; they do not retain official
  artifact-signature validity.

Optional `--random-tail`: disabled on every platform by default; proposed only for ELF inside an
AppImage. Limit to 16–4096 bytes beyond all `PT_LOAD` file ranges and the section table; refuse a
last `PT_LOAD` reaching EOF. Obtain the original length from a trusted release manifest, verify the
permitted differences and run self-tests after repacking. Loader/page-alignment validation is a
prerequisite to enabling this option. Similarity matching remains possible.

## Desktop distribution

Every desktop system gets two forms: an installer that integrates Medley with the system, and a
portable build that runs from any folder and writes nothing outside it except the user's own
output files and settings.

| Platform      | Installer                                                                 | Portable                           | Default-viewer integration                                                                        |
| ------------- | ------------------------------------------------------------------------- | ---------------------------------- | ------------------------------------------------------------------------------------------------- |
| Linux         | `.deb` and `.rpm` packages; a Flatpak to evaluate.                        | AppImage and a plain archive.      | `.desktop` file with `MimeType` entries and an icon, so the desktop and `xdg-mime` can select it. |
| Windows       | Installer to select (MSI or an installer framework), with an uninstaller. | Zip with the executable.           | File associations and a ProgID, offered in the system's default-apps settings.                    |
| macOS         | `.dmg` with the signed `.app` bundle.                                     | The same `.app` run from a folder. | `CFBundleDocumentTypes` in `Info.plist` for the media types Medley reads.                         |
| Android / iOS | Deferred mobile applications.                                             | —                                  | Separate process/service, lifecycle, input and storage design, with native tests.                 |

Release conditions: document runtime dependencies; test protections, IPC, cleanup and signing on each
system; test the installers' upgrade and removal paths, and that removal leaves no association behind.
One product does not imply one binary across operating systems or CPU architectures. Do not promise
a self-contained Linux executable until its dependencies and portability have been verified.

Official release targets: reproducible build payloads per platform, versioned manifests, SHA-256,
release attestations and detached signatures. Record platform signing separately from reproducible
payload checks. Personal identity data is absent from the reproducible official baseline.

AppImage requirements:

- Pin the type2 runtime by SHA-256; verify FUSE requirements on supported hosts.
- Bundle required display/input libraries and fonts; document host ABI/system dependencies. Build
  against the oldest supported glibc baseline. Software rendering avoids a bundled GPU driver.
- Fix squashfs timestamps/order and `SOURCE_DATE_EPOCH`; compare the default artifact byte for byte.
- Keep mount descriptors in the launcher; close unrelated inherited descriptors in every child.
- Do not recommend extract-and-run for private use without accounting for its temporary files.
- Official update/AppStream fields reference the project; personal metadata uses its identity and no
  update URL. Mount paths and desktop integration can expose that identity.

## Implementation status

Current beta: Linux, Slint 1.19.1, SPC 0.4.1. Windows and macOS secret-entry paths are unavailable.

| Area             | Current code                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ---------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Startup          | With StegoCode (the default `stegocode` build option) the executable installs the SPC allocator and calls `stegocode::Desktop::start()` before Slint starts; the library handles worker startup and the memory handoff. A build without it selects Slint's backend itself and holds no StegoCode, stego-core or SPC. Preferences load from `settings.txt`.                                                                                                                                                                                                                                                                                                                                                                                |
| Core integration | The shared library owns the Slint window, session, Core jobs and workers. Medley keeps its viewer windows alive and hidden until the session returns or exits.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Viewer           | Folder tree, grid, list, table, preview with filmstrip, large tiles, full screen, slideshow, zoom steps, nine sort orders in either direction with a second order, grouping by year, month, day or folder, search and a filter bar, bars that hide, details with every camera, author and comment field, Properties, multiple selection, session tags, exact duplicates, File → Recent, a grid over the photo, an eyedropper. Folders of any size.                                                                                                                                                                                                                                                                                        |
| Albums           | Albums and collections as lists of references, Favorites with its categories and the star, a Collections panel and the Browse lists of albums, collections, tags and dates. One text file per album or collection in `~/.local/share/medley`; renames and moves in Medley update them; Move files to folder previews every move.                                                                                                                                                                                                                                                                                                                                                                                                          |
| Large folders    | No limit on photos; each listed photo costs well under a kilobyte. Slint builds only the gallery lines near the view, which Rust stacks; thumbnails a few screens away are dropped. Two to four threads make visible thumbnails first and read size and date from file headers; they pause while the window is hidden.                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Thumbnails       | The freedesktop cache (`large`, 256 px; `x-large`, 512 px, for large tiles), off by default and switched on in Settings. JPEG decodes at full size: zune-jpeg 0.5.15 has no reduced-size decoding.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Editor           | Crop with aspect presets, turns, flips, resize, colour sliders with live preview (exposure, highlights and shadows, white balance, vibrance), sharpening, filters, red eye, auto level, fifteen effects with previews, levels and curves over a histogram, colour replacement, channel swaps, extraction and flattening, undo and redo, and a metadata-cleaning tool. Recipes live in memory only.                                                                                                                                                                                                                                                                                                                                        |
| Files            | Medley reads JPEG, PNG, WebP, TIFF, GIF, BMP, ICO, TGA, PSD by its merged picture, HEIF and AVIF through FFmpeg, DICOM by its first frame, fonts by a sheet of their letters, and camera raw files by their preview (one table, `files::PHOTO_FORMATS`; `media::picture::read` gives the bytes decoded) and writes copies and conversions in JPEG, PNG, WebP, TIFF, GIF and BMP through its own file module (`src/files/fresh.rs`), never over an existing file. Renames one photo or the list by pattern. System features sit behind `src/platform.rs`: on Linux Zenity dialogs, `gio` and `gdbus`, Send to's programs and folders, the GNOME or KDE background; Windows and macOS hide those rows. `arboard` holds the clipboard image. |
| Commands         | One registry (`src/workspaces/viewer/commands.rs`) holds every command's title, places in the menus, keys, rules, action and manual text; the menus, the context menus, the keys and the shortcuts list are built from it, and rows that cannot run are greyed out. A headless test drives the real window on a folder of synthetic photos.                                                                                                                                                                                                                                                                                                                                                                                               |
| Fields           | Passwords are masked by default; explicit reveal and clipboard commands are available. Backing buffers use SPC; OS clipboard copies are outside its guarantees.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Work factors     | Independent PIM 0–1023 and memory levels 0–29 for each password.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Process model    | GUI reads and decodes photos; full GUI isolation and separate launcher, file and media roles are absent. A fresh Core worker serves each operation.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Entry/session    | Tools → StegoCode or the key sequence opens the shared workspace and returns to the viewer. A prepared process opens StegoCode directly. Automatic locking remains planned.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |

### Grants of the public viewer

Following CORE-55, each mechanism the viewer relies on, what it admits beyond its purpose, and
the narrowest form chosen. None of these run while StegoCode is open: the viewer windows are hidden
and their thumbnail threads pause, so work already running finishes without writing to the cache.

| Mechanism                                              | Purpose                                                                                                                      | Also admits                                                                                                                                                                                                                                                   | Narrowing                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| ------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Child processes (Zenity, `gio`)                        | File dialogs, Open with, Open in hex editor, trash, open folder                                                              | The child inherits Medley's environment and working folder and runs as the user.                                                                                                                                                                              | Absolute paths (`/usr/bin/...`), no shell, `--` or an absolute path before each file, only public paths as arguments.                                                                                                                                                                                                                                                                                                                                                                                                |
| `.desktop` files in XDG folders                        | Listing programs for Open with; the hex editors of Open in hex editor                                                        | Whoever can write `~/.local/share/applications` as this account chooses what Open with runs.                                                                                                                                                                  | Hidden entries skipped; such an account can already run programs as the user.                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Session D-Bus `FileManager1`                           | Showing a file in the file manager                                                                                           | The service that owns the name learns the photo path.                                                                                                                                                                                                         | One method call with one percent-encoded URI; falls back to opening the folder.                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Send to programs                                       | E-mail (`xdg-email`), Telegram Desktop, `bluetooth-sendto`, `kdeconnect-cli`                                                 | Each program, and whoever it sends to, gets the photos' paths and content; `xdg-email` is a shell script that starts the desktop's mail program.                                                                                                              | Absolute program and photo paths, no terminal, a process group of its own, only the photo paths (and a KDE Connect device id) as arguments; at most 200 photos at a time.                                                                                                                                                                                                                                                                                                                                            |
| Session D-Bus GSConnect                                | Listing phones and sharing to one                                                                                            | The GSConnect service learns the photo URIs; its device list names the phones.                                                                                                                                                                                | Phones are listed only when `NameHasOwner` shows the service running, so Medley never starts KDE Connect's daemon, which announces the computer on the network; 2-second deadlines; one `shareFile` call per photo with a percent-encoded URI.                                                                                                                                                                                                                                                                       |
| Copies in another folder                               | Send to a synced folder, a drive or a chosen folder                                                                          | A sync client uploads what lands in its folder; a drive keeps the copies.                                                                                                                                                                                     | New files made with `create_new`, so a taken name is skipped, never replaced; on Unix they keep the photo's read and write bits; a copy cut short is removed.                                                                                                                                                                                                                                                                                                                                                        |
| `gsettings`, Plasma D-Bus                              | Setting the desktop background                                                                                               | GNOME's two `org.gnome.desktop.background` picture keys change; Plasma's shell runs one script and learns the background's path.                                                                                                                              | The photo is first copied to `~/.local/share/backgrounds` (folder 0700 when Medley makes it); the script holds only a percent-encoded URI.                                                                                                                                                                                                                                                                                                                                                                           |
| Clipboard (`arboard`)                                  | Copy image                                                                                                                   | Any program of the session can read the image while Medley holds the clipboard; a clipboard manager may keep it after Medley exits. On Linux it is the X11 clipboard, which GNOME and KDE Plasma share with Wayland programs.                                 | Only the public photo with its edits; nothing while StegoCode is open.                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `settings.txt`                                         | Preferences and the StegoCode sequence                                                                                       | Anyone running as this account can read or change the sequence; it is no secret.                                                                                                                                                                              | On Unix: folder 0700, file 0600, written as a new file without following links, then renamed.                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Hex editor                                             | Showing and changing the photo's bytes (Open in hex editor)                                                                  | The editor can change the photo; its Save replaces the file.                                                                                                                                                                                                  | Only on a click. Medley passes the photo's absolute path and writes nothing itself; the person chooses Save or Save As in the editor.                                                                                                                                                                                                                                                                                                                                                                                |
| Scanner (SANE)                                         | Import from scanner (Linux)                                                                                                  | `scanimage` and SANE's backends run as the user; its network backends may look for scanners on the local network.                                                                                                                                             | Only on a click (Look for scanners, Scan); `/usr/bin/scanimage`, no shell, each value one argument, ids refused when they could read as options; feeder pages go into a new 0700 folder inside the chosen one, removed afterwards; pages are written as new files only; Stop ends the child.                                                                                                                                                                                                                         |
| Sound out (`pw-cat`, `aplay`)                          | Browse → Music (Linux)                                                                                                       | PipeWire or ALSA hears the decoded sound and its sample rate; nothing else of the track.                                                                                                                                                                      | Only on Play; `/usr/bin/pw-cat`, else `/usr/bin/aplay`, no shell, the sample format, rate and channel count as its arguments, samples on standard input; stopped at once on Pause, Stop or Seek; nothing sounds while StegoCode is open.                                                                                                                                                                                                                                                                             |
| Book pages (`pdftoppm`, `ddjvu`, `unrar`)              | Browse → Books (Linux): PDF, DjVu and CBR pages                                                                              | Poppler, DjVuLibre or unrar read the book file Medley opens.                                                                                                                                                                                                  | Only when a book opens or a page turns; `/usr/bin/pdfinfo`, `pdftoppm`, `djvused`, `ddjvu` and `unrar`, no shell, the book's absolute path, page numbers and widths as arguments, and for unrar the names its own listing gave, after `--`, with `-@` and `-cfg-`; output read up to 96 MiB within 30 seconds, else the program is stopped; nothing is written to the book; no page starts while StegoCode is open, and one already drawing finishes within its 30 seconds.                                          |
| FFmpeg (`ffprobe`, `ffmpeg`)                           | A video's facts and frame for its tile; HEIF and AVIF pictures; a video played in Preview (Linux)                            | FFmpeg's decoders read the file as the person's account; a file made to attack a decoder meets FFmpeg's code, not Medley's.                                                                                                                                   | Only for listed files; `/usr/bin/ffmpeg` by absolute path, no shell, the file's absolute path as one argument, `-protocol_whitelist file` so a file cannot make FFmpeg open anything else, one thread, a deadline and a limit on its answer; nothing runs while StegoCode is open. Playing runs two `ffmpeg` at the pace of the video (`-re`), frames as RGBA of a fixed size Medley chose and sound as 16-bit stereo for `pw-cat`/`aplay`, no terminal; another photo, another view or StegoCode opening ends both. |
| Font sheets (Medley's own helper, `prlimit`)           | A font in a folder shown by a sheet of its letters                                                                           | ttf-parser and ab_glyph read a font from anywhere; one made to make them work without end, or to draw a letter of absurd size, costs only the helper process.                                                                                                 | Medley's own running build (`/proc/<pid>/exe`) run again with `--font-sheet` and the font's absolute path, only under `prlimit` (512 MiB of memory, 20 seconds of processor time, no core file), never without it, with the deadline and answer limit of every program Medley runs; letters far larger than their size are not drawn; nothing runs while StegoCode is open.                                                                                                                                          |
| HTTPS fetch (`ureq`, `network`)                        | Tools → Face models…, Recognize text…, Translate…                                                                            | github.com, huggingface.co, Mozilla's attachment server and their file hosts learn this computer's address and which model files were fetched.                                                                                                                | Only on a click; HTTPS only, the address written in Medley, size and SHA-256 checked before the file is kept, no part left behind; nothing while StegoCode is open, and a fetch under way stops when it opens.                                                                                                                                                                                                                                                                                                       |
| HTTPS tiles (`ureq`, `network`)                        | Browse → Map, once allowed in the map or Settings                                                                            | tile.openstreetmap.org learns this computer's address and which squares of the world show, so roughly where the listed photos were taken.                                                                                                                     | Off until allowed, a saved choice Settings takes back; HTTPS only, the address written in Medley, at most 512 KiB a tile, decoded as a PNG of at most 512 pixels a side before it is kept; at most two requests at a time in the whole program over one pool of connections, a week in the cache and deleted after; nothing read, written or fetched while StegoCode is open.                                                                                                                                        |
| HTTPS translation (`ureq`, `network`, `translate`)     | Tools → Translate…: Translate online, with the service chosen in Settings                                                    | DeepL, Google, Microsoft or the LibreTranslate server given learn the text Translate holds, this computer's address and the key; what each keeps follows its terms, which Settings shows before the service is used.                                          | Off until a service is chosen; only on a click; at most 100,000 characters, sent as paragraphs in as few requests as the service takes; HTTPS to the address written in Medley, or for LibreTranslate HTTPS or HTTP to this computer only, checked before sending; the key in a header, never in an address; no redirection followed; an answer of at most 8 MiB, read as JSON; nothing sent while StegoCode is open, and Stop ends it between requests.                                                             |
| System keyring (`secret-tool`, `network`, `translate`) | Settings: Keep key, Forget key; Translate online reads the key                                                               | The Secret Service (GNOME Keyring or KWallet) keeps the key, under `application medley` and the service's name; programs of this account that may read the keyring can read it.                                                                               | Only on a click (Keep key, Forget key, Translate online); `/usr/bin/secret-tool`, no shell; the key goes and comes through a pipe, never among the arguments; Medley's settings mark only which services have a key; nothing asked while StegoCode is open.                                                                                                                                                                                                                                                          |
| `faces.txt` (`faces`)                                  | People, Find photos with this face                                                                                           | Holds a description of each face found in each listed photo and the photo's path: data about people, kept for this account.                                                                                                                                   | Written 0600 through the owner module in `~/.local/share/medley`; the models run on the computer and nothing about faces leaves it; deleting the file forgets every face.                                                                                                                                                                                                                                                                                                                                            |
| `people.txt` (`faces`)                                 | People, Find photos with this face: Name…                                                                                    | Holds the names, comments and tags the person gave people, the face descriptions that recognize them and the paths of their photos: data about people, kept for this account.                                                                                 | Written 0600 through the owner module beside the albums, never in the photos; nothing leaves the computer; Forget faces clears its face descriptions, Forget name removes a person.                                                                                                                                                                                                                                                                                                                                  |
| Saved copies                                           | Save a copy, Convert, Clean metadata, the plain JPEG for StegoCode, Pixel info's colours, Lay on the photo's translated copy | Who may read a copy follows its photo's read bits: a copy of a photo others may read is readable by them too. The copy's group is this account's (or the folder's, in a set-group-ID folder), so the photo's group bit applies to that group.                 | A new file that refuses a taken name; the group's and others' read bits come from the photo, never write or execute, and the owner reads and writes, within the umask (a default ACL instead of the umask still never widens them); a text file of colours takes the umask's default.                                                                                                                                                                                                                                |
| `recent.txt`                                           | File → Recent: the last ten folders and photos the viewer opened                                                             | Programs of this account can read which folders and photos were opened.                                                                                                                                                                                       | Folder 0700, file 0600, replaced whole without following links, read only from a private folder; Settings turns it off and removes it; nothing StegoCode opens is recorded.                                                                                                                                                                                                                                                                                                                                          |
| `/etc/os-release`                                      | The system's name in Help → Support…                                                                                         | Nothing beyond reading a world-readable system file.                                                                                                                                                                                                          | At most 64 KiB; printable ASCII only goes into the facts.                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Browser (`gio open`)                                   | Help → Report a bug…                                                                                                         | The browser loads the project's new-issue page, whose address holds Medley's version, the system's name and the desktop, never which build it is.                                                                                                             | Only on that click; an `https://` address of the project only; Medley makes no connection itself and nothing is sent until the issue is submitted in the browser.                                                                                                                                                                                                                                                                                                                                                    |
| Browser look-ups (`gio open`, `network`)               | The reader's Search the web, Look up in Wiktionary, Translate in the browser                                                 | DuckDuckGo, Wikimedia or Google learn the text chosen (at most 500 characters) and, for the last two, the person's language; the browser's history keeps the address with the text.                                                                           | Only on a click on a row of the reader's menu, only in builds that may go online, never while StegoCode is open; the language is checked as two or three lowercase letters and the text is percent-encoded into an https address.                                                                                                                                                                                                                                                                                    |
| XDG Print portal (D-Bus)                               | File → Print…                                                                                                                | The desktop's print dialog and print system receive the photo, with its edits, as a PDF, under the title "Photo from Medley"; the portal and the print system may keep their own copies of the job.                                                           | Only on that command; the PDF lives in a memory file (`memfd_create`) whose descriptor the portal gets, so Medley writes nothing to disk.                                                                                                                                                                                                                                                                                                                                                                            |
| `/etc/passwd`, `/etc/group`                            | Owner and group names in Properties                                                                                          | Nothing beyond reading these world-readable account lists.                                                                                                                                                                                                    | Read only, at most 1 MiB each, and only the name on the line of the file's owner or group is used.                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `~/.cache/thumbnails` (shared)                         | Thumbnails made once for all photo programs                                                                                  | Programs of this account learn which photos were shown (URI, size, time) and can plant one. The files stay after the photo, its folder or its volume is gone, also for removable and encrypted volumes.                                                       | Off by default; the switch in Settings applies at once; used only when URI and time match, and size when recorded; new folders 0700, files 0600.                                                                                                                                                                                                                                                                                                                                                                     |
| Anthropic's Messages API (`ai-chat`)                   | Tools → Assistant…: Claude answers, using the assistant's tools                                                              | Anthropic receives the messages, the folder's and file's paths and what the tools read, under its terms, with the person's own key.                                                                                                                           | Only on Send; HTTPS to api.anthropic.com, no redirect; the key in a header, kept in the system keyring, never in Medley's files or an address; each change waits for Allow; tool answers cut at 60,000 characters; at most 16 turns a message; StegoCode opening or Stop ends it.                                                                                                                                                                                                                                    |
| MCP server (`medley --mcp`, `mcp`)                     | The person's own assistant lists folders, reads files' facts and albums, adds files to an album                              | The assistant's program, which starts Medley and talks to it on standard input and output only.                                                                                                                                                               | Messages of at most 1 MiB; absolute paths only; listings of at most 5000 files; nothing online, no file changed, replaced or deleted; album links added only for files Medley opens.                                                                                                                                                                                                                                                                                                                                 |
| `~/.local/share/medley`                                | Album and collection lists, Favorites                                                                                        | Programs of this account can read the paths of the listed photos and change the lists, which makes Medley show other files of this account as photos.                                                                                                         | Folders 0700, files 0600 through `files::owner`, replaced whole without following links; a store folder that another account owns or others may write to is refused before anything is read, while the data folder above it is trusted as the account's own; only names made of 16 hex digits are read; 8 MiB per file.                                                                                                                                                                                              |
| Moves across drives                                    | Move files to folder                                                                                                         | The copy is owned by this account and its group, so its group bits apply to another group; set-user-ID, set-group-ID and sticky bits, ACLs, extended attributes and other hard links are not copied; a link at the photo's name becomes a copy of its target. | The image worker copies into a new file that refuses a taken name; the original goes only after the whole copy, its mode bits and times are written.                                                                                                                                                                                                                                                                                                                                                                 |
| Hard links and renames                                 | Rename and batch rename                                                                                                      | A name taken meanwhile by another process.                                                                                                                                                                                                                    | Link before unlink, so a taken name is refused, never replaced; random temporary names.                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Network                                                | Browse → Map's tiles; the reader's look-ups in the browser; Translate online; the assistant (Claude, `ai-chat`)              | See HTTPS tiles and HTTPS translation above.                                                                                                                                                                                                                  | StegoCode never uses the network; the public viewer goes online only for files and tiles the person asked for.                                                                                                                                                                                                                                                                                                                                                                                                       |

## Open decisions

1. Final API placement for cleaning/reset/recompression; `stego-core` is preferred. Select the
   progressive coefficient reader and the display decoder separately.
2. Default public identity, release signing identity and update source.
3. Whether to support persistent private settings, and their encrypted storage/entry contract.
4. Exact color/orientation exceptions and SOF0/SOF1 terminology for reset and `plain`.
5. Descriptor transfer and authenticated worker readiness on each desktop OS.
6. Optional readback in a separate fresh worker. It adds key derivation cost and limits reliance on
   the writer's process state; it does not provide an independent parser implementation.
7. Desktop package details and mobile isolation. Android isolated services require evaluation;
   iOS must use a design without the desktop child-process model.
8. Whether identity files and personal copies still apply to Medley. Decided meanwhile: StegoCode has
   a Tools menu item and a configurable key sequence.

## Shared StegoCode window

Medley links the StegoCode desktop crate and stego-core from GitHub at exact commits named in
`Cargo.toml`, the same stego-core commit as StegoCode's own, so work in progress in their
checkouts never reaches Medley; a new StegoCode version arrives only when a Medley commit moves
both revisions. Both executables install
the SPC allocator and call `Desktop::start` before starting their UI. This dispatches the helper and
worker roles of the current executable and selects the Slint backend once.

Medley keeps its viewer alive while the shared window is visible. Ctrl+F5 calls `Desktop::open`.
The host passes the window geometry and appearance preferences. StegoCode owns the controls,
file selection, password fields, worker jobs and leave prompt. On return, Medley shows its
existing viewer and drops the workspace handle. A prepared process starts with a new viewer
and enters StegoCode before displaying that viewer. No session contents cross that restart.
