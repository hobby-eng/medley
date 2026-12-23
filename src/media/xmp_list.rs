//! Every property of an XMP packet with a value of its own, for Edit metadata's list of all
//! tags: attributes of an `rdf:Description`, elements holding text, and the items of lists and
//! language alternatives, each with where its value lies in the packet, so that a change
//! replaces those bytes alone and the packet keeps everything else as it was.
use std::ops::Range;

/// One property as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    /// Its path, such as `dc:title[x-default]`, `dc:subject[2]` or `exif:Flash/exif:Fired`.
    pub path: String,
    /// The value, its entities read.
    pub value: String,
    /// Where the value's text lies in the packet.
    pub at: Range<usize>,
}

/// The most properties listed.
const MOST: usize = 4096;
/// The longest path of a property, in bytes: a packet with a longer one is left as it is.
const LONGEST: usize = 1024;
/// The deepest nesting followed.
const DEEPEST: usize = 64;

/// One open element while the packet is read.
struct Open {
    name: String,
    /// Where its content starts.
    content: usize,
    /// It holds other elements, so its text is no value of its own.
    parent: bool,
    /// The items of a list it holds so far.
    items: usize,
    /// For an `rdf:li`: its place in the list, or its language.
    item: Option<String>,
}

/// Every property of the packet with a value, in the packet's order; `None` when the packet
/// does not read as XML this reader follows.
pub fn properties(xml: &str) -> Option<Vec<Property>> {
    let mut found = Vec::new();
    let mut stack: Vec<Open> = Vec::new();
    let mut at = 0;
    while let Some(offset) = xml[at..].find('<') {
        let start = at + offset;
        if xml[start..].starts_with("<!--") {
            at = start + xml[start..].find("-->")? + 3;
            continue;
        }
        if xml[start..].starts_with("<?") {
            at = start + xml[start..].find("?>")? + 2;
            continue;
        }
        if xml[start..].starts_with("<![CDATA[") || xml[start..].starts_with("<!") {
            // A CDATA section or a declaration: values with one are left as they are.
            return None;
        }
        let end = start + tag_end(&xml[start..])?;
        let inner = &xml[start + 1..end];
        if let Some(name) = inner.strip_prefix('/') {
            let open = stack.pop()?;
            if open.name != name.trim() {
                return None;
            }
            if !open.parent && !is_container(&open.name) && open.name != "rdf:Description" {
                let text = &xml[open.content..start];
                let path = path_of(&stack, &open);
                if path.len() > LONGEST {
                    return None;
                }
                if !text.trim().is_empty() || !path.is_empty() {
                    found.push(Property {
                        path,
                        value: super::xmp::unescape(text),
                        at: open.content..start,
                    });
                }
            }
            at = end + 1;
            continue;
        }
        let empty = inner.ends_with('/');
        let inner = inner.strip_suffix('/').unwrap_or(inner);
        let name_end = inner
            .find(|c: char| c.is_whitespace())
            .unwrap_or(inner.len());
        let name = inner[..name_end].to_owned();
        if let Some(parent) = stack.last_mut() {
            parent.parent = true;
        }
        let attributes = attributes(xml, start + 1 + name_end, start + 1 + inner.len())?;
        let mut item = None;
        if name == "rdf:li" {
            let list = stack.last_mut()?;
            list.items += 1;
            item = Some(
                attributes
                    .iter()
                    .find(|(n, _)| n == "xml:lang")
                    .map_or_else(
                        || list.items.to_string(),
                        |(_, r)| xml[r.clone()].to_owned(),
                    ),
            );
        }
        let open = Open {
            name,
            content: end + 1,
            parent: false,
            items: 0,
            item,
        };
        // An `rdf:Description`'s attributes, and those of a structure written as attributes,
        // are properties of their own.
        for (attribute, range) in &attributes {
            if attribute.starts_with("xmlns")
                || attribute.starts_with("rdf:")
                || attribute.starts_with("xml:")
            {
                continue;
            }
            let mut path = path_of(&stack, &open);
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(attribute);
            if path.len() > LONGEST || found.len() > MOST {
                return None;
            }
            found.push(Property {
                path,
                value: super::xmp::unescape(&xml[range.clone()]),
                at: range.clone(),
            });
        }
        if !empty {
            if stack.len() >= DEEPEST {
                return None;
            }
            stack.push(open);
        }
        if found.len() > MOST {
            return None;
        }
        at = end + 1;
    }
    stack.is_empty().then_some(found)
}

/// The packet with each property's value replaced by the new text, escaped as XML needs.
pub fn with_values(xml: &str, changes: &[(Range<usize>, String)]) -> String {
    let edits: Vec<(Range<usize>, String)> = changes
        .iter()
        .map(|(range, text)| {
            // Quotes too, since the value may be an attribute's.
            let escaped = super::xmp::escape(text)
                .replace('"', "&quot;")
                .replace('\'', "&apos;");
            (range.clone(), escaped)
        })
        .collect();
    super::xmp::splice(xml, edits)
}

/// RDF's containers, which hold properties and items but are none themselves.
fn is_container(name: &str) -> bool {
    matches!(
        name,
        "x:xmpmeta" | "x:xapmeta" | "rdf:RDF" | "rdf:Alt" | "rdf:Bag" | "rdf:Seq"
    )
}

/// The path of a property inside the open elements: the names of the properties around it,
/// with each list item's place or language, containers and descriptions left out.
fn path_of(stack: &[Open], last: &Open) -> String {
    let mut path = String::new();
    for open in stack.iter().chain(std::iter::once(last)) {
        if open.name == "rdf:li" {
            if let Some(item) = &open.item {
                path.push_str(&format!("[{item}]"));
            }
            continue;
        }
        if is_container(&open.name) || open.name == "rdf:Description" {
            continue;
        }
        if !path.is_empty() {
            path.push('/');
        }
        path.push_str(&open.name);
    }
    path
}

/// Where the tag starting the text ends: the `>` outside quoted values.
fn tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in text.char_indices().skip(1) {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '>') => return Some(i),
            (None, '<') => return None,
            _ => {}
        }
    }
    None
}

/// A tag's attributes between `from` and `to`, each with where its value lies.
fn attributes(xml: &str, from: usize, to: usize) -> Option<Vec<(String, Range<usize>)>> {
    let mut found = Vec::new();
    let mut at = from;
    loop {
        let rest = &xml[at..to];
        let skipped = rest.len() - rest.trim_start().len();
        at += skipped;
        if at >= to {
            return Some(found);
        }
        let rest = &xml[at..to];
        let equals = rest.find('=')?;
        let name = rest[..equals].trim().to_owned();
        let after = &rest[equals + 1..];
        let lead = after.len() - after.trim_start().len();
        let quote = after[lead..].chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let value_start = at + equals + 1 + lead + 1;
        let value_end = value_start + xml[value_start..to].find(quote)?;
        if name.is_empty() || name.contains(char::is_whitespace) {
            return None;
        }
        found.push((name, value_start..value_end));
        at = value_end + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACKET: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmp:Rating="4">
<dc:title><rdf:Alt><rdf:li xml:lang="x-default">Sea &amp; sky</rdf:li></rdf:Alt></dc:title>
<dc:subject><rdf:Bag><rdf:li>beach</rdf:li><rdf:li>summer</rdf:li></rdf:Bag></dc:subject>
<xmp:Label>Blue</xmp:Label>
<!-- a comment -->
<exif:Flash rdf:parseType="Resource" xmlns:exif="http://ns.adobe.com/exif/1.0/"><exif:Fired>False</exif:Fired></exif:Flash>
</rdf:Description></rdf:RDF></x:xmpmeta>"#;

    #[test]
    fn a_crafted_packet_costs_no_more_than_its_size() {
        // Many `&` that end nothing are read in one pass.
        let ampersands = "&".repeat(4_000_000);
        let xml = format!("<rdf:RDF><a:b>{ampersands}</a:b></rdf:RDF>");
        let found = properties(&xml).unwrap();
        assert_eq!(found[0].value.len(), ampersands.len());
        // A long name is not copied once for each attribute.
        let attributes: String = (0..5000).map(|n| format!(" p:a{n}='1'")).collect();
        let xml = format!("<a:{}{attributes}/>", "n".repeat(1_000_000));
        assert_eq!(properties(&xml), None);
    }

    #[test]
    fn every_property_with_a_value_is_listed_with_its_place() {
        let found = properties(PACKET).unwrap();
        let pairs: Vec<(&str, &str)> = found
            .iter()
            .map(|p| (p.path.as_str(), p.value.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("xmp:Rating", "4"),
                ("dc:title[x-default]", "Sea & sky"),
                ("dc:subject[1]", "beach"),
                ("dc:subject[2]", "summer"),
                ("xmp:Label", "Blue"),
                ("exif:Flash/exif:Fired", "False"),
            ]
        );
        for property in &found {
            assert!(PACKET[property.at.clone()].contains(&property.value.replace('&', "&amp;")));
        }
    }

    #[test]
    fn a_change_replaces_its_value_alone() {
        let found = properties(PACKET).unwrap();
        let title = found
            .iter()
            .find(|p| p.path == "dc:title[x-default]")
            .unwrap();
        let rating = found.iter().find(|p| p.path == "xmp:Rating").unwrap();
        let changed = with_values(
            PACKET,
            &[
                (title.at.clone(), "Sun <& rain>".into()),
                (rating.at.clone(), "5".into()),
            ],
        );
        let again = properties(&changed).unwrap();
        assert_eq!(again.len(), found.len());
        assert!(
            again
                .iter()
                .any(|p| p.path == "dc:title[x-default]" && p.value == "Sun <& rain>")
        );
        assert!(
            again
                .iter()
                .any(|p| p.path == "xmp:Rating" && p.value == "5")
        );
        assert!(
            changed.contains("<!-- a comment -->"),
            "the rest stays as it was"
        );
    }

    #[test]
    fn a_packet_this_reader_does_not_follow_lists_nothing() {
        assert!(properties("<a><b></a></b>").is_none());
        assert!(properties("<a><![CDATA[x]]></a>").is_none());
    }
}
