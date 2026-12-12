# Build and test history

Historical records of local builds, regression tests and scoped reviews. This is not a full
security audit report.

## Resizable Stego workspace and record tabs — 2026-12-11

Artifact: `dist/PhotoView`, Linux x86-64, 94,089,200 bytes, SHA-256
`466ef649bd5ce5a20b23d7d6c618ab9dfc326f6a94564707d4476a1833f16279`.
The 70-file source manifest has SHA-256
`87a2258036f47e399390a2cb2b405c257b12457fec3bd9104d4b4bbaf73c7a08`.
Built with Rust 1.100.1 and Slint 1.19.1. Core remains at
`36c96f79413c68cd19d9b9b5b8433ddfeb21ecf9`.

The carrier list and details have draggable horizontal dividers. The whole Stego workspace,
including the passport, scrolls beneath the fixed header. Advanced settings use two rows of
three fields. Secret and Decoy use adjacent, equal-width Text/File tabs; their blue frames follow
the active card, with capacity errors retaining red-frame priority.

Validation:

- The targeted binary GUI regression passed. Real Slint pointer and key events checked protected
  editing, Text/File switching without clearing data, Right → Enter tab selection, active-card
  tracking, both dividers, the list's minimum height, whole-workspace scrolling and clipped drop
  viewport geometry. Retained focus after session clear first reproduced a failure and then passed.
- `cargo fmt --check`, `cargo clippy -j1 --bin stegocode --examples -- -D warnings`, and the binary
  and layout-example builds passed. Synthetic layout renders covered 1060 × 800, 1060 × 1200 and
  1848 × 1048; selected screens and the scrolled lower workspace were visually inspected.
- Independent read-only review closed the test-helper import and keyboard-tab findings. The final
  14-file addition-only patch has SHA-256
  `8edc6ffc4b96e3890ac93712490f99186f8d3a2759d50f5ba4173563dee76c87`.
- README wording and behavior claims were checked separately. Its final review patch has SHA-256
  `cc14355b2c04c4bf2eb93e9958b4f2350beb0d460ffd526ad2b779797769184b`.
  The worker claim was narrowed to hide/recovery; other carrier formats remain explicitly planned.
  Local README links and heading anchors resolve.

Limits: native file-manager drag gestures, system authorization, Windows and macOS were not
exercised. Full-cost Core cryptographic tests and coverage measurement were not repeated.
SPC requirements were not relaxed. No commits or pushes were made.

## Input editing, file publication and menus — 2026-12-11

Artifact: `dist/PhotoView`, Linux x86-64, 93,394,392 bytes, SHA-256
`42f5b234337a92e0be28e6c11f9ffd149cb8faf14749798a5f17dae1c746a594`. Built with Rust 1.100.1 and Slint 1.19.1.
The 55-file source manifest has SHA-256 `9e84995481e77834775d0062b409525af50e948a0458c162480d8413ac6e1035`.
Core remains unchanged at `36c96f79413c68cd19d9b9b5b8433ddfeb21ecf9`.

Changes cover protected selection/paste, carrier and payload drop routing, ready-gated memory
preparation handoff, single-JPEG publication, recovery with the stored filename, stage progress,
capacity errors, compact Simple settings, carrier reset between Hide and Recover, inline carrier
facts, and the Appearance side menu. Recovered filenames are checked as single components;
publication refuses existing targets. Text records use `message.txt`.

Validation:

- 48 binary tests passed across the changed snapshot and targeted reruns; the isolated-root
  bootstrap test was not rerun and remains explicitly ignored. The error-dialog cleanup regression
  first reproduced a failure, then passed after cleanup was moved into session clear.
- Actual Slint pointer/key events exercised Ctrl+A/V, caret movement, partial Shift selection,
  deletion and insertion using a synthetic clipboard. No real clipboard contents were read.
- Publication tests covered one JPEG versus a set directory, restored `.backup` filenames,
  collision refusal and path traversal rejection. Progress frame bounds and short-line cursor
  movement passed their regressions.
- `cargo clippy -j1 --bin stegocode --examples -- -D warnings` and the final binary build passed.
- Software-rendered Main screens at 1060 × 800 were inspected. The actual View menu opened its
  Appearance child sideways and a simulated click changed Graphite to Light (Theme value 4).
- Independent read-only review closed output-kind, stale-drop and private-error cleanup findings.
  The final 31-file addition-only review patch has SHA-256
  `f94a439cc70638c5be4dcee78a9f488cbea4c8feeb37dcb5f231670bdf561776`.
  The later guide-only edit updates the preparation button caption to its actual text.

Limits: desktop authorization, drag gestures from a native file manager and the real OS clipboard
were not exercised end to end in this verification. Core cryptographic full-cost round trips were
not repeated; strict SPC checks were not relaxed. The fixed-cell editor preserves Unicode bytes
and grapheme boundaries but does not fully shape joined or bidirectional scripts. No coverage
instrumentation, commits or pushes were performed.

## Progressive photo loading and Linux authorization fix — 2026-12-11

Artifact: `dist/PhotoView`, Linux x86-64, 90,394,664 bytes, SHA-256
`e36217fba3679b5e0961c034036788657279fdde5a02ea326eb9626f4e319dd1`.
The 60-file source manifest has SHA-256
`ac2260d6b748515db5ffedda41f12295e8a846d2605a9a8d8ffabf70cb9d9584`.
The reviewed 13-file addition-only diff has SHA-256
`6b3ca56b3b81b98b5a9e7ed49bc4f45caa92ccb9c56f374447729066066af006`.
Core remains unchanged at `36c96f79413c68cd19d9b9b5b8433ddfeb21ecf9`.

Real desktop logs showed successful pkexec authentication followed by rejection of nonzero
inheritable capabilities. Dropping UID does not clear that set. The single-threaded bootstrap now
explicitly clears effective, permitted and inheritable capabilities before the existing strict
verification. The unprivileged inherited-limit branch clears them too; ambient clearing and
permanent UID/GID checks remain required. No host limit or system configuration was changed.

Passed: eight viewer tests, five memory-helper tests and the asynchronous GUI-state regression;
offline binary/example builds and Clippy with warnings denied. The capability subprocess began
with `CapInh=0000000800000000` and verified zero capabilities on its executing thread afterward.
The single-threaded `check_memory_bootstrap` example additionally exercised actual dispatch,
privilege removal and exec in an offline, read-only, 512 MiB / one CPU container. It began with
an 8 MiB memlock limit and deliberately nonzero `CapInh=0000000000000400`, then confirmed UID/GID
1000, zero inheritable/permitted/effective/ambient capabilities, 256 MiB soft/hard limits and a
successful 16 MiB locked SPC allocation after exec. Host libraries were mounted read-only for
GLIBC compatibility; this does not validate a stock Ubuntu/Live image.

Folder names are announced before decoding; thumbnail arrivals update existing model rows.
Automatic full-size preview follows queued thumbnails, explicit selection/editor entry takes
priority, and structure analysis uses a separate worker with one running and one replaceable
pending job. Cancellation/error restores pending loads; stale events are ignored; corrupt images
leave Loading state. Decoding dependencies are optimized in local development builds. On three
synthetic 2400 × 1600 JPEG decodes and thumbnails, elapsed time changed from 5.701 s to 0.133 s.
This is a synthetic comparison, not a bound for every image or device.

List and Table now have distinct layouts. Image controls appear only in Preview; the four view
buttons are centered otherwise. Production Slint snapshots at 1060 × 800 were inspected for List,
Table, Grid and Preview. The final Preview toolbar fits all labels, including 100%, without a
horizontal overflow at that size. A native empty-viewer startup remained alive for 15 seconds
until intentional termination, without startup errors. The final following change was limited
to toolbar widths and divider placement and was rebuilt/rendered again.

Independent scoped review found cancellation losing unfinished thumbnails, an editor-entry queue
priority omission and a test that confused thread/process capability state. All were fixed and
received follow-up review; no further confirmed findings remained. Evidence, executable manifest,
container command and synthetic snapshots: `tmp/photoview-progressive-auth-20261211`.

Not executed: a second real desktop password authorization, full GUI relaunch through pkexec,
physical drag/drop replay, new stego write/recovery, Windows/macOS/mobile or stock Live Ubuntu.
No coverage instrumentation or full-cost cryptographic replay was run.

## Memory preparation on private entry — 2026-12-11

Artifact: `dist/PhotoView`, Linux x86-64, 91,480,312 bytes, SHA-256
`4a8f971e7785a9531ddff21effc68944ada1de3175917afe4b49a18a0fc82e5f`.
The 58-file source manifest has SHA-256
`63492ffeaa5598456ea836dad1f6ea9bc2bdb2bbe76ac3ac2406abb986e593c0`.
The reviewed eight-file addition-only diff against the empty base has SHA-256
`9456256ac43cb24ca5b1904a2eedcb888ac01308b1128dae58aa30876dca978a`.

Ctrl+F5 now checks the default work factor's memlock lower bound before opening private fields.
Low limits show the preparation dialog without starting authorization. The public viewer has no
preparation menu entry; manual preparation remains in private Advanced mode. The new prepared
window still starts as a viewer; Ctrl+F5 enters there. Startup Ready no longer allocates Fields.

Passed: the GUI-state regression, including real Ready event handling, denied/allowed entry,
no fields on refusal, unchanged protection guards, and Slint Control/F5 key events with focus in
the popup's SpinBox; four helper tests; Clippy for the binary and layout example; formatting and
offline builds. The 1060 × 800 synthetic dialog snapshot was inspected. Independent review found
that popup key events could not reach the parent shortcut handler and noted the earlier startup
allocation. A popup-local handler and deferred field allocation resolve both; follow-up review
reported no further confirmed findings in scope.

Evidence: `tmp/photoview-memory-entry-20261211`. Physical keyboard delivery and real authorization
were not exercised. The previous entry's container evidence and Live Ubuntu/glibc limitations
still apply; privilege code was not changed in this follow-up. Host limits remain unchanged.

## Built-in Linux memory preparation — 2026-12-11

Artifact: `dist/PhotoView`, Linux x86-64, 91,359,216 bytes, SHA-256
`01e8a88f7ad6e32bf9d5114b1eda6fd4c019e8e20ec7e4eaf401280f967c50af`.
The 58-file source manifest (`src/`, `ui/`, `examples/`, manifests and toolchain pin) has SHA-256
`77448cec3bb9223fafa69d3dbe26a4d5b02edf67efbbb0c49053b3926596ad17`.
The reviewed 13-file addition-only diff against the empty base has SHA-256
`f5c92e0213f27b97c53338b6ae42fdb46f5a0d538806402886751514968ae3b0`.
Core is unchanged at `36c96f79413c68cd19d9b9b5b8433ddfeb21ecf9`.

Passed: four helper unit tests (bounded requests, environment allowlist, authorization command
syntax, unauthorized invocation with unchanged limits); three active-field/work-factor tests;
the existing asynchronous GUI-state regression; Clippy for the binary and layout example with
warnings denied; formatting and offline builds. Actual executable invocations refused missing or
invalid sizes, unauthorized pkexec/sudo bootstrap calls and a hard-limit increase through the
unprivileged inherited mode. No authentication prompt was triggered on the host.

The ignored `privileged_bootstrap_drops_all_ids_and_bounds_inheritance` test passed in a disposable
Docker container with no network, read-only filesystem, 512 MiB RAM, 64 PIDs, one CPU, and only
SETUID, SETGID and SYS_RESOURCE capabilities. Starting at 8 MiB memlock, the production preparation
function set both limits to 256 MiB, dropped all real/effective/saved IDs to the non-root test
account and checked zero effective/permitted/inheritable/ambient capabilities. Raising the limit
again failed; an actual SPC allocation successfully locked 16 MiB. A separate production-binary
container check refused root GUI startup before opening the UI. Containers did not alter host
limits or configuration.

The stock Ubuntu 24.04 container could not load the local executable: its libm lacks GLIBC_2.43.
The privilege checks therefore used read-only mounts of the host loader, libc, libm and libgcc.
They validate the process-limit/credential boundary on the host kernel, **not** compatibility with
stock Ubuntu 24.04 or a Live image. A compatible Linux release build remains necessary.

Independent static review found two Medium defects: an unsupported `--` separator passed to
pkexec, and ordinary recovery counting an inactive decoy work factor. Both were fixed with
regressions; follow-up review of the final diff reported no further confirmed findings in scope.
This was a scoped change review, not a whole-project audit.

The new dialog was rendered and inspected at 1060 × 800. Native ordinary-user startup stayed alive
until an intentional 15-second timeout with no startup error output. Retained patch, source
manifest and synthetic screenshots are under `tmp/photoview-memory-helper-20261211`.

Not executed: real desktop pkexec/sudo authorization or cancellation, the complete authorized GUI
relaunch, strict write/recovery in that relaunched window, AppImage, stock Live Ubuntu, Windows or
macOS. No full-cost replay or coverage instrumentation was run. The host's existing 8 MiB limit
was left unchanged. The helper is implemented; these remaining runtime checks are not claimed.

## Preview, file drops and password controls — 2026-12-11

Artifact: `dist/PhotoView`, Linux x86-64, 90,982,424 bytes, SHA-256
`8642eaa57d5e83cd082b938a715aea0b7aa3f63836966d531208e8312d9c6699`.
The 54-file source manifest covers `src/`, `ui/`, `examples/`, `Cargo.toml`, `Cargo.lock`
and `rust-toolchain.toml`; its SHA-256 is
`7ae146ea6ef36dfb8530e1b0299f216321c7e3d3279c15cc6808838ec656e58b`.
The reviewed 18-file addition-only diff against the empty base has SHA-256
`8eb3ade1443a5baff27541456322869a5a4018b26b59fe0c4c08fcdc6f00a946`.
Core remains unchanged at `36c96f79413c68cd19d9b9b5b8433ddfeb21ecf9`.

Passed: ten targeted tests for viewer queues and preview ordering, editing/export, GUI state,
URI admission, negotiated copy actions, protected password replacement, and Core fit parity;
Clippy for the binary and both layout/drop examples with warnings denied; formatting and offline
builds. The GUI regression includes stale private drops, clipboard callbacks, independent password
visibility, clear/replace, refused paste preservation and all four cost-model mappings. These
clipboard checks use a fake platform, not the desktop clipboard. The same-rate synthetic test
confirms equal Core capacity across J-UNIWARD, J-MiPOD, J-CRFW and UERD, while a higher rate raises
capacity. It does not measure detectability.

Cached thumbnails now appear immediately on selection. Full preview is sent before structure
inspection, and selection requests precede queued folder thumbnails. A read-only local timing
probe measured about 0.66 seconds decoding and 0.10 seconds preparing the display buffer; parsing
then took about 0.19 seconds. Earlier measurements were slower and affected by load/thermal
pauses, so these are observations, not controlled performance ratios. The temporary probe was
removed; no selected-image bytes or metadata were retained in the repository.

The native Wayland probe bound the data-device manager and seat on the existing winit display.
Independent review found a display lifetime issue, late drops crossing session boundaries
(including queued legacy events), and missing negotiated-action validation. The fixes retain an
owned display handle, drain old events with admission disabled, cancel transfers at workspace or
epoch changes, recheck batch routing, and require Copy for version 3 offers. Follow-up static
reviews reported no further confirmed findings in this scope. No clipboard reads are performed by
the drop adapter. This is not a whole-project audit.

Layout snapshots at 1060 × 800 and 1920 × 1080 were inspected for aligned compact settings,
password controls and menu collapse. The generator with a displayed public fixture and copy status
fits at 1060 × 800. Hiding the menu removes its entire 32-pixel row; Ctrl+M or the title-area context
menu restores it. Evidence is under `tmp/photoview-input-layout-20261211`,
`tmp/photoview-input-wide-20261211` and `tmp/photoview-final-input-layout-20261211`.

Not exercised physically: file dragging from a desktop file manager, native clipboard shortcuts,
title-area right-click, and password scrolling. Windows, macOS and Live Ubuntu were not tested.
No coverage instrumentation or full-cost cryptographic replay was run. The running desktop's soft
and hard locked-memory limits remain 8 MiB, so strict L0 writing/recovery still refuses; no limit or
SPC guarantee was changed. That artifact had no privileged per-launch limit helper. That executable completed a
native startup smoke, remaining alive until its intentional 15-second timeout, with no startup
error output. This does not establish successful strict write/recovery.

## Mode capacities and aligned settings — 2026-12-11

Artifact: `dist/PhotoView`, Linux x86-64, 90,124,808 bytes, SHA-256
`97c563b269d63912b4c47ed612616a46df7b0358722fb1e8fceea02a1c13f2ea`; byte-identical to `target/debug/stegocode`.
The 51-file source manifest uses the source paths described in the next entry; its digest is
`3b5d2ee9774d0a84a4db3b026e261697bf1a52241185fb368edc744ffdfc8b9b`. The reviewed nine-file addition-only diff
against the empty base has SHA-256 `a674e853af4088ff896e4cfbb38a4b78cfd323e64eb4fda7c3a4a93736a459a9`.
Stego Core remains unchanged and clean at `36c96f79413c68cd19d9b9b5b8433ddfeb21ecf9`.

The synthetic capacity regression first failed because an absent decoy was reported as a measured
one-byte record. It now passes: missing decoy/outer content produces unknown secret capacity;
entered content is compared with direct Core fit calls in every mode. On the 512 × 512 fixture,
Separate secret capacity is 1,253 bytes with a one-byte decoy and 741 bytes with a 512-byte decoy.
Nested capacity is zero with a one-byte outer message and 133 bytes with a 512-byte outer message.
These numbers describe that fixture, not arbitrary photos.

Passed: the capacity regression, asynchronous GUI-state regression, public-shape parity test
across all four modes with ordinary and 2-of-3 sets, formatting, Clippy for the binary and layout
example with warnings denied, and offline builds. GUI assertions cover both capacity rows, bit
units, invalidation and a passport reply preserving the saved input generation. No coverage
instrumentation or full-cost cryptographic replay was performed.

Layout snapshots at 1360 × 1280 and 1060 × 800 were inspected. Record / Distribution, Cost model /
Site rule, and Rate / JPEG policy share two equal-width columns, 28-pixel controls and 12-pixel
column spacing. Advanced adds sigma below them. Narrow private columns retain vertical scrolling.
Evidence is under `tmp/photoview-capacity-layout-20261211` and
`tmp/photoview-capacity-narrow-20261211`, outside the repository. The snapshots use display fixtures;
the actual capacity values are exercised by the tests, not inferred from screenshot labels.

Independent static review confirmed the common fit source for the summary, photo rows and
passport. It also found a Low defect: a passport reply unnecessarily dirtied saved inputs. That
path was separated from input changes, regression-tested and independently rechecked. No further
confirmed defects were reported in this scope. This is not a whole-project audit. Native encrypted
write/recovery remains subject to the unresolved locked-memory limit recorded below; no memory
protection was weakened. Global optimization of Nested inner capacity over every possible outer
size is not implemented.

## Window controls and private exit — 2026-12-11

Artifact: `dist/PhotoView`, Linux x86-64, 89,810,144 bytes, SHA-256
`316f8a853f7b62fb82ec9da287bd9ae4a7ca48b98ebf6980cdbc80ac26dc5bc9`. Published by atomic replacement; byte-identical to
`target/debug/stegocode`. Already running instances retain the previous executable.
The 51-file source manifest covers `src/`, `ui/`, `examples/`, `Cargo.toml`, `Cargo.lock`,
`build.rs` and `rust-toolchain.toml`; sorted SHA-256 lines have digest
`d3e7f454dec1f3b3a2b9e51e4b8e4fa7bb79045f667775cbb33a8be0533f6783`.

Passed: the targeted asynchronous GUI-state regression, Clippy for the binary with warnings
denied, formatting and the offline binary build. The regression covers save/discard/cancel,
chooser cancellation, failed or unpublished recovery results, pending imports, changed input
and failure to confirm worker termination. No coverage instrumentation was used.

The native software-rendered window reported decorations disabled and preserved a close-request
veto. Layout renders at 1060 × 800 were inspected for the public and private title bars. The
window controls fit without clipping. Minimize, maximize, dragging and edge resizing were not
physically exercised; Windows and macOS were not tested. Native and layout evidence is retained
outside the repository under `tmp/photoview-chrome-native-20261211` and
`tmp/photoview-chrome-layout-20261211`.

Independent read-only review found two exit defects: a successful recovery report without files
could count as saved, and pending imports could be discarded by automatic exit. Both were fixed,
covered by the regression and independently rechecked statically. Successful publication is now
required for automatic save-and-leave, with no pending imports and an unchanged input generation.
This was a scoped review, not a full security audit.

Themes are available through View → Appearance; File → Exit uses the close confirmation.
Slideshow suppresses 100% zoom while active without changing the saved zoom choice. This rendering
condition was inspected; a physical full-screen slideshow interaction was not exercised here.
The 8 MiB locked-memory limitation documented below remains unresolved; cryptographic smoke was
not rerun and no protection or memory limit was changed.

## Launch candidate — 2026-12-11

Artifact: `dist/PhotoView`, Linux x86-64, 89,523,896 bytes, SHA-256
`bfdf8f1d64dcdddfe256364ad3efa942928810d2ab501f6641c7ee639e77feaa`.
It is byte-identical to `target/debug/stegocode`; the source has not been committed or published.
The packaged executable was launched with the synthetic JPEG and remained running without startup
stderr until the intentional 15-second termination (exit 124 from `timeout`). This checks native
startup, not successful private-operation admission or physical interaction.

Passed: all 25 binary unit tests, formatting, Clippy for the binary and examples with warnings
denied, and offline builds of the binary and examples. Tests include provisional empty-input
capacity, the real-content versus placeholder fit comparison, generated passwords, NFKD, late
output selections and JPEG size limits. No coverage instrumentation was used.

The current strict native smoke **did not pass** under the desktop's 8 MiB hard locked-memory
limit. It stopped with `the secret's pages are not locked in memory, as was required` before
completing the first encrypted write. L0 requires 128 MiB for the KDF alone. Four-mode recovery
and the new 2-of-3 test remain unexecuted at a sufficient lock limit. The retained older results
below must not be treated as a successful strict test of this artifact. No protection was disabled
to bypass the refusal, and no system memory limit was changed.

Native drag/drop handling, actual native full-screen transitions, bounded 100% preview, Core file
structure and JPEG target-size export are connected. Layout renders cover 1060 × 800 in Graphite
and 1360 × 1280 in all three themes, using synthetic images. Rendering is not proof of physical
keyboard, drag/drop or compositor behavior. On narrow windows the view toolbar and passport
scroll horizontally; private settings columns scroll vertically.

Independent read-only review identified drop-generation ordering, unbounded collection tags,
misleading recovery-set cells and inconsistent file snapshots. All were corrected and statically
rechecked, including binding percentage export to the decoded snapshot size. The review was scoped,
not a full security audit. The 51-file source manifest hash is
`7bd36b4a980dca65060643e9eff911dbe7abe38b95cb5e3d9ff5a4976726397b`.
The addition-only diff of the 18 launch-change files against the empty base has SHA-256
`2b4ae5ca5be21ba6c74157413fbeee637bce987f99ecb0577af1d9ef366bdfe4`.

This is a runnable development candidate, not completion of every Figma workflow: portable notes,
full collections management, configurable metadata columns, complete editing/compare, folder
organization and exposing Core extension/replacement in the window remain unfinished. The public
viewer decoder still runs in the GUI process. Only Linux is checked; other platforms remain unverified.

## Password generator and normalization — 2026-12-11

The Figma-to-Slint implementation is still in progress. The 2026-12-10 results below describe the
retained baseline, not a release verification of the current UI.

Targeted checks passed: four generator tests (alphabet filtering, entropy, dictionary properties and actual
generation inside an SPC strict scope), the worker-boundary NFKD compatibility test, the Unicode display-line regression and the async GUI-state test, including both
output-chooser failure paths.
The real Slint components were rendered with synthetic images at 1360 × 1280 and 1060 × 800.
These renders check layout, not native interaction or all Figma feature behavior. The current
source passed `cargo check --offline -j 1`, `cargo clippy --offline -j 1 --bin stegocode -- -D warnings`
and `cargo build --offline -j 1 --bin stegocode`. No coverage instrumentation was used.

Independent read-only review found a popup-close lifecycle defect, stale generator/output state
and incorrect scalar-by-scalar Unicode display. The lifecycle and invalidation were corrected;
text is now shaped as lines. Follow-up static review confirmed those fixes. Display copies are
explicitly outside individual SPC page guarantees.

The normalization runtime was unchanged: both directions already call `Password::new`, which
uses SPC's NFKD writer. The crates.io registry reported SPC 0.4.1 as the latest stable, non-yanked
version on this check; its checksum matches Cargo.lock. No dependency upgrade was necessary.

The current intermediate Linux executable is `target/debug/stegocode`, SHA-256
`1c2565bc676aa807b8402e4bef7d4126fa46c2b96d9e184898ccff625bd04d1f`. Its existence does not establish completion of every Figma workflow.

The scope consists of the password generator, fields, entry/actions, workspace wiring, worker
password adapter, Slint form and text field, EFF wordlist and desktop guide. Its addition-only
diff against an empty base has SHA-256 `56b8253cd72cbe482e3e00c3c8ec383fd5b0a1221613cfa2f5dde57d1c395983`. The repository has no local commit yet.

## Linux desktop check — 2026-12-10

Platform: Linux x86-64. Toolchain: Rust 1.100.1. The UI uses Slint 1.19.1 and the worker
uses secret-protection-core 0.4.1. Stego Core was clean at
`36c96f79413c68cd19d9b9b5b8433ddfeb21ecf9`.

| Check | Result and scope |
| --- | --- |
| `cargo fmt --check` | Passed. |
| `cargo build --locked --bins --examples -j 1` | Passed; the executable is `target/debug/stegocode`. |
| `cargo test --locked --bin stegocode -j 1` | 15 passed, none failed or ignored. |
| `cargo clippy --locked --all-targets -j 1 -- -D warnings` | Passed without warnings. |
| `check_native` example | All four modes wrote and recovered a public binary fixture through the real isolated worker. Decoy recovery also passed. |
| `check_layout` example | Rendered nine 1060 × 800 screenshots: three themes, each in list, preview and Advanced. |
| Native GUI launch | Started with a synthetic JPEG and produced no startup error before an intentional 15-second termination. Readiness was tested separately through the worker example. |

The native example uses a synthetic 1024 × 1024 JPEG, a 32-byte binary secret and a 2,048-byte
decoy. It checks file input, main recovery, decoy recovery and refusal to overwrite an existing
output directory. These operations used the default work factors and one carrier. Their successful
run preceded the final GUI-event fixes; the embedding and recovery implementations were unchanged.

The unit checks compare the public-placeholder capacity calculation with real content across all
four modes, both ordinary splitting and a 2-of-3 threshold, and a UTF-8 filename. They also check
oversized input refusal and carrier identity after reopening a file. GUI-state tests cover both
orders of capacity replies, returning from Read to Hide after the debounce expires, stale output
choosers, an explicit threshold after carrier removal, the 16-carrier limit, and routing independent
PIM and memory values to the two passwords. The last check validates routing, not an additional
high-cost KDF run.

Screenshot checks render the production `.slint` files using the software renderer. They establish
layout, not native keyboard, accessibility or file-dialog behavior. The test data contains no
personal images, passwords or recovery material.

## Reviewed snapshot

The source manifest contains 26 files: every file below `src/`, `ui/` and `examples/`, plus
`Cargo.toml`, `Cargo.lock` and `rust-toolchain.toml`. Sort relative paths and hash each file, then
hash the UTF-8 lines `SHA256  relative-path\n`:

```text
09643256a1d961f7f7329517f5fe8dcd8ec6fbd8d84998d5788e371793ee70d8
```

The addition-only unified diff against an empty base has SHA-256
`d08da2b4d03dcb1156b9b3de5baa61e8c211b327310d740d3113fdc0b59fa21b`.
This repository has no local commit yet. The Linux executable is 78,979,768 bytes; its SHA-256 is:

```text
6bc4d4515052f9659fd2007b39ce450875ff1dd74eb253f0d51bcbeb60936bb4
```

Independent AI review found four state-management defects: a per-photo answer could erase a
completed fit result; returning to Hide could leave capacity pending; removing a carrier could
leave an impossible threshold; and changing the operation during the output dialog could change
what was saved. All four were corrected and received static follow-up and deterministic regression
checks. This was a scoped implementation review, not a full security audit or an independent human
audit.

## Unchecked boundaries

Windows, macOS, Android and iOS were not built or run in this check. Real keyboard/IME input,
screen-reader behavior, native file-dialog interaction and a new end-to-end threshold recovery
were not exercised. The existing photo preview decoder still runs in the GUI process, and these
checks do not establish a memory bound for malicious image dimensions or isolate every parser.
The current memory requirements are summarized in [Passwords and protection](../../README.md#passwords-and-protection).

Line coverage has not been measured for this unreleased prototype. Its first measurement is due
with the first release; these checks used no coverage instrumentation.
