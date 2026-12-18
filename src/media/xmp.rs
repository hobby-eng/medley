//! Tags and a caption kept in XMP: read from a sidecar `photo.jpg.xmp` beside the photo, which
//! digiKam and darktable read too, and written into Medley's own sidecars and into the XMP of
//! saved copies. The photo itself never changes. A sidecar is Medley's own only when it is,
//! byte for byte, what Medley writes for its labels: any other, including one of Medley's that
//! another program added to, is read but never written, since Medley cannot keep what it does
//! not understand in it.
use std::path::{Path, PathBuf};

/// The tags (`dc:subject`) and caption (`dc:description`) of a photo, and what Edit metadata
/// keeps beside it too: the author (`dc:creator`, names separated by `; `), the rights
/// (`dc:rights`) and the date taken (`photoshop:DateCreated`, as XMP writes dates).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Labels {
    pub tags: Vec<String>,
    pub caption: String,
    pub author: String,
    pub rights: String,
    pub taken: String,
}

impl Labels {
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty()
            && self.caption.is_empty()
            && self.author.is_empty()
            && self.rights.is_empty()
            && self.taken.is_empty()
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
        self.author = self
            .author
            .split(';')
            .map(|name| fit(name, MAX_TAG))
            .filter(|name| !name.is_empty())
            .take(MAX_TAGS)
            .collect::<Vec<_>>()
            .join("; ");
        self.rights = fit(&self.rights, MAX_CAPTION);
        // A date is digits, dashes, colons, `T`, a sign and a dot, as XMP writes it.
        self.taken = fit(&self.taken, 40)
            .chars()
            .filter(|c| c.is_ascii_digit() || "-:T+.Z".contains(*c))
            .collect();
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

/// The labels of an XMP packet, within Medley's limits: the properties of its top-level
/// descriptions only, never those of a structure or a history entry inside them.
pub fn read(xml: &str) -> Labels {
    let doc = Doc::parse(xml);
    let props = doc.props();
    Labels {
        tags: doc
            .property("dc:subject")
            .map(|node| doc.item_texts(node))
            .unwrap_or_default(),
        caption: props.description,
        author: props.creator,
        rights: props.rights,
        taken: props.date,
    }
    .bounded()
}

/// The properties Edit metadata reads from and writes into a photo's own XMP, as the window
/// shows them: the creators joined by `; `, the keywords by `, `.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Props {
    pub description: String,
    pub creator: String,
    pub rights: String,
    pub subject: String,
    pub date: String,
}

/// The properties of an XMP packet, from its top-level descriptions.
pub fn props(xml: &str) -> Props {
    Doc::parse(xml).props()
}

/// Which of `Props` a change writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Which {
    pub description: bool,
    pub creator: bool,
    pub rights: bool,
    pub subject: bool,
    pub date: bool,
}

/// One element of a packet: its name, where its start tag and its end are, and its parent.
#[derive(Clone, Debug)]
struct Node {
    name: String,
    /// The `<` of its start tag.
    start: usize,
    /// Just after its start tag's `>`.
    head_end: usize,
    /// Just after its end tag, or its start tag when it closes itself.
    end: usize,
    closed: bool,
    parent: Option<usize>,
}

/// A packet read as elements, enough to find and change the properties of its top-level
/// descriptions without touching anything else. Comments, CDATA sections and processing
/// instructions are stepped over; `None` when the elements do not nest.
struct Doc<'a> {
    xml: &'a str,
    nodes: Vec<Node>,
}

impl<'a> Doc<'a> {
    fn parse(xml: &'a str) -> Self {
        Self::try_parse(xml).unwrap_or(Doc {
            xml,
            nodes: Vec::new(),
        })
    }

    fn try_parse(xml: &'a str) -> Option<Self> {
        let mut nodes: Vec<Node> = Vec::new();
        let mut open: Vec<usize> = Vec::new();
        let mut at = 0;
        while let Some(found) = xml[at..].find('<') {
            let start = at + found;
            let rest = &xml[start..];
            let skip = |end: &str| rest.find(end).map(|e| start + e + end.len());
            if rest.starts_with("<!--") {
                at = skip("-->")?;
            } else if rest.starts_with("<![CDATA[") {
                at = skip("]]>")?;
            } else if rest.starts_with("<?") {
                at = skip("?>")?;
            } else if rest.starts_with("<!") {
                at = skip(">")?;
            } else if let Some(name) = rest.strip_prefix("</") {
                let close = name.find('>')?;
                let name = name[..close].trim();
                let index = open.pop()?;
                if nodes[index].name != name {
                    return None;
                }
                nodes[index].end = start + 2 + close + 1;
                at = nodes[index].end;
            } else {
                // The start tag ends at the first `>` outside quotes.
                let mut quote = None;
                let mut end = None;
                for (i, c) in rest.char_indices().skip(1) {
                    match (quote, c) {
                        (Some(q), c) if c == q => quote = None,
                        (None, '"' | '\'') => quote = Some(c),
                        (None, '>') => {
                            end = Some(i);
                            break;
                        }
                        _ => {}
                    }
                }
                let end = end?;
                let name: String = rest[1..end]
                    .chars()
                    .take_while(|c| !c.is_whitespace() && *c != '/' && *c != '>')
                    .collect();
                if name.is_empty() {
                    return None;
                }
                let closed = rest[..end].ends_with('/');
                let head_end = start + end + 1;
                nodes.push(Node {
                    name,
                    start,
                    head_end,
                    end: head_end,
                    closed,
                    parent: open.last().copied(),
                });
                if !closed {
                    open.push(nodes.len() - 1);
                }
                at = head_end;
            }
        }
        open.is_empty().then_some(Doc { xml, nodes })
    }

    fn children(&self, parent: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.nodes.len()).filter(move |i| self.nodes[*i].parent == Some(parent))
    }

    /// The top-level descriptions: those right inside `rdf:RDF`.
    fn descriptions(&self) -> Vec<usize> {
        (0..self.nodes.len())
            .filter(|i| {
                self.nodes[*i].name == "rdf:Description"
                    && self.nodes[*i]
                        .parent
                        .is_some_and(|p| self.nodes[p].name == "rdf:RDF")
            })
            .collect()
    }

    /// The first property of this name in a top-level description.
    fn property(&self, name: &str) -> Option<usize> {
        self.descriptions()
            .into_iter()
            .flat_map(|d| self.children(d).collect::<Vec<_>>())
            .find(|i| self.nodes[*i].name == name)
    }

    /// The attributes of a start tag, names with their values as written.
    fn attributes(&self, node: usize) -> Vec<(&'a str, &'a str, std::ops::Range<usize>)> {
        let n = &self.nodes[node];
        let head = &self.xml[n.start..n.head_end];
        let mut out = Vec::new();
        let mut at = 1 + n.name.len();
        let bytes = head.as_bytes();
        loop {
            while at < bytes.len() && (bytes[at] as char).is_whitespace() {
                at += 1;
            }
            let from = at;
            while at < bytes.len()
                && !matches!(bytes[at], b'=' | b'>' | b'/')
                && !(bytes[at] as char).is_whitespace()
            {
                at += 1;
            }
            if at == from || at >= bytes.len() || bytes[at] != b'=' {
                return out;
            }
            let name = &head[from..at];
            let quote = bytes.get(at + 1).copied();
            if !matches!(quote, Some(b'"' | b'\'')) {
                return out;
            }
            let Some(close) = head[at + 2..].find(quote.map(char::from).unwrap_or('"')) else {
                return out;
            };
            let value = &head[at + 2..at + 2 + close];
            // The whole attribute with the space before it, as the packet holds it.
            let whole = n.start + from - 1..n.start + at + 2 + close + 1;
            out.push((name, value, whole));
            at = at + 2 + close + 1;
        }
    }

    /// The `rdf:li` items of a property's container, with their start tags.
    fn items(&self, property: usize) -> Vec<usize> {
        self.children(property)
            .filter(|c| {
                matches!(
                    self.nodes[*c].name.as_str(),
                    "rdf:Alt" | "rdf:Seq" | "rdf:Bag"
                )
            })
            .flat_map(|container| self.children(container).collect::<Vec<_>>())
            .filter(|i| self.nodes[*i].name == "rdf:li")
            .collect()
    }

    /// An element's text: CDATA as it is, the rest unescaped; an element holding others, or
    /// closing itself, has none.
    fn text(&self, node: usize) -> String {
        let n = &self.nodes[node];
        if n.closed || self.children(node).next().is_some() {
            return String::new();
        }
        let close = self.xml[..n.end].rfind("</").unwrap_or(n.head_end);
        text(&self.xml[n.head_end..close.max(n.head_end)])
    }

    fn item_texts(&self, property: usize) -> Vec<String> {
        self.items(property)
            .into_iter()
            .map(|i| self.text(i))
            .filter(|t| !t.is_empty())
            .collect()
    }

    /// The default (else the only, else the first) text of a language alternative.
    fn alt_text(&self, name: &str) -> String {
        let Some(property) = self.property(name) else {
            return String::new();
        };
        let items = self.items(property);
        items
            .iter()
            .find(|i| self.lang(**i) == Some("x-default"))
            .or_else(|| items.first())
            .map(|i| self.text(*i))
            .unwrap_or_default()
    }

    fn lang(&self, node: usize) -> Option<&'a str> {
        self.attributes(node)
            .into_iter()
            .find(|(name, _, _)| *name == "xml:lang")
            .map(|(_, value, _)| value)
    }

    /// A simple property, as an element or an attribute of a top-level description.
    fn simple(&self, name: &str) -> String {
        if let Some(node) = self.property(name) {
            return self.text(node);
        }
        self.descriptions()
            .into_iter()
            .flat_map(|d| self.attributes(d))
            .find(|(attribute, _, _)| *attribute == name)
            .map(|(_, value, _)| unescape(value.trim()))
            .unwrap_or_default()
    }

    fn props(&self) -> Props {
        let joined = |name: &str, by: &str| {
            self.property(name)
                .map(|p| self.item_texts(p).join(by))
                .unwrap_or_default()
        };
        Props {
            description: self.alt_text("dc:description"),
            creator: joined("dc:creator", "; "),
            rights: self.alt_text("dc:rights"),
            subject: joined("dc:subject", ", "),
            date: self.simple("photoshop:DateCreated"),
        }
    }

    /// The byte ranges that remove every property of this name (or, with `prefix`, starting
    /// with it) from the top-level descriptions, elements and attributes alike.
    fn removals(&self, name: &str, prefix: bool) -> Vec<std::ops::Range<usize>> {
        let matches = |n: &str| {
            if prefix {
                n.starts_with(name)
            } else {
                n == name
            }
        };
        let mut out = Vec::new();
        for d in self.descriptions() {
            for child in self.children(d) {
                if matches(&self.nodes[child].name) {
                    out.push(self.nodes[child].start..self.nodes[child].end);
                }
            }
            for (attribute, _, whole) in self.attributes(d) {
                if matches(attribute) {
                    out.push(whole);
                }
            }
        }
        out
    }

    /// Whether the namespace prefix is declared on this element or one it lies in.
    fn declares(&self, node: usize, prefix: &str) -> bool {
        let key = format!("xmlns:{prefix}");
        let mut at = Some(node);
        while let Some(i) = at {
            if self.attributes(i).iter().any(|(name, _, _)| *name == key) {
                return true;
            }
            at = self.nodes[i].parent;
        }
        false
    }
}

/// The text with these ranges cut out and these insertions made, all in the original's
/// positions.
pub(crate) fn splice(xml: &str, mut edits: Vec<(std::ops::Range<usize>, String)>) -> String {
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut out = xml.to_owned();
    for (range, text) in edits {
        out.replace_range(range, &text);
    }
    out
}

/// The packet with the chosen properties replaced by `new`, an empty one removed, and the rest
/// of it, every other property, structure and language, left as it is. Only properties of its
/// top-level descriptions are changed; a new one goes into a description where its namespace
/// is declared, else into the first, which then declares it. With `place`, the GPS position
/// other programs keep in XMP (`exif:GPS…`) goes too. `None` when the packet does not nest or
/// does not read back as asked.
pub fn update(xml: &str, new: &Props, which: Which, place: bool) -> Option<String> {
    let doc = Doc::try_parse(xml)?;
    let descriptions = doc.descriptions();
    let first = *descriptions.first()?;
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let mut added: Vec<(&str, String)> = Vec::new();
    let split = |text: &str, by: char| -> Vec<String> {
        text.split(by)
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(escape)
            .collect()
    };
    for (on, name, value) in [
        (which.description, "dc:description", new.description.trim()),
        (which.rights, "dc:rights", new.rights.trim()),
    ] {
        if !on {
            continue;
        }
        match doc.property(name).filter(|_| !value.is_empty()) {
            // A language alternative keeps its other languages: the default, or the only
            // language there is, gets the new text.
            Some(property) => {
                let items = doc.items(property);
                let target = items
                    .iter()
                    .find(|i| doc.lang(**i) == Some("x-default"))
                    .or_else(|| (items.len() == 1).then(|| &items[0]))
                    .copied();
                match target {
                    Some(item) if !doc.nodes[item].closed => {
                        let n = &doc.nodes[item];
                        let close = doc.xml[..n.end].rfind("</")?;
                        edits.push((n.head_end..close, escape(value)));
                    }
                    _ => match doc
                        .children(property)
                        .find(|c| doc.nodes[*c].name == "rdf:Alt" && !doc.nodes[*c].closed)
                    {
                        // No default: one is added before the other languages.
                        Some(container) => {
                            let at = doc.nodes[container].head_end;
                            edits.push((
                                at..at,
                                format!(
                                    "<rdf:li xml:lang=\"x-default\">{}</rdf:li>",
                                    escape(value)
                                ),
                            ));
                        }
                        // An empty or odd property: written anew.
                        None => {
                            for range in doc.removals(name, false) {
                                edits.push((range, String::new()));
                            }
                            added.push((
                                "dc",
                                format!(
                                    "<{name}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></{name}>",
                                    escape(value)
                                ),
                            ));
                        }
                    },
                }
            }
            None => {
                for range in doc.removals(name, false) {
                    edits.push((range, String::new()));
                }
                if !value.is_empty() {
                    added.push((
                        "dc",
                        format!(
                            "<{name}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></{name}>",
                            escape(value)
                        ),
                    ));
                }
            }
        }
    }
    for (on, name, kind, values) in [
        (which.creator, "dc:creator", "Seq", split(&new.creator, ';')),
        (which.subject, "dc:subject", "Bag", split(&new.subject, ',')),
    ] {
        if on {
            for range in doc.removals(name, false) {
                edits.push((range, String::new()));
            }
            if !values.is_empty() {
                let lis: String = values
                    .iter()
                    .map(|v| format!("<rdf:li>{v}</rdf:li>"))
                    .collect();
                added.push((
                    "dc",
                    format!("<{name}><rdf:{kind}>{lis}</rdf:{kind}></{name}>"),
                ));
            }
        }
    }
    if which.date {
        for range in doc.removals("photoshop:DateCreated", false) {
            edits.push((range, String::new()));
        }
        if !new.date.trim().is_empty() {
            added.push((
                "photoshop",
                format!(
                    "<photoshop:DateCreated>{}</photoshop:DateCreated>",
                    escape(new.date.trim())
                ),
            ));
        }
    }
    if place {
        for range in doc.removals("exif:GPS", true) {
            edits.push((range, String::new()));
        }
    }
    // Each new property goes where its namespace is declared, else into the first description.
    let uri = |prefix: &str| match prefix {
        "photoshop" => "http://ns.adobe.com/photoshop/1.0/",
        _ => "http://purl.org/dc/elements/1.1/",
    };
    let mut into_first = String::new();
    let mut declare: Vec<&str> = Vec::new();
    for (prefix, element) in added {
        match descriptions
            .iter()
            .find(|d| doc.declares(**d, prefix) && !doc.nodes[**d].closed)
        {
            Some(d) => {
                let at = doc.nodes[*d].head_end;
                edits.push((at..at, element));
            }
            None => {
                if !doc.declares(first, prefix) && !declare.contains(&prefix) {
                    declare.push(prefix);
                }
                into_first.push_str(&element);
            }
        }
    }
    if !into_first.is_empty() || !declare.is_empty() {
        let n = &doc.nodes[first];
        let namespaces: String = declare
            .iter()
            .map(|prefix| format!(" xmlns:{prefix}=\"{}\"", uri(prefix)))
            .collect();
        if n.closed {
            // `<rdf:Description … />`: opened, the properties inside, closed again.
            let slash = doc.xml[..n.head_end].rfind('/')?;
            edits.push((
                slash..n.head_end,
                format!("{namespaces}>{into_first}</rdf:Description>"),
            ));
        } else {
            let gt = n.head_end - 1;
            edits.push((gt..n.head_end, format!("{namespaces}>{into_first}")));
        }
    }
    let out = splice(xml, edits);
    // The result must nest and say what was asked.
    let after = Doc::try_parse(&out)?.props();
    let joined = |text: &str, by: char, with: &str| {
        text.split(by)
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(with)
    };
    let same = |on: bool, a: &str, b: &str| !on || a == b;
    (same(
        which.description,
        &after.description,
        new.description.trim(),
    ) && same(which.rights, &after.rights, new.rights.trim())
        && same(
            which.creator,
            &after.creator,
            &joined(&new.creator, ';', "; "),
        )
        && same(
            which.subject,
            &after.subject,
            &joined(&new.subject, ',', ", "),
        )
        && same(which.date, &after.date, new.date.trim()))
    .then_some(out)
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
    let alt = |name: &str, value: &str| {
        if value.is_empty() {
            String::new()
        } else {
            format!(
                "<{name}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></{name}>",
                escape(value)
            )
        }
    };
    let description = alt("dc:description", &labels.caption);
    let creators: String = labels
        .author
        .split(';')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| format!("<rdf:li>{}</rdf:li>", escape(name)))
        .collect();
    let creator = if creators.is_empty() {
        String::new()
    } else {
        format!("<dc:creator><rdf:Seq>{creators}</rdf:Seq></dc:creator>")
    };
    let rights = alt("dc:rights", &labels.rights);
    // The namespace only when a date uses it, so the sidecars written before dates were kept
    // stay Medley's own.
    let photoshop = if labels.taken.is_empty() {
        ""
    } else {
        " xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\""
    };
    let date = if labels.taken.is_empty() {
        String::new()
    } else {
        format!(
            "<photoshop:DateCreated>{}</photoshop:DateCreated>",
            escape(&labels.taken)
        )
    };
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"{photoshop} xmp:CreatorTool=\"{CREATOR}\">{subject}{description}{creator}{rights}{date}</rdf:Description></rdf:RDF></x:xmpmeta>\n<?xpacket end=\"w\"?>\n"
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

/// A change refused: what the sidecar still holds, and why.
#[derive(Debug)]
pub struct Refused {
    pub now: Labels,
    pub why: String,
}

/// A change to a photo's labels, made against what its sidecar holds when it is written, so tags
/// added to many photos never drop the ones each already had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// These tags and this caption, as typed for one photo; the rest stays.
    Set(Labels),
    /// The fields Edit metadata changed, saved beside the photo: description as the caption,
    /// keywords as the tags; the rest stays.
    Meta(Labels, Which),
    /// These tags added to the ones the photo has.
    Add(Vec<String>),
    /// No tags; the caption stays.
    ClearTags,
}

/// Makes the change in the photo's sidecar and gives the labels it then holds; on a refusal,
/// the labels it still holds and why.
pub fn apply(photo: &Path, change: &Change) -> Result<Labels, Box<Refused>> {
    let path = sidecar(photo);
    let found = match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        _ => Some(read_found(photo).ok_or_else(|| {
            Box::new(Refused {
                now: Labels::default(),
                why: format!(
                    "{} cannot be read; the tags were not written.",
                    crate::files::label(&path)
                ),
            })
        })?),
    };
    let now = found.as_ref().map(|f| f.labels.clone()).unwrap_or_default();
    let next = match change {
        Change::Set(labels) => Labels {
            tags: labels.tags.clone(),
            caption: labels.caption.clone(),
            ..now.clone()
        },
        Change::Meta(labels, which) => Labels {
            // Keywords join the tags the photo has; Edit tags… takes tags off.
            tags: if which.subject {
                now.tags.iter().chain(&labels.tags).cloned().collect()
            } else {
                now.tags.clone()
            },
            caption: if which.description {
                labels.caption.clone()
            } else {
                now.caption.clone()
            },
            author: if which.creator {
                labels.author.clone()
            } else {
                now.author.clone()
            },
            rights: if which.rights {
                labels.rights.clone()
            } else {
                now.rights.clone()
            },
            taken: if which.date {
                labels.taken.clone()
            } else {
                now.taken.clone()
            },
        },
        Change::Add(tags) => Labels {
            tags: now.tags.iter().chain(tags).cloned().collect(),
            ..now.clone()
        },
        Change::ClearTags => Labels {
            tags: Vec::new(),
            ..now.clone()
        },
    }
    .bounded();
    if next == now && (found.is_some() || next.is_empty()) {
        return Ok(next);
    }
    write_sidecar(photo, &next)
        .map(|()| next)
        .map_err(|why| Box::new(Refused { now, why }))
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

/// Text with XML's five entities and character references turned back into characters.
pub(crate) fn unescape(text: &str) -> String {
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
pub(crate) fn escape(text: &str) -> String {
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
            ..Default::default()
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
    fn sidecars_written_before_dates_were_kept_stay_medleys_own() {
        let earlier = "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmp:CreatorTool=\"Medley\"><dc:subject><rdf:Bag><rdf:li>Sea</rdf:li></rdf:Bag></dc:subject><dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">Pier</rdf:li></rdf:Alt></dc:description></rdf:Description></rdf:RDF></x:xmpmeta>\n<?xpacket end=\"w\"?>\n";
        assert!(ours(earlier));
        assert_eq!(read(earlier).tags, ["Sea"]);
    }

    #[test]
    fn only_top_level_properties_are_read_and_changed() {
        // Lightroom keeps a structure with a description of its own first; a history entry
        // carries a description too.
        let lightroom = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
 <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:xmpMM="http://ns.adobe.com/xap/1.0/mm/">
  <crs:Look><rdf:Description crs:Name="Adobe Color"><crs:Group><rdf:Alt><rdf:li xml:lang="x-default">Profiles</rdf:li></rdf:Alt></crs:Group></rdf:Description></crs:Look>
  <xmpMM:Pantry><rdf:Bag><rdf:li><rdf:Description><dc:description><rdf:Alt><rdf:li xml:lang="x-default">Ingredient</rdf:li></rdf:Alt></dc:description></rdf:Description></rdf:li></rdf:Bag></xmpMM:Pantry>
  <dc:subject><rdf:Bag><rdf:li>Old</rdf:li></rdf:Bag></dc:subject>
  <dc:rights/>
 </rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let found = props(lightroom);
        assert_eq!(found.description, "", "the ingredient's is not the photo's");
        assert_eq!(found.subject, "Old");
        let new = Props {
            description: "Harbour".into(),
            subject: "New, Boats".into(),
            rights: "© Ann".into(),
            ..Props::default()
        };
        let which = Which {
            description: true,
            subject: true,
            rights: true,
            ..Which::default()
        };
        let out = update(lightroom, &new, which, false).unwrap();
        let after = props(&out);
        assert_eq!(
            (
                after.description.as_str(),
                after.subject.as_str(),
                after.rights.as_str()
            ),
            ("Harbour", "New, Boats", "© Ann")
        );
        // The structure and the pantry are as they were.
        assert!(out.contains(r#"<crs:Look><rdf:Description crs:Name="Adobe Color"><crs:Group><rdf:Alt><rdf:li xml:lang="x-default">Profiles</rdf:li></rdf:Alt></crs:Group></rdf:Description></crs:Look>"#), "{out}");
        assert!(out.contains("Ingredient"), "{out}");
        assert!(!out.contains("<dc:rights/>"), "{out}");
    }

    #[test]
    fn a_new_property_goes_where_its_namespace_is_declared() {
        // As exiftool writes: one description a namespace, single quotes.
        let exiftool = "<x:xmpmeta xmlns:x='adobe:ns:meta/'><rdf:RDF xmlns:rdf='http://www.w3.org/1999/02/22-rdf-syntax-ns#'>\n <rdf:Description rdf:about='' xmlns:dc='http://purl.org/dc/elements/1.1/'>\n  <dc:subject><rdf:Bag><rdf:li>One</rdf:li></rdf:Bag></dc:subject>\n </rdf:Description>\n <rdf:Description rdf:about='' xmlns:photoshop='http://ns.adobe.com/photoshop/1.0/' photoshop:DateCreated='2020-01-02T03:04:05'/>\n</rdf:RDF></x:xmpmeta>";
        assert_eq!(props(exiftool).date, "2020-01-02T03:04:05");
        let new = Props {
            date: "2026-12-16T14:30:00".into(),
            creator: "Ann; Tom".into(),
            ..Props::default()
        };
        let which = Which {
            date: true,
            creator: true,
            ..Which::default()
        };
        let out = update(exiftool, &new, which, false).unwrap();
        let doc = Doc::try_parse(&out).unwrap();
        // The date went into the description that declares photoshop, the creators into dc's.
        let date = doc.property("photoshop:DateCreated").unwrap();
        assert!(doc.declares(date, "photoshop"), "{out}");
        let creator = doc.property("dc:creator").unwrap();
        assert!(doc.declares(creator, "dc"), "{out}");
        assert_eq!(props(&out).date, "2026-12-16T14:30:00");
        // Nothing declares photoshop where it is used without it.
        let bare = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about=""/></rdf:RDF></x:xmpmeta>"#;
        let out = update(bare, &new, which, false).unwrap();
        let doc = Doc::try_parse(&out).unwrap();
        assert!(
            doc.declares(doc.property("photoshop:DateCreated").unwrap(), "photoshop"),
            "{out}"
        );
        assert!(
            doc.declares(doc.property("dc:creator").unwrap(), "dc"),
            "{out}"
        );
    }

    #[test]
    fn clearing_a_described_photo_and_its_place() {
        let packet = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:exif="http://ns.adobe.com/exif/1.0/" exif:GPSLatitude="48,51.5N"><dc:description><rdf:Alt><rdf:li xml:lang="x-default">Old</rdf:li><rdf:li xml:lang="de">Alt</rdf:li></rdf:Alt></dc:description><exif:GPSLongitude>2,17.7E</exif:GPSLongitude><dc:creator/></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let which = Which {
            description: true,
            creator: true,
            ..Which::default()
        };
        let out = update(packet, &Props::default(), which, true).unwrap();
        assert!(
            !out.contains("dc:description") && !out.contains("GPS") && !out.contains("dc:creator"),
            "{out}"
        );
        // A text that only looks like an attribute is not one.
        let caption = r#"<x:xmpmeta><rdf:RDF><rdf:Description rdf:about=""><dc:description><rdf:Alt><rdf:li xml:lang="x-default">see photoshop:DateCreated="2020"</rdf:li></rdf:Alt></dc:description></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        assert_eq!(props(caption).date, "");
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
                ..Default::default()
            },
            Labels {
                tags: vec![" padded ".into()],
                caption: format!("{} tail", "c".repeat(1999)),
                ..Default::default()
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
            ..Default::default()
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
        let xml = r#"<x:xmpmeta><rdf:RDF><rdf:Description rdf:about=""><!-- <dc:subject><rdf:Bag><rdf:li>Hidden</rdf:li></rdf:Bag></dc:subject> -->
            <dc:subject><rdf:Bag><rdf:li><![CDATA[Fish & chips]]></rdf:li>
            <rdf:li rdf:parseType="Resource"><rdf:value>Odd</rdf:value></rdf:li></rdf:Bag></dc:subject>
            <dc:description><rdf:Alt><rdf:li xml:lang="de">Hallo</rdf:li>
            <rdf:li xml:lang="x-default">Hello</rdf:li></rdf:Alt></dc:description></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let labels = read(xml);
        assert_eq!(labels.tags, ["Fish & chips"]);
        assert_eq!(labels.caption, "Hello");
        let many = Labels {
            tags: (0..50)
                .map(|n| format!("t{n}"))
                .chain(["t1".into()])
                .collect(),
            caption: "x".repeat(5000),
            ..Default::default()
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
        let fail = |refused: Box<Refused>| refused.why;
        // Nothing to clear: no sidecar is made.
        assert_eq!(
            apply(&photo, &Change::ClearTags).map_err(fail)?,
            Labels::default()
        );
        assert!(!sidecar(&photo).exists());
        let set = Labels {
            tags: vec!["Old".into()],
            caption: "Kept".into(),
            ..Default::default()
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
                caption: "Kept".into(),
                ..Default::default()
            }
        );
        assert_eq!(read_sidecar(&photo), Some(cleared));
        // A photo whose sidecar another program wrote keeps it, and the labels it holds come back.
        let other = folder.join("b.jpg");
        std::fs::write(&other, b"x").map_err(|e| e.to_string())?;
        std::fs::write(
            sidecar(&other),
            "<x:xmpmeta><rdf:RDF><rdf:Description><dc:subject><rdf:Bag><rdf:li>Theirs</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>",
        )
        .map_err(|e| e.to_string())?;
        let refused = apply(&other, &Change::Add(vec!["Mine".into()]));
        assert!(matches!(&refused, Err(no) if no.now.tags == ["Theirs"]));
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
            ..Default::default()
        };
        write_sidecar(&photo, &first)?;
        assert_eq!(read_sidecar(&photo), Some(first));
        let second = Labels {
            tags: vec!["Two".into()],
            caption: "Caption".into(),
            ..Default::default()
        };
        write_sidecar(&photo, &second)?;
        assert_eq!(read_sidecar(&photo), Some(second.clone()));
        // Another program's sidecar stays as it was.
        let foreign = folder.join("other.jpg");
        std::fs::write(&foreign, b"x").map_err(|e| e.to_string())?;
        let theirs = r#"<x:xmpmeta><rdf:RDF><rdf:Description xmp:CreatorTool="darktable"><dc:subject><rdf:Bag><rdf:li>Kept</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#;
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
