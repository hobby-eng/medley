# AI image models for Medley: generation, photo tools, runtimes and MCP

Research date: 2026-12-12. Scope: which image AI models are popular now, what each needs (key,
subscription, GPU, licence), and how Medley (Rust + Slint, MIT OR Apache-2.0, Linux, Windows and
macOS) could offer them as optional features: never required, never while StegoCode is open.

How to read this file:

- Every fact was checked on **2026-12-12** from the linked page, unless marked otherwise. The
  source list in §10 repeats each link with its check date.
- **gap** marks a fact that could not be confirmed. Nothing was guessed to fill a gap.
- Prices are list prices in US dollars on 2026-12-12. They change often.
- "VRAM" is graphics-card memory. "ONNX" is the common model file format that rten, tract and
  ONNX Runtime read.
- The "Laptop CPU" column is an **estimate** from model size and type, not a measurement. No
  laptop benchmark from a primary source was found (gap). The only CPU timings found are Immich's,
  taken on a desktop Ryzen 7800X3D (§4.7).
- Sites that refused automated reads: docs.midjourney.com and updates.midjourney.com (Midjourney
  facts come through a search index and are marked so), ort.pyke.io (the same docs were read in
  the ort GitHub repository), lib.rs (docs.rs used instead).
- Nothing was downloaded, installed or built. Nothing here is legal advice.

## 1. Summary tables

### 1a. Generation and editing

| Model (maker)                                                                                                                     | Good at                                                                                                           | Where                          | Licence                                                                      | Size and hardware                                                     | API price per image                                                                 |
| --------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- | ------------------------------ | ---------------------------------------------------------------------------- | --------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| GPT Image 2, 2.5 and 2.6, Flare and Sunburst (OpenAI)                                                                             | First on both public leaderboards (Arena, Artificial Analysis); masks, reference images, SVG and GIF output (2.6) | Cloud only                     | Proprietary                                                                  | none local                                                            | gpt-image-2 at 1024²: low $0.006, medium $0.053, high $0.211                        |
| Nano Banana 3, 2.1, 2, 2 Lite, Pro (Google Gemini)                                                                                | Generation and conversational editing, text in images, up to 8K and transparency (NB3)                            | Cloud only                     | Proprietary, SynthID watermark                                               | none local                                                            | NB3, 2.1 and 2 Lite $0.0336 at 1K; NB2 $0.067; Pro $0.134; batch half; no free tier |
| FLUX 3.1 Image (Black Forest Labs)                                                                                                | Generation and editing; Quality tier for typography                                                               | Cloud only                     | Proprietary                                                                  | none local                                                            | 1K: Fast $0.015, Quality $0.03 (half price until 17 Dec)                            |
| FLUX 3 Image Klein (BFL)                                                                                                          | Generation, editing, up to 10 references, layout boxes                                                            | Local or cloud                 | FLUX Kommunity: non-commercial, plus commercial outputs under US$5M revenue  | 5.6B; 11.2 GB BF16, 5.6 GB FP8; INT8 build on 8 GB GPUs               | $0.009 at 1K                                                                        |
| FLUX.2 [klein] 4B (BFL)                                                                                                           | Generation, editing, multi-reference in 4 steps                                                                   | Local or cloud                 | **Apache 2.0**                                                               | 4B; about 13 GB VRAM                                                  | $0.014 first megapixel                                                              |
| FLUX.2 [dev] 32B, FLUX.2 [klein] 9B (BFL)                                                                                         | Same family, bigger                                                                                               | Local                          | FLUX Non-Commercial                                                          | 32B (RTX 4090/5090 with 4-bit); 9B about 29 GB VRAM                   | none for dev                                                                        |
| SDXL 1.0 (Stability AI)                                                                                                           | Older general generation model                                                                                    | Local                          | CreativeML Open RAIL++-M                                                     | 3B base; 8 GB VRAM minimum (InvokeAI)                                 | gap                                                                                 |
| SD 3.5 Large and Medium (Stability AI)                                                                                            | Still Stability's newest image suite                                                                              | Local                          | Stability Community: free under US$1M revenue                                | 8.1B and 2.5B; Medium 9.9 GB VRAM without text encoders               | gap                                                                                 |
| Qwen-Image, Qwen-Image-Edit-2511, Qwen-Image-2512 (Alibaba Qwen)                                                                  | Text rendering, editing by instruction, group-photo consistency                                                   | Local                          | **Apache 2.0**                                                               | 20B (about 40 GB at BF16 by arithmetic); official VRAM figure gap     | none                                                                                |
| Qwen-Image-2.1 and 2.1-Turbo (Alibaba Qwen)                                                                                       | Best open model on Arena for generation and editing; RGBA, native 2K                                              | Local                          | Qwen Research Licence, **non-commercial**                                    | 7B plus an 8B Qwen3-VL text encoder; 16 GB VRAM minimum (InvokeAI)    | none                                                                                |
| Qwen-Image 3.0 (Alibaba Model Studio)                                                                                             | Generation from text and images                                                                                   | Cloud only                     | Proprietary                                                                  | none local                                                            | $0.03 at 1K and 2K (Singapore)                                                      |
| Z-Image-Turbo and Z-Image (Alibaba Tongyi)                                                                                        | Photoreal, English and Chinese text, 8 steps                                                                      | Local                          | **Apache 2.0**                                                               | 6B; 16 GB VRAM (card), 8 GB minimum (InvokeAI)                        | none                                                                                |
| HiDream-O1-Image (HiDream)                                                                                                        | Generation, editing, long text                                                                                    | Local                          | **MIT**                                                                      | 8B; official code needs a CUDA GPU                                    | none                                                                                |
| Ideogram 4.6, 4.5, 4.0, 3.0                                                                                                       | Design, typography, transparent backgrounds                                                                       | Cloud only                     | Proprietary                                                                  | none local                                                            | $0.008 to $0.22 at 1K/2K by speed tier                                              |
| Ideogram 4.6 dev                                                                                                                  | Generation and editing, text                                                                                      | Local (gated)                  | Ideogram 4.6 Non-Commercial: also commercial under US$1M revenue; no hosting | 9.3B; 38 GB bf16, 21 GB fp8, 14 GB nf4; fp8 and nf4 fit one 24 GB GPU | none                                                                                |
| Seedream 5.5 (ByteDance)                                                                                                          | Generation and editing                                                                                            | Cloud only (BytePlus ModelArk) | Proprietary                                                                  | none local                                                            | $0.020 up to about 2.6 MP, plus $0.008 per input image                              |
| Midjourney V8 series                                                                                                              | Web app                                                                                                           | Cloud only                     | Proprietary                                                                  | none local                                                            | Subscription; **no API**, automation prohibited (search index)                      |
| MiniMax H3-Image                                                                                                                  | 16 MP generation and editing                                                                                      | Local or cloud                 | MiniMax-H3-Image Community Licence (terms gap)                               | 33.1B; 66 GB transformer plus 67 GB text encoder files                | gap                                                                                 |
| Other cloud leaders: MAI-Image 2.7 (Microsoft), Grok Imagine Image 2.0, Kling Image 4.0, Reve 2.1, Muse Image (Meta), Canva Craft | Top 20 of the arenas                                                                                              | Cloud only                     | Proprietary                                                                  | none local                                                            | $10 to $63 per 1,000 images per Artificial Analysis; maker pages not checked (gap)  |

CPU at all: stable-diffusion.cpp runs on a plain CPU and supports SDXL, SD 3.5, FLUX.1 and FLUX.2,
Qwen-Image and Qwen-Image-Edit, Z-Image, HiDream-O1 and Ideogram 4.6 dev; ComfyUI has a `--cpu`
mode it marks as slow; Qwen-Image's example code falls back to float32 on CPU. No primary source
gives CPU timings (gap). For models of 4B parameters and more, CPU generation on a laptop is
expected to be impractical (estimate). FLUX 3 Image Klein and MiniMax H3-Image on CPU: not
confirmed (gap). The cloud models run only on the provider's servers.

### 1b. Practical photo tools

Laptop CPU column: **yes** = small model, a few seconds per photo expected; **slow** = works but
large; **no** = needs a big GPU. All estimates (see the note at the top).

| Task                           | Model                                       | Licence                                                                                                      | Size                               | ONNX                          | Laptop CPU                 |
| ------------------------------ | ------------------------------------------- | ------------------------------------------------------------------------------------------------------------ | ---------------------------------- | ----------------------------- | -------------------------- |
| Upscale                        | realesr-general-x4v3                        | BSD-3-Clause                                                                                                 | 5.0 MB ONNX                        | Community export              | yes                        |
| Upscale                        | RealESRGAN_x4plus                           | BSD-3-Clause                                                                                                 | 69.9 MB ONNX                       | Community export              | slow on big photos (tiled) |
| Upscale                        | RealPLKSR 2× and 4×                         | MIT weights                                                                                                  | gap                                | Yes, packaged by darktable    | yes                        |
| Upscale                        | Swin2SR real-world 4×                       | Apache 2.0                                                                                                   | about 72 MB ONNX                   | Yes (onnx-community)          | slow                       |
| Upscale                        | 4x-UltraSharp                               | **CC BY-NC-SA 4.0**                                                                                          | 69.9 MB ONNX                       | Community export              | avoid (non-commercial)     |
| Upscale                        | SeedVR2 3B and 7B                           | Apache 2.0 (repo)                                                                                            | One H100 80 GB for 720p video      | No                            | no                         |
| Background removal             | BiRefNet lite (Swin-T)                      | MIT                                                                                                          | 44.4M parameters, 214 MB ONNX      | Yes, official release         | yes                        |
| Background removal             | BiRefNet general                            | MIT                                                                                                          | 0.2B, 928 MB ONNX                  | Yes, official release         | slow                       |
| Background removal             | RMBG-1.4, RMBG-2.0 (BRIA)                   | **Non-commercial** (CC BY-NC)                                                                                | 44.1M, 0.2B                        | Yes                           | avoid                      |
| Background removal             | BEN2 base                                   | MIT                                                                                                          | 94.6M                              | Tagged ONNX                   | yes                        |
| Select an object               | SAM 2.1 tiny, small, base+, large           | Apache 2.0                                                                                                   | 38.9M to 224.4M                    | Yes, packaged by darktable    | tiny and small yes         |
| Select an object               | SAM 3                                       | SAM License, gated download                                                                                  | 848M                               | gap                           | no                         |
| Object removal                 | MI-GAN 512                                  | MIT code and MIT weights                                                                                     | 28 to 30 MB ONNX                   | Yes, official script and file | yes                        |
| Object removal                 | LaMa (big-lama)                             | Apache 2.0                                                                                                   | 208 MB ONNX, fixed 512×512         | Yes (Carve/LaMa-ONNX)         | yes at 512 px              |
| Face restoration               | GFPGAN 1.4                                  | Apache 2.0 **plus** code derived from NVIDIA's non-commercial StyleGAN2 and from CC BY-NC-SA DFDNet: unclear | 340 MB ONNX                        | Yes (FaceFusion)              | yes                        |
| Face restoration               | CodeFormer                                  | NTU S-Lab, **non-commercial**                                                                                | 377 MB ONNX                        | Yes (FaceFusion)              | avoid                      |
| Face restoration               | GPEN                                        | No licence file found (gap); author cites commercial issues                                                  | 76 to 286 MB ONNX                  | Yes (FaceFusion)              | unclear                    |
| Face restoration               | RestoreFormer++                             | Apache 2.0 repo; weights licence gap                                                                         | gap                                | gap                           | gap                        |
| Colourise                      | DDColor (tiny, paper, modelscope, artistic) | Apache 2.0                                                                                                   | 980 MB ONNX (large); tiny size gap | Official export script        | tiny likely; large slow    |
| Colourise                      | DeOldify                                    | MIT code and weights; archived 2024                                                                          | 255 to 873 MB ONNX                 | Yes (FaceFusion)              | slow                       |
| Denoise, deblur                | NAFNet                                      | MIT (plus Apache 2.0 BasicSR parts)                                                                          | gap                                | Yes, packaged by darktable    | yes                        |
| Denoise                        | SCUNet                                      | Apache 2.0                                                                                                   | gap                                | gap                           | yes                        |
| Deblur, derain, denoise        | Restormer                                   | MIT                                                                                                          | gap                                | gap                           | slow at full size          |
| Search by text, similar photos | SigLIP 2 ViT-B/16 and B/32                  | Apache 2.0                                                                                                   | About 0.4B with text tower         | Yes (Immich exports)          | yes                        |
| Search by text                 | CLIP ViT-B/32 (OpenAI)                      | MIT repo; model card puts any deployed use out of scope                                                      | small                              | Yes (Immich exports)          | yes                        |
| Search by text                 | MobileCLIP2 (Apple)                         | Weights **research only**                                                                                    | 11.4M to 321.6M image tower        | gap                           | avoid                      |
| Captions, OCR, detection       | Florence-2 base and large                   | MIT                                                                                                          | 0.23B and 0.77B                    | Yes (onnx-community)          | base yes                   |
| Tags                           | RAM++                                       | Apache 2.0 (code and weights tag)                                                                            | 3.49 GB repository                 | gap                           | slow                       |
| Captions, questions            | Moondream2                                  | Apache 2.0                                                                                                   | 1.9B                               | GGUF repo exists              | slow                       |

### 1c. Ways to run them

| Route                                 | What it is                                                                          | Licence                                         | Hardware                                      | Fit for Medley                                             |
| ------------------------------------- | ----------------------------------------------------------------------------------- | ----------------------------------------------- | --------------------------------------------- | ---------------------------------------------------------- |
| rten                                  | Pure-Rust ONNX runtime                                                              | MIT OR Apache-2.0                               | CPU only (AVX2, AVX-512, NEON)                | Already chosen for faces; best for small photo tools       |
| tract                                 | Pure-Rust ONNX and NNEF runtime                                                     | MIT OR Apache-2.0                               | CPU, Metal, CUDA                              | Alternative to rten                                        |
| ort                                   | Rust wrapper of Microsoft ONNX Runtime (C++)                                        | MIT OR Apache-2.0                               | CPU, CUDA, TensorRT, DirectML, CoreML, WebGPU | GPU speed-up later, at the cost of a native library        |
| candle                                | Hugging Face ML framework in Rust                                                   | MIT OR Apache-2.0                               | CPU, CUDA, Metal                              | Has SD, SD3, FLUX, CLIP, SigLIP examples; heavy for Medley |
| burn                                  | Rust deep-learning framework                                                        | MIT OR Apache-2.0                               | CUDA, ROCm, Metal, Vulkan, WebGPU, CPU        | ONNX import is limited                                     |
| stable-diffusion.cpp (+ diffusion-rs) | C/C++ diffusion engine                                                              | MIT                                             | CPU, CUDA, Vulkan, Metal, OpenCL, SYCL        | Possible later; C++ build per OS                           |
| User's own app                        | ComfyUI, A1111, Forge, Draw Things, InvokeAI, sd-server                             | GPL or AGPL or Apache (the app's, not Medley's) | The user's GPU                                | Best route for generation                                  |
| Cloud key                             | OpenAI, Gemini, BFL, Ideogram, Stability, BytePlus, Alibaba, fal, Replicate         | Paid per image                                  | None local                                    | Optional; photos leave the machine                         |
| MCP                                   | Official servers from BFL, Ideogram, fal, Replicate, MiniMax, Hugging Face, ComfyUI | Each vendor's                                   | None in Medley                                | Pairs with Medley as an MCP server (TODO.md item 99)       |

## 2. Recommendation for Medley

The best fit is small, permissive and offline: the photo tools in §1b, run by rten, each one an
optional download. Generation models are too big to ship or to run on a laptop CPU, so Medley
should only connect to them: through an app the user already runs, a cloud key the user supplies,
or the user's own assistant over MCP.

### 2.1 Offline tools on rten (first)

Medley has already chosen rten for its face models (YuNet and SFace). rten 0.27 made plain `.onnx` the recommended format
(the `.rten` format is deprecated), it runs on CPU on all three systems, and it reads f32 and int8
models. That matches Medley's CPU-only Slint software renderer: no GPU driver to support.

Suggested first set, all under MIT, Apache 2.0 or BSD:

| Feature                                          | Default model                                  | Better quality, larger                       | Why                                                                                                            |
| ------------------------------------------------ | ---------------------------------------------- | -------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| Search by words, similar photos, tag suggestions | SigLIP 2 ViT-B/16 or ViT-B/32-256 (Apache 2.0) | SigLIP 2 SO400M                              | Immich ships the same models as ONNX; good recall for its cost in Immich's table, about 3 GB peak memory there |
| Remove background                                | BiRefNet lite (MIT, 214 MB)                    | BiRefNet general (MIT, 928 MB)               | Permissive, official ONNX files; avoid BRIA RMBG (non-commercial)                                              |
| Remove an object                                 | MI-GAN (MIT, about 28 MB)                      | LaMa big-lama (Apache 2.0, 208 MB)           | Both have ONNX files; both work at 512 px, so crop around the mask                                             |
| Click to select an object                        | SAM 2.1 tiny or small (Apache 2.0)             | SAM 2.1 base+                                | Gives the mask for removal and background tools; darktable ships it                                            |
| Upscale                                          | realesr-general-x4v3 (BSD-3, 5 MB)             | RealESRGAN_x4plus (70 MB) or RealPLKSR (MIT) | Tiny default; tile large photos                                                                                |
| Denoise, deblur                                  | NAFNet SIDD and GoPro (MIT)                    | SCUNet (Apache 2.0)                          | darktable uses NAFNet for denoise                                                                              |
| Colourise old photos                             | DDColor tiny (Apache 2.0)                      | DDColor paper (980 MB ONNX)                  | Official ONNX export script                                                                                    |
| Captions and text in photos                      | Florence-2 base (MIT, 0.23B)                   | Florence-2 large                             | Later; encoder-decoder, needs a generation loop                                                                |

Rules that fit Medley's existing decisions:

- Download on the owner's click only, through the planned downloads module (TODO.md item 97: ureq,
  rustls, signature or checksum). Show the model's licence and size before the download.
- No model loads, runs or downloads while StegoCode is open, same as faces.
- Default set: only weights whose licence allows any use. darktable's own model pipeline uses a
  similar rule: GPL-compatible weights only, no proprietary or non-commercial models, photo-editing
  tasks only, and no model designed to generate or manipulate human likenesses
  ([darktable-ai](https://github.com/darktable-org/darktable-ai)).
- Face restoration: postpone. No clean option was found: CodeFormer is non-commercial, GFPGAN
  mixes in non-commercial-derived code, GPEN has no licence file. If the owner wants it, offer it
  the way TODO.md item 24 decided for non-commercial face weights: a separate download under its own
  licence, off by default.
- Every model needs a load test in rten before it is promised (operator coverage, f16 weights are
  upconverted to f32 at load, Swin attention). Not tested here (gap). rten's own examples already
  run CLIP, Segment Anything, Depth Anything, DETR, YOLO, TrOCR and RMBG-1.4.
- Later, if CPU speed is not enough for the bigger models, ort with DirectML (Windows), CoreML
  (macOS) or CUDA could become an optional second backend. It brings ONNX Runtime, a C++ library,
  into the bundle.

### 2.2 Generation and AI editing (second, connect only)

Do not embed a generation model. Offer two connectors, both optional and off by default:

1. **An app the user already runs on this computer**, loopback only by default:
   - One client for the A1111-style API (`/sdapi/v1/txt2img`, `/sdapi/v1/img2img`) covers
     AUTOMATIC1111, Forge, stable-diffusion.cpp's `sd-server` and, per third-party docs, Draw
     Things.
   - One client for the OpenAI-style images API (`/v1/images/generations`, `/v1/images/edits`)
     covers OpenAI's cloud and `sd-server` locally.
   - ComfyUI (`/prompt` with a workflow file, port 8188) and InvokeAI (`/api/v1/queue/...` with a
     graph and a bearer token, port 9090) need their own clients: later.
   - Models to name in Medley's docs for local use, permissive ones first: FLUX.2 [klein] 4B
     (Apache 2.0, about 13 GB VRAM), Z-Image-Turbo (Apache 2.0, 6B), Qwen-Image-Edit-2511
     (Apache 2.0, 20B, a large GPU).
2. **A cloud service with the user's own key**, stored in the system keyring as TODO.md item 99 plans for
   the Claude key. The cheapest good options on 2026-12-12: Google Nano Banana 2 Lite, 2.1 or 3
   ($0.0336 per 1K image), OpenAI gpt-image-2 low quality ($0.006 at 1024²), FLUX 3.1 Image Fast
   ($0.015 list), Seedream 5.5 ($0.020). Before each request Medley shows which photo leaves the
   machine. Each provider's data-use terms were not researched (gap).

For album and music covers with lettering, the makers themselves name text rendering as a strength
of Nano Banana 2.1 and Pro, FLUX 3.1 Image Quality, Qwen-Image-2.1, Z-Image-Turbo, HiDream-O1,
FLUX 3 Image Klein and Ideogram 4.6 dev.

### 2.3 MCP (third, no keys in Medley)

Medley will be a local MCP server (TODO.md item 99). The user's assistant can then use Medley's tools
next to an official image server: BFL (`https://mcp.bfl.ai`), Ideogram
(`https://mcp.ideogram.ai/mcp`), fal, Replicate, MiniMax or ComfyUI's own `comfy-mcp`. Medley then
holds no image keys; the assistant moves the image between the two servers. Every write back into
the library is previewed and confirmed, as TODO.md item 99 already requires.

### 2.4 Not recommended now

- Embedding stable-diffusion.cpp through diffusion-rs: a C++ build per system, GPU backends with
  known linking problems, multi-gigabyte models, and CPU generation too slow for laptops
  (estimate).
- Midjourney: no API, and its docs prohibit automating the bot (search index).
- Non-commercial weights as defaults: RMBG-1.4 and 2.0, CodeFormer, UltraSharp, MobileCLIP2,
  Qwen-Image-2.1, FLUX.2 [dev] and [klein] 9B.

## 3. Generation and editing models in detail

### 3.1 OpenAI GPT Image

- Current models on the pricing page: `gpt-image-2.6-sunburst`, `gpt-image-2.6-flare`,
  `gpt-image-2.5-sunburst`, `gpt-image-2.5-flare`, `gpt-image-2`. All bill per token: $5 per
  million text input tokens, $8 image input, $30 image output; batch is half
  ([pricing](https://developers.openai.com/api/docs/pricing)).
- Sunburst is meant for edits where precision matters most; Flare for fast, high-quality
  everyday generation. 2.6 adds complexity control, markup-guided edits, SVG
  and animated GIF output. Masks are supported but prompt-based, so the edit may not follow the
  mask exactly. Neither edge may exceed 3840 px; total pixels 655,360 to 8,294,400
  ([image generation guide](https://developers.openai.com/api/docs/guides/image-generation)).
- Per-image table in the guide for gpt-image-2 at 1024×1024: low $0.006, medium $0.053, high
  $0.211. The guide gives no table for 2.5 and 2.6 and points to its calculator. Artificial
  Analysis lists 2.6 Sunburst at maximum quality at $210.72 per 1,000 images; Arena's median cost
  per image is $0.02 (2.6 Flare) to $0.05 (2.6 Sunburst).
- All GPT Image models older than `gpt-image-2` are shut down; GPT Image 1 shut down on
  2026-10-23.
- Cloud only, API key. No official OpenAI image MCP server found; several community ones (§8).

### 3.2 Google Nano Banana (Gemini image models)

From the [pricing page](https://aistudio.google.com/docs/pricing) and the
[image generation docs](https://aistudio.google.com/docs/image-generation):

| Name                 | Model id                      | Best for                                                                                   | Max   | Standard price                                | Batch      |
| -------------------- | ----------------------------- | ------------------------------------------------------------------------------------------ | ----- | --------------------------------------------- | ---------- |
| Nano Banana 3        | `gemini-nano-banana-3`        | Newest; generation, editing, transparency, layer splitting, object segmentation, upscaling | 8K    | 1K $0.0336, 2K $0.0504, 4K $0.113, 8K $0.3402 | half       |
| Nano Banana 2.1      | `gemini-nano-banana-2.1`      | Fast, cheap, strong text rendering, multi-turn editing                                     | 4K    | 1K $0.0336, 2K $0.0504, 4K $0.113             | half       |
| Nano Banana 2        | `gemini-3.1-flash-image`      | Previous generation                                                                        | 4K    | 1K $0.067, 4K $0.151                          | not listed |
| Nano Banana 2 Lite   | `gemini-3.1-flash-lite-image` | Lowest cost; not for many references or multi-turn                                         | gap   | 1K $0.0336                                    | $0.0168    |
| Nano Banana Pro      | `gemini-3-pro-image`          | Complex instructions, brand consistency, high-fidelity text                                | gap   | 1K/2K $0.134, 4K $0.24                        | not listed |
| Nano Banana (legacy) | `gemini-2.5-flash-image`      | Deprecated; shuts down 2027-03-15                                                          | 1024² | $0.039                                        | $0.0195    |

- No free tier for any image model. Every image carries a SynthID watermark. Up to 14 reference
  images (which models: gap). Examples authenticate with a `GEMINI_API_KEY`.
- Cloud only. MCP: Google's `mcp-genmedia` (§8).

### 3.3 Black Forest Labs FLUX

- **FLUX 3.1 Image** (cloud): same price for generation and editing. 1K: Fast $0.015, Quality
  $0.03 (list); 4K: $0.11 and $0.28; half price until 17 December. BFL names Quality as the tier for
  typography and fine detail ([pricing](https://bfl.ai/pricing)).
- **FLUX 3 Image** (cloud): $0.048 at 1K, $0.607 at 4K.
- **FLUX 3 Image Klein** (open weights, released 2026-10-15): 5.6B image transformer plus a
  Qwen3-VL-4B text encoder. Generation, editing, up to 10 references, layout boxes, native 4K.
  Weights 11.2 GB BF16, 5.6 GB FP8; INT8 build runs on GeForce RTX GPUs with as little as 8 GB of
  VRAM through ComfyUI or Diffusers; under 9 s per 1 MP image on an RTX 4070. Peak memory with
  the reference code on a B200: 31 GB BF16, 26 GB FP8, 25 GB NVFP4. Licence: FLUX Kommunity
  License v1.0: non-commercial use, plus commercial use of the generated images by users with
  less than US$5M gross yearly revenue (affiliates included); not blanket permission for commercial fine-tuning
  or distribution. API $0.009 at 1K. CPU or Apple Silicon: not mentioned (gap)
  ([blog](https://bfl.ai/blog/flux-3-image-klein),
  [model card](https://huggingface.co/black-forest-labs/flux-3-image-klein)).
- **FLUX.2 [klein]** (2026-01-15): 4B and 9B, distilled to 4 steps, plus undistilled base
  versions. 4B and base 4B are **Apache 2.0**; 9B and base 9B are FLUX Non-Commercial. 4B fits
  in about 13 GB VRAM (RTX 3090/4070 and above); 9B about 29 GB. FP8 uses up to 40 % less VRAM, NVFP4
  up to 55 % less ([blog](https://bfl.ai/blog/flux2-klein-towards-interactive-visual-intelligence),
  [4B card](https://huggingface.co/black-forest-labs/FLUX.2-klein-4B),
  [9B card](https://huggingface.co/black-forest-labs/FLUX.2-klein-9B)). API per megapixel: 4B
  $0.014 first MP.
- **FLUX.2 [dev]**: 32B, FLUX Non-Commercial (outputs may be used commercially), meant for RTX
  4090/5090 with 4-bit quantisation ([card](https://huggingface.co/black-forest-labs/FLUX.2-dev)).
- **FLUX.1 [schnell]**: still Apache 2.0, 11.9B ([HF API](https://huggingface.co/api/models/black-forest-labs/FLUX.1-schnell)),
  but BFL's own index advises against FLUX.1 for new projects ([llms.txt](https://bfl.ai/llms.txt)).
- BFL API tools: Erase (mask object removal) $0.03 first MP, Deblur $0.03, Outpainting from $0.045.
- MCP: official `https://mcp.bfl.ai` (§8).

### 3.4 Stability AI (SDXL, SD 3.5)

- **SDXL 1.0**: CreativeML Open RAIL++-M, 3B base; the card shows ONNX Runtime and OpenVINO
  pipelines through Optimum and suggests CPU offload for small GPUs
  ([card](https://huggingface.co/stabilityai/stable-diffusion-xl-base-1.0)). InvokeAI lists 8 GB
  VRAM minimum.
- **SD 3.5**: Large 8.1B, Large Turbo (distilled), Medium 2.5B; released 22 October (Medium on 29
  October) 2024. Medium needs 9.9 GB of VRAM, text encoders not counted; Large's VRAM not
  stated (gap) ([announcement](https://stability.ai/news-updates/introducing-stable-diffusion-3-5),
  [Large card](https://huggingface.co/stabilityai/stable-diffusion-3.5-large)).
- Licence: Stability AI Community License, free for anyone under US$1M annual revenue; an
  Enterprise licence above that. The licence page lists Stable Audio 3.0, the SD 3.5 suite, SDXL
  Turbo and Stable Fast 3D, no newer image model ([licence](https://stability.ai/license)).
- API: 1 credit = $0.01 ([pricing](https://docs.stability.ai/pricing)). Since 2025-08-01: Remove
  Background, Erase, Inpaint, Search and Replace 5 credits each; Fast upscale 2, Conservative 40,
  Creative 60 ([price update](https://stability.ai/api-pricing-update-25)). Generation prices: gap
  (the pricing page shows only audio).
- MCP: no official server found; a community one states it is not affiliated with Stability (§8).

### 3.5 Qwen-Image family (Alibaba)

- Open weights on Hugging Face ([HF API](https://huggingface.co/api/models?author=Qwen&search=Qwen-Image&limit=50),
  [GitHub](https://github.com/QwenLM/Qwen-Image)):

| Repo                                  | Created            | Licence               |
| ------------------------------------- | ------------------ | --------------------- |
| Qwen-Image (20B MMDiT)                | 2025-08            | Apache 2.0            |
| Qwen-Image-Edit, Edit-2509, Edit-2511 | 2025-08 to 2025-12 | Apache 2.0            |
| Qwen-Image-Layered, Qwen-Image-2512   | 2025-12            | Apache 2.0            |
| Qwen-Image-2.1, 2.1-Turbo             | 2026-09, 2026-10   | Qwen Research Licence |

- Qwen-Image-Edit-2511: 20B, better character and group-photo consistency, built-in lighting and
  viewpoint effects ([card](https://huggingface.co/Qwen/Qwen-Image-Edit-2511)). Official VRAM:
  none given (gap); the README mentions a community tool claiming 4 GB VRAM with layer offload,
  and its example code falls back to float32 on CPU.
- **Qwen-Image-2.1** (2026-09-20): one model for generation and editing, native 2048×2048, RGBA
  output, up to 10 references, local edits by circles, masks or painted notes. 7B DiT plus a
  Qwen3-VL 8B text encoder. Runs on AMD, Apple Silicon (Turbo), Intel through OpenVINO
  ([README](https://raw.githubusercontent.com/QwenLM/Qwen-Image-2.1/main/README.md)). Licence: the
  Qwen Research Licence grants rights for non-commercial purposes only; any commercial use needs a
  separate commercial licence from Qwen ([licence](https://huggingface.co/Qwen/Qwen-Image-2.1/blob/main/LICENSE)).
- **Qwen-Image 2.0** (2026-02): no open weights on Hugging Face; reports disagree (gap). **Qwen-Image
  3.0**: cloud only on Alibaba Model Studio, $0.03 per 1K or 2K image in Singapore
  ([page](https://www.alibabacloud.com/help/en/model-studio/qwen-image-3-0)).
- Arena labels Qwen-Image-2.1 the best open model for generation (86 % of the leader's score) and
  editing (90 %).

### 3.6 Z-Image (Alibaba Tongyi)

- Z-Image-Turbo: Apache 2.0, 6B, 8 steps, English and Chinese text, fits consumer GPUs with
  16 GB VRAM; editing is a separate Z-Image-Edit model ([card](https://huggingface.co/Tongyi-MAI/Z-Image-Turbo)).
  Z-Image (base, 2026-01-23) is also Apache 2.0, 6.15B. Z-Image-Edit is not on Hugging Face (gap).
  InvokeAI lists 8 GB minimum; stable-diffusion.cpp supports Z-Image.

### 3.7 HiDream-O1-Image

- MIT, 8B (the Hub shows 9B), open since 2026-05-08. Generation up to 2048×2048 with long text,
  editing with one reference, subject-driven generation. The official code requires a CUDA GPU ([card](https://huggingface.co/HiDream-ai/HiDream-O1-Image)); stable-diffusion.cpp
  also supports it.

### 3.8 Ideogram

- API per image, by speed tier, 1K or 2K: Ideogram 4.6 generate $0.008 (very low) to $0.10 (high),
  with source images or precise edit up to $0.22; 4K doubles; Ideogram 3.0 $0.03 to $0.09.
  Transparent background, replace background, reframe, upscale (Topaz, per megapixel) and
  describe ($0.01) are also offered ([API pricing](https://ideogram.ai/features/api-pricing)).
- **Ideogram 4.6 dev** open weights (gated, benchmark dated 2026-12-09): 9.3B, editing and
  generation, text rendering. bf16 38 GB, fp8 21 GB, nf4 14 GB; fp8 or nf4 fits on a single 24
  GB GPU. Weights under the Ideogram 4.6 Non-Commercial licence: non-commercial use plus commercial use
  under US$1M revenue; no API or hosting without a separate agreement. Code Apache 2.0
  ([card](https://huggingface.co/ideogram-ai/ideogram-4.6-dev)). stable-diffusion.cpp announced
  day-0 support on 2026-12-10.
- MCP: official (§8).

### 3.9 Seedream (ByteDance)

- BytePlus ModelArk per image ([model pricing](https://docs.byteplus.com/docs/en/modelark/model-pricing.md)):
  `dola-seedream-5-5-261028` $0.020 up to about 2.6 MP, $0.035 up to 4.6 MP, $0.079 up to 8.3 MP,
  input images $0.008; Seedream 5.0 Pro $0.045 or $0.09; 5.0 Flash $0.018; 5.0 Lite $0.035; 4.5
  $0.04; 4.0 $0.03. Cloud only; no open weights found. No official MCP server found.

### 3.10 Midjourney

- docs.midjourney.com refused automated reads. Through the search index, Midjourney's docs say it
  offers no API for third-party apps or scripts and that automating the bot is prohibited by its
  terms. Plans start at $10 per month per third-party pages. Current
  default version (V8.1 or V8.2): gap. Medley cannot integrate it.

### 3.11 Other popular models

- **MiniMax H3-Image**: 33.1B DiT, up to 16 MP, editing with up to 16 references, 6 steps.
  Community Licence with a section on separate written authorisation; terms not read (gap)
  ([card](https://huggingface.co/MiniMaxAI/MiniMax-H3-Image)).
- **Ming-Image-0.2-Design** (InclusionAI): MIT, 6B, design and layers; validated on one CUDA GPU
  with 80 GiB VRAM ([card](https://huggingface.co/inclusionAI/Ming-Image-0.2-Design)). First open
  model on Artificial Analysis.
- Cloud only, top of the leaderboards: MAI-Image 2.7 and 2.7 Flash (Microsoft AI), Grok Imagine
  Image 2.0, Kling Image 4.0, Reve 2.1, Muse Image (Meta), Canva Craft. Artificial Analysis lists
  $10 to $63 per 1,000 images. Not checked on the makers' pages (gap).

### 3.12 Popularity snapshot

- Arena text-to-image, snapshot 2026-12-08 ([arena.ai](https://arena.ai/leaderboard/text-to-image)):
  1 GPT-Image-2.5 Sunburst, 2 GPT-Image-2.6 Sunburst, 3 GPT-Image-2.5 Flare, 4 GPT-Image-2,
  5 MAI-Image-2.7, 6 GPT-Image-2.6 Flare, 7 Nano Banana 3, 8 MAI-Image-2.6, 9 Grok Imagine Image
  2.0, 10 Nano Banana 2.1, 11 Reve 2.1, 12 Seedream 5.5. Best open: Qwen-Image-2.1.
- Arena image editing, same date ([arena.ai](https://arena.ai/leaderboard/image-edit)): GPT-Image-2.5
  Sunburst, 2.5 Flare, 2.6 Sunburst, Nano Banana 3, MAI-Image-2.7 lead. Best open: Qwen-Image-2.1.
- Artificial Analysis text-to-image ([leaderboard](https://artificialanalysis.ai/text-to-image/arena/leaderboard-text);
  no date shown, newest entries December 2026): GPT Image 2.6 Sunburst first; FLUX 3.1 Image 8th
  and 9th; best open weights Ming-Image-0.2-Design (1094), H3-Image (1065), Qwen-Image-2.1 (1046),
  FLUX 3 Image Klein (1038), Fibo 2.0 (1035), FLUX.2 [dev] (1000).

## 4. Practical photo tools in detail

### 4.1 Upscaling

- **Real-ESRGAN**: BSD-3-Clause. Models: RealESRGAN_x4plus (general), realesr-general-x4v3 (very
  small, with a denoise strength option), x4plus_anime_6B, x2plus. Portable ncnn-vulkan
  executables for Windows, Linux and macOS need a Vulkan GPU; latest model release v0.3.0
  ([GitHub](https://github.com/xinntao/Real-ESRGAN),
  [releases](https://github.com/xinntao/Real-ESRGAN/releases)). ONNX: community exports, BSD-3
  kept ([SceneWorks](https://huggingface.co/SceneWorks/real-esrgan-onnx), opset 17, tiles of
  512 px). Sizes from a community ONNX collection: x4plus 69.9 MB, realesr-general-x4 5.0 MB,
  SwinIR 55.2 MB, Swin2SR 72 to 73 MB ([baker76](https://huggingface.co/baker76/upscale-models),
  licences there not stated per model).
- **RealPLKSR**: MIT weights; darktable packages it as ONNX for its neural restore module,
  2× and 4×, fixed tile sizes ([card](https://huggingface.co/darktable-org/upscale-realplksr-onnx)).
- **Swin2SR real-world 4×**: Apache 2.0 ONNX ([onnx-community](https://huggingface.co/onnx-community/swin2SR-realworld-sr-x4-64-bsrgan-psnr-ONNX)).
- **4x-UltraSharp**: CC BY-NC-SA 4.0 ([card](https://huggingface.co/Kim2091/UltraSharp)); Upscayl
  bundles it. Upscayl itself is AGPL-3.0 and does not work with most integrated GPUs or CPUs
  ([GitHub](https://github.com/upscayl/upscayl)).
- **SeedVR2** (ByteDance): Apache 2.0, 3B and 7B, video restoration; one H100 80 GB for 720p
  ([GitHub](https://github.com/ByteDance-Seed/SeedVR)). Not for a laptop.
- No major new permissive real-world upscaler of 2026 was found; AMD's SESR (Apache 2.0, 2×,
  INT8 ONNX for Ryzen AI) is a small model from 2021 ([card](https://huggingface.co/amd/sesr)).

### 4.2 Background removal and object selection

- **BiRefNet**: MIT. Official ONNX files: general 928 MB, Swin-T lite 214 MB. Inference memory
  4.8 GB FP32 on GPU; 17 FPS at 1024² on an RTX 4090 (FP16). Variants: lite, lite-2K, HR,
  matting, portrait, dynamic (256 to 2304 px) ([GitHub](https://github.com/ZhengPeng7/BiRefNet),
  [releases](https://github.com/ZhengPeng7/BiRefNet/releases),
  [lite card](https://huggingface.co/ZhengPeng7/BiRefNet_lite)).
- **BRIA RMBG-2.0**: BiRefNet architecture, 0.2B, CC BY-NC 4.0, commercial use needs a BRIA
  agreement ([card](https://huggingface.co/briaai/RMBG-2.0)). **RMBG-1.4**: IS-Net based, 44.1M,
  non-commercial ([card](https://huggingface.co/briaai/RMBG-1.4)). rten's `rmbg` example uses
  RMBG-1.4, so Medley should not copy it as is.
- **BEN2** base: MIT, 94.6M; the full model is API only ([card](https://huggingface.co/PramaLLC/BEN2)).
- **rembg** (MIT, Python, ONNX Runtime): runs every local model on CPU; its default is
  `bria-rmbg` (1.02 GB, paid licence for commercial use); also offers U²-Net, IS-Net, BiRefNet
  variants and `ben3` (MIT but includes Meta's DINOv3 encoder under its own licence)
  ([GitHub](https://github.com/danielgatis/rembg)). U²-Net and IS-Net licences: not checked (gap).
- **SAM 2.1**: Apache 2.0; tiny 38.9M, small 46M, base+ 80.8M, large 224.4M
  ([GitHub](https://github.com/facebookresearch/sam2)). **SAM 3**: 848M, text prompts, SAM
  License, gated weights ([GitHub](https://github.com/facebookresearch/sam3)).

### 4.3 Object removal (inpainting)

- **LaMa**: Apache 2.0 ([licence](https://github.com/advimman/lama/blob/main/LICENSE)). ONNX
  `lama_fp32.onnx` 208 MB, input fixed at 512×512, opset 17 ([Carve/LaMa-ONNX](https://huggingface.co/Carve/LaMa-ONNX)).
- **MI-GAN** (Picsart, ICCV 2023): MIT code, MIT weights ([LICENSE-WEIGHTS](https://github.com/Picsart-AI-Research/MI-GAN/blob/main/LICENSE-WEIGHTS)),
  about ten times smaller and faster than earlier methods (its own claim); official ONNX pipeline script
  and file `migan_pipeline_v2.onnx` 28.1 MB ([GitHub](https://github.com/Picsart-AI-Research/MI-GAN),
  [files](https://huggingface.co/andraniksargsyan/migan/tree/main)).
- **IOPaint** (lama-cleaner): Apache 2.0, ran LaMa and plugins on CPU, GPU and Apple Silicon;
  archived 2025-08-13 ([GitHub](https://github.com/Sanster/IOPaint)).

### 4.4 Face restoration

- **GFPGAN** v1.2 to 1.4: listed as Apache 2.0, but its LICENSE also covers code modified from
  StyleGAN2 under the NVIDIA Source Code License-NC (non-commercial use only) and
  from DFDNet under CC BY-NC-SA 4.0, without saying which files ([LICENSE](https://github.com/TencentARC/GFPGAN/blob/master/LICENSE)).
  V1.2 (clean) needs no CUDA extensions ([GitHub](https://github.com/TencentARC/GFPGAN)).
- **CodeFormer**: use and redistribution for non-commercial purposes only ([LICENSE](https://github.com/sczhou/CodeFormer/blob/master/LICENSE)).
- **GPEN**: no LICENSE file (404); the author withdrew a model citing commercial issues
  ([GitHub](https://github.com/yangxy/GPEN)).
- **RestoreFormer++**: repo Apache 2.0; weights licence gap ([GitHub](https://github.com/wzhouxiff/RestoreFormerPlusPlus)).
- ONNX exports exist in FaceFusion's model set: gfpgan_1.4 340 MB, codeformer 377 MB, gpen_bfr_256
  75.8 MB, gpen_bfr_1024 285 MB ([files](https://huggingface.co/facefusion/models-3.0.0/tree/main)).

### 4.5 Colourisation

- **DDColor**: Apache 2.0, models tiny, paper, modelscope, artistic; official ONNX export script
  and ONNX Runtime notebook ([GitHub](https://github.com/piddnad/DDColor)). FaceFusion's
  `ddcolor.onnx` is 980 MB; the tiny model's size: gap.
- **DeOldify**: code and weights MIT; archived 2024-10-19; the project suggests a GPU with 4 GB+
  ([GitHub](https://github.com/jantic/DeOldify)). ONNX 255 to 873 MB (FaceFusion).

### 4.6 Denoise and deblur

- **NAFNet**: MIT (plus Apache 2.0 for the BasicSR part) ([LICENSE](https://github.com/megvii-research/NAFNet/blob/main/LICENSE));
  denoise (SIDD), deblur (GoPro, REDS), stereo super-resolution; reaches earlier best GoPro results
  at 8.4 % of their compute cost ([GitHub](https://github.com/megvii-research/NAFNet)).
- **SCUNet**: Apache 2.0, blind real-photo denoising ([GitHub](https://github.com/cszn/SCUNet)).
- **Restormer**: MIT; deraining, motion and defocus deblur, denoising ([GitHub](https://github.com/swz30/Restormer)).
- darktable's model pipeline packages NAFNet (denoise), NIND UNet (denoise), two RAW denoisers,
  BSRGAN and RealPLKSR (upscale), SAM 2.1 tiny, small and base+ (masks), SegNext (masks), and
  OpenCLIP RN101 (embeddings), all for ONNX ([darktable-ai](https://github.com/darktable-org/darktable-ai)).

### 4.7 Image understanding for tags and search

- **SigLIP 2**: Apache 2.0, zero-shot classification and image-text retrieval; base model about
  0.4B ([card](https://huggingface.co/google/siglip2-base-patch16-224)).
- **Immich** hosts ONNX exports of CLIP and SigLIP 2 with separate image and text encoders
  ([models](https://huggingface.co/api/models?author=immich-app&limit=100&sort=downloads)). Its
  table, measured without acceleration on a Ryzen 7800X3D, f32, English recall
  ([docs](https://docs.immich.app/features/searching)); the page does not say whether the time is
  for an image or a text query:

| Model                                    | Memory   | Time     | Recall  |
| ---------------------------------------- | -------- | -------- | ------- |
| ViT-B-32__openai                         | 1004 MiB | 2.26 ms  | 69.9 %  |
| ViT-B-32-SigLIP2-256__webli              | 3061 MiB | 3.31 ms  | 82.28 % |
| ViT-B-16-SigLIP2__webli                  | 3038 MiB | 5.81 ms  | 84.86 % |
| ViT-SO400M-16-SigLIP2-384__webli         | 3854 MiB | 56.57 ms | 85.99 % |
| nllb-clip-base-siglip__v1 (multilingual) | 4675 MiB | 15.17 ms | 80.16 % |

- **CLIP** (OpenAI): repo MIT ([GitHub](https://github.com/openai/CLIP)), but the model card calls any deployed use,
  commercial or not, "currently out of scope" ([model card](https://github.com/openai/CLIP/blob/main/model-card.md)).
- **MobileCLIP2**: code MIT, weights under the Apple ML Research Model terms, for
  non-commercial research only ([LICENSE_MODELS](https://github.com/apple/ml-mobileclip/blob/main/LICENSE_MODELS)).
- **Florence-2**: MIT; base 0.23B, large 0.77B; captions, detailed captions, OCR, object
  detection, region proposals ([card](https://huggingface.co/microsoft/Florence-2-base));
  ONNX for Transformers.js ([onnx-community](https://huggingface.co/onnx-community/Florence-2-base-ft)).
- **RAM++**: code Apache 2.0, weights repo tagged Apache 2.0 (3.49 GB); 4,585 common tags plus
  open-set tags ([GitHub](https://github.com/xinyu1205/recognize-anything),
  [weights](https://huggingface.co/api/models/xinyu1205/recognize-anything-plus-model)).
- **Moondream2**: Apache 2.0, 1.9B ([HF API](https://huggingface.co/api/models/vikhyatk/moondream2));
  Moondream 3 is tagged with a custom licence.

## 5. Rust runtimes

- **rten** 0.28.0 (2026-11-08): MIT OR Apache-2.0, Rust end to end, CPU only with AVX2,
  AVX-512, NEON and WebAssembly SIMD; most standard ONNX operators; f32 and int8; f16 partly (upconverted
  to f32 at load). 0.27.0 deprecated the `.rten` format; `.onnx` is now recommended; external
  model data can be embedded. Examples: CLIP, Segment Anything, Depth Anything, DETR, YOLO, TrOCR,
  DistilViT captions, DeepLab, RMBG ([GitHub](https://github.com/robertknight/rten),
  [changelog](https://github.com/robertknight/rten/blob/main/CHANGELOG.md),
  [examples](https://github.com/robertknight/rten/tree/main/crates/rten-examples)).
- **tract**: MIT OR Apache-2.0; ONNX (load), NNEF and TFLite; CPU (x86, ARM), Metal, CUDA,
  WebAssembly; examples include Stable Diffusion, SD3, SDXL and LLMs ([GitHub](https://github.com/sonos/tract)).
- **ort** 2.0.0-rc.15 wrapping ONNX Runtime 1.31.0: MIT OR Apache-2.0. Execution providers
  include CUDA, TensorRT, DirectML (Windows), CoreML (Apple) and experimental WebGPU; `load-dynamic`
  loads the ONNX Runtime library at run time. Experimental alternative backends `ort-tract` (pure
  Rust, CPU) and `ort-candle` keep the same API without ONNX Runtime ([GitHub](https://github.com/pykeio/ort),
  [execution providers](https://github.com/pykeio/ort/blob/main/docs/content/perf/execution-providers.mdx),
  [linking](https://github.com/pykeio/ort/blob/main/docs/content/setup/linking.mdx),
  [backends](https://github.com/pykeio/ort/blob/main/docs/content/backends/index.mdx)).
- **candle**: MIT OR Apache-2.0; CPU (MKL or Accelerate), CUDA, WebAssembly, Metal kernels.
  Examples: stable-diffusion (1.5, 2.1, SDXL, Turbo), stable-diffusion-3, flux, clip, siglip,
  mobileclip, blip, moondream, paligemma, dinov2, segment-anything, depth_anything_v2; ONNX
  through `candle-onnx` ([GitHub](https://github.com/huggingface/candle),
  [examples](https://github.com/huggingface/candle/tree/main/candle-examples/examples)).
- **burn** 0.22: MIT OR Apache-2.0; CubeCL backends for CUDA, ROCm, Metal, Vulkan, WebGPU and
  CPU, plus Flex in pure Rust. `burn-onnx` turns ONNX into Rust code, with a limited operator set
  ([GitHub](https://github.com/tracel-ai/burn)).
- **stable-diffusion.cpp**: MIT, pure C/C++. Images: SD 1.x, 2.x, SDXL, SD3 and 3.5, FLUX.1 and
  FLUX.2, Chroma, Qwen-Image and Qwen-Image-Edit, Z-Image, HiDream-O1, Ideogram 4.6 dev (day-0,
  2026-12-10). Backends: CPU (AVX, AVX2, AVX512), CUDA, Vulkan, Metal, OpenCL, SYCL. GGUF weights.
  Upscalers ESRGAN and others ([GitHub](https://github.com/leejet/stable-diffusion.cpp)). Official
  memory and CPU timing figures: none found (gap). Rust binding listed upstream: **diffusion-rs**
  (newfla), 0.1.20 of 2026-06-16; its README marks linking problems for Vulkan on Windows and ROCm
  on Linux ([ecosystem](https://github.com/leejet/stable-diffusion.cpp/blob/master/docs/ecosystem.md),
  [docs.rs](https://docs.rs/crate/diffusion-rs/latest)). diffusion-rs licence: gap.

## 6. Talking to an app the user already runs

| App                              | Licence                                              | Systems                                  | Default address                    | API                                                                                                                                    | Auth                                |
| -------------------------------- | ---------------------------------------------------- | ---------------------------------------- | ---------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------- |
| ComfyUI                          | GPL-3.0                                              | Windows, macOS (Desktop app), Linux      | 127.0.0.1:8188                     | `POST /prompt` (workflow JSON), `/history/{id}`, `/view`, `/upload/image`, `/object_info`, WebSocket `/ws`                             | None documented                     |
| AUTOMATIC1111                    | AGPL-3.0                                             | all                                      | 127.0.0.1:7860 in examples         | Start with `--api`; `/sdapi/v1/txt2img`; full list at `/docs`                                                                          | gap                                 |
| Forge                            | AGPL-3.0                                             | all                                      | as A1111                           | A1111 endpoints, working when last tested in 2024                                                                                      | gap                                 |
| Draw Things                      | App licence gap; engine and gRPC server code GPL-3.0 | macOS, iOS; Linux gRPC server for NVIDIA | 7860 HTTP (third-party), 7859 gRPC | HTTP server enabled in settings, `/sdapi/v1/txt2img` (third-party docs only)                                                           | gap                                 |
| InvokeAI                         | Apache 2.0                                           | Windows, macOS 14+, Linux                | localhost:9090                     | `POST /api/v1/queue/default/enqueue_batch` with a graph; poll `/api/v1/queue/default/i/{id}`; images at `/api/v1/images/i/{name}/full` | Bearer token; sign-in on by default |
| stable-diffusion.cpp `sd-server` | MIT                                                  | all                                      | 127.0.0.1:1234                     | `/v1/images/generations` and `/v1/images/edits` (OpenAI style), `/sdapi/v1/txt2img` and `img2img` (A1111 style), `/sdcpp/v1/...`       | Optional `--api-key`                |

Sources: ComfyUI [routes](https://docs.comfy.org/development/comfyui-server/comms_routes),
[startup flags](https://docs.comfy.org/development/comfyui-server/startup-flags.md) (`--cpu` runs everything on the CPU, marked slow) and [README](https://github.com/comfyanonymous/ComfyUI); A1111
[API wiki](https://github.com/AUTOMATIC1111/stable-diffusion-webui/wiki/API) and
[repo](https://github.com/AUTOMATIC1111/stable-diffusion-webui); [Forge](https://github.com/lllyasviel/stable-diffusion-webui-forge);
[draw-things-community](https://github.com/drawthingsai/draw-things-community) (the HTTP API has
no official docs that could be read: gap); InvokeAI [README](https://github.com/invoke-ai/InvokeAI)
and [workflow API guide](https://invoke.ai/development/guides/workflow-api/); sd-server
[README](https://github.com/leejet/stable-diffusion.cpp/tree/master/examples/server) and
[API reference](https://github.com/leejet/stable-diffusion.cpp/blob/master/examples/server/api.md).

Notes:

- InvokeAI's README lists minimum VRAM per family: SD 1.5 4 GB, SDXL 8 GB, FLUX.2 8 GB, Z-Image
  8 GB, FLUX.1 10 GB, FLUX.3 12 GB, Qwen-Image-2.1 16 GB, Krea-2 16 GB, Ideogram 4 24 GB,
  ERNIE-Image 24 GB. Its hosted platform shut down when the founding team joined Adobe; the open
  project continues. It can also call OpenAI, Gemini, Seedream and Alibaba Cloud.
- ComfyUI and InvokeAI need app-specific request bodies; A1111, Forge, sd-server and Draw Things
  share the A1111 style, so one Medley client can serve four apps.
- ComfyUI binds to 127.0.0.1 unless `--listen` is given; Medley should keep to loopback.

## 7. Cloud services that need only the user's key

| Provider             | Image models                                  | What the user needs                                | Notes                 |
| -------------------- | --------------------------------------------- | -------------------------------------------------- | --------------------- |
| OpenAI               | gpt-image-2, 2.5, 2.6                         | API key, paid account                              | Per-token billing     |
| Google Gemini API    | Nano Banana family                            | API key; billing (no free tier for image models)   | SynthID watermark     |
| Black Forest Labs    | FLUX 3.1, FLUX 3, FLUX 3 Klein, FLUX.2, tools | API key ([API docs](https://docs.bfl.ai/llms.txt)) | Also MCP with OAuth   |
| Ideogram             | Ideogram 3.0 to 4.6                           | API key; pay-as-you-go from $10                    | Also MCP with OAuth   |
| Stability AI         | SD 3.5, edit tools                            | API key; credits at $0.01                          | Generation prices gap |
| BytePlus ModelArk    | Seedream 4.0 to 5.5                           | Account and key (setup not checked: gap)           |                       |
| Alibaba Model Studio | Qwen-Image 3.0 and others                     | Account and key (setup not checked: gap)           |                       |
| fal, Replicate       | Many third-party models                       | API key or token                                   | Also MCP              |
| MiniMax              | image-01, H3-Image                            | API key                                            | Also MCP              |
| Midjourney           | none                                          | not possible                                       | No API                |

## 8. MCP servers

| Service                                    | Official?                                                                   | Address or package                                                                                                      | Auth                                     | Notes                                                                                                                                                                 |
| ------------------------------------------ | --------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Black Forest Labs (FLUX)                   | Yes                                                                         | `https://mcp.bfl.ai`, remote HTTP                                                                                       | OAuth, billed to the chosen organisation | `generate_image` (up to 8 in parallel, edits, references, masked inpainting, layout), variations, video ([docs](https://docs.bfl.ai/api_integration/mcp_integration)) |
| Ideogram                                   | Yes                                                                         | `https://mcp.ideogram.ai/mcp`, Streamable HTTP                                                                          | OAuth, workspace credits                 | Generate, edit, remix, upscale, reframe, remove or replace backgrounds, remove objects, vectorise, describe ([page](https://ideogram.ai/features/mcp/))               |
| Google Gemini image (Nano Banana)          | From Google Cloud, but marked as not an officially supported Google product | `mcp-genmedia` (Go), stdio or HTTP, Apache 2.0                                                                          | Vertex AI credentials (gcloud ADC)       | Also Imagen (deprecated), Veo, Lyria, TTS ([repo](https://github.com/GoogleCloudPlatform/vertex-ai-creative-studio/tree/main/experiments/mcp-genmedia))               |
| OpenAI GPT Image                           | None found                                                                  | Community servers only                                                                                                  | API key                                  | e.g. listings on mcpservers.org                                                                                                                                       |
| Stability AI                               | None found                                                                  | Community `mcp-server-stability-ai`, states no affiliation                                                              | API key                                  |                                                                                                                                                                       |
| Midjourney, Seedream, Qwen-Image (Alibaba) | None found                                                                  | Reach them through fal or Replicate                                                                                     |                                          |                                                                                                                                                                       |
| MiniMax                                    | Yes                                                                         | `minimax-mcp` (Python), `minimax-mcp-js`; stdio, SSE                                                                    | API key                                  | `text_to_image` with image-01 ([guide](https://platform.minimax.io/docs/guides/mcp-guide))                                                                            |
| fal                                        | Yes                                                                         | `https://mcp.fal.ai/mcp-relay`                                                                                          | OAuth                                    | Search models, check price, run jobs ([docs](https://fal.ai/docs/model-apis/mcp))                                                                                     |
| Replicate                                  | Yes                                                                         | `https://mcp.replicate.com` or `npx replicate-mcp`                                                                      | API token                                | Whole HTTP API as tools ([docs](https://replicate.com/docs/reference/mcp))                                                                                            |
| Hugging Face                               | Yes                                                                         | `https://huggingface.co/mcp`                                                                                            | HF account                               | Hub search, Jobs, Gradio Spaces as tools, e.g. image generation ([docs](https://huggingface.co/docs/hub/en/hf-mcp-server))                                            |
| ComfyUI                                    | Yes, beta                                                                   | `comfy-mcp` (stdio, drives a local ComfyUI; AGPL-3.0-or-later OR commercial); Comfy Cloud `https://cloud.comfy.org/mcp` | Local; cloud account                     | 43 tools: run workflows, fetch outputs, manage models ([repo](https://github.com/Comfy-Org/comfy-mcp))                                                                |
| Draw Things                                | None found                                                                  | Community `mcp-drawthings` (glama listing)                                                                              |                                          |                                                                                                                                                                       |
| Local photo tools                          | None official                                                               | Community rembg servers (holocode-ai/rembg-mcp, others); no upscaler or inpainting server found                         |                                          | Directory listings only, not reviewed                                                                                                                                 |

## 9. Gaps

- Laptop CPU speed of every photo tool: no primary benchmark; only Immich's desktop CPU table.
- Which of the recommended ONNX files load in rten (operator coverage): not tested.
- File sizes: RealPLKSR, NAFNet, SCUNet, Restormer, DDColor tiny ONNX.
- Licences: U²-Net and IS-Net weights, RestoreFormer++ weights, GPEN, diffusion-rs, MiniMax
  H3-Image Community Licence terms.
- VRAM: SD 3.5 Large, Qwen-Image 20B, HiDream-O1. CPU timings for any generation model in
  stable-diffusion.cpp. Whether stable-diffusion.cpp runs FLUX 3 Image Klein.
- Prices: Stability generation API; MAI-Image, Grok Imagine, Kling, Reve on their own pages.
- Midjourney: current default version and plan prices from Midjourney itself (site refused reads).
- Draw Things: official HTTP API documentation.
- Qwen-Image 2.0: whether weights were ever released.
- Data-use and retention terms of each cloud provider for uploaded photos: not researched.
- Nano Banana 2 Lite maximum resolution; which Gemini models accept 14 reference images.

## 10. Sources (all checked 2026-12-12)

| Source                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | Used for                                           |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------- |
| [arena.ai text-to-image](https://arena.ai/leaderboard/text-to-image), [image edit](https://arena.ai/leaderboard/image-edit)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Popularity, snapshot 2026-12-08                    |
| [Artificial Analysis text-to-image](https://artificialanalysis.ai/text-to-image/arena/leaderboard-text)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | Popularity, open-weights ranking, per-1,000 prices |
| [OpenAI pricing](https://developers.openai.com/api/docs/pricing), [image guide](https://developers.openai.com/api/docs/guides/image-generation)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | GPT Image models and prices                        |
| [Gemini pricing](https://aistudio.google.com/docs/pricing), [image docs](https://aistudio.google.com/docs/image-generation)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Nano Banana models and prices                      |
| [BFL pricing](https://bfl.ai/pricing), [llms.txt](https://bfl.ai/llms.txt), [FLUX 3 Image Klein blog](https://bfl.ai/blog/flux-3-image-klein), [model page](https://bfl.ai/models/flux-3-image-klein), [FLUX.2 klein blog](https://bfl.ai/blog/flux2-klein-towards-interactive-visual-intelligence), [MCP docs](https://docs.bfl.ai/api_integration/mcp_integration)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | FLUX                                               |
| HF cards: [flux-3-image-klein](https://huggingface.co/black-forest-labs/flux-3-image-klein), [collection](https://huggingface.co/collections/black-forest-labs/flux-3-image-klein), [FLUX.2-klein-4B](https://huggingface.co/black-forest-labs/FLUX.2-klein-4B), [FLUX.2-klein-9B](https://huggingface.co/black-forest-labs/FLUX.2-klein-9B), [FLUX.2-dev](https://huggingface.co/black-forest-labs/FLUX.2-dev), [FLUX.1-schnell API](https://huggingface.co/api/models/black-forest-labs/FLUX.1-schnell)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | FLUX licences and sizes                            |
| [Stability licence](https://stability.ai/license), [SD 3.5 announcement](https://stability.ai/news-updates/introducing-stable-diffusion-3-5), [SD 3.5 Medium](https://huggingface.co/stabilityai/stable-diffusion-3.5-medium), [SD 3.5 Large](https://huggingface.co/stabilityai/stable-diffusion-3.5-large), [SDXL](https://huggingface.co/stabilityai/stable-diffusion-xl-base-1.0), [pricing](https://docs.stability.ai/pricing), [price update](https://stability.ai/api-pricing-update-25)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | Stability                                          |
| [Qwen-Image GitHub](https://github.com/QwenLM/Qwen-Image), [Qwen HF list](https://huggingface.co/api/models?author=Qwen&search=Qwen-Image&limit=50), [Qwen-Image-2.1 README](https://raw.githubusercontent.com/QwenLM/Qwen-Image-2.1/main/README.md), [2.1 licence](https://huggingface.co/Qwen/Qwen-Image-2.1/blob/main/LICENSE), [Edit-2511](https://huggingface.co/Qwen/Qwen-Image-Edit-2511), [Qwen-Image 3.0](https://www.alibabacloud.com/help/en/model-studio/qwen-image-3-0)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | Qwen-Image                                         |
| [Z-Image-Turbo](https://huggingface.co/Tongyi-MAI/Z-Image-Turbo), [Tongyi list](https://huggingface.co/api/models?author=Tongyi-MAI&limit=50), [Z-Image API](https://huggingface.co/api/models/Tongyi-MAI/Z-Image)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | Z-Image                                            |
| [HiDream-O1-Image](https://huggingface.co/HiDream-ai/HiDream-O1-Image), [MiniMax-H3-Image](https://huggingface.co/MiniMaxAI/MiniMax-H3-Image), [Ming-Image-0.2-Design](https://huggingface.co/inclusionAI/Ming-Image-0.2-Design)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | Other open models                                  |
| [Ideogram API pricing](https://ideogram.ai/features/api-pricing), [Ideogram 4.6 dev](https://huggingface.co/ideogram-ai/ideogram-4.6-dev), [Ideogram MCP](https://ideogram.ai/features/mcp/)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | Ideogram                                           |
| [BytePlus model pricing](https://docs.byteplus.com/docs/en/modelark/model-pricing.md)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | Seedream                                           |
| Search index of docs.midjourney.com (site refused reads)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | Midjourney                                         |
| [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN), [releases](https://github.com/xinntao/Real-ESRGAN/releases), [SceneWorks ONNX](https://huggingface.co/SceneWorks/real-esrgan-onnx), [baker76 ONNX](https://huggingface.co/baker76/upscale-models), [RealPLKSR ONNX](https://huggingface.co/darktable-org/upscale-realplksr-onnx), [Swin2SR ONNX](https://huggingface.co/onnx-community/swin2SR-realworld-sr-x4-64-bsrgan-psnr-ONNX), [UltraSharp](https://huggingface.co/Kim2091/UltraSharp), [Upscayl](https://github.com/upscayl/upscayl), [SeedVR](https://github.com/ByteDance-Seed/SeedVR), [AMD SESR](https://huggingface.co/amd/sesr)                                                                                                                                                                                                                                                                                                                                                                      | Upscaling                                          |
| [BiRefNet](https://github.com/ZhengPeng7/BiRefNet), [releases](https://github.com/ZhengPeng7/BiRefNet/releases), [BiRefNet card](https://huggingface.co/ZhengPeng7/BiRefNet), [lite card](https://huggingface.co/ZhengPeng7/BiRefNet_lite), [RMBG-2.0](https://huggingface.co/briaai/RMBG-2.0), [RMBG-1.4](https://huggingface.co/briaai/RMBG-1.4), [BEN2](https://huggingface.co/PramaLLC/BEN2), [rembg](https://github.com/danielgatis/rembg), [SAM 2](https://github.com/facebookresearch/sam2), [SAM 3](https://github.com/facebookresearch/sam3)                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | Background and masks                               |
| [LaMa licence](https://github.com/advimman/lama/blob/main/LICENSE), [LaMa](https://github.com/advimman/lama), [LaMa-ONNX](https://huggingface.co/Carve/LaMa-ONNX), [files](https://huggingface.co/Carve/LaMa-ONNX/tree/main), [MI-GAN](https://github.com/Picsart-AI-Research/MI-GAN), [MI-GAN weights licence](https://github.com/Picsart-AI-Research/MI-GAN/blob/main/LICENSE-WEIGHTS), [MI-GAN ONNX files](https://huggingface.co/andraniksargsyan/migan/tree/main), [IOPaint](https://github.com/Sanster/IOPaint)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | Object removal                                     |
| [GFPGAN](https://github.com/TencentARC/GFPGAN), [its LICENSE](https://github.com/TencentARC/GFPGAN/blob/master/LICENSE), [CodeFormer](https://github.com/sczhou/CodeFormer), [its LICENSE](https://github.com/sczhou/CodeFormer/blob/master/LICENSE), [GPEN](https://github.com/yangxy/GPEN), [RestoreFormer++](https://github.com/wzhouxiff/RestoreFormerPlusPlus), [FaceFusion models](https://huggingface.co/facefusion/models-3.0.0/tree/main)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | Face restoration, ONNX sizes                       |
| [DDColor](https://github.com/piddnad/DDColor), [DeOldify](https://github.com/jantic/DeOldify)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | Colourisation                                      |
| [NAFNet](https://github.com/megvii-research/NAFNet), [its LICENSE](https://github.com/megvii-research/NAFNet/blob/main/LICENSE), [SCUNet](https://github.com/cszn/SCUNet), [Restormer](https://github.com/swz30/Restormer), [darktable-ai](https://github.com/darktable-org/darktable-ai)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Denoise, deblur, darktable policy                  |
| [SigLIP 2](https://huggingface.co/google/siglip2-base-patch16-224), [Immich models](https://huggingface.co/api/models?author=immich-app&limit=100&sort=downloads), [Immich search docs](https://docs.immich.app/features/searching), [CLIP](https://github.com/openai/CLIP), [CLIP model card](https://github.com/openai/CLIP/blob/main/model-card.md), [MobileCLIP](https://github.com/apple/ml-mobileclip), [its model licence](https://github.com/apple/ml-mobileclip/blob/main/LICENSE_MODELS), [MobileCLIP2-S0](https://huggingface.co/apple/MobileCLIP2-S0), [Florence-2](https://huggingface.co/microsoft/Florence-2-base), [Florence-2 ONNX](https://huggingface.co/onnx-community/Florence-2-base-ft), [RAM++](https://github.com/xinyu1205/recognize-anything), [RAM++ weights](https://huggingface.co/api/models/xinyu1205/recognize-anything-plus-model), [Moondream2](https://huggingface.co/api/models/vikhyatk/moondream2), [Moondream list](https://huggingface.co/api/models?author=moondream&limit=20) | Understanding                                      |
| [rten](https://github.com/robertknight/rten), [changelog](https://github.com/robertknight/rten/blob/main/CHANGELOG.md), [examples](https://github.com/robertknight/rten/tree/main/crates/rten-examples), [tract](https://github.com/sonos/tract), [ort](https://github.com/pykeio/ort) and its docs ([EPs](https://github.com/pykeio/ort/blob/main/docs/content/perf/execution-providers.mdx), [linking](https://github.com/pykeio/ort/blob/main/docs/content/setup/linking.mdx), [backends](https://github.com/pykeio/ort/blob/main/docs/content/backends/index.mdx)), [candle](https://github.com/huggingface/candle), [candle examples](https://github.com/huggingface/candle/tree/main/candle-examples/examples), [burn](https://github.com/tracel-ai/burn), [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp), [ecosystem](https://github.com/leejet/stable-diffusion.cpp/blob/master/docs/ecosystem.md), [diffusion-rs](https://docs.rs/crate/diffusion-rs/latest)                            | Runtimes                                           |
| ComfyUI [routes](https://docs.comfy.org/development/comfyui-server/comms_routes), [flags](https://docs.comfy.org/development/comfyui-server/startup-flags.md), [repo](https://github.com/comfyanonymous/ComfyUI), [comfy-mcp](https://github.com/Comfy-Org/comfy-mcp); [A1111 API](https://github.com/AUTOMATIC1111/stable-diffusion-webui/wiki/API); [Forge](https://github.com/lllyasviel/stable-diffusion-webui-forge); [Draw Things community](https://github.com/drawthingsai/draw-things-community); [InvokeAI](https://github.com/invoke-ai/InvokeAI), [workflow API](https://invoke.ai/development/guides/workflow-api/); sd-server [README](https://github.com/leejet/stable-diffusion.cpp/tree/master/examples/server), [API](https://github.com/leejet/stable-diffusion.cpp/blob/master/examples/server/api.md)                                                                                                                                                                                               | Local app APIs                                     |
| [fal MCP](https://fal.ai/docs/model-apis/mcp), [Replicate MCP](https://replicate.com/docs/reference/mcp), [HF MCP](https://huggingface.co/docs/hub/en/hf-mcp-server), [MiniMax MCP](https://platform.minimax.io/docs/guides/mcp-guide), [Google mcp-genmedia](https://github.com/GoogleCloudPlatform/vertex-ai-creative-studio/tree/main/experiments/mcp-genmedia)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | MCP servers                                        |
