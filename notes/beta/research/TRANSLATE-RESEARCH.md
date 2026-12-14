# Built-in translator for Medley: offline models, Rust runtimes, system translators

Research date: 2026-12-13. Every fact below was read on that day from the linked page, unless the
line says otherwise. Scope: an offline-first translator for Medley (Rust + Slint, MIT OR Apache-2.0,
Linux, Windows, macOS, heavy parts as downloadable helper plugins, rten 0.28.0 already used). It
translates OCR text, book and document text, captions and tags. First languages: English, German,
Simplified Chinese, Russian, French, Italian, Spanish. Sources are official repositories, model cards,
licences, crates.io (its JSON API), docs.rs, Apple and Microsoft documentation. Nothing was
downloaded, installed or built. **gap** marks a fact that could not be confirmed. **estimate** marks a
figure that was worked out, not measured. **NC** marks a non-commercial licence. Nothing here is legal
advice.

## 1. Summary table

Sizes are for all 12 directions between English and the six other languages (en↔de, fr, it, es, ru,
zh), unless the row says otherwise. "Via English" means a German to French request runs two models,
de→en then en→fr.

| Option                                                                | Licence: code / weights                      | Quality for the seven languages                                                                                                                   | Size                                                                                                | Directions                                                                                                     | Rust path                                                                                                                               | Verdict                                                                     |
| --------------------------------------------------------------------- | -------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| **Firefox Translations (Bergamot) v2 models**                         | MPL-2.0 / MPL-2.0                            | Best of the small models: 0.8 to 2.2 COMET points below Google for de, fr, it, es; 2.9 below for en→ru; 2.6 to 3.2 below for zh (Mozilla's test)  | ~37 MB per European direction, 35-47 MB en→ru, 52 MB en→zh, 55-70 MB zh→en; **all 12: 474-501 MB**  | Only to or from English; Firefox pivots through English                                                        | [`fxtranslate`](https://crates.io/crates/fxtranslate) 0.5.0 (MPL-2.0), a Rust port of the engine; pure Rust with its `portable` feature | **Recommended**                                                             |
| Opus-MT tiny (Helsinki-NLP, 2026)                                     | Apache-2.0                                   | Distilled students: Flores+ COMET 0.81-0.86; below their teachers for en→X                                                                        | 25.4 M parameters; 50.7 MB in f16, 20.1 MB as TFLite; int8 ONNX **estimate** 26-30 MB per direction | 11 of 12: **no en→zh**                                                                                         | Export to ONNX, run on rten or tract, or candle's Marian model; untested (**gap**)                                                      | Second choice; the rten-only path                                           |
| Opus-MT base and tc-big                                               | CC-BY-4.0 / CC-BY-4.0 (en-de card checked)   | Mozilla's test: close to Firefox for de, fr, it, es (up to 1.8 points below, mostly within 0.3); 2.7 below Firefox for en→ru, 5.4 below for en→zh | fp32 298 MB per direction; int8 ONNX about 106 MB per direction                                     | All 12, plus some direct pairs (de-fr, de-es, de-it, de-zh, zh-de, zh-it, fr-ru, ru-fr, es-ru, ru-es and more) | candle example, ct2rs, or ONNX on rten                                                                                                  | Fallback for en→zh and for direct pairs                                     |
| Argos Translate (CTranslate2)                                         | MIT or CC0 / package licence **gap**         | Lowest in Mozilla's test (1.3 to 5.7 below Firefox)                                                                                               | **gap**                                                                                             | Via English (Argos pivots automatically)                                                                       | ct2rs (C++)                                                                                                                             | Not recommended                                                             |
| Meta NLLB-200 distilled 600M                                          | MIT (fairseq) / **CC-BY-NC-4.0: NC**         | Below Firefox in Mozilla's test except en→fr (equal) and ru→en (above Firefox tiny); very weak de→en (74.64)                                      | fp32 2.46 GB; int8 about 0.6 GB (**estimate**)                                                      | Any to any, 200 languages                                                                                      | ct2rs (C++)                                                                                                                             | **Excluded: NC**                                                            |
| Meta M2M-100 418M                                                     | MIT / MIT                                    | Not in Mozilla's test (**gap**)                                                                                                                   | fp32 1.94 GB; int8 about 0.45 GB (**estimate**)                                                     | Any to any, 100 languages                                                                                      | ct2rs (C++)                                                                                                                             | Too big for its quality class                                               |
| Google MADLAD-400 3B MT                                               | Apache-2.0 / Apache-2.0                      | **gap** for these seven                                                                                                                           | fp32 11.8 GB; GGUF q4k 1.65 GB, q2k 0.97 GB                                                         | Any to any, 400+ languages                                                                                     | candle `quantized-t5` example; ct2rs                                                                                                    | Too big                                                                     |
| **Tencent Hy-MT2-1.8B** (May 2026)                                    | Apache-2.0 / Apache-2.0                      | Tencent's claim: beats Microsoft and Doubao APIs overall (not independently checked)                                                              | 2.04 B parameters; GGUF Q4_K_M 1.13 GB, Q8_0 1.91 GB; 1.25-bit about 440 MB                         | Any to any, 33 languages including all seven                                                                   | llama.cpp via `llama-cpp-2` (C++); candle support **gap**                                                                               | Optional "high quality" add-on later                                        |
| Tencent HY-MT1.5-1.8B (Dec 2025)                                      | Tencent HY Community Licence                 | -                                                                                                                                                 | 2.04 B parameters                                                                                   | 36 languages                                                                                                   | -                                                                                                                                       | **Excluded**: licence does not cover the EU, UK or South Korea              |
| Google TranslateGemma 4B                                              | Gemma Terms of Use                           | WMT24++ (55 languages): MetricX 5.32, COMET 81.6                                                                                                  | 4.3 B parameters                                                                                    | 55 languages                                                                                                   | llama.cpp or candle (**gap**)                                                                                                           | Avoid: use restrictions must be passed on; Google may restrict use remotely |
| PFN PLaMo 3 Translate 0.8B (Oct 2026)                                 | PLaMo Community Licence                      | PFN's claim: beats TranslateGemma and Hy-MT2                                                                                                      | Q4_K_M 0.57 GB                                                                                      | 53 languages                                                                                                   | llama.cpp (**gap**)                                                                                                                     | Avoid: commercial use needs registration and a revenue cap                  |
| Cohere Tiny Aya, Aya Expanse; Unbabel Tower+                          | **CC-BY-NC-4.0**; Tower+ **CC-BY-NC-SA-4.0** | -                                                                                                                                                 | -                                                                                                   | -                                                                                                              | -                                                                                                                                       | **Excluded: NC**                                                            |
| General small LLMs: Qwen3.5 0.8B/2B/4B, Gemma 4 E2B/E4B, EuroLLM 1.7B | Apache-2.0                                   | Not measured for translation here (**gap**)                                                                                                       | 0.8-4 B parameters                                                                                  | Any to any                                                                                                     | candle, mistral.rs, llama.cpp                                                                                                           | Not needed when Hy-MT2 exists                                               |
| Apple Translation framework (macOS)                                   | system                                       | Apple says offline results "may be less accurate" than its servers                                                                                | 0 in Medley; user downloads languages in System Settings                                            | All seven languages listed                                                                                     | Swift only: needs a small Swift helper                                                                                                  | Optional on macOS 26 and later                                              |
| Windows, Linux system translation                                     | -                                            | -                                                                                                                                                 | -                                                                                                   | -                                                                                                              | -                                                                                                                                       | **None exists** as of 2026-12-13                                            |

**In brief.** Build the translator as a plugin helper in Rust on `fxtranslate` with Mozilla's Firefox
Translations models, mirrored on Medley's own download server and fetched one direction at a time.
A user who needs one foreign language both ways downloads about 74 MB (European language) or
107-122 MB (Chinese); all 12 directions are about 0.5 GB. rten cannot load these models (Marian's own
int8 format with recurrent SSRU decoders, no ONNX export), so the plugin does not use rten. If one
runtime for every plugin matters more than quality, the second choice is the 2026 Opus-MT tiny models
exported to ONNX and run on rten, with en→zh taken from a larger Opus-MT model. Details in §7.

## 2. Firefox Translations (Project Bergamot) models

### 2.1 What they are

- Mozilla's [translations repository](https://github.com/mozilla/translations) holds "the code,
  training pipeline, and models that power Firefox Translations". Licence MPL-2.0, and the page
  says the model files are also distributed under MPL-2.0. Models are "compatible with
  bergamot-translator" and have powered Firefox page translation since Firefox 118. The older
  [firefox-translations-models](https://github.com/mozilla/firefox-translations-models) repository
  was archived on 2025-12-15 (its [LICENSE](https://raw.githubusercontent.com/mozilla/firefox-translations-models/main/LICENSE)
  is MPL-2.0).
- Models are one direction each and always pair a language with English. Firefox's own
  [Translations overview](https://source.firefox.dev/docs/toolkit/components/translations/resources/01_overview.html)
  says it builds a "transitive translation path" when no direct model exists (example es→en→fr),
  pivots at most once, and "only `en` is used as a pivot language".
- Where they live: a public Google Cloud Storage bucket, a
  [model registry](https://mozilla.github.io/translations/model-registry/) and Firefox's Remote
  Settings collection
  [`translations-models`](https://firefox.settings.services.mozilla.com/v1/buckets/main/collections/translations-models/records).
  The registry and evaluation pages are JavaScript apps that did not load for the fetcher; the
  Remote Settings JSON did.

### 2.2 Architecture

From the training configs (Marian, SentencePiece vocabularies, 32k by default, int8 "intgemm"
export with a lexical shortlist):

| Student type | Embedding | Encoder layers | Decoder            | FFN  | Source                                                                                                                                      |
| ------------ | --------- | -------------- | ------------------ | ---- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| tiny         | 256       | 6 transformer  | 2 SSRU (recurrent) | 1536 | [student.tiny11.yml](https://raw.githubusercontent.com/browsermt/students/master/train-student/models/student.tiny11/student.tiny11.yml)    |
| base-memory  | 384       | 6 transformer  | 4 SSRU             | 1536 | [student.base-memory.yml](https://raw.githubusercontent.com/mozilla/translations/main/pipeline/train/configs/model/student.base-memory.yml) |
| base         | 512       | 6 transformer  | 2 SSRU             | 2048 | [student.base.yml](https://raw.githubusercontent.com/mozilla/translations/main/pipeline/train/configs/model/student.base.yml)               |

The decoders are SSRU cells (`dec-cell: ssru`, `transformer-decoder-autoreg: rnn`), not standard
transformer decoders. Standard Hugging Face or ONNX exporters do not cover this, which is why rten
and tract cannot run these models without a custom port. The registry records do not say which
student type each released file is (**gap**); file sizes suggest v1 files are tiny and v2 files
are a larger type.

### 2.3 Files and sizes per direction (Remote Settings, newest version for desktop)

Each direction is a model (`model.xxyy.intgemm.alphas.bin`), a shortlist (`lex.50.50.xxyy.s2t.bin`)
and one SentencePiece vocabulary (two for Chinese). Bytes as listed in Remote Settings.

| Direction  | Version                       | Model                   | Shortlist             | Vocab             | Total                                                                                    |
| ---------- | ----------------------------- | ----------------------- | --------------------- | ----------------- | ---------------------------------------------------------------------------------------- |
| en→de      | 2.1                           | 31,561,787              | 4,347,672             | 810,073           | 36.7 MB                                                                                  |
| de→en      | 2.0                           | 31,561,787              | 4,945,796             | 810,073           | 37.3 MB                                                                                  |
| en→fr      | 2.0                           | 31,561,787              | 4,372,936             | 814,404           | 36.7 MB                                                                                  |
| fr→en      | 2.0                           | 31,561,787              | 4,824,120             | 814,404           | 37.2 MB                                                                                  |
| en→it      | 2.1                           | 31,561,787              | 4,133,192             | 812,724           | 36.5 MB                                                                                  |
| it→en      | 2.0                           | 31,561,787              | 4,713,616             | 812,724           | 37.1 MB                                                                                  |
| en→es      | 2.1                           | 31,561,787              | 4,198,436             | 816,054           | 36.6 MB                                                                                  |
| es→en      | 2.0                           | 31,561,787              | 4,636,248             | 816,054           | 37.0 MB                                                                                  |
| en→ru      | 2.0 (desktop) / 2.1 (Android) | 42,992,955 / 31,561,787 | 2,768,468 / 2,774,540 | 904,455           | 46.7 / 35.2 MB                                                                           |
| ru→en      | 2.1                           | 31,561,787              | 4,397,908             | 952,371           | 36.9 MB                                                                                  |
| en→zh-Hans | 2.2                           | 43,849,787              | 6,506,248             | 806,952 + 772,004 | 51.9 MB                                                                                  |
| zh-Hans→en | 2.0 (desktop) / 2.1 (Android) | 59,504,955 / 43,977,787 | 9,220,016 / 9,219,192 | 1,359,697         | 70.1 / 54.6 MB                                                                           |
| **All 12** |                               |                         |                       |                   | **500.8 MB** (desktop files) or **473.8 MB** (smaller Android files for en→ru and zh→en) |

- The older v1 files (tiny) were 17.1 MB per model, about 22-27 MB per direction with shortlist and
  vocabulary, for de, fr, it, es and ru only.
- Traditional Chinese (zh-Hant) models also exist (v2.0, 43.8 MB per model).
- No direct pair between two of the six non-English languages exists in the collection.
- Whether the files are compressed for transfer was not checked (**gap**); the training docs name
  `.gz` exports in the bucket.
- The `fxtranslate` README warns that Mozilla's hosting "is provisioned for Firefox, not for
  third-party traffic" and advises to "mirror the model files you depend on". Medley must host its
  own copy.

### 2.4 Quality

Mozilla's archived [comet-results.md](https://raw.githubusercontent.com/mozilla/firefox-translations-models/main/evaluation/comet-results.md),
average COMET over WMT, IWSLT, mTEDx and Flores test sets. The file is not dated, does not name the
COMET model or the NLLB and Opus-MT variants (**gap**), and may describe an earlier generation than
the v2 files above.

| Pair  | Bergamot base-memory | Bergamot tiny | Google | Microsoft | Opus-MT | NLLB  | Argos |
| ----- | -------------------- | ------------- | ------ | --------- | ------- | ----- | ----- |
| en-de | 84.37                | 83.65         | 86.51  | 86.76     | 82.56   | 82.73 | 78.65 |
| de-en | 84.59 (base 84.70)   | 82.85         | 85.64  | 86.30     | 84.37   | 74.64 | 81.78 |
| en-fr | 83.58                | 82.10         | 84.99  | 85.51     | 83.28   | 83.59 | 80.90 |
| fr-en | 84.73                | 83.99         | 85.56  | 86.02     | 84.59   | 83.34 | 83.15 |
| en-it | 86.36                | 85.86         | 87.85  | 87.94     | 85.19   | 86.03 | 83.65 |
| it-en | 85.22                | 84.72         | 86.28  | 86.38     | 84.94   | 81.70 | 83.49 |
| en-es | 84.36                | 83.38         | 85.38  | 85.59     | 84.31   | 84.14 | 82.12 |
| es-en | 83.35                | 82.82         | 84.27  | 84.76     | 83.62   | 82.74 | 82.05 |
| en-ru | 86.87 (base 87.07)   | 84.65         | 89.76  | 88.81     | 84.19   | 85.65 | 83.93 |
| ru-en | n/a                  | 82.67         | 84.86  | 85.19     | 81.55   | 83.28 | 77.59 |
| en-zh | 84.48 (base 83.23)   | n/a           | 87.66  | 86.33     | 79.08   | 79.76 | 80.12 |
| zh-en | 81.68 (base 81.86)   | n/a           | 84.31  | 83.87     | 79.22   | 78.88 | 78.85 |

Mozilla's release rule ([firefox-models page](https://mozilla.github.io/translations/firefox-models/)):
a model ships when it is "within ~5% of Google Translate's COMET scores". Pivoted pairs (de→fr via
English) lose some quality and gender or formality cues; no figure was found (**gap**).

### 2.5 Engines that run these models

- **bergamot-translator** ([browsermt](https://github.com/browsermt/bergamot-translator), MPL-2.0):
  C++ on a Marian fork, built with CMake natively or to WebAssembly with Emscripten 3.1.8. No release
  is listed; the Mozilla copy is archived. Firefox uses only the WebAssembly build, which needs SSE4.1.
  No maintained Rust binding exists: `marek_translate_locally` (bindings to translateLocally) was
  last released in December 2022, and [BergaRust](https://github.com/zh-ww/BergaRust) is AGPL-3.0
  with no releases.
- **translateLocally** ([GitHub](https://github.com/XapaJIaMnu/translateLocally), MIT): a desktop
  app and CLI on bergamot-translator for Linux, Windows and macOS, with model chaining for pivots.
  Useful only as an outside program; it adds nothing over `fxtranslate`.
- **fxtranslate** ([crates.io](https://crates.io/crates/fxtranslate),
  [docs.rs](https://docs.rs/fxtranslate/latest/fxtranslate/),
  [README](https://docs.rs/crate/fxtranslate/latest/source/README.md)): see §4.1.

## 3. Other models

### 3.1 Opus-MT (Helsinki-NLP)

- **Base models** (Marian transformer, about 74 M parameters): `opus-mt-en-de` is CC-BY-4.0 on
  [Hugging Face](https://huggingface.co/api/models/Helsinki-NLP/opus-mt-en-de?blobs=true), fp32
  `pytorch_model.bin` 297.9 MB, `source.spm` 0.77 MB, `target.spm` 0.80 MB. Other base cards were not
  checked one by one. Xenova's ONNX export
  ([Xenova/opus-mt-en-de](https://huggingface.co/api/models/Xenova/opus-mt-en-de?blobs=true)) has the
  Optimum layout: `encoder_model_quantized.onnx` 49.4 MB plus `decoder_model_merged_quantized.onnx`
  56.7 MB (about 106 MB int8), f16 about 209 MB, plus a 5.5 MB `tokenizer.json`.
- Pairs found among the seven languages (the full listing was truncated, so this is a minimum):
  en↔de, fr, it, es, ru, zh in both directions, plus `de-fr`, `de-es`, `de-it`, `de-ZH`, `zh-de`,
  `zh-it`, `fr-ru`, `ru-fr`, `es-ru`, `ru-es`. Larger `opus-mt-tc-big` models exist for en↔fr,
  en↔it, en↔es, de-es and Russian groups (`zle`) with de, fr, it, es, en
  ([search](https://huggingface.co/api/models?author=Helsinki-NLP&search=opus-mt-tc-big&limit=300)).
- **Tiny models, new in 2026** (collection
  [OpusTranslate](https://huggingface.co/collections/Helsinki-NLP/opustranslate), "tiny models for
  the OpusTranslate mobile phone application"): 25 models created 2026-03-03 to 2026-04-12, Apache-2.0,
  distilled with OpusDistillery from Tatoeba-MT teachers. Config
  ([eng-deu config.json](https://huggingface.co/Helsinki-NLP/opus-mt_tiny_eng-deu/raw/main/config.json)):
  `d_model` 256, 6 encoder and 2 decoder layers, FFN 1536, 8 heads, shared 32,001-token vocabulary,
  standard transformer decoder (`MarianMTModel`), 25.4 M parameters. That is the size of Bergamot
  tiny, but with an ordinary decoder that Hugging Face Optimum can export to ONNX.
  - Files for eng-deu: `model.safetensors` (f16) 50.7 MB, `model.tflite` 20.1 MB, Marian `.npz`
    68.7 MB, `vocab.spm` 0.81 MB, `vocab.json` 0.77 MB. int8 ONNX would be about 26-30 MB
    (**estimate**).
  - Directions present: eng↔deu, eng↔fra, eng↔ita, eng↔spa, eng↔rus, and zho→eng. **eng→zho is
    missing.**
  - Flores+ scores from the model cards (COMET model not named):

| Model                                                               | Student BLEU / chrF / COMET | Teacher BLEU / chrF / COMET |
| ------------------------------------------------------------------- | --------------------------- | --------------------------- |
| [eng-deu](https://huggingface.co/Helsinki-NLP/opus-mt_tiny_eng-deu) | 33.2 / 61.5 / 0.8115        | 36.3 / 63.8 / 0.8408        |
| [deu-eng](https://huggingface.co/Helsinki-NLP/opus-mt_tiny_deu-eng) | 37.6 / 64.4 / 0.8623        | 40.6 / 66.7 / 0.8559        |
| [eng-fra](https://huggingface.co/Helsinki-NLP/opus-mt_tiny_eng-fra) | 44.2 / 67.6 / 0.8321        | 47.8 / 69.8 / 0.8569        |
| [eng-rus](https://huggingface.co/Helsinki-NLP/opus-mt_tiny_eng-rus) | 24.4 / 52.0 / 0.8122        | 25.8 / 53.9 / 0.8459        |
| [rus-eng](https://huggingface.co/Helsinki-NLP/opus-mt_tiny_rus-eng) | 28.4 / 56.8 / 0.8220        | 29.4 / 57.7 / 0.8172        |
| [zho-eng](https://huggingface.co/Helsinki-NLP/opus-mt_tiny_zho-eng) | 21.3 / 50.9 / 0.8116        | 22.7 / 52.5 / 0.8451        |

The teachers are the 2020 Opus-MT models, which Mozilla's table puts at or below Firefox's
base-memory models. The tiny students lose about 0.03 COMET from English into German, French and
Russian and also from Chinese into English, and nothing from German or Russian into English. So the
tiny models are likely below Firefox's models for en→X and zh→en, most for Russian and Chinese (an
inference from two different test setups, not a measurement).

- **HPLT** Marian models (CC-BY-4.0) cover only Traditional Chinese among these languages
  ([search](https://huggingface.co/api/models?author=HPLT&search=translate-en-&limit=100)).

### 3.2 Argos Translate

[GitHub](https://github.com/argosopentech/argos-translate): code "dual licensed under either the MIT
License or Creative Commons CC0"; OpenNMT models run with CTranslate2; packages are `.argosmodel` zip
files (CTranslate2 model, SentencePiece model, Stanza sentence model, metadata). Pivots through other
languages automatically. The [package index](https://raw.githubusercontent.com/argosopentech/argospm-index/main/index.json)
has en↔de (1.3), en↔fr (1.9), en↔it (1.0), en→es (1.0), es→en (1.9), en↔ru (1.9), en↔zh and en↔zt
(1.9); no direct pairs between the other six. No package licence or size is stated in the index or
in [onmt-models](https://github.com/argosopentech/onmt-models) (**gap**). Lowest scores in Mozilla's
table.

### 3.3 Meta NLLB-200 (non-commercial)

[facebook/nllb-200-distilled-600M](https://huggingface.co/api/models/facebook/nllb-200-distilled-600M?blobs=true):
`license: cc-by-nc-4.0`, fp32 2.46 GB, 4.85 MB SentencePiece model, 17.3 MB `tokenizer.json`.
Any-to-any across 200 languages. **NC**: weights cannot ship in a product that commercial users may
use freely; excluded. Mozilla's table shows it below Firefox for every pair here except en→fr
(83.59 against 83.58) and ru→en (83.28 against 82.67 for Firefox tiny; no base-memory figure).

### 3.4 Meta M2M-100

[facebook/m2m100_418M](https://huggingface.co/api/models/facebook/m2m100_418M?blobs=true): MIT,
fp32 1.94 GB, any-to-any across 100 languages. No current comparison for these seven languages
was found (**gap**). At 418 M parameters it is 16 times the size of a Bergamot or Opus-MT tiny model.

### 3.5 Google MADLAD-400

[google/madlad400-3b-mt](https://huggingface.co/api/models/google/madlad400-3b-mt?blobs=true):
Apache-2.0, T5 architecture, fp32 safetensors 11.76 GB; the repository also carries GGUF files
(q4k 1.65 GB, q3k 1.26 GB, q2k 0.97 GB). Candle's
[quantized-t5 example](https://github.com/huggingface/candle/tree/main/candle-examples/examples/quantized-t5)
runs it (`--model-id "jbochi/madlad400-3b-mt" --weight-file "model-q4k.gguf"`, prompt
`<2de> How are you, my friend?`). Quality for these seven: **gap**. Too big for the plugin.

### 3.6 Small LLMs and translation LLMs

| Model                                                                                                            | Date (Hugging Face)                         | Licence                                                                                                                                                                                                                                | Size                                                                                                                                                                   | Languages                                                                            | Notes                                                                                                                                                                                                                                                                               |
| ---------------------------------------------------------------------------------------------------------------- | ------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Hy-MT2-1.8B](https://huggingface.co/tencent/Hy-MT2-1.8B)                                                        | created 2026-05-11, open-sourced 2026-05-21 | Apache-2.0 ([LICENSE.txt](https://huggingface.co/tencent/Hy-MT2-1.8B/raw/main/LICENSE.txt): standard text, no added terms)                                                                                                             | 2.04 B (BF16 4.08 GB); [GGUF](https://huggingface.co/api/models/tencent/Hy-MT2-1.8B-GGUF?blobs=true) Q4_K_M 1.13 GB, Q6_K 1.47 GB, Q8_0 1.91 GB; 1.25-bit about 440 MB | 33 (abstract), all seven included, any to any                                        | [arXiv 2605.22064](https://arxiv.org/abs/2605.22064): "surpasses mainstream commercial APIs from providers such as Microsoft and Doubao overall"; no numbers in the abstract. Siblings 7B and 30B-A3B in the [Hy-MT2 collection](https://huggingface.co/collections/tencent/hy-mt2) |
| [HY-MT1.5-1.8B](https://huggingface.co/tencent/HY-MT1.5-1.8B)                                                    | 2025-12-25                                  | [Tencent HY Community Licence](https://huggingface.co/tencent/HY-MT1.5-1.8B/raw/main/License.txt): territory "excluding the territory of the European Union, United Kingdom and South Korea"; outputs must not improve other AI models | 2.04 B                                                                                                                                                                 | 36 tags                                                                              | **Excluded**                                                                                                                                                                                                                                                                        |
| [TranslateGemma 4B/12B/27B](https://huggingface.co/google/translategemma-4b-it)                                  | 2026-01-12                                  | [Gemma Terms of Use](https://gemma.ai/resources/terms/) (last modified 2026-04-01): restrictions must be passed on; Google "reserves the right to restrict (remotely or otherwise) usage"; claims no rights in outputs                 | 4B: 4.3 B parameters                                                                                                                                                   | 55 (list not checked, **gap**); about 2K-token context; can translate text in images | 4B on WMT24++: MetricX 5.32, COMET 81.6                                                                                                                                                                                                                                             |
| [PLaMo 3 Translate 0.8B/2B/8B/31B](https://huggingface.co/pfnet/plamo-3-translate-0.8b)                          | 2026-10-27                                  | PLaMo Community Licence: free non-commercial; commercial use free only after registration and with yearly revenue of 1 billion yen or less                                                                                             | 0.8B: Q4_K_M 0.57 GB                                                                                                                                                   | 53, all seven included                                                               | PFN claims its 2B beats TranslateGemma and Hy-MT2 on its own charts                                                                                                                                                                                                                 |
| [Tiny Aya](https://huggingface.co/api/models?author=CohereLabs&search=aya&limit=60) (global, water, earth, fire) | 2026-02-13                                  | **CC-BY-NC-4.0**                                                                                                                                                                                                                       | -                                                                                                                                                                      | -                                                                                    | **Excluded**; Aya Expanse 8B and Aya 23 also NC                                                                                                                                                                                                                                     |
| [Tower+ 2B/9B/72B](https://huggingface.co/api/models?author=Unbabel&search=Tower&limit=60)                       | 2025-06-09                                  | **CC-BY-NC-SA-4.0**                                                                                                                                                                                                                    | -                                                                                                                                                                      | -                                                                                    | **Excluded**                                                                                                                                                                                                                                                                        |
| [Qwen3.5 0.8B/2B/4B](https://huggingface.co/api/models?author=Qwen&search=Qwen3.5&limit=100)                     | 2026-02-27/28                               | Apache-2.0                                                                                                                                                                                                                             | 0.8-4 B                                                                                                                                                                | general model                                                                        | translation quality **gap**                                                                                                                                                                                                                                                         |
| [Gemma 4 E2B/E4B](https://huggingface.co/api/models?author=google&search=gemma-4&limit=40)                       | 2026-03-02                                  | Apache-2.0 (Gemma 4 is outside the Gemma Terms of Use appendix)                                                                                                                                                                        | -                                                                                                                                                                      | general model                                                                        | TranslateGemma is still on Gemma 3                                                                                                                                                                                                                                                  |
| [EuroLLM 1.7B Instruct](https://huggingface.co/api/models?author=utter-project&search=EuroLLM&limit=60)          | 2024-08-06                                  | Apache-2.0                                                                                                                                                                                                                             | 1.7 B                                                                                                                                                                  | language list not re-checked (**gap**)                                               | 9B and 22B versions exist                                                                                                                                                                                                                                                           |

Speed and memory of a 1-2 B model on a laptop CPU were not measured or found in a primary source
(**gap**). Rule of thumb (**estimate**): RAM about the GGUF file size plus a few hundred MB, and
generation in the tens of tokens per second, so a page of text takes seconds, not milliseconds.

## 4. Rust options

### 4.1 Runtimes

| Crate                                                                        | Newest version (date)                                                     | Licence               | Runs                                                                                                                                            | Pure Rust                                                                                                                                                                                                      | Notes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ---------------------------------------------------------------------------- | ------------------------------------------------------------------------- | --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [`fxtranslate`](https://crates.io/api/v1/crates/fxtranslate/versions)        | 0.5.0 (2026-10-04); first release 2026-07-05, 7 versions, 2,901 downloads | MPL-2.0               | Firefox Translations models (`*.intgemm.alphas.bin`, `.spm`, shortlist)                                                                         | Yes with feature `portable` (scalar kernel, "no C++ toolchain"); the default `fast` feature compiles the [gemmology](https://github.com/mozilla/gemmology) int8 kernel (MIT, C++ header on xsimd) through `cc` | Own SentencePiece (`spm` module), shortlist reader, UAX #29 sentence splitting (`icu-segmenter` feature), `threads` and `gemm-threads` features; download features optional and off by default. Native kernels for x86_64 (AVX2) and aarch64 (i8mm). Benchmark (en→ru base model 28.4 MiB, single thread, Apple Silicon): **1,267 words/s, 149 MiB settled RSS, 164 MiB peak**; native Marian 1,323 words/s at 298 MiB; Firefox WebAssembly 419 words/s. Built "with AI-assisted code generation", checked against the C++ `translator-cli`. Repository [gregtatum/translations](https://github.com/gregtatum/translations). Windows and macOS builds: README gives cache paths for all three and says CI checked gemmology "where possible"; not confirmed (**gap**) |
| [`ct2rs`](https://crates.io/api/v1/crates/ct2rs)                             | 0.12.0 (2026-12-10); 51 versions, 78,456 downloads                        | MIT (CTranslate2 MIT) | CTranslate2 models: Marian/Opus-MT, NLLB, T5, BART, GPT-2, Whisper and more ([README](https://docs.rs/crate/ct2rs/0.12.0/source/README.md))     | No: "CMake and a C++ compiler are required"; backends Ruy (default), oneDNN, OpenBLAS (Windows via vcpkg), MKL, Accelerate (macOS)                                                                             | Windows may need `RUSTFLAGS=-C target-feature=+crt-static`. Models must be converted with the Python `ctranslate2` converter. [CTranslate2](https://raw.githubusercontent.com/OpenNMT/CTranslate2/master/README.md): x86-64 and AArch64; int8, int16, f16, bf16, AWQ int4. Its own benchmark, Opus-MT en-de, 4 threads Xeon 8275CL, CTranslate2 3.6.0 int8: 696.1 tokens/s, 516 MB max memory                                                                                                                                                                                                                                                                                                                                                                         |
| [`candle-transformers`](https://crates.io/api/v1/crates/candle-transformers) | 0.11.1 (2026-10-31)                                                       | MIT OR Apache-2.0     | Marian (Opus-MT), T5 and MADLAD-400 (GGUF quantised), many LLMs ([README](https://raw.githubusercontent.com/huggingface/candle/main/README.md)) | Yes on CPU (optional MKL, Accelerate)                                                                                                                                                                          | The [marian-mt example](https://raw.githubusercontent.com/huggingface/candle/main/candle-examples/examples/marian-mt/main.rs) loads f32 safetensors and builds its tokenizer from `source.spm` + `vocab.json` with a small hand-written protobuf reader and the `tokenizers` Unigram model ([spm.rs](https://raw.githubusercontent.com/huggingface/candle/main/candle-examples/examples/marian-mt/spm.rs)). Wired pairs: fr-en (base and tc-big), en-zh, en-hi, en-es, en-fr, en-ru. Support for Qwen3.5, Gemma 4 or Hy-MT2: **gap**                                                                                                                                                                                                                                  |
| [`rten`](https://crates.io/api/v1/crates/rten)                               | 0.28.0 (2026-11-08)                                                       | MIT OR Apache-2.0     | ONNX                                                                                                                                            | Yes                                                                                                                                                                                                            | No translation example. The [TrOCR example](https://raw.githubusercontent.com/robertknight/rten/main/crates/rten-examples/src/trocr.rs) runs an Optimum export (`encoder_model.onnx` + `decoder_model_merged.onnx`) with `rten_generate::Generator`, the same layout as Opus-MT ONNX exports. [`rten-text`](https://docs.rs/rten-text/latest/rten_text/models/index.html) 0.28.0 has only WordPiece and BPE; the TrOCR example says to use the `tokenizers` crate for SentencePiece models. Opus-MT on rten untested (**gap**)                                                                                                                                                                                                                                        |
| [`tract-onnx`](https://crates.io/api/v1/crates/tract-onnx)                   | 0.23.11 (2026-11-27)                                                      | MIT OR Apache-2.0     | ONNX                                                                                                                                            | Yes                                                                                                                                                                                                            | Registers the ONNX `If` operator ([logic.rs](https://raw.githubusercontent.com/sonos/tract/main/onnx/src/ops/logic.rs)) that merged decoders use; no translation example found                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| [`ort`](https://crates.io/api/v1/crates/ort)                                 | 2.0.0-rc.15 (2026-10-19)                                                  | MIT OR Apache-2.0     | ONNX Runtime 1.31                                                                                                                               | No (C++ runtime)                                                                                                                                                                                               | Not needed while rten and tract exist                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| [`rust-bert`](https://crates.io/api/v1/crates/rust-bert)                     | 0.23.0 (2024-09-29)                                                       | Apache-2.0            | Marian, M2M-100, NLLB via libtorch                                                                                                              | No                                                                                                                                                                                                             | Stale                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| [`llama-cpp-2`](https://crates.io/api/v1/crates/llama-cpp-2)                 | 0.1.161 (2026-11-03)                                                      | MIT OR Apache-2.0     | GGUF LLMs (Hy-MT2 ships GGUF files labelled for llama.cpp)                                                                                      | No (C++)                                                                                                                                                                                                       | For a later LLM add-on                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| [`mistralrs`](https://crates.io/api/v1/crates/mistralrs)                     | 0.8.1 (2026-04-02)                                                        | MIT                   | LLMs on candle                                                                                                                                  | Mostly (**gap**)                                                                                                                                                                                               | Hy-MT2 support **gap**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |

### 4.2 Tokenisation (SentencePiece)

| Crate                                                                          | Version (date)      | Licence           | Pure Rust                            | Notes                                                                                                                                                                               |
| ------------------------------------------------------------------------------ | ------------------- | ----------------- | ------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [`sentencepiece`](https://github.com/danieldk/sentencepiece)                   | 0.14.0 (2026-07-26) | MIT OR Apache-2.0 | No                                   | Links the C++ library found by `pkg-config`, else builds it statically, which "requires that `cmake` is available"                                                                  |
| [`tokenizers`](https://docs.rs/crate/tokenizers/latest/source/Cargo.toml.orig) | 0.23.2              | Apache-2.0        | Only with `default-features = false` | Defaults pull `onig` (Oniguruma, C) and `esaxx-rs/cpp` (C++). Has the Unigram model, `Precompiled` normaliser and `Metaspace` that Marian vocabularies need; reads `tokenizer.json` |
| [`kitoken`](https://github.com/Systemcluster/kitoken)                          | 0.11.1 (2026-10-26) | BSD-2-Clause      | Yes                                  | Reads SentencePiece `.model` files directly; uses standard NFKC instead of SentencePiece's `nmt_nfkc`, so rare characters can tokenise differently                                  |
| [`rust_tokenizers`](https://crates.io/api/v1/crates/rust_tokenizers)           | 8.1.1 (2023-10-01)  | Apache-2.0        | Yes                                  | Stale                                                                                                                                                                               |
| `fxtranslate::spm`                                                             | -                   | MPL-2.0           | Yes                                  | Built into fxtranslate                                                                                                                                                              |

For the Opus-MT path: `tokenizers` without default features plus a protobuf reader for `.spm`
like candle's `spm.rs` (about 200 lines), or Xenova's ready `tokenizer.json`.

### 4.3 Source language detection

OCR text and tags arrive without a language. Pure-Rust options: [`whatlang`](https://crates.io/api/v1/crates/whatlang)
0.18.0 (2025-10-16, MIT) and [`lingua`](https://crates.io/api/v1/crates/lingua) 1.8.0
(2026-03-09, Apache-2.0, "suitable for short text and mixed-language text"). Sizes not checked
(**gap**). Firefox itself uses CLD2.

## 5. The systems' own translators

### 5.1 macOS: Apple Translation framework

- [Translation](https://developer.apple.com/tutorials/data/documentation/translation.json): macOS
  14.4+ (system popover `translationPresentation`). Programmatic
  [`TranslationSession`](https://developer.apple.com/tutorials/data/documentation/translation/translationsession.json)
  and [`LanguageAvailability`](https://developer.apple.com/tutorials/data/documentation/translation/languageavailability.json)
  need macOS 15+; on macOS 15 a session comes only from the SwiftUI `.translationTask` modifier.
- [`init(installedSource:target:)`](https://developer.apple.com/tutorials/data/documentation/translation/translationsession/init(installedsource:target:).json)
  needs **macOS 26+** and works without a view, but "if one or both of the languages aren't installed
  on the device already, attempting to translate will throw errors". Asking the user to download
  languages needs the SwiftUI path.
- Methods: `translate(String)`, `translate(AttributedString)` (keeps formatting), batch
  `translations(from:)`, `prepareTranslation()`. Translation runs on the device; Apple may collect
  usage metrics (bundle ID, language pair), not the text.
- Languages (System-Wide Translation, [feature availability](https://www.apple.com/macos/feature-availability/),
  page for macOS 27 "Golden Gate"): Arabic, Danish, Dutch, English (UK, US), Finnish, French (France),
  German (Germany), Hebrew, Hindi, Indonesian, Italian (Italy), Japanese, Korean, Malay, Mandarin
  Chinese (China mainland), Norwegian Bokmål, Polish, Portuguese (Brazil), Russian, Spanish (Spain),
  Swedish, Thai, Turkish, Ukrainian, Vietnamese. All seven Medley languages are there. Lists for
  macOS 15 and 26, and whether pairs pivot internally: **gap**.
- Users download languages in System Settings > General > Language & Region > Translation Languages;
  "Offline translations may be less accurate than translations processed using Apple servers"
  ([Mac Help](https://support.apple.com/guide/mac-help/translate-text-on-mac-mchldd8b3c15/mac)).
- From Rust: the API is Swift only. There is no `objc2-translation` crate (crates.io returns 404),
  so `objc2` cannot reach it. Options: a tiny Swift helper program (fits Medley's helper-plugin model),
  or Swift compiled into the app through [`swift-rs`](https://crates.io/api/v1/crates/swift-rs) 1.0.9
  (2026-10-10, MIT OR Apache-2.0) or [`swift-bridge`](https://crates.io/api/v1/crates/swift-bridge)
  0.1.59 (2026-01-06, Apache-2.0/MIT).

### 5.2 Windows

[What are Windows AI APIs?](https://learn.microsoft.com/en-us/windows/ai/apis/) (updated
2026-12-07): Phi Silica, text recognition, speech recognition, imaging, video super resolution,
image generation. No text translation API. "Live Translation (Not yet supported)" is listed as planned,
for captions of audio. Phi Silica runs on an NPU or a recent NVIDIA or AMD GPU only (not CPU), is
"not available in China", and is being replaced by "Aion Instruct" (Insiders from December 2026,
retail January 2027). A general LLM could be prompted to translate, but it would reach only some PCs.
The Microsoft Translator desktop app with offline packs was retired (Microsoft Q&A and a 2021
Translator blog title; details not opened, **gap**).

### 5.3 Linux

No system translation service exists. Desktop apps (translateLocally and others) are separate
programs, not services Medley can rely on.

## 6. Optional online translation with the user's own key (brief)

| Service                                                                                       | Free use                                                                                                          | Price after that                                                                            | Notes                                                                                                                                                                                |
| --------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [Google Cloud Translation](https://cloud.google.com/translate/pricing?hl=en)                  | First 500,000 characters per month (as a $10 monthly credit, shared by Basic and Advanced)                        | NMT $20 per million characters; Translation LLM $10 per million in plus $10 per million out |                                                                                                                                                                                      |
| [Microsoft Translator (Azure)](https://azure.microsoft.com/en-us/pricing/details/translator/) | F0 tier: 2 million characters per month                                                                           | S1 price not shown on the page (**gap**)                                                    |                                                                                                                                                                                      |
| DeepL API                                                                                     | The Free plan uses `https://api-free.deepl.com` ([docs](https://developers.deepl.com/docs/getting-started/intro)) | **gap**                                                                                     | Plan names seem to have changed (search snippets name "Developer" and "Growth" plans and say API Free and API Pro can no longer be bought); the support site refused the fetch (403) |
| [LibreTranslate](https://github.com/LibreTranslate/LibreTranslate)                            | Self-hosted                                                                                                       | -                                                                                           | AGPL-3.0 server on Argos Translate; Medley only talks HTTP to the user's server, so no licence effect on Medley                                                                      |

Online calls send the user's text to a third party, so they should be off by default and named
clearly in the UI.

## 7. Recommendation

### 7.1 Smallest good offline setup

1. **A "Translator" helper plugin in Rust on `fxtranslate`** with the Firefox Translations v2 models.
   - Build with the default `fast` feature where the C++ kernel builds (x86_64, aarch64), with
     `portable` as the fallback. Leave fxtranslate's own download features off; Medley's plugin
     manager fetches files from Medley's own mirror (Mozilla's hosting is not meant for third
     parties).
   - Download per direction, on the user's click. Through English for every non-English pair, as
     Firefox does (see whether fxtranslate's `route` module already chains two models, **gap**;
     otherwise Medley chains two calls).
   - Expected sizes: about 37 MB per European direction, 35-47 MB en→ru, 52 MB en→zh, 55-70 MB
     zh→en. One foreign language both ways: about 74 MB (European) or 107-122 MB (Chinese). All
     12 directions: about 474-501 MB. A de→fr request uses de→en plus en→fr (about 74 MB on disk).
     The helper binary itself is small (**estimate** 2-5 MB).
   - Memory: about 150 MiB per loaded model (README benchmark); a pivot holds two, about 300 MiB
     (**estimate**). Speed: about 1,270 words/s on one Apple Silicon core, so an OCR page or a
     caption is instant and a 100,000-word book takes about 80 s per hop on one core
     (**estimate** from the README figure; the `threads` feature splits batches over cores).
   - Licence: MPL-2.0 for the crate and the models is file-level copyleft. Using unmodified files in a
     separate helper fits Medley's MIT OR Apache-2.0; changes to fxtranslate's own files would have to
     stay MPL-2.0 and public. Credit Mozilla in About.
   - Risks: fxtranslate is five months old, has one repository owner and few downloads, and was
     written with AI help (checked against the C++ engine). Windows and macOS builds are not
     confirmed. Plan for vendoring or forking it if it stalls.
2. **Why not rten for this plugin:** the Firefox models are Marian's own int8 format with SSRU
   decoders and shortlists; there is no ONNX export, so rten and tract cannot load them. Medley's
   helper-plugin model means a second small engine costs nothing in the base program.
3. **If a single runtime (rten) is a firm rule:** use Opus-MT tiny (Apache-2.0), export each model
   with Optimum to `encoder_model.onnx` + `decoder_model_merged.onnx`, quantise to int8, run with
   `rten_generate` like the TrOCR example, tokenise with `tokenizers` (`default-features = false`)
   and a small `.spm` reader. About 26-30 MB per direction (**estimate**), about 300 MB for 11
   directions; en→zh needs Opus-MT base `en-zh` (CC-BY-4.0, about 106 MB int8 ONNX by analogy with
   en-de, **estimate**). Expect lower quality than Firefox's models for en→X, clearly so for
   Russian and Chinese.
4. **On macOS 26 and later**, offer "Use macOS translation" through a small Swift helper: no download
   in Medley, user-managed languages, likely good quality. Keep the Rust plugin as the same-everywhere
   default.
5. **Later, an optional "high quality" add-on:** Hy-MT2-1.8B (Apache-2.0, Q4_K_M 1.13 GB) through
   llama.cpp (`llama-cpp-2`, C++) in its own helper. It translates any pair directly (no pivot) and
   may beat the small models, but costs over 1 GB and seconds per page. Try candle first to stay
   pure Rust (support **gap**).
6. **Online, opt-in:** Google, Microsoft, DeepL with the user's key, or a LibreTranslate URL.
7. **Do not ship:** NLLB-200, Aya and Tiny Aya, Tower (all NC); HY-MT1.5 (territory excludes the
   EU); PLaMo 3 Translate (registration and revenue cap); TranslateGemma (Gemma Terms pass-through
   and remote restriction).

### 7.2 What a prototype must check

- Build the fxtranslate helper on Linux, Windows (MSVC) and macOS (Intel and Apple Silicon) in CI,
  with and without `portable`; measure speed and memory on an ordinary laptop, and the `portable`
  slowdown.
- Load each v2 model file from a local mirror; check that Chinese (separate source and target
  vocabularies) and the shortlist work; check how fxtranslate handles a pivot.
- Translate real Medley text (OCR lines with errors, short captions, tags, a book chapter) for all
  seven languages and read the output; tags of one or two words may need a different path (for
  example a glossary) because sentence models handle single words poorly (**gap**, not tested).
- If the rten route is wanted: export one Opus-MT tiny model to ONNX, run it on rten 0.28, compare
  output and speed with the f16 safetensors in candle.

## 8. Gaps

- Which student type (tiny, base, base-memory) each v2 Firefox file is; whether files are compressed
  for transfer.
- Date and setup of Mozilla's COMET table (COMET model, NLLB and Opus-MT variants); the live
  [final evaluations](https://mozilla.github.io/translations/final-evals/) page did not load.
- Quality loss from pivoting through English.
- fxtranslate: Windows and macOS builds, speed with `portable`, behaviour on x86 CPUs without AVX2,
  pivot support, a laptop x86 benchmark.
- Opus-MT tiny on rten or tract (export, int8 operators, speed); int8 size; en→zh tiny model.
- Argos package licences and sizes; M2M-100 and MADLAD-400 quality for these seven languages.
- LLM speed and memory on laptop CPUs; Hy-MT2 support in candle or mistral.rs; TranslateGemma's
  55-language list; EuroLLM's language list; Qwen3.5 and Gemma 4 translation quality.
- Apple: language lists for macOS 15 and 26; whether non-English pairs pivot inside the framework.
- DeepL's current API plans and limits; Microsoft Translator S1 price.
- Size of `whatlang` and `lingua` in a binary.

## 9. Sources (all checked 2026-12-13)

| Topic                                            | Source                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Mozilla translations repo, licence, registry     | <https://github.com/mozilla/translations>, <https://mozilla.github.io/translations/docs/>                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Archived models repo, licence, COMET table       | <https://github.com/mozilla/firefox-translations-models>, <https://raw.githubusercontent.com/mozilla/firefox-translations-models/main/LICENSE>, <https://raw.githubusercontent.com/mozilla/firefox-translations-models/main/evaluation/comet-results.md>                                                                                                                                                                                                                                                                                            |
| Released model files and sizes                   | <https://firefox.settings.services.mozilla.com/v1/buckets/main/collections/translations-models/records>                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Student architectures                            | <https://raw.githubusercontent.com/mozilla/translations/main/docs/training/README.md>, <https://raw.githubusercontent.com/browsermt/students/master/train-student/models/student.tiny11/student.tiny11.yml>, <https://raw.githubusercontent.com/mozilla/translations/main/pipeline/train/configs/model/student.base-memory.yml>, <https://raw.githubusercontent.com/mozilla/translations/main/pipeline/train/configs/model/student.base.yml>                                                                                                        |
| Firefox pivot, SSE4.1, CLD2                      | <https://source.firefox.dev/docs/toolkit/components/translations/resources/01_overview.html>                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Release rule                                     | <https://mozilla.github.io/translations/firefox-models/>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| bergamot-translator, translateLocally, gemmology | <https://github.com/browsermt/bergamot-translator>, <https://github.com/XapaJIaMnu/translateLocally>, <https://github.com/mozilla/gemmology>, <https://raw.githubusercontent.com/mozilla/gemmology/master/LICENSE>                                                                                                                                                                                                                                                                                                                                  |
| fxtranslate                                      | <https://crates.io/api/v1/crates/fxtranslate>, <https://crates.io/api/v1/crates/fxtranslate/versions>, <https://docs.rs/crate/fxtranslate/latest/source/README.md>, <https://docs.rs/crate/fxtranslate/latest/source/Cargo.toml.orig>, <https://docs.rs/fxtranslate/latest/fxtranslate/>                                                                                                                                                                                                                                                            |
| Opus-MT base, ONNX export, pair lists            | <https://huggingface.co/api/models/Helsinki-NLP/opus-mt-en-de?blobs=true>, <https://huggingface.co/api/models/Xenova/opus-mt-en-de?blobs=true>, <https://huggingface.co/api/models?author=Helsinki-NLP&search=opus-mt-ru-&limit=200>, <https://huggingface.co/api/models?author=Helsinki-NLP&search=opus-mt-zh-&limit=200>, <https://huggingface.co/api/models?author=Helsinki-NLP&search=opus-mt-tc-big&limit=300>                                                                                                                                 |
| Opus-MT tiny                                     | <https://huggingface.co/api/models?author=Helsinki-NLP&search=opus-mt_tiny&limit=200>, <https://huggingface.co/collections/Helsinki-NLP/opustranslate>, <https://huggingface.co/api/models/Helsinki-NLP/opus-mt_tiny_eng-deu?blobs=true>, <https://huggingface.co/Helsinki-NLP/opus-mt_tiny_eng-deu/raw/main/config.json>, model cards linked in §3.1                                                                                                                                                                                               |
| HPLT                                             | <https://huggingface.co/api/models?author=HPLT&search=translate-en-&limit=100>                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Argos Translate                                  | <https://github.com/argosopentech/argos-translate>, <https://raw.githubusercontent.com/argosopentech/argospm-index/main/index.json>, <https://github.com/argosopentech/onmt-models>                                                                                                                                                                                                                                                                                                                                                                 |
| NLLB, M2M-100, MADLAD-400                        | <https://huggingface.co/api/models/facebook/nllb-200-distilled-600M?blobs=true>, <https://huggingface.co/api/models/facebook/m2m100_418M?blobs=true>, <https://huggingface.co/api/models/google/madlad400-3b-mt?blobs=true>                                                                                                                                                                                                                                                                                                                         |
| Hy-MT2, HY-MT1.5                                 | <https://huggingface.co/tencent/Hy-MT2-1.8B>, <https://huggingface.co/api/models/tencent/Hy-MT2-1.8B?blobs=true>, <https://huggingface.co/tencent/Hy-MT2-1.8B/raw/main/LICENSE.txt>, <https://huggingface.co/api/models/tencent/Hy-MT2-1.8B-GGUF?blobs=true>, <https://huggingface.co/collections/tencent/hy-mt2>, <https://arxiv.org/abs/2605.22064>, <https://huggingface.co/api/models/tencent/HY-MT1.5-1.8B>, <https://huggingface.co/tencent/HY-MT1.5-1.8B/raw/main/License.txt>                                                               |
| TranslateGemma, Gemma terms, Gemma 4             | <https://huggingface.co/google/translategemma-4b-it>, <https://huggingface.co/api/models/google/translategemma-4b-it>, <https://huggingface.co/api/models?author=google&search=translategemma&limit=40>, <https://gemma.ai/resources/terms/>, <https://huggingface.co/api/models?author=google&search=gemma-4&limit=40>, <https://blog.google/innovation-and-ai/technology/developers-tools/translategemma/> (via search snippet)                                                                                                                   |
| PLaMo 3 Translate                                | <https://huggingface.co/pfnet/plamo-3-translate-0.8b>, <https://huggingface.co/api/models?author=pfnet&search=plamo-3-translate&limit=50>                                                                                                                                                                                                                                                                                                                                                                                                           |
| Aya, Tower, EuroLLM, Qwen3.5                     | <https://huggingface.co/api/models?author=CohereLabs&search=aya&limit=60>, <https://huggingface.co/api/models?author=Unbabel&search=Tower&limit=60>, <https://huggingface.co/api/models?author=utter-project&search=EuroLLM&limit=60>, <https://huggingface.co/api/models?author=Qwen&search=Qwen3.5&limit=100>                                                                                                                                                                                                                                     |
| ct2rs, CTranslate2                               | <https://crates.io/api/v1/crates/ct2rs>, <https://docs.rs/crate/ct2rs/0.12.0/source/README.md>, <https://raw.githubusercontent.com/OpenNMT/CTranslate2/master/README.md>                                                                                                                                                                                                                                                                                                                                                                            |
| candle                                           | <https://crates.io/api/v1/crates/candle-transformers>, <https://raw.githubusercontent.com/huggingface/candle/main/README.md>, <https://github.com/huggingface/candle/tree/main/candle-examples/examples/marian-mt>, <https://raw.githubusercontent.com/huggingface/candle/main/candle-examples/examples/marian-mt/main.rs>, <https://raw.githubusercontent.com/huggingface/candle/main/candle-examples/examples/marian-mt/spm.rs>, <https://github.com/huggingface/candle/tree/main/candle-examples/examples/quantized-t5>                          |
| rten, rten-text, tract                           | <https://crates.io/api/v1/crates/rten>, <https://raw.githubusercontent.com/robertknight/rten/main/crates/rten-examples/README.md>, <https://raw.githubusercontent.com/robertknight/rten/main/crates/rten-examples/src/trocr.rs>, <https://docs.rs/rten-text/latest/rten_text/>, <https://docs.rs/rten-text/latest/rten_text/models/index.html>, <https://crates.io/api/v1/crates/tract-onnx>, <https://raw.githubusercontent.com/sonos/tract/main/onnx/src/ops/logic.rs>                                                                            |
| ort, rust-bert, llama-cpp-2, mistralrs           | <https://crates.io/api/v1/crates/ort>, <https://crates.io/api/v1/crates/rust-bert>, <https://crates.io/api/v1/crates/llama-cpp-2>, <https://crates.io/api/v1/crates/mistralrs>                                                                                                                                                                                                                                                                                                                                                                      |
| Tokenisers, language detection                   | <https://crates.io/api/v1/crates/sentencepiece>, <https://github.com/danieldk/sentencepiece>, <https://docs.rs/crate/tokenizers/latest/source/Cargo.toml.orig>, <https://crates.io/api/v1/crates/kitoken>, <https://github.com/Systemcluster/kitoken>, <https://crates.io/api/v1/crates/rust_tokenizers>, <https://crates.io/api/v1/crates/whatlang>, <https://crates.io/api/v1/crates/lingua>                                                                                                                                                      |
| Apple Translation                                | <https://developer.apple.com/tutorials/data/documentation/translation.json>, <https://developer.apple.com/tutorials/data/documentation/translation/translationsession.json>, <https://developer.apple.com/tutorials/data/documentation/translation/translationsession/init(installedsource:target:).json>, <https://developer.apple.com/tutorials/data/documentation/translation/languageavailability.json>, <https://www.apple.com/macos/feature-availability/>, <https://support.apple.com/guide/mac-help/translate-text-on-mac-mchldd8b3c15/mac> |
| Swift bridges                                    | <https://crates.io/api/v1/crates/objc2-translation> (404), <https://crates.io/api/v1/crates/swift-rs>, <https://crates.io/api/v1/crates/swift-bridge>                                                                                                                                                                                                                                                                                                                                                                                               |
| Windows                                          | <https://learn.microsoft.com/en-us/windows/ai/apis/>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Online services                                  | <https://cloud.google.com/translate/pricing?hl=en>, <https://azure.microsoft.com/en-us/pricing/details/translator/>, <https://developers.deepl.com/docs/getting-started/intro>, <https://developers.deepl.com/docs/resources/usage-limits>, <https://github.com/LibreTranslate/LibreTranslate>                                                                                                                                                                                                                                                      |
