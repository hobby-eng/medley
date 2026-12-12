# Roadmap

Implementation stages for [Architecture](ARCHITECTURE.md). Checked tasks are implemented in the Linux prototype.
The Linux prototype already provides Slint software rendering, SPC startup/worker checks, protected
input buffers, carrier previews and Hide/Read actions. [Implementation status](ARCHITECTURE.md#implementation-status)
lists its limitations. Visual design precedes integration; this plan does not modify the mockup.

## 1. Viewer layout

- [ ] Collapsible folder tree on the left; selecting a folder loads its contents centrally.
- [ ] Header with current path, folder navigation and view selector.
- [x] Central thumbnail grid, list, details table and large-photo view; bottom filmstrip in Preview.
- [ ] Large view: fit/fill/100%, zoom, pan, fullscreen, previous/next and slideshow.
- [ ] Adjustable thumbnails, sorting by name/date/size/type, multiple selection and details panel.
- [ ] Shared folder/selection state across views; collapsible panels for narrow windows.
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

- [ ] Define cleaning/reset, color/orientation and `plain` contracts in core.
- [ ] Store non-destructive recipes by source fingerprint; preserve originals.
- [ ] Verify claimed reference-tool compatibility; measure 4K performance and decoding memory.

Acceptance: public/synthetic files cover each operation, source preservation, color/orientation and
full-reset admission. Selective cleaning need not satisfy `plain`.

Later: progressive conversion, horizon/red-eye/levels, similar photos, EXIF field editing and
recompressed preparation. Specify and evaluate `fresh`/randomized recompression before recommending it.

Excluded: cloud/accounts, network sharing/maps, generative fills and background removal.

## 5. Private session

These tasks depend on [open decision 8](ARCHITECTURE.md#open-decisions): whether StegoCode stays
reachable only by shortcut in Medley.

- [ ] Startup in View; Ctrl+F5 by default and configurable physical-key sequences.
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

- [ ] Linux installers: `.deb` and `.rpm` packages; evaluate a Flatpak. Each ships a `.desktop`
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
