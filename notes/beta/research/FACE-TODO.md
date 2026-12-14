# Face grouping: requests and their state

Requests from the owner about face grouping for Medley, in the order given. State: done, code (written, not committed), next, decide (needs the owner's answer), later.

1. done. Deeper comparison of detectors and recognizers, what other programs use, licences, sizes: [FACE-GROUPING-2.md](FACE-GROUPING-2.md), notes in [research-notes-2/](research-notes-2/).
2. done. Model choice (2026-12-12): YuNet_n (0.32 MB, BSD-3) + SFace fp32 (38.7 MB, Apache-2.0), run with `tract-onnx` (runtime changed to `rten` in item 4).
3. done. Check in pure Rust (2026-12-12): [MODEL-CHECK.md](MODEL-CHECK.md). Both files run in tract 0.23.11 and give the same results in rten 0.28.0; the int8 SFace file runs in neither; tract adds 17–25 MB to the binary, rten about 4 MB. Files in [models/](models/), program in [tract-check/](tract-check/).
4. done. Runtime (2026-12-12): the owner chose `rten` 0.28.0 instead of `tract-onnx` after reading MODEL-CHECK.md §8. Keep the engine behind a small model trait; enable rten's `random` feature (SFace has a Dropout node).
5. later. Optional non-commercial upgrade: EdgeFace-S or buffalo_l, after asking Idiap or InsightFace.
6. later. Labelled test sample (about 1,000 faces: children over the years, scans, low light, profiles) to tune thresholds, starting from PhotoPrism's SFace values.
7. later. Integration into Medley (asked 2026-12-12), postponed until the current Medley rounds are done; no branch in the shared checkout now. Plan: step 1, face engine without interface (model files and checks, detection, alignment, vectors, stored face data, grouping into people, tests); step 2, People in Browse and "Find photos with this face", after Browse exists; step 3, model download on first use, which needs a yes for network access and the HTTP crate. Open: where to work. A separate branch needs a second working tree (git worktree), which the workspace rules forbid without an exception; otherwise the code goes into `src/faces/` of the main checkout.
