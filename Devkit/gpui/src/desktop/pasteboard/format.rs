use super::Contents;
use loom_strings::{canonical, character_length, characters};
use std::sync::Arc;

pub(super) const FILE_NAMES: &str = "NSFilenamesPboardType";
pub(super) const STRING: &str = "public.utf8-plain-text";
pub(super) const HTML: &str = "public.html";
pub(super) const PNG: &str = "public.png";
pub(super) const FILE_URL: &str = "public.file-url";
pub(super) const URL: &str = "public.url";
pub(super) const CONCEALED: &str = "org.nspasteboard.ConcealedType";

pub(super) const LINK_FORMATS: [&str; 4] = [
    "text/uri-list",
    "text/uri-list;charset=utf-8",
    "x-special/gnome-copied-files",
    "text/x-moz-url",
];

pub(super) const IMAGES: [&str; 12] = [
    PNG,
    "public.tiff",
    "com.adobe.pdf",
    "public.jpeg",
    "public.heic",
    "public.heif",
    "public.svg-image",
    "org.webmproject.webp",
    "com.compuserve.gif",
    "com.microsoft.bmp",
    "com.microsoft.ico",
    "com.adobe.photoshop-image",
];

const PRIVATE_PREFIX: &str = "application/x-telegram-pasteboard.";

struct Entry {
    kind: &'static str,
    written: &'static [&'static str],
    also_read: &'static [&'static str],
}

const fn entry(kind: &'static str, written: &'static [&'static str], also_read: &'static [&'static str]) -> Entry {
    Entry { kind, written, also_read }
}

const PLAIN_ALSO: [&str; 5] = [
    "text/plain;charset=utf-16",
    "text/plain;charset=utf-16le",
    "text/plain;charset=utf-16be",
    "text/plain;charset=iso-8859-1",
    "STRING",
];

const HTML_ALSO: [&str; 5] = [
    "text/html;charset=utf-8",
    "text/html;charset=utf-16",
    "text/html;charset=utf-16le",
    "text/html;charset=utf-16be",
    "text/html;charset=iso-8859-1",
];

const ENTRIES: [Entry; 16] = [
    entry(STRING, &["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"], &PLAIN_ALSO),
    entry(HTML, &["text/html"], &HTML_ALSO),
    entry("public.rtf", &["text/rtf", "application/rtf"], &[]),
    entry(PNG, &["image/png"], &[]),
    entry("public.tiff", &["image/tiff"], &[]),
    entry("com.adobe.pdf", &["application/pdf"], &[]),
    entry(CONCEALED, &["x-kde-passwordManagerHint"], &[]),
    entry("public.jpeg", &["image/jpeg"], &["image/jpg"]),
    entry("public.heic", &["image/heic"], &[]),
    entry("public.heif", &["image/heif"], &[]),
    entry("public.svg-image", &["image/svg+xml"], &["image/svg+xml;charset=utf-8"]),
    entry("org.webmproject.webp", &["image/webp"], &[]),
    entry("com.compuserve.gif", &["image/gif"], &[]),
    entry("com.microsoft.bmp", &["image/bmp"], &["image/x-bmp"]),
    entry("com.microsoft.ico", &["image/x-icon", "image/vnd.microsoft.icon"], &[]),
    entry("com.adobe.photoshop-image", &["image/vnd.adobe.photoshop"], &[]),
];

fn has_prefix(text: &str, prefix: &str) -> bool {
    text.starts_with(prefix) && character_length(&text[prefix.len() - 1..]) == 1
}

fn has_suffix(text: &str, suffix: &str) -> bool {
    text.strip_suffix(suffix).is_some_and(|rest| {
        let ends = characters(text).scan(0, |end, cluster| {
            *end += cluster.len();
            Some(*end)
        });
        ends.take_while(|&end| end <= rest.len()).last().unwrap_or(0) == rest.len()
    })
}

fn split_semicolon(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut end = 0;
    for cluster in characters(text) {
        let next = end + cluster.len();
        if cluster == ";" {
            if start < end {
                parts.push(&text[start..end]);
            }
            start = next;
        }
        end = next;
    }
    if start < end {
        parts.push(&text[start..end]);
    }
    parts
}

pub(super) fn normalized(format: &str) -> String {
    let key = if format.is_ascii() {
        let mut key = String::with_capacity(format.len());
        for byte in format.bytes() {
            if byte != b'"' && !char::from(byte).is_whitespace() {
                key.push(char::from(byte.to_ascii_lowercase()));
            }
        }
        key
    } else {
        let lower: String = format.chars().flat_map(char::to_lowercase).collect();
        let kept = |cluster: &&str| *cluster != "\"" && !cluster.chars().next().is_some_and(char::is_whitespace);
        let filtered: String = characters(&lower).filter(kept).collect();
        canonical(&filtered).into_owned()
    };
    if !has_prefix(&key, "text/") || !key.contains(';') {
        return key;
    }
    let parts = if key.is_ascii() {
        key.split(';').filter(|part| !part.is_empty()).collect()
    } else {
        split_semicolon(&key)
    };
    let Some(&base) = parts.first() else {
        return key;
    };
    if !matches!(base, "text/plain" | "text/html" | "text/uri-list") {
        return key;
    }
    let mut found: Option<&str> = None;
    let mut count = 0usize;
    for &part in &parts[1..] {
        if part == "charset" || has_prefix(part, "charset=") {
            if found.is_none() {
                found = Some(part);
            }
            count += 1;
        }
    }
    match found {
        None if base == "text/uri-list" => format!("{base};charset=utf-8"),
        None => base.into(),
        Some("charset=utf8") if count == 1 => format!("{base};charset=utf-8"),
        Some(value) if count == 1 && (parts.len() > 2 || value == "charset=utf-8") => format!("{base};{value}"),
        Some(_) => key,
    }
}

fn entry_of(kind: &str) -> Option<&'static Entry> {
    let kind = canonical(kind);
    ENTRIES.iter().find(|entry| entry.kind == kind)
}

fn decode_percent(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut escaped = Vec::with_capacity(text.len());
    let digit = |byte: u8| char::from(byte).to_digit(16);
    while let Some(byte) = bytes.next() {
        escaped.push(match byte {
            b'%' => (digit(bytes.next()?)? << 4 | digit(bytes.next()?)?) as u8,
            byte => byte,
        });
    }
    let mut out = String::with_capacity(escaped.len());
    for chunk in escaped.utf8_chunks() {
        out.push_str(chunk.valid());
        match chunk.invalid() {
            [] => {}
            [0xa9] => out.push('\u{fffd}'),
            _ => return None,
        }
    }
    Some(out)
}

pub(super) fn pasteboard_type(format: &str) -> Option<String> {
    if has_prefix(&canonical(format), PRIVATE_PREFIX) {
        if let Some(suffix) = format.strip_prefix(PRIVATE_PREFIX) {
            return decode_percent(suffix);
        }
        return decode_percent(&characters(format).skip(PRIVATE_PREFIX.len()).collect::<String>());
    }
    let key = normalized(format);
    let has = |entry: &&Entry| entry.written.iter().chain(entry.also_read).any(|name| name.eq_ignore_ascii_case(&key));
    ENTRIES.iter().find(has).map(|entry| entry.kind.into())
}

fn private_format(kind: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut name = String::from(PRIVATE_PREFIX);
    for byte in kind.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._".contains(&byte) {
            name.push(char::from(byte));
        } else {
            name.push('%');
            name.push(char::from(HEX[usize::from(byte >> 4)]));
            name.push(char::from(HEX[usize::from(byte & 15)]));
        }
    }
    name
}

pub(super) fn offered<'a>(formats: &'a [String], kind: &str) -> Vec<&'a str> {
    let keys: Vec<String> = formats.iter().map(|format| normalized(format)).collect();
    let find = |wanted: &str| keys.iter().position(|key| key.eq_ignore_ascii_case(wanted)).map(|place| formats[place].as_str());
    match entry_of(kind) {
        Some(entry) => entry.written.iter().chain(entry.also_read).filter_map(|name| find(name)).collect(),
        None => find(&normalized(&private_format(kind))).into_iter().collect(),
    }
}

pub(super) fn link_formats<'a>(formats: &'a [String]) -> Vec<&'a str> {
    let keys: Vec<String> = formats.iter().map(|format| normalized(format)).collect();
    let find = |wanted: &&str| keys.iter().position(|key| key == wanted).map(|place| formats[place].as_str());
    LINK_FORMATS.iter().filter_map(find).collect()
}

pub(super) fn contents(data: Option<&[u8]>, kind: &str) -> Contents {
    let Some(data) = (if canonical(kind) == CONCEALED { Some(&b"secret"[..]) } else { data }) else {
        return Vec::new();
    };
    let shared: Arc<[u8]> = Arc::from(data);
    match entry_of(kind) {
        Some(entry) => entry.written.iter().map(|&name| (name.into(), Arc::clone(&shared))).collect(),
        None => vec![(private_format(kind), shared)],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Charset {
    Utf16,
    Utf16Le,
    Utf16Be,
    Latin1,
}

pub(super) fn charset(format: &str, data: &[u8]) -> Option<Charset> {
    let key = normalized(format);
    if key == "string" {
        return Some(Charset::Latin1);
    }
    if has_prefix(&key, "text/plain;") || has_prefix(&key, "text/html;") {
        let named = [
            (";charset=utf-16", Charset::Utf16),
            (";charset=utf-16le", Charset::Utf16Le),
            (";charset=utf-16be", Charset::Utf16Be),
            (";charset=iso-8859-1", Charset::Latin1),
        ];
        if let Some(&(_, found)) = named.iter().find(|(end, _)| has_suffix(&key, end)) {
            return Some(found);
        }
    }
    (data.starts_with(&[0xff, 0xfe]) || data.starts_with(&[0xfe, 0xff])).then_some(Charset::Utf16)
}

fn decode_utf16(mut data: &[u8], kind: Charset) -> Option<String> {
    let mut is_big = kind == Charset::Utf16Be;
    if kind == Charset::Utf16 {
        is_big = !data.starts_with(&[0xff, 0xfe]);
        if !is_big || data.starts_with(&[0xfe, 0xff]) {
            data = &data[2..];
        }
    }
    let (units, _) = data.as_chunks::<2>();
    let low = usize::from(is_big);
    if units.iter().all(|pair| pair[1 - low] == 0 && pair[low].is_ascii()) {
        return String::from_utf8(units.iter().map(|pair| pair[low]).collect()).ok();
    }
    let unit = |&pair: &[u8; 2]| if is_big { u16::from_be_bytes(pair) } else { u16::from_le_bytes(pair) };
    char::decode_utf16(units.iter().map(unit)).collect::<Result<_, _>>().ok()
}

pub(super) fn text(data: &[u8], format: &str) -> Option<String> {
    match charset(format, data) {
        Some(Charset::Latin1) => {
            let end = data.iter().rposition(|&byte| byte != 0).map_or(0, |place| place + 1);
            let data = &data[..end];
            if data.is_ascii() {
                return String::from_utf8(data.to_vec()).ok();
            }
            Some(data.iter().map(|&byte| char::from(byte)).collect())
        }
        Some(kind) => {
            if !data.len().is_multiple_of(2) {
                return None;
            }
            let mut end = data.len();
            while end > 0 && data[end - 1] == 0 && data[end - 2] == 0 {
                end -= 2;
            }
            decode_utf16(&data[..end], kind)
        }
        None => {
            let end = data.iter().rposition(|&byte| byte != 0).map_or(0, |place| place + 1);
            let data = &data[..end];
            let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
            std::str::from_utf8(data).ok().map(str::to_owned)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    fn hex_bytes(hex: &str) -> Vec<u8> {
        let pair = |place| u8::from_str_radix(&hex[place..place + 2], 16).expect("hex");
        (0..hex.len()).step_by(2).map(pair).collect()
    }

    fn write_hex(out: &mut String, bytes: &[u8]) {
        for byte in bytes {
            let _ = write!(out, "{byte:02x}");
        }
        out.push(' ');
    }

    fn write_some(out: &mut String, value: Option<String>) {
        match value {
            Some(value) => write_hex(out, value.as_bytes()),
            None => out.push_str("nil "),
        }
    }

    fn charset_name(kind: Charset) -> &'static str {
        match kind {
            Charset::Utf16 => "Utf16",
            Charset::Utf16Le => "Utf16LittleEndian",
            Charset::Utf16Be => "Utf16BigEndian",
            Charset::Latin1 => "Latin1",
        }
    }

    fn answers(bytes: &[u8]) -> Option<String> {
        let (mut rest, mut out) = (bytes, String::new());
        let mut part = || -> Option<&[u8]> {
            let (length, tail) = rest.split_at_checked(4)?;
            let (part, tail) = tail.split_at_checked(u32::from_le_bytes(length.try_into().ok()?) as usize)?;
            rest = tail;
            Some(part)
        };
        while let Some(format) = part() {
            let format = std::str::from_utf8(format).ok()?;
            let kind = std::str::from_utf8(part()?).ok()?;
            let data = part()?;
            let formats: Vec<String> = std::str::from_utf8(part()?).ok()?.split('\0').map(str::to_owned).collect();
            write_some(&mut out, pasteboard_type(format));
            write_some(&mut out, charset(format, data).map(|kind| charset_name(kind).to_owned()));
            write_some(&mut out, text(data, format));
            out.push_str("offered ");
            offered(&formats, kind).iter().for_each(|format| write_hex(&mut out, format.as_bytes()));
            out.push_str("links ");
            link_formats(&formats).iter().for_each(|format| write_hex(&mut out, format.as_bytes()));
            out.push_str("contents ");
            for (format, bytes) in contents(Some(data), kind) {
                write_hex(&mut out, format.as_bytes());
                write_hex(&mut out, &bytes);
            }
            out.push('\n');
        }
        Some(out)
    }

    #[test]
    fn built_in_formats_need_only_ascii_case_folding() {
        for entry in ENTRIES {
            for name in entry.written.iter().chain(entry.also_read) {
                assert_eq!(normalized(name), name.to_ascii_lowercase());
                assert_eq!(pasteboard_type(name).as_deref(), Some(entry.kind));
            }
        }
        let formats: Vec<String> = ["STRING", "Text/Plain; mode=flowed; charset=\"UTF8\"", "text/plain"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        assert_eq!(offered(&formats, STRING), [formats[1].as_str(), formats[2].as_str(), formats[0].as_str()]);
    }

    #[test]
    fn x11_string_keeps_interior_zeros_and_latin1_bytes() {
        for data in [&b""[..], b"\0\0", b"foo\0bar\0", b"na\xefve\0\0", b"\xff"] {
            let expected: String = data.iter().copied().map(char::from).collect();
            assert_eq!(text(data, "STRING").as_deref(), Some(expected.trim_end_matches('\0')));
        }
    }

    #[test]
    fn answers_of_swift() {
        let recorded = include_str!("format_recorded.txt");
        assert!(recorded.lines().count() > 50);
        for line in recorded.lines() {
            let (input, answer) = line.split_once(' ').expect("an input and an answer");
            assert_eq!(answers(&hex_bytes(input)).expect("framed"), format!("{answer}\n"), "{input}");
        }
    }

    #[test]
    fn ascii_mime_offers_preserve_whitespace_and_quote_rules() {
        for gap in [" ", "\t", "\r\n", "\x0b", "\x0c", "\u{a0}"] {
            let format = format!("TeXt/PlAiN;{gap}CHARSET=\"Utf8\"");
            assert_eq!(pasteboard_type(&format).as_deref(), Some(STRING));
            assert_eq!(offered(std::slice::from_ref(&format), STRING), [format.as_str()]);
        }
    }

    #[test]
    fn long_names_and_texts() {
        let marks = "\u{301}".repeat(1_000_000);
        let formats = ["text/plain".repeat(200_000), format!("application/x-telegram-pasteboard.{marks}")];
        for format in &formats {
            pasteboard_type(format);
            charset(format, b"");
            offered(std::slice::from_ref(format), HTML);
        }
        assert_eq!(text(&vec![b'a'; 2_000_000], "text/plain").map(|text| text.len()), Some(2_000_000));
    }

    #[test]
    fn private_names_decode_the_original_suffix() {
        let read = |s: &str| pasteboard_type(&format!("application/x-telegram-pasteboard.{s}"));
        assert_eq!(read("text%20%D1%8F").as_deref(), Some("text я"));
        assert_eq!(read("e\u{301}").as_deref(), Some("e\u{301}"));
        assert_eq!(read("%2"), None);
        assert_eq!(read("\u{301}x"), None);
    }

    #[test]
    fn mime_parameters_keep_empty_fields_and_character_boundaries_out_of_the_charset() {
        let kind = "text/plain;;format=flowed; charset=\"UTF-16LE\";;";
        assert_eq!(charset(kind, &[]), Some(Charset::Utf16Le));
        assert_eq!(charset("text/html;charset=utf-16; charset=utf-16be", &[]), Some(Charset::Utf16Be));
        assert_eq!(charset("text/plain;\u{301}charset=utf-16", &[]), None);
    }

    #[test]
    fn private_clipboard_names_round_trip_without_changing_their_bytes() {
        for name in ["org.telegram/a=b%2F", "метка картинки 🖼", "a.b-_", "e\u{301}", "items:1+2"] {
            let expected = name
                .bytes()
                .map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => char::from(b).to_string(),
                    _ => format!("%{b:02X}"),
                })
                .collect::<String>();
            let formats = contents(Some(b"payload"), name);
            assert_eq!(formats.len(), 1);
            assert_eq!(formats[0].0, format!("application/x-telegram-pasteboard.{expected}"));
            assert_eq!(pasteboard_type(&formats[0].0).as_deref(), Some(name));
        }
    }

    #[test]
    fn ascii_in_either_byte_order_keeps_internal_zeros() {
        let little = b"A\0\0\0Z\0\0\0";
        let big = b"\0A\0\0\0Z\0\0";
        for (bytes, order) in [(little, "le"), (big, "be")] {
            assert_eq!(text(bytes, &format!("text/plain;charset=utf-16{order}")).as_deref(), Some("A\0Z"));
        }
        let format = "text/plain;charset=utf-16";
        assert_eq!(text(b"\xff\xfeA\0", format).as_deref(), Some("A"));
        assert_eq!(text(b"\xfe\xff\xd8\x3d\xde\x00", format).as_deref(), Some("😀"));
        assert_eq!(text(b"\xfe\xff\xd8\x3d", format), None);
    }
}
