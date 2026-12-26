# Roadmap

Implementation stages for [Architecture](ARCHITECTURE.md). Checked tasks are implemented in the Linux beta.
The Linux beta already provides Slint software rendering, SPC startup/worker checks, protected
input buffers, carrier previews and Hide/Read actions. [Implementation status](ARCHITECTURE.md#implementation-status)
lists its limitations. Visual design precedes integration; this plan does not modify the mockup.

The feature list is closed as of 2026-12-13: later work builds what this file lists. Every
library and system feature is chosen for Linux, Windows and macOS; a feature without a backend on
a system is hidden there, never shown as a control that does nothing. The base program stays
small: everything heavy is a plugin ([section 9](#9-plugins)).

## 1. Viewer layout

- [x] Collapsible folder tree on the left; selecting a folder loads its contents centrally.
- [x] Header with the folder name, photo count and view selector; the path in the status line.
- [x] Central thumbnail grid, list, details table and large-photo view; bottom filmstrip in Preview.
- [x] Large view: fit, 100%, zoom steps, scrolling, full screen, previous/next and slideshow.
- [x] Sorting by name, date, size and format; grouping by month or folder; details panel.
- [x] Multiple selection (Ctrl+click, Shift+click, Ctrl+A) for the context menu and batch commands.
- [x] Shared folder/selection state across views; panels that hide for narrow windows.
- [x] Menu bar, context menu and keys from one command list; Open file in a window of its own.
- [x] Folders of any size: only visible tiles built, thumbnails decoded on several threads and
      kept in the freedesktop thumbnail cache (switch in Settings); no 256 limit.
- [ ] Reduced-scale JPEG decoding for thumbnails, once a decoder in use offers it (zune-jpeg
      0.5.15 does not).
- [x] Public View/Edit navigation; private StegoCode workspace within the same shell.
- [x] File → Recent: the last ten folders and photos, a missing one marked with Remove from
      list, Clear list; a Settings switch to stop remembering; nothing from StegoCode is recorded.
- [x] View → Show grid over the photo in preview, full screen and the editor, with Grid size
      (8 to 128 image pixels or custom), a key to toggle it and keys to resize it.
- [x] The grid resized by the mouse wheel with a modifier (Alt), and the photo zoomed by Ctrl and the wheel.
- [x] View → Toolbars and panels: every panel switch in one submenu with check marks, Show all
      and Reset to default.
- [x] View → Toolbars and panels → Customize toolbar chooses and orders the toolbar's buttons.
- [x] Split view: the work area splits into two independent galleries, side by side or one above
      the other, each with its own folder, view and selection.
- [x] Compare two to four photos: side by side or stacked, zoom and pan linked, a before/after
      slider and a difference with the share of changed pixels.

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
- [x] A platform module for system features: one small interface per feature, a Linux backend
      first, Windows and macOS backends later (`windows`, `objc2`, `objc2-app-kit`,
      `objc2-foundation`, at the versions Slint already locks).
- [x] StegoCode and stego-core taken from GitHub at exact commits, stego-core at the same commit
      as StegoCode's own dependency; work in progress in their checkouts never reaches Medley.
- [ ] Move to StegoCode's Windows and macOS release (4e22bc2) in a commit of its own.
- [ ] One downloads module for everything that goes online (update check, plugins, models, map
      tiles): HTTPS only, short timeouts, size caps, signature or checksum checks, a download
      only on a click, and no network at all while StegoCode is open. In part: `src/network.rs`
      fetches the face models this way, and the map's tiles once the map is allowed online.

Build options remove whole parts from the binary and their entries from the menus:

- [x] `stegocode` (on by default). A build without it is a plain viewer without stegocode,
      stego-core or SPC: Medley has its own small file module for writing a new file and
      renaming without replacing anything (renameat2 `RENAME_NOREPLACE`, renameatx_np
      `RENAME_EXCL`, a hard link elsewhere), tested against SPC's behaviour, and installs SPC's
      allocator only with StegoCode.
- [ ] `ai-chat`, `mcp`, `medical` and `network` (`music` is built); a build without `network` never goes
      online and installs plugins from files.

Acceptance: Linux tests cover admission failure, stale/substituted reports, cancellation, crashes,
replacement and publication failure. Secrets never reach the media worker or public file broker.

## 3. StegoCode workspace

The workspace follows the [StegoCode roadmap](https://github.com/hobby-eng/stegocode/blob/main/docs/ROADMAP.md).
Medley takes the screen and its jobs from the StegoCode code rather than keeping a second copy
([open decision 8](ARCHITECTURE.md#open-decisions)).

- StegoCode works with JPEG now; MP3 carriers are planned in its core first. Files open in Medley
  never become carriers by themselves: the StegoCode window starts with an empty carrier list.
- The viewer never hints at StegoCode, for example by calling a photo a suitable carrier.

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

Later: progressive conversion, horizon, similar photos and recompressed preparation.
Specify and evaluate `fresh`/randomized recompression before recommending it.

Excluded: generation models inside Medley (generation goes through connectors, section 9), and
anything that runs while StegoCode is open.

Next viewer round:

- [x] Group by year, month, day or folder; two-level sorting (Sort by, If equal, by, each ascending or
      descending) and a filter bar that combines the search text, a tag, a format, a shape, a
      range of dates and a range of file sizes.
- [x] Panel switches (search bar, toolbar, filmstrip, status bar); more photo details (flash,
      exposure bias, artist, copyright, software, comment); Properties.
- [x] A platform module for system features, Linux first; Send to installed programs and drives;
      Set as desktop background; the image itself on the clipboard (`arboard`).
- [x] Print on Linux through the XDG Print portal (`zbus`), with a one-page PDF Medley writes
      itself in a memory file.
- [ ] Print on Windows (PrintDlgEx with GDI) and macOS (NSPrintOperation); more than one photo
      on a page.
- [x] Clean metadata by groups (location, camera and lens, dates, author, captions, previews,
      maker notes, XMP, software); a plain JPEG for StegoCode written without re-encoding.
- [x] An Effects tool with previews and strength: warmer, cooler, darker and blurred edges,
      vintage, lomo, infrared, film grain, fade, duotone, pencil sketch, pixelate, tilt-shift,
      halftone and coloured edges.
- [x] Levels and Curves in the editor over the histogram, for RGB or one channel, live in the
      preview; curves through up to sixteen points, smooth without overshoot.
- [x] More effects: oil paint and watercolour, colour pencil, raindrops, with a Size.
- [ ] Separate levels and curves kept for each channel at once; the curve's eyedropper,
      grid choice and saved settings.
- [x] Image → Channels: Swap colours, Extract channel and Remove alpha channel.
- [x] Image → Set DPI: the resolution saved JPEG and PNG copies record; copies keep their
      original's otherwise.
- [ ] The resolution in TIFF and WebP copies.
- [x] Pixel info: an eyedropper over the large photo that shows HEX, RGB and HSL and copies the
      HEX code, with a row of picked colours that saves as a text file.
- [x] Replace colour with a tolerance, keeping the shading or painting flat, picked on the photo
      or typed, with the pixels it changes shown on request.
- [ ] Replace colour inside a selection (once selections exist) and from a palette.
- [x] The editor shows the photo before editing and the live result side by side, or one above
      the other for a wide photo; Before and after switches to the single view with Show original.
- [x] Zoom and pan in the editor, linked between before and after; hold \\ to compare.
- [x] Batch actions: Convert…, Resize…, Rotate… and Combine steps… (Ctrl+B) write the selection
      or the list as new files into a folder, through a turn, a flip, a filter and auto level;
      Clean metadata… writes them without the groups ticked, the image data byte for byte.
- [ ] A Batch window (Ctrl+B) over the selection or the list: steps chained in a chosen order and
      saved as named presets (rename, convert, resize or fit, canvas to a ratio, border, turn by
      any angle, flip, apply or only set the EXIF orientation, colours, effects, sharpen, set DPI,
      clean metadata, tags, rating, album); adjustment steps can go through the photos one by one
      with Previous and Next, Apply to all selected, or skip a file; a preview of the results,
      progress, cancel, and nothing replaced.
- [x] Image information (key I) opens Properties, now its only row, which already gave chroma subsampling, baseline
      or progressive and megapixels, and now also the aspect, the recorded resolution with its
      print size, the largest good print at 300 DPI and a format that does not match the name.
- [x] SHA-256 of the file in Properties, worked out after the photo shows.
- [ ] Image information, the rest: a JPEG quality estimate,
      changing the DPI, colour depth, unique colours, size in memory, position in the list, load
      time, embedded extras, frames and pages, main colours with a small histogram, Copy all as
      text.
- [x] Help → Support…: the issue page and the version and system facts to copy, with no
      web page opened and nothing sent.
- [x] `docs/FEATURES.md`, the manual written from the command registry's texts in StegoCode's
      layout; `cargo xtask features` writes it, and `--check` and the plain test run fail when it
      is stale.
- [x] Help → Manual (F1): the same manual in a window; Keyboard shortcuts moved to Ctrl+F1.
- [x] Help: Report a bug, the new-issue page in the browser with the version and system filled
      in, no personal data, on a click only.
- [ ] Help: Check for updates (on a click only).

Later editor work:

- [x] Exposure in stops (linear light), Highlights and Shadows, white balance (temperature and
      tint) and vibrance in the colour tool.
- [ ] The white balance's picker for a grey spot, and these settings as Batch steps.
- [x] Selections in the editor: box or square, ellipse or circle, freehand lasso, polygon, with
      a soft edge and the outside chosen instead; cut out (trimmed, transparent), fill with a
      colour, copy to the clipboard with transparency.
- [ ] Expand, contract, add and subtract, move the outline; paste a cut-out into Join images;
      apply any tool only inside the selection.
- [x] Auto-crop borders in the editor: an even border found and shown in the crop box for a check.
- [x] Straighten in the editor: a slider up to 45° either way in tenths, previewed live, cut to
      the largest area inside.
- [x] Correct perspective in the editor: four corners dragged onto a page, stretched into a
      straight rectangle.
- [x] Split scanned photos: the photos on one scan found against the lid's even colour and each
      written as a new file.
- [ ] Auto-crop's tolerance slider, while scanning and in Batch; find a page's tilt and corners
      by itself, and straighten each photo a split finds.
- [x] Add text and Add watermark in the editor: one line in the system's bold sans font, sized,
      coloured, placed and shadowed, shown live (`ab_glyph`).
- [x] Draw in the editor: pen, line, arrow, box and ellipse, each stroke a step.
- [x] Join images: two to 64 photos in a row, a column or a grid, with a gap and a background
      colour or a clear one, as one new PNG or JPEG; the watermark as a Batch step.
- [x] Create panorama from photos taken along a row: each shift found by matching the overlaps,
      seams faded, cut to the shared strip.
- [ ] Panorama with turned and tilted shots (matching points, a cylinder or sphere), as a plugin,
      and Open in Hugin.
- [ ] Canvas tools: Join images as a free canvas (each photo moved, scaled, cropped and edited
      with every editor tool), filled shapes and an image watermark.
- [x] Save a copy can keep the metadata (date taken, camera, lens; GPS on its own switch).
- [x] Slideshow settings: random order, repeat or stop at the end, file name shown or hidden.
- [x] Open in hex editor for an installed GHex, Okteta, Bless or wxHexEditor on
      Linux, on the photo itself: the editor's Save replaces it, Save As writes a copy.
- [ ] A read-only hex view inside File structure (click a segment to see its bytes),
      and Open in hex editor for HxD on Windows and Hex Fiend on macOS.

Acceptance: synthetic folders cover each command; links survive renames made in Medley; no file
moves without a preview and a confirmation.

## 4a. Organizing

- [x] Albums and collections as references: a collection holds zero or more albums, albums can
      stand alone and carry categories; files stay where they are. Stored as small text files in
      `~/.local/share/medley`; Medley's renames and moves update them; missing photos are found
      again by name and size.
- [x] Add to album from the context menu (collection, then album); Move files to folder on
      request, with a preview of every move; a Collections panel (F8).
- [x] Arrange files by collections (collection folders with album folders inside), with a preview
      of every move, no replaced files and albums that follow.
- [x] Browse menu: Photos, Albums, Collections, Tags, Dates (years, months, days).
- [x] Shelves for Photos, Video, Music and Books, each with how many files its albums hold, in a
      panel of their own; a collection and its albums stand on one shelf, and an album of music
      or books opens in Music or Books. The Video shelf fills once video plays.
- [x] Map and People in Browse, with the map and face grouping.
- [x] Favorites: a star on photos, a built-in Favorites collection first in Browse with the
      categories Travel, Family, Nature and New category…; stored only in Medley's lists.
- [x] Selection rows in Edit: Select all, Select none, Invert selection.
- [x] More photo sort orders (path, date modified, pixel size, orientation, aspect ratio);
      albums sorted by name, date, folder and category.
- [x] Map of photos with GPS positions; tiles load from the network in the public viewer only,
      once allowed, and stay a week in the cache.
- [x] Edit metadata for JPEG: description, author, copyright, date taken and keywords written to
      EXIF and a new XMP block as a copy, never over the original.
- [x] Edit metadata: an XMP reader so existing XMP is updated too, separate EXIF and XMP tabs,
      the place as coordinates, PNG, and a sidecar instead of a copy.
- [ ] Edit metadata: the place chosen as a city from a list kept on the computer.
- [x] Tags and captions written to XMP: a `photo.jpg.xmp` sidecar by default, read back when a
      folder opens and moved along with its photo, and the XMP of saved copies.
- [x] Face grouping and People: YuNet and SFace on `rten`, behind one adapter
      (`src/media/faces.rs`), fetched on a click from the OpenCV Zoo and checked by SHA-256;
      Browse, People; Find photos with this face; Rotate, Auto by content. Models with
      non-commercial weights only as optional downloads under their own licences.
- [x] Import from a scanner on Linux through SANE: one page after another or the whole feeder,
      both sides where it can; 150, 300 or 600 dpi, colour, grey or black and white, JPEG or PNG,
      into a chosen folder as new files named by date and number.
- [ ] Scanning on Windows (WIA) and macOS (ImageCaptureCore), a preview strip of the pages, a
      name pattern and scanning into an album.

Acceptance: synthetic folders cover each command; links survive renames made in Medley; no file
moves without a preview and a confirmation.

## 4b. Formats

Decided codecs for the formats stage; exact versions are pinned when it starts. Medley stays
MIT OR Apache-2.0 and keeps risky C parsers out of the main process.

- [ ] Base: `image` 0.25 for PNG, TIFF, GIF, BMP, ICO, TGA, QOI, OpenEXR, WebP and AVIF (saving
      through `ravif`); JPEG reading with `zune-jpeg`, at reduced scale for first thumbnails.
      Read so far: PNG, TIFF, GIF, BMP, ICO, TGA and WebP.
- [ ] JPEG saving with mozjpeg (IJG, Zlib and BSD-3), which encodes only Medley's own pixels.
- [ ] WebP: `image-webp` to read and save without loss; libwebp (`webp`) only for lossy saving,
      never for reading untrusted files.
- [ ] JPEG XL: `jxl-oxide` to read, `zune-jpegxl` for lossless saving, thin bindings to libjxl
      (BSD-3) such as `jxl-sys` for lossy saving. Not `jpegxl-rs` or `jpegxl-sys`, which are
      GPL-3.0, nor the AGPL `jxl-encoder`.
- [ ] RAW (CR3, NEF, ARW, RAF, ORF, RW2, PEF, CR2), DNG and CinemaDNG with `rawler` (LGPL) in an
      isolated helper process; raw data saved as DNG 1.7 with JPEG XL compression. Done: raw
      files shown by the preview the camera keeps in them, with the camera's facts
      (`media::raw`); developing the sensor's data is still to come.
- [ ] HEIC and HEIF with libheif (`libheif-rs`, LGPL) only in an isolated helper; AVIF offered
      for saving; HEIC saving only through libheif with kvazaar (BSD), never x265 (GPL). Done:
      HEIF and AVIF shown through FFmpeg, an outside program, where installed (`media::heif`);
      saving them is still to come.
- [ ] Metadata: `kamadak-exif` to read, `little_exif` to write; resizing with
      `fast_image_resize`.
- [ ] Quality settings for every save format: ready levels, and every encoder parameter under a
      fold; conversion from any supported format to any other.
- [ ] PSD (the flattened composite with `zune-psd`; layers are not saved), OpenRaster (own reader
      on `zip`, `roxmltree` and `png`), TTF and OTF font previews (`skrifa`, `swash`), and DICOM
      as an ordinary image (first frame, brightness and contrast). Done: PSD and PSB by their
      merged picture with Medley's own reader (`media::psd`), no crate needed; TTF, OTF and TTC
      fonts by a sheet of their letters drawn with `ab_glyph` (`media::font`); DICOM by its first
      frame, windowed, with Medley's own reader (`media::dicom`).

Several images in one file share one model: each frame or page has a composited picture for the
strip and the viewer and its stored bytes for saving, so one frame or page can change and the
rest stays as it was.

- [ ] A frame or page strip, Page Up and Page Down, save chosen pages, split and join pages.
- [ ] Frames: GIF (`gif`), APNG (`png`), animated WebP (`image-webp`, an own writer that copies
      untouched frames), AVIF and HEIF sequences and bursts (libheif helper), JPEG XL animation,
      MPO stereo pairs (own reader of the multi-picture index; HDR gain-map photos are not
      stereo pairs), ICO and ICNS sizes (`ico`, `icns`).
- [ ] Multipage TIFF (`tiff`): an edited page is appended and one pointer changes, so the other
      pages keep their compression, depth and tags; `fax` for bilevel pages. HEIF, AVIF and
      JPEG XL re-encode every image, so they save as a copy.
- [ ] Documents: PDF viewing with `hayro` in a child process with limits, page editing with
      `lopdf` (reorder, delete, insert, rotate, split, merge, replace a page with an edited image,
      saved incrementally), PDFium only as a fallback plugin; DjVu with `djvu-rs` in a sandboxed
      plugin; MuPDF (AGPL) and Poppler (GPL) are never linked or shipped (an installed Poppler
      draws pages meanwhile, below).
- [ ] Comic archives: CBZ (`zip`), CBT (`tar`), CB7 (`sevenz-rust2`) and CBR (`rars`; unrar is
      never linked or shipped, an installed one reads CBR meanwhile), with `ComicInfo.xml` (series, number, writer, year, right-to-left reading).
- [ ] E-books: EPUB, FB2, MOBI and AZW3 metadata, TXT, and DOCX or ODT metadata: title, author,
      series and number, language, year, ISBN, genre and cover, sorted and grouped like the photo
      catalogue; a simple reflowed text view; books with DRM are detected and not opened;
      a Calibre library can be imported read-only from its `metadata.opf` files.
- [x] Reading mode for books, PDF, DjVu and comics: bookmarks, notes attached to a place, and
      Continue reading from the last place or a chosen bookmark; kept in Medley's own data,
      never written into the file; notes exported as text. CBZ and EPUB (as reflowed text) are
      read in Medley with `zip`; PDF, DjVu and CBR pages come, until the readers above are
      built, from the system's own `pdfinfo` and `pdftoppm`, `djvused` and `ddjvu`, and `unrar`
      where installed, run as
      separate programs, never linked or shipped with Medley.

## 4c. Motion photos and video

Playback and conversion run in an isolated helper process that parses the media and returns
frames and sound; the helper has no access to files beyond the one it plays, the network, the
sound system or the microphone, and Medley plays the sound.

- [ ] Motion photos: Samsung and Google (MP4 after the JPEG, found through XMP or the Samsung
      trailer) and iPhone Live Photos (photo and MOV linked by their content identifier), played
      in the photo window. HEVC is needed from the start.
- [ ] Video files (MP4, MOV, MKV, WebM, AVI, MPG, WMV) with thumbnails and an inline player.
      Codecs come from each system: GStreamer from the distribution or the Flatpak runtime on
      Linux (`gstreamer` crates), Media Foundation on Windows, AVFoundation on macOS. Windows
      without its HEVC extension gets a clear message with a link to it.
- [ ] An optional codec pack with royalty-free codecs only (AV1, VP8 and VP9, WebM, MKV, Opus,
      Vorbis, FLAC, AC3), signed and downloaded on a click, run as the sandboxed media helper;
      H.264, HEVC and AAC always come from the system.
- [ ] The helper is isolated with each system's means: Landlock, seccomp and rlimits on Linux,
      AppContainer and job limits on Windows, the sandbox on macOS.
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
- [x] Tools → File associations on Linux: the program for each photo type shown, Medley made the
      default for the ticked ones through its own desktop entry and `gio mime`, the replaced
      programs kept and put back on request.
- [ ] File associations on Windows (the default-apps settings page; no program may set defaults
      itself) and macOS (NSWorkspace with the person's confirmation), more format groups as they
      come, and the offer once after installation.
- [ ] Native IPC, input, protection, cleanup, signing and packaging tests on Windows and macOS.
- [ ] Personal copies, if they still apply after the split: signature verification before
      repacking, manifest-checked identity changes, retained licenses and provenance.

Acceptance: verified artifacts per OS/architecture; runtime evidence separate from cross-compilation.
Installing, upgrading and removing work on each system, and removal leaves no file association
behind. Refuse StegoCode operations without required protections. Test Linux binary portability
before claiming it.

## 7. Music and audio

- [x] Playback of MP3, AAC, ALAC, FLAC, Ogg Vorbis, WAV and AIFF with pause, seek, volume and
      next track: decoded in Medley with `symphonia`, the sound handed to PipeWire's `pw-cat` or
      ALSA's `aplay` on Linux.
- [ ] Opus playback, and sound out on Windows and macOS with their platform backends.
- [x] Tags and covers read (ID3v1/ID3v2, Vorbis comments, MP4 tags) with `lofty`; edited tags go
      into a copy of the track.
- [x] Browse → Music sorts by album, title, artist, year, genre or file name.
- [x] Music in Medley's collections and albums, on a Music shelf beside the photos.
- [x] Playlists with M3U import and export.
- [ ] Sort files into folders by their tags, with a preview of the moves before anything changes.

Acceptance: public sample files cover every tag format; moves can be previewed and undone.

## 8. Mobile platforms

- [ ] Evaluate Android isolated services and an iOS design without desktop child processes.
- [ ] Specify touch entry, input protection, file access and background/lock cleanup.
- [ ] Adapt folder/photo navigation; test on native devices.

Acceptance: platform-specific threat models, lifecycle tests and measured protection reports.

## 9. Plugins

Each optional module is written once as a separate, signed helper program with its own models.
A build option decides whether it ships inside the package, can be downloaded from the project's
GitHub Releases (Settings → Plugins, with size and licence, removable), or is left out. The base
keeps small generic hooks that plugins fill: extra formats, frame or slice navigation, extra
metadata fields for sorting and filtering, overlay tools and tool windows with parameters.

- [ ] Photo AI on `rten`, each model downloaded on a click, permissive weights only: content
      search and tags (SigLIP 2), background removal (BiRefNet lite), selecting and removing
      objects (SAM 2.1 tiny with MI-GAN or LaMa), upscaling (realesr-general-x4v3), denoise and
      deblur (NAFNet), colorizing (DDColor). Face restoration waits for a cleanly licensed model.
- [x] OCR offline: PaddleOCR models on `rten` (PP-OCRv6 small for English, German, French,
      Italian, Spanish and Chinese; eslav PP-OCRv5 for Russian; about 39 MB in all, checked on
      rten 0.28), the model chosen per line or by the chosen languages; text selectable over the
      image; searchable PDF written with `pdf-writer`.
      Tools → Recognize text… reads the selected photo, choosing the reader per line; choosing by
      the person's languages, text selectable over the image and a searchable PDF are still to
      come.
- [x] Offline translation: Tools → Translate… with `fxtranslate` and Firefox's models, one download
      per direction through English, for the seven interface languages; Recognize text hands its
      text over.
- [ ] Translation of a selected word, sentence or page in PDFs, books and OCR text: online first
      when connected, through DeepL, Claude, ChatGPT or Google Translate with the person's own
      key (never built in), off until a service is chosen and with a warning before the first use
      that the text leaves the computer; a language model may also get the previous paragraph and
      a glossary of names and terms; a whole page translates at once. Offline, or without a key,
      `fxtranslate` with Mozilla's Firefox Translations models (MPL-2.0) translates, one download
      per direction through English, for the seven interface languages.
- [ ] A dictionary for a selected word, offline, one pack per language: meanings with part of
      speech, pronunciation, examples and the base form of an inflected word. Packs built from
      English Wiktionary (kaikki.org) and CC-CEDICT for Chinese, licensed CC BY-SA 4.0 with
      attribution and a link to each entry, without audio; looked up with `fst` and `ruzstd`;
      Chinese word boundaries with `icu_segmenter`.
- [ ] Each online service's data terms shown before its first use (for example, DeepL's free
      plan may keep the text).
- [ ] Panorama from overlapping photos: matching points, overlap estimate, cylindrical or
      spherical projection, seam blending, crop, manual fixes; Open in Hugin when installed.
- [ ] An MCP server (`rmcp`) behind one stdio entry, `medley mcp`, so the person's own assistant
      (Claude Desktop, Claude Code, Codex, Gemini's Antigravity, Kimi Code, Qwen Code, LM Studio
      and others, also offline with local models) can search, tag and sort the library; every
      tool annotated, every change previewed and confirmed in Medley, text from files treated as
      untrusted.
- [ ] An AI chat panel (`ai-chat`) talking to AI providers with the person's own API key, kept in
      the system keyring and never built in; the same tools as the MCP server.
- [ ] Image generation through connectors only: cloud services with the person's own key, and
      programs already installed (A1111-style APIs, ComfyUI); the photo that leaves the computer
      is shown first.
- [ ] Sharing: Pinterest and Flickr with the person's own key, DeviantArt with Medley's public
      client (OAuth with PKCE), sign-in in the system browser, tokens in the keyring; location
      removed before every upload, every upload previewed. For sites without an upload API,
      Prepare for… saves a fitting copy and opens the site's upload page.
- [ ] Remote locations: drives the system mounts (GVfs, network drives and UNC paths, `/Volumes`)
      listed under Network in the tree; own connections for SFTP, FTPS, WebDAV, SMB, S3-compatible
      storage, Dropbox, OneDrive and Google Drive (`opendal`), with ranged reads for previews and
      local thumbnail caching; plain FTP only with a warning.
- [ ] Sync on top of remote locations, incremental by a manifest: backup, mirror, two-way and
      import; the selection, an album or a collection laid out by names, dates or original
      folders; standing rules per album; every deletion only after a preview; albums, tags and
      favorites shared between computers; nothing from StegoCode is ever synced.
- [ ] Medical module (`medical`): what an online assistant is shown of a scan, without the
      patient's data and only when asked. A viewer and organizer, not a medical device. Done:
      NIfTI, NRRD and MetaImage, window presets, measurements in millimetres, playback, three
      planes and a maximum intensity projection, every DICOM tag with search, arrows and notes
      kept apart from the file, copies without patient data as DICOM, PNG, JPEG, GIF or MP4,
      import from hospital discs, and patient, study, series, scan type and body part as optional
      orders, groups and a filter, with an album for each patient.

## 10. Interface languages and accessibility

- [ ] Interface text in English, German, Chinese, Russian, French, Italian and Spanish, in
      per-language catalogs apart from the code, with the same mechanism as StegoCode; the
      hosted StegoCode window follows Medley's language.
- [ ] Shared widgets and theme taken once from StegoCode as a Slint library (`slint-build`),
      Medley's own widgets and skins kept in Medley, renders unchanged in the three themes.
- [ ] Accessibility: screen readers through Slint's `accessibility` feature (after StegoCode keeps
      every secret field out of the accessibility tree), keyboard-only use with visible focus,
      nothing signalled by colour alone, WCAG AA contrast in every theme, a text size setting and
      a high-contrast theme.

## Release signatures

- [ ] Detached ML-DSA-87 and SLH-DSA signatures over `SHA256SUMS`, next to platform signatures and
      provenance, as planned for StegoCode.

Record ciphers belong to stego-core and the [StegoCode roadmap](https://github.com/hobby-eng/stegocode/blob/main/docs/ROADMAP.md).

## Not planned unless asked

Ratings, colour labels and pick flags; shifting the date of many photos; import from a memory card
or phone; copy or move to preset folders with one key; zoom helpers; contact sheets; GPX tracks;
smart albums; Analyze, MINC and pathology slide formats; WMF and EMF.

## To decide

- PDF and the RAR, 7z and DjVu readers in the base program or as plugins.
- OCR engine: PaddleOCR on `rten` (checked) or Tesseract as a second plugin.
- A newer `zune-jpeg` for reduced-scale thumbnail decoding.
- Arranging files by collections: whether a photo in several albums moves or is copied.
- The program's name.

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
| Audio tags        | `lofty` (used)                            | Formats, write safety, maintenance.         |
| Audio decoding    | `symphonia` (used)                        | Formats, licence (MPL-2.0), size.           |
| Models            | `rten`                                    | Operators, speed, memory (checked for OCR). |
| PDF               | `hayro`, `lopdf`, `pdf-writer`            | Rendering fidelity, limits, incremental.    |
| Remote storage    | `opendal`                                 | Backends, ranged reads, maintenance.        |
| OAuth             | `oauth2`, `keyring`                       | PKCE, loopback redirect, platform stores.   |
| Linux packages    | `cargo-deb`, `cargo-generate-rpm`         | Reproducibility, desktop-file handling.     |
| Windows installer | `cargo-wix` (WiX), NSIS, Inno Setup       | Associations, signing, uninstall.           |
