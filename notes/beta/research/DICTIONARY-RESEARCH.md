# Offline dictionary packs and online translation services for Medley

Research date: 2026-12-13. Every fact below was read on that day from the linked page (official
documentation, pricing pages, terms, licences, dataset pages, crates.io's JSON API, docs.rs),
unless the line says otherwise. Scope: a "look up this word" dictionary for Medley (Rust + Slint,
MIT OR Apache-2.0, Linux, Windows, macOS, heavy parts as optional plugins), one offline pack per
word language, and online translation through the person's own key. Languages: English, German,
Simplified Chinese, Russian, French, Italian, Spanish. The offline translator (fxtranslate with
Firefox Translations models) is covered in TRANSLATE-RESEARCH.md and is not repeated here.

Nothing was downloaded, installed or built, and no account was created. **gap** marks a fact that
could not be confirmed from a primary source. **estimate** marks a figure that was worked out, not
measured. Nothing here is legal advice.

## 1. Summary tables

### 1.1 Dictionary data

"Size anchor" is a measured file size of a finished dictionary built from the same data by
another project (wty, see 2.4). The pruned Medley pack sizes are estimates (see 2.5).

| Source                                                        | Licence                                                                                                           | Word languages / gloss language                                             | Raw size                                                                                                                                                                      | Size anchor (built dictionary)                                                                                                                                       | Fields                                                                                                                                      | Verdict                                                               |
| ------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| **Wiktionary, English edition, via kaikki.org (wiktextract)** | CC BY-SA 4.0 and GFDL (text); audio files have their own licences                                                 | All seven; glosses in English                                               | All languages: 24.8 GB JSONL, 2.9 GB gzip. One language (post-processed, deprecated files): en 3.2 GB, de 1.0 GB, es 1.0 GB, zh 1.1 GB, ru 904.6 MB, it 743.3 MB, fr 565.5 MB | Yomitan zip (verbose, with etymology and examples): de 17.3 MB, ru 26.2, fr 11.2, it 17.4, es 21.9, zh 21.3, en 110.5 MB                                             | POS, senses, tags, IPA, audio links, examples, inflection tables (`forms`), `form_of` and `alt_of` links, translations, synonyms, etymology | **Recommended** base for en, de, fr, it, es, ru; second source for zh |
| Wiktionary, other editions, via kaikki.org                    | Same                                                                                                              | Native glosses: de, fr, es, ru, zh, it editions (marked "work in progress") | gzip: fr 702.5 MB, de 295.8 MB, ru 294.6 MB, zh 223.6 MB, es 98.4 MB, it 41.8 MB                                                                                              | Monolingual: de-de 54.7 MB, fr-fr 76.6, ru-ru 83.7, es-es 22.3, it-it 13.3, zh-zh 8.7. English words with native glosses: en-de 2.0, en-fr 8.5, en-ru 5.0, en-zh 5.5 | Same schema family, glosses in the edition's language                                                                                       | Later add-on for native-language glosses                              |
| **CC-CEDICT** (MDBG)                                          | CC BY-SA 4.0                                                                                                      | Chinese; English glosses                                                    | 125,576 entries (release 2026-12-11)                                                                                                                                          | Zip about 3.2 MB (third-party listing, **gap**)                                                                                                                      | Traditional, simplified, pinyin with tone numbers, glosses, measure words (`CL:`)                                                           | **Recommended** core for zh                                           |
| OpenRussian                                                   | CC BY-SA 4.0 (GitHub data repo)                                                                                   | Russian; English and German translations                                    | CSV sizes **gap**                                                                                                                                                             | -                                                                                                                                                                    | Words, translations, declensions (site); stress column not confirmed (**gap**)                                                              | Optional for ru                                                       |
| OpenCorpora dictionary (as packaged for pymorphy)             | CC BY-SA 3.0 (data), MIT (code)                                                                                   | Russian morphology                                                          | pymorphy3-dicts-ru wheel 8.4 MB                                                                                                                                               | -                                                                                                                                                                    | Lemma and all forms with grammatical tags                                                                                                   | Optional fallback for Russian forms                                   |
| lemmatization-lists (Měchura)                                 | ODbL-1.0                                                                                                          | en 41,760 pairs, de 358,473, fr 224,002, it 341,074, es 497,560, ru 537,810 | -                                                                                                                                                                             | -                                                                                                                                                                    | form, lemma pairs only                                                                                                                      | Avoid: ODbL share-alike clashes with CC BY-SA in one pack             |
| FreeDict                                                      | Mostly GPL for older dictionaries; CC BY-SA 3.0 for WikDict imports                                               | Many pairs; deu-eng 517,534 headwords (version 1.9-fd1)                     | deu-eng: StarDict 36.4 MB, dictd 21.0 MB                                                                                                                                      | -                                                                                                                                                                    | Translations, little structure                                                                                                              | Not recommended (GPL data, uneven)                                    |
| WikDict                                                       | CC BY-SA ("Data from Wiktionary via DBnary")                                                                      | Pairs with German or English only                                           | Sizes **gap**                                                                                                                                                                 | -                                                                                                                                                                    | Translations; SQLite per pair                                                                                                               | Not needed (same Wiktionary source)                                   |
| Open English WordNet 2026                                     | CC BY 4.0                                                                                                         | English                                                                     | 161,925 words, 120,579 synsets (released 2026-12-11)                                                                                                                          | -                                                                                                                                                                    | Definitions, synonyms, relations; no IPA or inflections                                                                                     | Optional, not needed                                                  |
| Open Multilingual Wordnet (other languages)                   | Mixed: French WOLF CeCILL-C, Italian and Spanish CC BY 3.0, Chinese "wordnet"                                     | Lemmas mapped to English synsets; no German or Russian in the OMW 1 list    | -                                                                                                                                                                             | -                                                                                                                                                                    | Spanish definitions explicitly not included                                                                                                 | Not recommended                                                       |
| OdeNet (German wordnet)                                       | CC BY-SA 4.0                                                                                                      | German                                                                      | **gap**                                                                                                                                                                       | -                                                                                                                                                                    | Synsets, some German definitions                                                                                                            | Not needed                                                            |
| RuWordNet                                                     | Page says both "non-commercial use" and CC BY-SA 4.0                                                              | Russian                                                                     | about 111,500 words                                                                                                                                                           | -                                                                                                                                                                    | Synsets; XML by e-mail request                                                                                                              | Avoid: unclear terms                                                  |
| Hunspell dictionaries                                         | en MIT AND BSD; de GPL-2.0 OR GPL-3.0; fr MPL-2.0; it GPL-3.0; es GPL-3.0 OR LGPL-3.0 OR MPL-1.1; ru BSD-3-Clause | Spelling                                                                    | -                                                                                                                                                                             | -                                                                                                                                                                    | Affix rules, no glosses                                                                                                                     | Not for lemmas                                                        |

### 1.2 Online translation services (the person's own key)

Prices in USD. LLM prices are per million tokens; MT prices per million characters.

| Service                          | Endpoint and key                                                                                                                                                                                   | Free use                                                                                            | Price                                                                                                                                                                    | Training on submitted text                                                                | Retention                                                                                                                   | Glossary or context                                                                                                                                                                                                              |
| -------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **DeepL API**                    | `POST https://api.deepl.com/v2/translate` (free keys end in `:fx` and use `api-free.deepl.com`); header `Authorization: DeepL-Auth-Key <key>`                                                      | Plan "DeepL API Developer" is free; third-party pages say a one-time 1 M character credit (**gap**) | "DeepL API Growth": third-party pages say $32.50 a month (or $26 billed yearly) with 1 M characters, $27.50 per extra million (**gap**: no official price page readable) | Paid: content used "solely" to provide the service. Free plan: not stated (**gap**)       | Paid: only as technically needed, debug copies up to 72 h. **Free plan: DeepL may store content perpetually** (Terms 3.3.2) | `context` (not billed), glossaries v2 and v3 (multilingual), `custom_instructions` (up to 10 x 300 characters), style rules, translation memories                                                                                |
| **Google Cloud Translation**     | Basic v2: `POST https://translation.googleapis.com/language/translate/v2`, key in `x-goog-api-key` header. Advanced v3 **does not accept API keys**                                                | First 500,000 characters a month (a $10 monthly credit shared by Basic and Advanced)                | NMT $20 per M characters; Translation LLM $10 per M (input and output each metered); adaptive $25 per M                                                                  | "does not use the content you send to train"                                              | "held briefly in-memory"                                                                                                    | Glossaries and contextual glossary only in v3 (needs a service account, Cloud Storage); none in v2                                                                                                                               |
| **Microsoft Translator (Azure)** | `POST https://api.cognitive.microsofttranslator.com/translate?api-version=3.0&to=..`; headers `Ocp-Apim-Subscription-Key` and `Ocp-Apim-Subscription-Region` (regional or multi-service resources) | F0: 2 M characters a month                                                                          | S1 $10 per M characters (custom $40, documents $15)                                                                                                                      | Not stated as such; text is not stored                                                    | Text translation "doesn't store customer data" (No Trace)                                                                   | v3.0: dynamic dictionary markup (proper nouns), Custom Translator category. New API `2026-06-06`: NMT or LLM (for example GPT-5.1) per request, up to 5 reference pairs, tone and gender; LLM needs a Microsoft Foundry resource |
| **Anthropic API (Claude)**       | `POST https://api.anthropic.com/v1/messages`; `Authorization: Bearer <key>` (or legacy `x-api-key`), `anthropic-version: 2026-10-21`                                                               | None; minimum credit purchase $5                                                                    | Per M tokens in / out: Haiku 5.5 $0.10 / $0.50; Sonnet 5.5 $2 / $10; Opus 5.5 $4 / $20; Fable 5.2 $8 / $40; Batch 50 % off                                               | Not by default ("may not train models on Customer Content"); feedback and opt-in excepted | Deleted within 30 days; flagged content up to 2 years                                                                       | Anything in the prompt; prompt caching makes a reused glossary cheap                                                                                                                                                             |
| **OpenAI API (ChatGPT models)**  | `POST https://api.openai.com/v1/responses`; `Authorization: Bearer <key>`                                                                                                                          | None stated for text models                                                                         | Per M tokens in / out: gpt-6-luna $0.10 / $0.50; gpt-6.1-terra $1 / $5; gpt-6.2-sol $2 / $10; gpt-6.3-astra (flagship) $8 / $40; gpt-5.4-mini $0.75 / $4.50              | Not by default (opt-in only)                                                              | Abuse-monitoring logs up to 30 days; Responses API state 30 days unless `store=false`                                       | Anything in the prompt                                                                                                                                                                                                           |
| LibreTranslate (self-hosted)     | `POST <server>/translate` with `q`, `source` (`auto`), `target`, `format`, optional `api_key`                                                                                                      | Free on one's own server                                                                            | -                                                                                                                                                                        | Own server                                                                                | Own server                                                                                                                  | None                                                                                                                                                                                                                             |

**Rough cost per million characters of European-language text through an LLM (estimate,
assuming 1 token per 3 characters and an output as long as the input, without thinking tokens
or prompt overhead):** Claude Haiku 5.5 about $0.20, gpt-6-luna about $0.20, gpt-5.4-mini about
$1.75, gpt-6.1-terra about $2, Claude Sonnet 5.5 and gpt-6.2-sol about $4, Claude Opus 5.5 about
$8. Compare Microsoft $10, Google $20, DeepL about $25-27.50. Chinese text uses more tokens per
character, so its cost per character is higher (**gap**: not measured).

### 1.3 Rust crates

| Need                         | Crate (version, date)                                                                                         | Licence                                                   | Maturity                                                                                   | Verdict                                             |
| ---------------------------- | ------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------- | ------------------------------------------------------------------------------------------ | --------------------------------------------------- |
| Word index                   | `fst` 0.4.7 (2021-06)                                                                                         | Unlicense OR MIT                                          | 37.8 M downloads; stable, untouched since 2021                                             | **Recommended**                                     |
| Alternative store            | `rusqlite` 0.44.0 (2026-12-10)                                                                                | MIT                                                       | 188 M downloads; `bundled` SQLite has FTS5 compiled in                                     | Fallback if full-text search over glosses is wanted |
| Decompression                | `ruzstd` 0.9.1 (2026-10-11)                                                                                   | MIT                                                       | Pure Rust zstd decoder, 91.5 M downloads                                                   | **Recommended**                                     |
| Decompression (C)            | `zstd` 0.13.x / 0.14.5 (2026-11-24)                                                                           | MIT up to 0.13.3; **BSD-3-Clause from 0.13.6 and 0.14.x** | 543 M downloads; needs a C compiler                                                        | Only for the pack builder                           |
| Memory mapping               | `memmap2` 0.9.12                                                                                              | MIT OR Apache-2.0                                         | Already in Medley                                                                          | Use                                                 |
| Normalising keys             | `unicode-normalization` 0.1.26, `unicode-segmentation` 1.13/1.14                                              | MIT OR Apache-2.0                                         | Already in Medley                                                                          | Use                                                 |
| Stemming fallback            | `rust-stemmers` 1.2.0 (2019-11)                                                                               | MIT / BSD-3-Clause                                        | 48 M downloads; Snowball for en, de, fr, it, es, ru and 12 more                            | Use as last fallback only                           |
| Russian morphology           | `rsmorphy` 0.4.0 (2018-08)                                                                                    | MIT / Apache-2.0                                          | Says "WIP"; 12,796 downloads                                                               | Not recommended                                     |
| Lemmas via LanguageTool data | `nlprule` 0.6.4 (2021-04)                                                                                     | MIT OR Apache-2.0                                         | Stale                                                                                      | Not recommended                                     |
| Hunspell                     | `spellbook` 0.4.2 (2026-06)                                                                                   | MPL-2.0                                                   | Alpha; check and suggest, no stem API                                                      | Not for lemmas                                      |
| Chinese words                | `icu_segmenter` 2.4.0 (2026-10-22)                                                                            | Unicode-3.0                                               | **Already in Medley** (through `parley_engine`); dictionary model for Chinese and Japanese | **Recommended** first                               |
| Chinese words                | `jieba-rs` 0.12.0 (2026-12-06)                                                                                | MIT                                                       | 6.6 M downloads; crate 4.9 MB with embedded dictionary                                     | Optional                                            |
| Chinese words                | `charabia` 0.10.0 (2026-08)                                                                                   | MIT                                                       | Meilisearch tokenizer; wraps jieba and more                                                | Too broad                                           |
| Pack builder reference       | `wty` 0.9.0 (2026-10)                                                                                         | MIT                                                       | Rust converter from kaikki data to Yomitan; 248 downloads                                  | Read for ideas                                      |
| HTTP                         | `ureq` 3.6.0 (2026-12-05)                                                                                     | MIT OR Apache-2.0                                         | 309 M downloads; blocking; `rustls`, `platform-verifier`, `json`, `socks-proxy` features   | **Recommended**                                     |
| JSON                         | `serde_json` 1.0.157                                                                                          | MIT OR Apache-2.0                                         | Already in Medley                                                                          | Use                                                 |
| DeepL client                 | `deepl` 0.8.2 (2026-09-17)                                                                                    | MIT                                                       | Community; listed by DeepL's own docs                                                      | Not needed                                          |
| Google client                | `google-cloud-translation-v3` 1.15.0 (2026-09-25)                                                             | Apache-2.0                                                | Official Google; v3 only, so no API keys                                                   | Not suitable for own-key use                        |
| OpenAI client                | `async-openai` 0.43.0 (2026-11-01)                                                                            | MIT                                                       | Community; listed by OpenAI as community library                                           | Not needed                                          |
| Many providers               | `genai` 0.7.7 (2026-12-03), `rig-core` 0.47.2 (2026-12-02)                                                    | MIT OR Apache-2.0; MIT                                    | Active, async                                                                              | Not needed                                          |
| Anthropic, Microsoft clients | No official Rust SDK (Anthropic lists Python, TypeScript, C#, Go, Java, PHP, Ruby); no Translator crate found | -                                                         | -                                                                                          | Plain HTTP                                          |
| Key storage                  | `keyring` 4.2.0 (2026-08)                                                                                     | MIT OR Apache-2.0                                         | 48.7 M downloads; v4 advises apps to use `keyring-core` plus store crates                  | **Recommended** (details **gap**)                   |

## 2. Recommendation

### 2.1 One source per language

| Word language | Pack source                                                  | Why                                                                                                                                                                       |
| ------------- | ------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| English       | English Wiktionary (kaikki)                                  | Senses, IPA, inflections, `form_of` ("went" is "Simple past of go", form of _go_)                                                                                         |
| German        | English Wiktionary                                           | Good inflection coverage ("ging": "first/third-person singular preterite of gehen")                                                                                       |
| French        | English Wiktionary                                           | Same schema as the others                                                                                                                                                 |
| Italian       | English Wiktionary                                           | Same                                                                                                                                                                      |
| Spanish       | English Wiktionary                                           | Same                                                                                                                                                                      |
| Russian       | English Wiktionary                                           | Stress marks in headwords and forms (кни́га, кни́ги, кни́гу), `form_of` for case forms ("книги" is genitive singular and nominative plural of кни́га), declension tables, IPA |
| Chinese       | CC-CEDICT, plus English Wiktionary entries that CEDICT lacks | Compact, pinyin, both scripts, updated (2026-12-11); Wiktionary adds zhuyin, IPA, Cantonese and examples                                                                  |

All seven packs then have English glosses and one licence (CC BY-SA 4.0). Native-language glosses
(German words explained in German, and so on) can come later as add-on packs from the German,
French, Spanish, Russian, Chinese and Italian editions. Those editions cover far fewer foreign
words: the Russian edition has about 588,000 Russian senses but about 120,000 German and 105,000
English senses; the German edition about 80,000 English senses.

### 2.2 Pack design

1. **Build packs offline**, in an `xtask` on the owner's machine or CI, never in the app. Stream
   the 2.9 GB gzip file (English edition) line by line and keep entries whose `lang_code` is the
   pack's language; kaikki's per-language files are marked deprecated and "will be removed".
2. **Keep per entry:** headword, POS, glosses with their tags (for example "obsolete"), one or two
   IPA strings, at most two short examples, the Wiktionary page title (for the attribution link),
   and links to lemmas. **Drop:** etymology, quotations, translation tables, categories,
   templates, audio.
3. **Lemma index:** add every `form` from each lemma's inflection table and every `form_of` entry
   to a form-to-lemma map. Keys are NFC, case-folded; for Russian, keys drop the stress mark
   (U+0301) and map ё to е, while the displayed text keeps them.
4. **Chinese:** follow Wiktionary's simplified-to-traditional soft redirects (学习 has no gloss of
   its own; 學習 carries the senses and the pinyin _xuéxí_). Convert CEDICT tone numbers to tone
   marks for display.
5. **File layout:** a small header (format version, dump dates, licence and attribution text),
   an `fst::Map` from normalised key to entry id, and entries in zstd blocks of a few tens of KB
   with an offset table. Memory-map the file with `memmap2`, decode blocks with `ruzstd`.
6. **Lookup order in the app:** exact key, then the form index, then a Levenshtein search in the
   `fst` (distance 1, helpful for OCR mistakes), then a Snowball stem from `rust-stemmers` as a
   prefix search. For Chinese, take the word around the selection by longest match against the
   pack's headwords, or by `icu_segmenter`'s word segmenter, which Medley already pulls in.

### 2.3 Expected pack sizes (estimate)

The method: the wty Yomitan dictionaries (2.4) hold the same data with etymology, all examples and
deflate zip. Dropping etymology, quotations and most examples and using zstd with a trained
dictionary should leave **30-50 %** of those sizes. This is a judgement, not a measurement; the
first pack builder run (German) should measure it.

| Pack                                                                | Size anchor (wty main)                  | Pruned Medley pack (estimate) |
| ------------------------------------------------------------------- | --------------------------------------- | ----------------------------- |
| German                                                              | 17.3 MB                                 | 5-9 MB                        |
| Russian                                                             | 26.2 MB                                 | 8-13 MB                       |
| French                                                              | 11.2 MB                                 | 3.5-5.5 MB                    |
| Italian                                                             | 17.4 MB                                 | 5-9 MB                        |
| Spanish                                                             | 21.9 MB                                 | 6.5-11 MB                     |
| Chinese (CEDICT core plus Wiktionary extras)                        | CEDICT zip about 3.2 MB; wty zh 21.3 MB | 4-8 MB                        |
| English, full                                                       | 110.5 MB                                | 33-55 MB                      |
| English, core (lemmas with real senses, no obsolete or rare senses) | -                                       | 15-25 MB                      |

A person who reads one foreign language downloads one pack of about 4-13 MB. All seven: about
70-110 MB with the full English pack. The smallest possible variant, a word list built from
Wiktionary translation tables, is 0.3-4.3 MB (wty "gloss" files) but has no senses or POS.

### 2.4 Licence duties for the packs

Wiktionary text is under CC BY-SA 4.0 and the GFDL; re-users may follow either. Use CC BY-SA 4.0
only: its duties (credit, link, notice, share-alike) fit a data file. The GFDL's copy conditions
were not reviewed here.

1. **The pack is CC BY-SA 4.0.** A shortened pack is "Adapted Material", and putting a
   substantial part of Wiktionary into a database makes that database Adapted Material too
   (Section 4). Its licence must be BY-SA 4.0 or later (Section 3(b)).
2. **Attribution:** in the pack header, in Medley's About box and in the dictionary panel: "From
   Wiktionary (wiktionary.org), by its contributors, CC BY-SA 4.0", with a link to each entry's
   Wiktionary page where practical. The Wikimedia Terms of Use accept a link to the page as credit
   to its authors, and CC BY-SA 4.0 accepts "a URI or hyperlink" where reasonable. Courtesy, not
   duty: credit kaikki.org and wiktextract (Tatu Ylonen, LREC 2022).
3. **Say it was changed:** "Extracted and shortened by Medley's pack builder from the dump of
   <date>." The Terms of Use require that modifications be indicated.
4. **Licence notice:** link to the CC BY-SA 4.0 legal code in the pack and the panel.
5. **No technical lock:** do not encrypt packs in a way that stops reuse (Section 2(a)(5)). A
   documented open format is the safe choice; a signature for integrity does not restrict reuse.
6. **CC-CEDICT** is also CC BY-SA 4.0, so a combined Chinese pack is fine with both credits.
   OpenCorpora and FreeDict's WikDict pairs are CC BY-SA 3.0, which allows adaptations under a
   later version with the same elements, so they can go into a 4.0 pack. ODbL data
   (lemmatization-lists) cannot go into the same pack.
7. **Audio:** Commons files have their own licences, file by file. Do not put audio in packs; if
   pronunciation audio is offered later, fetch it online with each file's own credit.
8. **Medley's code stays MIT OR Apache-2.0.** The program reads a separate data file and is not
   derived from the dictionary text, so share-alike applies to the packs only (interpretation,
   not legal advice).

### 2.5 Online translation

1. **Plain HTTP** with `ureq` (rustls with `platform-verifier`, so system certificates work on
   all three platforms) and `serde_json`. Four small adapters; no async runtime, no SDK.
2. **Keys** live in the system credential store (Keychain, Credential Manager, Secret Service)
   through `keyring`, never in a plain config file. DeepL's terms say credentials "may not be
   stored in configuration files in plain text" (8.3.5). Never log keys; Google's key goes in the
   `x-goog-api-key` header, not the URL.
3. **Default choices per service:**
   - DeepL: pick the endpoint from the `:fx` suffix; send nearby sentences in `context` (free).
     Warn people on the free Developer plan that DeepL may keep their text.
   - Google: v2 Basic only (API keys). Glossaries and Translation LLM need v3 and a service
     account, which is too much to ask of a person.
   - Microsoft: v3.0 with key and region. The `2026-06-06` API with LLMs needs a Foundry resource;
     leave it for later.
   - Claude: `claude-haiku-5-5` as the default (cheapest; $0.10 / $0.50), effort `low`;
     Sonnet 5.5 as the quality choice. Put the glossary and surrounding text in a cached system
     prompt.
   - OpenAI: `gpt-6-luna` as the default, `gpt-6.1-terra` as the quality choice; send
     `store: false`.
4. **Show cost and data facts** in the settings: who sees the text, whether it may be kept, and the
   price per million characters or tokens.

## 3. Wiktionary via kaikki.org in detail

### 3.1 What exists

- kaikki.org publishes wiktextract output for the English edition and 20 other editions: Chinese,
  Czech, Dutch, French, German, Greek, Indonesian, Italian, Japanese, Korean, Kurdish, Malay,
  Polish, Portuguese, Russian, Simple English, Spanish, Thai, Turkish, Vietnamese. The other
  editions are "work in progress". ([raw data page](https://kaikki.org/dictionary/rawdata.html))
- The English edition covers "hundreds of languages" with English glosses; the current files come
  from the enwiktionary dump of 2026-10-01, extracted 2026-10-30. The German and Russian edition
  pages say 2026-12-11 extraction from dumps of 2026-12-01 and 2026-12-02. Data is "updated
  regularly (usually at least once a week)".
- Raw files: `raw-wiktextract-data.jsonl` 24.8 GB (2.9 GB gzip) for the English edition.
  Per-edition gzip sizes are in table 1.1. The audio bundle is 20.4 GB, about 942,000 files.
- Per-language pages for the English edition (each marks its post-processed JSONL as
  "DEPRECATED", to be removed):

| Language | Distinct word forms | Post-processed JSONL |
| -------- | ------------------- | -------------------- |
| English  | 1,396,111           | 3.2 GB               |
| Spanish  | 775,464             | 1.0 GB               |
| Italian  | 589,642             | 743.3 MB             |
| Russian  | 428,275             | 904.6 MB             |
| French   | 391,323             | 565.5 MB             |
| German   | 353,033             | 1.0 GB               |
| Chinese  | 308,751             | 1.1 GB               |

### 3.2 Fields (from the wiktextract README)

- Entry: `word`, `pos`, `lang`, `lang_code`, `senses`, `forms` (each with `form` and `tags`),
  `sounds`, `categories`, `topics`, `translations`, `etymology_text` and related, `descendants`,
  linkages (`synonyms`, `antonyms`, `hypernyms`, `derived`, `related` and more), `wikidata`,
  `head_templates`, `inflection_templates`.
- Sense: `glosses`, `raw_glosses`, `tags`, `categories`, `topics`, `alt_of`, `form_of` (each with
  `word` and optional `extra`), sense-level linkages and translations, `senseid`, `examples` (with
  `text` and optional `ref`, `english`, `type`).
- Sound: `ipa`, `enpr`, `audio` (Commons file name), `ogg_url`, `mp3_url`, `homophones`,
  `hyphenation`, `tags`, `text`.
- Checked examples on kaikki.org: "went" (verb sense "Simple past of go", form of _go_; IPA
  /wɛnt/; UK and US audio); "книги" (two `form_of` senses pointing to кни́га; IPA [ˈknʲiɡʲɪ]);
  "книга" (gloss "book", declension table with stress, audio Ru-книга.ogg, examples with
  translations); "ging" (form of _gehen_); 學習 (verb, pinyin _xuéxí_, zhuyin, IPA, Jyutping);
  学习 (soft redirect, no gloss).
- Code licence: MIT ("certain files have different open source licenses").

### 3.3 Licence statements

- kaikki.org's German and Russian edition pages: data "made available under the same licenses as
  Wiktionary - both CC-BY-SA and GFDL". The English-edition pages state no licence; they ask for
  a citation of the LREC 2022 paper in academic work and say a link "would also be greatly
  appreciated".
- [Wiktionary:Copyrights](https://en.wiktionary.org/wiki/Wiktionary:Copyrights): text dual-licensed
  under CC BY-SA 4.0 and the GFDL; under CC BY-SA "your materials have to be licensed under the
  same, similar, or compatible license"; external material keeps its own terms.
- [Wikimedia Terms of Use](https://foundation.wikimedia.org/wiki/Policy:Terms_of_Use) (in force
  since 2023-06-07): reusers may follow either licence; credit by link or URL to the page, a stable
  copy that credits authors, or a list of all authors; changes licensed under CC BY-SA 4.0 or later
  and marked as changed; a licence notice with each copy; media files have their own licences.
- [CC BY-SA 4.0 legal code](https://creativecommons.org/licenses/by-sa/4.0/legalcode.en): Sections
  3(a)(1)-(2), 3(b)(1), 4 (databases) and 2(a)(5) (no added restrictions or technical measures), as
  used in 2.4.

### 3.4 Existing builds of the same data (size anchors)

[wty](https://github.com/yomidevs/wiktionary-to-yomitan) (Rust, MIT, crate 0.9.0) converts kaikki
data into Yomitan dictionaries. Its release dataset on Hugging Face (version 2026-10-22, licence
CC BY-SA 4.0) lists these sizes (bytes read from the Hugging Face API). "main" dictionaries are
"verbose", with etymology and examples, and hold both lemmas and forms; "gloss" files are built from
translation tables; "ipa" files hold pronunciations only.

| Pair (word language, gloss language) | main        | gloss     | ipa        |
| ------------------------------------ | ----------- | --------- | ---------- |
| de-en                                | 17,318,061  | 4,320,392 | 1,549,435  |
| ru-en                                | 26,228,831  | 1,468,447 | 6,129,644  |
| fr-en                                | 11,171,590  | 2,623,612 | 1,877,241  |
| it-en                                | 17,357,566  | 1,068,318 | 1,267,350  |
| es-en                                | 21,857,656  | 323,225   | 3,469,333  |
| zh-en                                | 21,332,823  | 658,491   | 29,963,442 |
| en-en                                | 110,539,099 | -         | 2,761,391  |
| de-de                                | 54,735,836  | -         | 12,814,935 |
| ru-ru                                | 83,735,713  | -         | 6,533,970  |
| fr-fr                                | 76,577,591  | -         | 19,179,029 |
| es-es                                | 22,258,062  | -         | 9,964,824  |
| it-it                                | 13,269,582  | -         | 666,515    |
| zh-zh                                | 8,654,095   | -         | 19,381,138 |
| en-de                                | 2,041,314   | 3,325,391 | 461,707    |
| en-fr                                | 8,479,237   | 3,000,666 | 791,467    |
| en-ru                                | 5,036,705   | 3,281,661 | 228,382    |
| en-zh                                | 5,542,609   | 104,302   | 301,900    |

## 4. Alternatives in detail

- **CC-CEDICT** ([MDBG page](https://www.mdbg.net/chinese/dictionary?page=cc-cedict)): CC BY-SA
  4.0, 125,576 entries, latest release 2026-12-11 21:45 GMT, files
  `cedict_1_0_ts_utf-8_mdbg.zip` and `.txt.gz`. Line format ([CC-CEDICT wiki](https://cc-cedict.org/wiki/syntax)):
  `Traditional Simplified [pin1 yin1] /gloss; gloss/gloss/`; tone 5 is the light tone; ü written
  `u:`; measure words as `CL:座[zuo4],個|个[ge4]`; variants marked "also written" or "variant of".
  Size: the MDBG page gives none; a search snippet of an openSUSE package listing shows the zip at
  3.18 MB (**gap**: not confirmed on a page I could open).
- **FreeDict** ([downloads](https://freedict.org/downloads/), [database JSON](https://freedict.org/freedict-database.json)):
  pairs among the seven languages exist (for example eng-deu 460,315 and deu-eng 517,534 headwords,
  version 1.9-fd1; many pairs at version 2026.12.07 with 4,000-70,000 headwords). The 2026.12.07
  pairs are WikDict imports; Debian's copyright file for `freedict-wikdict` marks every pair
  CC-BY-SA-3.0. The FreeDict overview says dictionaries are under "the GNU GPL or similar" and to
  check each one; Debian credits deu-eng to Frank Richter and Horst Eyermann under a GPL-based
  licence file (from search results, not opened). deu-eng 1.9-fd1 sizes: source 18.2 MB, dictd 21.0 MB, StarDict 36.4 MB, slob 44.1 MB.
- **WikDict** ([download page](https://www.wikdict.com/page/download)): StarDict, Kobo, SQLite
  ("contains all information available on the website") and TEI; pairs with German or English
  only; "Data from Wiktionary via DBnary licensed under the Creative Commons Attribution-ShareAlike
  License". No sizes or dates on the page.
- **Wordnets:** [Open English WordNet](https://github.com/globalwordnet/english-wordnet) 2026 Edition
  (released 2026-12-11, CC BY 4.0, 161,925 words, 120,579 synsets; formats GWN-LMF XML, JSON, RDF,
  WNDB). [OMW 1](https://omwn.org/omw1.html): Princeton WordNet "wordnet" licence, French WOLF
  CeCILL-C, Italian MultiWordNet CC BY 3.0, Spanish MCR CC BY 3.0 (no Spanish definitions), Chinese
  Open Wordnet "wordnet"; no German or Russian listed. [OdeNet](https://github.com/hdaSprachtechnologie/odenet)
  CC BY-SA 4.0 with some German definitions. [RuWordNet](https://ruwordnet.ru/en) says both
  "non-commercial use" and CC BY-SA 4.0. Wordnets lack IPA and inflections, so they add little.
  The Princeton licence page refused the fetch (403, **gap**).
- **Russian:** [OpenRussian about page](https://en.openrussian.org/about) says the data "is free for
  download by everyone" and lists Wiktionary, Starling, Tatoeba and Shtooka as sources; its
  [GitHub repository](https://github.com/Badestrand/russian-dictionary) is CC BY-SA 4.0 with four
  CSV files, described as "a bit outdated" next to the TogetherDB database. Whether the CSVs carry
  stress marks was not confirmed (**gap**). OpenCorpora's own site showed only a web server page
  (**gap**); [pymorphy3-dicts-ru](https://pypi.org/project/pymorphy3-dicts-ru/) states data under CC
  BY-SA 3.0 and code under MIT, 8.4 MB wheel, last release 2022-01-08.
  [pymorphy3](https://github.com/no-plagiarism/pymorphy3) is MIT, a continuation of the unmaintained
  pymorphy2. CC BY-SA 3.0 Section 4(b) allows adaptations under "a later version of this License".
- **Lemma lists:** [lemmatization-lists](https://github.com/michmech/lemmatization-lists), ODbL-1.0,
  tab-separated lemma and form pairs (counts in table 1.1).
- **Hunspell:** licences per [wooorm/dictionaries](https://github.com/wooorm/dictionaries) (table
  1.1); `spellbook` checks and suggests but has no stem API.

## 5. Rust crates in detail

### 5.1 Lookup and storage

- [`fst`](https://docs.rs/fst/latest/fst/): `Set` and `Map` (byte-string keys to `u64`) as finite
  state transducers that share prefixes and suffixes; can be searched from any `AsRef<[u8]>`, so
  from a memory map; automata for Levenshtein distance (`levenshtein` feature), regular
  expressions and prefixes; range queries; keys must be inserted in sorted order.
- [`rusqlite`](https://crates.io/crates/rusqlite) 0.44.0: the bundled build sets
  `SQLITE_ENABLE_FTS5`, `FTS3`, `JSON1` and `RTREE` unconditionally
  ([build.rs](https://raw.githubusercontent.com/rusqlite/rusqlite/master/libsqlite3-sys/build.rs)).
  Easier queries and full-text search over glosses ("which German word means 'book'?"), at the cost
  of larger files and a C build.
- `ruzstd` 0.9.1 is a pure Rust decoder (no C compiler on Windows or macOS); the `zstd` crate binds
  the C library and changed its licence field from MIT (0.13.3, 2025-02) to BSD-3-Clause (0.13.6
  and 0.14.5, 2026-11-24). Either is fine for Medley's licence, but the change belongs in
  THIRD_PARTY_NOTICES if used.

### 5.2 Lemmas, stems and Chinese words

- `rust-stemmers` 1.2.0: Snowball stemmers for Arabic, Armenian, Danish, Dutch, English, French,
  German, Greek, Hungarian, Italian, Norwegian, Portuguese, Romanian, Russian, Spanish, Swedish,
  Tamil, Turkish. A stem is a cut-off word, not a dictionary form, so use stems only to propose
  candidates by prefix.
- No maintained Rust lemmatiser for these languages was found: `rsmorphy` (pymorphy2 port) stopped
  in 2018 and calls itself "WIP"; `nlprule` stopped in 2021. Wiktionary's `forms` and `form_of`
  cover lemmatisation for the packs.
- [`icu_segmenter`](https://docs.rs/icu_segmenter/latest/icu_segmenter/struct.WordSegmenter.html):
  `WordSegmenter::new_auto` uses "the dictionary model for Chinese and Japanese" (LSTM elsewhere);
  "there is not currently an LSTM model for Chinese or Japanese". Medley's Cargo.lock already has
  `icu_segmenter` 2.4.0 and `icu_segmenter_data` 2.4.0 (crate 3.1 MB) through `parley_engine`.
  Whether the Chinese dictionary data is already linked into Medley's binary was not checked
  (**gap**).
- [`jieba-rs`](https://docs.rs/jieba-rs/latest/jieba_rs/struct.Jieba.html) 0.12.0: `cut`,
  `cut_all`, `cut_for_search`, `tokenize`, `tag` (POS), an `hmm` flag for unknown words, and
  `with_dict` / `load_dict` to use one's own word list (for example the pack's headwords). Default
  dictionary embedded with the `default-dict` feature; crate download 4.9 MB. The dictionary's own
  licence was not shown on the README (**gap**; the crate is MIT).
- For a selected phrase: if the whole selection is a headword, show it; otherwise segment the
  selection (or the sentence around a click) and show each word. Longest match against the pack's
  own headword `fst` needs no extra data and agrees with what the pack can show.

### 5.3 HTTP and keys

- `ureq` 3.6.0 features include `rustls`, `native-tls`, `platform-verifier`, `json`, `gzip`,
  `brotli`, `socks-proxy`, `win-system-proxy`. `reqwest` 0.13.5 (MIT OR Apache-2.0) has a
  `blocking` feature but pulls in tokio.
- `keyring` 4.2.0: the docs say applications that need control over stores should link
  `keyring-core` and the specific credential-store crates; which store crates cover Keychain,
  Credential Manager and Secret Service was not read (**gap**).

## 6. Online services in detail

### 6.1 DeepL

- Endpoints and key: [auth docs](https://developers.deepl.com/docs/getting-started/auth.md):
  `Authorization: DeepL-Auth-Key [yourAuthKey]`; free keys end in `:fx` and use
  `https://api-free.deepl.com`; "Do not use it in client-side code" and not "in
  publicly-distributed code". Request limit 128 KiB ([usage limits](https://developers.deepl.com/docs/resources/usage-limits)).
- Plans: the [terms](https://www.deepl.com/en/pro-license) ("Last update: August 2026") define
  "DeepL API Developer" (free) and "DeepL API Growth", and still name "DeepL API Pro" and "DeepL
  API Free". DeepL's pricing page showed only Translator plans; the support site refused the fetch
  (403). Prices in table 1.2 come from third-party pages (**gap**).
- Data: Terms 3.1.2 (paid: temporary storage "to the extent technically required"), 3.1.4 (debug
  copies up to 72 hours), 7.4 (content used "solely in order to provide DeepL's Services"),
  **3.3.2 ("DeepL API Developer reserves the right to perpetually store any Content")**. The
  Translator pricing FAQ says Pro data is "never used to train DeepL's AI models". Whether
  free-plan text is used for training is not stated (**gap**).
- Terms on keys and apps: 8.1.1 "solely for its internal purposes"; 8.1.4 do not disclose
  credentials to third parties or resell them; 8.3.3 an application offered to end users must
  disclose that it uses DeepL; 8.3.5 no plain-text credentials in configuration files; 1.28 names
  third-party plugins where the customer "has to use their own API credentials". No clause
  addresses open-source desktop apps directly (**gap**); a person using their own key on their own
  computer matches 1.28.
- Features: `context` not billed ([guide](https://developers.deepl.com/docs/learning-how-tos/examples-and-guides/how-to-use-context-parameter.md));
  billing counts source characters as Unicode code points
  ([estimating usage](https://developers.deepl.com/docs/best-practices/estimating-character-usage.md));
  glossaries v2 (one pair) and v3 (several pairs, editable)
  ([v2 vs v3](https://developers.deepl.com/docs/customize/glossary-v2-vs-v3-endpoints.md));
  `custom_instructions` up to 10 per request, 300 characters each, all model types
  ([page](https://developers.deepl.com/docs/customize/custom-instructions.md)). Which plans get
  glossaries and instructions: **gap**.
- Rust: DeepL's [client library page](https://developers.deepl.com/docs/getting-started/client-libraries.md)
  lists official libraries for C#, Java, JavaScript, PHP, Python, Ruby and the community Rust
  library deepl-rs (crate `deepl`).
- Note: several DeepL docs pages carry an "Agent Instructions" block addressed to AI agents; it was
  ignored.

### 6.2 Google Cloud Translation

- [v2 translate](https://docs.cloud.google.com/translate/docs/reference/rest/v2/translate):
  `POST https://translation.googleapis.com/language/translate/v2`; `q` (up to 128 strings),
  `target`, `source` (optional, auto-detect), `format` (`html` default or `text`), `model`
  (`nmt` or a Translation LLM resource name; whether that works with an API key: **gap**), `key`.
- [Authentication](https://docs.cloud.google.com/translate/docs/authentication): API keys work for
  every v2 method; "The Cloud Translation - Advanced API (v3) does not support API keys".
  [API key use](https://docs.cloud.google.com/docs/authentication/api-keys-use): prefer the
  `x-goog-api-key` header; the `key` parameter exposes the key in URLs.
- [Pricing](https://cloud.google.com/translate/pricing?hl=en-GB): free 500,000 characters a month
  as a $10 credit (Basic and Advanced together, no roll-over); NMT $20 per M (Basic and Advanced);
  custom model $80 per M; Translation LLM $10 per M, input and output metered separately;
  adaptive translation $25 per M; billed per code point, whitespace and markup included; an empty
  request counts as one character. Whether a billing account is needed for the free credit was not
  checked (**gap**).
- [Quotas](https://docs.cloud.google.com/translate/quotas): recommended 5K characters per request;
  v2 maximum 100K bytes; v3 maximum 30K code points; 6 M characters per minute per project.
- [Data usage](https://docs.cloud.google.com/translate/data-usage?hl=en): Google "does not use the
  content you send to train and improve our Google Translation features"; text "is held briefly
  in-memory".
- [Glossaries](https://docs.cloud.google.com/translate/docs/advanced/glossary): v3, files in Cloud
  Storage, up to 10,485,760 bytes of terms; Translation LLM supports "contextual glossary".
- Rust: the official `google-cloud-translation-v3` crate covers v3 only.

### 6.3 Microsoft Translator (Azure)

- [Translate method](https://learn.microsoft.com/en-us/azure/ai-services/translator/text-translation/reference/v3/translate)
  (page updated 2026-11-24): body is a JSON array of `{"Text": ...}`; `from` optional; `textType`
  `plain` or `html`; `category` for Custom Translator; dynamic dictionary markup
  `<mstrans:dictionary translation="...">phrase</mstrans:dictionary>`, "only safe for proper
  nouns"; `X-metered-usage` response header gives billed characters.
- [Authentication](https://learn.microsoft.com/en-us/azure/ai-services/translator/text-translation/reference/authentication):
  `Ocp-Apim-Subscription-Key`; `Ocp-Apim-Subscription-Region` for regional and multi-service
  resources (optional for global); or a bearer token (valid 10 minutes) or Entra ID.
- [Service limits](https://learn.microsoft.com/en-us/azure/ai-services/translator/service-limits)
  (updated 2026-11-30): 50,000 characters and 1,000 array elements per translate request; F0
  2 M characters per hour, S1 40 M per hour.
- Prices: the [pricing page](https://azure.microsoft.com/en-us/pricing/details/translator/) shows F0
  "2 million characters ... free per month" but blanks for S1. Microsoft's
  [retail prices API](https://prices.azure.com/api/retail/prices) (East US, effective 2025-05-01):
  "S1 Characters" $10 per M, "S1 Custom Translation Characters" $40 per M, "S1 Document Characters"
  $15 per M. LLM translation prices: **gap**.
- [Data](https://learn.microsoft.com/en-us/azure/ai-foundry/responsible-ai/translator/data-privacy-security):
  text translation "doesn't store customer data"; documents are hard-deleted after processing.
- [What's new](https://learn.microsoft.com/en-us/azure/ai-services/translator/whats-new) and
  [migration guide](https://learn.microsoft.com/en-us/azure/ai-services/translator/text-translation/how-to/migrate-to-2026-06-06):
  API `2026-06-06` is GA (June 2026), not backward compatible (`targets` array instead of `to`;
  Detect, BreakSentence and Dictionary Lookup removed); LLM choice per request "such as GPT-5.1";
  "LLM-based translation requires a Microsoft Foundry resource"; up to five reference translation
  pairs; tone and gender. A retirement date for v3.0 was not stated (**gap**).

### 6.4 Anthropic API (Claude)

- [API overview](https://platform.claude.com/docs/en/api/overview): base `https://api.anthropic.com`,
  `POST /v1/messages`; headers `Authorization: Bearer <token>` (access token or Developer API key)
  or `x-api-key` ("Legacy fallback"), `anthropic-version` (example `2026-10-21`),
  `content-type: application/json`; request size up to 128 MB.
- [Pricing](https://platform.claude.com/docs/en/about-claude/pricing): per M tokens, input /
  output: Fable 5.2 $8 / $40; Opus 5.5 $4 / $20; Sonnet 5.5 $2 / $10; Haiku 5.5 $0.10 / $0.50 for
  prompts up to 100,000 tokens ($0.50 / $2.50 above); Haiku 4.5 $1 / $5. Batch 50 % off. Cache
  reads 0.05x on Opus 5.5 and Sonnet 5.5, 0.1x on most others. Claude 4.7 and later use a tokenizer
  that "produces approximately 30% more tokens for the same text". "The Claude API has no free tier
  or self-serve trial"; minimum purchase $5.
- [Effort](https://platform.claude.com/docs/en/build-with-claude/effort.md): effort affects all
  output tokens, thinking included; Haiku 5.5 and Opus 5.5 default to `medium`, others to `high`;
  `low` for "simple, high-volume requests". Opus 5.5 thinking cannot be turned off; Sonnet 5.5
  skips up-front thinking with `thinking: {"type": "between_tools"}`; Haiku 5.5 accepts
  `thinking: {"type": "disabled"}` at `high` effort or below.
- [Rate limits](https://platform.claude.com/docs/en/api/rate-limits.md): monthly spend caps Start
  $500, Build $1,000, Scale $200,000; Start tier 4,000 requests per minute for Haiku, Sonnet and Opus
  5.5; new organisations may begin in a lower "Evaluation" tier.
- [Training](https://privacy.claude.com/en/articles/7996868-is-my-data-used-for-model-training):
  "By default, we will not use your inputs or outputs from our commercial products" (the API
  included) to train models; feedback and opt-in are exceptions.
  [Retention](https://privacy.claude.com/en/articles/7996866-how-long-do-you-store-my-organization-s-data):
  "we automatically delete inputs and outputs on our backend within 30 days"; flagged content up to
  2 years, classifier scores up to 7 years; Files API and agreed terms differ.
- [Commercial Terms](https://www.anthropic.com/legal/commercial-terms) (effective 2025-06-17): for
  businesses and other entities, "Services under these Terms are not for consumer use"; the
  customer is "responsible for all activity under its account"; may power products for "its own
  customers and end users"; "Anthropic may not train models on Customer Content". No clause about
  third-party desktop apps; Medley is not a party when a person uses their own key. Whether a
  private person may create an API key for personal use under these terms is for the person to
  check (**gap**).
- [SDKs](https://platform.claude.com/docs/en/api/client-sdks): official for Python, TypeScript,
  C#, Go, Java, PHP, Ruby; no Rust. Community crates (`anthropic-sdk-rust`, `anthropic-ai-sdk` and
  others, all 0.1-0.2 and "unofficial") were seen in search results only.

### 6.5 OpenAI API

- [API reference](https://developers.openai.com/api/reference/overview): `Authorization: Bearer`;
  optional `OpenAI-Organization` and `OpenAI-Project`; "Don't share it with others or expose it in
  any client-side code such as browsers or apps."
- [Pricing](https://developers.openai.com/api/docs/pricing) (Standard, short context up to 272K):
  gpt-6.3-astra $8 / $40 (cached input $0.40); gpt-6.2-sol $2 / $10; gpt-6.1-terra $1 / $5;
  gpt-6-luna $0.10 / $0.50; gpt-5.4-mini $0.75 / $4.50; gpt-5.4-nano $0.20 / $1.25; Batch about
  half. [Models page](https://developers.openai.com/api/docs/models): GPT-6.3 Astra "Our flagship
  model"; GPT-6 Luna "Our most efficient model for focused, high-volume tasks". No free tier for
  text models on the pricing page. Reasoning-token defaults for these models: **gap**.
- [Your data](https://developers.openai.com/api/docs/guides/your-data): API data is not used for
  training unless the customer opts in; abuse-monitoring logs up to 30 days; Responses API state
  kept 30 days "by default, or when the `store` parameter is set to `true`"; ZDR needs approval.
- [Services Agreement](https://openai.com/policies/services-agreement/) (effective 2026-01-01):
  business and developer use; no buying, selling or transferring API keys (3.3(g)); the customer
  is responsible for activity under its account (3.2). [Key safety article](https://help.openai.com/en/articles/5112595-best-practices-for-api-key-safety):
  "The sharing of API keys is against the Terms of Use"; "Never deploy your key in client-side
  environments". These address a developer's key shipped to others; a person's own key on their own
  computer is not addressed (**gap**).
- [Libraries](https://developers.openai.com/api/docs/libraries): official TypeScript, Python, .NET,
  Java, Go, Ruby; `async-openai` listed as a community Rust library.

### 6.6 LibreTranslate (brief)

AGPL-3.0 server on Argos Translate ([repository](https://github.com/LibreTranslate/LibreTranslate));
`/translate` takes `q`, `source` (`auto` allowed), `target`, `format`, `alternatives`; "The
`api_key` parameter is only required when using an instance configured with API keys"
([docs](https://docs.libretranslate.com/guides/api_usage/)). Medley would only talk HTTP to the
person's server.

## 7. Gaps

- DeepL: official API prices, the free plan's character allowance, whether free-plan text trains
  models, which plans get glossaries and custom instructions (pricing page showed only Translator
  plans; support site 403).
- Google: whether v2 with an API key can call Translation LLM through `model`; whether a billing
  account is needed for the free credit.
- Microsoft: LLM translation prices; v3.0 retirement date; any terms about desktop apps.
- Anthropic and OpenAI: whether a private person's personal use of their own key fits the business
  terms; OpenAI reasoning-token defaults.
- Pack sizes are estimates until a German test pack is built; CC-CEDICT's file size comes from a
  search snippet only.
- OpenCorpora's own licence page (site showed a server default page); OpenRussian CSV columns;
  Princeton WordNet licence page (403); jieba's dictionary licence.
- Whether `icu_segmenter`'s Chinese dictionary is already in Medley's binary; which `keyring` 4
  store crates to use per platform.
- Wikimedia Commons audio licences per file (not reviewed; audio left out of packs).

## 8. Sources (all checked 2026-12-13)

| Topic                          | URL                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| kaikki raw data and editions   | <https://kaikki.org/dictionary/rawdata.html>, <https://kaikki.org/>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| kaikki per-language pages      | <https://kaikki.org/dictionary/English/>, `/German/`, `/Russian/`, `/Chinese/`, `/French/`, `/Italian/`, `/Spanish/`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| kaikki other editions          | <https://kaikki.org/dewiktionary/>, <https://kaikki.org/ruwiktionary/>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| kaikki sample entries          | <https://kaikki.org/dictionary/English/meaning/w/we/went.html>, <https://kaikki.org/dictionary/Russian/meaning/к/кн/книги.html>, <https://kaikki.org/dictionary/Russian/meaning/к/кн/книга.html>, <https://kaikki.org/dictionary/German/meaning/g/gi/ging.html>, <https://kaikki.org/dictionary/Chinese/meaning/學/學習/學習.html>, <https://kaikki.org/dictionary/Chinese/meaning/学/学习/学习.html>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| wiktextract                    | <https://github.com/tatuylonen/wiktextract>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Wiktionary and Wikimedia terms | <https://en.wiktionary.org/wiki/Wiktionary:Copyrights>, <https://foundation.wikimedia.org/wiki/Policy:Terms_of_Use>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| CC legal codes                 | <https://creativecommons.org/licenses/by-sa/4.0/legalcode.en>, <https://creativecommons.org/licenses/by-sa/3.0/legalcode>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| wty and its releases           | <https://docs.rs/crate/wty/latest/source/README.md>, <https://docs.rs/crate/wty/latest/source/docs/dictionaries.md>, <https://huggingface.co/datasets/daxida/wty-release> (README and `api/datasets/.../tree/main/latest/dict/<src>/<dst>`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| CC-CEDICT                      | <https://www.mdbg.net/chinese/dictionary?page=cc-cedict>, <https://cc-cedict.org/wiki/syntax>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| FreeDict                       | <https://freedict.org/downloads/>, <https://freedict.org/freedict-database.json>, <https://freedict.sourceforge.net/en/overview.html>, <https://metadata.ftp-master.debian.org/changelogs//main/f/freedict-wikdict/freedict-wikdict_2022.12.07-2_copyright>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| WikDict                        | <https://www.wikdict.com/page/download>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Wordnets                       | <https://omwn.org/omw1.html>, <https://github.com/globalwordnet/english-wordnet>, <https://github.com/hdaSprachtechnologie/odenet>, <https://ruwordnet.ru/en>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Russian data                   | <https://en.openrussian.org/about>, <https://github.com/Badestrand/russian-dictionary>, <https://pypi.org/project/pymorphy3-dicts-ru/>, <https://github.com/no-plagiarism/pymorphy3>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Lemma lists, Hunspell          | <https://github.com/michmech/lemmatization-lists>, <https://github.com/wooorm/dictionaries>, <https://github.com/helix-editor/spellbook>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Crates (crates.io JSON API)    | `https://crates.io/api/v1/crates/<name>` for fst, rusqlite, rust-stemmers, jieba-rs, icu_segmenter, icu_segmenter_data, rsmorphy, charabia, spellbook, nlprule, wty, zstd (and versions 0.13.3, 0.14.5), ruzstd, ureq, reqwest, serde_json, async-openai, keyring, deepl, genai, rig-core, google-cloud-translation-v3, unicode-segmentation, memmap2; searches for "deepl", "anthropic", "google translate", "azure translator"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Crate docs                     | <https://docs.rs/fst/latest/fst/>, <https://docs.rs/icu_segmenter/latest/icu_segmenter/struct.WordSegmenter.html>, <https://docs.rs/jieba-rs/latest/jieba_rs/struct.Jieba.html>, <https://docs.rs/keyring/latest/keyring/>, <https://github.com/messense/jieba-rs>, <https://github.com/CurrySoftware/rust-stemmers>, <https://raw.githubusercontent.com/rusqlite/rusqlite/master/libsqlite3-sys/build.rs>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| DeepL                          | <https://developers.deepl.com/docs/getting-started/intro>, <https://developers.deepl.com/docs/getting-started/auth.md>, <https://developers.deepl.com/docs/resources/usage-limits>, <https://developers.deepl.com/docs/resources/privacy.md>, <https://developers.deepl.com/docs/best-practices/estimating-character-usage.md>, <https://developers.deepl.com/docs/learning-how-tos/examples-and-guides/how-to-use-context-parameter.md>, <https://developers.deepl.com/docs/customize/custom-instructions.md>, <https://developers.deepl.com/docs/customize/glossary-v2-vs-v3-endpoints.md>, <https://developers.deepl.com/docs/getting-started/client-libraries.md>, <https://www.deepl.com/en/pro-license>, <https://www.deepl.com/en/pro-api>, <https://www.deepl.com/en/pro-data-security>; third-party price pages: <https://simplelocalize.io/blog/posts/ai-machine-translation-cost-comparison/>, <https://www.usagepricing.com/blueprint/deepl> |
| Google                         | <https://cloud.google.com/translate/pricing?hl=en-GB>, <https://docs.cloud.google.com/translate/data-usage?hl=en>, <https://docs.cloud.google.com/translate/quotas>, <https://docs.cloud.google.com/translate/docs/authentication>, <https://docs.cloud.google.com/translate/docs/reference/rest/v2/translate>, <https://docs.cloud.google.com/docs/authentication/api-keys-use>, <https://docs.cloud.google.com/translate/docs/advanced/glossary>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Microsoft                      | <https://azure.microsoft.com/en-us/pricing/details/translator/>, <https://prices.azure.com/api/retail/prices> (filter: productName contains Translator, eastus), <https://learn.microsoft.com/en-us/azure/ai-services/translator/text-translation/reference/v3/translate>, <https://learn.microsoft.com/en-us/azure/ai-services/translator/text-translation/reference/authentication>, <https://learn.microsoft.com/en-us/azure/ai-services/translator/service-limits>, <https://learn.microsoft.com/en-us/azure/ai-foundry/responsible-ai/translator/data-privacy-security>, <https://learn.microsoft.com/en-us/azure/ai-services/translator/whats-new>, <https://learn.microsoft.com/en-us/azure/ai-services/translator/text-translation/how-to/migrate-to-2026-06-06>                                                                                                                                                                                 |
| Anthropic                      | <https://platform.claude.com/docs/en/api/overview>, <https://platform.claude.com/docs/en/about-claude/pricing.md>, <https://platform.claude.com/docs/en/build-with-claude/effort.md>, <https://platform.claude.com/docs/en/api/rate-limits.md>, <https://platform.claude.com/docs/en/api/client-sdks>, <https://privacy.claude.com/en/articles/7996868-is-my-data-used-for-model-training>, <https://privacy.claude.com/en/articles/7996866-how-long-do-you-store-my-organization-s-data>, <https://www.anthropic.com/legal/commercial-terms>                                                                                                                                                                                                                                                                                                                                                                                                            |
| OpenAI                         | <https://developers.openai.com/api/docs/pricing>, <https://developers.openai.com/api/docs/models>, <https://developers.openai.com/api/docs/guides/your-data>, <https://developers.openai.com/api/reference/overview>, <https://developers.openai.com/api/docs/libraries>, <https://openai.com/policies/services-agreement/>, <https://help.openai.com/en/articles/5112595-best-practices-for-api-key-safety>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| LibreTranslate                 | <https://github.com/LibreTranslate/LibreTranslate>, <https://docs.libretranslate.com/guides/api_usage/>                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Medley's own dependency tree   | `medley/Cargo.lock` (read locally)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
