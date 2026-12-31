use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::attributes::{Attributes, Name, Text};
use crate::numbers::is_space;
use crate::{Error, error, text};

const SVG: &str = "http://www.w3.org/2000/svg";
const PAGE: &str = "http://www.w3.org/1999/xhtml";
const XLINK: &str = "http://www.w3.org/1999/xlink";
const LONGEST_ENTITY: usize = 128;

pub(crate) struct Element<'a> {
    pub name: Text<'a>,
    pub attrs: Rc<Attributes<'a>>,
    pub children: Vec<usize>,
    pub parent: Option<usize>,
    pub text: String,
    pub raw_d: Option<(usize, usize)>,
    // Synthetic groups may composite <use> separately from their CSS parent value.
    pub use_opacity_for_children: Option<f32>,
    pub english: Cell<Option<bool>>,
    pub choice: Cell<Option<Option<usize>>>,
}

impl<'a> Element<'a> {
    pub fn new(name: Text<'a>, attrs: Attributes<'a>) -> Self {
        Self {
            name,
            attrs: Rc::new(attrs),
            children: Vec::new(),
            parent: None,
            text: String::new(),
            raw_d: None,
            use_opacity_for_children: None,
            english: Cell::new(None),
            choice: Cell::new(None),
        }
    }

    pub fn passes_conditions(&self) -> bool {
        self.attrs.named("requiredExtensions").is_none() && self.is_for_english()
    }

    pub fn is_for_english(&self) -> bool {
        if let Some(known) = self.english.get() {
            return known;
        }
        let english = self.speaks_english();
        self.english.set(Some(english));
        english
    }

    fn speaks_english(&self) -> bool {
        let Some(languages) = self.attrs.others.get("systemLanguage") else {
            return true;
        };
        text::split_on(&text::lowercased(languages), ',')
            .iter()
            .any(|language| {
                text::split_on(text::trimmed_lines(language), '-').first() == Some(&"en")
            })
    }
}

pub(crate) struct Document<'a> {
    pub elements: Vec<Element<'a>>,
    pub root: usize,
    pub has_id: bool,
    pub has_style: bool,
    pub expanded_bytes: usize,
}

#[derive(Clone)]
struct Prefixes {
    usual: Option<&'static str>,
    more: Vec<String>,
}

impl Prefixes {
    fn new(usual: &'static str) -> Self {
        Self {
            usual: Some(usual),
            more: Vec::new(),
        }
    }

    fn contains(&self, prefix: &str) -> bool {
        self.usual == Some(prefix) || self.more.iter().any(|known| known == prefix)
    }

    fn len(&self) -> usize {
        usize::from(self.usual.is_some()) + self.more.len()
    }

    fn forget(&mut self, prefix: &str) {
        if self.usual == Some(prefix) {
            self.usual = None;
        }
        self.more.retain(|known| known != prefix);
    }

    fn add(&mut self, prefix: &str) {
        self.more.push(prefix.to_string());
    }
}

#[derive(Clone)]
struct Namespaces {
    home: Option<String>,
    foreign: Option<String>,
    svg: Prefixes,
    xlink: Prefixes,
}

impl Namespaces {
    fn declares(attrs: &Attributes) -> bool {
        attrs.others.keys().any(|key| key.starts_with("xmlns"))
    }

    fn declare(&mut self, attrs: &Attributes, root: bool) {
        if let Some(value) = attrs.others.get("xmlns") {
            if root {
                self.home = Some(value.to_string());
            }
            self.foreign = (value != SVG && Some(value.as_ref()) != self.home.as_deref())
                .then(|| value.to_string());
        }
        for (key, value) in attrs.others.iter() {
            if !text::starts_with(key, "xmlns:") {
                continue;
            }
            let prefix = &key[6..];
            for (set, address) in [(&mut self.svg, SVG), (&mut self.xlink, XLINK)] {
                set.forget(prefix);
                if value == address {
                    set.add(prefix);
                }
            }
        }
    }

    fn link(&self, attrs: &mut Attributes) {
        let usual = self.xlink.contains("xlink");
        if attrs.others.is_empty() && usual {
            return;
        }
        if usual {
            if self.xlink.len() == 1 || attrs.get(Name::XlinkHref).is_some() {
                return;
            }
        } else {
            attrs.remove(Name::XlinkHref);
        }
        let found = attrs
            .others
            .iter()
            .find(|(key, _)| {
                text::ends_with(key, ":href") && self.xlink.contains(text::drop_last(key, 5))
            })
            .map(|(_, value)| value.clone());
        if let Some(value) = found {
            attrs.set(Name::XlinkHref, value);
        }
    }

    fn local<'a>(&self, name: Text<'a>) -> Text<'a> {
        let colon = if name.contains(':') {
            text::find_char(&name, ':')
        } else {
            None
        };
        let Some(colon) = colon else {
            return match &self.foreign {
                Some(foreign) if !(foreign == PAGE && name == "style") => format!(":{name}").into(),
                _ => name,
            };
        };
        if !self.svg.contains(&name[..colon]) {
            return name;
        }
        match name {
            Text::Borrowed(name) => Text::Borrowed(&name[colon + 1..]),
            Text::Shared(name) => name[colon + 1..].to_string().into(),
        }
    }
}

#[derive(Clone, Copy)]
enum Source<'a, 's> {
    Document(&'a str),
    Entity(&'s [u8]),
}

impl<'a, 's> Source<'a, 's> {
    fn bytes(self) -> &'s [u8]
    where
        'a: 's,
    {
        match self {
            Self::Document(text) => text.as_bytes(),
            Self::Entity(bytes) => bytes,
        }
    }

    fn text(self, from: usize, to: usize) -> Text<'a> {
        match self {
            Self::Document(text) => match text.get(from..to) {
                Some(part) => Text::Borrowed(part),
                None => String::from_utf8_lossy(&text.as_bytes()[from..to])
                    .into_owned()
                    .into(),
            },
            Self::Entity(bytes) => String::from_utf8_lossy(&bytes[from..to])
                .into_owned()
                .into(),
        }
    }
}

struct Open {
    element: usize,
    namespaces: Rc<Namespaces>,
}

struct Reader<'a> {
    elements: Vec<Element<'a>>,
    stack: Vec<Open>,
    count: usize,
    max_elements: usize,
    max_depth: usize,
    max_bytes: usize,
    has_id: bool,
    has_style: bool,
    entities: HashMap<String, Rc<[u8]>>,
    expanded_bytes: usize,
    entity_depth: usize,
    spare: Vec<(Name, Text<'a>)>,
}

fn find(bytes: &[u8], from: usize, wanted: &[u8]) -> Option<usize> {
    bytes
        .get(from..)?
        .windows(wanted.len())
        .position(|w| w == wanted)
        .map(|at| from + at + wanted.len())
}

fn skip_past(bytes: &[u8], at: usize, wanted: &str) -> Result<usize, Error> {
    find(bytes, at, wanted.as_bytes()).map_or_else(|| error("unterminated markup"), Ok)
}

fn scan_value(bytes: &[u8], mut at: usize, quote: u8) -> (usize, bool) {
    const ONES: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = 0x8080_8080_8080_8080;
    let quotes = u64::from(quote) * ONES;
    let special = |word: u64| {
        let zero = |word: u64| word.wrapping_sub(ONES) & !word & HIGH;
        zero(word ^ quotes)
            | zero(word ^ (u64::from(b'&') * ONES))
            | (word.wrapping_sub(ONES * 0x20) & !word & HIGH)
    };
    let mut plain = true;
    let step = |at: &mut usize, plain: &mut bool| match bytes.get(*at) {
        Some(&byte) if byte != quote => {
            *plain &= !(byte < 0x20 || byte == b'&');
            *at += 1;
            true
        }
        _ => false,
    };
    for _ in 0..16 {
        if !step(&mut at, &mut plain) {
            return (at, plain);
        }
    }
    loop {
        while let Some(block) = bytes.get(at..at + 32) {
            let mut found = 0;
            for &word in block.as_chunks::<8>().0 {
                found |= special(u64::from_le_bytes(word));
            }
            if found != 0 {
                break;
            }
            at += 32;
        }
        for _ in 0..32 {
            if !step(&mut at, &mut plain) {
                return (at, plain);
            }
        }
    }
}

fn name_end(bytes: &[u8], start: usize) -> Result<usize, Error> {
    let end = bytes[start..]
        .iter()
        .position(|&b| is_space(b) || matches!(b, b'/' | b'>' | b'='))
        .map_or(bytes.len(), |n| start + n);
    if end > start && end - start <= 128 {
        Ok(end)
    } else {
        error("bad name")
    }
}

fn skip_space(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(|&b| is_space(b)) {
        at += 1;
    }
    at
}

fn plain_entities(raw: &str) -> Text<'_> {
    if !raw.contains('&') {
        return Text::Borrowed(raw);
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = text::find_char(rest, '&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let replaced = text::find_char(text::prefix(after, 12), ';')
            .and_then(|semi| character(&after[..semi]).map(|c| (c, semi)));
        match replaced {
            Some((c, semi)) => {
                out.push(c);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.into()
}

fn character(entity: &str) -> Option<char> {
    let number = |digits: &str, radix: u32| {
        let value = match digits.strip_prefix('-') {
            Some(zeros) => (!zeros.is_empty() && zeros.bytes().all(|b| b == b'0')).then_some(0),
            None => u32::from_str_radix(digits, radix).ok(),
        };
        value.and_then(char::from_u32)
    };
    match entity {
        "lt" => Some('<'),
        "gt" => Some('>'),
        "amp" => Some('&'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            if (text::starts_with(entity, "#x") || text::starts_with(entity, "#X"))
                && let Some(c) = number(text::drop_first(entity, 2), 16)
            {
                return Some(c);
            }
            if text::starts_with(entity, "#") {
                number(text::drop_first(entity, 1), 10)
            } else {
                None
            }
        }
    }
}

fn normalize_space(raw: &[u8]) -> Cow<'_, [u8]> {
    if raw.iter().any(|&b| b != b' ' && is_space(b)) {
        let mut out = Vec::with_capacity(raw.len());
        let mut bytes = raw.iter().copied().peekable();
        while let Some(b) = bytes.next() {
            if b == b'\r' {
                bytes.next_if_eq(&b'\n');
            }
            out.push(if is_space(b) { b' ' } else { b });
        }
        Cow::Owned(out)
    } else {
        Cow::Borrowed(raw)
    }
}

impl<'a> Reader<'a> {
    fn entity(&self, bytes: &[u8], at: usize) -> Option<(Rc<[u8]>, usize)> {
        if self.entities.is_empty() {
            return None;
        }
        let end = at
            + bytes[at..]
                .iter()
                .take(LONGEST_ENTITY + 2)
                .position(|&b| b == b';')?;
        let value = self
            .entities
            .get(String::from_utf8_lossy(&bytes[at + 1..end]).as_ref())?;
        Some((value.clone(), end + 1))
    }

    fn spend(&mut self, length: usize, depth: usize) -> Result<(), Error> {
        self.expanded_bytes += length;
        if depth < 16 && self.expanded_bytes <= self.max_bytes {
            Ok(())
        } else {
            error(format!(
                "entities expand to more than {} bytes or nest deeper than 16",
                self.max_bytes
            ))
        }
    }

    fn decoded(&mut self, raw: &[u8], depth: usize, out: &mut String) -> Result<(), Error> {
        let mut start = 0;
        let mut index = 0;
        while index < raw.len() {
            let found = if raw[index] == b'&' {
                self.entity(raw, index)
            } else {
                None
            };
            let Some((value, end)) = found else {
                index += 1;
                continue;
            };
            self.spend(value.len(), self.entity_depth + depth)?;
            out.push_str(&plain_entities(&String::from_utf8_lossy(
                &raw[start..index],
            )));
            self.decoded(&value, depth + 1, out)?;
            (start, index) = (end, end);
        }
        out.push_str(&plain_entities(&String::from_utf8_lossy(&raw[start..])));
        Ok(())
    }

    fn append_text(&mut self, part: &str) {
        if let Some(parent) = self.stack.last() {
            let element = &mut self.elements[parent.element];
            if element.name == "style" {
                element.text.push_str(part);
            }
        }
    }

    fn in_style(&self) -> bool {
        self.stack
            .last()
            .is_some_and(|open| self.elements[open.element].name == "style")
    }

    fn expand(&mut self, value: &[u8]) -> Result<(), Error> {
        self.spend(value.len(), self.entity_depth)?;
        let opened = self.stack.len();
        self.entity_depth += 1;
        self.read(Source::Entity(value))?;
        self.entity_depth -= 1;
        if self.stack.len() == opened {
            Ok(())
        } else {
            error("an entity leaves an element open")
        }
    }

    fn read<'s>(&mut self, source: Source<'a, 's>) -> Result<(), Error>
    where
        'a: 's,
    {
        let bytes = source.bytes();
        let opened = self.stack.len();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] != b'<' {
                let start = i;
                let mut reference = None;
                while i < bytes.len() && bytes[i] != b'<' {
                    if bytes[i] == b'&' {
                        reference = self.entity(bytes, i);
                        if reference.is_some() {
                            break;
                        }
                    }
                    i += 1;
                }
                if self.in_style() {
                    let part = source.text(start, i);
                    self.append_text(&plain_entities(&part));
                }
                if let Some((value, end)) = reference {
                    i = end;
                    self.expand(&value)?;
                }
                continue;
            }
            let rest = &bytes[i..];
            if rest.starts_with(b"<!--") {
                i = skip_past(bytes, i + 4, "-->")?;
            } else if rest.starts_with(b"<![CDATA[") {
                let start = i + 9;
                i = skip_past(bytes, start, "]]>")?;
                if self.in_style() {
                    let part = source.text(start, i - 3);
                    self.append_text(&part);
                }
            } else if rest.starts_with(b"<!") {
                let start = i;
                let mut bracket = 0i64;
                while i < bytes.len() {
                    let b = bytes[i];
                    i += 1;
                    bracket += i64::from(b == b'[') - i64::from(b == b']');
                    if b == b'>' && bracket <= 0 {
                        break;
                    }
                }
                if self.stack.len() == 1 && self.entity_depth == 0 {
                    self.read_entities(&bytes[..i], start);
                }
            } else if rest.starts_with(b"<?") {
                i = skip_past(bytes, i, "?>")?;
            } else if rest.starts_with(b"</") {
                let start = i + 2;
                let end = name_end(bytes, start)?;
                let name = source.text(start, end);
                i = skip_past(bytes, end, ">")?;
                let matches = self.stack.len() > opened
                    && self.stack.last().is_some_and(|last| {
                        self.elements[last.element].name
                            == last.namespaces.local(Text::Borrowed(&name))
                    });
                if !matches {
                    return error(format!("mismatched </{name}>"));
                }
                self.stack.pop();
            } else {
                i = self.open(source, i + 1)?;
            }
        }
        Ok(())
    }

    fn open<'s>(&mut self, source: Source<'a, 's>, start: usize) -> Result<usize, Error>
    where
        'a: 's,
    {
        let bytes = source.bytes();
        let mut i = name_end(bytes, start)?;
        let tag = source.text(start, i);
        let mut attrs = Attributes::reusing(std::mem::take(&mut self.spare));
        let mut raw_d = None;
        let mut closed = false;
        loop {
            i = skip_space(bytes, i);
            let Some(&next) = bytes.get(i) else {
                return error(format!("unterminated <{tag}>"));
            };
            if next == b'>' {
                i += 1;
                break;
            }
            if bytes[i..].starts_with(b"/>") {
                i += 2;
                closed = true;
                break;
            }
            let end = name_end(bytes, i)?;
            let key = source.text(i, end);
            let known = Name::known(&key);
            let present = match known {
                Some(name) => attrs.get(name).is_some() || (name == Name::D && raw_d.is_some()),
                None => attrs.others.contains_key(&key),
            };
            if present {
                return error(format!("duplicate attribute {key}"));
            }
            i = skip_space(bytes, end);
            if bytes.get(i) != Some(&b'=') {
                return error(format!("unquoted attribute {key}"));
            }
            i = skip_space(bytes, i + 1);
            let Some(&quote @ (b'"' | b'\'')) = bytes.get(i) else {
                return error(format!("unquoted attribute {key}"));
            };
            i += 1;
            let from = i;
            let plain;
            (i, plain) = scan_value(bytes, i, quote);
            if i >= bytes.len() {
                return error(format!("unterminated attribute {key}"));
            }
            if attrs.count() + usize::from(raw_d.is_some()) >= 256 {
                return error("too many attributes");
            }
            if known == Some(Name::D) && self.entity_depth == 0 && plain {
                raw_d = Some((from, i));
            } else {
                let value = if plain {
                    source.text(from, i)
                } else {
                    let normal = normalize_space(&bytes[from..i]);
                    let folded = i - from - normal.len();
                    attrs.folded_bytes += if known == Some(Name::Style) {
                        2 * folded
                    } else {
                        folded
                    };
                    let mut out = String::new();
                    self.decoded(&normal, 0, &mut out)?;
                    Text::from(out)
                };
                match known {
                    Some(name) => {
                        attrs.set(name, value);
                        self.has_id |= name == Name::Id;
                    }
                    None => {
                        attrs.others.insert(key, value);
                    }
                }
            }
            i += 1;
        }
        self.count += 1;
        if self.count > self.max_elements {
            return error(format!("more than {} elements", self.max_elements));
        }
        let parent = self.stack.last().map(|open| open.element);
        let mut namespaces = self.stack[self.stack.len() - 1].namespaces.clone();
        if Namespaces::declares(&attrs) {
            Rc::make_mut(&mut namespaces).declare(&attrs, self.stack.len() == 1);
        }
        namespaces.link(&mut attrs);
        attrs.settle(&mut self.spare);
        let name = namespaces.local(tag);
        self.has_style |= name == "style";
        let index = self.elements.len();
        let mut element = Element::new(name, attrs);
        element.raw_d = raw_d;
        element.parent = parent;
        self.elements.push(element);
        if let Some(parent) = parent {
            self.elements[parent].children.push(index);
        }
        if !closed {
            self.stack.push(Open {
                element: index,
                namespaces,
            });
            if self.stack.len() > self.max_depth {
                return error(format!("elements nested deeper than {}", self.max_depth));
            }
        }
        Ok(i)
    }

    fn read_entities(&mut self, bytes: &[u8], mut at: usize) {
        while let Some(mark) = find(bytes, at, b"<!") {
            at = mark;
            if bytes[at..].starts_with(b"--") {
                let Some(end) = find(bytes, at, b"-->") else {
                    return;
                };
                at = end;
                continue;
            }
            if !bytes[at..].starts_with(b"ENTITY") {
                continue;
            }
            at = skip_space(bytes, at + 6);
            let start = at;
            while at < bytes.len() && !is_space(bytes[at]) && at - start < LONGEST_ENTITY {
                at += 1;
            }
            let name = String::from_utf8_lossy(&bytes[start..at]).into_owned();
            at = skip_space(bytes, at);
            let Some(&quote @ (b'"' | b'\'')) = bytes.get(at) else {
                continue;
            };
            let Some(length) = bytes[at + 1..].iter().position(|&b| b == quote) else {
                continue;
            };
            let end = at + 1 + length;
            if !["lt", "gt", "amp", "quot", "apos"].contains(&name.as_str()) {
                self.entities
                    .entry(name)
                    .or_insert_with(|| bytes[at + 1..end].into());
            }
            at = end + 1;
        }
    }
}

pub(crate) fn parse(
    source: &str,
    max_elements: usize,
    max_depth: usize,
    max_bytes: usize,
) -> Result<Document<'_>, Error> {
    let namespaces = Namespaces {
        home: None,
        foreign: None,
        svg: Prefixes::new("svg"),
        xlink: Prefixes::new("xlink"),
    };
    let mut reader = Reader {
        elements: {
            let mut elements = Vec::with_capacity(source.len() / 128 + 4);
            elements.push(Element::new(
                Text::Borrowed("#document"),
                Attributes::default(),
            ));
            elements
        },
        stack: {
            let mut stack = Vec::with_capacity(8);
            stack.push(Open {
                element: 0,
                namespaces: Rc::new(namespaces),
            });
            stack
        },
        count: 0,
        max_elements,
        max_depth,
        max_bytes,
        has_id: false,
        has_style: false,
        entities: HashMap::new(),
        expanded_bytes: 0,
        entity_depth: 0,
        spare: Vec::new(),
    };
    reader.read(Source::Document(source))?;
    if reader.stack.len() != 1 {
        let name = reader
            .stack
            .last()
            .map_or("", |open| reader.elements[open.element].name.as_ref());
        return error(format!("unclosed <{name}>"));
    }
    let Some(&root) = reader.elements[0].children.first() else {
        return error("no root element");
    };
    reader.elements[root].parent = None;
    Ok(Document {
        elements: reader.elements,
        root,
        has_id: reader.has_id,
        has_style: reader.has_style,
        expanded_bytes: reader.expanded_bytes,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn attribute_selectors_match_across_xml_line_endings() {
        let fill = |gap: &str| {
            let svg = format!(
                "<svg viewBox='0 0 10 10'><style>[class='status active']{{fill:red}}</style>\
                 <rect class='status{gap}active' width='8' height='8'/></svg>"
            );
            let vector = crate::compile(&svg, &crate::Limits::APP).unwrap().vector;
            vector.nodes.iter().find(|n| !n.group).unwrap().fill
        };
        for gap in ["\n", "\r", "\t", "\r\n"] {
            assert_eq!(fill(gap), crate::vector::Paint::Color(0xff00_00ff));
        }
        for gap in ["  ", "\r\n\n", "&#13;&#10;"] {
            assert_eq!(fill(gap), crate::vector::Paint::Color(0x0000_00ff));
        }
    }

    #[test]
    fn the_language_of_an_element_is_read_once() {
        let source = r#"<svg><g systemLanguage="fr, en"/></svg>"#;
        let document = super::parse(source, 16, 16, 1024).unwrap();
        let group = &document.elements[document.elements[document.root].children[0]];
        assert_eq!(group.english.get(), None);
        assert!(group.is_for_english());
        assert_eq!(group.english.get(), Some(true));
    }
}
