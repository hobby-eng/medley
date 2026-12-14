# Offline OCR for Medley

Research date: 2026-12-13. Every fact below was read from the linked page on 2026-12-13; the
source list in §9 repeats each link with that date. Scope: text recognition in photos, scans and
medical images, fully offline, shipped as an optional helper program that Medley downloads on
click. Languages: English, German, Simplified Chinese, Russian, French, Italian, Spanish. Medley is
Rust + Slint, MIT OR Apache-2.0, for Linux, Windows and macOS, and already plans rten 0.28.0.

Method: official repositories, model cards, crates.io API, docs.rs, vendor documentation. Nothing
was downloaded, installed or built. **gap** marks a fact that could not be confirmed. Speed and
accuracy figures are the vendors' own unless a line says otherwise; nobody has measured these
engines side by side on Medley's kind of images. File sizes are as GitHub, Hugging Face or the
release page show them (MB). Nothing here is legal advice.

## 1. Summary

| Engine                                             | Licence (code / models)                                                                                  | Printed text                                                                                                                   | Handwriting                                                           | Rotation and layout                                                                                                  | Word boxes                            | Laptop CPU speed                                     | All 7 languages?                                                                   | Models for the 7 languages                                       | Rust path                                                     |
| -------------------------------------------------- | -------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- | ------------------------------------- | ---------------------------------------------------- | ---------------------------------------------------------------------------------- | ---------------------------------------------------------------- | ------------------------------------------------------------- |
| PaddleOCR models (PP-OCRv6 + PP-OCRv5 East Slavic) | Apache-2.0 / Apache-2.0                                                                                  | v6 small: 93.3 % printed English, 90.5 % printed Chinese lines (Paddle's own test set)                                         | Partial: v6 small 57.6 % (Chinese) and 61.1 % (English) line accuracy | Page 0/90/180/270 and line 0/180 classifiers, unwarping, vertical text; layout and tables in separate, larger models | Line polygons; word boxes on request  | About 1.1 s per image (v6 small, i7-1360P, tract)    | Yes: v6 covers en, de, fr, it, es, zh; Russian needs the v5 `eslav` model          | About 39 MB (small) or 14 MB (tiny)                              | Pure Rust on tract (rten untested), or ort (C++)              |
| Tesseract 5.5.5                                    | Apache-2.0 / Apache-2.0 (Leptonica BSD-2)                                                                | Docs ask for 300 dpi and dark text on light background; uneven lighting needs preprocessing; no published per-language figures | No ("designed for printed text")                                      | OSD for 0/90/180/270, column layout, vertical Chinese model; tables weak (its docs)                                  | Words and characters, with confidence | About 2 s per page (tessdata_fast, i7-10750H, 5.0.1) | Yes                                                                                | 17 MB fast, 75 MB best, 145 MB legacy (+10 MB OSD)               | C++ library: system package, or built from source with CMake  |
| ocrs 0.14.0                                        | MIT OR Apache-2.0 / **CC BY-SA 4.0**                                                                     | Early preview, "more errors than commercial OCR"                                                                               | Not stated                                                            | Rotated word boxes, reading-order lines; no page classifier stated                                                   | Characters, words, lines              | gap                                                  | **No**: ASCII Latin only, no ä ö ü ß é ñ, no Cyrillic, no Chinese                  | 12 MB                                                            | Pure Rust on rten 0.28                                        |
| docTR 1.2.0 / OnnxTR 0.10.0                        | Apache-2.0 / Apache-2.0 (gap for every checkpoint)                                                       | No accuracy figures read (gap)                                                                                                 | Not mentioned                                                         | Rotated boxes; layout and table models                                                                               | Words (Page > Block > Line > Word)    | 0.3 to 0.6 s per page (OnnxTR, desktop i7-14700K)    | No official Chinese or Cyrillic checkpoint; official ones use the French alphabet  | gap                                                              | Python only; ONNX files could be run from Rust (untested)     |
| EasyOCR 1.7.2                                      | Apache-2.0 / not stated (gap)                                                                            | No accuracy figures read (gap)                                                                                                 | No (planned)                                                          | gap                                                                                                                  | Four-corner box per text item         | 1.8 s per page (desktop i7-14700K)                   | Yes                                                                                | About 107 MB zipped (CRAFT + Latin + Chinese), Cyrillic size gap | Python and PyTorch only; last release 2024-09-24              |
| Surya (2.5)                                        | Apache-2.0 / **modified OpenRAIL-M**: no use by firms over $5M revenue or funding, no competing products | 74.9 % pass rate on its own 91-language benchmark                                                                              | Not claimed                                                           | Layout, reading order, tables                                                                                        | Blocks, not words                     | 13 to 27 s per page (desktop i7-14700K, v0.17.1)     | Yes                                                                                | 689M-parameter model, 4.3 to 4.8 GB peak RAM                     | No                                                            |
| TrOCR                                              | MIT                                                                                                      | Single text lines, English                                                                                                     | English handwriting (IAM)                                             | None: needs a separate detector                                                                                      | No                                    | gap                                                  | No                                                                                 | 1.33 GB per model                                                | rten example exists                                           |
| PaddleOCR-VL 1.8                                   | Apache-2.0                                                                                               | Document parsing to Markdown or JSON                                                                                           | Earlier VL release mentions handwriting                               | Full layout                                                                                                          | gap                                   | GPU-oriented; CPU gap                                | gap (Russian not mentioned)                                                        | About 1.8 GB (GGUF)                                              | Not for a small plugin                                        |
| Windows.Media.Ocr                                  | Part of Windows                                                                                          | No published figures (gap)                                                                                                     | Not stated                                                            | Reports text angle; vertical lines                                                                                   | Lines and words with rectangles       | gap                                                  | Only languages whose OCR pack is installed                                         | Windows language packs                                           | `windows` crate; docs say package identity (MSIX) is required |
| Windows AI TextRecognizer                          | Part of Windows App SDK                                                                                  | "Faster and more accurate" than Windows.Media.Ocr                                                                              | Not stated                                                            | Polygons                                                                                                             | Words with polygons and confidence    | NPU only                                             | gap                                                                                | System                                                           | Copilot+ PCs only                                             |
| Apple Vision                                       | Part of macOS                                                                                            | No published figures (gap)                                                                                                     | Not stated                                                            | macOS 26 adds paragraphs, tables, lists                                                                              | Text observations with boxes          | gap                                                  | gap: list only at run time; Russian and Spanish not seen on Apple's Live Text page | System                                                           | `objc2-vision` (Objective-C API)                              |
| Linux desktops                                     | No system OCR service                                                                                    |                                                                                                                                |                                                                       |                                                                                                                      |                                       |                                                      |                                                                                    |                                                                  | KDE Spectacle 6.6 and GNOME extensions call Tesseract         |

## 2. Recommendation for Medley

**Best fit: PaddleOCR's PP-OCR models in a pure-Rust helper.** The helper is a separate program
that Medley downloads on click, together with these ONNX files from PaddlePaddle's own Hugging Face
repositories (all Apache-2.0):

| Part                                                                       | File                                                                             | Size                                   |
| -------------------------------------------------------------------------- | -------------------------------------------------------------------------------- | -------------------------------------- |
| Text detection                                                             | `PP-OCRv6_small_det_onnx/inference.onnx`                                         | 9.9 MB                                 |
| Recognition: English, German, French, Italian, Spanish, Simplified Chinese | `PP-OCRv6_small_rec_onnx/inference.onnx` (+ `inference.yml` with the dictionary) | 21.2 MB                                |
| Recognition: Russian                                                       | `eslav_PP-OCRv5_mobile_rec_onnx/inference.onnx`                                  | 7.9 MB                                 |
| Line upside-down check (optional)                                          | `PP-LCNet_x0_25_textline_ori`                                                    | 0.96 MB (Paddle format; ONNX size gap) |
| Page rotation check (optional)                                             | `PP-LCNet_x1_0_doc_ori`                                                          | 7 MB (Paddle format; ONNX size gap)    |

That is about 39 MB for all seven languages, or about 47 MB with both orientation models. A "small"
plugin tier could use the tiny models instead (1.8 + 4.5 + 7.9 = 14 MB), at a clear cost in
accuracy (tiny 73.5 % against small 81.3 % weighted line accuracy; printed English 88.4 % against
93.3 %).

Why this choice:

- It covers all seven languages with small, Apache-2.0 models and publishes Chinese results:
  PP-OCRv6 small scores 90.5 % on printed Chinese and 93.3 % on printed English lines in Paddle's
  tables; the East Slavic model scores 81.6 % on its own line-level test set. Tesseract also covers
  all seven with small Apache-2.0 models, but it is C++ and publishes no per-language accuracy.
- It runs without any C or C++ code. `pure-onnx-ocr` (Apache-2.0) already runs PP-OCRv5 and v6 on
  tract and reports 1.1 s per 896×528 image for v6 small on an i7-1360P laptop CPU; `rusto-rs`
  ships PP-OCRv5 models converted for rten. Whether rten 0.28 loads PP-OCRv6 small is not tested
  (**gap**): try it first, because Medley already plans rten. If an operator is missing, the helper
  can use tract instead; the base program stays unaffected because only the helper links it.
- It gives what a viewer needs: line polygons for every text region, and word boxes can be derived
  from the recogniser's CTC output (PaddleOCR's own `return_word_box` does this). Medley would draw
  selectable text over the image from those boxes.
- Detection, CTC decoding and box post-processing are small enough to write in Rust; `pure-onnx-ocr`
  and `oar-ocr` (both Apache-2.0) show how and could be reused with attribution.

Things the user has to choose: Russian needs a different recogniser from the other six languages,
so the helper either asks for the document language or runs both recognisers on each line and
keeps the more confident result (untested). Handwriting stays weak (§7.1).

**Searchable PDF:** write it in the helper with `pdf-writer` (MIT OR Apache-2.0): one page per
image, the image drawn full-page, and the recognised words placed over it as invisible text
(rendering mode 3). Use Tesseract's trick of a one-glyph "glyphless" CID font with a ToUnicode map,
so Chinese and Cyrillic copy and search correctly without embedding a CJK font (§6).

**Second option, later: Tesseract as another plugin** for multi-page scans, more languages (100+),
and ready-made hOCR, ALTO and PDF output. Its models are small (17 MB with tessdata_fast for the
seven languages) and Apache-2.0, but it is C++: on Linux the helper can load the system
`libtesseract` (KDE Spectacle does this); on Windows and macOS it has to be compiled with CMake
and a C++17 compiler (`tesseract-rs` or `kreuzberg-tesseract` automate that) and shipped with
Leptonica and image libraries.

**System OCR as a no-download fallback** is possible on Windows (Windows.Media.Ocr) and macOS
(Apple Vision), but results, languages and boxes differ per system, Windows documents a package
identity (MSIX) requirement, and Linux has nothing comparable. Treat it as optional.

**Not recommended now:**

- ocrs: same author and runtime as rten, smallest pure-Rust path, but it recognises only ASCII
  Latin letters (no German umlauts, French or Spanish accents, Cyrillic or Chinese), and its model
  weights are CC BY-SA 4.0. Worth watching: its issue #8 plans non-Latin models.
- Surya (weights barred for firms over $5M revenue or funding and for competing products), EasyOCR
  (no release since 2024, Python and PyTorch), docTR (no official Chinese or Cyrillic checkpoints),
  TrOCR (English single lines, 1.3 GB), PaddleOCR-VL (about 1.8 GB, GPU-oriented): none fits a small
  offline plugin for these seven languages.

**Medical images:** all engines read pixels, so DICOM and other medical formats have to be decoded
and windowed to an 8-bit image first. How well PP-OCR or Tesseract read burned-in annotations on dark
medical images was not found in any source (**gap**); test with sample studies before promising it.

## 3. Languages

| Engine                              | English                | German                                    | Simplified Chinese               | Russian                                             | French                                        | Italian    | Spanish                   |
| ----------------------------------- | ---------------------- | ----------------------------------------- | -------------------------------- | --------------------------------------------------- | --------------------------------------------- | ---------- | ------------------------- |
| PP-OCRv6 (small, medium)            | yes (`en`)             | yes (`de`)                                | yes (`ch`)                       | **no**                                              | yes (`fr`)                                    | yes (`it`) | yes (`es`)                |
| PP-OCRv6 tiny                       | yes                    | yes                                       | yes (6,904-character dictionary) | no                                                  | yes                                           | yes        | yes                       |
| PP-OCRv5                            | yes                    | `latin` model                             | yes                              | `eslav` (East Slavic + English) or `cyrillic` model | `latin`                                       | `latin`    | `latin`                   |
| Tesseract                           | `eng`                  | `deu` (`frk` for Fraktur)                 | `chi_sim`, `chi_sim_vert`        | `rus`                                               | `fra`                                         | `ita`      | `spa`                     |
| ocrs                                | yes (ASCII only)       | no umlauts or ß                           | no                               | no                                                  | no accents                                    | no accents | no ñ or accents           |
| docTR official checkpoints          | yes                    | partly (French alphabet has ü, not ä ö ß) | no                               | no (vocab exists, no official checkpoint)           | yes                                           | partly     | partly (no ñ, á, í, ó, ú) |
| docTR community multilingual PARSeq | yes                    | yes                                       | no                               | no                                                  | yes                                           | yes        | yes                       |
| EasyOCR                             | `en`                   | `de`                                      | `ch_sim`                         | `ru`                                                | `fr`                                          | `it`       | `es`                      |
| Windows.Media.Ocr                   | per installed OCR pack | per pack                                  | per pack                         | per pack                                            | per pack                                      | per pack   | per pack                  |
| Apple Vision                        | yes                    | yes                                       | yes                              | gap                                                 | yes (France variant not seen on Apple's page) | yes        | gap                       |

Notes:

- Chinese: PaddleOCR's v5 and v6 models cover simplified and traditional Chinese, vertical text,
  pinyin and rare characters, and Paddle reports printed and handwritten Chinese separately. Tesseract has `chi_sim` and a
  separate `chi_sim_vert` for vertical text; no per-language accuracy figures were found for it.
- Cyrillic: PaddleOCR v6 does not list Russian (its `lang` table for v6 omits `ru`); Russian uses
  `eslav_PP-OCRv5_mobile_rec` (81.6 % line accuracy on Paddle's East Slavic set) or
  `cyrillic_PP-OCRv5_mobile_rec` (80.27 %). A third party, Metrika Labs, publishes a Cyrillic
  fine-tune of PP-OCRv6 medium and tiny as ONNX under Apache-2.0, trained on 27 million samples,
  with Russian handwriting; it gives no aggregate accuracy figure and is not an official release.
- EasyOCR: English combines with any language; languages of the same script combine.
- Windows: OCR is a per-language Feature on Demand (`Language.OCR~~~fr-FR~0.0.1.0`), which depends
  on that language's Basic component. The list of languages that have an OCR pack is in a
  Microsoft spreadsheet that was not read (**gap**); a 2016 Microsoft post counts 25 languages.
- Apple: Vision returns its languages at run time (`supportedRecognitionLanguages`). Apple's macOS
  feature page lists Live Text for Chinese (Simplified and Traditional), Cantonese, English (13
  regions), French (Belgium, Canada, Luxembourg, Switzerland), German, Italian and Portuguese
  (Brazil); Russian, Spanish and French (France) did not appear in the part of the page that was
  read (**gap**: test on a Mac).

## 4. Sizes and memory

### Model files

| Engine                   | English | German | Chinese | Russian | French | Italian | Spanish | Total for 7  | Extras                          |
| ------------------------ | ------- | ------ | ------- | ------- | ------ | ------- | ------- | ------------ | ------------------------------- |
| tessdata_fast            | 3.92    | 1.45   | 2.35    | 3.68    | 1.08   | 2.58    | 2.19    | **17.25 MB** | `osd` 10.1, `chi_sim_vert` 1.84 |
| tessdata_best            | 14.7    | 8.23   | 12.5    | 14.6    | 3.79   | 8.45    | 12.9    | **75.17 MB** | `osd` 10.1                      |
| tessdata (legacy + LSTM) | 22.4    | 14.7   | 42.3    | 19      | 13.6   | 15.2    | 17.4    | **144.6 MB** |                                 |

PP-OCR ONNX files (one detector serves every language):

| Model                       | Detection                    | Recognition             | Notes                      |
| --------------------------- | ---------------------------- | ----------------------- | -------------------------- |
| PP-OCRv6 tiny               | 1.78 MB                      | 4.46 MB                 | 49 languages (no Japanese) |
| PP-OCRv6 small              | 9.88 MB                      | 21.16 MB                | 50 languages               |
| PP-OCRv6 medium             | 62.03 MB                     | 76.55 MB                | 50 languages               |
| eslav PP-OCRv5 mobile       | (uses the v6 or v5 detector) | 7.89 MB                 | Russian                    |
| cyrillic PP-OCRv5 mobile    |                              | 8.05 MB                 | Cyrillic                   |
| PP-LCNet_x1_0_doc_ori       |                              | 7 MB (Paddle format)    | Page rotation              |
| PP-LCNet_x0_25_textline_ori |                              | 0.96 MB (Paddle format) | Line flipped 180°          |

Seven-language totals: tiny + eslav 14.1 MB, small + eslav 38.9 MB, medium + eslav 146.5 MB.

Other engines: ocrs 2.52 + 9.71 = 12.2 MB (Latin only). EasyOCR CRAFT detector 73.7 MB zipped,
`latin_g2` 13.6 MB, `zh_sim_g2` 19.3 MB, `english_g2` 13.4 MB; Cyrillic second-generation size
**gap** (first-generation `cyrillic.zip` is 191 MB). docTR checkpoint sizes **gap** (community
multilingual PARSeq 47.9 MB). TrOCR base printed 1.33 GB. PaddleOCR-VL 1.8 GGUF 935.8 MB + 881.8 MB
vision projector. Surya: 689M parameters.

### Runtimes and libraries

| Runtime                                                      | Size                                                                                                                             | C/C++?    |
| ------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------- | --------- |
| rten 0.28 / tract 0.23                                       | Compiled into the helper; size **gap**                                                                                           | No        |
| ONNX Runtime 1.31.0 (used by `ort`)                          | Release archives: Linux x64 10.9 MB, Windows x64 79 MB, macOS arm64 34.9 MB                                                      | C++       |
| Tesseract 5.5.0 (Debian trixie amd64)                        | `libtesseract5` installed 3.9 MB; `libleptonica6` 1.84.1 installed 2.9 MB; plus libarchive, libcurl, libgomp and image libraries | C++ and C |
| Statically built Tesseract + Leptonica for Windows and macOS | **gap**                                                                                                                          | C++ and C |

### RAM while recognising

Few primary figures exist; treat these as indications.

- PP-OCRv5 mobile on ONNX Runtime (`ocrblaze`, third party): 127 to 153 MiB peak on linux/arm64 with
  a tiled detector, 420 MiB on linux/amd64 with the whole page; RapidOCR in Python 541 MiB.
- PP-OCRv6 medium in a browser through tract (`pure-onnx-ocr`): about 1.2 GiB peak. Its batch mode
  uses 2.5 to 3.7 times the single-image peak.
- Tesseract: no native figure found (**gap**). Tesseract.js 5 (the WebAssembly port, not the C++
  library) reports 164 MB per worker in its web benchmark; Tesseract's own docs say the LSTM code is
  "much more memory intensive" than the old engine.
- Surya: 4.3 to 4.8 GB peak resident memory on an M4 Max.
- ocrs, docTR, EasyOCR, Windows, Apple: **gap**.

## 5. Rust integration

| Crate                 | Latest (date)                                | Licence                   | What it does                                                                                                                                                                                                           | C/C++ pulled in                                                                 | Linux / Windows / macOS without a system library                        |
| --------------------- | -------------------------------------------- | ------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| `rten`                | 0.28.0 (2026-11-08)                          | MIT OR Apache-2.0         | ONNX runtime, CPU only (AVX2, AVX-512, NEON, WASM SIMD), f32 and int8                                                                                                                                                  | None                                                                            | Yes                                                                     |
| `ocrs` / `ocrs-cli`   | 0.14.0 (2026-11-08)                          | MIT OR Apache-2.0         | OCR on rten 0.28; ONNX models by default since 0.13.1; C API since 0.13.0; MSRV 1.94                                                                                                                                   | None                                                                            | Yes                                                                     |
| `pure-onnx-ocr`       | 0.3.2 (2026-10-22), first release 2025-11-11 | Apache-2.0                | PP-OCRv5 and v6 detection and CTC recognition on tract 0.23.9; x86_64, aarch64, WASM; Rust 1.91                                                                                                                        | None                                                                            | Yes (young, one maintainer, README in Japanese)                         |
| `qppocr`              | 0.5.0 (first release 2026-09-27)             | MIT OR Apache-2.0         | PP-OCRv6 with hand-written kernels for the official ONNX files                                                                                                                                                         | None stated                                                                     | Not checked; 1,608 downloads                                            |
| `rusto-rs`            | 0.4.1 (2026-11-14)                           | MIT                       | RapidOCR-style pipeline; pure-Rust MNN-format runtime or rten; PP-OCRv4/v5/v6                                                                                                                                          | Only with the optional `mnn-cpp` feature                                        | Claimed                                                                 |
| `oar-ocr`             | 0.11.2 (2026-12-03)                          | Apache-2.0                | PP-OCRv4/v5/v6, orientation, unwarping, layout, tables, formulas; 422k downloads                                                                                                                                       | ONNX Runtime through `ort =2.0.0-rc.15`; downloads prebuilt binaries by default | Yes with downloaded ONNX Runtime binaries                               |
| `paddle-ocr-rs`       | 0.6.1 (2025-08-31)                           | Apache-2.0                | PP-OCRv4/v5 through ONNX Runtime                                                                                                                                                                                       | ONNX Runtime                                                                    | As `ort`                                                                |
| `alvio-ocr`           | 0.3.1 (2026-09-21)                           | MIT (per its README)      | PP-OCRv6 small, deskew, searchable PDF output                                                                                                                                                                          | ONNX Runtime                                                                    | As `ort`                                                                |
| `ort`                 | 2.0.0-rc.15 (2026-10-19); no stable 2.0      | MIT OR Apache-2.0         | Wrapper for ONNX Runtime 1.31; static by default, `load-dynamic` loads the library at run time                                                                                                                         | ONNX Runtime (C++)                                                              | Yes with its prebuilt binaries                                          |
| `tesseract-rs`        | 0.6.1 (2026-12-03)                           | MIT                       | Bindings written against Tesseract 5.5.5 and Leptonica 1.87.0; default feature builds both from source with CMake and downloads sources and traineddata at build time; `use-system-tesseract` uses pkg-config or vcpkg | Tesseract, Leptonica, optional OpenMP; needs a C++17 compiler and CMake         | Yes, by compiling them (Linux, macOS, Windows MSVC, FreeBSD, Android)   |
| `kreuzberg-tesseract` | 4.10.4 (2026-09-21)                          | MIT                       | Downloads and compiles Tesseract 5.5.1 and Leptonica during the build (5 to 10 minutes first time)                                                                                                                     | Same; needs CMake and a C++ compiler                                            | Claimed (MSVC and MinGW); docs.rs build of 4.10.4 failed                |
| `tesseract-sys`       | 0.6.3 (2025-06-14)                           | MIT                       | Raw bindings; Tesseract 4.1.0 or newer                                                                                                                                                                                 | System Tesseract and Leptonica; clang                                           | No: apt, dnf or vcpkg needed                                            |
| `tesseract`           | 0.15.2 (2025-04-19)                          | MIT                       | Higher-level bindings                                                                                                                                                                                                  | As `tesseract-sys`                                                              | No                                                                      |
| `leptess`             | 0.14.0 (2023-02-21)                          | MIT                       | Tesseract and Leptonica bindings; no release since 2023                                                                                                                                                                | System libraries, clang                                                         | No (vcpkg, Homebrew)                                                    |
| `windows`             | 0.101.0 (2026-11-30)                         | MIT OR Apache-2.0         | Includes `Windows::Media::Ocr::OcrEngine`                                                                                                                                                                              | None (calls the OS)                                                             | Windows only                                                            |
| `objc2-vision`        | 0.3.2 (2025-10-04)                           | Zlib OR Apache-2.0 OR MIT | Bindings to Apple's Vision framework (Objective-C API such as `VNRecognizeTextRequest`)                                                                                                                                | None (calls the OS)                                                             | macOS only; the newer Swift-only requests would need a Swift shim (gap) |
| `pdf-writer`          | 0.15.0 (2026-05-27)                          | MIT OR Apache-2.0         | Low-level PDF writer from the Typst project; has `TextRenderingMode::Invisible`                                                                                                                                        | None                                                                            | Yes                                                                     |
| `krilla`              | 0.8.2 (2026-06-04)                           | MIT OR Apache-2.0         | High-level PDF on top of `pdf-writer`; invisible-text support not stated (gap)                                                                                                                                         | None stated                                                                     | Yes                                                                     |

Other PaddleOCR crates exist (`ocr-rs` 2.4.1 on MNN, which is C++; `rapidocr-core` 0.3.1;
`paddleocr_rs_onnx` 0.2.8; `ppocr-rs` 0.7.3); their licences and maturity were not checked.

## 6. Searchable PDF

- **Tesseract** writes searchable PDF itself: the `pdf` config, or `TessPDFRendererCreate(outputbase,
  datadir, textonly)` in the C API. `textonly` gives a text-only layer for merging into an existing
  PDF. It also writes hOCR, ALTO, PAGE and TSV. 5.5.5 fixed the ToUnicode CMap in PDF output. The
  text layer uses `tessdata/pdf.ttf`, a font with a single glyph: every character is mapped to glyph
  0 through a CIDToGIDMap, and a ToUnicode map carries the real characters for search and copy. The
  FAQ notes that some readers (Preview.app is named) may show only spaces.
- **PaddleOCR** does not write searchable PDF in the pipeline that was read; PP-StructureV3 and
  PaddleOCR-VL export Markdown, JSON and DOCX. OCRmyPDF (MPL-2.0, Python) has a PaddleOCR plugin, an
  EasyOCR plugin and an Apple Vision plugin.
- **docTR / OnnxTR** export hOCR (`export_as_xml`), Markdown, HTML and JSON, not PDF.
- **ocrs, Windows, Apple Vision:** no PDF output from the OCR API.
- **`alvio-ocr`** (Rust, MIT) writes PDF with an invisible `3 Tr` text layer from PP-OCRv6 results.

What Medley's helper needs: for each page, draw the image to fill the page (JPEG can be embedded as
is), then for each word a text object in rendering mode 3 (invisible) positioned at the word's box,
scaled horizontally so its width matches the box. With Tesseract's glyphless-font method the font
needs no real glyphs, so Chinese and Cyrillic work without embedding a large font; a ToUnicode CMap
is required for copy and paste. `pdf-writer` covers all of this at a low level; `krilla` adds
fonts, images and PDF/A support but its handling of invisible text was not confirmed. Rotated words
need a text matrix with the word's angle; ocrs and PaddleOCR both return oriented boxes.

## 7. Engine details

### 7.1 PaddleOCR (PP-OCRv5, PP-OCRv6, ONNX exports, RapidOCR)

- Repository Apache-2.0; 94.3k stars. Releases: 3.7.0 on 2026-06-11 brought PP-OCRv6; 3.8.0 on
  2026-12-03 brought PaddleOCR-VL-1.8 and PP-DocLayoutV4. The Hugging Face model repositories of
  PaddlePaddle are tagged Apache-2.0, including the official `_onnx` repositories published
  2026-06-09 (v6) and 2026-05-26 (v5 multilingual and orientation models).
- PP-OCRv6 (paper arXiv:2606.13108, 2026-06-11): three tiers, tiny, small and medium (1.5M to 34.5M
  parameters). Small and medium cover 50 languages in one model (Chinese simplified and
  traditional, English, Japanese and 46 Latin-script languages); tiny covers 49, without Japanese.
- Accuracy, Paddle's in-house benchmark (line accuracy, %): medium 83.2 weighted, printed English
  94.1, printed Chinese 91.5, handwritten Chinese 62.1, handwritten English 67.8; small 81.3, 93.3,
  90.5, 57.6, 61.1; tiny 73.5, 88.4, 86.7, 40.1, 39.3; PP-OCRv5 server 78.1 and mobile 73.7 weighted.
  The paper claims medium beats several large vision-language models on this benchmark; that is the
  vendor's own test set.
- PP-OCRv5 (2025): `PP-OCRv5_server_rec` and `mobile_rec` cover Chinese, English, Japanese,
  handwriting, vertical text, pinyin and rare characters. Multilingual v5 recognisers: `latin`,
  `eslav`, `cyrillic`, `korean`, `th`, `el`, `arabic`, `devanagari`, `te`, `ta`, plus `en`.
- Speed: on an Intel Xeon 8350C, seconds per image including pre- and post-processing, ONNX Runtime
  tiny 0.22, small 0.61, medium 3.31; OpenVINO 0.20, 0.59, 1.40. On a laptop i7-1360P through tract
  (`pure-onnx-ocr`, 896×528 images, 16 threads): tiny 0.4 s, small 1.1 s, medium 4.1 s. The
  OnnxTR project measured the full PaddleOCR 3.7.0 Python pipeline with medium models at 8 to 10 s
  per page on a desktop i7-14700K.
- Orientation and layout: document orientation classifier (0°, 90°, 180°, 270°, 99.06 % top-1),
  text-line orientation (0° or 180°), UVDoc unwarping (30.3 MB); all three are on by default in the
  Python pipeline. Layout, tables and formulas need PP-StructureV3 or PaddleOCR-VL, which are far
  larger.
- Boxes: `rec_polys` and `rec_boxes` per text line; `return_word_box` (off by default) adds word
  boxes.
- ONNX: official ONNX files on Hugging Face; PaddleOCR itself can use `onnxruntime` as an inference
  engine. RapidOCR (Apache-2.0, Python) packages converted PaddleOCR models for ONNX Runtime,
  OpenVINO, MNN, PaddlePaddle, TensorRT and PyTorch; its README says the model files derive from
  PaddleOCR's Apache-2.0 weights.

### 7.2 Tesseract

- Apache-2.0 code; Leptonica BSD-2. tessdata, tessdata_fast and tessdata_best are Apache-2.0.
- Latest 5.5.5, released 26 November (year inferred as 2026: UB Mannheim's Windows build of 5.5.3 is
  dated 2026-07-24, and 5.5.4 came on 28 October). It fixes nine security advisories and many
  crashes and hangs on crafted images or model files, improves layout analysis, adds faster SIMD
  LSTM code for ARM64 and x86_64, and adds two options that are off by default: column-by-column
  recognition (`textord_auto_columns=1`) and bold, italic and underline estimation.
- Model sets: tessdata_fast is "best value for money" (8-bit integer, LSTM only, what Debian and
  Ubuntu package); tessdata_best is the most accurate and slowest (float, needed for retraining);
  tessdata adds the legacy engine.
- Quality: "designed for printed text", not handwriting. Works best at 300 dpi or more; wants dark
  text on a light background since 4.x; dark scan borders cause stray characters; "has a problem"
  with tables. Photos with uneven lighting need preprocessing.
- Layout: automatic page segmentation by default (`--psm 3`); `--psm 1` adds orientation and script
  detection (OSD), which needs `osd.traineddata`.
- Output: plain text, hOCR, PDF, text-only PDF, TSV, ALTO, PAGE; word and character boxes through
  the page iterator.
- Speed (tessdoc benchmark, English test image, Windows 10, laptop i7-10750H, average of 15 runs,
  units not stated): 5.0.1 with tessdata_fast 2.12, tessdata 2.91, tessdata_best 6.20; OpenMP build
  1.96 / 2.36 / 3.46. Tesseract 4 and later use up to four threads per page (`OMP_THREAD_LIMIT`).
  OnnxTR's benchmark measured Tesseract 5.5.0 through pytesseract at 0.38 to 0.44 s per page on a
  desktop i7-14700K.

### 7.3 ocrs and rten

- ocrs 0.14.0 (2026-11-08) moved to rten 0.28, fixing `ConvInteger` so quantised recognition models
  work; 0.13.0 made recognition 15 to 20 % faster with rten 0.26 and added a C API. The README still
  calls it an early preview and says to "expect more errors than commercial OCR engines".
- Alphabet: the default alphabet is digits, ASCII punctuation and A–Z, a–z only. Custom alphabets
  are possible (`OcrEngineParams::alphabet`), but no non-Latin model exists; issue #8 is open with no
  timeline.
- Models: detection 2.52 MB, recognition 9.71 MB (ONNX), trained on HierText and synthetic data;
  the model card and the ocrs-models licence say the weights inherit HierText's CC BY-SA 4.0. ocrs
  0.14 advises applications to host their own copy of the models.
- Boxes: word detection gives oriented rectangles; `TextLine`, `TextWord` and `TextChar` expose
  `bounding_rect()` and `rotated_rect()`; lines are grouped in reading order. No page orientation
  classifier, tables or handwriting is mentioned.
- rten 0.28.0: pure Rust, CPU only, ONNX models (the `.rten` format is being phased out), f32 and
  int8, partial f16. Its examples include TrOCR and Nougat.

### 7.4 docTR and OnnxTR

- docTR 1.2.0 (2026-11-24), Apache-2.0, PyTorch. Detection DBNet, LinkNet, FAST; recognition CRNN,
  SAR, MASTER, ViTSTR, PARSeq, VIPTR; layout LW-DETR; tables TableCenterNet and LynxTSR.
- The official recognition checkpoints use the `french` vocabulary (ASCII + French accents). docTR
  defines `german`, `russian`, `simplified_chinese` and a `multilingual` vocabulary (Latin and
  Cyrillic, explicitly without Chinese, Japanese and Korean), but these are training alphabets,
  not released models. A community multilingual PARSeq (12 Latin-script languages, Apache-2.0,
  47.9 MB) exists.
- Rotated pages: `assume_straight_pages=False` returns rotated boxes. Results are Page > Block >
  Line > Word.
- OnnxTR 0.10.0 (Apache-2.0) runs docTR models on ONNX Runtime: 0.60 / 0.27 s per page (FUNSD /
  CORD) on a desktop i7-14700K, 0.28 / 0.15 s with 8-bit models.

### 7.5 EasyOCR

- 1.7.2, released 2024-09-24, Apache-2.0; 80+ languages; CRAFT detector (optional DBNet that
  compiles C++/CUDA ops); CRNN recogniser. Handwriting is listed under "coming next". Output: a box
  with four corners, text and confidence per item. Licence of the trained weights is not stated on
  the model hub page (**gap**). 1.8 s per page on a desktop i7-14700K (OnnxTR benchmark).

### 7.6 Surya

- Code Apache-2.0 (the LICENSE file is Apache-2.0 now). Weights under a modified AI Pubs Open
  Rail-M licence: free for research, personal use and organisations under $5M revenue and under $5M
  funding, and not for products that compete with Datalab's; otherwise a commercial licence.
- 90+ languages, layout, reading order, tables (HTML), LaTeX; block-level boxes. About 689M
  parameters; 0.19 to 0.20 pages per second on an M4 Max; 13 to 27 s per page for v0.17.1 on a
  desktop CPU (OnnxTR benchmark). Unsuitable for a small offline plugin and the licence is not
  permissive.

### 7.7 TrOCR and other transformer OCR

- TrOCR (Microsoft, MIT): recognises one cropped text line; `trocr-base-handwritten` is tuned on
  the English IAM set; `trocr-base-printed` is 1.33 GB in float32. It needs a separate detector and
  covers English only.
- PaddleOCR-VL 1.8 (Apache-2.0, 0.9B): full document parsing into Markdown or JSON; documented
  for NVIDIA GPUs, vLLM and Transformers; about 1.8 GB as GGUF. Florence-2 (MIT) is already noted in
  `AI-PHOTO-MODELS.md`. These are candidates for a later "document understanding" plugin, not for
  basic OCR.

### 7.8 Windows

- Windows.Media.Ocr (Windows 10 and later): `OcrEngine.TryCreateFromLanguage` or
  `TryCreateFromUserProfileLanguages`, `RecognizeAsync(SoftwareBitmap)`. Results contain lines and
  words with positions, and `TextAngle` (the rotation of the text). It runs on the device without an
  Internet connection. `MaxImageDimension` exists but its value is not given on the page (**gap**).
- Microsoft's namespace page says the API is "only supported for desktop apps with package
  identity" (MSIX). Whether it works from an unpackaged helper was not tested (**gap**).
- Languages come from per-language OCR packs (Features on Demand), which users can add in Settings.
- Windows AI `TextRecognizer` (Windows App SDK): words, lines, polygons and confidence, "faster and
  more accurate" than Windows.Media.Ocr, but runs only on devices with an NPU.

### 7.9 macOS

- `VNRecognizeTextRequest` (macOS 10.15+, revision 3 current): fast or accurate level, language list
  in priority order, automatic language detection. Results are text observations with boxes.
- `RecognizeTextRequest` (Swift, macOS 15+) and `RecognizeDocumentsRequest` (macOS 26+), which
  groups words, lines and paragraphs and finds tables and lists.
- The supported languages come from the API at run time; Apple publishes no list for Vision
  (**gap**). The third-party `ocrmac` measured 207 ms (accurate) and 131 ms (fast) per call on an M3
  Max; the image is not stated.

### 7.10 Linux desktops

- No system OCR service exists. KDE Spectacle gained OCR in Plasma 6.6 through Tesseract (merge
  request 462); bug reports show it looks for the `libtesseract` shared library at run time, and
  the code is being moved into a shared library. GNOME has no built-in OCR; extensions call
  Tesseract.

## 8. Gaps

- Whether rten 0.28 runs PP-OCRv6 small and the East Slavic model (operators, speed, memory).
  `rusto-rs` shows PP-OCRv5 converted for rten; v6 is untested.
- Native Tesseract memory use; RAM for ocrs, docTR, EasyOCR, Windows and Apple OCR.
- ocrs speed; Windows and Apple speed and accuracy; binary size of rten, tract and a static
  Tesseract build.
- Independent accuracy comparisons on the same images; Paddle's figures are its own in-house sets,
  and no per-language Tesseract figures were found.
- ONNX sizes of the two PP-LCNet orientation models (Paddle-format sizes are given).
- The list of Windows languages that have an OCR pack; Windows `MaxImageDimension`; whether
  Windows.Media.Ocr works without package identity.
- Apple Vision's language list, especially Russian and Spanish, on current macOS.
- Licence of EasyOCR's and docTR's trained weights; size of EasyOCR's second-generation Cyrillic
  model.
- `krilla` support for invisible text; licences of the smaller PaddleOCR crates.
- Quality on medical images (burned-in DICOM annotations).
- Tesseract 5.5.5's release year is inferred from neighbouring releases.

## 9. Sources

All checked 2026-12-13.

| Topic                                       | Source                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| ------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| ocrs repository, README                     | <https://github.com/robertknight/ocrs>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| ocrs changelog                              | <https://raw.githubusercontent.com/robertknight/ocrs/main/CHANGELOG.md>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| ocrs default alphabet, params               | <https://raw.githubusercontent.com/robertknight/ocrs/main/ocrs/src/lib.rs>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| ocrs non-Latin issue                        | <https://github.com/robertknight/ocrs/issues/8>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ocrs API (TextItem, TextLine)               | <https://docs.rs/ocrs/0.14.0/ocrs/trait.TextItem.html>, <https://docs.rs/ocrs/0.14.0/ocrs/struct.TextLine.html>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ocrs models, licence                        | <https://github.com/robertknight/ocrs-models>, <https://raw.githubusercontent.com/robertknight/ocrs-models/main/LICENSE.md>, <https://huggingface.co/robertknight/ocrs>, <https://huggingface.co/api/models/robertknight/ocrs/tree/main>                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ocrs, ocrs-cli, rten on crates.io           | <https://crates.io/api/v1/crates/ocrs>, <https://crates.io/api/v1/crates/ocrs-cli>, <https://crates.io/api/v1/crates/rten>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| rten README, examples                       | <https://raw.githubusercontent.com/robertknight/rten/main/README.md>, <https://raw.githubusercontent.com/robertknight/rten/main/crates/rten-examples/README.md>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Tesseract releases, 5.5.5 notes             | <https://github.com/tesseract-ocr/tesseract/releases>, <https://github.com/tesseract-ocr/tesseract/releases/tag/5.5.5>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Tesseract README, C API, PDF renderer       | <https://raw.githubusercontent.com/tesseract-ocr/tesseract/main/README.md>, <https://raw.githubusercontent.com/tesseract-ocr/tesseract/main/include/tesseract/capi.h>, <https://raw.githubusercontent.com/tesseract-ocr/tesseract/main/src/api/pdfrenderer.cpp>, <https://github.com/tesseract-ocr/tesseract/tree/main/tessdata>                                                                                                                                                                                                                                                                                                                                                      |
| Tesseract docs                              | <https://tesseract-ocr.github.io/tessdoc/Data-Files.html>, <https://tesseract-ocr.github.io/tessdoc/Command-Line-Usage.html>, <https://tesseract-ocr.github.io/tessdoc/FAQ.html>, <https://tesseract-ocr.github.io/tessdoc/ImproveQuality.html>, <https://tesseract-ocr.github.io/tessdoc/Benchmarks.html>, <https://github.com/tesseract-ocr/tesseract/wiki/4.0-Accuracy-and-Performance/a0636923c8a0b180a3e01c5ad7e397a96e95e7a0>                                                                                                                                                                                                                                                   |
| Tesseract model repositories and file pages | <https://github.com/tesseract-ocr/tessdata>, <https://github.com/tesseract-ocr/tessdata_fast>, <https://github.com/tesseract-ocr/tessdata_best> (sizes from each `blob/main/<lang>.traineddata` page)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Tesseract Windows builds                    | <https://github.com/UB-Mannheim/tesseract/wiki>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Debian packages                             | <https://packages.debian.org/trixie/libtesseract5>, <https://packages.debian.org/trixie/libleptonica6>, <https://packages.debian.org/trixie/tesseract-ocr-chi-sim>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Tesseract crates                            | <https://crates.io/api/v1/crates/tesseract-rs>, <https://docs.rs/crate/tesseract-rs/latest>, <https://crates.io/api/v1/crates/tesseract-sys>, <https://docs.rs/crate/tesseract-sys/latest>, <https://crates.io/api/v1/crates/tesseract>, <https://crates.io/api/v1/crates/leptess>, <https://raw.githubusercontent.com/houqp/leptess/master/README.md>, <https://docs.rs/crate/kreuzberg-tesseract/latest>                                                                                                                                                                                                                                                                            |
| PaddleOCR repository, releases, docs        | <https://github.com/PaddlePaddle/PaddleOCR>, <https://github.com/PaddlePaddle/PaddleOCR/releases>, <https://www.paddleocr.ai/main/en/index.html>, <https://www.paddleocr.ai/main/en/version3.x/algorithm/PP-OCRv6/PP-OCRv6.html>, <https://www.paddleocr.ai/main/en/version3.x/pipeline_usage/OCR.html>                                                                                                                                                                                                                                                                                                                                                                               |
| PP-OCRv6 paper                              | <https://arxiv.org/abs/2606.13108>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| PaddlePaddle models on Hugging Face         | <https://huggingface.co/api/models?author=PaddlePaddle&search=PP-OCRv6>, <https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx>, <https://huggingface.co/PaddlePaddle/PP-OCRv6_medium_rec_onnx>, <https://huggingface.co/PaddlePaddle/eslav_PP-OCRv5_mobile_rec>, file trees under `https://huggingface.co/api/models/PaddlePaddle/<model>/tree/main` for the v6 tiny/small/medium det and rec, `eslav_PP-OCRv5_mobile_rec_onnx`, `cyrillic_PP-OCRv5_mobile_rec_onnx`; <https://huggingface.co/api/models?author=PaddlePaddle&search=_ori>                                                                                                                                     |
| Community Cyrillic PP-OCRv6                 | <https://huggingface.co/metrika-labs/PP-OCRv6_medium_rec_cyrillic_onnx>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| PaddleOCR-VL                                | <https://huggingface.co/PaddlePaddle/PaddleOCR-VL-1.8>, <https://huggingface.co/api/models/PaddlePaddle/PaddleOCR-VL-1.8-GGUF/tree/main>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| RapidOCR                                    | <https://github.com/RapidAI/RapidOCR>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| PaddleOCR Rust crates                       | <https://crates.io/api/v1/crates?q=paddleocr&per_page=30>, <https://docs.rs/crate/pure-onnx-ocr/latest>, <https://github.com/siska-tech/pure-onnx-ocr>, <https://crates.io/api/v1/crates/pure-onnx-ocr>, <https://docs.rs/crate/oar-ocr/latest>, <https://crates.io/api/v1/crates/oar-ocr>, <https://docs.rs/crate/paddle-ocr-rs/latest/source/README.md>, <https://crates.io/api/v1/crates/paddle-ocr-rs>, <https://docs.rs/crate/rusto-rs/latest>, <https://huggingface.co/byrizki/rusto-models>, <https://crates.io/api/v1/crates/qppocr>, <https://docs.rs/crate/ocrblaze/latest>, <https://docs.rs/crate/alvio-ocr/latest>                                                       |
| ort and ONNX Runtime                        | <https://crates.io/api/v1/crates/ort>, <https://raw.githubusercontent.com/pykeio/ort/main/docs/content/setup/linking.mdx>, <https://github.com/microsoft/onnxruntime/releases/expanded_assets/v1.31.0>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| docTR                                       | <https://github.com/mindee/doctr>, <https://github.com/mindee/doctr/releases>, <https://pypi.org/pypi/python-doctr/json>, <https://raw.githubusercontent.com/mindee/doctr/main/doctr/datasets/vocabs.py>, <https://raw.githubusercontent.com/mindee/doctr/main/doctr/models/recognition/parseq/pytorch.py>, <https://raw.githubusercontent.com/mindee/doctr/main/doctr/models/recognition/crnn/pytorch.py>, <https://huggingface.co/Felix92/doctr-torch-parseq-multilingual-v1>                                                                                                                                                                                                       |
| OnnxTR (and cross-engine CPU speeds)        | <https://github.com/felixdittrich92/OnnxTR>, <https://raw.githubusercontent.com/felixdittrich92/OnnxTR/main/README.md>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| EasyOCR                                     | <https://github.com/JaidedAI/EasyOCR>, <https://pypi.org/pypi/easyocr/json>, <https://www.jaided.ai/easyocr/>, <https://www.jaided.ai/easyocr/modelhub/>, <https://github.com/JaidedAI/EasyOCR/releases/expanded_assets/v1.3>, <https://github.com/JaidedAI/EasyOCR/releases/expanded_assets/pre-v1.1.6>                                                                                                                                                                                                                                                                                                                                                                              |
| Surya                                       | <https://github.com/datalab-to/surya>, <https://raw.githubusercontent.com/datalab-to/surya/master/LICENSE>, <https://raw.githubusercontent.com/datalab-to/surya/master/MODEL_LICENSE>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| TrOCR                                       | <https://huggingface.co/microsoft/trocr-base-handwritten>, <https://huggingface.co/api/models/microsoft/trocr-base-printed/tree/main>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Windows OCR                                 | <https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr>, <https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrengine>, <https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrresult>, <https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrengine.maximagedimension>, <https://learn.microsoft.com/windows-hardware/manufacture/desktop/features-on-demand-language-fod>, <https://blogs.windows.com/windowsdeveloper/2016/02/08/optical-character-recognition-ocr-for-windows-10/>, <https://learn.microsoft.com/en-us/samples/microsoft/windows-universal-samples/ocr/>, <https://learn.microsoft.com/en-us/windows/ai/apis/text-recognition> |
| Windows crate                               | <https://crates.io/api/v1/crates/windows>, <https://microsoft.github.io/windows-docs-rs/doc/windows/Media/Ocr/struct.OcrEngine.html>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Apple Vision                                | <https://developer.apple.com/tutorials/data/documentation/vision/vnrecognizetextrequest.json>, <https://developer.apple.com/tutorials/data/documentation/vision/recognizetextrequest.json>, <https://developer.apple.com/tutorials/data/documentation/vision/recognizedocumentsrequest.json>, <https://www.apple.com/macos/feature-availability/>, <https://github.com/straussmaximilian/ocrmac>, <https://crates.io/api/v1/crates/objc2-vision>                                                                                                                                                                                                                                      |
| Linux desktops                              | <https://blogs.kde.org/2025/11/15/this-week-in-plasma-ocr-in-spectacle-and-many-ui-improvements/>, <https://invent.kde.org/plasma/spectacle/-/merge_requests/462>, <https://bugs.kde.org/show_bug.cgi?id=516162> (through a search index), <https://extensions.gnome.org/extension/10254/native-screenshot-ui-ocr-extended/> (through a search index)                                                                                                                                                                                                                                                                                                                                 |
| PDF crates and OCRmyPDF                     | <https://docs.rs/pdf-writer/latest/pdf_writer/types/enum.TextRenderingMode.html>, <https://crates.io/api/v1/crates/pdf-writer>, <https://crates.io/api/v1/crates/krilla>, <https://docs.rs/krilla/latest/krilla/>, <https://github.com/ocrmypdf/OCRmyPDF>, <https://pypi.org/pypi/ocrmypdf/json>                                                                                                                                                                                                                                                                                                                                                                                      |
