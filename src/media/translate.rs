//! Text translated on the computer: Firefox's translation models (MPL-2.0) run by `fxtranslate`,
//! each between English and German, French, Italian, Spanish, Russian or Chinese; a pair of two
//! other languages goes through English, as in Firefox. This is the one file that knows the
//! models; the rest of Medley sees languages and text.
//!
//! A direction's files (the model, its shortlist and vocabulary) are fetched on a click from the
//! attachments of Firefox's Remote Settings, at the versions written here, and checked by size and
//! SHA-256 each time they load; they live in `$XDG_DATA_HOME/medley/models/translate`. That
//! hosting serves Firefox and is no promise to others: its addresses may stop working, and the
//! project should serve its own copy of these files; the hashes written here stay the check.
use super::models::{model_folder, sha256_hex};
use fxtranslate::{engine::Engine, shortlist::Shortlist};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The languages, English first, as code and name.
pub const LANGUAGES: [(&str, &str); 7] = [
    ("en", "English"),
    ("de", "German"),
    ("fr", "French"),
    ("it", "Italian"),
    ("es", "Spanish"),
    ("ru", "Russian"),
    ("zh-Hans", "Chinese"),
];

/// One file of a direction.
pub struct PairFile {
    /// `model`, `lex` (the shortlist), `vocab`, or `srcvocab` and `trgvocab` for Chinese.
    pub kind: &'static str,
    pub name: &'static str,
    #[cfg_attr(not(feature = "network"), allow(dead_code))]
    pub address: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// One direction to or from English, at a fixed version.
pub struct Pair {
    pub from: &'static str,
    pub to: &'static str,
    #[allow(dead_code, reason = "kept for the record of what is fetched")]
    pub version: &'static str,
    pub files: &'static [PairFile],
}

/// Every direction, as Firefox's Remote Settings listed them for desktops.
pub const PAIRS: &[Pair] = &[
    Pair {
        from: "en",
        to: "de",
        version: "2.1",
        files: &[
            PairFile {
                kind: "lex",
                name: "lex.50.50.ende.s2t.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/bc072b1a-7749-43f7-9fe0-34a6dff10c4a.bin",
                size: 4347672,
                sha256: "7ed39f1cffbd68a27ddf05bbfe068de2060f1d7e69f1a20e27ae923551dd7393",
            },
            PairFile {
                kind: "model",
                name: "model.ende.intgemm.alphas.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/23db71e7-b6d9-45eb-a47d-0290d7d8ef63.bin",
                size: 31561787,
                sha256: "8df29d9494d19f47fd5d97c6a73474c6f657e9f81c1a607c431d02befdf3810f",
            },
            PairFile {
                kind: "vocab",
                name: "vocab.ende.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/261225ea-5a52-455b-981c-7d09c6e6da3c.spm",
                size: 810073,
                sha256: "69f730becafa48e3bb2c244eab66456877c08959a02f2bd5519b5a3088b62f9c",
            },
        ],
    },
    Pair {
        from: "de",
        to: "en",
        version: "2.0",
        files: &[
            PairFile {
                kind: "lex",
                name: "lex.50.50.deen.s2t.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/d0e4efcb-6145-43db-a69e-568904cc2925.bin",
                size: 4945796,
                sha256: "113b98460468360cca68c042e1cddf49c4e1931cbb975ed04349c9a3bd607010",
            },
            PairFile {
                kind: "model",
                name: "model.deen.intgemm.alphas.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/f44b1b1b-9df6-4ece-971e-0e5ce96fae54.bin",
                size: 31561787,
                sha256: "3e6f7c2c2425d10824797270b382bee718ff34af2cab9308841c82ca46dc6f20",
            },
            PairFile {
                kind: "vocab",
                name: "vocab.deen.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/8ad4d93e-21e6-4862-81d5-c1c3a7d0767b.spm",
                size: 810073,
                sha256: "69f730becafa48e3bb2c244eab66456877c08959a02f2bd5519b5a3088b62f9c",
            },
        ],
    },
    Pair {
        from: "en",
        to: "fr",
        version: "2.0",
        files: &[
            PairFile {
                kind: "lex",
                name: "lex.50.50.enfr.s2t.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/293d1823-ff05-48c9-837b-cff8fd33f197.bin",
                size: 4372936,
                sha256: "2585ed98d3af0bc949865aedeb390493d591f56870814376e73e4144c41ed059",
            },
            PairFile {
                kind: "model",
                name: "model.enfr.intgemm.alphas.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/e0d7f3ee-163a-4b0a-8e44-8b208b39477d.bin",
                size: 31561787,
                sha256: "6322e296d4fecfe395a8d5723da4ec37ecbe6d7613bb1dfcf4b28e2a47498b68",
            },
            PairFile {
                kind: "vocab",
                name: "vocab.enfr.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/c7c1bcf3-71f6-425a-a6ed-403bd9a0a759.spm",
                size: 814404,
                sha256: "783abf3abe075afdf8d85d233994bef2c3a064e935ab1bed946820aff6ac002a",
            },
        ],
    },
    Pair {
        from: "fr",
        to: "en",
        version: "2.0",
        files: &[
            PairFile {
                kind: "lex",
                name: "lex.50.50.fren.s2t.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/c4d99496-81bf-480f-b0bb-3aebacdcbe8e.bin",
                size: 4824120,
                sha256: "87c6752ea908f5f0347c10ac0cf7d80d9c2f4f20c81c90168f3e8230b56d4440",
            },
            PairFile {
                kind: "model",
                name: "model.fren.intgemm.alphas.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/8ef78b1c-df6c-49fc-8cae-cf8c0c2a6630.bin",
                size: 31561787,
                sha256: "15f997bc0d13808b0b0fbd0786e684a3c8a52adcd8071844b76123fdacbf2b90",
            },
            PairFile {
                kind: "vocab",
                name: "vocab.fren.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/11ecb9da-60dd-4b39-aa12-27883099294b.spm",
                size: 814404,
                sha256: "783abf3abe075afdf8d85d233994bef2c3a064e935ab1bed946820aff6ac002a",
            },
        ],
    },
    Pair {
        from: "en",
        to: "it",
        version: "2.1",
        files: &[
            PairFile {
                kind: "lex",
                name: "lex.50.50.enit.s2t.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/3730ff60-2291-4c87-888d-2dc4593b20db.bin",
                size: 4133192,
                sha256: "8b21914804625b2777dae7fdb636eb78f02a3eb8b7bceaa50f29ac740961da93",
            },
            PairFile {
                kind: "model",
                name: "model.enit.intgemm.alphas.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/29ae0d70-5e37-49e8-8da6-3e2c58da61d1.bin",
                size: 31561787,
                sha256: "248f47568788ecc351da7e5e07064d4153b4f71e011364ae2c931ffeec4d1cc2",
            },
            PairFile {
                kind: "vocab",
                name: "vocab.enit.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/d9d5ffa9-b919-4491-9ab6-3dec34459768.spm",
                size: 812724,
                sha256: "3ef0211d4ae6db21440892f180f2019fe2bfc110a330ffa9d2eca9665e4f2bc5",
            },
        ],
    },
    Pair {
        from: "it",
        to: "en",
        version: "2.0",
        files: &[
            PairFile {
                kind: "lex",
                name: "lex.50.50.iten.s2t.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/122ac310-0f7b-40d5-b49d-bcee81077c85.bin",
                size: 4713616,
                sha256: "0700d6d70b30490e68ff9deca0b45b80310745b491855bde3a13e1692d0cbce1",
            },
            PairFile {
                kind: "model",
                name: "model.iten.intgemm.alphas.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/a6e3de84-6612-4546-a4ef-b658ee23ca08.bin",
                size: 31561787,
                sha256: "21b70978ce2f3b4da7a06b5de86a09abe3acd30b9eee1b2ebb3582b9bad790bf",
            },
            PairFile {
                kind: "vocab",
                name: "vocab.iten.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/51b5a437-9daa-481e-a9bc-311f2b3f490c.spm",
                size: 812724,
                sha256: "3ef0211d4ae6db21440892f180f2019fe2bfc110a330ffa9d2eca9665e4f2bc5",
            },
        ],
    },
    Pair {
        from: "en",
        to: "es",
        version: "2.1",
        files: &[
            PairFile {
                kind: "lex",
                name: "lex.50.50.enes.s2t.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/1834a61e-0331-4c4a-bbc0-dda02afa8188.bin",
                size: 4198436,
                sha256: "7d51237c0a07027dcd61643cfbbb0f8c48597d19907ef53d2cae9d6bec2cf25c",
            },
            PairFile {
                kind: "model",
                name: "model.enes.intgemm.alphas.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/a4ba0e94-16de-4058-9a44-5bbbbb3c8640.bin",
                size: 31561787,
                sha256: "3b1c399511c01c84c36fae5c0524df44096288efdc8236e182b5c97d7ad2244c",
            },
            PairFile {
                kind: "vocab",
                name: "vocab.enes.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/170634fd-511a-4a28-b723-0a1025c67feb.spm",
                size: 816054,
                sha256: "5ae254fa9b15aa182e70fd2a6186b1333c63a29a48043a9224c6aa4fcac058ad",
            },
        ],
    },
    Pair {
        from: "es",
        to: "en",
        version: "2.0",
        files: &[
            PairFile {
                kind: "lex",
                name: "lex.50.50.esen.s2t.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/a55a9cf2-8a8c-4942-a528-91e93d081746.bin",
                size: 4636248,
                sha256: "e2610211d3b9577d012638fe7e7e74ed7b4b708ce96b9e792e67c282a6492daa",
            },
            PairFile {
                kind: "model",
                name: "model.esen.intgemm.alphas.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/d7256ea9-7731-4f15-866c-62998eef93b9.bin",
                size: 31561787,
                sha256: "4aed7734152ae0045d1a69ae49c86cfda18f53c61f90e95e1d1de1c7c7c3b033",
            },
            PairFile {
                kind: "vocab",
                name: "vocab.esen.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/8695cc3d-7897-4c29-808b-bc983a93d1cd.spm",
                size: 816054,
                sha256: "5ae254fa9b15aa182e70fd2a6186b1333c63a29a48043a9224c6aa4fcac058ad",
            },
        ],
    },
    Pair {
        from: "en",
        to: "ru",
        version: "2.0",
        files: &[
            PairFile {
                kind: "lex",
                name: "lex.50.50.enru.s2t.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/bec0fc43-6cb1-4e63-a37f-7f6653fdda77.bin",
                size: 2768468,
                sha256: "3587f93c10c1d457f874c2ba7ff4d5e2686fdaf7f3fd179cfefeacab3c6990b9",
            },
            PairFile {
                kind: "model",
                name: "model.enru.intgemm.alphas.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/a6257317-71eb-4ca0-83ce-279c77f7b613.bin",
                size: 42992955,
                sha256: "0ef9a209c5edc46692750e7505b3695655b1c7c3ec73058b641201ef18c481ce",
            },
            PairFile {
                kind: "vocab",
                name: "vocab.enru.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/fcd0f93e-defa-4990-9592-370fb368e81d.spm",
                size: 904455,
                sha256: "56ee63e14e8cb926c394242adc3ed7cc602644c3d33058cff2ce2959d52a6258",
            },
        ],
    },
    Pair {
        from: "ru",
        to: "en",
        version: "2.1",
        files: &[
            PairFile {
                kind: "lex",
                name: "lex.50.50.ruen.s2t.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/20260901210100--fd808a7b-0081-427d-83a5-7043bdd97a87--215ca362-0436-495d-b89d-542187b696cb.bin",
                size: 4397908,
                sha256: "c944e753f298bbdf6506388de7257fb48cbd12c83e2807e2c284fc323771895b",
            },
            PairFile {
                kind: "model",
                name: "model.ruen.intgemm.alphas.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/20260901210056--9781ee2a-d15e-4fe8-893d-687193373fff--37b65106-c6cd-4ed2-a28e-3acd72725429.bin",
                size: 31561787,
                sha256: "aa0efa194b3dbd2da129ba0b8db8ef139126cb0914e57072f62061294746f1e2",
            },
            PairFile {
                kind: "vocab",
                name: "vocab.ruen.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/20260901210058--222363ca-4a98-48a9-9162-65acdffc2572--ba370dc8-709d-42cd-b68c-83b912bd3e38.spm",
                size: 952371,
                sha256: "de8af5f87e231ee4016cec4bb482e6b584cb1ca34dcb624fc7b8398f25bb35df",
            },
        ],
    },
    Pair {
        from: "en",
        to: "zh-Hans",
        version: "2.2",
        files: &[
            PairFile {
                kind: "lex",
                name: "lex.50.50.enzh.s2t.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/da8fccc0-31df-4665-9703-96d36606e019.bin",
                size: 6506248,
                sha256: "4a5e5827788060f1d718a8132b69440929387514a045796e9b77f935db68c055",
            },
            PairFile {
                kind: "model",
                name: "model.enzh.intgemm.alphas.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/a7ff7d5e-e67e-406c-a34b-a7edea35b10e.bin",
                size: 43849787,
                sha256: "4e5accc141373565ddc8fa1565bceaa8d0c3482a82cab8131c719ebcc6c2157c",
            },
            PairFile {
                kind: "srcvocab",
                name: "srcvocab.enzh.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/ea98c52c-58dc-45d5-af23-38f2b029d020.spm",
                size: 806952,
                sha256: "bd9b65504acc6d9726dd281f7defc2adb7c2c22d0688fe2f84697de25197c8c5",
            },
            PairFile {
                kind: "trgvocab",
                name: "trgvocab.enzh.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/bddbda68-d4d2-4317-a0a1-119caa47525e.spm",
                size: 772004,
                sha256: "aded6993c36e440284d11cec3f6b8aef9c0e43188a772d80be342a713adf223d",
            },
        ],
    },
    Pair {
        from: "zh-Hans",
        to: "en",
        version: "2.0",
        files: &[
            PairFile {
                kind: "lex",
                name: "lex.50.50.zhen.s2t.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/645c720c-6920-470d-9bb7-3f9a6b0a9cae.bin",
                size: 9220016,
                sha256: "cdcad3592dc2bc4676c34c4d37203f7649ee989195cf083cbb60f1ea011f976b",
            },
            PairFile {
                kind: "model",
                name: "model.zhen.intgemm.alphas.bin",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/052699bf-6f88-4c74-bb14-e49a943b4f59.bin",
                size: 59504955,
                sha256: "3535442962ec8f4a553cc19b206befcac689ee9cddaea44fa91e21527fc30ac2",
            },
            PairFile {
                kind: "vocab",
                name: "vocab.zhen.spm",
                address: "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/88a4925d-ff4a-4c76-8813-95e2ac600b14.spm",
                size: 1359697,
                sha256: "dff594318ab7d8b7b60b844ab98ebe6b932ae8045fab15235404c787715965b3",
            },
        ],
    },
];

impl Pair {
    /// The direction's folder.
    pub fn folder(&self, root: &Path) -> PathBuf {
        root.join("translate")
            .join(format!("{}-{}", self.from, self.to))
    }

    /// How many bytes its files take.
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Whether its files are in their folder with their sizes; hashes are checked when they
    /// load.
    pub fn present(&self) -> bool {
        model_folder().is_some_and(|root| {
            let folder = self.folder(&root);
            self.files.iter().all(|f| {
                std::fs::metadata(folder.join(f.name))
                    .is_ok_and(|m| m.is_file() && m.len() == f.size)
            })
        })
    }
}

/// The direction between two languages, when one exists.
pub fn pair(from: &str, to: &str) -> Option<&'static Pair> {
    PAIRS.iter().find(|p| p.from == from && p.to == to)
}

/// The directions a translation needs: one when English is a side, else through English.
pub fn route(from: &str, to: &str) -> Result<Vec<&'static Pair>, String> {
    if from == to {
        return Ok(Vec::new());
    }
    let missing = || format!("Medley has no model from {from} to {to}.");
    if from == "en" || to == "en" {
        return Ok(vec![pair(from, to).ok_or_else(missing)?]);
    }
    Ok(vec![
        pair(from, "en").ok_or_else(missing)?,
        pair("en", to).ok_or_else(missing)?,
    ])
}

/// Why a translation did not come.
#[derive(Debug)]
pub enum Failure {
    /// A direction's files are missing or fail their check: a download brings them.
    Models(String),
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Models(text) | Self::Other(text) => f.write_str(text),
        }
    }
}

/// Translates with the directions' engines, loaded on first use and kept.
#[derive(Default)]
pub struct Translator {
    engines: HashMap<(&'static str, &'static str), Engine>,
}

impl Translator {
    /// Loads a direction's engine from its files, read once and checked before they are used.
    fn engine(&mut self, pair: &'static Pair) -> Result<&Engine, Failure> {
        let key = (pair.from, pair.to);
        if !self.engines.contains_key(&key) {
            // Two engines at most stay loaded, about 150 MiB each; room is made before the next
            // one loads.
            if self.engines.len() >= 2 {
                self.engines.clear();
            }
            let root = model_folder()
                .ok_or(Failure::Other("There is no folder for the models.".into()))?;
            let folder = pair.folder(&root);
            let mut read: HashMap<&str, Vec<u8>> = HashMap::new();
            for file in pair.files {
                let bytes = std::fs::read(folder.join(file.name)).map_err(|_| {
                    Failure::Models(format!(
                        "The {} to {} model is not there yet.",
                        name(pair.from),
                        name(pair.to)
                    ))
                })?;
                if bytes.len() as u64 != file.size || sha256_hex(&bytes) != file.sha256 {
                    return Err(Failure::Models(format!(
                        "{} is not the expected file; download it again.",
                        file.name
                    )));
                }
                read.insert(file.kind, bytes);
            }
            let missing = || Failure::Models("A file of the model is missing.".into());
            let model = read.get("model").ok_or_else(missing)?;
            let (source, target) = match (
                read.get("vocab"),
                read.get("srcvocab"),
                read.get("trgvocab"),
            ) {
                (Some(vocab), _, _) => (vocab, vocab),
                (None, Some(source), Some(target)) => (source, target),
                _ => return Err(missing()),
            };
            let mut engine = Engine::from_bytes(model, source, target).map_err(Failure::Other)?;
            if let Some(lex) = read.get("lex") {
                engine = engine.with_shortlist(Shortlist::from_bytes(lex));
            }
            self.engines.insert(key, engine);
        }
        self.engines
            .get(&key)
            .ok_or_else(|| Failure::Other("The model did not load.".into()))
    }

    /// Translates `text` from one language to another, paragraph by paragraph: a blank line
    /// ends a paragraph, and the lines of one paragraph, as a scan wraps a sentence, are read as
    /// one text. `stop` answering true ends it between paragraphs.
    pub fn translate(
        &mut self,
        text: &str,
        from: &str,
        to: &str,
        stop: &dyn Fn() -> bool,
    ) -> Result<String, Failure> {
        let mut paragraphs: Vec<String> = paragraphs(text);
        for pair in route(from, to).map_err(Failure::Other)? {
            let engine = self.engine(pair)?;
            let mut out = Vec::with_capacity(paragraphs.len());
            for paragraph in &paragraphs {
                if stop() {
                    return Err(Failure::Other("The translation was stopped.".into()));
                }
                out.push(engine.translate_long(paragraph));
            }
            paragraphs = out;
        }
        Ok(paragraphs.join("\n\n"))
    }
}

/// The paragraphs of a text: blank lines part them, and each paragraph's lines join with spaces.
pub(crate) fn paragraphs(text: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    let mut paragraph = String::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            if !paragraph.is_empty() {
                paragraphs.push(std::mem::take(&mut paragraph));
            }
            continue;
        }
        // Chinese and Japanese lines join without a space, as they are written.
        let wide = |c: Option<char>| c.is_some_and(|c| c >= '\u{2E80}');
        if !paragraph.is_empty() && !(wide(paragraph.chars().last()) || wide(line.chars().next())) {
            paragraph.push(' ');
        }
        paragraph.push_str(line);
    }
    if !paragraph.is_empty() {
        paragraphs.push(paragraph);
    }
    paragraphs
}

/// A language's name from its code.
pub fn name(code: &str) -> &'static str {
    LANGUAGES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("this language", |(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_reaches_every_other_through_english() {
        assert_eq!(PAIRS.len(), 12);
        for (from, _) in LANGUAGES {
            for (to, _) in LANGUAGES {
                let route = route(from, to);
                assert!(route.is_ok(), "{from} to {to}");
                let hops = route.map(|r| r.len()).unwrap_or(9);
                let expected = if from == to {
                    0
                } else if from == "en" || to == "en" {
                    1
                } else {
                    2
                };
                assert_eq!(hops, expected, "{from} to {to}");
            }
        }
        for pair in PAIRS {
            assert!(pair.files.iter().any(|f| f.kind == "model"));
            assert!(
                pair.files
                    .iter()
                    .all(|f| f.sha256.len() == 64 && f.address.starts_with("https://"))
            );
            assert!(pair.size() > 30_000_000, "{}-{}", pair.from, pair.to);
        }
    }

    #[test]
    fn wrapped_lines_join_and_blank_lines_part() {
        assert_eq!(
            paragraphs("A sentence that\nwraps here.\n\n\nNext one.\n  \n"),
            ["A sentence that wraps here.", "Next one."]
        );
        assert_eq!(
            paragraphs("One\r\n\r\nTwo\r\n  \r\nThree"),
            ["One", "Two", "Three"]
        );
        assert_eq!(paragraphs("今天天气\n很好。"), ["今天天气很好。"]);
    }

    #[test]
    #[ignore = "needs the English to German model; start it by hand"]
    fn english_turns_into_german() -> Result<(), String> {
        let mut translator = Translator::default();
        let german = translator
            .translate(
                "The weather is nice today.\n\nGood night.",
                "en",
                "de",
                &|| false,
            )
            .map_err(|e| e.to_string())?;
        println!("{german}");
        assert!(german.contains("Wetter"), "{german}");
        Ok(())
    }
}
