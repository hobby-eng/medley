//! Tags and a caption kept in XMP: read from a sidecar `photo.jpg.xmp` beside the photo, which
//! digiKam and darktable read too, and written into Medley's own sidecars and into the XMP of
//! saved copies. The photo itself never changes. A sidecar is Medley's own only when it is,
//! byte for byte, what Medley writes for its labels: any other, including one of Medley's that
//! another program added to, is read but never written, since Medley cannot keep what it does
//! not understand in it.
use std::path::{Path, PathBuf};

/// The tags (`dc:subject`) and caption (`dc:description`) of a photo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Labels {
    pub tags: Vec<String>,
    pub caption: String,
}

impl Labels {
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty() && self.caption.is_empty()
    }

    /// The labels within Medley's limits: at most `MAX_TAGS` tags of `MAX_TAG` characters, none
    /// twice, and a caption of `MAX_CAPTION` characters.
    /// Characters XML forbids are left out first and the ends trimmed last, so what Medley
    /// writes reads back the same and its sidecar stays its own.
    fn bounded(mut self) -> Self {
        let fit = |text: &str, most: usize| -> String {
            let allowed: String = text.chars().filter(|&c| allowed(c)).collect();
            let cut: String = allowed.trim().chars().take(most).collect();
            cut.trim().to_owned()
        };
        let mut seen = Vec::new();
        for tag in self.tags {
            let tag = fit(&tag, MAX_TAG);
            if !tag.is_empty() && !seen.contains(&tag) && seen.len() < MAX_TAGS {
                seen.push(tag);
            }
        }
        self.tags = seen;
        self.caption = fit(&self.caption, MAX_CAPTION);
        self
    }
}

/// The most tags a photo keeps, the longest tag and the longest caption, in characters.
pub const MAX_TAGS: usize = 32;
pub const MAX_TAG: usize = 200;
pub const MAX_CAPTION: usize = 2000;

/// The largest sidecar Medley reads.
pub const MAX_SIDECAR: u64 = 1024 * 1024;

/// The mark Medley leaves in its own sidecars, as the program that wrote them.
const CREATOR: &str = "Medley";

/// The sidecar of a photo: its whole name with `.xmp` added, `photo.jpg.xmp`.
pub fn sidecar(photo: &Path) -> PathBuf {
    crate::files::sidecar(photo)
}

/// The labels of an XMP packet: the items of `dc:subject` and the `x-default` (else the first)
/// text of `dc:description`, within Medley's limits. Comments are skipped and CDATA sections
/// read as text; tags written otherwise than as `rdf:li` items are not found.
pub fn read(xml: &str) -> Labels {
    let xml = without_comments(xml);
    let tags: Vec<String> = element(&xml, "dc:subject")
        .map(|subject| items(subject).into_iter().map(|(_, t)| text(t)).collect())
        .unwrap_or_default();
    let caption = element(&xml, "dc:description")
        .and_then(|description| {
            let items = items(description);
            items
                .iter()
                .find(|(head, _)| head.contains("x-default"))
                .or_else(|| items.first())
                .map(|(_, body)| text(body))
        })
        .unwrap_or_default();
    Labels { tags, caption }.bounded()
}

/// Whether Medley wrote this packet: it is exactly what Medley writes for the labels it holds.
pub fn ours(xml: &str) -> bool {
    xml == packet(&read(xml))
}

/// A whole XMP packet with the labels, marked as Medley's own. Its bytes are how Medley knows
/// its own sidecars: a change here must keep reading the earlier form as Medley's.
pub fn packet(labels: &Labels) -> String {
    let tags: String = labels
        .tags
        .iter()
        .map(|tag| format!("<rdf:li>{}</rdf:li>", escape(tag)))
        .collect();
    let subject = if tags.is_empty() {
        String::new()
    } else {
        format!("<dc:subject><rdf:Bag>{tags}</rdf:Bag></dc:subject>")
    };
    let description = if labels.caption.is_empty() {
        String::new()
    } else {
        format!(
            "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:description>",
            escape(&labels.caption)
        )
    };
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmp:CreatorTool=\"{CREATOR}\">{subject}{description}</rdf:Description></rdf:RDF></x:xmpmeta>\n<?xpacket end=\"w\"?>\n"
    )
}

/// What a photo's sidecar holds and whether Medley may write it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub labels: Labels,
    /// Medley wrote it, or there is none yet.
    pub ours: bool,
}

/// The photo's sidecar; none when it has none or it cannot be read.
pub fn read_found(photo: &Path) -> Option<Found> {
    let bytes = crate::files::owner::read(&sidecar(photo), MAX_SIDECAR).ok()?;
    let xml = String::from_utf8_lossy(&bytes);
    Some(Found {
        labels: read(&xml),
        ours: ours(&xml),
    })
}

/// The labels of a photo's sidecar; none when it has none or it cannot be read.
pub fn read_sidecar(photo: &Path) -> Option<Labels> {
    read_found(photo).map(|found| found.labels)
}

/// A change to a photo's labels, made against what its sidecar holds when it is written, so tags
/// added to many photos never drop the ones each already had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// These tags and this caption, as typed for one photo.
    Set(Labels),
    /// These tags added to the ones the photo has.
    Add(Vec<String>),
    /// No tags; the caption stays.
    ClearTags,
}

/// Makes the change in the photo's sidecar and gives the labels it then holds; on a refusal,
/// the labels it still holds and why.
pub fn apply(photo: &Path, change: &Change) -> Result<Labels, (Labels, String)> {
    let path = sidecar(photo);
    let found = match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        _ => Some(read_found(photo).ok_or_else(|| {
            (
                Labels::default(),
                format!(
                    "{} cannot be read; the tags were not written.",
                    crate::files::label(&path)
                ),
            )
        })?),
    };
    let now = found.as_ref().map(|f| f.labels.clone()).unwrap_or_default();
    let next = match change {
        Change::Set(labels) => labels.clone(),
        Change::Add(tags) => Labels {
            tags: now.tags.iter().chain(tags).cloned().collect(),
            caption: now.caption.clone(),
        },
        Change::ClearTags => Labels {
            tags: Vec::new(),
            caption: now.caption.clone(),
        },
    }
    .bounded();
    if next == now && (found.is_some() || next.is_empty()) {
        return Ok(next);
    }
    write_sidecar(photo, &next)
        .map(|()| next)
        .map_err(|e| (now, e))
}

/// Writes the labels into the photo's sidecar: a new one beside the photo, readable as the photo
/// is, or Medley's own one replaced in one step. A sidecar another program wrote or added to is
/// left as it is, and so is a name taken by anything but a regular file.
pub fn write_sidecar(photo: &Path, labels: &Labels) -> Result<(), String> {
    let path = sidecar(photo);
    let name = crate::files::label(&path);
    // A photo renamed or moved since the tags were typed: its sidecar went with it.
    if !std::fs::metadata(photo).is_ok_and(|info| info.is_file()) {
        return Err(format!(
            "{} is no longer there; the tags were not written.",
            crate::files::label(photo)
        ));
    }
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let written = packet(labels);
            crate::files::publish_copy(&path, written.as_bytes(), photo)?;
            // A photo moved away while the sidecar was made leaves no sidecar of its own behind;
            // only the file just written goes.
            if !std::fs::metadata(photo).is_ok_and(|info| info.is_file()) {
                if crate::files::owner::read(&path, MAX_SIDECAR)
                    .is_ok_and(|now| now == written.as_bytes())
                {
                    let _ = std::fs::remove_file(&path);
                }
                return Err(format!(
                    "{} moved meanwhile; the tags were not written.",
                    crate::files::label(photo)
                ));
            }
            return Ok(());
        }
        Err(e) => return Err(format!("{name}: {e}")),
        Ok(info) if !info.is_file() => {
            return Err(format!("{name} is not a file; the tags were not written."));
        }
        Ok(_) => {}
    }
    let old = crate::files::owner::read(&path, MAX_SIDECAR).map_err(|e| format!("{name}: {e}"))?;
    if !ours(&String::from_utf8_lossy(&old)) {
        return Err(format!(
            "{name} was written by another program; Medley leaves it as it is, so the tags were \
             not written."
        ));
    }
    // A new file beside it with the photo's permissions, then moved over Medley's own sidecar,
    // unless the sidecar changed meanwhile.
    let mut nonce = [0_u8; 8];
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    let staged = path.with_file_name(format!(".{name}.{:016x}.new", u64::from_le_bytes(nonce)));
    crate::files::publish_copy(&staged, packet(labels).as_bytes(), photo)?;
    let unchanged = crate::files::owner::read(&path, MAX_SIDECAR).is_ok_and(|now| now == old);
    let moved = if unchanged {
        std::fs::rename(&staged, &path).map_err(|e| format!("{name}: {e}"))
    } else {
        Err(format!(
            "{name} changed meanwhile; the tags were not written."
        ))
    };
    if moved.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    moved
}

/// The text with comments left out.
fn without_comments(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = rest.find("<!--") {
        out.push_str(&rest[..at]);
        match rest[at..].find("-->") {
            Some(end) => rest = &rest[at + end + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// An item's text: CDATA sections as they are, the rest unescaped, trimmed; markup inside it
/// (an item that is a structure) gives no text.
fn text(body: &str) -> String {
    let body = body.trim();
    if let Some(inner) = body
        .strip_prefix("<![CDATA[")
        .and_then(|b| b.strip_suffix("]]>"))
    {
        return inner.trim().to_owned();
    }
    if body.contains('<') {
        return String::new();
    }
    unescape(body)
}

/// The inside of the first `<name …>…</name>` element.
fn element<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}");
    let mut from = 0;
    while let Some(at) = xml[from..].find(&open) {
        let start = from + at + open.len();
        // `<dc:subjectFoo` is another element.
        let next = xml[start..].chars().next()?;
        if next == '>' || next.is_whitespace() || next == '/' {
            let head_end = start + xml[start..].find('>')?;
            if xml[..head_end].ends_with('/') {
                return Some("");
            }
            let close = format!("</{name}>");
            let end = head_end + 1 + xml[head_end + 1..].find(&close)?;
            return Some(&xml[head_end + 1..end]);
        }
        from = start;
    }
    None
}

/// The `<rdf:li>` items inside an element: each one's opening attributes and its inside.
fn items(xml: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find("<rdf:li") {
        let after = &rest[at + "<rdf:li".len()..];
        let Some(head) = after.find('>') else { break };
        if after[..head].ends_with('/') {
            rest = &after[head + 1..];
            continue;
        }
        let body = &after[head + 1..];
        let Some(end) = body.find("</rdf:li>") else {
            break;
        };
        out.push((&after[..head], &body[..end]));
        rest = &body[end + "</rdf:li>".len()..];
    }
    out
}

/// Text with XML's five entities and character references turned back into characters.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(end) = tail.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|n| n.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Whether XML allows the character in text; a line break and a tab are kept.
fn allowed(c: char) -> bool {
    (!c.is_control() || c == '\n' || c == '\t')
        && !('\u{FDD0}'..='\u{FDEF}').contains(&c)
        && (u32::from(c) & 0xFFFE) != 0xFFFE
}

/// Text made safe inside an XML element; characters XML forbids are left out.
fn escape(text: &str) -> String {
    text.chars()
        .filter(|&c| allowed(c))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_survive_a_packet_and_back() {
        let labels = Labels {
            tags: vec!["Sea & sand".into(), "<Family>".into(), "Лето".into()],
            caption: "At the \"old\" pier".into(),
        };
        let xml = packet(&labels);
        assert!(ours(&xml));
        assert_eq!(read(&xml), labels);
        assert_eq!(read(&packet(&Labels::default())), Labels::default());
    }

    #[test]
    fn other_programs_sidecars_are_read() {
        // As digiKam writes one: attributes on the description, a Bag with spaces, the caption
        // in a language alternative.
        let xml = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF>
            <rdf:Description rdf:about="" xmp:CreatorTool="digiKam-8.4.0">
              <dc:subjectLike>no</dc:subjectLike>
              <dc:subject>
                <rdf:Bag>
                  <rdf:li>Holiday</rdf:li>
                  <rdf:li> Tom &amp; Ann </rdf:li>
                  <rdf:li/>
                </rdf:Bag>
              </dc:subject>
              <dc:description><rdf:Alt><rdf:li xml:lang="x-default">Caf&#233; &#x2615;</rdf:li></rdf:Alt></dc:description>
            </rdf:Description></rdf:RDF></x:xmpmeta>"#;
        assert!(!ours(xml));
        let labels = read(xml);
        assert_eq!(labels.tags, ["Holiday", "Tom & Ann"]);
        assert_eq!(labels.caption, "Café ☕");
        assert_eq!(read("<dc:subject/>"), Labels::default());
        assert_eq!(unescape("a &bogus; & b"), "a &bogus; & b");
    }

    #[test]
    fn odd_characters_keep_the_sidecar_medleys_own() {
        for labels in [
            Labels {
                tags: vec![
                    "x \u{1}".into(),
                    "\u{2}".into(),
                    format!("{} y", "a".repeat(199)),
                ],
                caption: "line\none \u{3}".into(),
            },
            Labels {
                tags: vec![" padded ".into()],
                caption: format!("{} tail", "c".repeat(1999)),
            },
        ] {
            let kept = labels.bounded();
            assert!(ours(&packet(&kept)), "{kept:?}");
            assert_eq!(read(&packet(&kept)), kept);
        }
    }

    #[test]
    fn only_medleys_own_bytes_count_as_its_own() {
        let mine = packet(&Labels {
            tags: vec!["Sea".into()],
            caption: String::new(),
        });
        assert!(ours(&mine));
        // Another program kept the creator and added its own data.
        let added = mine.replace(
            "</rdf:Description>",
            "<xmp:Rating>5</xmp:Rating></rdf:Description>",
        );
        assert!(!ours(&added));
        let quoted = r#"<dc:description><rdf:Alt><rdf:li>xmp:CreatorTool="Medley"</rdf:li></rdf:Alt></dc:description>"#;
        assert!(!ours(quoted));
    }

    #[test]
    fn captions_prefer_the_default_language_and_odd_forms_read_safely() {
        let xml = r#"<!-- <dc:subject><rdf:Bag><rdf:li>Hidden</rdf:li></rdf:Bag></dc:subject> -->
            <dc:subject><rdf:Bag><rdf:li><![CDATA[Fish & chips]]></rdf:li>
            <rdf:li rdf:parseType="Resource"><rdf:value>Odd</rdf:value></rdf:li></rdf:Bag></dc:subject>
            <dc:description><rdf:Alt><rdf:li xml:lang="de">Hallo</rdf:li>
            <rdf:li xml:lang="x-default">Hello</rdf:li></rdf:Alt></dc:description>"#;
        let labels = read(xml);
        assert_eq!(labels.tags, ["Fish & chips"]);
        assert_eq!(labels.caption, "Hello");
        let many = Labels {
            tags: (0..50)
                .map(|n| format!("t{n}"))
                .chain(["t1".into()])
                .collect(),
            caption: "x".repeat(5000),
        }
        .bounded();
        assert_eq!(many.tags.len(), MAX_TAGS);
        assert_eq!(many.caption.chars().count(), MAX_CAPTION);
    }

    #[test]
    fn changes_are_made_against_what_the_sidecar_holds() -> Result<(), String> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
        let folder =
            std::env::temp_dir().join(format!("medley-xmp-change-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&folder).map_err(|e| e.to_string())?;
        let photo = folder.join("a.jpg");
        std::fs::write(&photo, b"x").map_err(|e| e.to_string())?;
        let fail = |(_, e): (Labels, String)| e;
        // Nothing to clear: no sidecar is made.
        assert_eq!(
            apply(&photo, &Change::ClearTags).map_err(fail)?,
            Labels::default()
        );
        assert!(!sidecar(&photo).exists());
        let set = Labels {
            tags: vec!["Old".into()],
            caption: "Kept".into(),
        };
        apply(&photo, &Change::Set(set)).map_err(fail)?;
        let added = apply(&photo, &Change::Add(vec!["New".into(), "Old".into()])).map_err(fail)?;
        assert_eq!(added.tags, ["Old", "New"]);
        assert_eq!(added.caption, "Kept");
        let cleared = apply(&photo, &Change::ClearTags).map_err(fail)?;
        assert_eq!(
            cleared,
            Labels {
                tags: Vec::new(),
                caption: "Kept".into()
            }
        );
        assert_eq!(read_sidecar(&photo), Some(cleared));
        // A photo whose sidecar another program wrote keeps it, and the labels it holds come back.
        let other = folder.join("b.jpg");
        std::fs::write(&other, b"x").map_err(|e| e.to_string())?;
        std::fs::write(
            sidecar(&other),
            "<dc:subject><rdf:Bag><rdf:li>Theirs</rdf:li></rdf:Bag></dc:subject>",
        )
        .map_err(|e| e.to_string())?;
        let refused = apply(&other, &Change::Add(vec!["Mine".into()]));
        assert!(matches!(&refused, Err((labels, _)) if labels.tags == ["Theirs"]));
        std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())
    }

    #[test]
    fn the_sidecar_is_new_ours_replaced_and_others_left() -> Result<(), String> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
        let folder =
            std::env::temp_dir().join(format!("medley-xmp-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&folder).map_err(|e| e.to_string())?;
        let photo = folder.join("photo.jpg");
        std::fs::write(&photo, b"not really a photo").map_err(|e| e.to_string())?;
        assert_eq!(sidecar(&photo), folder.join("photo.jpg.xmp"));
        assert_eq!(read_sidecar(&photo), None);
        let first = Labels {
            tags: vec!["One".into()],
            caption: String::new(),
        };
        write_sidecar(&photo, &first)?;
        assert_eq!(read_sidecar(&photo), Some(first));
        let second = Labels {
            tags: vec!["Two".into()],
            caption: "Caption".into(),
        };
        write_sidecar(&photo, &second)?;
        assert_eq!(read_sidecar(&photo), Some(second.clone()));
        // Another program's sidecar stays as it was.
        let foreign = folder.join("other.jpg");
        std::fs::write(&foreign, b"x").map_err(|e| e.to_string())?;
        let theirs = r#"<x:xmpmeta xmp:CreatorTool="darktable"><dc:subject><rdf:Bag><rdf:li>Kept</rdf:li></rdf:Bag></dc:subject></x:xmpmeta>"#;
        std::fs::write(sidecar(&foreign), theirs).map_err(|e| e.to_string())?;
        assert!(write_sidecar(&foreign, &second).is_err());
        assert_eq!(
            std::fs::read_to_string(sidecar(&foreign)).map_err(|e| e.to_string())?,
            theirs
        );
        assert_eq!(
            std::fs::read(&photo).map_err(|e| e.to_string())?,
            b"not really a photo"
        );
        let leftovers = std::fs::read_dir(&folder)
            .map_err(|e| e.to_string())?
            .filter(|e| {
                e.as_ref()
                    .is_ok_and(|e| e.file_name().to_string_lossy().ends_with(".new"))
            })
            .count();
        assert_eq!(leftovers, 0);
        std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())
    }
}
