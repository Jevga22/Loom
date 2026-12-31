use super::{Contents, format::normalized, packed::FileEntry};
use icu_properties::{CodePointMapData, props::GraphemeClusterBreak};
use idna::uts46::{AsciiDenyList, DnsLength, Hyphens, Uts46};
use loom_strings::{canonical, characters};
use std::sync::Arc;

pub(super) const URI_LIST: &str = "text/uri-list";
const GNOME_FILES: &str = "x-special/gnome-copied-files";
const MOZILLA: &str = "text/x-moz-url";

impl FileEntry {
    pub(super) fn url_string(&self) -> String {
        file_path_url(&self.path, self.is_directory)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Links {
    pub(super) files: Vec<FileEntry>,
    pub(super) web: Vec<String>,
}

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-._~".contains(&byte)
}

fn is_plain(byte: u8) -> bool {
    is_unreserved(byte) || b"!$&'()*+,;=".contains(&byte)
}

fn is_escape(bytes: &[u8], place: usize) -> bool {
    matches!(bytes.get(place..place + 3), Some([b'%', high, low]) if high.is_ascii_hexdigit() && low.is_ascii_hexdigit())
}

fn escape(out: &mut String, byte: u8) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    out.push('%');
    out.push(char::from(HEX[usize::from(byte >> 4)]));
    out.push(char::from(HEX[usize::from(byte & 15)]));
}

fn append_encoded(out: &mut String, part: &str, also: &[u8]) {
    let bytes = part.as_bytes();
    for (place, &byte) in bytes.iter().enumerate() {
        if is_plain(byte) || also.contains(&byte) || is_escape(bytes, place) {
            out.push(char::from(byte));
        } else {
            escape(out, byte);
        }
    }
}

fn decodes_to_utf8(host: &str) -> bool {
    if !host.contains('%') {
        return true;
    }
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let mut bytes = host.bytes();
    let mut decoded = Vec::with_capacity(host.len());
    while let Some(byte) = bytes.next() {
        decoded.push(match byte {
            b'%' => match (bytes.next().and_then(digit), bytes.next().and_then(digit)) {
                (Some(high), Some(low)) => (high << 4 | low) as u8,
                _ => return false,
            },
            byte => byte,
        });
    }
    std::str::from_utf8(&decoded).is_ok()
}

fn append_host(out: &mut String, host: &str) -> Option<bool> {
    if !host.is_ascii() {
        if !host.bytes().all(|byte| !byte.is_ascii() || is_plain(byte)) {
            return None;
        }
        let ascii = Uts46::new()
            .to_ascii(host.as_bytes(), AsciiDenyList::EMPTY, Hyphens::Allow, DnsLength::VerifyAllowRootDot)
            .ok()?;
        if ascii.is_empty() {
            return None;
        }
        out.push_str(&ascii);
        return Some(true);
    }
    let bytes = host.as_bytes();
    let is_valid = (0..bytes.len()).all(|place| {
        is_plain(bytes[place])
            || is_escape(bytes, place)
            || (place > 0 && is_escape(bytes, place - 1))
            || (place > 1 && is_escape(bytes, place - 2))
    });
    out.push_str(host);
    is_valid.then(|| !host.is_empty() && decodes_to_utf8(host))
}

pub(super) fn web_url(text: &str) -> Option<String> {
    let (scheme, rest) = text.split_once(':')?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let rest = rest.strip_prefix("//")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, rest) = rest.split_at(end);
    let mut out = format!("{scheme}://");
    let (userinfo, server) = match authority.rsplit_once('@') {
        Some((userinfo, server)) => (Some(userinfo), server),
        None => (None, authority),
    };
    if let Some(userinfo) = userinfo {
        match userinfo.split_once(':') {
            Some((user, password)) => {
                append_encoded(&mut out, user, b"");
                out.push(':');
                append_encoded(&mut out, password, b":");
            }
            None => append_encoded(&mut out, userinfo, b""),
        }
        out.push('@');
    }
    let port = if let Some(open) = server.strip_prefix('[') {
        let (address, after) = open.split_once(']')?;
        let (address, zone) = address.split_once('%').map_or((address, None), |(address, zone)| (address, Some(zone)));
        if (address.is_empty() && zone.is_none()) || !address.bytes().all(|byte| is_plain(byte) || byte == b':') {
            return None;
        }
        out.push('[');
        out.push_str(address);
        if let Some(zone) = zone {
            let written = format!("%{zone}");
            let bytes = written.as_bytes();
            let is_written = (0..bytes.len()).all(|place| {
                is_unreserved(bytes[place])
                    || is_escape(bytes, place)
                    || (place > 0 && is_escape(bytes, place - 1))
                    || (place > 1 && is_escape(bytes, place - 2))
            });
            if is_written && zone.starts_with("25") {
                if !decodes_to_utf8(zone) {
                    return None;
                }
                out.push_str(&written);
            } else {
                out.push_str("%25");
                for byte in zone.bytes() {
                    if is_unreserved(byte) {
                        out.push(char::from(byte));
                    } else {
                        escape(&mut out, byte);
                    }
                }
            }
        }
        out.push(']');
        match after.strip_prefix(':') {
            Some(port) => Some(port),
            None if after.is_empty() => None,
            None => return None,
        }
    } else {
        let (host, port) = server.split_once(':').map_or((server, None), |(host, port)| (host, Some(port)));
        if !append_host(&mut out, host)? {
            return None;
        }
        port
    };
    if let Some(port) = port {
        if !port.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        out.push(':');
        out.push_str(port);
    }
    let (rest, fragment) = rest.split_once('#').map_or((rest, None), |(rest, fragment)| (rest, Some(fragment)));
    let (path, query) = rest.split_once('?').map_or((rest, None), |(path, query)| (path, Some(query)));
    append_encoded(&mut out, path, b":@/");
    if let Some(query) = query {
        out.push('?');
        append_encoded(&mut out, query, b":@/?");
    }
    if let Some(fragment) = fragment {
        out.push('#');
        append_encoded(&mut out, fragment, b":@/?");
    }
    Some(out)
}

pub(super) fn valid_url_string(text: &str) -> Option<String> {
    if let Some(url) = web_url(text) {
        return Some(url);
    }
    if text.is_empty() || text.bytes().any(|byte| byte <= 0x20 || byte == 0x7f) {
        return None;
    }
    Some(text.to_owned())
}

pub(super) fn file_path_url(path: &str, is_directory: bool) -> String {
    let path = match path.trim_end_matches('/') {
        "" if !is_directory => "/",
        trimmed if !is_directory => trimmed,
        _ => path,
    };
    let mut url = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@/".contains(&byte) {
            url.push(char::from(byte));
        } else {
            escape(&mut url, byte);
        }
    }
    if is_directory && !url.ends_with('/') {
        url.push('/');
    }
    url
}

fn percent_decode_path(text: &str) -> Option<String> {
    if !text.contains('%') {
        return Some(text.to_owned());
    }
    let mut bytes = text.bytes();
    let mut decoded = Vec::with_capacity(text.len());
    let digit = |byte: u8| char::from(byte).to_digit(16);
    while let Some(byte) = bytes.next() {
        decoded.push(match byte {
            b'%' => (digit(bytes.next()?)? << 4 | digit(bytes.next()?)?) as u8,
            byte => byte,
        });
    }
    let mut out = String::with_capacity(decoded.len());
    for chunk in decoded.utf8_chunks() {
        out.push_str(chunk.valid());
        match chunk.invalid() {
            [] => {}
            [0xa9] => out.push('\u{fffd}'),
            _ => return None,
        }
    }
    Some(out)
}

fn extends_the_last(character: char) -> bool {
    CodePointMapData::<GraphemeClusterBreak>::new().get(character) == GraphemeClusterBreak::Extend
}

fn has(text: &str, part: &str) -> bool {
    let mut matches = text.match_indices(part);
    matches.any(|(place, _)| !text[place + part.len()..].starts_with(extends_the_last))
}

fn after<'a>(text: &'a str, prefix: &str, count: usize) -> Option<&'a str> {
    if text.is_ascii() {
        let (head, rest) = text.split_at_checked(count)?;
        return head.eq_ignore_ascii_case(prefix).then_some(rest);
    }
    let mut end = 0;
    for _ in 0..count {
        end += characters(&text[end..]).next()?.len();
    }
    (canonical(&text[..end].to_lowercase()) == prefix).then(|| &text[end..])
}

pub(super) fn file_entry(uri: &str, is_directory: bool) -> Option<FileEntry> {
    after(uri, "file:/", 6)?;
    let lower = uri.to_lowercase();
    if has(&lower, "%2f") || has(uri, "?") || has(uri, "#") {
        return None;
    }
    let location = after(uri, "file:", 5)?;
    let rest = after(location, "//", 2).unwrap_or(location);
    let mut slash = 0;
    let slash = characters(rest).find_map(|cluster| {
        let place = slash;
        slash += cluster.len();
        (cluster == "/").then_some(place)
    })?;
    if !matches!(canonical(&rest[..slash].to_lowercase()).as_ref(), "" | "localhost") {
        return None;
    }
    let path = percent_decode_path(&rest[slash..])?;
    if has(&path, "\0") {
        return None;
    }
    Some(FileEntry { path, is_directory })
}

fn mozilla_text(data: &[u8]) -> Option<String> {
    let (pairs, rest) = data.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let units = pairs.iter().map(|&pair| u16::from_le_bytes(pair));
    char::decode_utf16(units).collect::<Result<_, _>>().ok()
}

fn is_blank(letter: char) -> bool {
    matches!(
        letter,
        '\0' | '\t' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200b}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

pub(super) fn parse_links(data: &[u8], format: &str) -> Links {
    let mut found = Links::default();
    if normalized(format) == MOZILLA {
        if let Some(text) = mozilla_text(data) {
            let text = text.trim_start_matches('\u{feff}');
            let list = text.split_once('\0').map_or(text, |(list, _)| list);
            for uri in list.lines().step_by(2) {
                if let Some(url) = web_url(uri) {
                    found.web.push(url);
                }
            }
        }
        return found;
    }
    for line in data.split(|&byte| byte == b'\n' || byte == b'\r').filter(|line| !line.is_empty()) {
        let line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
        let Ok(line) = std::str::from_utf8(line) else { continue };
        let uri = line.trim_matches(is_blank);
        let is_directory = uri.ends_with('/') && (uri.is_ascii() || characters(uri).last() == Some("/"));
        if let Some(entry) = file_entry(uri, is_directory) {
            found.files.push(entry);
        } else if let Some(url) = web_url(uri) {
            found.web.push(url);
        }
    }
    found
}

pub(super) fn link_contents(links: &Links) -> Contents {
    let file_uris: Vec<String> = links.files.iter().map(FileEntry::url_string).collect();
    if file_uris.is_empty() && links.web.is_empty() {
        return Vec::new();
    }
    let mut list = String::new();
    for uri in file_uris.iter().chain(&links.web) {
        list.push_str(uri);
        list.push_str("\r\n");
    }
    let mut result: Contents = vec![(URI_LIST.into(), Arc::from(list.into_bytes()))];
    if !file_uris.is_empty() {
        let mut gnome = String::from("copy");
        for uri in &file_uris {
            gnome.push('\n');
            gnome.push_str(uri);
        }
        result.push((GNOME_FILES.into(), Arc::from(gnome.into_bytes())));
    }
    if let Some(url) = links.web.first() {
        let mut line = Vec::with_capacity((url.len() + 1) * 2);
        for unit in url.encode_utf16() {
            line.extend_from_slice(&unit.to_le_bytes());
        }
        line.extend_from_slice(b"\n\0");
        result.push((MOZILLA.into(), Arc::from(line)));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    fn file_url(uri: &str, is_directory: bool) -> Option<String> {
        file_entry(uri, is_directory).map(|entry| entry.url_string())
    }

    fn file_urls(links: &Links) -> Vec<String> {
        links.files.iter().map(FileEntry::url_string).collect()
    }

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

    fn answers(bytes: &[u8]) -> Option<String> {
        let (mut rest, mut out) = (bytes, String::new());
        let mut part = || -> Option<&[u8]> {
            let (length, tail) = rest.split_at_checked(4)?;
            let (part, tail) = tail.split_at_checked(u32::from_le_bytes(length.try_into().ok()?) as usize)?;
            rest = tail;
            Some(part)
        };
        while let Some(format) = part() {
            let found = parse_links(part()?, std::str::from_utf8(format).ok()?);
            out.push_str("files ");
            found.files.iter().for_each(|file| write_hex(&mut out, file.url_string().as_bytes()));
            out.push_str("web ");
            found.web.iter().for_each(|url| write_hex(&mut out, url.as_bytes()));
            out.push_str("contents ");
            for (format, bytes) in link_contents(&found) {
                write_hex(&mut out, format.as_bytes());
                write_hex(&mut out, &bytes);
            }
            out.push('\n');
        }
        Some(out)
    }

    fn check_web_host(uri: &str, url: Option<&str>) {
        assert_eq!(web_url(uri).as_deref(), url, "{uri}");
        assert_eq!(parse_links(format!("{uri}\r\n").as_bytes(), "text/uri-list").web, Vec::from_iter(url), "{uri}");
        let browser: Vec<_> = format!("{uri}\nTitle\n").encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(parse_links(&browser, "text/x-moz-url").web, Vec::from_iter(url), "{uri}");
    }

    #[test]
    fn directory_separator_is_kept_for_plain_and_unicode_paths() {
        let input = "file:///tmp/photos/\r\nfile:///tmp/one\nfile:///tmp/é/\r\n";
        assert_eq!(
            file_urls(&parse_links(input.as_bytes(), "text/uri-list")),
            ["file:///tmp/photos/", "file:///tmp/one", "file:///tmp/%C3%A9/"]
        );
    }

    #[test]
    fn answers_of_swift() {
        let recorded = include_str!("links_recorded.txt");
        assert!(recorded.lines().count() > 90);
        for line in recorded.lines() {
            let (input, answer) = line.split_once(' ').expect("an input and an answer");
            assert_eq!(answers(&hex_bytes(input)).expect("framed"), format!("{answer}\n"), "{input}");
        }
    }

    #[test]
    fn a_quoted_browser_offer_reads_only_the_utf16_url() {
        let bytes: Vec<_> = "https://example.org/a\nTitle\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        for kind in [" \"Text/X-Moz-URL\"\t", "text/\u{b}x-moz-url", "text/\u{a0}x-moz-url"] {
            assert_eq!(parse_links(&bytes, kind).web, ["https://example.org/a"]);
        }
        assert!(parse_links(&bytes, "text/x-moz-url-data").web.is_empty());
    }

    #[test]
    fn copied_files_do_not_change_directory_or_web_link_handling() {
        let data = b"copy\nfile:///tmp/a%20b\nfile:///tmp/dir/\nfile:///tmp/b%2Fc\nhttps://example.org/a";
        let found = parse_links(data, "x-special/gnome-copied-files");
        assert_eq!(file_urls(&found), ["file:///tmp/a%20b", "file:///tmp/dir/"]);
        assert_eq!(found.web, ["https://example.org/a"]);
    }

    #[test]
    fn web_and_local_paths_escape_unicode_bytes_in_uppercase() {
        let web = web_url("https://example.org/Я а%2f?x=é#ß").unwrap();
        assert_eq!(web, "https://example.org/%D0%AF%20%D0%B0%2f?x=%C3%A9#%C3%9F");
        assert_eq!(file_url("file:///tmp/Я%20а", false).unwrap(), "file:///tmp/%D0%AF%20%D0%B0");
    }

    #[test]
    fn long_lines_and_lists() {
        let marks = "\u{301}".repeat(1_000_000);
        for start in ["file:///", "http://h.io/", "http://", "http://\u{e9}", "file:///a%2f"] {
            let line = format!("{start}{marks}");
            parse_links(line.as_bytes(), "text/uri-list");
        }
        let list = "file:///a\n".repeat(200_000);
        let found = parse_links(list.as_bytes(), "text/uri-list");
        assert_eq!(found.files.len(), 200_000);
        assert_eq!(link_contents(&found).len(), 2);
    }

    #[test]
    fn browser_titles_stay_out_of_the_list_but_must_be_valid_utf16() {
        let source = "\u{feff}\u{feff}https://a.org/1\r\nНазвание 😀\nhttps://b.org/2\n\nhttps://c.org/3\0ignored";
        let data: Vec<_> = source.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let read = |bytes| parse_links(bytes, "text/x-moz-url").web;
        assert_eq!(read(&data), ["https://a.org/1", "https://b.org/2", "https://c.org/3"]);
        let mut bytes: Vec<_> = "https://a.org/1\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        bytes.extend_from_slice(&0xd800u16.to_le_bytes());
        assert!(read(&bytes).is_empty());
    }

    #[test]
    fn gnome_copy_contains_only_files_with_no_trailing_newline() {
        for paths in [vec!["/a"], vec!["/b", "/a b", "/я"]] {
            let files: Vec<FileEntry> =
                paths.iter().map(|&path| FileEntry { path: path.to_owned(), is_directory: false }).collect();
            let uris: Vec<String> = files.iter().map(FileEntry::url_string).collect();
            let selection = Links { files, web: vec!["https://example.org".into()] };
            let formats = link_contents(&selection);
            assert_eq!(formats[1].0, "x-special/gnome-copied-files");
            assert_eq!(formats[1].1.as_ref(), format!("copy\n{}", uris.join("\n")).as_bytes());
            assert!(formats[0].1.ends_with(b"https://example.org\r\n"));
        }
    }

    #[test]
    fn plain_and_escaped_paths_in_one_selection() {
        let list = "file:///tmp/one.txt\nfile:///tmp/a%20b\nfile:///tmp/50%25\nfile:///tmp/bad%";
        let paths = file_urls(&parse_links(list.as_bytes(), "text/uri-list"));
        assert_eq!(paths, ["file:///tmp/one.txt", "file:///tmp/a%20b", "file:///tmp/50%25"]);
    }

    #[test]
    fn file_scheme_accepts_mixed_case_and_only_local_authorities() {
        for scheme in ["file", "FILE", "FiLe"] {
            for (tail, expected) in [
                ("/tmp/a", Some("file:///tmp/a")),
                ("//LOCALHOST/tmp/a%20b", Some("file:///tmp/a%20b")),
                ("///tmp/%D1%8F", Some("file:///tmp/%D1%8F")),
                ("//elsewhere/tmp/a", None),
                ("relative", None),
                ("/\u{301}name", None),
            ] {
                assert_eq!(file_url(&format!("{scheme}:{tail}"), false).as_deref(), expected);
            }
        }
    }

    #[test]
    fn a_file_path_of_only_slashes_is_the_root() {
        for (uri, directory) in [
            ("file:/", "file:///"),
            ("file:////", "file:////"),
            ("file://///", "file://///"),
            ("file:////////", "file:////////"),
            ("FILE://LocalHost//", "file:////"),
        ] {
            assert_eq!(file_url(uri, false).as_deref(), Some("file:///"), "{uri}");
            assert_eq!(file_url(uri, true).as_deref(), Some(directory), "{uri}");
        }
    }

    #[test]
    fn dot_folders_and_leading_slashes_stay_as_written() {
        for (uri, file, directory) in [
            ("file:///tmp/.", "file:///tmp/.", "file:///tmp/./"),
            ("file:///tmp/..", "file:///tmp/..", "file:///tmp/../"),
            ("file:///tmp/../", "file:///tmp/..", "file:///tmp/../"),
            ("file:////tmp/a", "file:////tmp/a", "file:////tmp/a/"),
            ("file://localhost//tmp/a//", "file:////tmp/a", "file:////tmp/a//"),
        ] {
            assert_eq!(file_url(uri, false).as_deref(), Some(file), "{uri}");
            assert_eq!(file_url(uri, true).as_deref(), Some(directory), "{uri}");
        }
        let list = "file:///tmp/.\nfile:///tmp/..\r\nfile:////tmp/a\nfile:////\n";
        let files = file_urls(&parse_links(list.as_bytes(), "text/uri-list"));
        assert_eq!(files, ["file:///tmp/.", "file:///tmp/..", "file:////tmp/a", "file:////"]);
    }

    #[test]
    fn browser_gets_just_the_first_link_with_a_line_ending() {
        let first = "https://example.org/🌷";
        let links = Links { files: vec![], web: vec![first.into(), "https://example.org/two".into()] };
        let expected: Vec<_> = format!("{first}\n").encode_utf16().flat_map(u16::to_le_bytes).collect();
        let data = link_contents(&links);
        assert_eq!(data[1].0, "text/x-moz-url");
        assert_eq!(data[1].1.as_ref(), expected.as_slice());
        assert!(data[0].1.ends_with(b"/two\r\n"));
    }

    #[test]
    fn every_escape_after_an_address_in_brackets_is_escaped_again() {
        for (uri, url) in [
            ("http://[::1%C2%A0]/p", "http://[::1%25C2%25A0]/p"),
            ("https://[::1%E3%80%80]:80/p?q#f", "https://[::1%25E3%2580%2580]:80/p?q#f"),
            ("http://[fe80::1%e2%80%83en0]/", "http://[fe80::1%25e2%2580%2583en0]/"),
            ("http://[::1%20%20]/p", "http://[::1%2520%2520]/p"),
            ("http://[::1%09%25]/p", "http://[::1%2509%2525]/p"),
        ] {
            assert_eq!(web_url(uri).as_deref(), Some(url), "{uri}");
            assert_eq!(parse_links(format!("{uri}\r\n").as_bytes(), "text/uri-list").web, [url], "{uri}");
        }
    }

    #[test]
    fn other_spaces_in_a_web_host_are_read_as_by_swift() {
        for (uri, url) in [
            ("http://[::1%20]/p", Some("http://[::1%2520]/p")),
            ("http://[::1%25%C2%A0]/p", Some("http://[::1%25%C2%A0]/p")),
            ("http://[::1%25e\u{a0}n]/p", Some("http://[::1%2525e%C2%A0n]/p")),
            ("http://[::1\u{a0}]/p", None),
            ("http://a%C2%A0b.com/p", Some("http://a%C2%A0b.com/p")),
            ("http://a\u{a0}b.com/p", Some("http://a b.com/p")),
            ("http://a\u{1680}b.com/p", None),
            ("http://a b.com/p", None),
        ] {
            assert_eq!(web_url(uri).as_deref(), url, "{uri}");
            assert_eq!(parse_links(uri.as_bytes(), "text/uri-list").web, Vec::from_iter(url), "{uri}");
        }
    }

    #[test]
    fn a_web_host_written_in_utf8_is_kept() {
        for escapes in ["%EF%BF%BD", "%ef%bf%bd%C3%A9", "%C2%A0", "%ED%9F%BF", "%F4%8F%BF%BF", "%00", "%41"] {
            for uri in [
                format!("http://a{escapes}b.com/p"),
                format!("https://u:p@{escapes}:80/p?q#f"),
                format!("http://[::1%25{escapes}]/p"),
                format!("https://u:p@[fe80::1%25e{escapes}n]:80/p?q#f"),
            ] {
                check_web_host(&uri, Some(&uri));
            }
        }
    }

    #[test]
    fn a_web_host_not_written_in_utf8_is_refused() {
        for escapes in ["%A0", "%a9", "%EF%BF%BD%A9", "%C3a%A9", "%EF%BF", "%C0%80", "%ED%A0%80", "%F4%90%80%80", "%FF"] {
            check_web_host(&format!("http://a{escapes}b.com/p"), None);
            check_web_host(&format!("https://u:p@{escapes}:80/p?q#f"), None);
            check_web_host(&format!("http://[::1%25{escapes}]/p"), None);
            check_web_host(&format!("https://u:p@[fe80::1%25e{escapes}n]:80/p?q#f"), None);
        }
    }

    #[test]
    fn only_the_written_host_has_to_be_utf8() {
        for (uri, url) in [
            ("http://[::1%A0]/p", Some("http://[::1%25A0]/p")),
            ("http://[::1%25%A0!]/p", Some("http://[::1%2525%25A0%21]/p")),
            ("http://u%A0@h.io/%A0?%A0#%A0", Some("http://u%A0@h.io/%A0?%A0#%A0")),
            ("http://a\u{fffd}b.com/p", None),
        ] {
            check_web_host(uri, url);
        }
    }

    #[test]
    fn web_queries_and_file_restrictions_are_independent() {
        let data = b"https://example.org/a%2Fb?open=1#c\nfile:///tmp/a?b\nfile:///tmp/a%2Fb\nFiLe:///tmp/a";
        let found = parse_links(data, "text/uri-list");
        assert_eq!(file_urls(&found), ["file:///tmp/a"]);
        assert_eq!(found.web, ["https://example.org/a%2Fb?open=1#c"]);
    }
}
