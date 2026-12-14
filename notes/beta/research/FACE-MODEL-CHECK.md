# YuNet_n + SFace in pure Rust: measured check

Date: 2026-12-12. Follows the owner's choice in [FACE-GROUPING-2.md](FACE-GROUPING-2.md#decision) and closes TODO item 3. Everything below was measured on this machine unless a link says otherwise; **gap** marks what was not measured.

## In short

- Both chosen files work in pure Rust. `tract-onnx` 0.23.11 loads and runs YuNet_n and SFace fp32. `rten` 0.28.0, an independent implementation, gives the same numbers: YuNet outputs differ by at most 3.6e-6, SFace embeddings have cosine 1.000000.
- The OpenCV Zoo SFace int8 file (9.9 MB) loads in neither runtime. It uses ONNX Runtime's own `com.microsoft` operators (`QLinearMul`, `QLinearAdd`). Ship SFace fp32 (38.7 MB download).
- Speed on one core of this laptop: YuNet_n about 45 ms per photo, SFace about 33 ms per face. With four photos at once: about 70 photos/s for detection and about 90 faces/s for embeddings. Decoding a 12 MP JPEG takes longer than either model (about 100–117 ms).
- Binary size is the real cost. tract adds about 24.6 MB to a stripped release binary (22.1 MB with fat LTO, 16.8 MB if the models are converted to NNEF at build time). rten adds about 4.1 MB (3.8 MB with LTO). Medley's current release binary is 43.6 MB.
- YuNet finds no face in a photo turned 90°, so EXIF orientation must be applied before detection. Small faces are still found at the 640 input, but their embeddings drift: same-face cosine falls from 0.88–0.96 to 0.67–0.76 for a 22-pixel face.

## 1. Files

Downloaded with the owner's permission into [models/](models/); hashes checked against two sources.

| File                                       | Bytes      | Source                                                                                                                                                                     | Check                                                              |
| ------------------------------------------ | ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| `yunet_n_640_640.onnx`                     | 317,466    | [ShiqiYu/libfacedetection.train `onnx/`](https://github.com/ShiqiYu/libfacedetection.train/tree/master/onnx), BSD-3-Clause, last changed in commit 02246e79b1 (2023-01-10) | git blob SHA-1 2bf7d7fe…a5c5 equals the GitHub API value           |
| `face_recognition_sface_2021dec.onnx`      | 38,696,353 | [Hugging Face opencv/face_recognition_sface](https://huggingface.co/opencv/face_recognition_sface) @ 3d70824, Apache-2.0                                                   | SHA-256 0ba9fbfa…4e79 equals the GitHub LFS pointer and the HF API |
| `face_recognition_sface_2021dec_int8.onnx` | 9,896,933  | same                                                                                                                                                                       | SHA-256 2b0e941e…d78a equals the GitHub LFS pointer and the HF API |

Full hashes are in [models/SHA256SUMS](models/SHA256SUMS).

## 2. What is inside

Read from the ONNX protobuf by the check program.

| File        | Opset                                                 | Input                          | Outputs                                                  | Weights          | Operators                                                                                                                                            |
| ----------- | ----------------------------------------------------- | ------------------------------ | -------------------------------------------------------- | ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| YuNet_n 640 | 11 (PyTorch 1.7 export)                               | `input` 1×3×640×640, BGR 0–255 | 12: `cls_`, `obj_`, `bbox_`, `kps_` at strides 8, 16, 32 | 73,857 values    | Conv 59, Relu 18, Reshape 12, Transpose 12, Sigmoid 6, MaxPool 4, Add 2, Resize 2                                                                    |
| SFace fp32  | 11                                                    | `data` 1×3×112×112, RGB 0–255  | `fc1` 1×128                                              | 9,667,074 values | Conv 27, PRelu 27, BatchNormalization 29, Gemm, Flatten, Dropout, Sub, Mul (Sub and Mul normalise the input inside the graph)                        |
| SFace int8  | 11 + `com.microsoft` (producer `onnx.quantize` 0.1.0) | same                           | same                                                     | 9,667,250 values | QLinearConv 27, QuantizeLinear 28, DequantizeLinear 28, PRelu 27, BatchNormalization 29, QLinearMatMul, **QLinearMul**, **QLinearAdd**, Flatten, Sub |

- YuNet_n has two opset-11 `Resize` nodes. They run correctly in tract 0.23.11, so the old SCRFD problem ([tract#1312](https://github.com/sonos/tract/issues/1312)) does not affect this model.
- `QLinearMul` and `QLinearAdd` are ONNX Runtime contrib operators ([ContribOperators.md](https://github.com/microsoft/onnxruntime/blob/main/docs/ContribOperators.md)), not standard ONNX. tract stops with "Unimplemented(QLinearMul)", rten with "com.microsoft/QLinearMul operator not supported". A self-made int8 file with standard operators only might work (**gap**, not needed).
- rten needs its `random` feature to load SFace because of the inference-time no-op `Dropout` node.

## 3. Correctness

Pre- and post-processing follow OpenCV's `FaceDetectorYN` and `FaceRecognizerSF`, the code digiKam uses: letterbox to 640, YuNet decoding with score = √(cls·obj), NMS at IoU 0.3, 5-point similarity alignment to the ArcFace 112×112 template, cosine on the 128-d vector.

| Comparison                                  | Result                                                                                        |
| ------------------------------------------- | --------------------------------------------------------------------------------------------- |
| YuNet, tract vs rten, all 12 outputs        | max difference 3.6e-6                                                                         |
| SFace fp32, tract vs rten, 7 aligned faces  | max difference 1.9e-5, cosine 1.000000                                                        |
| tract from NNEF archives vs tract from ONNX | identical (difference 0)                                                                      |
| Against OpenCV itself                       | **gap**: OpenCV and ONNX Runtime are not installed here, and installing them was out of scope |

Test images: matplotlib's sample `grace_hopper.jpg` (the only real face photo on this machine) and variants made from it. All show the same person, so the similarities below are an upper bound. Pairs of different people, and different photos of the same person, still need a real sample (TODO item 5).

| Image                                           | Faces found (score ≥ 0.6)                                              | Note                                              |
| ----------------------------------------------- | ---------------------------------------------------------------------- | ------------------------------------------------- |
| original 512×600                                | 1, score 0.942, face 180×210 px                                        |                                                   |
| mirrored                                        | 1, score 0.943                                                         | cosine to original 0.961                          |
| darkened, lower contrast                        | 1, score 0.929                                                         | cosine to original 0.950                          |
| turned 90°                                      | **0**                                                                  | EXIF orientation must be applied before detection |
| 1920×1080 "group" with the same face at 4 sizes | 4: faces 275, 94, 48 and 22 px wide; scores 0.935, 0.911, 0.897, 0.675 | cosine to original 0.926, 0.950, 0.895, 0.686     |

The smallest face is about 7 px wide in the 640 detector input and was still found. Its embedding is much weaker: cosine 0.67–0.76 against the other copies, against 0.88–0.96 for faces 48 px and larger. OpenCV's match threshold is 0.363, so it still "matches" here, but with other people in the library such faces are the likely source of wrong merges. Automatic grouping should skip faces below a minimum size; the value needs the real sample.

## 4. Speed

Machine: Intel Core i7-1260P laptop (4 performance + 8 efficiency cores, 16 threads), `powersave` governor, `balanced` profile. Other sessions were building Rust code at the same time (load average 3–5), so these numbers are pessimistic. Default release profile, single inference per call; tract was built without its `multithread-mm` feature.

| Step                                     | tract 0.23.11                | rten 0.28.0 |
| ---------------------------------------- | ---------------------------- | ----------- |
| Load + optimise YuNet_n (once per start) | 33–38 ms (57 ms from NNEF)   | 4 ms        |
| Load + optimise SFace fp32               | 101–110 ms (87 ms from NNEF) | 106 ms      |
| YuNet_n 640×640, one thread              | 43.6–46.2 ms                 | 67.7 ms     |
| SFace fp32 per face, one thread          | 32.1–34.9 ms                 | 28.3 ms     |
| YuNet_n, rten's own thread pool          | –                            | 28.5 ms     |
| SFace fp32, rten's own thread pool       | –                            | 14.5 ms     |

tract, several photos at once (one inference per thread):

| Threads | YuNet photos/s | SFace faces/s |
| ------- | -------------- | ------------- |
| 1       | 22–23          | 29–31         |
| 4       | 69–70          | 85–96         |
| 8       | 56–91          | 79–81         |
| 12      | 65–66          | 85–86         |

More than four threads does not help on this laptop. rten's throughput with several photos at once was not measured (**gap**).

Other costs:

- Decoding a 12 MP JPEG with `image` 0.25.10 and scaling it to 640: 98–117 ms. That is more than detection, so reusing a preview Medley already decodes (or a JPEG's embedded thumbnail, if it is large enough) saves the most time.
- Rough estimate from the numbers above, four threads, one face per photo: about 10 minutes per 10,000 photos including decoding. It has not been measured on a real library (**gap**).
- Memory per loaded model was not measured separately (**gap**).

## 5. Binary size

A `baseline` binary does the same image handling without an ML runtime. Its size is subtracted from the others. Stripped sizes:

| Build                            | Baseline | + tract-onnx        | + tract-nnef only   | + rten            |
| -------------------------------- | -------- | ------------------- | ------------------- | ----------------- |
| Release (default profile)        | 0.92 MB  | 25.5 MB (**+24.6**) | 17.8 MB (**+16.8**) | 5.0 MB (**+4.1**) |
| Release, fat LTO, 1 codegen unit | 0.77 MB  | 22.8 MB (**+22.1**) | not built           | 4.5 MB (**+3.8**) |
| New crates in the tree           | –        | 91                  | 68                  | 22                |

- The largest parts of tract in the unstripped binary: `tract_core` 5.7 MB, `ndarray` 5.0 MB, `smallvec` 1.7 MB, `rustfft` 1.4 MB, `tract_data` 1.3 MB, `tract_linalg` 1.2 MB, `tract_onnx` 0.7 MB, `tract_nnef` 0.6 MB.
- "tract-nnef only" means converting the ONNX files to tract's NNEF archives at build time (the [tract README](https://github.com/sonos/tract) suggests this, FACE-GROUPING-2.md §8). Medley then ships `tract-core` + `tract-nnef` and no ONNX parser. The archives are 0.42 MB and 38.7 MB.
- For scale: Medley's current release binary, `tmp/medley-dev/target/release/medley`, is 43.6 MB (not stripped).

## 6. What this changes

1. The model choice stands: YuNet_n + SFace fp32 both load, run and agree across two runtimes. The int8 file is not an option with either pure-Rust runtime; plan on the 38.7 MB fp32 download.
2. The runtime choice was reopened; the owner then chose `rten` (§8). Both runtimes give the same results at similar speed. rten costs about 4 MB and 22 crates, tract 17–25 MB and 68–91 crates. In tract's favour: a company maintainer (Sonos) with several developers, and face models in its nightly CI (FACE-GROUPING-2.md §8). In rten's favour: about a sixth of the size, a built-in thread pool, and faster SFace. rten is mostly the work of one developer. The thin model trait from FACE-GROUPING-2.md §8 keeps a later switch cheap either way.
3. Design points confirmed by the test: apply EXIF orientation before detection; skip faces below a minimum size when grouping; reuse already-decoded previews.

## 7. How to rerun

Program sources: [tract-check/](tract-check/). Build output goes outside this folder.

```bash
cd ~/Documents/bip_tools/tmp/face-grouping-2026-12-12/tract-check
export CARGO_TARGET_DIR=/tmp/face-check-target
cargo build --release --features tract --bin check --bin baseline
cargo build --release --features rten --bin rten_check
$CARGO_TARGET_DIR/release/check ../models /tmp/face-check-out /usr/share/matplotlib/mpl-data/sample_data/grace_hopper.jpg
RTEN_NUM_THREADS=1 $CARGO_TARGET_DIR/release/rten_check ../models /tmp/face-check-out
```

`to_nnef` and `nnef_check` (features `tract,nnef` and `nnef`) repeat the NNEF test. The `dist` profile gives the LTO sizes.

## 8. tract and rten: what they are

Both are inference engines: they take a trained network saved as a file (here ONNX) and compute its outputs. Neither trains models. Facts below are from each project's README (read 2026-12-12), crates.io and the GitHub API.

|            | tract                                                                                                                                                          | rten                                                                                                  |
| ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| Who        | Sonos (the speaker maker), since 2017. In the last year one main author wrote about 2,300 commits; the next contributor 470, plus several Sonos staff accounts | Robert Knight, since 2022. 938 of the last year's commits; the next contributor 21                    |
| Used by    | 130 crates depend on `tract-onnx`. Sonos runs it in production for wake words and speech recognition                                                           | 46 crates depend on `rten`, among them the same author's OCR library `ocrs` and several PDF/OCR tools |
| Formats    | ONNX; NNEF/tract-OPL (load and save); TensorFlow Lite; TensorFlow 1                                                                                            | ONNX; its own `.rten`                                                                                 |
| Hardware   | CPU (x86, ARMv6–v8, ARM SVE; RISC-V boards in its nightly benchmarks), Apple Metal, NVIDIA CUDA, WebAssembly; WebGPU experimental                              | CPU only: AVX2, AVX-512, Arm Neon, WebAssembly SIMD                                                   |
| Data types | f32, f16 computed natively, int8 in ONNX's QOperator form (`QLinearConv`, `QLinearMatMul`)                                                                     | f32 and int8; f16 weights are converted to f32 at load                                                |
| Extras     | Streaming ("pulsification") for audio, LLM and Stable Diffusion operators, its own optimiser and model format                                                  | Multi-threaded inference by default, helper crates for pre- and post-processing and text generation   |

**Why tract is bigger.** By symbol size (§5): generic `ndarray` code (5.0 MB), the optimiser and operator library in `tract-core` (5.7 MB), separate code for each data type, FFT for audio (`rustfft`, 1.4 MB), the ONNX protobuf reader and shape inference (`tract-onnx`, `tract-hir`), and the transformer operators that `tract-onnx` enables by default. rten covers fewer data types and devices and uses its own small tensor crate.

**What Medley gives up with rten:**

- GPU. Not needed here: the CPU does roughly 10 minutes per 10,000 photos.
- Native f16. Not needed.
- int8 in QOperator form. The zoo's int8 SFace runs in neither engine anyway.
- Audio streaming and the TensorFlow loaders. Not needed.

The possible later models (EdgeFace, buffalo_l) use operators both engines support (FACE-GROUPING-2.md §8).

**Cost of switching later.** In this check the engine-specific code is 16 lines for tract (load, run) and 12 for rten. The other 230 lines (pre-processing, YuNet decoding, alignment, cosine) are shared. In Medley this is one adapter file behind a small model trait, plus one line in `Cargo.toml`. Face vectors already stored stay valid after a switch, because both engines produce the same vectors (§3). One note for a move to tract: its README says the internal crates (`tract-core`, `tract-onnx`) are not a stable API and recommends the `tract` crate. That crate's default features (Metal, CUDA, ONNX, pulse, transformers) would need trimming.
