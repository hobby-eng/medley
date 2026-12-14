# Photo viewer features: what Medley lacks

Survey date: 2026-12-12. This file compares Medley with fourteen photo viewers and managers. It
lists the features those programs have and Medley lacks, and ranks the ones worth adding first.
Sources are official sites, manuals, READMEs and release notes, linked where each fact is used.
Three official sites did not answer automated reads: geeqie.org, nomacs.org and irfanview.com
(the last one shows a bot check). For those programs the facts come from their GitHub READMEs and
release notes, their man pages, or the official page as a search engine indexed it. A few facts
rest on secondary reports, and each one is marked. **gap** marks a fact that could not be
confirmed.

Medley column: **present**; **planned** (on the plan given for this survey); **planned (ROADMAP §n)**
or **planned (TODO n)** (listed in `medley/docs/ROADMAP.md` or in `TODO.md` next to this file);
**missing**. Effort: **S** is up to a few days on the current code; **M** is one to three weeks or
a new module; **L** is a new subsystem, a large dependency or work per platform.

| Program              | Version seen                                      | Main sources                                                   |
| -------------------- | ------------------------------------------------- | -------------------------------------------------------------- |
| digiKam              | features page and manual, version **gap**         | [features][dk], [manual][dk-doc]                               |
| Shotwell             | 0.32.13 (2025-06-08)                              | [NEWS][sw-news], [help pages][sw-help]                         |
| gThumb               | 4.0.3 (2026-11-15)                                | [README][gt], [NEWS][gt-news], [4.0 report][gt-40] (secondary) |
| Gwenview             | 26.12.0 (2026-12-10)                              | [app page][gw], [manual][gw-view]                              |
| Loupe                | 51.rc listed on apps.gnome.org                    | [README][lp], [help][lp-help], [blog][lp-blog]                 |
| Geeqie               | 3.6 (date **gap**)                                | [README][gq], [NEWS][gq-news]                                  |
| nomacs               | 3.22.5 stable, 3.23.5 beta                        | [README][nm], [releases][nm-rel], [man page][nm-man]           |
| qimgv                | 1.0.2                                             | [README][qi]                                                   |
| XnView MP            | 1.12.1 (2026-09-29, per [Wikipedia][xv-wp])       | [product page][xv], [FAQ][xv-faq]                              |
| darktable            | manual "development" (5.6 is the latest numbered) | [manual][dt-toc]                                               |
| FastStone (ref.)     | current page                                      | [features][fs]                                                 |
| IrfanView (ref.)     | current page (bot check)                          | [features][iv]                                                 |
| Apple Photos (ref.)  | guide for macOS 27                                | [user guide][ap]                                               |
| Google Photos (ref.) | help center                                       | [help][gp]                                                     |

## 1. Browsing and views

| Feature                                           | Programs that have it                                                       | Medley               | Effort | Notes                                                          |
| ------------------------------------------------- | --------------------------------------------------------------------------- | -------------------- | ------ | -------------------------------------------------------------- |
| Folder tree, grid, list, table views              | [digiKam][dk] (icon, table, map views), [XnView][xv], [Gwenview][gw-browse] | present              | –      |                                                                |
| Large preview with filmstrip or thumbnail bar     | [Gwenview][gw-view], [XnView][xv], [gThumb 4.0][gt-40]                      | present              | –      |                                                                |
| Thumbnail size slider, large thumbnails for HiDPI | [digiKam][dk-view] (up to 512 px), [Gwenview][gw-browse]                    | planned (ROADMAP §1) | S      | "Detail level" exists; a continuous size control does not.     |
| Video files: thumbnails and playback              | [digiKam][dk], [Shotwell][sw], [qimgv][qi] (libmpv), [XnView][xv]           | missing              | L      | Needs a video decoder (GStreamer, FFmpeg or mpv) per platform. |
| Animated GIF, WebP and APNG playback              | [gThumb 4.0][gt-40], [XnView][xv], [nomacs][nm-rel]                         | missing              | M      | `image` decodes frames; Medley shows the first frame only.     |
| Archive browsing (photos inside zip)              | [nomacs][nm] (optional build)                                               | missing              | M      | Low priority.                                                  |

## 2. Navigation and zoom

| Feature                                                 | Programs that have it                                          | Medley               | Effort | Notes                                              |
| ------------------------------------------------------- | -------------------------------------------------------------- | -------------------- | ------ | -------------------------------------------------- |
| Fit, 100 %, zoom steps, full screen                     | [Gwenview][gw-view], [Loupe][lp-blog], [FastStone][fs]         | present              | –      |                                                    |
| Fill (fit the short side)                               | [Gwenview][gw-view] (Shift+F)                                  | planned (ROADMAP §1) | S      |                                                    |
| Bird's-eye navigator while zoomed                       | [Gwenview][gw-view]                                            | missing              | S      | A small overview rectangle; drag to pan.           |
| Zoom kept when moving to the next photo (or per photo)  | [Gwenview][gw-view] (three modes)                              | missing              | S      | Needed for checking sharpness across a burst.      |
| Hold a key to view 100 %, focus check                   | [darktable][dt-lt] (W; Ctrl+W shows areas in focus)            | missing              | S / M  | Hold-to-zoom is S; focus peaking is M.             |
| Magnifier lens                                          | [FastStone][fs]                                                | missing              | S      |                                                    |
| Touchpad and touchscreen gestures (pinch, swipe)        | [Loupe][lp], [gThumb 4.0][gt-40], [darktable][dt-lt] (culling) | missing              | M      | Slint gesture coverage for pinch is **gap**.       |
| Mouse side buttons for back and forward                 | [gThumb 4.0][gt-40]                                            | missing              | S      |                                                    |
| Every shortcut configurable                             | [qimgv][qi]                                                    | missing              | M      | TODO 8 plans this for the StegoCode shortcut only. |
| Single instance: a new file opens in the running window | [nomacs 3.23.4][nm-rel]                                        | missing              | S      | Matters once Medley is the default viewer.         |

## 3. Slideshow

| Feature                                       | Programs that have it                                                              | Medley  | Effort | Notes                                                  |
| --------------------------------------------- | ---------------------------------------------------------------------------------- | ------- | ------ | ------------------------------------------------------ |
| Pause, next, previous, full screen            | [Gwenview][gw-fs], [XnView][xv-faq]                                                | present | –      |                                                        |
| Interval, loop and random order settings      | [Gwenview][gw-fs], [XnView][xv-faq] (per-image timings)                            | missing | S      | Medley's interval is fixed at 5 s (`ui/viewer.slint`). |
| Transitions (cross-fade and others)           | [FastStone][fs] (150+), [XnView][xv], [gThumb 4.0][gt-40], [nomacs][nm-rel] (fade) | missing | S      | A cross-fade is enough.                                |
| Background music                              | [FastStone][fs], [XnView][xv-faq]                                                  | missing | M      | Low priority.                                          |
| Save a slideshow as video, EXE or screensaver | [IrfanView][iv] (EXE/SCR, MP4), [digiKam][dk] (video slideshow), [Apple][ap]       | missing | L      |                                                        |
| Rate or tag during a slideshow                | [FastStone][fs]                                                                    | missing | S      | After ratings exist.                                   |
| Desktop background slideshow                  | [Shotwell][sw-help] (`share-background`)                                           | missing | M      |                                                        |

## 4. Organizing

| Feature                                           | Programs that have it                                                                                                                               | Medley               | Effort | Notes                                                                                  |
| ------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------- | ------ | -------------------------------------------------------------------------------------- |
| Albums and collections as references              | [digiKam][dk] (tags as virtual albums), [gThumb][gt] (catalogs, libraries), [Geeqie][gq] (collections), [Apple][ap] (albums, folders), [Google][gp] | planned              | –      |                                                                                        |
| Star ratings 0 to 5                               | [digiKam][dk], [darktable][dt-star], [Shotwell][sw-help], [XnView][xv-faq], [FastStone][fs], [Geeqie][gq], [Apple][ap-info]                         | missing              | S      | Store as `xmp:Rating`: XnView, darktable and Lightroom read it ([XnView FAQ][xv-faq]). |
| Colour labels                                     | [digiKam][dk], [darktable][dt-star] (red, yellow, green, blue, purple), [XnView][xv-faq]                                                            | missing              | S      | `xmp:Label`.                                                                           |
| Pick and reject flags                             | [digiKam][dk] (pick labels), [darktable][dt-star] (reject), [Shotwell][sw-help] (flag)                                                              | missing              | S      |                                                                                        |
| Favourites, hidden photos                         | [Apple][ap-info] (favorites, hide), [Google][gp] (archive, Locked Folder)                                                                           | missing              | S      | A favourite can be a flag.                                                             |
| Tags written to the files (hierarchical keywords) | [digiKam][dk] (Tags Manager), [XnView][xv-faq] (Categories tree), [Geeqie][gq], [darktable][dt-toc], [Shotwell][sw-help], [Apple][ap]               | missing              | M      | Medley's tags last for the session only.                                               |
| Titles, captions, comments                        | [digiKam][dk], [Shotwell][sw-help], [gThumb][gt], [Apple][ap-info], [nomacs][nm-rel]                                                                | missing              | S      | `dc:title`, `dc:description`.                                                          |
| RAW+JPEG pairs and bursts as one stack            | [darktable][dt-group] (same base name), [digiKam][dk] (by file name, time-lapse)                                                                    | missing              | M      | After RAW support.                                                                     |
| Versions and virtual copies                       | [digiKam][dk] (versioning), [darktable][dt-group] (duplicates)                                                                                      | planned (ROADMAP §4) | M      | ROADMAP: recipes stored by source fingerprint.                                         |
| Copy or move to preset folders with one key       | [qimgv][qi] (nine destinations)                                                                                                                     | missing              | S      | Fast culling into folders.                                                             |
| Arrange files on disk by albums                   | none found                                                                                                                                          | planned (TODO 29)    | M      |                                                                                        |

## 5. Search and filters

| Feature                                             | Programs that have it                                                                                                               | Medley  | Effort | Notes                                                              |
| --------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- | ------- | ------ | ------------------------------------------------------------------ |
| Search by name and session tags                     | [Gwenview][gw-browse], [digiKam][dk]                                                                                                | present | –      |                                                                    |
| Filter bar: rating, label, tag, date, file type     | [Gwenview][gw-browse], [digiKam][dk], [darktable][dt-star]                                                                          | missing | S      | Rating and label filters come with ratings.                        |
| Search by camera, lens, ISO, aperture, focal length | [darktable][dt-coll], [digiKam][dk] (Advanced Search)                                                                               | missing | M      | Without a database: read EXIF while listing and keep it in memory. |
| Rules combined with AND, OR, EXCEPT                 | [darktable][dt-coll], [XnView 1.9.6][xv-196]                                                                                        | missing | M      |                                                                    |
| Saved searches, smart albums                        | [Shotwell][sw-help] (`organize-search`), [Apple][ap] (Smart Albums), [XnView 1.9.6][xv-196], [gThumb][gt] (search saved as catalog) | missing | M      | Fits album files: an album defined by a rule.                      |
| Natural-language and content search                 | [digiKam][dk] (LLM-parsed queries), [Google][gp] (Ask Photos), [Apple][ap]                                                          | missing | L      | Large models; conflicts with Medley's offline stance.              |
| Recently used collections                           | [darktable][dt-coll]                                                                                                                | missing | S      |                                                                    |

## 6. Dates and timeline

| Feature                                                           | Programs that have it                                                                                                                                                | Medley  | Effort | Notes                                                                         |
| ----------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------- | ------ | ----------------------------------------------------------------------------- |
| Sort by date, group by month                                      | [digiKam][dk], [XnView][xv-faq] (date taken)                                                                                                                         | present | –      | TODO 32 adds date taken and date modified.                                    |
| Date tree and calendar (years, months, days)                      | [digiKam][dk-doc] (Dates view)                                                                                                                                       | planned | –      | Browse ▸ Dates.                                                               |
| Timeline histogram with range selection                           | [digiKam][dk-doc] (Time-Line view), [darktable][dt-time]                                                                                                             | missing | M      |                                                                               |
| Change date and time in batch: set, shift by an offset, time zone | [digiKam][dk] (Time Adjust), [Shotwell][sw-help] (`edit-date-time`), [darktable][dt-geo], [Apple][ap-info], [Google][gp-edit] (Shift dates & times), [IrfanView][iv] | missing | M      | gThumb 4.0 dropped its tool ([report][gt-40]). Fits the planned EXIF editing. |
| Set file modification time from the EXIF date                     | [Geeqie 2.5][gq-news] (plugin), [XnView][xv] (Change Timestamp)                                                                                                      | missing | S      |                                                                               |
| Memories, "on this day"                                           | [Apple][ap], [Google][gp]                                                                                                                                            | missing | M      | Low priority.                                                                 |

## 7. Map and GPS

| Feature                                                            | Programs that have it                                                                                | Medley  | Effort | Notes                                          |
| ------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------- | ------- | ------ | ---------------------------------------------- |
| Map of GPS photos, online tiles, clusters with counts              | [digiKam][dk], [darktable][dt-map], [Geeqie][gq] (OpenStreetMap), [XnView][xv-faq], [Google][gp-loc] | planned | –      |                                                |
| Place a photo by dragging it onto the map                          | [darktable][dt-map], [Geeqie][gq], [XnView][xv-faq]                                                  | missing | M      | Extends the planned map; undo as in darktable. |
| Correlate with a GPX track (time offset, time zone, interpolation) | [digiKam][dk-geo], [darktable][dt-geo]                                                               | missing | M      |                                                |
| Copy and paste coordinates between photos                          | [digiKam][dk-geo], [Apple][ap-info]                                                                  | missing | S      |                                                |
| City or place name from coordinates                                | [digiKam][dk-doc] (reverse geocoding)                                                                | planned | –      | Planned offline city list.                     |
| Radius search around a point                                       | [Geeqie][gq]                                                                                         | missing | S      | After the map.                                 |
| KML export                                                         | [digiKam][dk-doc]                                                                                    | missing | S      | Low priority.                                  |
| Remove the location from a photo                                   | [Apple][ap-info] (Hide Location), [FastStone][fs] (e-mail without EXIF)                              | present | –      | Metadata cleaning removes GPS.                 |

## 8. People and faces

| Feature                                   | Programs that have it                                                                                 | Medley            | Effort | Notes                  |
| ----------------------------------------- | ----------------------------------------------------------------------------------------------------- | ----------------- | ------ | ---------------------- |
| Face detection and grouping               | [digiKam][dk], [Apple][ap], [Google][gp], [XnView][xv], [Shotwell][sw-help] (build option, secondary) | planned           | –      |                        |
| Name people, browse and search by person  | [digiKam][dk-doc] (People view), [Apple][ap], [Google][gp]                                            | planned           | –      | Browse ▸ People.       |
| Manual face regions (draw a box, name it) | [Shotwell][sw-help] (`organize-face-tagging`), [digiKam][dk]                                          | missing           | M      | Works without a model. |
| Auto-rotate by content                    | [digiKam][dk] (AI Auto-Rotate)                                                                        | planned (TODO 23) | –      |                        |
| Pets                                      | [Apple][ap]                                                                                           | missing           | L      | Low priority.          |

## 9. Similarity and duplicates

| Feature                                                              | Programs that have it                                                                                    | Medley               | Effort | Notes                                          |
| -------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- | -------------------- | ------ | ---------------------------------------------- |
| Exact duplicates, extra copies to the trash                          | [Apple][ap-dup] (merge, others to Recently Deleted)                                                      | present              | –      |                                                |
| Visually similar duplicates (resized, recompressed) with a threshold | [digiKam][dk-dup] (fingerprints, similarity range), [Geeqie][gq-sim] (perceptual hash), [XnView][xv-faq] | planned (ROADMAP §4) | M      | gThumb 4.0 dropped its tool ([report][gt-40]). |
| Other criteria: name, size, date, dimensions                         | [Geeqie][gq], [XnView][xv-faq]                                                                           | missing              | S      |                                                |
| Compare one folder against another                                   | [Geeqie][gq]                                                                                             | missing              | S      |                                                |
| Find photos similar to this one or to a sketch                       | [digiKam][dk]                                                                                            | missing              | M      | Same fingerprints as above.                    |
| Duplicate results from the command line (JSON)                       | [Geeqie 2.6][gq-news]                                                                                    | missing              | S      | Low priority.                                  |

## 10. Metadata viewing and editing

| Feature                                                     | Programs that have it                                                                    | Medley               | Effort | Notes                                                                                   |
| ----------------------------------------------------------- | ---------------------------------------------------------------------------------------- | -------------------- | ------ | --------------------------------------------------------------------------------------- |
| Camera facts panel, JPEG structure, metadata cleaning       | [Gwenview][gw-sidebar], [XnView][xv-faq] (Clean Metadata)                                | present              | –      |                                                                                         |
| All tags (EXIF, IPTC, XMP, MakerNotes), choose shown fields | [Gwenview][gw-sidebar] ("More…"), [Geeqie][gq], [XnView][xv]                             | missing              | M      |                                                                                         |
| Edit IPTC and XMP: caption, keywords, creator, copyright    | [digiKam][dk-meta], [XnView][xv-faq], [gThumb][gt], [darktable][dt-toc], [IrfanView][iv] | missing              | M      | Only EXIF and GPS editing are planned.                                                  |
| Metadata templates (copyright, creator)                     | [Geeqie][gq]                                                                             | missing              | S      | After the editor.                                                                       |
| EXIF and GPS editing with a city list                       | [digiKam][dk-geo], [Apple][ap-info]                                                      | planned              | –      |                                                                                         |
| Keep metadata when saving a copy                            | **gap** (not checked per program)                                                        | missing              | M      | "Save a copy" drops all metadata (`ui/dialogs.slint`); dates and camera facts are lost. |
| XMP sidecars for RAW and read-only files                    | [XnView][xv-faq], [darktable][dt-geo], [Geeqie][gq]                                      | missing              | M      |                                                                                         |
| Histogram                                                   | [darktable][dt-toc] (scopes), [nomacs][nm]                                               | planned (ROADMAP §4) | S      |                                                                                         |
| Colour management (ICC, Display P3)                         | [digiKam][dk], [XnView][xv]                                                              | planned (ROADMAP §4) | M      |                                                                                         |

## 11. Basic editing

| Feature                                                                         | Programs that have it                                                                             | Medley                      | Effort | Notes                                                   |
| ------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- | --------------------------- | ------ | ------------------------------------------------------- |
| Crop, resize, rotate, flip, colour, sharpen, auto level, red eye, filters, undo | [Gwenview][gw], [FastStone][fs], [Shotwell][sw-help]                                              | present                     | –      |                                                         |
| Straighten, free rotation with auto-crop                                        | [digiKam][dk], [Shotwell][sw-help], [Apple][ap], [Google][gp-edit]                                | planned (ROADMAP §4)        | M      | ROADMAP lists "arbitrary rotation" and "horizon".       |
| Lossless JPEG rotate, flip and crop                                             | [XnView][xv-faq], [IrfanView][iv], [Geeqie][gq], [gThumb][gt], [Loupe][lp-blog] (orientation tag) | planned (ROADMAP §4)        | M      |                                                         |
| Perspective correction                                                          | [digiKam][dk], [Google][gp-edit]                                                                  | missing                     | M      |                                                         |
| Levels and curves                                                               | [digiKam][dk], [FastStone][fs], [Apple][ap]                                                       | planned (ROADMAP §4, later) | M      |                                                         |
| White balance, warmth                                                           | [digiKam][dk], [Google][gp-edit], [Apple][ap]                                                     | missing                     | S      | Today only warm and cool filters.                       |
| Adjustable filter strength                                                      | [gThumb 4.0][gt-40], [Google][gp-edit]                                                            | missing                     | S      |                                                         |
| Blur or pixelate an area                                                        | [gThumb 4.0][gt-40] (censor filter)                                                               | missing                     | S      | Privacy tool, fits metadata cleaning.                   |
| Text, arrows, shapes, stamps                                                    | [Gwenview][gw], [FastStone][fs] (Draw Board), [XnView][xv], [digiKam][dk] (Insert Text)           | missing                     | M      |                                                         |
| Borders and frames                                                              | [digiKam][dk], [FastStone][fs]                                                                    | missing                     | S      |                                                         |
| Clone stamp, healing, spot removal                                              | [FastStone][fs], [Apple][ap]                                                                      | missing                     | L      | ROADMAP excludes generative fills, not classic healing. |
| Noise reduction, lens correction, vignette                                      | [digiKam][dk] (Lensfun), [Apple][ap]                                                              | missing                     | L      |                                                         |
| Copy edits to other photos                                                      | [darktable][dt-lt] (history stack copy and paste, styles)                                         | missing                     | M      | With the planned recipes.                               |

## 12. Batch operations

| Feature                                                                 | Programs that have it                                                                           | Medley  | Effort | Notes                    |
| ----------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- | ------- | ------ | ------------------------ |
| Convert a whole list with format and quality                            | [XnView][xv-faq], [IrfanView][iv], [FastStone][fs]                                              | present | –      |                          |
| Batch rename with templates                                             | [XnView][xv-faq] (EXIF placeholders), [digiKam][dk], [Gwenview][gw-imp]                         | planned | –      |                          |
| Chained actions with saved presets (resize, watermark, convert, rename) | [digiKam][dk] (Batch Queue Manager), [XnView][xv-faq] (XnConvert, 80+ actions), [IrfanView][iv] | missing | M      |                          |
| Watermark, text or image                                                | [digiKam][dk-doc], [XnView][xv]                                                                 | missing | M      |                          |
| Batch rotate from EXIF orientation                                      | [XnView][xv-faq]                                                                                | missing | S      | After lossless rotation. |
| Batch metadata (keywords, copyright, timestamps)                        | [XnView][xv], [digiKam][dk-doc], [IrfanView][iv]                                                | missing | M      |                          |
| Run a custom script on the selection                                    | [digiKam][dk] (BQM custom script), [gThumb][gt], [qimgv][qi]                                    | missing | S      | Also see section 16.     |

## 13. Comparison

| Feature                                                    | Programs that have it                                                                                                                                         | Medley               | Effort | Notes                                       |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------- | ------ | ------------------------------------------- |
| Two to four photos side by side, synchronized zoom and pan | [digiKam][dk-lt] (Light Table), [Gwenview][gw-view], [XnView][xv-faq], [FastStone][fs], [darktable][dt-cull], [Geeqie][gq], [nomacs][nm-man] (synced windows) | planned (ROADMAP §4) | M      | Needs multiple selection, which is planned. |
| Overlay or A/B slider                                      | [XnView][xv-wp], [nomacs][nm-ghacks] (opacity overlay, secondary, **gap**)                                                                                    | planned (ROADMAP §4) | M      |                                             |
| Culling: compare, then rate or reject at once              | [darktable][dt-cull], [FastStone][fs], [digiKam][dk-lt] (By Pair)                                                                                             | missing              | M      | With ratings.                               |

## 14. Import from cameras and phones

| Feature                                                                                                  | Programs that have it                                                                | Medley  | Effort | Notes                                      |
| -------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ | ------- | ------ | ------------------------------------------ |
| Import from a camera or phone (gPhoto2, MTP, PTP)                                                        | [digiKam][dk], [Shotwell][sw-gh], [Gwenview][gw-imp], [gThumb][gt-wiki], [Apple][ap] | missing | L      | Bindings per platform.                     |
| Import from a card or mounted phone folder: rename template, date folders, skip what is already imported | [digiKam][dk], [Gwenview][gw-imp] (automatic renaming)                               | missing | M      | Reuses batch-rename templates and SHA-256. |
| Delete from the card after import                                                                        | [digiKam][dk]                                                                        | missing | S      |                                            |
| Scanner (TWAIN, SANE)                                                                                    | [XnView][xv], [digiKam][dk]                                                          | missing | L      | Low priority.                              |
| Tethered shooting                                                                                        | [darktable][dt-toc]                                                                  | missing | L      | Outside Medley's scope.                    |

## 15. Export, share, print, contact sheets, wallpaper

| Feature                                         | Programs that have it                                                                                                                | Medley  | Effort | Notes                                                |
| ----------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ | ------- | ------ | ---------------------------------------------------- |
| Save a copy in common formats with size options | [XnView][xv], [darktable][dt-toc] (export module)                                                                                    | present | –      |                                                      |
| Print with a page layout                        | [darktable][dt-toc] (print view), [digiKam][dk-doc] (Print Creator), [FastStone][fs], [XnView][xv], [Shotwell][sw-help], [Apple][ap] | missing | M      | XDG print portal on Linux; native dialogs elsewhere. |
| Contact sheet to JPEG, PNG or PDF               | [XnView][xv-faq], [FastStone][fs], IrfanView **gap**                                                                                 | missing | M      | gThumb 4.0 dropped it ([report][gt-40]).             |
| Set as desktop wallpaper                        | [Shotwell][sw-help], [gThumb][gt], [FastStone][fs], [digiKam][dk-doc]                                                                | missing | S      | Different call on GNOME, KDE, Windows and macOS.     |
| Send by e-mail, resized, without metadata       | [FastStone][fs], [Shotwell][sw-help] (`share-send`), [digiKam][dk-doc]                                                               | missing | S      | "Save a smaller copy" plus `xdg-email` or a portal.  |
| Copy the image to the clipboard, drag it out    | [Loupe][lp-help]                                                                                                                     | missing | S      | Medley copies the path only.                         |
| HTML web gallery                                | [digiKam][dk-doc]                                                                                                                    | missing | M      | Dropped from gThumb 4.0. Low priority.               |
| Upload to Flickr, Piwigo, Immich, Google Photos | [digiKam][dk], [Shotwell][sw-help] (`share-upload`)                                                                                  | missing | L      | ROADMAP §4 excludes cloud and accounts.              |
| Collages, photo books, print orders             | [Google][gp], [Apple][ap]                                                                                                            | missing | L      | Low priority.                                        |

## 16. External editors ("open with")

| Feature                                      | Programs that have it                                                                                                      | Medley            | Effort | Notes                                  |
| -------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- | ----------------- | ------ | -------------------------------------- |
| Open with a system program                   | [digiKam][dk-view] ("Open with Default Application"), [Shotwell][sw-help] (`edit-external`), [FastStone][fs], [Geeqie][gq] | planned           | –      | The menu entry is in the working tree. |
| Favourite editors on a key (GIMP, darktable) | [FastStone][fs] (one keystroke), [Shotwell][sw-help]                                                                       | missing           | S      |                                        |
| Own commands with `%f` and shortcuts         | [qimgv][qi], [gThumb][gt], [Geeqie][gq] (plugins)                                                                          | missing           | S      | Safer than in-process plugins.         |
| Open containing folder                       | none checked                                                                                                               | planned (TODO 22) | –      |                                        |

## 17. Performance

| Feature                                      | Programs that have it                                                                   | Medley               | Effort | Notes                                            |
| -------------------------------------------- | --------------------------------------------------------------------------------------- | -------------------- | ------ | ------------------------------------------------ |
| Thumbnail cache                              | [digiKam][dk] (PGF database), [Geeqie][gq], [FastStone][fs], [XnView][xv-faq] (catalog) | planned              | –      | freedesktop cache (TODO 16).                     |
| Embedded JPEG previews for RAW               | [FastStone][fs], [digiKam][dk-view]                                                     | planned              | –      | With RAW support.                                |
| Reduced-scale JPEG decoding for previews     | [digiKam][dk-view]                                                                      | planned (TODO 16)    | –      |                                                  |
| Pre-scan folders, cache maintenance          | [FastStone][fs] (Pre-scan Folders), [Geeqie][gq] (from cron), [digiKam][dk-doc]         | missing              | S      |                                                  |
| Preload the next and previous photo          | **gap**                                                                                 | **gap**              | S      | Common practice, not confirmed in the docs read. |
| GPU or tiled rendering for very large images | [Loupe][lp] (GPU, tiles; over 256 MP per [blog][lp-blog])                               | missing              | L      | Medley uses Slint's software renderer.           |
| Sandboxed decoders                           | [Loupe][lp] (glycin)                                                                    | planned (ROADMAP §2) | L      | Isolated media worker.                           |
| Safe saves (temporary file, then rename)     | [nomacs 3.23.5][nm-rel]                                                                 | **gap**              | S      | Medley never replaces a file.                    |

## 18. Plugins and scripting

| Feature                                                 | Programs that have it                                                                                                      | Medley  | Effort | Notes                                                     |
| ------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- | ------- | ------ | --------------------------------------------------------- |
| Plugin system                                           | [digiKam][dk], [gThumb][gt-wiki], [nomacs][nm], [Shotwell][sw-help], [IrfanView][iv], [XnView][xv] (Photoshop 8bf filters) | missing | L      | In-process plugins conflict with Medley's isolation plan. |
| Scripting (Lua)                                         | [Geeqie][gq-lua] (OSD, info panes, command line)                                                                           | missing | L      |                                                           |
| Remote control and command line (open, next, slideshow) | [Geeqie][gq]                                                                                                               | missing | M      |                                                           |
| G'MIC filters                                           | [digiKam][dk]                                                                                                              | missing | M      |                                                           |
| More formats through loaders                            | [qimgv][qi], [nomacs][nm] (KImageFormats), [Loupe][lp] (glycin)                                                            | planned | –      | RAW, HEIC, JXL.                                           |

## Recommended next additions

Ranked by value for a viewer and organizer, fit with Medley's design (no database, files stay
where they are, privacy first) and effort. Items that are already planned are left out; the
highest-value of those are comparison, lossless JPEG rotation, straighten and visual duplicates.

1. **Ratings, colour labels and pick/reject flags in XMP (S).** Culling, filters and smart albums
   build on them, and digiKam, darktable, XnView and Lightroom read the same fields.
2. **Keep metadata when saving a copy (M).** Every edit now loses the date taken and camera facts,
   so edited copies sort wrongly and drop out of date views; offer keep all, keep without GPS,
   remove all.
3. **Tags and captions written to the files (M).** Session tags vanish on exit; XMP and IPTC
   keywords survive and other programs see them.
4. **Filter bar for rating, label, tag, date and type (S).** The cheapest way to make a large
   folder usable once ratings exist.
5. **Change date and time in batch (M).** Phone and camera clocks disagree; a shift with a time
   zone fixes sorting, timelines and later GPX matching.
6. **Import from a card or phone folder (M).** Rename template, date folders and "skip what is
   already imported" reuse the planned batch rename and the SHA-256 duplicate code.
7. **Copy or move to preset folders with one key (S).** qimgv's nine destinations make sorting a
   shoot into folders very fast.
8. **Zoom aids: keep zoom across photos, hold-to-100 %, bird's-eye navigator (S).** Needed to
   judge sharpness in a burst before comparison arrives.
9. **Slideshow settings: interval, loop, random, cross-fade (S).** The 5 s fixed interval is the
   most visible slideshow gap.
10. **Set as wallpaper and copy the image to the clipboard (S).** Small, often used, expected in
    every viewer.
11. **Blur or pixelate an area (S).** A privacy tool that fits Medley's metadata cleaning; faces,
    plates and documents can be hidden before sharing.
12. **Batch pipeline with saved presets, including watermark (M).** Turns the existing convert and
    resize code into resize + watermark + convert + rename in one pass.
13. **Contact sheet and print (M).** A contact sheet written as PNG or PDF needs no print API;
    printing can follow through the system portal.
14. **Geotagging tools: drag onto the map, copy coordinates, GPX matching (M).** They make the
    planned map useful for cameras without GPS.
15. **Saved searches as smart albums (M).** An album file that holds a rule instead of paths fits
    the planned album format.

Next in line: white balance and adjustable filter strength (S), full metadata browser (M),
configurable shortcuts and custom commands (S to M), animated image playback (M), perspective
correction (M), timeline histogram (M).

## Sources

Links used above. Secondary sources are marked.

[dk]: https://www.digikam.org/about/features/
[dk-doc]: https://docs.digikam.org/en/index.html
[dk-lt]: https://docs.digikam.org/en/light_table/lighttable_operation.html
[dk-dup]: https://docs.digikam.org/en/maintenance_tools/maintenance_duplicates.html
[dk-meta]: https://docs.digikam.org/en/post_processing/metadata_editor.html
[dk-geo]: https://docs.digikam.org/en/geolocation_editor/geoeditor_coordinates.html
[dk-view]: https://docs.digikam.org/en/setup_application/views_settings.html
[sw]: https://wiki.gnome.org/Apps/Shotwell
[sw-gh]: https://github.com/GNOME/shotwell
[sw-help]: https://github.com/GNOME/shotwell/tree/master/help/C
[sw-news]: https://download.gnome.org/sources/shotwell/0.32/shotwell-0.32.13.news
[gt]: https://github.com/GNOME/gthumb
[gt-news]: https://github.com/GNOME/gthumb/blob/master/NEWS
[gt-wiki]: https://wiki.gnome.org/Apps/Gthumb
[gt-40]: https://ubuntuhandbook.org/index.php/2026/09/gthumb-4-0-released-with-gtk4-port-ppa-updated-for-ubuntu-26-04/
[gw]: https://apps.kde.org/gwenview/
[gw-browse]: https://docs.kde.org/stable_kf6/en/gwenview/gwenview/browse_mode.html
[gw-view]: https://docs.kde.org/stable_kf6/en/gwenview/gwenview/view_mode.html
[gw-fs]: https://docs.kde.org/stable_kf6/en/gwenview/gwenview/fullscreen_mode.html
[gw-sidebar]: https://docs.kde.org/stable_kf6/en/gwenview/gwenview/sidebar.html
[gw-imp]: https://docs.kde.org/stable_kf6/en/gwenview/gwenview/importer.html
[lp]: https://github.com/gnome/loupe
[lp-help]: https://help.gnome.org/loupe/index.html
[lp-blog]: https://blogs.gnome.org/sophieh/2024/09/20/image-viewing-and-editing-in-gnome-47-and-beyond/
[gq]: https://github.com/BestImageViewer/geeqie
[gq-news]: https://github.com/BestImageViewer/geeqie/blob/master/NEWS
[gq-sim]: https://www.geeqie.org/help/GuideReferenceSimilarityAlgorithms.html
[gq-lua]: https://www.geeqie.org/help/GuideReferenceLua.html
[nm]: https://github.com/nomacs/nomacs
[nm-rel]: https://github.com/nomacs/nomacs/releases
[nm-man]: https://dyn.manpages.debian.org/testing/nomacs/nomacs.1
[nm-ghacks]: https://www.ghacks.net/2016/04/29/nomacs-image-viewer-sync/
[qi]: https://github.com/easymodo/qimgv
[xv]: https://www.xnview.com/en/xnviewmp/
[xv-faq]: https://www.xnview.com/en/faq/
[xv-196]: https://newsgroup.xnview.com/viewtopic.php?p=210321
[xv-wp]: https://en.wikipedia.org/wiki/XnView
[dt-toc]: https://docs.darktable.org/usermanual/development/en/
[dt-lt]: https://docs.darktable.org/usermanual/development/en/lighttable/overview/
[dt-cull]: https://docs.darktable.org/usermanual/development/en/lighttable/lighttable-modes/culling/
[dt-coll]: https://docs.darktable.org/usermanual/development/en/module-reference/utility-modules/shared/collections/
[dt-star]: https://docs.darktable.org/usermanual/development/en/lighttable/digital-asset-management/star-color/
[dt-group]: https://docs.darktable.org/usermanual/development/en/lighttable/digital-asset-management/grouping/
[dt-time]: https://docs.darktable.org/usermanual/development/en/module-reference/utility-modules/lighttable/timeline/
[dt-geo]: https://docs.darktable.org/usermanual/development/en/module-reference/utility-modules/shared/geotagging/
[dt-map]: https://docs.darktable.org/usermanual/development/en/map/overview/
[fs]: https://www.faststone.org/FSViewerDetail.htm
[iv]: https://www.irfanview.com/main_what_is_engl.htm
[ap]: https://support.apple.com/guide/photos/welcome/mac
[ap-dup]: https://support.apple.com/guide/photos/remove-duplicates-pht5a3157c1d/mac
[ap-info]: https://support.apple.com/guide/photos/add-titles-captions-and-more-phta4e5a733f/mac
[gp]: https://support.google.com/photos/?hl=en
[gp-edit]: https://support.google.com/photos/answer/6128850
[gp-loc]: https://support.google.com/photos/answer/6153599

Secondary: [gt-40] (Ubuntu Handbook report on gThumb 4.0), [nm-ghacks] (gHacks on nomacs, 2016),
[xv-wp] (Wikipedia), [xv-196] (XnView forum post on 1.9.6). Read through a search index only:
[iv], [gq-sim], [gq-lua], [nm-man], [xv-196].
