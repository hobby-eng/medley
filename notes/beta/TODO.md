# Medley beta: requests and their state

Every request from the owner in the beta session of 2026-12-12, in the order given. State: done
(committed), code (written, not committed), next, decide (needs the owner's answer), later.

## Viewer and menus

1. done. Menu bar rebuilt from command tables: File, Edit, View, Image, Tools, Help, with
   submenus (Photos as, Sort by, Group by, Zoom, Theme, Detail level, Adjust) and common shortcuts
   shown in every row. Image operations live in Image, not in Edit.
2. done. Context menu on a photo with the main commands and their shortcuts.
3. done. Open photo… shows one photo in a window of its own that closes on its own; the open
   folder or collection stays as it was. Add photos… adds to the current list.
4. done. Grouping by month or folder with headings in grid, list and table; table headers sort.
5. done. Find exact duplicates (SHA-256); move the extra copies to the system trash after a
   confirmation (gio trash); the copy with the shortest name stays.
6. done. Zoom: fit, actual size, zoom in and out; slideshow with Previous, Pause, Next.
7. done. File structure window; About with a copy-link button instead of a dead link.
8. done. StegoCode… in Tools. Ctrl+F5 is only the default: Settings… records another shortcut,
   also a sequence of up to three steps (Ctrl+F5 then P); a build sets its default through an
   environment variable.

## Editor and files

9. done. Editor fixes: Clean metadata as an editor tool (Figma 08), right-panel fields that fit,
   Reset edits also resets the colour sliders.
10. done. Formats: read and write JPEG, PNG, WebP (lossless), TIFF, GIF, BMP (approved: image
    crate features; crates already in the local cache).
11. done. Save a copy in any supported format with its parameters: JPEG quality, target size in
    KB/MB or percent smaller; pixel size; keep the colour profile. A conversion mode for the
    whole folder or collection.
12. done. Batch rename of the folder or collection with templates, like a renamer: tokens for
    name, counter, date, extension; preview before anything changes; never replace a file.

## Organizing

13. done (bfb75f3). Collections and albums: a collection holds zero or more albums; albums can
    also stand alone. Right-click on one or several photos: Add to album, with the collection
    first and its albums in a submenu. Decided: albums hold references and files stay where they
    are; a separate Move files to folder… moves files on request. Albums are small files under
    ~/.local/share/medley.
14. done (351f412). Multiple selection (Ctrl+click, Shift+click, Ctrl+A) for the context menu and
    batch commands.
15. done. Map view of photos with GPS positions, as in digiKam. Decided: the public
    viewer may load map tiles from the network (OpenStreetMap or similar); StegoCode never uses
    the network. ARCHITECTURE.md and ROADMAP.md change accordingly. An HTTP client crate needs
    consent when the map is built.
16. done (fc32857). Large folders (10,000 photos) without a database: no photo limit at all;
    only visible tiles are built; visible photos decode first on several threads; JPEG decodes at
    a reduced scale; the freedesktop thumbnail cache (~/.cache/thumbnails) is read and written,
    with a switch in Settings.

## Research

17. running. Face grouping: a deeper comparison of detectors and recognizers, what other
    programs use, licences, sizes (session face-research, result in
    tmp/face-grouping-2026-12-12/FACE-GROUPING-2.md).
18. answered. digiKam's reduced preview: embedded JPEG previews for RAW, reduced-scale JPEG
    decoding, and its own thumbnail database.

## Original beta task

19. next. Render all screens in three themes and fix what looks wrong.
20. done. README, ARCHITECTURE (Implementation status), ROADMAP checkboxes.
21. next. Release build copied to dist/Medley; report to the owner.

## Added later in the session

22. done. Context menu: Open with ▸ (system programs for the file type), Open containing folder
    (selects the file in the file manager), Rotate ▸ left, right, 180°, Tags ▸ Add tag…, Remove
    tags, Rename…, Convert…; the same commands in the menu bar where they fit.
23. later. Rotate ▸ Auto by content (where the top of the photo is) and Find photos with this
    face: both need the face or scene model, so they come with face grouping. EXIF orientation
    is already applied on display.
24. answered. Non-commercial face weights (EdgeFace, GhostFaceNets, AdaFace) cannot be bundled
    with an MIT OR Apache-2.0 program; offer them as optional downloads under their own licence.
25. answered. A Bitcoin donation address is common for open projects; use a dedicated address,
    promise nothing in return, check local law. Nothing goes into the repository unasked.
26. done. Preview and full screen show the photo at full quality: photos above 16 MP decode at
    screen resolution for viewing (now 1100 × 700) and at full resolution for 100 %.
27. answered. digiKam downloads its face models on first use, mainly for size, also for licences
    and updates; Medley follows the same approach.
28. answered. Albums need no database: one small text file per album with the photo paths, one
    per collection with its albums. Renames and moves made in Medley update the links; links to
    files moved elsewhere show as missing and can be found again by name and size.
29. later, with 13. Arrange files by collections: move the files on disk into folders that follow
    the collections and albums (collection folder, album subfolders), with a preview of every
    move, no replaced files and updated links. Open: a photo in several albums moves to the
    first one and stays linked from the others, or is copied; ask when it is built.
30. done (bfb75f3; Map not yet). Browse (its own menu, like digiKam): Photos, Albums, Collections, Tags, Dates, Map,
    People, each with a shortcut. The main area then lists albums, collections, tags or a date
    tree (years, months, days) instead of the photos; choosing one shows its photos.
31. later, with faces. People in Browse: the persons found by face grouping.
32. done (351f412). More sort orders for photos: path, date taken, date modified, image size (pixels),
    orientation, aspect ratio, GPS position; later rating, labels, faces and visual similarity.
33. done (bfb75f3). Albums sort by name, date, folder and category; albums get categories (like
    tags for albums).
34. done. Editor filters: black and white, sepia, a few tints, negative (invert).
35. later. Edit EXIF fields and the GPS position: coordinates, or a city chosen from a list (a
    built-in city list, for example GeoNames cities with population above 1000, public
    licence CC BY 4.0); at least the city when the exact place is unknown.
36. answered. Face research done: YuNet_n + SFace on tract recommended; EdgeFace-S or
    buffalo_l only as an optional non-commercial download (FACE-GROUPING-2.md).

## From the feature survey (VIEWER-FEATURES.md): not planned

Decided: none of these is added unless the owner names it. Item 45 (slideshow interval) was
already done in Settings.

37. only on request. Ratings, colour labels and pick/reject flags, stored in XMP.
38. done. Keep metadata in saved copies (date taken, camera), with GPS optional; today a copy
    loses them.
39. done (sidecar photo.jpg.xmp; copies on request). Tags and captions written into the files (XMP), not only for the session.
40. only on request. A filter bar (rating, label, tag, format, date range).
41. only on request. Shift the date and time of many photos at once.
42. only on request. Import from a memory card or phone.
43. only on request. Copy or move to preset folders with one key.
44. only on request. Zoom helpers: keep the zoom between photos, hold a key for 100 %, a navigator.
45. done. Slideshow settings: interval, order, repeat (now fixed at 5 seconds).
46. only on request. Set as wallpaper; copy the image itself to the clipboard.
47. only on request. Blur or pixelate an area.
48. only on request. Batch processing with presets and a watermark.
49. only on request. Contact sheets and printing.
50. only on request. Geotagging: drop on the map, copy coordinates, GPX tracks.
51. only on request. Smart albums (saved searches).

## Forwarded from the StegoCode session

52. next (docs only). Record the decided codec set for the later formats stage in ROADMAP.md:
    image 0.25 base (AVIF via ravif), zune-jpeg reading, mozjpeg saving, image-webp reading and
    lossless saving with libwebp only for lossy saving, jxl-oxide reading, zune-jpegxl lossless
    and own thin libjxl bindings for lossy (never jpegxl-rs/jpegxl-sys, GPL), rawler in an
    isolated helper with DNG saving, libheif (+ kvazaar) only in an isolated process, kamadak-exif
    and little_exif, fast_image_resize; Simple levels and Advanced parameters for every format.
53. answered (VIDEO-RESEARCH.md); decided: the sandboxed helper returns audio to Medley, which plays it; the helper gets no sound or microphone access. Motion photos and video in the photo window: Samsung/Google motion
    photos (MP4 after the JPEG, XMP), iPhone Live Photos (HEIC/JPEG + MOV), video files (MP4,
    AVI, MKV, MOV, WebM); Linux codec stacks (GStreamer, LGPL FFmpeg, OpenH264); transcoding with
    format, codec, quality, size and resolution; memory and binary size. StegoCode stays JPEG
    only.

## Owner's choices from the survey (asked to add)

- 38: Save a copy gets a switch "Copy metadata" (date taken, camera, lens; GPS as a separate
  switch); off keeps today's behaviour.
- 39: Tags in files. Proposal: a sidecar `photo.jpg.xmp` beside the photo by default (the original
  stays untouched; digiKam, darktable and Lightroom read it), and the tags written into the XMP of
  saved copies. Confirm with the owner.
- 45: Slideshow settings: seconds between photos (done), random order, repeat or stop at the end,
  file name shown or hidden.

## Owner's report from running dist/Medley

54. done (4f67339). The folder tree shows only the parents and children of the open folder. It must show
    all folders as a tree (places such as Pictures, Home, drives and the file system), with the
    open folder highlighted and its siblings visible; any folder expands without opening.
55. after the large-folders session. Fix round for REVIEW-1.md (14 findings).
56. done (ff69918). A target file size in KB or MB for every save format, not only JPEG: JPEG searches the
    best quality under the limit; lossless formats (PNG, WebP, TIFF, GIF, BMP) first compress
    harder where they can, then shrink the pixel size until the file fits.
57. decided (owner, 2026-12-17): no rename; Medley keeps its name. Was: rename Medley to MediaMedley? Touches the repository, crate, binary, window title, settings folder (~/.config/medley), docs and Figma; ask before any change.
58. later (asked). Snap and Flatpak packages for Medley and StegoCode on Linux. Inside the sandbox
    Zenity, `pkexec` memory preparation, `gio` launching and trash, and parts of SPC process
    protection behave differently: use XDG portals (FileChooser, OpenURI, Trash) and re-verify
    every StegoCode protection inside each sandbox before release. Forwarded to the StegoCode
    session for its own packaging.
    StegoCode session note for the ROADMAP entry: in Flatpak and Snap, Zenity becomes XDG portal
    dialogs; SPC's systemd no-swap scope needs systemd session-bus access; pkexec for locked
    memory is unreachable and the host limit is inherited, so StegoCode in Medley meets the same
    limits; a protection that cannot be met refuses the operation, never weakens it. Plan Flatpak
    and Snap beside .deb, .rpm and AppImage in ROADMAP section 6.
59. next. Dates at three levels: Group by gets Year, Month and Day (beta session, in the review-fix
    round, since order.rs is busy now); Browse → Dates shows a tree of years, months and days,
    and choosing one shows all its photos, at whichever level is chosen (albums session, with
    item 30).
60. next (albums session; decided). Favorites: a star on a photo marks it as a favorite; Favorites holds
    categories such as Travel, Food, Cars and others the person adds. Proposed shape: Favorites
    is a built-in collection whose albums are the categories; the star adds to it without a
    category.
61. next (beta session, after the large folders). File → Send to ▸ (email through xdg-email with
    the photo attached, a mounted removable drive, another folder) and Set as desktop background
    in the Image menu and the context menu (GNOME through gsettings picture-uri and
    picture-uri-dark, KDE through plasmashell D-Bus; the photo is copied to
    ~/.local/share/backgrounds first, so moving it later keeps the background).
62. decide. Reduced-size JPEG decoding for first-time thumbnails needs a newer zune-jpeg as a
    direct, exactly pinned dependency (the locked 0.5.15 lacks it); the large-folders session
    asks for the owner's consent. Without it, a JPEG decodes at full size once and its
    thumbnail then comes from the cache.
63. decided: system dialog through zbus =5.19.0 (already in Cargo.lock through Slint, no download), own small PDF writer; round 2. File → Print… (also in the photo context menu) with the system print dialog. On Linux the dialog comes from the XDG
    Print portal over D-Bus; it needs a file descriptor of a PDF, so Medley would need a D-Bus
    library with descriptor passing (for example `zbus`, a new crate needing consent and an exact
    pin) and a small own PDF writer that embeds the JPEG. Without a new crate: print through CUPS
    `lp` after Medley's own print dialog (printer, copies, paper, fit), without the system dialog.
64. next (albums session, with multiple selection). Edit → Select all (Ctrl+A) and Select none.
    Edit → Find (Ctrl+F) exists since b7c1f9f at the bottom of the Edit menu; the owner did not
    see it, so check which binary he runs and whether the row is visible.
    Decided for 60: built-in Favorites collection, first in Browse, not deletable; categories
    Travel, Family, Nature and New category…; "." and the context menu toggle the star; All
    favorites first; album names unique within a collection; the star lives only in Medley's
    lists, never in files or sidecars.
65. next (beta session fix round). View → panel switches beside Folders panel, Details panel and
    Menu bar: Search bar (search, sort and group row), Toolbar (view buttons), Filmstrip, Status
    bar; each remembered in settings.txt. A Collections panel switch comes with the albums
    session's sidebar.
66. decided (owner, 2026-12-13; a round after round 2). Hex view of a file, Advanced only, no byte editing: a built-in read-only hex view in Tools → File
    structure… (click a segment such as APP1, the image data or an appended motion-photo MP4 to
    jump to its bytes), plus Tools → Open in hex editor for an installed GHex, Okteta or Bless
    through the Open with mechanism (Windows: HxD; macOS: Hex Fiend; shown only when found). Read-only: Medley never changes originals; the view loads only the visible lines.
67. next (beta fix round, asked). Photo details like Shotwell's: add Flash, Exposure bias,
    Artist, Copyright, Software and Comment (EXIF UserComment and ImageDescription, and the JPEG
    COM segment); show Camera make and Camera model, Exposure time, Aperture, ISO, GPS latitude
    and GPS longitude as separate rows. Present already: Location (path), File size, Dimensions,
    Focal length, date taken. Files: src/media/exif.rs, viewer/io/inspect.rs, media/container.rs.
68. next (approved; add more effects: coloured vignette, film grain, tilt-shift, fade, duotone, pencil sketch, pixelate). Editor tool Effects, like gThumb's: a grid of
    small previews of each effect on the current photo and a strength slider 0–100; Warmer,
    Cooler, Darker edges (vignette), Blurred edges, Vintage, Lomography, Halftone, Infrared, plus
    the existing black and white, sepia and negative. Own code on the `image` crate, no new
    dependency, a few kilobytes. Each effect is an undoable step. After editor.slint is free.
69. decided. The shared thumbnail cache is off by default; Settings turns it on (passed to the
    large-folders session for its follow-up commit).
70. decided (face-research session). Face grouping uses YuNet_n + SFace fp32 on rten, behind one
    adapter file; rotate by EXIF before detection; skip very small faces.
71. next (beta fix round; arboard =3.7.0 approved as a direct dependency with image support). Context menu and Edit menu: Copy to clipboard, the image itself
    (Ctrl+C), beside Copy file path. Slint's clipboard holds text only; options: `arboard`
    (already in the lock file through Slint) as a direct dependency with image support, which
    needs consent, or `wl-copy`/`xclip` when installed.
72. next (albums session). Edit → Invert selection (suggested Ctrl+Shift+I) beside Select all and Select none.
73. next (beta fix round, asked). Two-level sorting and combined filters: Sort by and Then by
    (for example date, then file size), each ascending or descending, in the toolbar and View →
    Sort by; filters that combine (text, tag, format, date range, file size range,
    orientation), all applied together, with Clear filters. The albums session's extra sort
    orders plug into the same lists.
74. decided (placement). Edit: Undo, Redo, Reset edits | Select all, Select none, Invert
    selection | Find. View → Sort by ▸ (orders, Then by ▸, Ascending, Descending), Group by ▸
    (No groups, Year, Month, Day, Folder), Filter bar (Ctrl+Shift+F) with Clear filters beside
    the panel switches. The context menu keeps only actions on the photo.
75. done. View → Split horizontally / Split vertically: the work area splits into two independent galleries, left and right or top and bottom, each with its own folder, view and selection (many photos on each side), not Compare.
76. next (asked). Pixel info, an eyedropper: Tools → Pixel info (key suggestion: P) in Preview and
    full screen; hovering shows the colour under the pointer as a swatch with RGB, HEX and HSL and
    the pixel position; a click copies the HEX code and adds the colour to a picked-colours list
    in the details panel, where each value copies on click and the list saves as a text file.
77. next (beta round, asked). Help menu: Manual (F1; an offline manual window built into Medley
    from docs/MANUAL.md), Keyboard shortcuts (Ctrl+F1), Support (how to report a problem: the
    project's issue page as a copyable link and the version and system facts to paste; Support…
    itself opens no web page, Report a bug… opens it in the browser), About Medley.
78. next (beta round 2, asked). Context menu → Properties… (Alt+Enter): a window with every fact of the file in one place: name, folder, size, dates (taken, modified, created), dimensions, format and coding, permissions and owner, camera data, GPS, and the structure; values copy on click.
79. done (city list left). Edit metadata: one window with two tabs, EXIF and XMP; author, copyright, caption, keywords,
    date and place written to EXIF and XMP consistently (Metadata Working Group
    rules); Advanced shows and edits each standard on its own. Saved as a copy or a sidecar,
    never over the original.
80. next (approved, round 2). Batch modes: batch rename exists as Tools → Rename photos… and batch convert as
    Tools → Convert photos…, both on the shown list (on the selection once multiple selection
    lands). Proposal: one Batch window that chains steps (rename, convert, resize, rotate,
    clean metadata) over the selection or the list, with a preview and progress.
81. decided (round 2): Send to only through installed programs, no network code in Medley. Send to ▸ services. Without network code in Medley: Email (xdg-email, the mail
    program attaches the file), Telegram Desktop (`-sendpath`), Bluetooth (bluetooth-sendto), a
    phone through KDE Connect, the Dropbox or Google Drive folder when their desktop client or
    GNOME Online Accounts provides one (the client uploads), a removable drive, a folder; only
    the programs found on the computer are listed. Direct uploads to Google Drive, Dropbox or
    Facebook would mean network access and account sign-in in Medley, which the roadmap
    excludes today: the owner decides.
82. approved by the owner (interface text only; code, comments, docs and commits stay English); same mechanism as StegoCode; wired after the albums and round-2 sessions. Interface languages in a module of their own: English, German,
    Chinese, Russian, French, Italian, Spanish. The workspace rule says "English only … no
    localized strings", so the owner must confirm the exception: translated interface text for
    Medley (and StegoCode's window, in its own session) in separate translation files, while
    code, comments, documentation and commits stay English. Design without new crates: a Slint
    global `Tr` whose pure callback looks texts up in per-language tables embedded at build
    time (slint-build bundled translations would need a download); a Language choice in
    Settings, the system language by default. About 250 texts; machine translations need a
    native speaker's check, Russian by the owner.
    StegoCode note for 82: StegoCode adds the same seven languages with Slint `@tr` and .po
    catalogs in `translations/`, and `stegocode::Appearance` gains a language field that Medley
    passes when it opens the workspace. Medley should use the same mechanism (asked StegoCode
    which: slint-build bundled translations or the gettext feature, and which crates).
83. asked now (owner, 2026-12-13; see 125). Scanning on Linux goes through SANE, already installed here (libsane1 1.4.0,
    sane-utils with `scanimage`, sane-airscan for network scanners). No new crate: Medley can run
    `scanimage` as a helper (File → Import from scanner…) and receive a PNG or TIFF; a page at
    300 dpi in colour is about 26 MB of pixels while scanning, 600 dpi about 105 MB. Windows
    needs WIA and macOS ImageCaptureCore later. Not planned unless the owner asks.
84. next (round 2, asked). Levels in the editor (Image → Adjust ▸ Levels…, and in the colour
    tool): a histogram with input black point, white point and gamma, and output range, for RGB
    together or for red, green and blue separately; live preview; one undoable step.
85. next (round 2, asked). Curves beside Levels (one window, tabs Levels and Curves): RGB, Red,
    Green or Blue; the channel's histogram under a curve whose points are added by a click, moved
    by dragging and removed by a double click; an eyedropper that marks a picked pixel's value
    on the curve; a 4×4 or 10×10 grid; hold to see the original; Reset, OK, Cancel; Keep
    settings for next time. Own code, no new crate.
86. next (round 2, asked). Clean metadata choices in the Batch step and the editor's Clean tool:
    all, or groups (location, camera and lens, dates, author and copyright, captions and keywords,
    previews, maker notes, XMP, software and history); colour profile kept unless chosen.
    Advanced: "Plain JPEG for StegoCode", a lossless rewrite to StegoCode's "plain" form.
87. rule (owner). Medley targets Linux, Windows and macOS: every library and system feature must
    be checked for all three. Image libraries are pure Rust and portable; system features
    (chooser, open with, trash, show in folder, print, Send to, scanner, wallpaper) go through a
    platform module, Linux backend first, the item hidden where no backend exists. Windows: the
    `windows` crate 0.62.2; macOS: objc2 0.6.5 and objc2-app-kit 0.3.2 (all in the offline cache,
    pulled in by Slint; direct use needs consent). Running needs Windows and macOS machines or CI.
88. decided. Translations wait until StegoCode is finished and the Medley rounds are done.
89. rule (owner). Every session ends with a plain "all work is done, this session can be deleted".
90. decided. Crates for Windows and macOS backends approved: windows =0.62.2, objc2 =0.6.5,
    objc2-app-kit =0.3.2, objc2-foundation =0.3.2 (same versions Slint already locks; no download).
91. decided (round 2). Print on all three systems: Linux XDG portal through zbus; Windows the
    system print dialog (PrintDlgEx) and GDI through `windows`; macOS NSPrintOperation through
    objc2-app-kit. Windows and macOS compile-checked here; running them needs those machines.
92. video decisions for Windows and macOS: HEVC missing on Windows → a clear message with a link
    to Microsoft's HEVC Video Extensions; the media helper isolated with each system's means
    (AppContainer and job limits on Windows, the macOS sandbox); gstreamer, gstreamer-app,
    -video, -audio, -pbutils, glib and cpal may be downloaded when the video stage starts, exact
    pins. Codec source: the owner prefers a smaller program; leaning to the systems' own media
    frameworks (Media Foundation, AVFoundation), playing inside Medley; decided with 94.
93. superseded by 95. Music (MP3 and others): small to add (symphonia, pure Rust, or
    the same system frameworks); a music library is a different program. StegoCode stays JPEG
    unless the StegoCode session decides otherwise.
94. decided. Video codecs: the systems' own by default (GStreamer from the distribution on Linux,
    Media Foundation on Windows, AVFoundation on macOS), playing inside Medley. In part
    (2026-12-20): Linux plays a video in Preview through the distribution's FFmpeg (already used
    for frames and HEIF): frames as RGBA up to 1280 each way, sound to pw-cat or aplay; Play or
    Space, Pause, a bar to seek, Stop; it stops on another photo, view or StegoCode. Windows,
    macOS, the codec pack, motion photos and volume remain. An optional codec
    pack with royalty-free codecs only (AV1, VP8/VP9, WebM, MKV, Opus, Vorbis, FLAC), downloaded
    on request from the project's GitHub Releases, signature-checked, run as the sandboxed media
    helper; H.264, HEVC and AAC always come from the system. Packs built by CI for three systems.
95. done. Music stage: playback (MP3, AAC, FLAC, OGG, Opus, WAV) with pause, seek, volume,
    next track; tags and covers read and edited (ID3 and others); browsing and sorting by artist,
    album, genre, year, and music in Medley's collections and albums beside photos and video;
    playlists with M3U import and export. Crates to choose then (symphonia, lofty: not cached).
96. decided. MP3 will be a StegoCode carrier too (planned in stego-core first, then StegoCode, then the host; no host API to build now; public files never become carriers automatically, carriers are added inside the StegoCode window), so Medley must read MP3 and hand it to StegoCode
    only if a later "send to StegoCode" handoff is designed with StegoCode; roadmap wording: "StegoCode: JPEG now, MP3 planned in the core".
97. decided. One downloads module for codec packs, face models and map tiles: ureq =3.5.0,
    rustls =0.23.46, ed25519-dalek =2.2.0 (cached). Each download only on the owner's click,
    verified by signature or checksum; no network while StegoCode is open.
98. decided. Face integration later, after the current rounds. Docs: ROADMAP still says tract,
    the choice is rten.
99. (a) approved by the owner: Medley as a local MCP server; each user connects their own assistant on their own subscription (Claude, Codex, Gemini, Kimi, offline Qwen: research running). AI assistant in Medley. (a) Medley as a local MCP server, so Claude
    Desktop, Claude Code or Codex work with the library (search, tags, albums, sorting) on the
    owner's own subscription, no keys in Medley; (b) later a side panel talking to the Claude API
    directly with the user's own key (system keyring), the same tools, thumbnails for content
    tags and sorting; (c) local models for private work (faces already chosen). Claude reads
    images, not audio, and draws no pictures (SVG covers possible). Every change previewed and
    confirmed; file names and tags may carry injected instructions; never while StegoCode is open.
100. research (asked). Photo-specialized AI: generation and editing (Stable Diffusion, FLUX, Nano
     Banana, gpt-image, Qwen-Image and others) and photo tools (upscaling, background removal,
     object removal, face restoration, colorization, tagging and search): what each needs (key,
     subscription, GPU, licence) and how Medley could use it on three systems.
101. next (round 2, asked). Help → Report a bug… (opens the project's new-issue page with the
     Medley version and system filled in, no paths or personal data) and Help → Check for updates…
     (only on click, through the downloads module; compares with the latest GitHub release and
     shows the result with a link; packaged builds say to update through their store).
102. rule and task (owner). Feature tags in code generate the user manual, like `cargo xtask api`
     builds docs/API.md in stego-core. Each user-visible feature gets, in the doc comment of the
     function that carries it out (or a `//` comment in Slint for UI-only features):
     Feature: <command id from ui/common/commands.slint, or several, or a dotted id like
     auto.thumbnails for behaviour without a command>
     Help: <one to four plain sentences for users; several Help lines join into one paragraph>
     `cargo xtask manual` writes docs/MANUAL.md, grouped by menu, taking each command's menu text
     and keys from the Slint menu tables; `--check` fails when the file is stale, when a command
     has no Feature tag (internal ones listed with a reason) or a tag names an unknown command.
     Help → Manual shows the same text. One full pass over all code adds the missing tags.
103. decided (beta session, next slot after the albums commit). Medley takes stegocode and
     stego-core from GitHub by exact rev (repositories public), the same stego-core rev as
     stegocode's; first fetch from GitHub approved. Needs a pushed stegocode commit whose
     stego-core dependency is a git rev. Remove #[path] includes of ../stegocode/src in examples.
104. research done: AI-CLIENTS-MCP.md and AI-PHOTO-MODELS.md in this folder. To decide: rmcp
     3.13.0 (Apache-2.0, download), first offline photo tools, generation connectors.
105. decided. rmcp =3.13.0 may be downloaded for the MCP server. One stdio entry (`medley mcp`)
     talking to the running Medley; optional Streamable HTTP on 127.0.0.1 with Origin check and
     token later. Changes confirmed in Medley's own window; every tool annotated; text from media
     files treated as untrusted. Web-only assistants cannot reach a local server.
106. decided. First offline photo AI, each model downloaded on click (downloads module), rten,
     permissive weights only: SigLIP 2 (content search and tags), BiRefNet lite (background
     removal), SAM 2.1 tiny + MI-GAN or LaMa (select and remove objects), realesr-general-x4v3
     (upscale), NAFNet (denoise and deblur), DDColor (colorize). Face restoration postponed: no
     model with a clean licence.
107. decided. Image generation: no model inside Medley. Connectors to cloud services with the
     user's own key (OpenAI GPT Image, Google Nano Banana, FLUX, Ideogram, Seedream and others;
     the photo that leaves the machine is shown first) and to the user's local programs (A1111-style
     API: A1111, Forge, sd-server, Draw Things; ComfyUI). Never while StegoCode is open.
108. decided (owner): the base Medley stays very small. Everything heavy is a plugin: a separate,
     signed helper program with its models, downloaded on click from the project's GitHub
     Releases, run as its own sandboxed process, listed in Settings → Plugins with size and
     licence, removable: photo AI and faces (rten + models), the codec pack (media helper), the
     MCP server (rmcp), image-generation connectors. The base keeps the viewer, editor, organizer,
     the plugin manager and the small downloads module.
109. done (697258a). Pin: Medley's examples check_native.rs and check_memory_bootstrap.rs are
     copies of StegoCode's own (identical apart from paths); remove them from Medley with the pin.
110. asked (owner, not yet assigned). Join images (Tools → Join images…, also in the context
     menu for a multiple selection): two or more selected photos open side by side on one canvas.
     Each photo can be moved freely, scaled, zoomed into a part, and cropped to keep only a chosen
     area; the pieces are arranged in any position and order next to each other (overlap allowed,
     bring forward or back). The result is saved as one new file in the save formats (originals
     untouched), with the canvas size and background colour chosen or fitted to the pieces.
     In part (2026-12-16): Tools → Join images… (also a photo's menu) lays 2 to 64 photos in a
     row, a column or a grid, with a gap and a background colour or a clear one, as one new PNG
     or JPEG; the free canvas with moving, scaling, cropping and editing pieces remains.
111. asked (owner, not yet assigned, goes with 110). Cut out: select a part of a photo by
     rectangle, ellipse, freehand lasso or polygon (later a click on an object through the photo
     AI plugin: SAM 2.1 or background removal) and keep only that part: save it as a new file with
     a transparent background (PNG, WebP, TIFF), copy it to the clipboard, or place it on the Join
     images canvas; the original stays untouched. Inside Join images every piece can be cut out
     the same way, not only to a rectangle.
112. clarified: the owner meant crop inside Join images (see 110); the additions below are not asked. Crop exists: editor tool Crop (Image → Crop), a box dragged on
     the photo or typed in pixels, free or square, 4:3, 3:2, 16:9. Proposed additions: the photo's
     own ratio, portrait and landscape swap, a custom ratio, a rule-of-thirds grid, straightening
     by a small angle; in Join images each piece is cropped the same way (110). Owner to confirm.
     110 clarified (owner): inside Join images every editor tool works on the chosen piece: crop,
     rotate and flip, resize, colours, levels and curves, filters and effects, sharpen, red eye,
     cut out (111). Design: each piece keeps its own edit recipe, the same steps as the editor, so
     every tool added to the editor is available there too; undo per step; the original files
     stay untouched.
113. asked (owner). Build options (Cargo features), each removing its code from the binary and
     its menu items from the interface (nothing clickable that does nothing): - `stegocode` (default on): the StegoCode workspace and Ctrl+F5; off gives a plain viewer
     without stegocode and stego-core (SPC stays: the viewer writes files through it). - `ai-chat`: a chat panel inside Medley talking to AI providers with the user's API key,
     able to run Medley operations (previewed, confirmed); MCP support stays alongside. - `mcp`: the MCP server for the user's own assistants. - `audio`: MP3 and other audio, music browsing and tags; off gives photos and video only. - an offline build: without `ai-chat` and `mcp`, and optionally without `network` (no update
     check, plugin or model downloads, map tiles), so the program never goes online.
     Decided: the API key is entered in Settings and kept in the system keyring; never built in. (Was: Settings and keyring,
     or written in at build time for a personal build (anyone holding that binary can read the
     key, so such a build must never be shared).
     113 decided (owner): a build without `stegocode` has no SPC either. The viewer today takes
     four things from SPC: the zeroing allocator (main.rs; needed only for StegoCode's secrets) and
     publish_new_file, rename_new and displayable_os (files.rs). Plan: Medley gets its own small
     portable file module (new file without replacing, rename without replacing: renameat2
     RENAME_NOREPLACE on Linux, renamex_np RENAME_EXCL on macOS, MoveFileEx without
     REPLACE_EXISTING on Windows; safe display of paths), used in every build with tests matching
     SPC's behaviour; the SPC allocator is installed only with `stegocode`.
     In part (2026-12-20): `mcp` (on by default): `medley --mcp` is an MCP server on standard
     input and output with five tools (list_files with name and date filters, file_details,
     list_albums, album_files, add_to_album), never online and never changing a file; the facts
     it reads are the list's own (`media::listing`).
     `ai-chat` done (2026-12-20, owner approved going online for it: each person's own key,
     never a built-in one): Tools → Assistant…, Claude through Anthropic's Messages API with the
     key kept in the system keyring and the model named in Settings (claude-opus-5-5 by
     default); the same tools as the MCP server (`crate::assistant`), each change waiting for
     Allow; a message goes only on Send. Other providers and describing a photo itself remain.
114. done for the small ones (checked 2026-12-19): Image → Set DPI…, Swap colours, Extract
     channel and Remove alpha channel… are built; Draw, Add text and the watermark too (160).
     As asked: Small ones, to round 2: Image > Set DPI (writes
     the resolution into JPEG, PNG, TIFF metadata, no resampling); Swap colours > RGB to RBG, BGR,
     BRG, GRB, GBR; Extract channel > red, green, blue, alpha as a grey image; Remove alpha
     channel (flatten onto a chosen colour; greyed out when the photo has none). Each an editor
     step. Larger ones, with Join images and Cut out (110, 111) in a canvas round: Draw (Shift+D:
     pen, line, arrow, rectangle, ellipse, colour and width), Add text (font, size, colour,
     outline, shadow, rotation) and Add watermark (text or image, position, opacity, tiling; also
     a step in the Batch window). tiny-skia and resvg are already in Cargo.lock through Slint
     (no download; direct use needs consent). Memory: none beyond the photo itself.
115. asked (owner, for the future). Formats to show: audio WMA, WAV, OGG, MP3, AIFF; video MP4, WMV,
     MOV, MPG, AVI; images WMF, TGA, TTF, WebP, RAW, PNG, PSD, ICO, HEIC, GIF, DICOM (DCM), BMP.
     Already planned in ROADMAP 4b: PNG, GIF, BMP, ICO, TGA, WebP (image crate), RAW (rawler),
     HEIC (libheif). Video and audio: the system frameworks and the free codec pack (94, 95):
     MP4, MOV, AVI, MPG (MPEG-1/2 patents have expired), WAV, OGG, MP3, AIFF everywhere; WMA and WMV
     natively on Windows and through the distribution on Linux, not on macOS unless decided.
     New for 4b: PSD (pure Rust: zune-psd or psd, MIT/Apache, small; the flattened composite
     first, layers later), TTF/OTF font preview (skrifa and swash already in Cargo.lock),
     DICOM (dicom-rs, MIT/Apache, in the isolated helper). WMF/EMF dropped by the owner (no good Rust decoder; was: own
     converter to SVG rendered by resvg, low priority). Exact crates pinned when 4b starts.
     115 addition: AC3 (Dolby Digital; its patents expired in 2017, so its decoder may go into
     the free codec pack, besides the systems' own) and AAC (from the system on all three, as
     decided in 94).
     115 medical formats (owner asked which exist): DICOM covers hospital imaging (CT, MRI, X-ray,
     ultrasound, dental); research uses NIfTI (.nii, .nii.gz; crate nifti, MIT/Apache), also
     NRRD and MetaImage (.mha/.mhd: a text header plus raw data, own small reader), old Analyze
     (.hdr/.img) and MINC (HDF5). Pathology slides (SVS, NDPI, MRXS) are gigapixel tiled files
     needing OpenSlide (LGPL, C): not for Medley. A viewer needs slice browsing for volumes and
     window/level; it is not for diagnosis; DICOM tags hold patient data (anonymise on copy).
     115 decided (owner): add DICOM and NIfTI (.nii, .nii.gz). Analyze, MINC and pathology slides
     (SVS, NDPI, MRXS) not wanted. NRRD and MetaImage (.nrrd, .mha, .mhd + .raw) added too: own small reader, no new crate.
     115 done (2026-12-19): ICO and TGA (image crate's own decoders); camera raw files (CR2, CR3,
     NEF, NRW, ARW, SR2, SRF, DNG, ORF, RW2, RWL, RAF, PEF, SRW, 3FR, IIQ, ERF, KDC, DCR, MOS,
     MRW, X3F) shown by the largest JPEG preview the camera keeps in the file's first 32 MiB,
     upright as the raw says, with the camera's facts from the raw; no new crate (rawler not
     needed for previews; developing raw data stays undone).
     115 PSD done (2026-12-19): Photoshop's PSD and PSB shown by the merged picture (own reader,
     no crate: RGB, greyscale, CMYK, indexed, bitmap; 8 or 16 bits; stored or PackBits; the
     merged transparency); layers not read.
     115 HEIF/AVIF done (2026-12-20): HEIC, HEIF, HIF and AVIF shown through FFmpeg (an outside
     program, already used for video tiles): Medley joins a phone's tiles from what ffprobe says
     of the grid (FFmpeg 7.1 or newer), turns them as the file's irot and imir say, and reads
     the main picture's size and the EXIF item from the file's boxes; libheif not needed.
     115 fonts done (2026-12-20): TTF, OTF and TTC shown by a sheet of their letters (Latin,
     Cyrillic, Greek or Chinese, whichever the font draws, at four sizes), drawn as Add text
     draws with ab_glyph; no new crate. WMF/EMF dropped by the owner; DICOM, NIfTI, NRRD and
     MetaImage are item 116.
     116/118 DICOM in the base viewer done (2026-12-20): .dcm and .dicom shown by their first
     frame, windowed as the file says (else darkest to lightest), MONOCHROME1 inverted, 8 or 16
     bits, grey or colour (RGB, YBR_FULL), stored as is (implicit or explicit, little or big
     endian), RLE, or JPEG baseline; other compressions named; patient, study, modality, body
     part and series in Properties; study date as the date taken. Own reader, no crate. Still
     to come in `medical` (118): NIfTI, NRRD, MetaImage, slices, window presets, measurements,
     MPR, annotations, DICOMDIR import, anonymise, the medical sort fields.
116. asked (owner). Medical images as a card index, not for diagnosis: sort and group by the
     DICOM and NIfTI data (patient, study date, modality, body part, series), albums per patient
     or case, dates tree. Compare mode built on split view (75): two or more images side by side
     or one above the other, zoom and pan linked, a before/after slider and a difference overlay;
     for photos too. Join images (110) for before/after sheets. AI chat (113) may describe images:
     patient data is removed before anything leaves the computer (DICOM tags and text burned
     into the image), with the person's explicit consent; a short note says the program is not a
     medical device, which keeps it legally a viewer and organizer.
     116 decided (owner): the medical fields (patient, study type or modality, series, body part)
     are extra criteria for sorting, filtering and grouping photos and albums, hidden by default;
     in Advanced mode they can be switched on in the view settings, next to the other sort orders.
     Done (2026-12-25): Settings, Medical scans in the list; then Sort by, Group by and the filter
     bar have patient, study, series, scan type and body part. The search finds them always.
     Library → Albums by patient puts each patient's scans into an album of the collection
     Patients. Left: a description of a scan by the assistant, without the patient's data.
     Compare done (2026-12-16) for photos, on its own rather than on split view: View → Compare
     on two to four selected photos, side by side or one above the other, the first two under a
     slider or as a brightened difference with the share of changed pixels; zoom and pan linked.
117. decided (owner, 2026-12-13): medical additions, all in Advanced, no heavy crates: - hospital discs: open a CD, DVD or USB stick with DICOMDIR and import it into the catalogue; - anonymise and share: remove patient data and save as JPEG/PNG, a series or ultrasound as
     MP4; also a Batch window step; - measurements in millimetres from the pixel spacing (ruler, angle, area with mean value)
     and window presets for CT (bone, lung, brain, soft tissue); - series playback: multi-frame images and ultrasound loops play like video, CT/MRI slices
     scroll with the wheel or play on their own; - three planes (MPR: axial, coronal, sagittal) and a maximum intensity projection; - annotations (arrows, outlines, notes) kept apart from the original, optional in export; - before/after alignment of two photos or scans by three points or automatically (for
     ordinary photos too); - every DICOM tag in the details panel with search.
     Done (2026-12-24): Tools → Measure (M) for lengths, angles, Cobb angles, ellipses and
     outlines with the mean, spread, smallest and largest value (HU for CT), in mm, cm or
     inches from the file's own scale (DICOM pixel spacing, enhanced frames, ultrasound
     regions; NIfTI, NRRD, MetaImage) or a scale set by hand; copied as text or saved as a new
     picture.
     Done (2026-12-25): View → Scan contrast (the file's, whole range, bone, lung, brain, soft
     tissue, by dragging); frames and slices play (Space) and step with the wheel; View → Three
     planes for volumes and DICOM series, with MIP, darkest and mean of a thickness and the scan
     seen through from any side.
     Done (2026-12-25): arrows and notes beside the measures, kept in Medley's own data folder and
     shown again with the photo; Image → Copy without patient data… and its step in Batch (DICOM,
     PNG, JPEG, GIF or MP4, boxes over what is written in the picture); File → Import from
     hospital disc…; View → Compare: Align, by itself or by three points, for any photos, and
     Save aligned…. Every DICOM tag with search is the DICOM tab of Properties.
     Known limit: marks are known by the whole content of the photo's file. Metadata saved into
     the photo in Medley takes its marks along; metadata another program writes leaves them
     behind.
118. decided (owner): everything medical from 115, 116 and 117 lives in one module, `medical`,
     planned for a later edition, not now, and it is a build option (Cargo feature, like 113)
     that removes it entirely. Exception: reading DICOM (.dcm) belongs to the ordinary program:
     the base viewer opens a DICOM file like any image (first frame, basic brightness and
     contrast), with the formats stage (4b). NIfTI, NRRD, MetaImage, slices, window presets,
     measurements, MPR, annotations, DICOMDIR import, anonymise and the medical sort fields go
     into `medical`.
     In part (2026-12-20): the `medical` build option (on by default) and module: NIfTI-1 and -2
     (`.nii`, `.nii.gz`), NRRD (`.nrrd`, `.nhdr`, raw or gzip) and MetaImage (`.mha`, `.mhd`, raw
     or zlib) shown slice by slice through the frames of 134, from the middle slice, in one window
     for the whole volume (the file's own, else the middle slice's 0.5–99.5 %); a data file only
     beside its header. Window presets, measurements, MPR, annotations, DICOMDIR import,
     anonymise and the sort fields remain.
119. decided (owner): a Medley built without `medical` can download it later as a plugin. Design
     for all optional modules (medical, photo AI and faces, codec pack, MCP): each is written once
     as a separate helper program; the build option only decides whether the helper ships inside
     the package, can be downloaded from GitHub Releases (Settings > Plugins, signature checked),
     or is left out. The base keeps small generic hooks the helpers fill: extra formats, frame or
     slice navigation, extra metadata fields for sorting and filtering, overlay tools, tool
     windows with parameters. Offline builds (no `network`) install a plugin from a file, with
     the same signature check.
120. postponed (owner: record it, not now; must have later): accessibility. Screen readers (Orca, Narrator, VoiceOver),
     keyboard-only use, colour-blind users, readable contrast, larger text. Found: Medley builds
     Slint without its `accessibility` feature, so the 27 accessible-* properties reach no screen
     reader. Enabling it adds AccessKit crates (accesskit 0.25.2, accesskit_winit 0.34.3,
     accesskit_unix 0.24.2, accesskit_windows 0.35.3, accesskit_macos 0.27.3; all in the offline
     cache). Slint features unify, so the StegoCode window in the same process becomes visible to
     the accessibility bus too: StegoCode must decide how its secret fields stay hidden (asked).
     Rule for every session now: each interactive element has an accessible role and label, is
     reachable and usable from the keyboard with a visible focus, and never signals by colour
     alone. Then a dedicated pass after round 2: enable the feature, test with Orca, a keyboard
     walk through every screen, contrast of the three themes (WCAG AA), colour-blind renders, a
     text size setting and a high-contrast theme.
     120 StegoCode answer: keep `accessibility` off in Medley until StegoCode is ready. StegoCode
     will make its window accessible with every secret-bearing element (password fields, secret
     and decoy text, generated passwords, clipboard paths) out of the tree via accessible-role
     none, proven by a test that fills each secret field with a marker and walks the whole tree,
     standalone and hosted; it then names the commit Medley pins before turning the feature on.
121. agreed with StegoCode (owner: "agree on it"), second release of both, before accessibility:
     shared widgets and theme live once in stegocode/ui/common, exported as a Slint library
     (`links = "stegocode"`, build.rs prints `cargo:ui=`); Medley moves from the slint! macro to a
     build.rs with slint-build =1.19.1 (cached; its literal library_path cannot reach a git
     checkout) and imports @stegocode/... Medley-only widgets (Card, Seg, Pill, Label, menus,
     gallery) stay in Medley. StegoCode merges both copies; the shared theme takes Medley's tokens
     (new, radius, line2, accent-soft, sel-line, button, drop-line, primary, primary-ink,
     primary-hover) and lets Medley add its own skins without StegoCode changes; acceptance: Medley
     renders stay identical in the three themes. Accessibility of shared widgets written once in
     StegoCode, the tree-walk helper behind a `testing` feature. Now only ROADMAP notes.
     Needs the owner's consent for slint-build in Medley when it starts.
122. done (697258a; 5ffeb8a already contains 4e22bc2). Move Medley's StegoCode pin to 4e22bc2d31ac709804ee881a4e2ff0449054082d (stego-core stays
     36c96f7), as its own commit at a clean point of round 2.
     102 aligned with StegoCode: Medley keeps tags as input but writes docs/FEATURES.md in
     StegoCode's layout (## group, ### entry, "place · keys · view · systems", text, "Also shown
     as"), task named `cargo xtask features`; optional `View: advanced` and `Systems: linux` tags.
     Superseded (2026-12-16): the command registry (src/workspaces/viewer/commands) carries each
     command's text instead of tags; `cargo xtask features` runs the test that writes the file.
123. next (round 2, asked). File > Recent ▸: the last ten opened folders and photos, newest
     first, a missing one greyed out with Remove, and Clear list. Kept in Medley's own settings
     folder (0600), a Settings switch "Remember recent files" (on by default) that clears the list
     when turned off; nothing opened inside StegoCode is ever recorded.
124. asked (owner; not assigned). File > Import from scanner…, single and batch scanning: pages
     from the document feeder in one run (both sides where the scanner can), or flatbed pages one
     after another with "Scan next" until Done; resolution, colour mode and format chosen once;
     files named by a pattern ({date}_{n}) into a chosen folder or album, a preview strip of the
     pages scanned so far, cancel at any page. Linux through SANE (scanimage, already installed;
     batch mode built in), Windows through WIA, macOS through ImageCaptureCore, each behind the
     platform module; hidden where no scanner support is found.
     In part (2026-12-16): Linux through `scanimage` (File → Import from scanner…, shown when it
     is installed): pages from the glass with Scan next, or every page in the feeder, both sides
     where the feeder can; 150/300/600 dpi, colour, grey or black and white, JPEG or PNG; files
     `scan-<date>-<n>` into a chosen folder, never replacing one; Done opens the folder. Windows,
     macOS, the preview strip, the name pattern and albums remain.
     More done (2026-12-20): the name pattern (File names, `{date}` and `{n}`, numbers after
     those already there), a strip of the pages scanned, newest first, and Add to album, which
     puts the pages into a photo album as they come. Windows (WIA) and macOS
     (ImageCaptureCore) remain: both need the system's own interfaces, which Medley reaches only
     through a helper written for them.
125. next (round 2, asked). View > Show grid over the photo (preview, full screen, editor), and
     View > Grid size ▸ 8, 16, 32, 64, 128 px of the image or Custom…; a key toggles it and the
     size changes by keys and by the mouse wheel with a modifier while the grid is shown; lines
     stay visible on light and dark photos; the setting is remembered.
126. decided (owner, 2026-12-13): a plugin, later. Panorama from several photos: Tools > Create panorama… on the
     selected overlapping photos. Automatic: find matching points (AKAZE or ORB), estimate how the
     photos overlap (RANSAC), project onto a cylinder or sphere, hide the seams with multiband
     blending, crop to a rectangle, save; manual fix by dragging points. Pure Rust so it works on
     three systems; heavy enough to ship as a plugin; memory grows with the result (tens of
     megapixels need tiles). Plus "Open in Hugin" when Hugin (GPL) is installed, for experts.
     In part (2026-12-16), built in: Tools → Create panorama… stitches 2 to 24 photos taken
     along a row by finding each shift on the overlaps, fading the seams and keeping the shared
     strip, as a new JPEG; turned or tilted shots need the plugin, which remains.
127. decided (owner, 2026-12-13: all of it; extends 111; not assigned). Selection in the editor: rectangle, ellipse
     (Shift for a circle), freehand lasso, polygon; later a click on an object through the photo
     AI plugin. Named by the owner: expand the selection, crop to it, cut it out. Approved with
     them: contract, feather (soft edge), invert, select all and none, add or subtract with
     Shift and Alt, move the outline; copy, save as a new file with transparency, paste into Join
     images; fill with a colour; apply any editor tool or effect only inside the selection (for
     example blur only the background); remove the content by filling from around it (the photo
     AI plugin). Each an undoable editor step; originals untouched.
     In part (2026-12-16): the editor's Select tool (Image → Select, Image → Cut out…) draws a
     box, ellipse (Shift for a square or circle), lasso or polygon, with a soft edge and
     Choose the outside; Cut out (trimmed to the outline and its fade), Fill selection and Copy
     selection. Expand, contract, add, subtract, move, Join images and tools inside it remain.
128. decided (owner, 2026-12-13: auto-crop and all three extras; not assigned). Image > Auto-crop borders, in the editor, as a scanning option
     (125) and as a Batch step: finds the page or photo against the scanner lid or any even
     border (white, black or grey, a tolerance slider for shadows and dust), shows the found
     edge for a check, then crops; undoable. Own code, no library, fast. Approved with it:
     straighten a slightly tilted page (deskew), correct the perspective of a page shot
     with a phone (four corners found or dragged), and split several photos scanned at once into
     separate straightened files.
129. decided (owner, 2026-12-13: all fields, his and the proposed; round 2 after it resumes). From IrfanView's Image properties: Image > Image information… (key I) opens the
     existing Properties window (Alt+Enter, 8d8014e), extended rather than a second window. Owner
     wants, beside what it shows: compression (JPEG quality estimate, chroma subsampling),
     resolution in DPI with Change… (114), size in megapixels and aspect (0.74 and 3:4), print size
     from DPI in cm and inches, colour depth (bits per pixel, millions of colours), number of
     unique colours (counted in the background, Auto count switch), size on disk in MB and bytes,
     memory size, position in the list (6 / 18), file date and time, loaded in (ms). Approved too:
     baseline or progressive; format by content versus extension (warn on a mismatch);
     embedded extras (preview sizes, HDR gain map, motion photo length, bytes after the image end,
     sizes of EXIF, XMP and ICC blocks); bit depth and alpha; frames and duration of animations,
     pages of TIFF; average and main colours with a small RGB histogram; SHA-256 with copy; created,
     modified and accessed dates; largest good print size at 300 DPI; Copy all as text. Never any
     StegoCode hint in the viewer (no "suitable as a carrier").
130. next (round 2 after it resumes, asked). Image > Replace colour…, tied to the eyedropper: the
     colour to replace is picked on the photo, chosen from a palette or pasted as HEX or RGB (as the
     eyedropper copies it); the new colour the same ways; a tolerance slider from exact to similar
     shades, the pixels it will change highlighted in the preview; keep shading (shift the hue and
     tone) or paint flat; whole photo or only inside a selection (128) once selections exist; one
     undoable editor step.
131. done. Effects: Painting (oil paint by a Kuwahara filter with brush size;
     watercolour with soft edges), Sketch (pencil drawing from edges and shading; colour pencil
     variant; merge with the existing Pencil effect if it is the same), Raindrops (drops of chosen
     size and amount that refract and magnify the photo behind them, with highlights). Each with
     a live preview and strength; one undoable step; also in the Batch window.
132. asked (owner; not assigned). Settings > File associations…: make Medley the default program
     for the formats it opens, chosen by group (photos, RAW, animations, video, audio, documents
     such as PSD, DICOM) with Select all, showing the current default of each, and a way back to
     the previous one. Linux: register MIME types in medley.desktop and set them per user with
     xdg-mime/gio (mimeapps.list). Windows: register the ProgID and capabilities at install, then
     open Settings > Default apps on Medley's page (Windows 10/11 let no program set defaults
     itself). macOS: CFBundleDocumentTypes in Info.plist and NSWorkspace's setDefaultApplication,
     which asks the person to confirm. Each behind the platform module; also offered once after
     installation, never changed without the person's choice.
     In part (2026-12-16): Tools → File associations… on Linux for JPEG, PNG, WebP, TIFF, GIF and
     BMP: shows each type's program, makes Medley the default for the ticked ones (its own entry
     `medley.desktop` in the account's applications folder, `gio mime`), keeps the replaced
     programs in Medley's data and puts them back on request. Windows, macOS, more groups and
     the offer after installation remain.
     More done (2026-12-20): every format Medley reads, one row each (photos, PSD, DICOM, fonts,
     camera raw, HEIF, AVIF), books and music where built, the editing and developing kinds
     unticked at first; a book or a track given at start opens in its mode; File associations
     shows once at a first start; Windows: Medley adds its ProgID and capabilities for this
     account through reg.exe and opens Settings → Default apps on its page (untried on Windows).
     macOS remains.
133. decided (owner: must have), research running. OCR: recognise text in photos and scans,
     offline, as a plugin; first the interface languages (English, German, Chinese, Russian,
     French, Italian, Spanish); sizes of the models and Rust crates asked. Findings: OCR-RESEARCH.md.
134. asked (owner: which multipage formats exist; not decided). Pages: TIFF (scans, faxes;
     the tiff crate is already in Cargo.lock), PDF (scans and documents; needs a renderer:
     pdfium, or pure-Rust hayro; MuPDF is AGPL), DjVu (scanned books; djvulibre is GPL, so only
     as an outside program), DCX (old fax), CBZ and CBR (comic archives of images; zip is easy,
     RAR needs unrar), XPS. Frames: GIF, APNG, animated WebP, AVIF and HEIF sequences and bursts,
     JPEG XL animation, DICOM multi-frame, MPO (stereo cameras; JPEG with MPF). Several images:
     ICO and ICNS (sizes), PSD and OpenRaster (layers). One UI for all: a page or frame strip,
     Page Up/Down, extract or save chosen pages, split and join pages, Batch.
     134 part done (2026-12-20): View → Previous frame / Next frame (Page Up / Page Down) and a
     "n / N" bar with steps on the photo step through a TIFF's pages, the frames of an
     animated GIF, APNG or WebP (each shown whole as the animation draws it) and a DICOM file's
     frames; frames are counted from the file's structure without decoding; Save a copy keeps
     the frame shown; Save over refuses a file of many frames. Still to come: a frame strip,
     extracting or splitting chosen pages, joining pages, playing an animation, ICO sizes, MPO,
     PSD layers.
135. decided (owner): support PDF and DjVu (not photos, but needed), comic archives CBZ and CBR,
     and e-books (EPUB, FB2 and other book formats) with series, author and grouping like the
     photo catalogue; OpenRaster next to PSD; frames of GIF, APNG, WebP, HEIF/AVIF, JPEG XL, DICOM,
     MPO; editing single pages of multipage files (PDF, TIFF) and saving them in the same file.
     Research running: DOCS-BOOKS-RESEARCH.md and FRAMES-LAYERS-RESEARCH.md in this folder.
     134 research done (OCR-RESEARCH.md): recommended PaddleOCR models (Apache-2.0, official ONNX)
     in a pure-Rust plugin: detection PP-OCRv6 small 9.9 MB, one recognition model for English,
     German, French, Italian, Spanish and Chinese 21.2 MB, Russian eslav PP-OCRv5 mobile 7.9 MB;
     about 39 MB, 47 MB with rotation models. Runtime: rten (shared with photo AI, untested on
     PP-OCRv6: first prototype) or tract through pure-onnx-ocr (Apache-2.0, ~1.1 s per image).
     Searchable PDF written by the plugin with pdf-writer 0.15.0. Second option: Tesseract 5.5.5
     plugin (C++, 17 MB fast models, writes PDF itself, no handwriting). ocrs is ASCII-only;
     Surya not permissive. Apple Vision offline on macOS via objc2-vision; Windows OCR only for
     MSIX apps. To decide.
136. asked (owner; research running; revisits 81, which kept Send to without network code).
     Online integrations: Flickr, Picasa (closed in 2016; its successor is Google Photos) and the
     sites where people now post art and photos (DeviantArt, ArtStation, Pixiv, Behance,
     Instagram, Pinterest, 500px and others). As plugins over the downloads module: sign-in in the
     system browser (OAuth with PKCE), tokens in the system keyring, every upload shown and
     confirmed first, metadata cleaned as the person chooses, never while StegoCode is open.
     Findings: SHARING-RESEARCH.md.
     137 owner: Pinterest above all ("Pinterest, of course").
     134 check done on rten 0.28.0 (tmp/ocr-check-2026-12-13/RESULTS.md): all three PaddleOCR models
     load and run; v6 small reads English, German, French, Italian, Spanish and Chinese exactly;
     Russian needs eslav v5 (exact); detection finds the lines of a page in ~105 ms, tilted too;
     ~15-28 ms per line, peak 129 MiB, test program 7.1 MB with rten. rten is confirmed as the one
     runtime for OCR, photo AI and faces. Choose the model per line or by the chosen languages.
     136 docs and books research done (DOCS-BOOKS-RESEARCH.md): PDF view hayro 0.10.0 (MIT/Apache,
     pure Rust; render in a child process with limits), PDF edit lopdf 0.48.0 (MIT, incremental
     save), PDFium only as a fallback plugin (~4 MB per system); DjVu djvu-rs 1.0.0-rc.2 (MIT, young,
     sandboxed plugin); CBZ zip 9.9.0, CBT tar, CB7 sevenz-rust2 0.28.0, CBR rars 0.13.4 (young;
     never unrar); ComicInfo.xml via quick-xml; EPUB rbook 0.7.13 or own reader, FB2 and MOBI own
     readers, TXT encoding_rs + chardetng; DRM detected and refused, never broken; Calibre series
     model and read-only import of a calibre library. Estimates: base +4-7 MB with PDF, under 2 MB
     without; archives and DjVu plugin 2-4 MB. Proposed split, to confirm: PDF view and edit as a
     plugin (it runs in a child process anyway), archives and DjVu as a plugin, CBZ/CBT and the
     book readers in the base.
     136 frames and layers research done (FRAMES-LAYERS-RESEARCH.md): one entry model with a
     composited picture for viewing and the raw stored bytes for saving. Lossless one-frame or
     one-page saves: TIFF (append the new page and change one pointer; tiff 0.11.3 reads every
     page), GIF (gif 0.14.2 copies untouched frames), APNG (png 0.18.1), MPO (own parser +
     zune-jpeg), ICO/ICNS (ico 0.6.0, icns 0.5.0), OpenRaster (own reader: zip + roxmltree + png),
     WebP (own small RIFF writer). Re-encode everything, so "Save as copy": HEIF/AVIF (libheif
     helper), JPEG XL (jxl-oxide reads, libjxl via jxl-sys writes). DICOM: replace one frame for
     JPEG/JPEG-LS/JXL/deflate files, saved as a new instance. PSD: composite only, no layer saving
     for now. Excluded: jpegxl-rs/sys, imagequant (GPL), zenavif, jxl-encoder (AGPL).
     137 research done (SHARING-RESEARCH.md). Buildable with no secret in an open-source app:
     Mastodon and Pixelfed (one plugin; app registers per server; PKCE), Bluesky (a client
     metadata file on the project site; sign in again every 14 days; images up to 2 MB), DeviantArt
     (OAuth 2.1 with PKCE, public client; loopback redirect to test). Possible with a credentials
     decision: Flickr (OAuth 1.0a, Pro-only API keys: bring your own key), Google Photos (upload,
     lists only what the app created; terms forbid credentials in open source; verification),
     Wikimedia Commons. Own key only: Pinterest (allows bring-your-own key; business account;
     sandbox at first), Tumblr, SmugMug. Browser only: Instagram, Threads, Facebook, ArtStation,
     pixiv, Behance, Cara (offer "Prepare for..." export and open the upload page). Skip: 500px,
     Imgur, Unsplash, Reddit, X. Medley strips location itself before every upload. Crates: oauth2
     5.0.0, webbrowser, keyring 4.2, reqwest (or ureq), oauth1-request for Flickr and Tumblr.
     137 decided (owner, 2026-12-13): first integrations Pinterest, DeviantArt and Flickr, as
     plugins. DeviantArt with Medley's own public client (OAuth 2.1 + PKCE, no secret; test the
     loopback redirect first). Pinterest and Flickr with the person's own key, entered once in
     Settings and kept in the system keyring, with a short guide how to get it (Pinterest: free
     business account, sandbox at first; Flickr: Pro account). Location removed before upload;
     every upload previewed and confirmed. Not assigned yet.
137. asked (owner; extends the Batch window, 80). Batch steps for all selected photos at once:
     rotate by 90, 180 or 270 degrees or any angle (fill colour or crop to the inside), flip
     horizontally or vertically, rotate by the EXIF orientation and reset it, or only set the
     orientation tag (instant, no re-encoding); and every step that makes sense on many photos:
     resize or fit into a box, canvas to a ratio or square with padding, border or frame, auto-
     crop borders (129), auto level, colours, levels and curves presets, filters and effects
     (132), sharpen, grey or sepia, replace colour (131), watermark and text or date stamp (114),
     set DPI, convert format and quality or file size, rename by pattern, clean metadata by group
     (86), set tags, rating or album, later OCR to text and the photo AI tools (plugins). Steps
     chain in a chosen order, saved as named presets.
     Watermark step done (2026-12-16): Tools → Batch actions → Add watermark… opens the
     conversion with Add a watermark ticked, a line of text in white with a shadow at half
     opacity, a twenty-fifth of the shorter side high, bottom left, bottom, bottom right or
     middle; it comes after the turn, flip, auto level and filter.
138. decided (owner, 2026-12-13: exposure and all proposed; not assigned). Exposure in the colour tool: -3 to +3
     stops, applied in linear light (multiply by 2^EV) so colours keep their ratios, unlike
     Brightness, which shifts every value equally; highlights protected from clipping. Approved
     with it: Highlights and Shadows (recover bright sky, open dark faces), white
     balance (temperature and tint, with a picker for a grey spot), vibrance. Also Batch steps.
139. decided (owner, 2026-12-13; round 2 when it resumes). The editor always shows the photo
     before editing on the left and the live result on the right, both large (the work area split
     in two, side by side; one above the other when the photo is much wider than the window),
     zoom and pan linked between them; every tool updates the right side live. A View switch
     for a single large view with hold-to-compare stays for small screens. Compare mode (116) is
     clarified: it needs two or more different photos; the editor's before/after is separate.
     Decided (owner, 2026-12-13) for the Batch window (80, 138), from his XnView screenshot:
     step through the selected photos one by one (Previous, Next), adjust each or tick
     "Apply to all selected", skip a file, and save the settings as named presets.
140. idea (owner, for the future; not decided). Sync with a remote server, incremental, as a
     plugin. Modes: backup (add and update only, never delete there), mirror (the remote becomes
     equal to here, deletions there only after a preview and into a remote trash folder),
     two-way (changes on both sides, a conflict keeps both copies), import (remote to here).
     Incremental by a manifest (path, size, modification time, hash), a dry run listing every
     add, change and delete first, resume after a break, parallel transfers, a bandwidth limit,
     a schedule (when idle). Albums, tags and favorites synced too, so several computers share
     one catalogue. Protocols: the storage people already have rather than a new server: SFTP
     (any Linux server), WebDAV (Nextcloud, ownCloud, most NAS), SMB (Windows shares, NAS),
     S3-compatible (AWS, Backblaze B2, Wasabi, Cloudflare R2, MinIO), later Google Drive,
     Dropbox, OneDrive. Candidate engine: the opendal crate (one Rust API for these) or rclone as
     an outside program. gRPC (tonic + prost, binary over HTTP/2) only if a Medley Server is built
     later for live multi-device catalogue sync. Optional client-side encryption before upload;
     credentials in the system keyring; SSH host keys verified; nothing from StegoCode ever synced.
     141 clarified (owner): above all a remote server seen like a disk: open its folders in the
     tree and browse, view, copy and move photos there, with sync on top. Two layers: (1) drives
     the system already mounts appear like any folder, no protocol code: GVfs mounts on Linux
     (/run/user/<uid>/gvfs: sftp, smb, dav, ftp), mapped drives and UNC paths on Windows,
     /Volumes on macOS; a "Network" section in the tree lists them. (2) Medley's own connections
     (plugin) for SFTP, FTPS, WebDAV, SMB and S3 through opendal: range reads for EXIF previews,
     thumbnails cached locally, folders listed lazily, transfers in the background. Plain FTP
     sends the password unencrypted: only with a clear warning. gRPC dropped for this.
     141 owner: cloud storage too, in the same remote plugin: browse as a disk, upload, sync.
     Dropbox and OneDrive allow public clients with PKCE (no secret in the code); Google Drive
     raises the same open-source credentials question as Google Photos (137); Yandex Disk, pCloud
     and Box to check; iCloud Drive has no public API, so only its folder from Apple's own app.
     opendal covers Google Drive, Dropbox, OneDrive and S3-like clouds. Revisits 81 (Send to
     through installed programs only), as the owner now wants direct cloud access.
     141 owner: upload and sync in a chosen shape: the selection, an album or a whole collection,
     laid out on the remote side as chosen: by collection and album names (a collection becomes a
     folder with album folders), by date (year, month), as the original folders, or flat. A
     standing rule per album or collection ("Travel" kept in Dropbox/Travel) updates the remote
     copy as photos are added, with the same preview before anything is deleted there.
     141 owner: download from the cloud and sync back as well: import a remote folder into a
     chosen local folder, album or collection (by date or as on the remote side), and two-way
     sync of an album or collection with its cloud folder, so photos added on the phone or another
     computer appear here; conflicts keep both copies; deletions on either side only after a
     preview.
141. next (round 2 when it resumes, asked). View > Toolbars and panels ▸, a submenu gathering the
     switches now listed flat in View (Folders panel F9, Collections panel F8, Details panel Ctrl+I,
     Search bar, Toolbar, Filmstrip, Status bar, Menu bar Ctrl+M, Filter bar Ctrl+Shift+F), each
     with a check mark and its key, plus Show all and Reset to default. Approved (owner, 2026-12-13):
     Customize toolbar… to choose which buttons the toolbar shows and in which order.
142. decided (owner, 2026-12-13). Reading mode for e-books (and the same for PDF, DjVu and comic
     archives): bookmarks, notes attached to a place in the book, and Continue reading from the
     last place or a chosen bookmark; kept in Medley's own data, never written into the book file;
     notes can be exported as text.
143. asked (owner, 2026-12-13; research running). A built-in translator, offline as a plugin:
     text from OCR, books and documents, captions and tags; the seven interface languages first.
     Findings: TRANSLATE-RESEARCH.md.
     144 research done (TRANSLATE-RESEARCH.md): best fit fxtranslate 0.5.0 (MPL-2.0, Rust port of
     the Firefox Translations engine) with Mozilla's v2 models (MPL-2.0), to and from English (pivot
     for other pairs): ~37 MB per European direction, en-ru 35-47 MB, en-zh 52 MB, zh-en 55-70 MB,
     all 12 directions ~474-501 MB; ~1,270 words/s per core, ~150 MiB per model; Medley hosts the
     model files itself. rten cannot load them. If rten only: Opus-MT tiny (Apache-2.0) as ONNX via
     rten_generate + tokenizers, ~26-30 MB per direction, weaker, en-zh missing. macOS: Apple
     Translation framework needs a small Swift helper; Windows and Linux have no system service.
     Excluded by licence: NLLB, Aya, Tower+, HY-MT1.5, TranslateGemma. To decide: the engine.
     144 decided (owner, relayed from the StegoCode session): online first when there is a
     connection, through DeepL, Claude (Anthropic API), ChatGPT (OpenAI API) or Google Translate;
     offline otherwise, through the plugin (fxtranslate with the Firefox models). A separate
     dictionary for a selected word: meanings with part of speech, pronunciation, examples and the
     base form (went -> go), offline packs per language; candidate Wiktionary data from kaikki.org
     (CC BY-SA). Works on a selected word, a sentence or a whole page, in PDFs, e-books and OCR
     text. Proposed protections, not yet decided by the owner: no key built in, each person
     enters their own; online translation off until a service is chosen, with a warning that the
     text goes to that provider; keys in the system keyring (as decided for the AI key; SPC exists
     only in builds with StegoCode); without network or key the offline plugin translates; an LLM
     request may carry the previous paragraph and a glossary of names and terms. Research added:
     DICTIONARY-RESEARCH.md.
     144 decided (owner, 2026-12-13): offline engine fxtranslate with the Firefox models; every
     proposed protection approved (no built-in key, each person enters their own; online off until
     a service is chosen, with a warning before the first use; without network or key the
     offline plugin translates; an LLM request may carry the previous paragraph and a glossary of
     names and terms); translating a whole page at once must work fully.
     144 dictionary and services research done (DICTIONARY-RESEARCH.md): English Wiktionary via
     kaikki.org for all seven languages (glosses, part of speech, IPA, examples, inflection tables,
     form_of links to the base form, Russian stress); CC-CEDICT (CC BY-SA 4.0) as the Chinese core;
     packs licensed CC BY-SA 4.0 with attribution and entry links, audio left out; estimated pruned
     zstd packs 3.5-13 MB per language (English core 15-25 MB), to verify with a German test pack.
     Crates: fst + ruzstd + memmap2 (rusqlite FTS5 as fallback), form-to-lemma index from
     Wiktionary, rust-stemmers only as a fallback, icu_segmenter (already in the lock) for Chinese
     word boundaries, ureq + serde_json for the APIs, keyring for keys. Services: DeepL keeps
     free-plan text indefinitely per its terms (warn; paid plans keep it only as needed); Google
     v2 with a key, no glossary; Microsoft 2 M characters free, text not stored; Anthropic and
     OpenAI not used for training (OpenAI: send store false); LLM translation costs about $0.20
     per million characters on the smallest models.
144. done (2026-12-17, from 143). Tools > Translate…: offline translation of typed or pasted
     text in a window of its own, with fxtranslate's built-in models; 146 asks for translation
     where the text is instead.
145. done (checked 2026-12-19): a folder lists photos, books, music and video, each with its
     tile; a book or a track opens in its own mode, and File → Open file… offers them all. As
     asked: The folder shows every file Medley can open, not only photos:
     books (EPUB, FB2 and fb2.zip, PDF, DjVu, CBZ, CBR), music and video, each with its tile;
     a book or a track opens in its own mode from the list, and File > Open file… offers and
     opens them too. FB2 reads.
146. done (2026-12-19; corrects 144): in the book reader, Translate… takes the text chosen
     or the page; Recognize text's On the photo… hands the lines to Translate one by one, and
     Lay on the photo writes each line's translation over it, in its place and height, on a new
     copy. As asked: translation where
     the text is: click a photo,
     Medley recognises its text and draws the translation over it, line by line; in the book
     reader, translate the page or a selection. The separate Translate window alone is not what
     was asked.
147. done (2026-12-18). Join images opens a canvas instead of saving at once: the photos
     side by side, each can be selected, moved, made larger or smaller, put above or below the
     others, turned, flipped, made see-through and cropped; Save writes the result.
148. done (2026-12-18). Keys in the viewer: Del asks whether to delete the file (to the
     trash), with "Do not ask again", then deletes; F2 renames; other usual keys alike.
149. done (2026-12-18), but for Medley's own list (177). With a collection or album of the Photos shelf open, files
     dragged into the window go into it and show at once. A photo goes into a collection itself
     or into an album, not only into an album inside a collection. What goes in stays, kept
     automatically, with no Save: only the list of links is kept; the files stay where they are.
     Later: this works in every album and collection that is open, on every shelf (Photos,
     Video, Music, Books) and in Favorites, from the file manager and from Medley's own list.
150. done (2026-12-18). Preview, Large and full screen show a photo only at the quality its size needs:
     the previous one stays until it is ready, never a blurred thumbnail first; the neighbour in
     the direction of travel is prepared ahead. The grid keeps its quick small thumbnails.
151. reported (2026-12-18). Save a copy "no larger than 500 KB" gave 507,058 bytes:
     KB counted 1024 bytes; services and file managers count 1000. KB and MB count 1000.
152. done (2026-12-18; replaces the few-fields form of 79; IPTC, which Medley does not write, stays as it is). Edit metadata shows and edits
     every piece of metadata the file holds: an EXIF tab with every tag of every directory, an
     XMP tab with every property, and a block for each other kind the file keeps and Medley can
     write (IPTC, the JPEG comment, PNG text), each value editable.
153. done (2026-12-18). The toolbar's view buttons: Large left of Preview (the default order).
154. done (2026-12-18). Editor's Before and after: the line between the halves drags to
     make one larger and the other smaller; side by side or one above the other is chosen, not
     only decided by the photo's shape.
155. done (2026-12-18). Two fingers spread or pinched on a touchpad over the photo zoom
     it in and out, as the wheel does (preview, full screen, editor, Compare).
156. done (2026-12-18). Effects did not change the photo on a click: the click only
     chose the effect, and Apply sat below every preview, out of view. A chosen effect shows on
     the result at once with its strength and size, live as they move; Apply and the sliders stay fixed outside the scrolling area, always in view;
     only the previews scroll; another effect or tool drops one not applied.
157. done (2026-12-18). Replace colour: an empty "With" showed as a white square, so
     Apply looked broken. An empty colour shows as empty with "Choose a colour", Apply says what
     it waits for, and a click on a colour square opens one colour picker shared by every
     colour field (Replace colour, text, drawing, Join's background), with two tabs: Simple, the
     main colours as plain swatches, and Palette, the whole spectrum (a saturation and brightness
     square, a hue strip) with #RRGGBB.
158. done (2026-12-18). Ctrl+C and Ctrl+V did not work in a field (a colour code):
     in every text field of Medley the usual editing keys (copy, cut, paste, select all, undo)
     work, before any command of the window.
159. done (2026-12-18). Replace colour #B03F79 with #4F587F at tolerance 45 on a photo
     did not turn the pink MYPLAYROOM letters blue; something else seemed to change. Check the
     colour distance, the live preview and what the tolerance means; the result must change the
     colour picked.
160. done (2026-12-18). Add text reworked: a click on the photo places the text there (its
     box then drags); the size is a font size; every font of the system can be chosen; bold,
     italic and underline; alignment left, centre, right and justified for text of several lines.
161. done (2026-12-18). Signature: draw a signature with the mouse or a pen once, keep it,
     and place it on a photo or on a page of a PDF, as signing a document. Image →
     Signature… is the pad (black or blue ink), kept in the settings folder for this account
     alone; Add signature lays it as one Draw stroke with the pen lifted between its lines,
     chosen to move and resize. Browse → Books, Sign page… places it on a PDF page and Save
     signed copy writes name-signed.pdf as an incremental update (lopdf).
162. done (2026-12-18). Draw and Text panels get Undo and Redo of their own, one step at
     a time, besides the ones above the photo; the status line drops the last tool's hint
     ("Put the four corners…") when the tool changes.
163. done (2026-12-18). What is drawn stays objects: a shape, line, arrow or stroke is
     selected with a click, then moved, resized by its handles or removed; box and ellipse can be
     filled (outline, fill or both), so data on a photo can be covered. Objects join the photo's
     pixels only when a copy is saved.
164. done (2026-12-18). Draw gains the usual tools: brush (soft edge), pencil (hard, thin),
     pen (smooth, even), marker (see-through) and an eraser that takes drawn strokes away.
165. done (2026-12-18; changes the rule that Medley never changes an original). Saving
     offers Save, over the original, besides Save a copy…: the original goes to the desktop's
     trash first, so it can be restored; the first time asks, with "Do not ask again"; the new
     file is written beside it and moved into place in one step.
166. done (2026-12-18). Print failed: the desktop's portal refuses a process that is
     not dumpable, and StegoCode's start makes the whole Medley process so ("Unable to open
     /proc/…/root"). First, when the portal refuses, Medley prints through CUPS (lp) with its own
     small dialog: printer, copies, paper, orientation. Then StegoCode runs as a process of its
     own, started when it opens, so its protections apply to it alone and the photo viewer stays
     an ordinary program with no restrictions at all; StegoCode's protections are not weakened.
167. done (2026-12-18). Compare, and every view split in halves: the line between drags to
     make one side larger; Save view writes what shows, both photos at full size (the slider's
     halves, side by side, above and below); each photo zooms and moves on its own, and the gap
     between them closes down to none. Today both zoom together: a switch "Zoom together" stays
     for comparing the same spot, off for each on its own.
168. done (2026-12-18). The border between the left panels and the photos drags with the
     mouse to make the panels narrower or wider, as every split of the window does; the width
     stays for the next start.
169. done (2026-12-18): Group by and the Group choice offer the date modified (year, month,
     day), file size, format, pixel size, orientation, aspect ratio (bands), the first letter
     and the kind; a heading's − / + folds its group, Collapse all and Expand all fold every
     group, and folded groups stay folded while the folder is open. As asked: Group offers what Sort offers, not only None, Year, Month, Day
     and Folder: also Date modified (year, month, day), File size (bands), Format, Pixel size
     (bands), Orientation, Aspect ratio, first letter of the name, and the file kind (photo,
     book, music, video). Each group's header folds and unfolds with a + / − sign, hiding its
     photos; Expand all and Collapse all; folded groups stay folded while the folder is open.
170. done (2026-12-18): View, Include subfolders and Settings, Folders list a folder's
     subfolders too, on the worker thread, without hidden folders or links, at most 16 deep,
     10,000 folders and 100,000 files, stopped by another folder; Group by, Folder names each
     subfolder by its path below the folder open. As asked: Settings, and View, choose which files a folder shows: only the
     folder's own, or also every file in all its subfolders. With subfolders, the list reads them
     on a thread with a limit on depth and count, skips links that loop, shows each file's
     subfolder (and can group by it), and stops when another folder opens; the choice stays.
171. done (2026-12-18). Simple and Advanced go: the two buttons in the title bar, the
     View rows and the Settings choice. Everything Advanced offered shows always: the file
     structure in Photo details, Open in hex editor, the plain JPEG for StegoCode in Clean
     metadata, the EXIF and XMP tabs of Edit metadata. Photo details shows every fact; the
     extended ones (file structure and the camera's further data) sit under a heading that folds
     with + / −, and the fold stays for the next start. The saved `depth` setting is read and
     ignored.
172. done (2026-12-18): Name… above a person's photos (People or Find photos with this face)
     names the marked or shown photos: first and last name, comment, tags, kept with the face
     in people.txt beside the albums; People lists and recognizes people by name, the search
     box finds them, a same name merges, Rename…, Take out and Forget name. Checked by unit
     tests; the window test with portraits runs by hand. As asked: People get names. From Find photos of this person, or a Person in
     Browse > People, mark all or some of the photos found and name the person: first name, last
     name, a comment and tags. The name stays with the face descriptions kept in Medley's data
     folder (never written into the photos unless asked), so a later search recognizes the
     person and Browse > People lists people by name; the search box finds photos by a person's
     name. A wrong photo can be taken out of a person; two people can be merged; a name can be
     changed or forgotten. Everything stays on this computer.
173. done (2026-12-18, from review). Tiles of books, music and video are drawn again on every
     scroll back (a whole FB2 or EPUB read, or pdftoppm started again): keep the last few hundred
     in memory per window, keyed by path, modification time and size. They stay out of the shared
     thumbnail cache, which other programs read.
174. done (2026-12-18). The details panel says "Photo details" for a book and shows a
     photo's rows: Dimensions holds the kind, File size shows twice, File structure stays at
     "Reading the file…", and Edit photo… and Clean metadata… are offered. Each kind gets its own
     panel: Book details, first the pages (PDF, DjVu and comics their own count; EPUB and FB2,
     whose pages depend on the screen, the pages the reader shows and the printed pages their
     text would fill), the language, the format and the authors; then title, series, publisher,
     year, ISBN, annotation, file size and place, from the EPUB's package or the FB2's
     title-info; the cover shows on top as the book's picture, and no row describes the cover
     image itself (its pixel size is no fact of the book); with Read and Open with; Track details (the album cover on top; title, artist,
     album, track number, year, genre, length, bitrate, sample rate, channels, format, file size)
     with Play; Video details (length, picture size, frame rate, video and audio codecs, bitrate,
     format, file size), read by Medley itself from the container with no program installed:
     MP4, MOV, M4V and 3GP boxes, Matroska and WebM elements, AVI headers, each bounded against
     broken or hostile files; other containers through ffprobe where installed. On top the cover
     the file carries (an MP4 covr, a Matroska attachment), else a frame where ffmpeg is
     installed (a frame needs a video decoder, which comes with the video stage), else the
     tile; with Play in its program. Photo rows and actions only for
     photos.
175. part done (2026-12-18; extends 146): Chapter, Pages and Continuous are done, chosen in the
     reader's menu and kept per book; the place survives a new size of the letters or the
     window and a change of mode. Continuous shows the chapter read between the ones before and
     after, read in as the reader scrolls. Left: Look up and Translate. As asked: reading modes
     for EPUB and FB2, chosen in the reader's bar
     and kept per book: Pages, the text cut into pages that fit the reader with no scrolling,
     turned with the arrow keys, Page Up/Down, Space and a click on the page's edge, cut again
     when the window or the font size changes, with the place kept; Chapter, as now, a chapter
     that scrolls; Continuous, the whole book as one scroll with no page breaks, chapters read
     in as they come near. Text can be selected: a word, a sentence or the whole page, then
     Look up (a dictionary) or Translate. Offline first (fxtranslate, an offline dictionary
     pack); online, like Google Translate, only where the build has the network feature, only
     on a click, sending only the chosen text, with the service chosen in Settings: Google Cloud
     Translation, DeepL or Microsoft with the person's own key, LibreTranslate at an address they
     give, Wiktionary for words; or Open in the browser at translate.google.com. Nothing goes out
     while StegoCode is open. A decision of the owner, recorded in DECISIONS, against the rule
     of no new network behaviour.
176. part done (2026-12-18; with 175): the reader's text is chosen with the mouse, and its
     menu has Copy, Copy as quote, Search in the book, Search the web (network builds), Read
     aloud, Bookmark/remove, Select the page, Go to page…, Contents…, Find…, text size, theme
     and Full screen; Highlight in four colours and Add note on chosen text, kept with the
     bookmarks and exported. Since: Reading mode (175); Translate… hands the text chosen, or
     the page, to Translate on this computer from the book's language; Look up in Wiktionary
     and Translate in the browser open the browser in network builds, only on a click. Every
     row of the menu is checked by real clicks; that found rows inside the chosen-text block,
     the note field and the contents passing an empty choice or page 1 once their popup had
     closed, now fixed. Still to come: an offline dictionary. Done (2026-12-19): Translate
     online with the person's own key, the service chosen in Settings (DeepL, Google Cloud
     Translation, Microsoft Translator, LibreTranslate at an address given), its terms shown
     there, the key in the system keyring through secret-tool. As asked: a right click in the reader opens a context menu. On chosen
     text: Copy; Copy as quote (with the book, author and page); Look up; Translate; Search in
     the book; Search the web; Highlight in one of four colours; Add note; Read aloud from here
     (the system's speech, where installed). Anywhere on the page: Bookmark this page (or remove
     it); Select the page; Go to page…; Contents; Find…; Reading mode (Pages, Chapter,
     Continuous); Font size larger or smaller; Theme (light, sepia, dark); Full screen. Notes and
     highlights stay with the book's bookmarks and go out with Export notes….

177. done (2026-12-18). Photos dragged from Medley's own list onto an album or a collection
     of the side panels go into it, as files from the file manager do (149). Slint 1.19's
     DragArea carries a DataTransfer that only its unstable API builds, so this needs a drag of
     Medley's own: a tile pressed and moved carries the selection, and the side panel's row under
     the pointer takes it when let go.

## Asked by the owner on 2026-12-21, not done yet

- Done (9a44d17, StegoCode 2490d4e): StegoCode opens in Medley's theme (light, dark, gray).
- Answered (StegoCode README 78c0c23, "Why StegoCode asks for the root password"): the owner
  weighed StegoCode without the root password it asks to raise the memory lock: what is lost (secrets may reach swap or hibernation under memory pressure) after checking how
  much StegoCode locks against the default limit.

- Done in part: the menus leave out the picture rows for a video, track, book or PDF and name
  Image information… for each kind. Still to do: Copy video / Copy book / Copy file that put the
  file itself on the clipboard (Copy image renders a picture, so it is hidden for them), a video's
  own rows, and the other menus of the window.

- Every menu weighs the kind and format of the file chosen, everywhere, logically: a row that
  makes no sense for it is not shown (Convert… and the photo editing rows for a PDF, a book, a
  track or a video; photo rows for a video), and each row is named for what the file is.
- Menus that know the file: a video's menu says Video information…, Copy video, and leaves out
  what is for photos only (Edit photo…, Rotate and flip, Print…, Set as desktop background,
  Convert…, Join images…, Clean metadata…, Edit metadata…), with a video's own rows (Keep this
  frame, Turn the video, Play in its program); a book's says Book information…, Copy book; a PDF
  Copy file; a photo keeps Image information… and Copy image.
- Done (e69d8b0): Properties… of a video stayed at "Reading the file…": its structure reader did not
  answer for video. Show the container's facts there (length, picture, codecs, sound, bitrate, dates).
- Done: Rotate turns a video by 90°, 180° or 270°, kept for that file (`turns.rs`), so it shows
  turned from then on; Save puts the turn into the file without encoding it again, Save as… into
  a copy where the person chooses. Still to do: any other angle, which needs encoding.
- Small: after Other… on a PDF page, Delete takes the signature away only once the page is
  clicked; the last video and rename changes had no independent review or full gates.

## Asked by the owner on 2026-12-22

Full check of every item against the code: notes/beta/TODO-AUDIT.md (113 parts not done, 17 in
part). Asked today, in the order taken; done since: the view bar, Sort and Group alike, Compare with
one photo, Library in place of Browse, Properties' tabs, Save into the file for Edit metadata and
Clean metadata, a chosen video playing in its thumbnail:

- The name of Then by: done, If equal, by (2026-12-24).
- Done: Rotate and Save act on every video marked; Group by Orientation gathers the portrait and
  landscape ones to mark. Still to do: the same from Batch, over a whole folder.
- Medical first set: ruler, angle and area in mm, CT windows (every DICOM tag with search is done,
  in Properties).
- Compare the Dash Desktop Wallet's look with Medley's dark theme; a fourth theme like it.
- Rule for every action that makes or changes a file: the result opens at once where it can be
  seen (the PDF in the reader, the photo, the new folder), kept in a private temporary place,
  with Save as… (folder and name chosen) and Discard; nothing is saved silently beside the
  original. First: Make PDF from photos, then Compress PDF, Make searchable PDF, Save pages as
  pictures, Save signed copy, and the other tools that write a file.
- Rule (the owner's): a copy never overwrites an existing file; there is no rule against saving
  into the file itself, and what the user changes the user may save over it. Every window that changes a file offers Save (into the file itself) and Save as…
  (folder and name chosen), asking first where Settings says so, as the editor's Save does:
  Edit metadata, signing a PDF, Compress PDF, Make searchable PDF, and the rest.
- Toolbars as icons with a tooltip on hover (half a second, with the keys, such as Grid
  (Ctrl+1)): the view bar (Grid, List, Table, Large, Preview, Fit, 100%, zoom out and in, Full
  screen, Slideshow), then the player's bar and the PDF reader's; icons from Lucide (ISC), SVG,
  one style; the room won holds Rotate, Move to trash, Favorite and Edit.
- Windows: the tests that store Unix paths (/p/a.jpg) are skipped there; write them with
  Windows paths too. Windows and macOS: the three menu tests that expect Linux's system features
  are skipped until those features have their backends.
