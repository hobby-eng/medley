# Motion photos, video playback and video conversion for Medley

Research date: 2026-12-12. Scope: what Medley (Rust + Slint 1.19 software renderer, MIT OR
Apache-2.0, Linux first) needs to play motion photos and video files inline and to convert video.
Sources are linked where each fact is used. **gap** marks a fact that could not be confirmed.
Package sizes and plugin lists marked "local" come from `apt-cache show` and `gst-inspect-1.0` on the
owner's Ubuntu 26.04.1 LTS machine (nothing was installed or built); packages.ubuntu.com did not
answer automated reads. Fedora's own docs and code.videolan.org showed a bot check; facts from them
come through a search index and are marked so. Nothing here is legal advice.

## 1. Short answer

- **Playback:** GStreamer from the system, driven through the `gstreamer` crates (MIT OR
  Apache-2.0), in a separate sandboxed helper process. Frames come out of an `appsink` as RGB(A)
  already scaled to the viewer size and go to the UI as `slint::Image`; audio plays through
  GStreamer's own sink in the helper (or through cpal in the UI, §9). Medley then ships no H.264, HEVC or AAC code: the
  distribution (or the Flatpak runtime) decides which codecs exist.
- **Motion photos and Live Photos:** detection and extraction in pure Rust inside Medley (XMP,
  byte offsets, Samsung trailer, Apple content identifier). The extracted MP4/MOV bytes then go
  to the same player.
- **Conversion:** the same helper builds GStreamer encoding pipelines with permissive encoders
  (SVT-AV1, rav1e, libvpx, OpenH264, VA-API, Opus, FFmpeg's native AAC). x264 and x265 (GPL) are
  used only when the user's system already has them, either as GStreamer plugins or through a
  system `ffmpeg` executable started as a separate program.
- **Bundle:** nothing that carries a codec on Linux. Windows and macOS are a later decision (§10).
- **Stages:** (1) motion photos and Live Photos, (2) video files, (3) conversion. StegoCode stays
  JPEG only and never receives video.

## 2. What the formats require

### Google and Samsung motion photos

- [Motion Photo format 1.0](https://developer.android.com/media/platform/motion-photo-format): a
  JPEG, HEIC or AVIF primary image with a video file appended. Camera XMP
  (`http://ns.google.com/photos/1.0/camera/`): `Camera:MotionPhoto` (1 = motion photo),
  `Camera:MotionPhotoVersion` (1), `Camera:MotionPhotoPresentationTimestampUs` (frame matching the
  still; -1 = unset; if absent use the frame just before the middle of the video).
- Container XMP (`.../container/` and `.../container/item/`): `Container:Directory` with
  `Item:Mime`, `Item:Semantic` (`Primary`, `MotionPhoto`, `GainMap` for Ultra HDR), `Item:Length`,
  `Item:Padding`. The `MotionPhoto` item must be last in the file, so a reader seeks back
  `Length` bytes from the end. HEIC/AVIF motion photos wrap the video in a top-level `mpvd` box and
  set `Padding` = 8.
- Older files carry `Camera:MicroVideo`, `MicroVideoVersion`, `MicroVideoOffset` and
  `MicroVideoPresentationTimestampUs` (ExifTool group `GCamera`,
  [Google tags](https://exiftool.org/TagNames/Google.html)); the spec says they "must be ignored",
  Immich still reads them. `Camera:MotionPhoto=1` is "not definitive": editors keep the XMP after
  the video is stripped, so a reader must confirm that a video is present.
- Video: MP4 or MOV; primary track AVC, HEVC or AV1, SDR 8-bit or HDR 10-bit (BT.2100 HLG/PQ); an
  optional higher-resolution secondary track; optional AAC audio (44, 48 or 96 kHz).
- Samsung: ExifTool reads a "Samsung Trailer" from the SEFT trailer of JPEG and PNG (tags
  `EmbeddedVideoType`, `EmbeddedVideoFile`, `SamsungMotionPhotoVersion`), from a `sefd` atom in
  HEIC ([Samsung tags](https://exiftool.org/TagNames/Samsung.html)). The trailer layout is not
  documented there (**gap**); Immich's code (§5) shows the `MotionPhoto_Data` marker. Which codec
  Samsung and Pixel cameras use for the motion part, per setting or model: **gap**.

### iPhone Live Photos

- A HEIC or JPEG still plus a MOV. Pairing key: Apple maker note `0x0011 ContentIdentifier`
  ("called MediaGroupUUID when it appears as an XAttr"); `0x0017 LivePhotoVideoIndex` gives the
  still's time in the video ([Apple tags](https://exiftool.org/TagNames/Apple.html)). The MOV
  carries the key behind
  [`quickTimeMetadataContentIdentifier`](https://developer.apple.com/documentation/avfoundation/avmetadataidentifier/quicktimemetadatacontentidentifier).
- iPhone 7 and later capture HEIF/HEVC; "Most Compatible" makes "all new photos and videos ...
  use JPEG or H.264" ([Apple](https://support.apple.com/en-us/116944)). So most Live Photos need
  HEVC (and libheif for the still, already planned in an isolated process).
- Needed in total: H.264, HEVC (8- and 10-bit), AAC, AV1, MP4/MOV; video files add MKV, WebM, AVI,
  VP9, Opus and MP3.

## 3. Candidate stacks for decoding and playback

| Stack         | Rust crate (licence, version)                                                                                                                                                                                                                               | Native licence                                                                                                 | Notes                                                                     |
| ------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------- |
| GStreamer     | [`gstreamer`](https://crates.io/crates/gstreamer) MIT OR Apache-2.0, 0.25.4                                                                                                                                                                                 | LGPL-2.1 ([COPYING](https://raw.githubusercontent.com/GStreamer/gstreamer/main/subprojects/gstreamer/COPYING)) | Plugins chosen at run time; A/V sync, seeking, hardware decoding built in |
| FFmpeg        | [`ffmpeg-next`](https://crates.io/crates/ffmpeg-next) WTFPL, 9.1.0; [`rsmpeg`](https://crates.io/crates/rsmpeg) MIT, 0.18.0; [`rusty_ffmpeg`](https://crates.io/crates/rusty_ffmpeg) MIT; [`video-rs`](https://crates.io/crates/video-rs) MIT OR Apache-2.0 | LGPL-2.1+, GPL with `--enable-gpl` ([legal](https://ffmpeg.org/legal.html))                                    | Player loop, clock and sync are Medley's own code                         |
| FFmpeg CLI    | [`ffmpeg-sidecar`](https://crates.io/crates/ffmpeg-sidecar) MIT, 2.7.1                                                                                                                                                                                      | whatever the found binary is                                                                                   | Separate program: good for conversion, poor for interactive playback      |
| OpenH264      | [`openh264`](https://crates.io/crates/openh264) BSD-2-Clause, 0.9.10                                                                                                                                                                                        | BSD-2                                                                                                          | H.264 only, Constrained Baseline per README                               |
| dav1d / rav1d | [`dav1d`](https://crates.io/crates/dav1d) MIT, 0.12.1; [`rav1d`](https://crates.io/crates/rav1d) BSD-2, 1.1.0                                                                                                                                               | BSD-2 ([COPYING](https://raw.githubusercontent.com/videolan/dav1d/master/COPYING))                             | AV1 decode only                                                           |

GStreamer:

- [Plugin sets](https://gstreamer.freedesktop.org/documentation/additional/splitup.html): _good_
  has "our preferred license" and distributors "can safely ship" it; _ugly_ "might be widely known
  to present patent problems"; _bad_ lacks review, docs, tests or maintainers. The
  [licensing advice](https://gstreamer.freedesktop.org/documentation/application-development/appendix/licensing.html)
  suggests "LGPL, MPL or BSD" for applications rather than pure GPL.
- Ubuntu 26.04 (local): `gstreamer1.0-plugins-base`, `-good` and the curated `-extra` ("depended
  on by applications in the main repositories") are in **main**; `-bad`, `-ugly`, `-libav` and
  `libavcodec62` are in **universe**; `ubuntu-restricted-addons` (**multiverse**) recommends
  `-libav`, `-bad`, `-ugly` and `libheif-plugin-libde265`.
- Elements (local `gst-inspect-1.0`): `qtdemux`, `matroskademux`, `avidemux`, `vp9dec`/`vp9enc`,
  `mpg123audiodec` (good, LGPL); `opusdec` (base); `avdec_h264`, `avdec_h265`, `avdec_aac`
  (gst-libav); `openh264dec`/`openh264enc` (bad, BSD); `libde265dec` (bad, HEVC); `av1dec`,
  `svtav1enc` (bad); `x265enc`, `faad` (bad, **GPL**); `x264enc` (ugly; not installed here). VA-API
  elements did not appear; the `va` plugin registers them per device, likely absent (**gap**).
- Ubuntu's FFmpeg 8.0.1 is built `--enable-gpl --enable-libx264 --enable-libx265` (local
  `ffmpeg -version`): the system libavcodec is a GPL build, though gst-libav reports LGPL.
- [gst-plugins-rs](https://raw.githubusercontent.com/GStreamer/gst-plugins-rs/main/README.md)
  (MPL-2.0/Apache-2.0/MIT) has `gst-plugin-dav1d` (MIT OR Apache-2.0),
  [`rav1enc`](https://gstreamer.freedesktop.org/documentation/rav1e/index.html) and `isomp4mux`;
  Ubuntu 26.04 does not package it (local).
- Windows and macOS: plugins over OS decoders ([mediafoundation](https://gstreamer.freedesktop.org/documentation/mediafoundation/index.html),
  [d3d11](https://gstreamer.freedesktop.org/documentation/d3d11/index.html),
  [applemedia](https://gstreamer.freedesktop.org/documentation/applemedia/index.html)). Missing
  codecs: an [install-plugins API](https://gstreamer.freedesktop.org/documentation/pbutils/gstpbutilsinstallplugins.html)
  asks the distribution's installer for the package.

FFmpeg:

- [LGPL checklist](https://ffmpeg.org/legal.html): no `--enable-gpl` or `--enable-nonfree`, dynamic
  linking, publish the exact source and configure options, attribution, no GPL libraries "notably
  libx264". On patents: "We do not know, we are not lawyers".
- An LGPL build keeps the native H.264, HEVC, VP9, AV1, AAC, MP3 and Opus decoders and the MP4,
  Matroska and AVI demuxers; the licence does not settle patents. Fedora's `ffmpeg-free`
  ([spec](https://src.fedoraproject.org/rpms/ffmpeg/raw/rawhide/f/ffmpeg.spec): `%bcond
  all_codecs 0`) enables [decoders](https://src.fedoraproject.org/rpms/ffmpeg/raw/rawhide/f/enable_decoders)
  `libopenh264`, `libdav1d`, `vp9`, `aac`, `mp3`, `opus`, but no native `h264` or `hevc`.
- `ffmpeg-next` "is in maintenance-only mode for the most part" (FFmpeg 3.4 to 8.0,
  [README](https://raw.githubusercontent.com/zmwangx/rust-ffmpeg/master/README.md)); `rsmpeg`'s
  [README](https://raw.githubusercontent.com/larksuite/rsmpeg/master/README.md) names FFmpeg 6
  and 7 while its version names 8.0.

OpenH264:

- Source BSD-2; Cisco pays royalties only for "its own binary module", which projects "must
  download ... at the time the product or project is installed"; with self-built code "the team
  is responsible for paying all applicable license fees" ([FAQ](https://www.openh264.org/faq.html)).
- [README](https://github.com/cisco/openh264): encoder and decoder "Constrained Baseline Profile
  up to Level 5.2". Main/High camera video: **gap** (a Fedora thread, search index only, calls it
  "an imperfect h.264 decoder"). The [`openh264` crate](https://github.com/ralfbiedert/openh264-rs)
  compiles bundled source by default (not covered by Cisco); `libloading` loads Cisco's binary.

Pure Rust (crates.io, 2026-12-12), for probing duration, codec and size without the helper:

- MP4/MOV: [`mp4-atom`](https://crates.io/crates/mp4-atom) MIT OR Apache-2.0, 0.17.1;
  [`re_mp4`](https://crates.io/crates/re_mp4) MIT, 0.6.0; [`mp4`](https://crates.io/crates/mp4)
  MIT, last release 2023-08; [`mp4parse`](https://crates.io/crates/mp4parse) MPL-2.0.
  Matroska/WebM: [`matroska-demuxer`](https://crates.io/crates/matroska-demuxer) Zlib OR MIT OR
  Apache-2.0, 0.8.1; [`webm-iterable`](https://crates.io/crates/webm-iterable) MIT. AVI: **gap**.
- [Symphonia](https://raw.githubusercontent.com/pdeljanov/Symphonia/master/README.md) (MPL-2.0,
  0.6.1): AAC-LC "Great", MP3 "Excellent"; HE-AAC and Opus not implemented.
- A production-quality pure Rust H.264 or HEVC decoder: none found (**gap**, not searched fully).

## 4. Frames into a software-rendered Slint window, and audio

- [`examples/ffmpeg`](https://github.com/slint-ui/slint/tree/master/examples/ffmpeg) (ffmpeg-next
  9, cpal 0.18.2, ringbuf): demuxer, video and audio threads; swscale to `RGB24` (bilinear), a
  line-by-line copy into `SharedPixelBuffer<Rgb8Pixel>`, `Image::from_rgb8` set through
  `upgrade_in_event_loop` ("TODO: use OpenGL bridge"); audio through swresample into cpal. Each
  stream waits on its own wall clock; there is no shared A/V clock.
- [`examples/gstreamer-player`](https://github.com/slint-ui/slint/tree/master/examples/gstreamer-player)
  (gstreamer 0.25, `playbin`): with EGL, `glsinkbin` + `appsink` in GL memory (needs the OpenGL ES
  backend Medley does not use); otherwise `software_rendering.rs` uses an `appsink` with caps
  `VideoFormat::Rgb` and copies into `SharedPixelBuffer<Rgb8Pixel>` ("Probably copies!"); audio
  goes to `playbin`'s default sink.
- For Medley: have the pipeline scale to the viewer size. Computed per frame: 4K RGBA 33.2 MB
  (995 MB/s at 30 fps), 1080p RGBA 8.3 MB (249 MB/s), a 1600x900 view 5.8 MB (173 MB/s); the
  software renderer then does not rescale 4K every frame.
- Audio: [`cpal`](https://crates.io/crates/cpal) Apache-2.0, 0.18.2;
  [`rodio`](https://crates.io/crates/rodio) MIT OR Apache-2.0, 0.23.0; or GStreamer's
  `autoaudiosink`, which keeps A/V sync on the pipeline clock.

## 5. What other viewers do

| Program       | Video playback                                                                                                                                                                                                                                                                       | Motion photos / Live Photos                                                                                                                                                                                                                                                                                                                                                                                        | Library                                                                                                                                              |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| digiKam       | Preview and slideshow video "rendered with Qt6::Multimedia and Qt5::QtAVPlayer"; QtAV removed, in 8.3.0 per the bug tracker ([bug 477031](https://bugs.kde.org/show_bug.cgi?id=477031), [list](https://mail.kde.org/pipermail/digikam-users/2024-October/036584.html); search index) | **gap**                                                                                                                                                                                                                                                                                                                                                                                                            | FFmpeg through Qt                                                                                                                                    |
| gThumb        | "gstreamer, gstreamer-plugins-base, gstreamer-video: audio/video support" ([README](https://raw.githubusercontent.com/GNOME/gthumb/master/README.md))                                                                                                                                | **gap**                                                                                                                                                                                                                                                                                                                                                                                                            | GStreamer                                                                                                                                            |
| Loupe         | Image viewer only in its feature list; "sandboxed image decoding via glycin" ([README](https://raw.githubusercontent.com/GNOME/loupe/main/README.md)); GNOME's video app is [Showtime](https://apps.gnome.org/Showtime/)                                                             | **gap**                                                                                                                                                                                                                                                                                                                                                                                                            | glycin (image only)                                                                                                                                  |
| Gwenview      | Moved from Phonon to QtMultimedia ([KDE forum](https://discuss.kde.org/t/replace-phonon-with-qtmultimedia/23497), [bug 502937](https://bugs.kde.org/show_bug.cgi?id=502937), secondary; release, reportedly 25.08: **gap**)                                                          | **gap**                                                                                                                                                                                                                                                                                                                                                                                                            | Qt Multimedia: FFmpeg is "the default on all platforms except WebAssembly and embedded Linux" ([Qt](https://doc.qt.io/qt-6/qtmultimedia-index.html)) |
| Immich        | Transcodes with FFmpeg (`fluent-ffmpeg`)                                                                                                                                                                                                                                             | Reads `MotionPhoto`/`MicroVideo`, `Directory` item with `Semantic == 'MotionPhoto'` and its `Length`, `MicroVideoOffset`, Samsung `EmbeddedVideoType === 'MotionPhoto_Data'` then extracts `EmbeddedVideoFile` or `MotionPhotoVideo`; links Live Photos by `ContentIdentifier \|\| MediaGroupUUID` ([metadata.service.ts](https://github.com/immich-app/immich/blob/main/server/src/services/metadata.service.ts)) | exiftool-vendored, FFmpeg                                                                                                                            |
| PhotoPrism    | FFmpeg transcodes to AVC when the browser cannot play; HEVC, VP9, AV1 streamed directly if supported ([video](https://docs.photoprism.app/user-guide/organize/video/))                                                                                                               | Live Photos stacked by same base name ([stacks](https://docs.photoprism.app/user-guide/organize/stacks/)); embedded motion video: **gap**                                                                                                                                                                                                                                                                          | FFmpeg, ExifTool                                                                                                                                     |
| Google Photos | Internal libraries not public (**gap**)                                                                                                                                                                                                                                              | Author of Motion Photo 1.0; the public Android [Media3](https://developer.android.com/media/media3/exoplayer) has `JpegMotionPhotoExtractor` (Apache-2.0, [source](https://github.com/androidx/media/blob/release/libraries/extractor/src/main/java/androidx/media3/extractor/jpeg/JpegMotionPhotoExtractor.java))                                                                                                 | Media3 (public part)                                                                                                                                 |
| Apple Photos  | OS frameworks; internals **gap**                                                                                                                                                                                                                                                     | Live Photos shown by PhotoKit [`PHLivePhotoView`](https://developer.apple.com/documentation/photokit/phlivephotoview)                                                                                                                                                                                                                                                                                              | AVFoundation, PhotoKit                                                                                                                               |

## 6. Patents, licences and packaging

- **H.264:** [Via LA AVC/H.264](https://via-la.com/licensing-programs/avc-h-264/): per unit
  (decoder, encoder, or one of each), "$0.00" for units 1–100,000 a year (one legal entity per
  group), $0.20 to 5,000,000, $0.10 above, cap "$9.75M per year". The patent list is "Updated
  November 1, 2026"; no end date is given (**gap**).
- **HEVC:** pools at [Access Advance](https://accessadvance.com/licensing-programs/hevc-advance/)
  and [Via LA](https://via-la.com/licensing-programs/hevc-vvc/); software rates and any free
  software exemption are not on the public pages (**gap**).
- **AAC and MP3:** Fedora ships `fdk-aac-free` with only "Low Complexity AAC" on the reasoning
  that LC-AAC is no longer encumbered ([Fedora package](https://packages.fedoraproject.org/pkgs/fdk-aac-free/fdk-aac-free/);
  search index); Fedora's FFmpeg enables native `aac`. The Technicolor/Fraunhofer mp3 licensing
  program "has been terminated" on 2017-04-23 ([Fraunhofer IIS](https://www.iis.fraunhofer.de/en/ff/amm/consumer-electronics/mp3.html)).
- **Royalty-free:** AV1 under the [AOMedia Patent License 1.0](https://aomedia.org/license/patent-license/)
  ("no-charge, royalty-free", ends for a licensee who starts patent litigation); VP8/VP9 under
  Google's [WebM additional IP grant](https://www.webmproject.org/license/additional/); Opus
  under BSD-3 with royalty-free grants from Xiph, Broadcom and Microsoft, and other disclosures
  counsel judged avoidable ([Opus](https://opus-codec.org/license/)). Third-party pools that claim
  AV1 or VP9 patents were not checked (**gap**).
- **Why distributions split codecs:** RPM Fusion: "software encumbered with US patents cannot be
  included in Fedora" ([FAQ](https://rpmfusion.org/FAQ)). Fedora gets H.264 through the
  Cisco-built OpenH264 from the `fedora-cisco-openh264` repo ([wiki](https://fedoraproject.org/wiki/OpenH264),
  search index) and turned off H.264/HEVC/VC-1 in Mesa's VA-API
  ([It's FOSS](https://itsfoss.com/news/fedora-drops-vaapi-codec/), secondary); RPM Fusion's
  [`mesa-va-drivers-freeworld`](https://download1.rpmfusion.org/free/fedora/updates/43/x86_64/repoview/mesa-va-drivers-freeworld.html)
  restores them. Ubuntu keeps codecs in universe and the extras metapackages in multiverse
  (local, §3); a current official statement of why: **gap**.
- **Flatpak:** Freedesktop SDK 25.08 replaced the openh264 and ffmpeg-full extensions with a
  `codecs-extra` extension that "will be automatically installed along with the runtime" and
  gained "libx264, libx265 and nvenc support"
  ([release thread](https://discourse.flathub.org/t/freedesktop-sdk-25-08-0-released/10399)). A
  Medley Flatpak on that runtime (or GNOME runtimes built on it) gets codecs without shipping any.
- **Snap:** Snapcrafters' [`ffmpeg-2404`](https://snapcraft.io/ffmpeg-2404) content snap
  (FFmpeg 7.1.5) is meant for the gnome extension; its codec set: **gap**.
- **AppImage:** an AppImage carries what it bundles, so bundled H.264/HEVC/AAC code is
  distributed by Medley's publisher, with the patent exposure that brings (analysis). An AppImage
  can instead use the host's GStreamer, at the cost of host ABI differences.
- **For MIT OR Apache-2.0:** Medley's source licence does not change by using LGPL libraries
  dynamically (GStreamer, LGPL FFmpeg). Linking GPL code (x264, x265, `faad`, Ubuntu's GPL
  libavcodec) into a Medley binary that Medley distributes makes that binary GPL-covered. Running
  a separate `ffmpeg` program over pipes and arguments is the GPL FAQ's case of separate programs
  ([mere aggregation](https://www.gnu.org/licenses/gpl-faq.html#MereAggregation)). Loading a
  user-installed GPL GStreamer plugin at run time happens on the user's machine; keeping such
  plugins inside the helper process keeps the main binary clean either way (analysis).

## 7. Encoders for conversion

| Encoder                                                              | Codec                      | Licence                                                                                                                                                                                          | Medley use                                                               |
| -------------------------------------------------------------------- | -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------ |
| x264                                                                 | H.264                      | GPL ("also available under a commercial license") ([VideoLAN](https://www.videolan.org/developers/x264.html))                                                                                    | only from the system, out of process                                     |
| x265                                                                 | HEVC                       | GPL-2 ([COPYING](https://bitbucket.org/multicoreware/x265_git/raw/master/COPYING))                                                                                                               | only from the system, out of process                                     |
| OpenH264                                                             | H.264 Constrained Baseline | BSD-2                                                                                                                                                                                            | yes; lower efficiency than x264 (**gap**: no measured figure)            |
| VA-API (`va` plugin, FFmpeg `h264_vaapi`, `hevc_vaapi`, `av1_vaapi`) | H.264, HEVC, AV1           | libva MIT (**gap**); drivers vary                                                                                                                                                                | yes when a device and driver codec exist; Fedora's Mesa lacks H.264/HEVC |
| SVT-AV1                                                              | AV1                        | BSD-3-Clause-Clear + AOM patent licence ([LICENSE](https://gitlab.com/AOMediaCodec/SVT-AV1/-/raw/master/LICENSE.md), [PATENTS](https://gitlab.com/AOMediaCodec/SVT-AV1/-/raw/master/PATENTS.md)) | yes, default AV1 encoder                                                 |
| rav1e                                                                | AV1                        | BSD-2 ([LICENSE](https://raw.githubusercontent.com/xiph/rav1e/master/LICENSE))                                                                                                                   | alternative AV1 (Rust)                                                   |
| libvpx                                                               | VP8, VP9                   | BSD-3 ([LICENSE](https://raw.githubusercontent.com/webmproject/libvpx/main/LICENSE))                                                                                                             | yes, WebM VP9                                                            |
| kvazaar                                                              | HEVC                       | BSD-3 ([LICENSE](https://raw.githubusercontent.com/ultravideo/kvazaar/master/LICENSE))                                                                                                           | possible; HEVC patents still apply                                       |
| libopus / FFmpeg `aac`                                               | Opus / AAC-LC              | BSD-3 / LGPL                                                                                                                                                                                     | yes                                                                      |

Combination that keeps Medley MIT OR Apache-2.0: WebM or MKV with AV1 (SVT-AV1) or VP9 (libvpx)
and Opus; MP4 with H.264 from OpenH264 or VA-API, or HEVC/AV1 from VA-API, and AAC; all through
system GStreamer in the helper. When `x264enc`/`x265enc` or a system `ffmpeg` with
`libx264`/`libx265` exists, offer them as "system encoders", run outside the main binary.
Fedora's `ffmpeg-free` encoder list shows the same permissive set: `libopenh264`,
`h264_vaapi`, `hevc_vaapi`, `av1_vaapi`, `libsvtav1`, `librav1e`, `libvpx_vp9`, `libopus`, `aac`
([enable_encoders](https://src.fedoraproject.org/rpms/ffmpeg/raw/rawhide/f/enable_encoders)).

Conversion features map onto pipeline settings: container (muxer), codec (encoder), quality
(CRF/QP where the encoder has it) or bitrate, resolution (`videoscale`), frame rate
(`videorate`). A size limit becomes a bitrate: (limit bytes x 8 / duration) minus the audio
bitrate, with a safety margin, then two-pass where the encoder supports it (which GStreamer
encoders offer two-pass: **gap** per encoder).

## 8. Memory, CPU and size

Frame and reference buffers (computed from the dimensions; levels from ITU-T
[H.264](https://www.itu.int/rec/T-REC-H.264) Table A-1 and [H.265](https://www.itu.int/rec/T-REC-H.265)
Annex A):

| Item                                                          | Size                                                 |
| ------------------------------------------------------------- | ---------------------------------------------------- |
| 4K (3840x2160) 8-bit 4:2:0 frame                              | 12.4 MB; 10-bit (16-bit storage) 24.9 MB             |
| 4K RGBA frame                                                 | 33.2 MB                                              |
| 1080p 8-bit 4:2:0 / RGBA                                      | 3.1 MB / 8.3 MB                                      |
| H.264 level 5.1, 4K: MaxDpbMbs 184,320 / 32,400 MBs per frame | up to 5 reference frames, about 62 MB                |
| HEVC level 5.1, 4K: maxDpbPicBuf 6                            | 6 frames, about 75 MB (8-bit) or 149 MB (10-bit HDR) |

- So 4K software decoding needs roughly 100–300 MB for references, frame threads and queues
  (estimate); measured RSS for FFmpeg or GStreamer: **gap**. A dav1d estimate of about 170 MB per
  frame thread at 4K was seen only through a search index (**gap**). Cap decoder threads; measure.
- CPU: openh264-rs benchmarks on a Ryzen 9 7950X3D, one thread: 1080p decode 5.7 ms (2.8 ms with
  `nasm`), 1080p encode 23.7 ms (8.2 ms with `nasm`)
  ([README](https://github.com/ralfbiedert/openh264-rs)). Published figures for 4K HEVC software
  decode on desktop CPUs: **gap**.
- Transcoding RAM: SVT-AV1 says memory depends on `--lp` (cores), resolution, bit depth,
  lookahead and hierarchical levels, and errors out early if RAM is short
  ([System requirements](https://gitlab.com/AOMediaCodec/SVT-AV1/-/raw/master/Docs/System-Requirements.md));
  no first-party numbers for 1080p or 4K (**gap**). x264, x265 and libvpx figures: **gap**.
  Medley should limit threads and lookahead by default and show progress.

Package sizes, Ubuntu 26.04.1 (local, installed size):

| Package                    | Installed    | Package                      | Installed     |
| -------------------------- | ------------ | ---------------------------- | ------------- |
| libgstreamer1.0-0          | 3.6 MB       | libavcodec62 (FFmpeg 8.0.1)  | 27.7 MB       |
| gstreamer1.0-plugins-base  | 2.5 MB       | libavformat62 / libavutil60  | 3.2 / 1.3 MB  |
| gstreamer1.0-plugins-good  | 7.6 MB       | libavfilter11                | 15.3 MB       |
| gstreamer1.0-plugins-bad   | 11.3 MB      | libswscale9 / libswresample6 | 1.4 / 0.3 MB  |
| gstreamer1.0-plugins-ugly  | 0.8 MB       | libopenh264-8                | 1.1 MB        |
| gstreamer1.0-libav         | 0.3 MB       | libdav1d7                    | 1.8 MB        |
| gstreamer1.0-plugins-extra | 0.7 MB       | librav1e0.8 / libsvtav1enc2  | 3.3 / 7.9 MB  |
| libvpx12 / libaom3         | 3.8 / 5.4 MB | libx264-165 / libx265-215    | 1.9 / 16.8 MB |
| libde265-0                 | 0.4 MB       | libopus0                     | 4.2 MB        |

- From the system, Medley adds only the bindings (size of the `gstreamer` crates: **gap**).
  Whether `-bad` and `-libav` come with a default Ubuntu install without third-party software: **gap**.
- Bundled: GStreamer's full 1.28.9 installers are 541 MB (Windows MSVC x86_64) and 157 MB (macOS
  universal) by HTTP Content-Length ([download](https://gstreamer.freedesktop.org/download/)); an
  app bundles a subset (**gap**). A minimal LGPL FFmpeg for the listed formats: **gap**.

## 9. Untrusted media in an isolated helper

- Precedent: glycin (Loupe's loader) spawns one process per loader through `bwrap`, mounts only
  what is needed read-only, gives no network, limits memory with `setrlimit` and syscalls with a
  seccomp allow-list; inside Flatpak it uses `flatpak-spawn --sandbox` plus `prlimit`; pixels
  return through a sealed memfd ([glycin README](https://raw.githubusercontent.com/GNOME/glycin/main/README.md)).
- Medley: one `medley-media` helper per playing item. The UI passes an open file descriptor (or
  the extracted motion-photo byte range), the wanted frame size, and commands (play, pause, seek,
  volume, stop) over a Unix socket; frames come back in a small ring of sealed memfds. The
  helper restricts itself with [`landlock`](https://crates.io/crates/landlock) (MIT OR
  Apache-2.0, 0.4.8), [`seccompiler`](https://crates.io/crates/seccompiler) (Apache-2.0 OR
  BSD-3-Clause, 0.5.0) and rlimits, and is killed on timeout or crash.
- Audio crosses the sandbox: either the helper may reach the PipeWire/Pulse socket, or it sends
  PCM back and the UI plays it with cpal. The first is simpler; the second keeps the sandbox
  tighter (decision for the owner).
- Conversion runs in the same helper type with write access only to the chosen output path.

## 10. Recommendation and staged plan

Playback stack: **system GStreamer** (`playbin3` or `decodebin3` + `appsink` + `autoaudiosink`)
through the `gstreamer` crates, in the helper. Reasons: the distribution supplies and answers for
H.264/HEVC/AAC; A/V sync, seeking and VA-API come with it; the same code reaches OS decoders on
Windows and macOS later; plugin-install requests cover missing codecs. FFmpeg through
`ffmpeg-next` stays the fallback if GStreamer proves too heavy: it means writing the player
clock, a crate in maintenance mode, and on Ubuntu a GPL system libavcodec.

Conversion stack: GStreamer `encodebin2`/`transcodebin`
([encodebin2](https://gstreamer.freedesktop.org/documentation/encoding/encodebin2.html),
[transcodebin](https://gstreamer.freedesktop.org/documentation/transcode/transcodebin.html)) with
the permissive encoders of §7; optional "system FFmpeg" for x264/x265 when found, as a separate
process.

Bundle nothing with codecs on Linux. Flatpak gets codecs from `codecs-extra`; deb/rpm packages
depend or recommend `gstreamer1.0-plugins-good` and suggest `-bad`, `-libav`; an AppImage uses the
host's GStreamer. Windows and macOS: a reduced GStreamer bundle without H.264/HEVC software
decoders, using Media Foundation/D3D11 and VideoToolbox for them (to be checked in that stage).

1. **Motion photos and Live Photos.** Pure Rust: parse XMP (`Camera:MotionPhoto`,
   `Container:Directory`, `GCamera:MicroVideo*`), the HEIC `mpvd` box, the Samsung SEFT trailer
   (`MotionPhoto_Data`), and pair Live Photos by `ContentIdentifier` with the MOV's content
   identifier, falling back to the same base name; hide the paired MOV in the grid. Badge in the
   grid; play on hover or button in the photo view, still frame at the presentation timestamp.
   Helper with H.264, HEVC and AAC through GStreamer; clear message when a codec is missing.
   Save a copy clears `Camera:MotionPhoto` unless it keeps the video.
2. **Video files.** MP4, MOV, MKV, WebM, AVI in the grid with a poster frame (written to the
   freedesktop thumbnail cache), inline playback with seek, volume and frame step, codec and
   duration in the info panel, frames scaled to the view.
3. **Conversion.** Presets ("MP4 H.264 + AAC, compatible", "WebM AV1 + Opus, small"), advanced
   container, codec, quality or bitrate, size limit, resolution and frame rate; batch over a
   selection; progress and cancel; never replace a file.

StegoCode stays JPEG only: it never opens video, and a JPEG motion photo enters it as a still
(appended video dropped).

## Owner decisions, 2026-12-12

- Windows HEVC: a clear message with a link to Microsoft's HEVC Video Extensions; no bundled decoder.
- The media helper is isolated on Windows and macOS with their own means (AppContainer, sandbox).
- gstreamer crates and cpal may be downloaded when the video stage starts, with exact pins.
- Smaller program preferred: Windows and macOS lean to Media Foundation and AVFoundation directly.
