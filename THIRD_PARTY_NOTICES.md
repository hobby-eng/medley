# Third-party notices

The locked dependency graph is in `Cargo.lock`. The direct runtime dependencies are listed below. See each upstream package for its complete license and attribution terms.

| Component                                                                 | Version                   | Use and license                                                                                                                                                                                                                                                                                                                              |
| ------------------------------------------------------------------------- | ------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [StegoCode](https://github.com/hobby-eng/stegocode)                       | 0.1.0, workspace checkout | Shared desktop workspace, Slint components and worker protocol. MIT or Apache-2.0.                                                                                                                                                                                                                                                           |
| [Stego Core](https://github.com/hobby-eng/stego-core)                     | 0.1.0, workspace checkout | Baseline JPEG and protected record operations. MIT or Apache-2.0.                                                                                                                                                                                                                                                                            |
| [Secret Protection Core](https://crates.io/crates/secret-protection-core) | 0.4.1                     | Protected buffers, isolated worker and atomic output publication. MIT or Apache-2.0.                                                                                                                                                                                                                                                         |
| [Slint](https://crates.io/crates/slint)                                   | 1.19.1                    | Native window, keyboard events and software rendering. GPL-3.0-only, Slint Royalty-free 2.0 or Slint Software 3.0.                                                                                                                                                                                                                           |
| [getrandom](https://crates.io/crates/getrandom)                           | 0.4.4                     | Operating system randomness for new records. MIT or Apache-2.0.                                                                                                                                                                                                                                                                              |
| [ab_glyph](https://crates.io/crates/ab_glyph)                             | 0.2.32                    | Draws the letters of Add text and Add watermark; Slint already uses it through winit. Apache-2.0.                                                                                                                                                                                                                                            |
| [arboard](https://crates.io/crates/arboard)                               | 3.7.0                     | Copies the photo itself to the clipboard of Linux (X11), Windows and macOS; Slint already uses it for text. MIT or Apache-2.0.                                                                                                                                                                                                               |
| [libc](https://crates.io/crates/libc)                                     | 0.2.191                   | Unix process protection, process startup, the account id, file-open flags and the memory file a print job is handed in. MIT or Apache-2.0.                                                                                                                                                                                                   |
| [Fontique](https://crates.io/crates/fontique)                             | 0.12.0                    | Aligns fontconfig loading across the two Fontique releases used by Slint's Linux stack. MIT or Apache-2.0.                                                                                                                                                                                                                                   |
| [image](https://crates.io/crates/image)                                   | 0.25.10                   | Reads and writes JPEG, PNG, WebP, TIFF, GIF and BMP, and reads ICO and TGA; brings tiff 0.11.3 (MIT) and fax 0.2.7. MIT or Apache-2.0.                                                                                                                                                                                                       |
| [tiff](https://crates.io/crates/tiff)                                     | 0.11.3                    | Reads a TIFF's pages one by one; image brings it too. MIT.                                                                                                                                                                                                                                                                                   |
| [sha2](https://crates.io/crates/sha2)                                     | 0.11.3                    | SHA-256 for the exact-duplicate search. MIT or Apache-2.0.                                                                                                                                                                                                                                                                                   |
| [rten](https://crates.io/crates/rten)                                     | 0.28.0                    | Runs the face and text models and those that find a photo's subject on the computer, with rten-tensor 0.28.0; built with the `faces`, `ocr` and `subject` features. MIT or Apache-2.0.                                                                                                                                                       |
| [ureq](https://crates.io/crates/ureq)                                     | 3.5.0                     | Fetches the face, text, subject and translation models over HTTPS on a click, and map tiles once allowed, and sends Translate online's and the assistant's requests on a click, with rustls (Apache-2.0, ISC or MIT), ring (Apache-2.0 and ISC) and webpki-roots (CDLA-Permissive-2.0); built with the `network` feature. MIT or Apache-2.0. |
| [serde_json](https://crates.io/crates/serde_json)                         | 1.0.157                   | Writes Translate online's and the assistant's requests and reads the services' answers as JSON (`network`, `ai-chat`), and the MCP server's messages (`mcp`). MIT or Apache-2.0.                                                                                                                                                             |
| [symphonia](https://crates.io/crates/symphonia)                           | 0.5.5                     | Decodes MP3, AAC, ALAC, FLAC, Vorbis, WAV and AIFF for Browse → Music, with its `symphonia-*` crates of the same version, all MPL-2.0, used unmodified (source: https://github.com/pdeljanov/Symphonia), and encoding_rs ((Apache-2.0 OR MIT) AND BSD-3-Clause) for tag text; built with the `music` feature.                                |
| [encoding_rs](https://crates.io/crates/encoding_rs)                       | 0.8.44                    | Reads FB2 books in the encoding their XML declaration names, for Browse → Books; (Apache-2.0 OR MIT) AND BSD-3-Clause, used unmodified (source: https://github.com/hsivonen/encoding_rs); built with the `books` feature.                                                                                                                    |
| [lofty](https://crates.io/crates/lofty)                                   | 0.26.0                    | Reads and writes the tags of music files; built with the `music` feature. MIT or Apache-2.0.                                                                                                                                                                                                                                                 |
| [lopdf](https://crates.io/crates/lopdf)                                   | 0.48.0                    | Lays a signature on a page of a PDF for Browse → Books, as an update added to the end of a new copy; built with the `books` feature, without its default features. MIT.                                                                                                                                                                      |
| [flate2](https://crates.io/crates/flate2)                                 | 1.1.11                    | Unpacks gzipped and zlib-compressed medical volumes (NIfTI, NRRD, MetaImage); built with the `medical` feature. MIT or Apache-2.0.                                                                                                                                                                                                           |
| [resvg](https://crates.io/crates/resvg)                                   | 0.49.0                    | Draws SVG drawings as pictures; already compiled in through Slint. MIT or Apache-2.0.                                                                                                                                                                                                                                                        |
| [regex](https://crates.io/crates/regex)                                   | 1.13.2                    | Finds and replaces parts of names by a regular expression in Rename photos. MIT or Apache-2.0.                                                                                                                                                                                                                                               |
| [zip](https://crates.io/crates/zip)                                       | 9.9.0                     | Reads CBZ comic archives, EPUB books and zipped FB2 books for Browse → Books, inflating with flate2 and zlib-rs; built with the `books` feature. MIT.                                                                                                                                                                                        |
| [fxtranslate](https://crates.io/crates/fxtranslate)                       | 0.5.1                     | Runs Firefox's translation models for Tools → Translate…, pure Rust with its `portable` feature and icu_segmenter for sentences; built with the `translate` feature. MPL-2.0, used unmodified; its source is at https://github.com/gregtatum/translations.                                                                                   |
| [unicode-segmentation](https://crates.io/crates/unicode-segmentation)     | 1.13.3                    | Text editing never splits combining characters. MIT or Apache-2.0.                                                                                                                                                                                                                                                                           |
| [wayland-client](https://crates.io/crates/wayland-client)                 | 0.31.15                   | Receives dropped files on Wayland. MIT.                                                                                                                                                                                                                                                                                                      |
| [wayland-protocols](https://crates.io/crates/wayland-protocols)           | 0.32.13                   | Wayland's pointer gestures, for a touchpad's pinch on Linux, which winit does not report; already used by winit, with the `client` and `unstable` features. MIT.                                                                                                                                                                             |
| [zbus](https://crates.io/crates/zbus)                                     | 5.19.0                    | Asks the desktop's print dialog (the XDG Print portal) on Linux; Slint already uses it. MIT.                                                                                                                                                                                                                                                 |

## Face models

Medley does not ship the face models. Tools → Face models… fetches them on a click from the
OpenCV Zoo (https://github.com/opencv/opencv_zoo) and checks their SHA-256 before keeping them:
YuNet `face_detection_yunet_2023mar.onnx` under the MIT licence, and SFace
`face_recognition_sface_2021dec.onnx` under the Apache License 2.0.

## Text models

Medley does not ship the text models. Tools → Recognize text… fetches them on a click from
PaddlePaddle's repositories on Hugging Face, at fixed commits, and checks their SHA-256 before
keeping them: `PP-OCRv6_small_det_onnx` and `PP-OCRv6_small_rec_onnx` (with its `inference.yml`
alphabet) and `eslav_PP-OCRv5_mobile_rec_onnx` (with its alphabet), all under the Apache License
2.0.

## Models that find a photo's subject

Medley does not ship these models. Remove background in the editor's Select tool fetches the one
chosen on a click from Hugging Face, at fixed commits, and checks its SHA-256 before keeping it:
Quick is U²-Net small (`BritishWerewolf/U-2-Netp`, from https://github.com/xuebinqin/U-2-Net) and
People is MODNet (`Xenova/modnet`, from https://github.com/ZHKKKe/MODNet), both under the Apache
License 2.0; Best is BiRefNet lite (`onnx-community/BiRefNet_lite-ONNX`, from
https://github.com/ZhengPeng7/BiRefNet), under the MIT licence.

## Translation models

Medley does not ship translation models. Tools → Translate… fetches a direction on a click from
the attachments of Firefox's Remote Settings (https://firefox-settings-attachments.cdn.mozilla.net)
at the versions written in Medley, and checks each file's SHA-256 before keeping it: Mozilla's
Firefox Translations models between English and German, French, Italian, Spanish, Russian and
Chinese, under the Mozilla Public License 2.0. That server serves Firefox and promises nothing to
others: the addresses may stop working until the project serves its own copies, which the same
hashes will check.

## Toolbar icons

The toolbar's icons in `ui/assets/icons` are from Lucide (https://lucide.dev), © Lucide Icons
and Contributors, under the ISC License, some derived from Feather, © Cole Bemis, under the MIT
License; both texts are in `ui/assets/icons/LICENSE`.

## Map tiles

Medley does not ship map data. Once allowed, Browse → Map shows tiles from OpenStreetMap's tile
server (https://tile.openstreetmap.org), under its tile usage policy, and keeps them a week in
`~/.cache/medley/map-tiles`, deleting them after. Map data © OpenStreetMap contributors,
available under the Open Database License (https://www.openstreetmap.org/copyright); the map
shows this line while tiles show.

## EFF large wordlist

EFF large wordlist by Joseph Bonneau and the Electronic Frontier Foundation.
Source: https://www.eff.org/files/2016/07/18/eff_large_wordlist.txt
Licensed under CC BY 4.0: https://creativecommons.org/licenses/by/4.0/.
The StegoCode library embeds it in the Medley executable. The 7,776-entry wordlist is unmodified; SHA-256
`addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e`.
