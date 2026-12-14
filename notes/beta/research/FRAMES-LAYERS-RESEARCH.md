# Frames, layers and multipage files for Medley

Research date: 2026-12-13. Every fact below was checked on that day (see §9 for the link list
with the check date). Scope: which crates let Medley (Rust + Slint, MIT OR Apache-2.0, Linux,
Windows, macOS) show every frame, page, layer or size of a file that holds several images, edit
one of them and save it back into the same file. Medley already has `image` 0.25.10 (jpeg, png,
webp, tiff, gif, bmp) with `tiff` 0.11.3 in its lock file, and plans `zune-jpeg`, `jxl-oxide`,
`libheif-rs` (libheif itself is LGPL, so it runs in a separate helper), `dicom-rs` and
`zune-psd`.

Sources are primary: the crates.io API (versions, dates, licences, download counts), docs.rs,
the crates' own repositories and source files, and the format specifications. Nothing was
downloaded, installed or built; two PDFs (the CIPA MPF white paper and the TIFF 6.0
specification) were read through the fetch tool. **gap** marks a fact that could not be
confirmed. "Downloads" are crates.io totals. Nothing here is legal advice.

## 1. Summary table

Read = read every frame, page, layer or size, with its timing or placement. Write = write a
file with several of them. Edit one = replace one frame or page and save in the same format.

| Kind           | Format                                        | Read                                                                                                                                                                           | Write                                                                                                                                                                      | Licence                                                                                                                                                                  | Pure Rust                                                                                       | Maturity                                                             | Edit one and save                                                                                                                                                                  |
| -------------- | --------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Frames         | GIF                                           | `gif` 0.14.2: raw frames with delay (10 ms units), disposal, offset, local palette, transparent index, loop count; `image` gives composited full-canvas frames                 | `gif` 0.14.2: frames, loop count, already-compressed LZW frames                                                                                                            | MIT OR Apache-2.0                                                                                                                                                        | yes                                                                                             | mature: 207 M downloads, release 2026-04-09                          | yes; untouched frames can be copied without decoding; the edited frame is reduced to at most 256 colours                                                                           |
| Frames         | APNG                                          | `png` 0.18.1: raw sub-frames with fcTL (offset, size, delay fraction, dispose, blend); `image` gives composited frames                                                         | `png` 0.18.1: acTL/fcTL/fdAT, per-frame delay, offset, dispose, blend                                                                                                      | MIT OR Apache-2.0                                                                                                                                                        | yes                                                                                             | mature: 371 M                                                        | yes, without loss: re-encode every frame with `png`                                                                                                                                |
| Frames         | Animated WebP                                 | `image-webp` 0.2.5: composited canvas per frame, duration in ms, loop count; no access to raw frames                                                                           | none in `image-webp` (single images only); `webp-animation` 0.10.0 wraps C libwebp                                                                                         | `image-webp` MIT OR Apache-2.0; `webp-animation` MIT OR Apache-2.0 over libwebp BSD-3-Clause                                                                             | read yes, animated write no                                                                     | `image-webp` 136 M; `webp-animation` 231 k                           | yes with an own RIFF writer (copy untouched ANMF chunks, encode one new frame); otherwise a full re-encode                                                                         |
| Frames         | AVIF sequence                                 | libheif 1.20+ tracks through `libheif-rs` 3.0.0 (`Track::decode_next_image`); libavif through `libavif` 0.15.0 (frame-by-frame decode not in its high-level API, **gap**)      | `libavif` 0.15.0 `Encoder::add_image(image, duration, flags)`; libheif `heif_track_encode_sequence_image` only through raw `libheif-sys`                                   | libavif BSD-2-Clause; libheif LGPL-3.0; `zenavif` AGPL (excluded)                                                                                                        | no (C libraries); `heifer` 1.3.0 says pure Rust but is two months old and cannot encode AV1 yet | libheif sequences since July 2025, many sequence fixes through 2026  | only by decoding and re-encoding every frame (lossy)                                                                                                                               |
| Frames         | HEIF/HEIC collections, bursts, sequences      | `libheif-rs` 3.0.0: every image item (`image_ids`), sequence tracks; entity groups (burst `brst`, stereo `ster`, bracketing, album) only through raw `libheif-sys`             | `libheif-rs`: several images (`encode_image` called repeatedly); sequences only through raw `libheif-sys`; libheif has no call that writes entity groups                   | `libheif-rs` MIT; libheif LGPL-3.0; HEVC encoders x265 GPL, kvazaar BSD                                                                                                  | no                                                                                              | `libheif-rs` 3.0.0 on 2026-08-18, libheif 1.23.7                     | only by re-encoding every image (lossy); no way found to copy untouched items as they are (**gap**)                                                                                |
| Frames, layers | JPEG XL                                       | `jxl-oxide` 0.12.6: keyframes with duration in ticks, frame names, crops; zero-duration layers are blended into the next keyframe, no call renders one layer alone (**gap**)   | libjxl 0.13 through `jxl-sys` 0.1.13 (raw FFI): animation, per-frame duration, named layers with crop and blend                                                            | `jxl-oxide` MIT OR Apache-2.0; libjxl BSD-3-Clause with a patent grant; `jxl-sys` MIT OR Apache-2.0; `jpegxl-rs`/`jpegxl-sys` GPL-3.0+ and `jxl-encoder` AGPL (excluded) | read yes, write no                                                                              | `jxl-oxide` 3.9 M; `jxl-sys` 271 k                                   | only by re-encoding every frame (lossless mode exists)                                                                                                                             |
| Frames         | DICOM multi-frame                             | `dicom-pixeldata` 0.10.1: `decode_pixel_data_frame(n)`, `to_dynamic_image(n)`; timing from Frame Time, Frame Time Vector, Cine Rate                                            | `dicom-object` writes files; `PixelDataWriter::encode_frame` makes one fragment per frame; encoders: JPEG baseline, JPEG-LS (C++ CharLS), JPEG XL (`zune-jpegxl`), deflate | MIT OR Apache-2.0                                                                                                                                                        | yes for native, JPEG, RLE, deflate, JPEG XL; C or C++ for JPEG 2000 and JPEG-LS                 | active: 0.10.1 on 2026-10-27, 1.9 M                                  | yes: replace one fragment or byte range; the standard then asks for a new SOP Instance UID and DERIVED / lossy marks                                                               |
| Frames         | MPO (stereo pairs, CIPA multi-picture format) | no established crate; `rff-format-jpeg` 0.9.9 splits and joins MPF files (container only); own parser is small                                                                 | `rff-format-jpeg` (`mpf::write`) or own code                                                                                                                               | `rff-format-jpeg` Apache-2.0                                                                                                                                             | yes                                                                                             | `rff-format-jpeg` is four months old, one publisher, 2.5 k downloads | yes: re-encode only the edited JPEG, copy the other JPEG streams byte for byte, rewrite the MP index                                                                               |
| Layers         | OpenRaster (.ora)                             | no usable crate (`openraster` 0.0.1 has 14 downloads; `image-extras` reads only `mergedimage.png`); own reader with `zip` + `roxmltree` + `png`                                | own writer with `zip` + `quick-xml` (or plain string building) + `png`                                                                                                     | `zip` MIT; `roxmltree` MIT OR Apache-2.0; `quick-xml` MIT                                                                                                                | yes                                                                                             | spec 0.0.6 is short                                                  | yes, without loss (layers are PNG)                                                                                                                                                 |
| Layers         | PSD                                           | `zune-psd` 0.5.1: composite only, 8 and 16 bit, grey/RGB/RGBA; `psd` 0.3.5: layers, groups, blend modes, in practice 8-bit only, no PSB; `ag-psd` 0.3.0: layers at 8/16/32 bit | `ag-psd` 0.3.0 only (young, mostly AI-written); `psd` and `zune-psd` cannot write                                                                                          | `zune-psd` MIT OR Apache-2.0 OR Zlib; `psd` MIT/Apache-2.0; `ag-psd` MIT                                                                                                 | yes                                                                                             | `psd` last release 2024-01-04; `ag-psd` first release 2026-06-28     | not now; export layers instead                                                                                                                                                     |
| Sizes          | ICO/CUR                                       | `ico` 0.6.0: every entry, BMP and PNG, raw bytes; `image` decodes only the "best" entry                                                                                        | `ico` 0.6.0; `image` `IcoEncoder::encode_images`                                                                                                                           | `ico` MIT; `image` MIT OR Apache-2.0                                                                                                                                     | yes                                                                                             | `ico` 53 M                                                           | yes                                                                                                                                                                                |
| Sizes          | ICNS                                          | `icns` 0.5.0: every element as raw bytes; JPEG 2000 elements not decoded                                                                                                       | `icns` 0.5.0 (always writes PNG elements)                                                                                                                                  | MIT                                                                                                                                                                      | yes                                                                                             | 0.9 M                                                                | yes; untouched elements stay raw                                                                                                                                                   |
| Pages          | Multipage TIFF                                | `tiff` 0.11.3: every IFD; decodes None, LZW, Deflate, PackBits, JPEG (type 7), CCITT G4, ZSTD, WebP (optional); not G3, not old JPEG (6), not Huffman (2)                      | `tiff` 0.11.3: several pages, strips only, None/LZW/Deflate/PackBits only, no 1-bit, no palette, no tiles                                                                  | MIT                                                                                                                                                                      | yes                                                                                             | mature: 181 M                                                        | yes if untouched pages are copied raw (strips plus tags) or the new page is appended and linked in; a plain decode and re-encode loses compression, 1-bit, palette, tiles and tags |

## 2. Recommendation

1. **One model for every multi-image file.** An entry list (frame, page, layer, size or view),
   each with a label, a duration if any, a placement (offset, blend, disposal) and two
   accessors: "render this entry as RGBA" for the strip and the viewer, and "give me its raw
   stored bytes" for saving without re-encoding. The strip, the "play" button and the per-entry
   edit commands then work the same way for GIF, TIFF pages, ICO sizes or PSD layers.
2. **Viewing first, all pure Rust and permissive:** GIF (`gif`), APNG (`png`), animated WebP
   (`image-webp`), TIFF pages (`tiff`, already in the lock file), ICO (`ico`), ICNS (`icns`),
   PSD composite (`zune-psd`) plus a read-only layer list from `psd` behind `catch_unwind`
   (§4.2), OpenRaster (own reader, §4.1), MPO (own parser of the MP index plus `zune-jpeg`),
   DICOM frames (`dicom-pixeldata`), JPEG XL animation (`jxl-oxide` keyframes). HEIF/HEIC and
   AVIF collections, bursts and sequences go to the libheif helper (`libheif-rs` 3.0.0 for
   items and tracks, raw `libheif-sys` for entity groups); one C stack then covers both
   formats instead of adding libavif.
3. **Editing one entry and saving, in this order of safety:**
   - Without any loss to the other entries: TIFF (append the new page and relink, §5.4), GIF
     (copy the LZW data of untouched frames), APNG (PNG is lossless, so re-encoding all frames
     costs only time), MPO (copy the untouched JPEG streams), ICO and ICNS (keep the raw entries),
     OpenRaster (keep the untouched layer PNGs), animated WebP with an own RIFF writer (copy the
     untouched ANMF chunks), DICOM (replace one fragment, but see §3.7 for the rules that apply).
   - Only with a full re-encode, so offer "Save as copy" and say that quality can drop: HEIF,
     HEIC and AVIF sequences and collections, JPEG XL animations (libjxl through `jxl-sys`),
     animated WebP through `webp-animation`.
   - Not yet: writing PSD layers (only `ag-psd`, two releases old and mostly AI-written).
4. **Licences:** keep out `jpegxl-rs`/`jpegxl-sys` and `imagequant` (GPL-3.0-or-later),
   `zenavif` and `jxl-encoder` (AGPL-3.0-only or a paid licence). libheif stays LGPL in its
   helper; a HEVC encoder (x265, GPL) only if the system has one. For better GIF colours than
   the built-in NeuQuant, `quantette` 0.6.0 is MIT OR Apache-2.0.
5. **Small own code that pays off:** an MPF (MPO) parser and writer, an OpenRaster reader and
   writer, a WebP RIFF chunk copier and a TIFF "append page and relink" writer. Each is a
   few hundred lines on top of crates Medley already has or plans.

## 3. Frames, format by format

### 3.1 GIF

- [`gif` 0.14.2](https://crates.io/crates/gif) (2026-04-09, MIT OR Apache-2.0,
  image-rs/image-gif, 207 M downloads). [`Frame`](https://docs.rs/gif/0.14.2/gif/struct.Frame.html)
  has `delay` (units of 10 ms), `dispose`, `transparent` (palette index), `needs_user_input`,
  `top`, `left`, `width`, `height`, `interlaced`, `palette` (local table) and `buffer`.
  [`Decoder`](https://docs.rs/gif/0.14.2/gif/struct.Decoder.html) gives `read_next_frame`,
  `repeat()` (loop count), `global_palette`, `xmp_metadata` and `icc_profile` (0.14.0+).
- Writing: [`Encoder`](https://docs.rs/gif/0.14.2/gif/struct.Encoder.html) `new(w, width,
  height, global_palette)`, `set_repeat`, `write_frame`, `write_lzw_pre_encoded_frame`,
  `write_raw_extension` (for application extensions such as XMP).
- Copy without decoding: [`DecodeOptions::skip_frame_decoding`](https://docs.rs/gif/0.14.2/gif/struct.DecodeOptions.html)
  leaves each frame's buffer as LZW bytes; the [changelog](https://github.com/image-rs/image-gif/blob/master/Changes.md)
  for 0.13.0 says that together with `write_lzw_pre_encoded_frame` "this allows fast GIF
  rewriting".
- Colour reduction: `Frame::from_rgba_speed` (speed 1 to 30) reduces to 256 colours with
  NeuQuant; any non-zero alpha becomes opaque (GIF has one transparent index only).
- `image` 0.25.10: [`GifDecoder`](https://raw.githubusercontent.com/image-rs/image/v0.25.10/src/codecs/gif.rs)
  applies the disposal methods and returns full-canvas frames at offset 0,0 with the delay in
  ms; `GifEncoder` writes every frame at full size with disposal hard-coded to `Background`.
  Good for viewing; for saving, use `gif` directly so the original rectangles, disposal and
  palettes survive.
- Spec: [GIF89a](https://www.w3.org/Graphics/GIF/spec-gif89a.txt): disposal 0 to 3, delay in
  1/100 s, global and local colour tables of at most 256 entries. Looping is not in GIF89a; it
  is the NETSCAPE2.0 application extension that `repeat()`/`set_repeat` handle.
- Not kept on a rewrite: comment and plain-text extensions (the decoder exposes no comment
  text; inferred from the API, **gap**). XMP and ICC are read since 0.14.0 but must be written
  back by hand with `write_raw_extension` (**gap**: exact block layout not checked).

### 3.2 APNG (`png` crate)

- [`png` 0.18.1](https://crates.io/crates/png) (2026-02-14, MIT OR Apache-2.0, 371 M).
  [`Reader::next_frame`](https://docs.rs/png/0.18.1/png/struct.Reader.html) "decodes raw
  subframes that need to be mixed according to blend-op and dispose-op by the caller";
  `info().frame_control` gives [`FrameControl`](https://docs.rs/png/0.18.1/png/struct.FrameControl.html)
  (`sequence_number`, `width`, `height`, `x_offset`, `y_offset`, `delay_num`, `delay_den`,
  `dispose_op`, `blend_op`); `Info` also holds `animation_control`, `icc_profile`,
  `exif_metadata`, text chunks, `pixel_dims`.
- Writing: [`Encoder::set_animated(num_frames, num_plays)`](https://docs.rs/png/0.18.1/png/struct.Encoder.html)
  (0 plays = endless), `set_sep_def_img` (default image outside the animation),
  `set_frame_delay`, `set_dispose_op`, `set_blend_op`; per frame
  [`Writer`](https://docs.rs/png/0.18.1/png/struct.Writer.html) `set_frame_position`,
  `set_frame_dimension`, `set_frame_delay`, `set_dispose_op`, `set_blend_op`,
  `write_image_data`, and `write_chunk` for raw chunks. A delay denominator of 0 means 1/100 s.
- `image` 0.25.10: [`ApngDecoder`](https://raw.githubusercontent.com/image-rs/image/v0.25.10/src/codecs/png.rs)
  composites onto a full canvas and skips a default image that is not part of the animation;
  `PngEncoder` writes one image only (no APNG writer in `image`).
- Spec: APNG is part of [PNG Third Edition](https://www.w3.org/TR/png-3/), a W3C
  Recommendation of 2025-06-24. The default image belongs to the animation only if an fcTL
  precedes IDAT; fcTL and fdAT share one gap-free sequence counter. All frames share the one
  IHDR (and PLTE), so an edited frame must use the file's colour type and bit depth, and an
  indexed APNG must map the edit onto its single palette or the whole file must become RGBA.

### 3.3 Animated WebP

- [`image-webp` 0.2.5](https://crates.io/crates/image-webp) (2026-12-02, MIT OR Apache-2.0,
  136 M). [`WebPDecoder`](https://docs.rs/image-webp/0.2.5/image_webp/struct.WebPDecoder.html):
  `is_animated`, `num_frames`, `loop_count`, `loop_duration`, `read_frame(buf)` (returns the
  duration in ms), `reset_animation`, `background_color_hint`, ICC/EXIF/XMP getters.
  The [source](https://raw.githubusercontent.com/image-rs/image-webp/main/src/decoder.rs)
  composites each ANMF frame onto a persistent canvas and copies the whole canvas into `buf`;
  frame offsets, blend and dispose flags and the raw ANMF bytes are private.
- [`WebPEncoder`](https://docs.rs/image-webp/0.2.5/image_webp/struct.WebPEncoder.html) writes
  one image with ICC/EXIF/XMP; the [changelog](https://github.com/image-rs/image-webp/blob/main/CHANGES.md)
  for 0.2.5 adds "initial support for lossy encoding"; nothing about animation.
- [`webp-animation` 0.10.0](https://github.com/blaind/webp-animation) (2026-04-04, MIT OR
  Apache-2.0, 231 k) wraps C libwebp through `libwebp-sys2` (BSD-3-Clause; the crate appears to
  carry about 65 k lines of C, so it builds libwebp itself: inferred from crates.io line counts).
  [`Encoder`](https://docs.rs/webp-animation/0.10.0/webp_animation/struct.Encoder.html):
  `add_frame(rgba, timestamp_ms)`, `add_frame_with_config` (per-frame lossy or lossless),
  `finalize(last_timestamp)`. libwebp's own licence: [BSD 3-clause](https://github.com/webmproject/libwebp/blob/main/COPYING).
  Which libwebp version it builds: **gap**.
- Spec: [RFC 9649](https://www.rfc-editor.org/rfc/rfc9649.html) (November 2024). ANIM holds
  background colour and loop count (0 = endless); each ANMF holds X/2, Y/2 (offsets are always
  even), width-1, height-1, a 24-bit duration in ms, a blend bit and a dispose bit, then an
  optional ALPH plus one VP8 or VP8L bitstream. EXIF and XMP may come after the frames.

### 3.4 AVIF image sequences

- Spec: [AV1 Image File Format v1.2.0](https://aomediacodec.github.io/av1-avif/) (2025-10-16):
  a sequence is an AV1 track with handler `pict`, brand `avis`; a sequence file still has at
  least one image item; brand `avio` means intra-only.
- libavif (C, [BSD licence, two clauses](https://github.com/AOMediaCodec/libavif)): the Rust
  crate [`libavif` 0.15.0](https://docs.rs/libavif/0.15.0/libavif/struct.Encoder.html)
  (2026-11-13, BSD-2-Clause, 110 k) writes sequences: `set_timescale`, then
  `add_image(image, duration_in_timescales, flags)` per frame, then `finish`. Default features
  build dav1d and rav1e through `libavif-sys` ^0.18. Its public items are only `decode`,
  `decode_rgb`, `encode_rgb8`, `is_avif` and the encoder: no frame iterator, so reading a
  sequence frame by frame would need raw `libavif-sys` (**gap**).
- libheif reads and writes sequences since [1.20.0](https://github.com/strukturag/libheif/releases/tag/v1.20.0)
  (July 2025; then intra-coded only); the 1.23.x releases of 2026 fix inter-frame draining,
  per-frame durations and edit lists, and the [README](https://github.com/strukturag/libheif)
  lists "HEIF image sequences and MP4 video" with AV1 codecs (dav1d, libaom, SVT-AV1, rav1e).
  The [sequence header](https://raw.githubusercontent.com/strukturag/libheif/master/libheif/api/libheif/heif_sequences.h)
  never names the `avis` brand, so AVIF-sequence reading through libheif is likely but not
  stated (**gap**).
- Excluded or too young: [`zenavif` 0.1.6](https://docs.rs/crate/zenavif/latest/source/README.md)
  (pure Rust, `decode_animation` with per-frame `duration_ms`, but AGPL-3.0-only or commercial,
  with an AI-generated-code notice); [`avif-rs` 26.10.3](https://crates.io/crates/avif-rs)
  (Apache-2.0, static libavif, 1.2 k downloads, single-image examples);
  [`heifer` 1.3.0](https://docs.rs/crate/heifer/latest/source/README.md) (MIT OR Apache-2.0,
  first release 2026-10-08, says pure-Rust HEVC and AV1 decoding with sequences and conformance
  results, AVIF encoding not yet available; its claims were not verified here).
  [`avif-parse` 2.1.0](https://docs.rs/avif-parse/2.1.0/avif_parse/) (MPL-2.0) documents no
  sequence support.

### 3.5 HEIF/HEIC image collections, bursts and sequences (libheif-rs)

- [`libheif-rs` 3.0.0](https://crates.io/crates/libheif-rs) (2026-08-18, MIT, 1.4 M); its
  [changelog](https://github.com/Cykooz/libheif-rs/blob/master/CHANGELOG.md) moves to
  libheif-sys 5.3.1+1.23.1 with feature `v1_23`; docs.rs shows libheif-sys 5.3.2+1.23.7.
  libheif is LGPL-3.0 (SPDX line in its headers; README "GNU Lesser General Public License").
- Collections: [`HeifContext`](https://docs.rs/libheif-rs/3.0.0/libheif_rs/struct.HeifContext.html)
  `image_ids` (2.7.0; `top_level_image_ids` deprecated), `image_handle(id)`,
  `primary_image_handle`; writing: `encode_image` (the first image becomes primary),
  `set_primary_image`, `add_exif_metadata`, `add_xmp_metadata`, `write_to_file`/`write_to_bytes`.
- Sequences: `has_sequence`, `sequence_timescale`, `sequence_duration`, `track_ids`, `track(id)`;
  [`Track`](https://docs.rs/libheif-rs/3.0.0/libheif_rs/struct.Track.html) `timescale`,
  `image_resolution`, `decode_next_image` (ends with `EndOfSequence`). No safe call writes a
  sequence. The C API does (`heif_context_add_visual_sequence_track`,
  `heif_track_encode_sequence_image`, `heif_image_set_duration`), and
  [`libheif-sys` exposes it](https://docs.rs/libheif-sys/latest/libheif_sys/fn.heif_track_encode_sequence_image.html)
  as unsafe FFI.
- Bursts and other groups: libheif's [entity-group header](https://raw.githubusercontent.com/strukturag/libheif/master/libheif/api/libheif/heif_entity_groups.h)
  has one read call, `heif_context_get_entity_groups`, and types `brst` (burst in time order),
  `ster` (stereo pair, left first), `pano`, `altr`, `pymd`, bracketing sets (`aebr`, `wbbr`,
  `fobr`, `afbr`, `dobr`), `albc` (album), `favc` (favourites), `slid` (slideshow), `tsyn`,
  `eqiv`, `prgr`, `stem`. No call writes groups. `libheif-rs` does not wrap it; `libheif-sys`
  [does](https://docs.rs/libheif-sys/latest/libheif_sys/fn.heif_context_get_entity_groups.html).
- Saving one edited item: every example in the libheif API decodes or encodes pixels; no call
  was found that copies an untouched coded item into a new file, so a save re-encodes every
  image (**gap**: not proven absent). HEVC encoding needs x265 (GPL) or kvazaar (BSD) per the
  README.

### 3.6 JPEG XL animation and layers

- [`jxl-oxide` 0.12.6](https://docs.rs/jxl-oxide/0.12.6/jxl_oxide/struct.JxlImage.html)
  (2026-05-29, MIT OR Apache-2.0, pure-Rust decoder, "spec-conforming" per its
  [README](https://github.com/tirr-c/jxl-oxide)): `num_loaded_keyframes`,
  `render_frame(keyframe)`, `frame_header(keyframe)`, `frame(idx)` (also frames that are not
  shown), `reconstruct_jpeg`. [`FrameHeader`](https://docs.rs/jxl-oxide/0.12.6/jxl_oxide/struct.FrameHeader.html)
  has `duration` (ticks), `timecode`, `name`, `is_last`, `blending_info`, `x0`, `y0`, `width`,
  `height`. The docs say a "zero duration frame that is not the last frame of image is blended
  with following frames and displayed together": layers are shown merged. No method renders
  a single layer (**gap**). The tick length comes from the image header's animation data; the
  exact field path was not checked (**gap**).
- [`jxl` 0.8.0](https://crates.io/crates/jxl) (2026-10-19, BSD-3-Clause, libjxl team's Rust
  decoder): decoder only; its features were not checked.
- Writers: libjxl ([BSD-3-Clause with an IP grant](https://github.com/libjxl/libjxl)) through
  [`jxl-sys` 0.1.13+libjxl-0.13.0](https://crates.io/crates/jxl-sys) (2026-12-01, MIT OR
  Apache-2.0). The binding exposes `JxlFrameHeader` with `duration` in ticks, `layer_info`
  (crop, blend info, save-as-reference) and `JxlEncoderSetFrameName`; libjxl's decoder can
  return layers without blending when coalescing is turned off (libjxl `decode.h` and
  changelog, seen only through a search summary; the exact function name is a **gap**). Excluded: [`jpegxl-rs` 0.17.0 and `jpegxl-sys` 0.14.0](https://crates.io/crates/jpegxl-rs)
  (GPL-3.0-or-later), [`jxl-encoder` 0.3.4](https://crates.io/crates/jxl-encoder) (pure Rust,
  animation, but AGPL-3.0-only or commercial). [`zune-jpegxl` 0.5.3](https://docs.rs/zune-jpegxl/0.5.3/zune_jpegxl/)
  (MIT OR Apache-2.0 OR Zlib) is a lossless single-image proof-of-concept encoder (up to 16
  bits, no palette, no frames).

### 3.7 DICOM multi-frame

- [`dicom-pixeldata` 0.10.1](https://docs.rs/dicom-pixeldata/0.10.1/dicom_pixeldata/)
  (2026-10-27, MIT OR Apache-2.0): [`PixelDecoder`](https://docs.rs/dicom-pixeldata/0.10.1/dicom_pixeldata/trait.PixelDecoder.html)
  `decode_pixel_data`, `decode_pixel_data_frame(n)` (the default "decodes the full pixel data
  and then provides a crop", so per-frame decoding is not cheaper unless the codec overrides
  it), `decode_overlays`; results convert with `to_dynamic_image(frame)` or `to_ndarray`.
- Codecs ([registry 0.10.1](https://docs.rs/dicom-transfer-syntax-registry/latest/dicom_transfer_syntax_registry/)):
  pure Rust by default (`native` = JPEG through `jpeg-decoder`/`jpeg-encoder`, RLE, deflate);
  JPEG-LS through C++ CharLS; JPEG 2000 and HTJ2K through OpenJPEG (C) or a machine-translated
  Rust port; JPEG XL through `jxl-oxide` (decode) and `zune-jpegxl` (encode). Encoders exist
  only for deflate, JPEG baseline, JPEG-LS and JPEG XL; JPEG extended and lossless, JPEG 2000
  and RLE are decode-only. No video transfer syntaxes.
- Writing: [`PixelDataWriter::encode_frame`](https://docs.rs/dicom-encoding/latest/dicom_encoding/adapters/trait.PixelDataWriter.html)
  encodes one frame into "a single pixel data fragment in its entirety";
  [`PixelFragmentSequence`](https://docs.rs/dicom-core/latest/dicom_core/value/struct.PixelFragmentSequence.html)
  lets code replace a fragment and fix the offset table (not validated, so the caller keeps them
  consistent); [`Transcode`](https://docs.rs/dicom-pixeldata/0.10.1/dicom_pixeldata/trait.Transcode.html)
  converts a whole object to another transfer syntax. The transfer syntax is per object, so a
  JPEG 2000 or RLE file cannot get one re-encoded frame in its own syntax: the whole object has
  to be transcoded.
- Timing ([PS3.3 2026e C.7.6.5](https://dicom.nema.org/medical/dicom/current/output/chtml/part03/sect_C.7.6.5.html)):
  Frame Time (0018,1063) ms, Frame Time Vector (0018,1065) ms per frame, Recommended Display
  Frame Rate (0008,2144) and Cine Rate (0018,0040) in frames per second, Preferred Playback
  Sequencing (looping or sweeping), Start/Stop Trim. Count and order
  ([C.7.6.6](https://dicom.nema.org/medical/dicom/current/output/chtml/part03/sect_C.7.6.6.html)):
  Number of Frames (0028,0008), Frame Increment Pointer (0028,0009), Stereo Pairs Present
  (0022,0028: odd frames left, even frames right).
- Rules for an edited image ([C.7.6](https://dicom.nema.org/medical/dicom/current/output/chtml/part03/sect_C.7.6.html),
  via search): a lossy-compressed version gets Lossy Image Compression (0028,2110) "01" (never
  reset to "00"), Image Type value 1 DERIVED and a new SOP Instance UID. Medley should save an
  edited DICOM only as a new instance.

### 3.8 MPO (JPEG with the CIPA multi-picture format)

- Standard: the newest is "CIPA DC-007-Translation-2026" (2026-08-19) per
  [CIPA's list](https://www.cipa.jp/e/std/std-sec.html); its download page asks to accept a
  disclaimer, which was not done, so the full text was not read (**gap**). The
  [2009 white paper](https://www.cipa.jp/std/documents/e/DC-X007-KEY_E.pdf) says each
  individual image is a complete JPEG (SOI to EOI); the first one carries an APP2 segment with
  the MP Index IFD; the spec puts no limit on data between one EOI and the next SOI; a Baseline
  MP file is a primary image plus a display-sized copy, an Extended MP file holds multi-view
  images (panorama, disparity = stereo, multi-angle).
- Tags ([ExifTool MPF table](https://exiftool.org/TagNames/MPF.html)): MPFVersion 0xB000,
  NumberOfImages 0xB001, MPImageList 0xB002 (16-byte entries: flags, format, type, length,
  start, two dependent-image numbers), plus the MP Attribute IFD (MPIndividualNum,
  BaseViewpointNum, ConvergenceAngle, BaselineLength, axis distances, angles). Types include
  0x20002 Multi-frame Disparity (stereo), 0x30000 Baseline MP Primary Image and 0x50000 Gain
  Map Image: Ultra HDR photos use the same container, so Medley must not show a gain map as a
  second stereo view. ExifTool cannot write MPF.
- Offsets: [Pillow's MPO plugin](https://raw.githubusercontent.com/python-pillow/Pillow/main/src/PIL/MpoImagePlugin.py)
  (a reference reader and writer) takes each offset relative to the MP header, which starts 8
  bytes after the APP2 marker (marker, length, `MPF\0`), and the first image's offset is 0.
  When saving it writes every frame as a JPEG and then fills a reserved APP2 index.
- Crate: [`rff-format-jpeg` 0.9.9](https://docs.rs/rff-format-jpeg/latest/rff_format_jpeg/)
  (Apache-2.0, first release 2026-08-01, 37 versions, one publisher, part of a "Remade FFmpeg"
  project): an `mpf` module that parses and writes the index (`no_std`-friendly), demuxes one
  stream per image with an `mpf_type`, and muxes with `mpf::write`; no pixel decoding.
- Recommendation: own parser and writer (the index is a small TIFF-style IFD), JPEG decoding
  with the planned `zune-jpeg`, and only the edited image re-encoded. `image` alone sees just
  the first JPEG.

## 4. Layers

### 4.1 OpenRaster (.ora)

- Spec 0.0.6 ([file layout](https://www.openraster.org/baseline/file-layout-spec.html),
  [layer stack](https://www.openraster.org/baseline/layer-stack-spec.html)): a ZIP; `mimetype`
  first and STORED, content `image/openraster`; `stack.xml`; layer files in `data/`;
  `Thumbnails/thumbnail.png` (8-bit, at most 256x256); `mergedimage.png` (required since 0.0.2,
  8 or 16 bit); only DEFLATED or STORED entries; UTF-8 names. `image` has `w`, `h`, `version`,
  optional `xres`/`yres`; `stack` (nested, `name`, `opacity`, `visibility`, `composite-op`,
  `isolation`); `layer` (`src`, `name`, `x`, `y`, `opacity`, `visibility`, `composite-op`).
  The first child is the top layer. 20 composite ops: 15 blend modes from `svg:src-over` to
  `svg:saturation`, plus `svg:plus`, `svg:dst-in`, `svg:dst-out`, `svg:src-atop`, `svg:dst-atop`.
- Crates: [`openraster` 0.0.1](https://crates.io/api/v1/crates?q=openraster) (14 downloads);
  [`image-extras` 0.1.1](https://raw.githubusercontent.com/image-rs/image-extras/main/src/ora.rs)
  (MIT OR Apache-2.0, image-rs) reads only `mergedimage.png` and "does not expose the details of
  layers".
- Own code: [`zip` 9.9.0](https://crates.io/crates/zip) (MIT, zip-rs/zip2, 393 M; several
  releases a week in November 2026, so pin it), [`roxmltree` 0.21.3](https://crates.io/crates/roxmltree)
  (MIT OR Apache-2.0) to read `stack.xml`, [`quick-xml` 0.42.0](https://crates.io/crates/quick-xml)
  (MIT) or string building to write it, `png` for the layers. Show `mergedimage.png` at once,
  list layers in the strip, composite only when the user changes visibility or edits. Saving one
  edited layer: write its new PNG, a new `mergedimage.png` and thumbnail, and copy the other
  layer PNGs; whether `zip` can copy entries without recompressing was not checked (**gap**).

### 4.2 PSD

- [Adobe's specification](https://www.adobe.com/devnet-apps/photoshop/fileformatashtml/)
  (November 2019): five sections; the last, Image Data, is the merged composite (raw, RLE
  PackBits, ZIP, ZIP with prediction); 28 blend keys (`pass`, `norm` ... `lum `); depths 1, 8,
  16, 32; PSB (`8BPB`, version 2) up to 300,000 px. Adobe help: the composite is saved only with
  "Maximize PSD and PSB File Compatibility" on
  ([file formats](https://helpx.adobe.com/photoshop/desktop/save-and-export/export-files-to-different-formats/image-file-formats-supported-in-photoshop.html)),
  so a composite-only reader can meet files without a usable composite.
- [`zune-psd` 0.5.1](https://docs.rs/zune-psd/latest/zune_psd/) (2026-01-24, MIT OR
  Apache-2.0 OR Zlib, 115 k): "doesn't check layers"; reads grey, RGB and RGBA at 8 and 16 bit;
  ignores duotone, multichannel and more. Composite only. Compression support not documented
  (**gap**).
- [`psd` 0.3.5](https://docs.rs/psd/0.3.5/psd/struct.Psd.html) (2024-01-04, MIT/Apache-2.0,
  281 k, 23 open issues): `layers`, `layer_by_name`, `groups`, `group_ids_in_order`,
  `flatten_layers_rgba(filter)`, `rgba()`. In its source, the [RGBA path](https://raw.githubusercontent.com/chinedufn/psd/master/src/psd_channel.rs)
  assumes one byte per sample (a 16-bit helper exists but is commented out; 32-bit is not
  handled), the [header code](https://raw.githubusercontent.com/chinedufn/psd/master/src/sections/file_header_section.rs)
  rejects PSB, and [`blend.rs`](https://docs.rs/crate/psd/latest/source/src/blend.rs)
  implements 16 modes while 12 (pass-through, dissolve, darker/lighter colour, vivid, linear and
  pin light, hard mix, hue, saturation, colour, luminosity) call `unimplemented!()`, which
  panics. The `flatten_layers_rgba` docs say blend modes are not yet considered; whether it
  reaches `blend.rs` was not traced (**gap**). Use it only for a layer list and per-layer
  pixels of 8-bit files, inside `catch_unwind`.
- [`rawpsd` 0.2.2](https://github.com/wareya/rawpsd-rs/) (CC0-1.0, 4 k downloads): layers,
  groups, masks; "only supports 8-bit RGB, CMYK, and Grayscale"; no PSB.
- [`ag-psd` 0.3.0](https://docs.rs/crate/ag-psd/latest/source/README.md) (MIT, first release
  2026-06-28, 21 k): reads and writes PSD/PSB with layers, groups, masks, blend modes and text
  layers; writes 8/16/32-bit RGB; rejects CMYK; does not composite. Its README calls it a
  "vibe-coded port" written mostly by an AI and not audited line by line.

### 4.3 ICO and ICNS (several sizes)

- `image` 0.25.10: [`IcoDecoder`](https://raw.githubusercontent.com/image-rs/image/v0.25.10/src/codecs/ico/decoder.rs)
  picks one entry (highest bit depth, then largest area) and has no way to list or choose
  others; [`IcoEncoder::encode_images`](https://docs.rs/image/0.25.10/image/codecs/ico/struct.IcoEncoder.html)
  writes 1 to 65535 frames.
- [`ico` 0.6.0](https://docs.rs/ico/0.6.0/ico/struct.IconDirEntry.html) (2026-10-10, MIT,
  53 M): `IconDir::read`/`write`, entries with `width`, `height`, `bits_per_pixel`, `is_png`,
  `data()` (raw stored bytes), `cursor_hotspot`, `decode`; new entries via `encode`,
  `encode_as_bmp`, `encode_as_png`. Keeping an untouched entry when writing a new `IconDir` was
  not checked against the API (**gap**, but entries carry their raw bytes).
- [`icns` 0.5.0](https://docs.rs/icns/0.5.0/icns/struct.IconFamily.html) (2026-09-14, MIT):
  `IconFamily::read`/`write`, public `elements: Vec<IconElement>` (raw type code plus bytes),
  `add_icon`, `add_icon_with_type`, `get_icon_with_type`, `available_icons`. It "always uses
  PNG format" when encoding; newer metadata and nested entries (`info`, `slct`, `sbtp`) are not
  supported. `image-extras`' [ICNS module](https://raw.githubusercontent.com/image-rs/image-extras/main/src/icns.rs)
  picks only the best entry and does not decode JPEG 2000 entries without a hook.

## 5. Multipage TIFF

### 5.1 What `tiff` 0.11.3 reads

- [`tiff` 0.11.3](https://crates.io/crates/tiff) (2026-02-10, MIT, image-rs, 181 M).
  [`Decoder`](https://docs.rs/tiff/0.11.3/tiff/decoder/struct.Decoder.html): `more_images`,
  `next_image`, `seek_to_image(n)`, `ifd_pointer`, `read_directory`, `image_ifd`, `tag_iter`,
  `find_tag`/`get_tag*`, strip and tile counts, chunk reading (`read_chunk_bytes` and similar
  return decoded data), and `inner()` for the raw stream. [`IfdDecoder`](https://docs.rs/tiff/0.11.3/tiff/decoder/struct.IfdDecoder.html)
  adds `find_entry`, `find_tag_buf`, `find_tag_bytes` and `directory`; whether these give the
  file's own bytes and byte order is not documented (**gap**).
- Compression decoded in [0.11.3's `create_reader`](https://raw.githubusercontent.com/image-rs/image-tiff/v0.11.3/src/decoder/image.rs):
  None, PackBits, LZW, Deflate (both codes), JPEG type 7 through `zune-jpeg`, CCITT Group 4
  (`fax` feature), ZSTD, WebP (feature off by default). Not decoded: CCITT Group 3 and
  modified Huffman (2), old-style JPEG (6). The master branch adds Group 3 and SGI LogLuv, not
  yet released.
- Samples ([README](https://github.com/image-rs/image-tiff)): grey, RGB, RGBA, CMYK at 8 to 64
  bits, CMYKA 8-bit, floats; "only samples where all bit depths are equal". The decoder also
  handles packed sub-byte grey (code checks `n < 8`); `tiff::ColorType` has `Palette`, but the
  README lists RGBPalette as unsupported, and `image` 0.25.10's [TIFF decoder](https://raw.githubusercontent.com/image-rs/image/v0.25.10/src/codecs/tiff.rs)
  rejects palette and 4-bit pages, expands 1-bit to L8, converts CMYK to RGB and reads one page
  only. How `tiff` returns palette pages: **gap**.

### 5.2 What it writes

- [`TiffEncoder`](https://docs.rs/tiff/0.11.3/tiff/encoder/struct.TiffEncoder.html) (`new`,
  `new_big` for BigTIFF, `with_compression`, `with_predictor`, `new_image`, `write_image`,
  `image_directory`, `extra_directory` for EXIF or SubIFD directories). Each `new_image` adds
  a page; [`ImageEncoder`](https://docs.rs/tiff/0.11.3/tiff/encoder/struct.ImageEncoder.html)
  writes strips only (`rows_per_strip`, `write_strip`, `write_data`), with `resolution`,
  `x_resolution`, `y_resolution`, `resolution_unit` and `extra_samples`.
- Compression on write ([module](https://docs.rs/tiff/0.11.3/tiff/encoder/compression/index.html)):
  none, LZW, Deflate, PackBits. No JPEG, no CCITT.
- [Colour types](https://docs.rs/tiff/0.11.3/tiff/encoder/colortype/index.html): grey,
  signed grey, RGB, RGBA, CMYK (8 to 64 bits, floats), CMYKA8, YCbCr8. No 1-bit and no palette.
  Whether an own `ColorType` implementation could write 1-bit: **gap**.
- Raw path: [`DirectoryEncoder`](https://docs.rs/tiff/0.11.3/tiff/encoder/struct.DirectoryEncoder.html)
  `write_data` writes bytes and returns their offset ("This could be used to write tiff
  strips"), `write_tag`, `write_tag_buf` (prepared bytes, no type check, byte order must match
  the file), `extend_from(&Directory)`, `finish_with_offsets`. With it, already-compressed
  strips or tiles (JPEG, G4, anything) and their tags can be written without decoding. The
  encoder's byte order is not documented (**gap**): tag bytes from a big-endian file may need
  swapping.

### 5.3 What a plain "decode every page, re-encode every page" loses

| Original page                                                                                                                           | After a plain rewrite with `tiff` 0.11.3                                                                                                   |
| --------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| JPEG, CCITT G3/G4, ZSTD, WebP compression                                                                                               | becomes None, LZW, Deflate or PackBits (G3 and old JPEG pages cannot even be decoded)                                                      |
| 1-bit bilevel (fax, scans)                                                                                                              | 8-bit grey: about 8 times the pixel data before compression                                                                                |
| Palette page                                                                                                                            | cannot be written as palette; must become RGB                                                                                              |
| Tiles, planar layout                                                                                                                    | strips, chunky                                                                                                                             |
| WhiteIsZero, FillOrder, YCbCr subsampling, predictor                                                                                    | not kept unless written by hand                                                                                                            |
| Resolution                                                                                                                              | kept only if the code copies XResolution, YResolution, ResolutionUnit                                                                      |
| Other tags (PageNumber, DocumentName, Software, DateTime, ICC, XMP, IPTC, EXIF and GPS sub-IFDs, SubIFDs with thumbnails, private tags) | lost unless copied; tags that point into the file (EXIF/GPS IFDs, private tags with internal offsets, maker notes) break if copied blindly |

### 5.4 Two ways to keep everything else

1. **Append and relink (recommended default save).** The [TIFF 6.0 spec](https://www.itu.int/itudoc/itu-t/com16/tiff-fx/docs/tiff6.pdf),
   Section 2: an IFD "may be at any location in the file after the header but must begin on a
   word boundary", value offsets "may point anywhere in the file", and each IFD ends with the
   offset of the next one (0 if none). So Medley can write the new page's strips and IFD at the
   end of the file and change one 4-byte (8 in BigTIFF) pointer in the previous IFD (or the
   header for page 1); the new IFD's next-pointer takes the replaced page's old value. All
   other bytes stay as they are; the old page's data becomes dead space. Write to a temporary
   copy and rename, so a crash cannot break the original.
2. **Compact rewrite.** Build a new file with `DirectoryEncoder`: for untouched pages read the
   raw strip or tile bytes (StripOffsets/StripByteCounts or TileOffsets/TileByteCounts through
   `inner()`), write them with `write_data`, copy the tags with new offsets; handle EXIF/GPS
   IFDs and JPEGTables explicitly and drop unknown offset-bearing tags. Needed when the dead
   space matters.

For the replaced page itself: LZW or Deflate with the `tiff` encoder for grey or colour pages;
for a bilevel page, CCITT G4 through [`fax` 0.3.0](https://crates.io/crates/fax) (2026-07-13,
MIT, 105 M; "decoder and encoder for CCITT Group 3 and 4") written raw with `write_data` and
compression tag 4; a JPEG page could be written raw the same way (not checked in detail). The
dialog should say when a page's compression or depth changes.

### 5.5 Other crates

- libtiff (C, [permissive BSD-style licence](https://libtiff.gitlab.io/libtiff/project/license.html),
  4.7.2 per its [site](https://libtiff.gitlab.io/libtiff/)): the only Rust binding found,
  `libtiff-sys` 0.2.0, has 374 downloads.
- Young pure-Rust crates whose descriptions claim more than `tiff` (not verified; all less than
  eight months old): [`oxideav-tiff` 0.0.9](https://crates.io/crates/oxideav-tiff) (MIT,
  claims decode and encode of CCITT MH/T4/T6, JPEG, LZW, Deflate, ZSTD, WebP, 1/4/8/12/16-bit,
  palette, tiles, multipage; 1.4 k downloads), [`rusty_tiff` 0.1.14](https://crates.io/crates/rusty_tiff)
  (Apache-2.0, first release 2026-11-19, claims CCITT G3/G4 and JPEG-in-TIFF, tiles,
  multipage, SubIFDs).
- Conclusion: `tiff` plus `fax` plus own raw copying covers Medley; no C dependency is needed.

## 6. Replacing one frame of a GIF, APNG or WebP animation

Common problem: in all three formats a frame can be a rectangle drawn over what earlier frames
left on the canvas (disposal "leave in place", blend "over"). The user edits the composited
picture of frame k. Writing that picture as a full-canvas frame (offset 0,0, blend "source")
is always correct for frame k. Later frames that draw only parts of the canvas will then show
the edit where they do not paint over it. Two choices: accept that (the edit carries forward,
usually what a user expects), or re-encode the following frames as full frames from the
original composited canvases until a frame that clears or covers the whole canvas.

### 6.1 GIF

1. Read the file twice: once decoded (for the strip and the editor), once with
   `skip_frame_decoding` to keep every frame's LZW bytes, rectangle, palette, transparency,
   delay and disposal.
2. Write a new file with `gif::Encoder`: same size and global palette, `set_repeat` with the
   old loop count, untouched frames through `write_lzw_pre_encoded_frame` (bit-exact pixels).
3. Frame k: reduce to at most 256 colours with a local palette (`Frame::from_rgba_speed`, or
   `quantette` for better quality), one transparent index (partly transparent pixels become
   opaque or transparent), keep its delay; choose disposal as described above.
4. Lost: comment and plain-text extensions unless copied by own code (§3.1).

### 6.2 APNG

1. Read raw sub-frames and every `FrameControl` with `png`; keep `num_plays`, whether the
   default image is part of the animation, colour type and bit depth.
2. Re-encode all frames with `png` (lossless, so no quality loss), restoring each frame's
   position, size, delay, dispose and blend; frame k as described above, in the file's colour
   type and bit depth (indexed files: map to the shared palette or convert the whole file to
   RGBA).
3. Copy iCCP, eXIf, text chunks and pHYs from `Info`; whether unknown chunks can be read back
   for copying: **gap**.

### 6.3 Animated WebP

1. `image-webp` hides the raw frames, so parse the RIFF chunks directly (FourCC, 32-bit size,
   payload padded to an even length; RFC 9649). Keep VP8X, ICCP, ANIM, every untouched ANMF,
   EXIF and XMP byte for byte.
2. Replace ANMF k with: offset 0,0, canvas width and height, the old duration, blend bit
   "do not blend", dispose bit as chosen, and a new VP8L bitstream taken from
   `image_webp::WebPEncoder` output (lossless). A lossy replacement could use the 0.2.5 lossy
   encoder ("initial support", maturity **gap**) or libwebp. Set the VP8X alpha flag if the new
   frame has alpha. Update the RIFF size.
3. The alternative, `webp-animation`, re-encodes every frame from composited RGBA: lossy frames
   lose quality again and the frame layout changes, though durations are kept as timestamps.

## 7. Licence notes

| Crate or library                                                                        | Licence                                  | Fit for an MIT OR Apache-2.0 app        |
| --------------------------------------------------------------------------------------- | ---------------------------------------- | --------------------------------------- |
| `gif`, `png`, `image-webp`, `image`, `jxl-oxide`, `dicom-*`, `quantette`, `roxmltree`   | MIT OR Apache-2.0                        | yes                                     |
| `tiff`, `ico`, `icns`, `zip`, `quick-xml`, `fax`, `libheif-rs`, `color_quant`, `ag-psd` | MIT                                      | yes                                     |
| `zune-psd`, `zune-jpegxl`                                                               | MIT OR Apache-2.0 OR Zlib                | yes                                     |
| `psd`                                                                                   | MIT/Apache-2.0                           | yes                                     |
| `rawpsd`                                                                                | CC0-1.0                                  | yes                                     |
| `rff-format-jpeg`, `rusty_tiff`                                                         | Apache-2.0                               | yes                                     |
| libavif, `libavif` crate                                                                | BSD-2-Clause                             | yes (C build)                           |
| libjxl (through `jxl-sys`, MIT OR Apache-2.0); `jxl`                                    | BSD-3-Clause, libjxl with a patent grant | yes (C++ build for libjxl)              |
| libwebp (through `webp-animation` / `libwebp-sys2`)                                     | BSD-3-Clause                             | yes (C build)                           |
| libheif                                                                                 | LGPL-3.0                                 | only in the separate helper, as planned |
| `avif-parse`                                                                            | MPL-2.0                                  | file-level copyleft; not needed         |
| `jpegxl-rs`, `jpegxl-sys`, `imagequant`                                                 | GPL-3.0-or-later                         | no                                      |
| `zenavif`, `jxl-encoder`                                                                | AGPL-3.0-only or commercial              | no                                      |
| x265 (HEVC encoder for libheif)                                                         | GPL                                      | only if the system provides it          |

dav1d, rav1e and libaom licences were not re-checked in this session. HEVC is covered by
patents (stated in heifer's README); patent questions for HEIC encoding stay open.

## 8. Gaps

- libheif: no call found that copies an untouched coded item into a new file; the sequence
  header does not name AVIF `avis`; libheif-rs has no safe sequence writer or entity-group
  reader (raw `libheif-sys` only).
- libavif crate: no high-level frame-by-frame decoding; raw `libavif-sys` not checked.
- jxl-oxide: no call that renders one layer alone; field path of the animation tick rate.
  `jxl` (jxl-rs) features not checked.
- `tiff`: whether `find_tag_buf`/`find_tag_bytes` return the file's raw bytes; the encoder's
  byte order; how palette pages are returned; whether an own `ColorType` can write 1-bit;
  Group 3 decoding is only on master.
- `image-webp`: quality and maturity of the new lossy encoder.
- GIF: exact layout for writing XMP and ICC back; comments are dropped (inferred).
- APNG: whether `png` exposes unknown chunks for copying.
- MPO: the full CIPA DC-007-2026 text was not read (disclaimer gate); offset rules come from
  the 2009 white paper and Pillow's code.
- PSD: whether `psd::flatten_layers_rgba` calls the panicking blend code; `zune-psd`
  compression support; Photoshop's composite when "Maximize compatibility" is off (Adobe says
  only that the composite is saved when it is on).
- OpenRaster: whether `zip` can copy entries without recompressing.
- ICO: keeping an untouched `IconDirEntry` when writing a new `IconDir`.
- `webp-animation`: which libwebp version it builds; whether it builds or links libwebp.
- `heifer`, `rusty_tiff`, `oxideav-tiff`, `ag-psd`, `rff-format-jpeg`: claims come from their
  own descriptions; none was tested; all are less than eight months old.
- DICOM rules on derived images were taken from a search summary of PS3.3 C.7.6, not read in
  full.
- Licences of dav1d, rav1e and libaom; AV1 and HEVC patent status.

## 9. Sources (all checked 2026-12-13)

| Topic                                      | Source                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Crate versions, dates, licences, downloads | crates.io API: [gif](https://crates.io/api/v1/crates/gif), [png](https://crates.io/api/v1/crates/png), [image-webp](https://crates.io/api/v1/crates/image-webp), [tiff](https://crates.io/api/v1/crates/tiff), [jxl-oxide](https://crates.io/api/v1/crates/jxl-oxide), [libheif-rs](https://crates.io/api/v1/crates/libheif-rs), [dicom-pixeldata](https://crates.io/api/v1/crates/dicom-pixeldata), [zune-psd](https://crates.io/api/v1/crates/zune-psd), [psd](https://crates.io/api/v1/crates/psd), [rawpsd](https://crates.io/api/v1/crates/rawpsd), [ag-psd](https://crates.io/api/v1/crates/ag-psd), [ico](https://crates.io/api/v1/crates/ico), [icns](https://crates.io/api/v1/crates/icns), [zip](https://crates.io/api/v1/crates/zip), [quick-xml](https://crates.io/api/v1/crates/quick-xml), [roxmltree](https://crates.io/api/v1/crates/roxmltree), [image-extras](https://crates.io/api/v1/crates/image-extras), [webp-animation](https://crates.io/api/v1/crates/webp-animation), [webp](https://crates.io/api/v1/crates/webp), [libwebp-sys2](https://crates.io/api/v1/crates/libwebp-sys2), [libavif](https://crates.io/api/v1/crates/libavif), [avif-parse](https://crates.io/api/v1/crates/avif-parse), [avif-rs](https://crates.io/api/v1/crates/avif-rs), [zenavif](https://crates.io/api/v1/crates/zenavif), [heifer](https://crates.io/api/v1/crates/heifer), [jxl](https://crates.io/api/v1/crates/jxl), [jxl-sys](https://crates.io/api/v1/crates/jxl-sys), [jpegxl-rs](https://crates.io/api/v1/crates/jpegxl-rs), [jpegxl-sys](https://crates.io/api/v1/crates/jpegxl-sys), [jxl-encoder](https://crates.io/api/v1/crates/jxl-encoder), [zune-jpegxl](https://crates.io/api/v1/crates/zune-jpegxl), [fax](https://crates.io/api/v1/crates/fax), [rff-format-jpeg](https://crates.io/api/v1/crates/rff-format-jpeg), [rusty_tiff](https://crates.io/api/v1/crates/rusty_tiff), [oxideav-tiff](https://crates.io/api/v1/crates/oxideav-tiff), [imagequant](https://crates.io/api/v1/crates/imagequant), [quantette](https://crates.io/api/v1/crates/quantette), [color_quant](https://crates.io/api/v1/crates/color_quant) |
| Crate searches                             | crates.io search for [mpo](https://crates.io/api/v1/crates?q=mpo&per_page=20), [openraster](https://crates.io/api/v1/crates?q=openraster&per_page=20), [libtiff](https://crates.io/api/v1/crates?q=libtiff&per_page=15), [psd writer](https://crates.io/api/v1/crates?q=psd%20writer&per_page=15)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| GIF                                        | gif docs ([Frame](https://docs.rs/gif/0.14.2/gif/struct.Frame.html), [Encoder](https://docs.rs/gif/0.14.2/gif/struct.Encoder.html), [Decoder](https://docs.rs/gif/0.14.2/gif/struct.Decoder.html), [DecodeOptions](https://docs.rs/gif/0.14.2/gif/struct.DecodeOptions.html)), [changelog](https://github.com/image-rs/image-gif/blob/master/Changes.md), [image gif.rs](https://raw.githubusercontent.com/image-rs/image/v0.25.10/src/codecs/gif.rs), [GIF89a](https://www.w3.org/Graphics/GIF/spec-gif89a.txt)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| APNG                                       | png docs ([Encoder](https://docs.rs/png/0.18.1/png/struct.Encoder.html), [Writer](https://docs.rs/png/0.18.1/png/struct.Writer.html), [Reader](https://docs.rs/png/0.18.1/png/struct.Reader.html), [Info](https://docs.rs/png/0.18.1/png/struct.Info.html), [FrameControl](https://docs.rs/png/0.18.1/png/struct.FrameControl.html)), [image png.rs](https://raw.githubusercontent.com/image-rs/image/v0.25.10/src/codecs/png.rs), [PNG Third Edition](https://www.w3.org/TR/png-3/)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| WebP                                       | [WebPDecoder](https://docs.rs/image-webp/0.2.5/image_webp/struct.WebPDecoder.html), [WebPEncoder](https://docs.rs/image-webp/0.2.5/image_webp/struct.WebPEncoder.html), [decoder.rs](https://raw.githubusercontent.com/image-rs/image-webp/main/src/decoder.rs), [CHANGES.md](https://github.com/image-rs/image-webp/blob/main/CHANGES.md), [webp-animation README](https://github.com/blaind/webp-animation), [webp-animation Encoder](https://docs.rs/webp-animation/0.10.0/webp_animation/struct.Encoder.html), [libwebp COPYING](https://github.com/webmproject/libwebp/blob/main/COPYING), [RFC 9649](https://www.rfc-editor.org/rfc/rfc9649.html)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| AVIF                                       | [AV1 Image File Format v1.2.0](https://aomediacodec.github.io/av1-avif/), [libavif README](https://github.com/AOMediaCodec/libavif), [libavif crate Encoder](https://docs.rs/libavif/0.15.0/libavif/struct.Encoder.html), [libavif crate index](https://docs.rs/libavif/0.15.0/libavif/), [features](https://docs.rs/crate/libavif/0.15.0/features), [zenavif README](https://docs.rs/crate/zenavif/latest/source/README.md), [heifer README](https://docs.rs/crate/heifer/latest/source/README.md), [avif-parse docs](https://docs.rs/avif-parse/2.1.0/avif_parse/)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| HEIF                                       | [libheif README](https://github.com/strukturag/libheif), [releases](https://github.com/strukturag/libheif/releases), [v1.20.0](https://github.com/strukturag/libheif/releases/tag/v1.20.0), [heif_sequences.h](https://raw.githubusercontent.com/strukturag/libheif/master/libheif/api/libheif/heif_sequences.h), [heif_entity_groups.h](https://raw.githubusercontent.com/strukturag/libheif/master/libheif/api/libheif/heif_entity_groups.h), [libheif-rs changelog](https://github.com/Cykooz/libheif-rs/blob/master/CHANGELOG.md), [HeifContext](https://docs.rs/libheif-rs/3.0.0/libheif_rs/struct.HeifContext.html), [Track](https://docs.rs/libheif-rs/3.0.0/libheif_rs/struct.Track.html), libheif-sys [entity groups](https://docs.rs/libheif-sys/latest/libheif_sys/fn.heif_context_get_entity_groups.html) and [sequence encoding](https://docs.rs/libheif-sys/latest/libheif_sys/fn.heif_track_encode_sequence_image.html)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| JPEG XL                                    | [JxlImage](https://docs.rs/jxl-oxide/0.12.6/jxl_oxide/struct.JxlImage.html), [crate docs](https://docs.rs/jxl-oxide/0.12.6/jxl_oxide/), [FrameHeader](https://docs.rs/jxl-oxide/0.12.6/jxl_oxide/struct.FrameHeader.html), [jxl-oxide README](https://github.com/tirr-c/jxl-oxide), [jxl docs](https://docs.rs/jxl/0.8.0/jxl/), [libjxl README](https://github.com/libjxl/libjxl), [zune-jpegxl docs](https://docs.rs/zune-jpegxl/0.5.3/zune_jpegxl/), jxl-sys bindings found by search ([JxlFrameHeader](https://docs.rs/jxl-sys/latest/jxl_sys/struct.JxlFrameHeader.html), [JxlEncoderSetFrameName](https://docs.rs/jxl-sys/latest/jxl_sys/fn.JxlEncoderSetFrameName.html))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| DICOM                                      | [dicom-pixeldata](https://docs.rs/dicom-pixeldata/latest/dicom_pixeldata/), [PixelDecoder](https://docs.rs/dicom-pixeldata/0.10.1/dicom_pixeldata/trait.PixelDecoder.html), [Transcode](https://docs.rs/dicom-pixeldata/0.10.1/dicom_pixeldata/trait.Transcode.html), [transfer syntax registry](https://docs.rs/dicom-transfer-syntax-registry/latest/dicom_transfer_syntax_registry/), [PixelDataWriter](https://docs.rs/dicom-encoding/latest/dicom_encoding/adapters/trait.PixelDataWriter.html), [PixelFragmentSequence](https://docs.rs/dicom-core/latest/dicom_core/value/struct.PixelFragmentSequence.html), PS3.3 2026e [C.7.6.5](https://dicom.nema.org/medical/dicom/current/output/chtml/part03/sect_C.7.6.5.html), [C.7.6.6](https://dicom.nema.org/medical/dicom/current/output/chtml/part03/sect_C.7.6.6.html), [C.7.6](https://dicom.nema.org/medical/dicom/current/output/chtml/part03/sect_C.7.6.html)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| MPO                                        | [CIPA standards list](https://www.cipa.jp/e/std/std-sec.html), [CIPA white paper DC-X007 (2009)](https://www.cipa.jp/std/documents/e/DC-X007-KEY_E.pdf), [ExifTool MPF tags](https://exiftool.org/TagNames/MPF.html), [Pillow MpoImagePlugin.py](https://raw.githubusercontent.com/python-pillow/Pillow/main/src/PIL/MpoImagePlugin.py), [rff-format-jpeg docs](https://docs.rs/rff-format-jpeg/latest/rff_format_jpeg/)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| OpenRaster                                 | [file layout 0.0.6](https://www.openraster.org/baseline/file-layout-spec.html), [layer stack 0.0.6](https://www.openraster.org/baseline/layer-stack-spec.html), [image-extras docs](https://docs.rs/image-extras/latest/image_extras/), [ora.rs](https://raw.githubusercontent.com/image-rs/image-extras/main/src/ora.rs)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| PSD                                        | [Adobe file format specification](https://www.adobe.com/devnet-apps/photoshop/fileformatashtml/), [Adobe file formats help](https://helpx.adobe.com/photoshop/desktop/save-and-export/export-files-to-different-formats/image-file-formats-supported-in-photoshop.html), [zune-psd docs](https://docs.rs/zune-psd/latest/zune_psd/), psd [Psd](https://docs.rs/psd/0.3.5/psd/struct.Psd.html), [PsdLayer](https://docs.rs/psd/0.3.5/psd/struct.PsdLayer.html), [README](https://github.com/chinedufn/psd), [psd_channel.rs](https://raw.githubusercontent.com/chinedufn/psd/master/src/psd_channel.rs), [file_header_section.rs](https://raw.githubusercontent.com/chinedufn/psd/master/src/sections/file_header_section.rs), [blend.rs](https://docs.rs/crate/psd/latest/source/src/blend.rs), [rawpsd README](https://github.com/wareya/rawpsd-rs/), [ag-psd README](https://docs.rs/crate/ag-psd/latest/source/README.md)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| ICO, ICNS                                  | [image ico module](https://docs.rs/image/0.25.10/image/codecs/ico/index.html), [IcoEncoder](https://docs.rs/image/0.25.10/image/codecs/ico/struct.IcoEncoder.html), [ico decoder.rs](https://raw.githubusercontent.com/image-rs/image/v0.25.10/src/codecs/ico/decoder.rs), [ico crate](https://docs.rs/ico/0.6.0/ico/), [IconDirEntry](https://docs.rs/ico/0.6.0/ico/struct.IconDirEntry.html), [icns crate](https://docs.rs/icns/0.5.0/icns/), [IconFamily](https://docs.rs/icns/0.5.0/icns/struct.IconFamily.html), [rust-icns README](https://github.com/mdsteele/rust-icns), [image-extras icns.rs](https://raw.githubusercontent.com/image-rs/image-extras/main/src/icns.rs)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| TIFF                                       | [image-tiff README](https://github.com/image-rs/image-tiff), [CHANGES.md](https://github.com/image-rs/image-tiff/blob/master/CHANGES.md), [Decoder](https://docs.rs/tiff/0.11.3/tiff/decoder/struct.Decoder.html), [IfdDecoder](https://docs.rs/tiff/0.11.3/tiff/decoder/struct.IfdDecoder.html), [TiffEncoder](https://docs.rs/tiff/0.11.3/tiff/encoder/struct.TiffEncoder.html), [ImageEncoder](https://docs.rs/tiff/0.11.3/tiff/encoder/struct.ImageEncoder.html), [DirectoryEncoder](https://docs.rs/tiff/0.11.3/tiff/encoder/struct.DirectoryEncoder.html), [colour types](https://docs.rs/tiff/0.11.3/tiff/encoder/colortype/index.html), [compression](https://docs.rs/tiff/0.11.3/tiff/encoder/compression/index.html), [ColorType](https://docs.rs/tiff/0.11.3/tiff/enum.ColorType.html), [tags.rs](https://raw.githubusercontent.com/image-rs/image-tiff/master/src/tags.rs), image.rs at [v0.11.3](https://raw.githubusercontent.com/image-rs/image-tiff/v0.11.3/src/decoder/image.rs) and [master](https://raw.githubusercontent.com/image-rs/image-tiff/master/src/decoder/image.rs), [image tiff.rs](https://raw.githubusercontent.com/image-rs/image/v0.25.10/src/codecs/tiff.rs), [fax docs](https://docs.rs/fax/latest/fax/), [libtiff](https://libtiff.gitlab.io/libtiff/), [libtiff licence](https://libtiff.gitlab.io/libtiff/project/license.html), [TIFF 6.0](https://www.itu.int/itudoc/itu-t/com16/tiff-fx/docs/tiff6.pdf)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
