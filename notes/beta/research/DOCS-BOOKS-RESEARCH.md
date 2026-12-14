# Documents and books for Medley: PDF, DjVu, comic archives and e-books

Research date: 2026-12-13. Every fact below was read on that day from the linked page unless the
line says otherwise. Scope: what Medley (Rust 2024, Slint 1.19.1 software renderer, MIT OR
Apache-2.0, small base program plus downloadable plugins) needs to open, browse, catalogue and
lightly edit PDF, DjVu, comic archives and e-books. Sources are crates.io (its JSON API), docs.rs,
the projects' own repositories and the format specifications. Nothing was downloaded, installed or
built. **gap** marks a fact that could not be confirmed. **estimate** marks a size that was not
measured (no builds were allowed); measure with `cargo bloat` in a prototype before deciding.
Nothing here is legal advice.

## 1. Summary table

| Need                        | Best candidate (version, licence)                                                                                                       | Pure Rust                           | What must ship                                                                     | Maturity                                                                           | Place                                                                                |
| --------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------- | ---------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| PDF viewing, thumbnails     | [`hayro`](https://crates.io/crates/hayro) 0.10.0, MIT OR Apache-2.0                                                                     | yes, `forbid(unsafe_code)`          | inside the binary; **estimate** +2-4 MB (includes ~240 KB fonts and ~250 KB CMaps) | young (first release 2025-07-22), 916 stars, used by Typst                         | base, run in a child process                                                         |
| PDF viewing, fallback       | [`pdfium-render`](https://crates.io/crates/pdfium-render) 0.9.7, MIT OR Apache-2.0, plus PDFium (BSD-3-Clause and Apache-2.0)           | no (C++ library loaded at run time) | `libpdfium` per platform: 3.8-4.1 MB compressed                                    | PDFium is Chrome's engine; crate since 2022                                        | optional plugin, only if hayro falls short                                           |
| PDF viewing                 | [`mupdf`](https://crates.io/crates/mupdf) 0.8.0, **AGPL-3.0**                                                                           | no                                  | C build                                                                            | mature                                                                             | **excluded: AGPL**                                                                   |
| PDF viewing                 | [`poppler-rs`](https://crates.io/crates/poppler-rs) 0.26.0 (MIT binding) over poppler (**GPL**)                                         | no                                  | system library                                                                     | mature                                                                             | **excluded: GPL**                                                                    |
| PDF viewing                 | [`pdf`](https://crates.io/crates/pdf) 0.10.0 + `pdf_render` (MIT)                                                                       | yes                                 | -                                                                                  | renderer "works for some files"; its crates.io name now belongs to another project | not recommended                                                                      |
| PDF page editing, same file | [`lopdf`](https://crates.io/crates/lopdf) 0.48.0, MIT                                                                                   | yes                                 | **estimate** +1-2 MB                                                               | since 2016, 38.7 M downloads                                                       | base (editor)                                                                        |
| Writing new PDFs            | [`pdf-writer`](https://crates.io/crates/pdf-writer) 0.15.0 / [`krilla`](https://crates.io/crates/krilla) 0.8.2, MIT OR Apache-2.0       | yes                                 | small                                                                              | Typst's PDF stack                                                                  | where needed (OCR plugin already plans pdf-writer)                                   |
| DjVu                        | [`djvu-rs`](https://crates.io/crates/djvu-rs) 1.0.0-rc.2, MIT                                                                           | yes                                 | **estimate** +0.5-1.5 MB                                                           | very young (first release 2026-04-04), 22 stars                                    | plugin                                                                               |
| DjVu, fallback              | DjVuLibre 3.5.30 `ddjvu`, **GPL-2**                                                                                                     | no                                  | nothing: user's own install                                                        | mature                                                                             | outside program only                                                                 |
| CBZ                         | [`zip`](https://crates.io/crates/zip) 9.9.0, MIT                                                                                        | yes                                 | **estimate** +0.1-0.3 MB                                                           | very mature                                                                        | base                                                                                 |
| CBT                         | [`tar`](https://crates.io/crates/tar) 0.4.46, MIT OR Apache-2.0                                                                         | yes                                 | already in Medley's Cargo.lock                                                     | very mature                                                                        | base                                                                                 |
| CB7                         | [`sevenz-rust2`](https://crates.io/crates/sevenz-rust2) 0.28.0, Apache-2.0                                                              | yes                                 | **estimate** +0.3-0.8 MB                                                           | maintained fork, 3.1 M downloads                                                   | plugin                                                                               |
| CBR                         | [`rars`](https://crates.io/crates/rars) 0.13.4, Apache-2.0                                                                              | yes (no C build dependencies)       | **estimate** +0.5-1 MB                                                             | young (first release 2026-05-13)                                                   | plugin, sandboxed                                                                    |
| CBR                         | [`unrar`](https://crates.io/crates/unrar) 0.5.8 wrapper over RARLAB's UnRAR source (**freeware, non-free**)                             | no                                  | -                                                                                  | mature                                                                             | avoid                                                                                |
| ComicInfo.xml               | own reader on `quick-xml` (0.41.0 already in Cargo.lock)                                                                                | yes                                 | tiny                                                                               | schema 2.0; 2.1 is a draft                                                         | base                                                                                 |
| EPUB 2 and 3                | [`rbook`](https://crates.io/crates/rbook) 0.7.13, Apache-2.0, or own reader on `zip` + `quick-xml`                                      | yes                                 | **estimate** +0.3-0.6 MB                                                           | since 2022, 54 stars                                                               | base                                                                                 |
| EPUB                        | [`epub`](https://crates.io/crates/epub) 2.1.6, **GPL-3.0-or-later**                                                                     | yes                                 | -                                                                                  | mature                                                                             | **excluded: GPL**                                                                    |
| FB2, FB2.zip                | own reader on `quick-xml` (the [`fb2`](https://crates.io/crates/fb2) 0.4.4 crate, MIT, is stale)                                        | yes                                 | tiny                                                                               | FB2 is plain XML                                                                   | base                                                                                 |
| MOBI (KF7), AZW, PRC        | own PalmDOC and EXTH reader (the [`mobi`](https://crates.io/crates/mobi) 0.8.0 crate, MIT, last released 2022)                          | yes                                 | tiny                                                                               | spec on MobileRead wiki                                                            | base                                                                                 |
| AZW3 (KF8), KFX             | no mature permissive crate; [`boko`](https://crates.io/crates/boko) is GPL-3.0-or-later                                                 | -                                   | -                                                                                  | -                                                                                  | metadata and cover in base; text later in a plugin, or calibre as an outside program |
| DRM-protected books         | detect and refuse; show metadata only                                                                                                   | -                                   | -                                                                                  | -                                                                                  | base                                                                                 |
| TXT                         | [`encoding_rs`](https://crates.io/crates/encoding_rs) 0.8.44 + [`chardetng`](https://crates.io/crates/chardetng) 1.0.0, both permissive | yes                                 | **estimate** +0.3-0.6 MB                                                           | very mature (Firefox)                                                              | base                                                                                 |
| DOCX, ODT                   | metadata and plain text only, own code on `zip` + `quick-xml`                                                                           | yes                                 | tiny                                                                               | -                                                                                  | base                                                                                 |
| Book text on screen         | Slint `StyledText` (since 1.16) inside Medley's own block layout                                                                        | yes                                 | nothing new                                                                        | `StyledText` has no headings or images                                             | base                                                                                 |

## 2. What Medley already has

Checked in `medley/Cargo.toml` and `medley/Cargo.lock` on 2026-12-13. Already locked: `kurbo`
0.13.1, `moxcms` 0.8.1, `zune-jpeg` 0.5.15, `miniz_oxide` 0.8.9, `zlib-rs` 0.6.9, `flate2`,
`smallvec`, `rustc-hash` 2.1.4, `siphasher`, `bitflags` 2, `quick-xml` 0.41.0, `roxmltree`,
`tar` 0.4.46, `skrifa` 0.44.0, `read-fonts` 0.41.0, `parley` 0.12.0, `chrono` 0.4.45, `sha2`
0.11.3, `image` 0.25.10. Not present: `zip`, `encoding_rs`, `chardetng`, `vello_cpu`, `lopdf`.
Most of hayro's dependency tree is therefore already compiled into Medley (§3.1).

## 3. PDF viewing

### 3.1 hayro (pure Rust) - recommended

- Crate facts ([crates.io API](https://crates.io/api/v1/crates/hayro)): 0.10.0 released
  2026-12-07, "Apache-2.0 OR MIT", first release 2025-07-22, eleven releases in total, 8.26 M
  downloads. Repository [LaurenzV/hayro](https://github.com/LaurenzV/hayro): 916 stars,
  MSRV 1.92.
- Split into crates that can be left out: `hayro-syntax` (parser), `hayro-interpret`,
  `hayro` (bitmap rendering on the CPU through `vello_cpu`), `hayro-svg`, and separate decoders
  `hayro-jpeg2000`, `hayro-jbig2`, `hayro-ccitt`, plus `hayro-font`, `hayro-cmap`,
  `hayro-postscript` ([README](https://github.com/LaurenzV/hayro)).
- Quality claim (README): a PDF that renders correctly in Chrome (PDFium) or Firefox (pdf.js)
  should almost always render in hayro; regression suite of "1,600+ PDFs", many from the pdf.js
  and PDFBox test suites. Not supported: knockout groups, CMYK blending, 3D content
  ([docs.rs](https://docs.rs/hayro/latest/hayro/) also lists isolated or knockout transparency
  groups as unsupported). No independent comparison was found (**gap**).
- Known weak points, in the author's own words: "many ways to trigger timeouts and OOM errors",
  glyph caching missing (performance). So render in a child process with a time and memory limit,
  as Medley already plans for other decoders.
- Fonts: feature `embed-fonts` (default) embeds permissively licensed substitutes for the 14
  standard PDF fonts, about 240 KB; `embed-cmaps` (default) embeds the 61 predefined CMaps, about
  250 KB ([hayro-interpret docs](https://docs.rs/hayro-interpret/latest/hayro_interpret/)).
  `InterpreterSettings` has a `font_resolver` for fonts that are not embedded.
- Images: JPEG (`zune-jpeg`), JPEG 2000, JBIG2, CCITT Group 3/4 decoders are optional features of
  `hayro-syntax` ([dependencies](https://crates.io/api/v1/crates/hayro-syntax/0.10.0/dependencies)).
  Colour management through `moxcms`.
- Annotations and forms: `RenderContent` has `PAGE` and `ANNOTATIONS`
  ([docs](https://docs.rs/hayro-interpret/latest/hayro_interpret/struct.RenderContent.html)), so
  annotation appearances are drawn. AcroForm fields are widget annotations, so filled forms with
  appearance streams should show; this is inferred, not stated (**gap**). No form filling, no
  XFA, no text selection or search in hayro itself (the README says the demo viewer has none).
- Encryption: the 0.10.0 release notes of `hayro-syntax` fix owner passwords, non-ASCII passwords
  and crypt filters ([releases](https://github.com/LaurenzV/hayro/releases)), so encrypted files
  are decrypted. How to pass a user password through the public API: **gap**.
- Dependencies of `hayro` 0.10.0: `vello_cpu` 0.4, `fearless_simd`, `kurbo` 0.13, `pic-scale`,
  `ab_glyph_rasterizer`, `bytemuck`, `rustc-hash`
  ([list](https://crates.io/api/v1/crates/hayro/0.10.0/dependencies)); `hayro-interpret` adds
  `moxcms`, `smallvec`, `siphasher`, `bitflags`; `hayro-font` pulls `skrifa` ^0.50 and `phf`
  ([list](https://crates.io/api/v1/crates/hayro-font/0.6.0/dependencies)). Medley has
  `skrifa` 0.44.0 through Slint, so a second `skrifa`/`read-fonts` copy would be compiled.
- Users: `typst-render` and `typst-svg` 0.15.1 depend on hayro
  ([reverse dependencies](https://crates.io/api/v1/crates/hayro/reverse_dependencies)).
- Platforms: pure Rust, CPU only, no system libraries: Linux, Windows and macOS build with the
  normal toolchain (inferred from the dependency list; not built here).
- Size: crate source 32 KB for `hayro` alone; binary contribution **estimate** 2-4 MB including
  the embedded fonts and CMaps, lower because `kurbo`, `moxcms`, `zune-jpeg` and `miniz_oxide`
  are already linked.

### 3.2 pdfium-render with Google's PDFium

- Crate: [`pdfium-render`](https://crates.io/api/v1/crates/pdfium-render) 0.9.7 (2026-12-06),
  "MIT OR Apache-2.0", since 2022-01, 4.75 M downloads. The
  [README](https://github.com/ajrcarey/pdfium-render) on `main` already describes 0.9.8 and a
  move from `chrono` to `jiff` after RUSTSEC-2026-0543.
- How it binds: loads PDFium at run time by default; a `static` feature links it at build time.
  It does not build PDFium. Binaries come from
  [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) (built every Monday;
  shared libraries only, "we don't plan to add static builds").
- PDFium licence: BSD-3-Clause and Apache-2.0 in one
  [LICENSE](https://pdfium.googlesource.com/pdfium/+/refs/heads/main/LICENSE) file. Third-party
  parts inside the binary (FreeType, OpenJPEG and others) need their notices too (**gap**: the
  exact list in the bblanchon archive was not checked).
- What must ship, from the latest release `chromium/8206` (2026-12-09,
  [GitHub API](https://api.github.com/repos/bblanchon/pdfium-binaries/releases/latest)):
  linux-x64 4,047,501 bytes, linux-arm64 3,902,007, win-x64 4,136,978, mac-arm64 3,795,861,
  mac-x64 4,035,519, mac universal 7,711,741 (all `.tgz`, compressed). The unpacked library size:
  **gap**. The V8 (JavaScript/XFA) build is 14.5 MB compressed and not needed.
- Features: page rendering (also partial), text and image extraction, text search, form field
  reading, filling and rendering, annotations, creating pages, adding text/path/image objects,
  watermarks, page deletion, rotation, concatenation, saving
  ([README](https://github.com/ajrcarey/pdfium-render); `PdfPages` has `create_page_at_index`,
  `copy_page_range_from_document`, `append`, `watermark`, `tile_into_new_document`,
  [docs](https://docs.rs/pdfium-render/latest/pdfium_render/prelude/struct.PdfPages.html)).
- Limits: PDFium is not thread-safe; the `thread_safe` feature only serialises calls behind a
  mutex. The README notes a macOS bug in PDFium build 6996.
- Platforms: Linux (glibc x64/arm64/arm/x86), Windows (x64/x86/arm64), macOS (x64/arm64/universal)
  binaries exist; musl builds are listed as failing.
- Verdict: the most faithful renderer of the permissive options, and a full editor, but a 4 MB
  C++ download per platform and a C++ attack surface. Worth keeping as a plan B plugin.

### 3.3 MuPDF bindings - excluded (AGPL)

[`mupdf`](https://crates.io/api/v1/crates/mupdf) 0.8.0 (2026-06-22), licence **AGPL-3.0**;
builds MuPDF from source (C/C++ toolchain and libclang needed,
[README](https://github.com/messense/mupdf-rs)). Excellent renderer and editor, and it also reads
EPUB, CBZ, XPS and SVG ([mupdf.com](https://mupdf.com/)), but AGPL would bind all of Medley;
Artifex sells a commercial licence instead. Not usable.

### 3.4 Poppler bindings - excluded (GPL)

[`poppler-rs`](https://crates.io/api/v1/crates/poppler-rs) 0.26.0 is MIT itself but binds
`poppler-glib`. Poppler's README says it is GPL, not LGPL, so programs that call it must be GPL
too ([Debian copy of README](https://sources.debian.org/src/poppler/26.01.0-2/README.md),
via search; the freedesktop GitLab answered automated reads with a bot check). The exact GPL
version (v2, v3, "or later") is unclear in poppler's own files
([2017 bug 103547](https://bugs.freedesktop.org/show_bug.cgi?id=103547)). Latest poppler 26.12.0,
2026-12-03 ([poppler.freedesktop.org](https://poppler.freedesktop.org/)). Also a system library
that is awkward on Windows and macOS. Not usable inside Medley.

### 3.5 pdf-rs and a name trap

- [`pdf`](https://crates.io/api/v1/crates/pdf) 0.10.0 (2026-03-02), MIT: reader; "Modifying and
  writing PDFs is still experimental" ([README](https://github.com/pdf-rs/pdf)).
- [pdf-rs/pdf_render](https://github.com/pdf-rs/pdf_render), MIT: experimental viewer that "Works
  for some files"; last commit 2025-07-02
  ([API](https://api.github.com/repos/pdf-rs/pdf_render/commits?per_page=3)).
- Trap: the crates.io name `pdf-render` (same as `pdf_render` for crates.io) now belongs to
  PDFluent (2.0.2, 2026-12-08, "Apache-2.0 OR MIT",
  [API](https://crates.io/api/v1/crates/pdf_render)), whose SDK builds on hayro. PDFluent's own
  licence changed from AGPL/commercial to MIT at 1.6.0 and its renderer is hayro, so use hayro
  directly ([pdfluent-sdk](https://github.com/pdfluent/pdfluent-sdk)).

### 3.6 Others seen

[`pdf_oxide`](https://crates.io/api/v1/crates/pdf_oxide) 0.3.78 (MIT OR Apache-2.0, text
extraction focus, since 2025-11) and [`oxidize-pdf`](https://crates.io/api/v1/crates/oxidize-pdf)
5.7.0 (MIT, since 2025-07) are young all-in-one toolkits; neither is a better renderer than hayro
by any source found. Not evaluated further.

## 4. PDF editing

### 4.1 What each operation needs

| Operation                           | lopdf 0.48.0 (pure Rust, MIT)                                                                                          | pdfium-render (plugin)                    | qpdf CLI (Apache-2.0, outside program) |
| ----------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- | -------------------------------------- |
| Delete pages                        | `delete_pages`                                                                                                         | per-page delete (README)                  | `--pages`                              |
| Reorder pages                       | edit the `/Kids` array of the page tree (no helper)                                                                    | copy into new order                       | `--pages`                              |
| Insert pages / merge files          | `renumber_objects_with` + README "Merge PDF documents" example                                                         | `copy_page_range_from_document`, `append` | `--pages`                              |
| Split                               | copy + `delete_pages` + `prune_objects`                                                                                | copy ranges to new document               | `--split-pages`                        |
| Rotate                              | set `/Rotate` in the page dictionary (no helper)                                                                       | rotation (README)                         | `--rotate`                             |
| Replace a page with an edited image | new image XObject (`insert_image` with feature `embed_image`, or a hand-made stream) on a page with the same MediaBox  | add image object                          | -                                      |
| Add text                            | `add_page_contents` with a standard font; Unicode needs an embedded font (feature `font_embedding` uses `skrifa` 0.45) | text objects, custom fonts                | -                                      |
| Watermark                           | `insert_form_object` / `add_xobject` + content                                                                         | `watermark()`                             | `--overlay` / `--underlay`             |
| Keep the rest intact                | `IncrementalDocument` and `new_from_prev`: append changes after the original bytes                                     | saving (incremental mode **gap**)         | structure-only transformations         |

Sources: [lopdf Document](https://docs.rs/lopdf/latest/lopdf/struct.Document.html),
[lopdf items](https://docs.rs/lopdf/latest/lopdf/all.html),
[lopdf features](https://docs.rs/crate/lopdf/latest/features),
[lopdf README](https://github.com/J-F-Liu/lopdf),
[qpdf CLI](https://qpdf.readthedocs.io/en/stable/cli.html),
[qpdf licence](https://qpdf.readthedocs.io/en/stable/license.html).

### 4.2 lopdf - recommended for "edit a page, save in the same file"

- 0.48.0 (2026-12-04), MIT (the bundled Montserrat font has its own licence), since 2016,
  38.7 M downloads, crate source 366 KB ([API](https://crates.io/api/v1/crates/lopdf)).
- Saves with object streams and cross-reference streams (`save_modern`) or classically;
  decrypts (`authenticate_password`; README: by default only empty passwords, "some algorithms
  may not be fully supported"); extracts text, reads outlines, has `PdfMetadata` for
  title/author.
- Dependencies are pure Rust: `nom`, `flate2`, `aes`, `cbc`, `md-5`, `sha2`, `encoding_rs`,
  `brotli-decompressor`, `weezl`, `indexmap` and others
  ([list](https://crates.io/api/v1/crates/lopdf/0.48.0/dependencies)). Default features pull
  `rayon` and `chrono`; turn defaults off.
- Plan for page editing: render the page with hayro, edit it in Medley's editor, encode JPEG or
  PNG, write a new page object with that image and the old MediaBox/Rotate, swap it into the page
  tree, save as an incremental update. The original bytes stay untouched and older revisions stay
  recoverable; a digital signature then covers only the earlier revision. The edited page loses
  its text layer (say so in the UI; OCR plugin can add one back).
- Size: **estimate** +1-2 MB.

### 4.3 Writing new PDFs

- [`pdf-writer`](https://crates.io/api/v1/crates/pdf-writer) 0.15.0 (2026-05-27), MIT OR
  Apache-2.0, Typst's low-level writer.
- [`krilla`](https://crates.io/api/v1/crates/krilla) 0.8.2, MIT OR Apache-2.0: high-level PDF
  creation (text with subsetting, images, PDF/A, PDF/UA); encryption and signatures out of scope
  ([README](https://github.com/LaurenzV/krilla)). Its `pdf` feature pulls `hayro-write`
  ([features](https://docs.rs/crate/krilla/latest/features)) and, per krilla's source,
  `Document::embed_pdf_pages` copies pages of an existing PDF into a new one (found through a
  search of docs.rs source; exact type names in 0.8.2: **gap**). This builds a new file, it does
  not keep the old one intact.
- [`hayro-write`](https://docs.rs/hayro-write/latest/hayro_write/) 0.10.0: turns pages of an
  existing PDF into XObjects or new pages; documented as internal, "not meant for external use".
- [`printpdf`](https://crates.io/api/v1/crates/printpdf) 0.13.1, "MIT AND BSD-3-Clause" (Foxit
  font metrics): creates PDFs; editing goes through a JSON round trip and rebuilds the file
  ([README](https://github.com/fschutt/printpdf)). Not for in-place edits.
- [`qpdf`](https://crates.io/api/v1/crates/qpdf) 0.3.8 binds QPDF (C++, Apache-2.0); `vendored`
  feature builds it statically; tested on Linux, Windows and macOS
  ([README](https://github.com/ancwrd1/qpdf-rs)). Not needed if lopdf works.

## 5. DjVu

- [`djvu-rs`](https://crates.io/api/v1/crates/djvu-rs) 1.0.0-rc.2 (2026-12-06), MIT, first
  release 2026-04-04, 79 releases in eight months, crate source 2.37 MB. README
  ([repo](https://github.com/matyushkin/djvu-rs)): pure Rust, "written from the public DjVu v3
  specification", no code from DjVuLibre; renders pages to RGBA (also tiles for zoom), extracts
  the text layer (plain, hOCR, ALTO), bookmarks, exports PDF/EPUB/TIFF/PNG/CBZ, encodes and
  edits; fuzzing and a SECURITY.md on untrusted input. Claims to be faster than DjVuLibre 3.5.29.
  Limits it states: legacy `FORM:BM44`/`FORM:PM44` pages read-only; restrictions on editing
  indirect multi-file documents. Builds for Linux, Windows, macOS (Python wheels exist for all
  three). Codecs are split into `djvu-iff`, `djvu-bzz`, `djvu-jb2`, `djvu-iw44`, `djvu-zp`.
  The clean-room claim is the author's own statement (**gap**: not verifiable here). Very young,
  22 stars: run it in a sandboxed plugin.
- [`djvu`](https://crates.io/api/v1/crates/djvu) 0.1.0 (bugzmanov), **GPL-3.0-or-later**:
  excluded.
- DjVuLibre 3.5.30 (2026-05-05, [homepage](https://djvu.sourceforge.net/)), GPL-2
  ([SourceForge](https://sourceforge.net/projects/djvu/); "or later" not stated on the page).
  Only as an outside program the user installed: `ddjvu -page=N -size=WxH -format=ppm|tiff|pdf`
  renders one page ([man page](https://djvu.sourceforge.net/doc/man/ddjvu.html)).

## 6. Comic archives

### 6.1 Containers

- **CBZ** (ZIP): [`zip`](https://crates.io/api/v1/crates/zip) 9.9.0, MIT, 393 M downloads;
  random access by index. **estimate** +0.1-0.3 MB with deflate from the already-linked
  `flate2`/`zlib-rs`.
- **CBT** (tar): [`tar`](https://crates.io/api/v1/crates/tar) 0.4.46, MIT OR Apache-2.0, already
  in Cargo.lock. Tar has no index: read once and keep offsets.
- **CB7** (7z): [`sevenz-rust2`](https://crates.io/api/v1/crates/sevenz-rust2) 0.28.0
  (2026-12-11), Apache-2.0, pure Rust, a maintained fork of the unmaintained
  [`sevenz-rust`](https://crates.io/api/v1/crates/sevenz-rust) (last release 2024-07). Decodes
  LZMA, LZMA2, PPMd, BZIP2, COPY; Deflate, Brotli, LZ4, ZSTD behind features; BCJ/BCJ2 filters;
  AES ([README](https://github.com/hasenbanck/sevenz-rust)). Solid archives need the earlier data
  decoded first, so the first page of a solid 7z costs more.
- **CBR** (RAR):
  - [`rars`](https://crates.io/api/v1/crates/rars) 0.13.4 (2026-12-11), Apache-2.0, first release
    2026-05-13. "A Rust implementation of RAR" for all versions from the DOS era through RAR 7;
    reads, writes, repairs ([README](https://github.com/bitplane/rars)); random access to one
    member in non-solid sets, `MemberReader` into memory, encryption behind a feature
    ([docs](https://docs.rs/rars/latest/rars/)). No C build dependencies in its
    [dependency list](https://crates.io/api/v1/crates/rars/0.13.4/dependencies). The README says it
    began as "an agentic development experiment" and "could use more testing". Whether it was
    written without UnRAR source: not stated (**gap**). Use in a sandboxed plugin.
  - [`unrar`](https://crates.io/api/v1/crates/unrar) 0.5.8 (last release 2025-02-19): the Rust
    wrapper is MIT OR Apache-2.0, but it compiles RARLAB's UnRAR C++ source, which "uses its own
    license" ([README](https://github.com/muja/unrar.rs)). That
    [licence](https://raw.githubusercontent.com/muja/unrar.rs/master/unrar_sys/vendor/unrar/license.txt)
    is freeware: free to use for extracting RAR, but the code may not be used to develop a
    RAR-compatible archiver or to recreate the RAR compression algorithm, and its paragraph must
    be carried in documentation and source comments. Debian ships it in **non-free**
    ([unrar-nonfree](https://packages.debian.org/source/sid/unrar-nonfree)). It is not an
    open-source licence, so it does not fit an MIT OR Apache-2.0 release. Avoid.
- Detect the container by magic bytes, not by extension: RAR 5.0 starts with
  `52 61 72 21 1A 07 01 00`, RAR 1.5-4.x with `52 61 72 21 1A 07 00`
  ([RARLAB technote](https://www.rarlab.com/technote.htm)); ZIP with `PK`. A misnamed archive
  then opens with the right reader.

### 6.2 ComicInfo.xml (series, number, writer, year)

- Origin: ComicRack (no longer developed); now documented by the
  [Anansi Project](https://anansi-project.github.io/docs/comicinfo/intro). Versions 1.0, 2.0 and
  2.1 (**draft**).
- File: `ComicInfo.xml` at the root of the archive (stated by
  [Kavita](https://wiki.kavitareader.com/guides/metadata/comics/); the Anansi pages do not say).
- v2.0 fields ([schema](https://anansi-project.github.io/docs/comicinfo/schemas/v2.0)): Title,
  Series, Number (string, so "1A" or "1.5" are allowed), Count, Volume, AlternateSeries/Number/
  Count, Summary, Notes, Year, Month, Day, Writer, Penciller, Inker, Colorist, Letterer,
  CoverArtist, Editor, Publisher, Imprint, Genre, Web, PageCount, LanguageISO, Format,
  BlackAndWhite, Manga (Unknown/No/Yes/YesAndRightToLeft), Characters, Teams, Locations,
  ScanInformation, StoryArc, SeriesGroup, AgeRating, Pages, CommunityRating, MainCharacterOrTeam,
  Review. Integers default to -1 (not set).
- In the v2.1 draft ([schema](https://anansi-project.github.io/docs/comicinfo/schemas/v2.1)) but
  not in the v2.0 schema: Translator, Tags, StoryArcNumber, GTIN.
- Meaning ([documentation](https://anansi-project.github.io/docs/comicinfo/documentation)):
  several writers go into one comma-separated value; Count may differ between issues, so take it
  from the newest; `Manga=YesAndRightToLeft` means right-to-left reading; `Pages/Page` has
  `Image`, `Type` (e.g. `FrontCover`), `DoublePage`, sizes.
- How a catalogue uses it (Kavita): group by Series (or SeriesSort), sort by Number, Volume sets
  the volume, Year/Month/Day as release date, GTIN as ISBN, SeriesGroup as a collection,
  StoryArc as a reading list, Format values like Annual/TPB/One-Shot as specials.
- Crates: [`comic-info`](https://crates.io/crates/comic-info) 1.0.0 (35 downloads) and
  [`cbz`](https://crates.io/crates/cbz) 1.0.2 (97 downloads) exist but are barely used
  ([search](https://crates.io/api/v1/crates?q=comicinfo)). A serde/quick-xml struct of ~45
  optional fields is a few hundred lines in Medley.
- Without ComicInfo.xml: series and number from the file name; cover = `FrontCover` page, else
  the first image in natural sort order.

## 7. E-books

### 7.1 EPUB 2 and 3

- Spec: [EPUB 3.3](https://www.w3.org/TR/epub-33/) (W3C Recommendation; the page is dated
  13 January 2026). A ZIP with `META-INF/container.xml` pointing to the package document (OPF).
- Metadata in the OPF: `dc:title`, `dc:identifier`, `dc:language` are required; `dc:creator`
  with `file-as` (sort form) and `role` refinements; `dc:date`, `dc:publisher`, `dc:subject`.
- Series, EPUB 3: `meta property="belongs-to-collection"` refined by `collection-type` =
  `series` (open-ended) or `set` (finite), and `group-position` (number, may be dotted).
- Series, EPUB 2 (calibre's convention): `<meta name="calibre:series" content="..."/>` and
  `<meta name="calibre:series_index" content="5"/>`. Calibre reads EPUB 3 first, then these, and
  defaults the index to 1.0 ([calibre opf3.py](https://raw.githubusercontent.com/kovidgoyal/calibre/master/src/calibre/ebooks/metadata/opf3.py);
  read only, calibre is GPL-3, copy no code).
- Cover: manifest item with `properties="cover-image"` (EPUB 3; optional). EPUB 2 files use
  `<meta name="cover" content="item-id"/>` (common convention; not checked in a spec, **gap**).
- Fonts may be obfuscated with `http://www.idpf.org/2008/embedding`, listed in
  `META-INF/encryption.xml`; the spec says this is not encryption, and reading systems need not
  de-obfuscate. Medley can simply ignore embedded fonts.
- Files that must never be encrypted: `mimetype`, `META-INF/container.xml`, `encryption.xml`,
  `manifest.xml`, `metadata.xml`, `rights.xml`, `signatures.xml` and the package document. So
  title, author and series are always readable, even in a DRM-protected book.
- Crates:
  - [`rbook`](https://crates.io/api/v1/crates/rbook) 0.7.13 (2026-11-13), Apache-2.0, since
    2022-12, 54 stars, crate source 258 KB, depends on `zip` ^9.5, `quick-xml` ^0.42,
    `indexmap`, `percent-encoding`, `thiserror`
    ([list](https://crates.io/api/v1/crates/rbook/0.7.13/dependencies)). Reads and writes EPUB 2
    and 3: titles, creators (with file-as), languages, identifiers (with scheme), publishers,
    dates, tags, description; cover via `manifest().cover_image()`; reading order via
    `reader()`; ToC including NCX and landmarks ([docs](https://docs.rs/rbook/latest/rbook/)).
    No series accessor: read `belongs-to-collection` through `metadata().by_property(...)`
    ([EpubMetadata](https://docs.rs/rbook/latest/rbook/epub/metadata/struct.EpubMetadata.html));
    whether `calibre:series` (a `name=` meta) is reachable: **gap**. Note `quick-xml` 0.42 vs
    Medley's 0.41: one more copy unless aligned.
  - [`epub-parser`](https://crates.io/api/v1/crates/epub-parser) 0.3.4, MIT, 10 commits, NCX only
    ([repo](https://github.com/zhangwfjh/epub-parser)): too thin.
  - [`epub`](https://crates.io/api/v1/crates/epub) 2.1.6: **GPL-3.0-or-later**, excluded.
  - Own reader: OPF and NCX/nav are small XML files; `zip` + `quick-xml` are enough for the
    catalogue part (metadata, cover, spine). rbook saves that work and adds writing.

### 7.2 FB2 and FB2.zip

- Schema: [FictionBook.xsd](https://raw.githubusercontent.com/gribuser/fb2/master/FictionBook.xsd),
  namespace `http://www.gribuser.ru/xml/fictionbook/2.0`. One XML file, in UTF-8 or a legacy
  encoding such as Windows-1251 (the `fb2` crate README mentions it); `.fb2.zip` is that file
  zipped.
- `description/title-info`: `genre` (1+), `author` (1+; `first-name`, `middle-name`,
  `last-name`, or only `nickname`), `book-title`, `annotation`, `keywords`, `date` (text plus
  optional `value`), `coverpage` (`image` with `xlink:href="#id"`), `lang`, `src-lang`,
  `translator`, `sequence` (0+, attributes `name` required and `number` integer optional).
- `publish-info` (optional): `book-name`, `publisher`, `city`, `year`, `isbn`, `sequence`.
  `document-info` is required; `custom-info` optional.
- Images: `<binary id="..." content-type="...">` with base64 data.
- Body: nested `section`s with `title`, `epigraph`, `p`, `subtitle`, `poem`, `cite`,
  `empty-line`, `table`, `image`; inline `strong`, `emphasis`, `strikethrough`, `sub`, `sup`,
  `code`, `a`. A semantic structure that maps straight onto a simple reflow viewer. A second
  `body name="notes"` holds footnotes.
- Crate [`fb2`](https://crates.io/api/v1/crates/fb2) 0.4.4, MIT, last release 2023-10-07, claims
  to read "95% of FB2 files" ([repo](https://github.com/r-glazkov/fb2)), but pins `quick-xml`
  ^0.30 ([list](https://crates.io/api/v1/crates/fb2/0.4.4/dependencies)), a third copy. Writing
  Medley's own reader on the existing `quick-xml` plus `encoding_rs` is the smaller choice.

### 7.3 MOBI, AZW, AZW3 (KF8), KFX

- MOBI ([MobileRead wiki](https://wiki.mobileread.com/wiki/MOBI)): a PalmDOC database; record 0
  holds the PalmDOC header (compression 1 none, 2 PalmDOC LZ77, 17480 HUFF/CDIC; encryption type
  at offset 12: 0 none, 1 old Mobipocket, 2 Mobipocket), the MOBI header and EXTH records: 100
  author, 101 publisher, 103 description, 104 ISBN, 105 subject, 106 publishing date, 113 ASIN,
  121 KF8 boundary, 201 cover offset, 202 thumbnail offset, 503 updated title, 524 language. The
  full title is at the end of record 0. No series record is listed (**gap**). Text is an HTML
  3.2-like markup with tags such as `<mbp:pagebreak/>`. AZW is MOBI with another DRM scheme.
- KF8 / AZW3 ([MobileRead wiki](https://wiki.mobileread.com/wiki/KF8)): "essentially a compiled
  ePub" (HTML5/CSS3) inside the same PalmDOC structure; KindleGen files often hold both a MOBI
  (KF7) and a KF8 part, split at EXTH 121. KFX is "KF version 10". The internal layout of KF8
  text (skeleton and fragment indexes) is not on that page (**gap**).
- Crates:
  - [`mobi`](https://crates.io/api/v1/crates/mobi) 0.8.0, MIT, last release 2022-12-11: title,
    author, publisher, description, ISBN, date, language, `compression()`, `encryption()`,
    `image_records()`, `content_as_string()`
    ([docs](https://docs.rs/mobi/latest/mobi/struct.Mobi.html)); KF8 not mentioned; whether HUFF/
    CDIC is decoded or only recognised: **gap**. Depends on `encoding` 0.2
    ([list](https://crates.io/api/v1/crates/mobi/0.8.0/dependencies)), which is unmaintained
    ([RUSTSEC-2021-0153](https://rustsec.org/advisories/RUSTSEC-2021-0153.html)). Better: Medley's
    own reader from the MobileRead description (PalmDOC LZ77 and EXTH are small).
  - [`boko`](https://crates.io/api/v1/crates/boko) 0.6.0: reads and writes EPUB, AZW3, KFX, reads
    MOBI ([repo](https://github.com/zacharydenton/boko)), but **GPL-3.0-or-later**: only as an
    outside program.
  - [`ebook-rs`](https://crates.io/api/v1/crates/ebook-rs) 0.21.2, MIT, first release 2026-08-05,
    73 releases: claims 30 input formats including AZW3, KFX, LIT, PDB, FB2, rejects DRM-protected
    Kindle files ([repo](https://github.com/SV-stark/ebook-rs)). Too young to depend on; worth
    watching for KF8.
  - [`iepub`](https://crates.io/api/v1/crates/iepub) 1.3.8, MIT: EPUB and MOBI read/write and
    conversion ([repo](https://github.com/inkroom/iepub)); AZW3 not mentioned.
- Outside program option: calibre's `ebook-meta` (reads metadata of about 45 formats,
  `--get-cover`, `--to-opf`; [manual](https://manual.calibre-ebook.com/generated/en/ebook-meta.html))
  and `ebook-convert` (to EPUB). Calibre is GPL-3
  ([LICENSE](https://raw.githubusercontent.com/kovidgoyal/calibre/master/LICENSE)), so only if
  the user has it installed.

### 7.4 DRM: detect, never break

- EPUB: if `META-INF/rights.xml` exists, or `encryption.xml` lists any resource with an algorithm
  other than font obfuscation, the book is protected. Readium LCP keeps its licence in
  `META-INF/license.lcpl` and marks protected resources in `encryption.xml`
  ([LCP spec](https://readium.org/lcp-specs/releases/lcp/latest)). Medley shows metadata and the
  cover (if the cover itself is not listed as encrypted) and says "protected; open it in the
  program it was bought for". No decryption, not even LCP with a user passphrase (that is for
  certified readers).
- MOBI/AZW/AZW3: encryption type at record-0 offset 12 not 0 means protected. Whether EXTH
  metadata stays readable in protected files: likely (it sits in record 0) but **gap**.
- KFX from Amazon is normally protected; skip.
- PDF: password-protected files are opened only with the password the user types (hayro and
  lopdf decrypt with a known password; that is not DRM removal). Permission flags (no print, no
  copy) should be respected in the UI.

### 7.5 TXT

UTF-8 and UTF-16 by BOM; otherwise guess with
[`chardetng`](https://crates.io/api/v1/crates/chardetng) 1.0.0 (Apache-2.0 OR MIT, Firefox's
detector) and decode with [`encoding_rs`](https://crates.io/api/v1/crates/encoding_rs) 0.8.44
("(Apache-2.0 OR MIT) AND BSD-3-Clause"). Both also serve FB2 and old MOBI text. Paragraphs are
split on blank lines. Metadata: title from the file name only.

### 7.6 DOCX and ODT (only the trivial part)

- Both are ZIP + XML, so `zip` + `quick-xml` cover the catalogue: DOCX `docProps/core.xml`
  (Dublin Core title, creator, dates) and `docProps/app.xml`; ODT `meta.xml` and
  `Thumbnails/thumbnail.png` ([Library of Congress format note](https://loc.gov/preservation/digital/formats/fdd/fdd000247.shtml);
  recommended, not required). Exact OPC part names for a DOCX thumbnail: **gap**.
- Plain text with headings: DOCX `w:p`/`w:r`/`w:t`, ODT `text:h`/`text:p`. Good enough for a
  preview. Real page layout (tables, floats, fonts) is not trivial: leave it to LibreOffice.
- [`docx-rs`](https://crates.io/api/v1/crates/docx-rs) 0.4.22 (MIT) is mainly a writer; no need.

### 7.7 Other book formats

- KEPUB (Kobo) is EPUB with extra spans: open as EPUB.
- Fixed-layout EPUB (comics, picture books): laying out such XHTML pages faithfully is not
  trivial; when every spine item is just one image, show the images like a CBZ.
- HTML and Markdown books: same reflow path as EPUB chapters.
- RTF, CHM, LIT, PDB/eReader: legacy; only through calibre if installed (not checked further).
- M4B audiobooks belong to the music side (chapters), not here.

### 7.8 Showing book text in Slint

- Slint 1.16 added `StyledText` and `@markdown(...)`
  ([blog](https://slint.dev/blog/slint-1.16-released)). Supported: italics, strikethrough, inline
  code, links (`link-clicked` callback), ordered and unordered lists, `<u>`, `<font color>`,
  selection and copy. Not supported: headings, images, tables, block quotes, sub/superscript,
  horizontal rules, footnotes ([docs](https://docs.slint.dev/latest/docs/slint/reference/elements/styledtext/);
  the versioned 1.19.1 URL redirects to "latest"). Bold is not in the table (**gap**: test in
  1.19.1).
- So a simple reader is feasible without new crates: parse a chapter (EPUB XHTML, FB2 section,
  MOBI HTML) into blocks: heading (a `Text` with larger size and weight), paragraph
  (`StyledText`), image (`Image`), list, quote (indented paragraph), rule. Show them in a
  scrolling `ListView`, one chapter at a time, with font size, line spacing, light/sepia/dark
  and a remembered position. CSS is ignored apart from what maps to these blocks. Right-to-left
  and vertical text: **gap** (depends on Slint's text layout).
- Full HTML/CSS fidelity would need a layout engine. [Blitz](https://github.com/DioxusLabs/blitz)
  (`blitz-dom` 0.3.0-beta.7, MIT OR Apache-2.0) is beta and builds on Servo's
  [`stylo`](https://crates.io/api/v1/crates/stylo) (**MPL-2.0**); a headless render-to-image
  example was not found (**gap**). Not worth it for "reflowed text with images".

### 7.9 Calibre-style metadata model

Calibre's fields ([metadata/book/**init**.py](https://raw.githubusercontent.com/kovidgoyal/calibre/master/src/calibre/ebooks/metadata/book/__init__.py)):
`title` (never empty, "Unknown"), `title_sort`, `authors` (ordered list), `author_sort` and
`author_sort_map` (sort form per author), `series` (string), `series_index` (float), `tags`,
`rating` (0-10, so half stars), `comments` (HTML), `identifiers` (scheme to value: `isbn`, `doi`,
`amazon` ...), `languages` (ordered), `publisher`, `pubdate`, `timestamp` (date added),
`last_modified`, `cover`, `uuid`. A calibre library is `Author/Title (id)/` folders, one SQLite
`metadata.db`, and a `metadata.opf` backup in every book folder (calibre 9.20.0 manual:
[FAQ](https://manual.calibre-ebook.com/faq.html) and
[calibredb](https://manual.calibre-ebook.com/generated/en/calibredb.html), read through a search
index): Medley can import a calibre library read-only from those OPF files.

Proposed Medley model: `Book { title, title_sort, authors: [ { name, sort } ], series,
series_index: f64 (default 1.0, two decimals), volume, languages, publisher, year/date,
identifiers {isbn, ...}, genres/tags, description, rating, cover }`, grouped like the photo
catalogue: Author → Series → book by `series_index`.

PDF column: standard Info dictionary keys (not re-checked in the PDF specification here).

| Field          | EPUB 3                                             | EPUB 2                       | FB2                               | ComicInfo                       | MOBI EXTH      | PDF               |
| -------------- | -------------------------------------------------- | ---------------------------- | --------------------------------- | ------------------------------- | -------------- | ----------------- |
| Series         | `belongs-to-collection` + `collection-type=series` | `calibre:series`             | `sequence@name`                   | `Series`                        | none (**gap**) | none in Info dict |
| Number         | `group-position`                                   | `calibre:series_index`       | `sequence@number`                 | `Number` (+`Volume`)            | -              | -                 |
| Authors + sort | `dc:creator` + `file-as`                           | `dc:creator` + `opf:file-as` | `author` first/last name          | `Writer` (comma list)           | 100            | `/Author`         |
| Language       | `dc:language`                                      | `dc:language`                | `lang`                            | `LanguageISO`                   | 524            | -                 |
| Year           | `dc:date`                                          | `dc:date`                    | `date@value`, `publish-info/year` | `Year`                          | 106            | `/CreationDate`   |
| ISBN           | `dc:identifier` (scheme)                           | same                         | `publish-info/isbn`               | `GTIN` (2.1 draft)              | 104            | -                 |
| Genre          | `dc:subject`                                       | `dc:subject`                 | `genre`                           | `Genre`, `Tags`                 | 105            | `/Keywords`       |
| Cover          | `cover-image` item                                 | `meta name=cover`            | `coverpage/image`                 | `FrontCover` page / first image | 201            | page 1 render     |

## 8. Recommendation

### Base program (small, permissive, pure Rust)

| Part                                                                           | Crates                                                                                 | New size (all **estimates**) |
| ------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------- | ---------------------------- |
| PDF view, thumbnails, page count, metadata                                     | `hayro` 0.10 (no default features you do not need), run as a child process with limits | 2-4 MB                       |
| PDF single-page editing, saved in the same file                                | `lopdf` 0.48 (default features off), incremental save                                  | 1-2 MB                       |
| CBZ, CBT, ComicInfo.xml                                                        | `zip` 9.9, `tar` (present), `quick-xml` (present)                                      | 0.1-0.3 MB                   |
| EPUB, FB2, FB2.zip, MOBI (KF7) and AZW3 metadata/cover, TXT, DOCX/ODT metadata | `rbook` 0.7 or own code; own FB2/PalmDOC/EXTH readers; `encoding_rs`, `chardetng`      | 0.6-1.2 MB                   |
| Reader view                                                                    | Slint `StyledText`, `Text`, `Image`, `ListView`                                        | 0                            |
| Total                                                                          |                                                                                        | about 4-7 MB                 |

If even that is too much for the base, move the PDF part (hayro + lopdf) into a "Documents"
plugin; comics and e-books would still fit in under 2 MB.

### Plugins

- **Archives and DjVu** (one signed helper, sandboxed, **estimate** 2-4 MB): `rars` (CBR),
  `sevenz-rust2` (CB7), `djvu-rs` (DjVu). All pure Rust and permissive, all young or complex
  decoders of untrusted files, which is the reason to isolate them.
- **PDFium** (optional, ~4 MB download per platform, compressed): only if real files show that
  hayro is not good enough (forms, speed, exotic files). Also gives text search.
- **KF8/AZW3 text** later: own reader or a matured `ebook-rs`; until then calibre's
  `ebook-convert` if installed.

### Outside programs only (never bundled)

DjVuLibre `ddjvu` (GPL-2), calibre `ebook-meta`/`ebook-convert` (GPL-3), `boko` (GPL-3), qpdf CLI
(Apache-2.0, optional).

### Not used

MuPDF (AGPL), poppler (GPL), the `epub` crate (GPL), the `djvu` crate (GPL), UnRAR source
(non-free licence), pdf-rs `pdf_render` (experimental), `mobi` and `fb2` crates (stale
dependencies).

## 9. Gaps

- hayro: user-password API, AcroForm appearance rendering, binary size, behaviour on large scans
  (memory). Measure on a set of real PDFs before deciding against PDFium.
- PDFium: unpacked library size per platform; list of third-party notices in the archive;
  whether pdfium-render exposes incremental saving.
- `rars`: whether it was written without UnRAR source; robustness on damaged files.
- `djvu-rs`: the clean-room claim and long-term maintenance (one author, eight months old).
- MOBI: series in EXTH; HUFF/CDIC support in the `mobi` crate; KF8 text layout.
- EPUB: `meta name="cover"` and `calibre:series` access through rbook; whether DRM-protected
  covers are encrypted.
- Slint `StyledText` in 1.19.1: bold, right-to-left text.
- DOCX thumbnail part name; ODT thumbnail size.
- All binary sizes are estimates; nothing was built.
