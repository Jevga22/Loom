use crate::{check::Environment, files};
use std::{collections::HashMap, path::Path};

pub fn telegram(repo: &Path) -> HashMap<String, String> {
    let path = repo.join("Telegram-Mac/en.lproj/Localizable.strings");
    load(&path).unwrap_or_default()
}
pub fn load(path: &Path) -> Result<HashMap<String, String>, String> {
    decode(&files::bytes(path, 16 << 20, false)?)
        .ok_or_else(|| format!("{}: invalid strings", path.display()))
}

pub(crate) fn load_nearby(screen: &Path, env: &mut Environment) -> Result<(), String> {
    if env.trust != loom_compiler::Trust::App || !env.strings.is_empty() {
        return Ok(());
    }
    for folder in screen.ancestors().skip(1).take(4) {
        for name in ["Localizable.strings", "assets/Localizable.strings"] {
            let path = folder.join(name);
            if path.is_file() {
                env.strings = load(&path)?;
                return Ok(());
            }
        }
    }
    Ok(())
}

fn decode(bytes: &[u8]) -> Option<HashMap<String, String>> {
    let text;
    let source = if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let le = bytes[0] == 0xff;
        let (units, []) = bytes[2..].as_chunks::<2>() else {
            return None;
        };
        text = char::decode_utf16(units.iter().map(|&b| {
            if le {
                u16::from_le_bytes(b)
            } else {
                u16::from_be_bytes(b)
            }
        }))
        .collect::<Result<String, _>>()
        .ok()?;
        &text
    } else {
        std::str::from_utf8(bytes)
            .ok()?
            .trim_start_matches('\u{feff}')
    };
    let mut rest = source;
    let mut strings = HashMap::new();
    loop {
        skip_space(&mut rest);
        if rest.is_empty() {
            return Some(strings);
        }
        let key = word(&mut rest)?;
        skip_space(&mut rest);
        let value = if let Some(after) = rest.strip_prefix('=') {
            rest = after;
            skip_space(&mut rest);
            let value = word(&mut rest)?;
            skip_space(&mut rest);
            value
        } else {
            key.clone()
        };
        rest = rest.strip_prefix(';')?;
        strings.insert(key, value);
    }
}

fn skip_space(source: &mut &str) {
    loop {
        *source = source.trim_start();
        if source.starts_with("//") {
            *source = source.split_once(['\n', '\r']).map_or("", |(_, rest)| rest);
        } else if let Some(comment) = source.strip_prefix("/*") {
            *source = comment.split_once("*/").map_or("", |(_, rest)| rest);
        } else {
            return;
        }
    }
}

fn word(source: &mut &str) -> Option<String> {
    if let Some(quote @ ('"' | '\'')) = source.chars().next() {
        return quoted(source, quote);
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || "_$/:.-".contains(c);
    let end = source.find(|c| !plain(c)).unwrap_or(source.len());
    let (word, rest) = source.split_at(end);
    *source = rest;
    (!word.is_empty()).then(|| word.to_owned())
}

fn hex_unit(text: &mut &str) -> Option<u16> {
    let value = u16::from_str_radix(text.get(..4)?, 16).ok()?;
    *text = &text[4..];
    Some(value)
}

fn quoted(source: &mut &str, quote: char) -> Option<String> {
    let mut text = source.strip_prefix(quote)?;
    let mut output = String::new();
    loop {
        let i = text.find([quote, '\\'])?;
        output.push_str(&text[..i]);
        let closes = text[i..].starts_with(quote);
        text = &text[i + 1..];
        if closes {
            *source = text;
            return Some(output);
        }
        let c = text.chars().next()?;
        text = &text[c.len_utf8()..];
        output.push(match c {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'U' => {
                let first = hex_unit(&mut text)?;
                if let Some(c) = char::from_u32(u32::from(first)) {
                    c
                } else {
                    text = text.strip_prefix("\\U")?;
                    char::decode_utf16([first, hex_unit(&mut text)?])
                        .next()?
                        .ok()?
                }
            }
            _ => c,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escaped_utf16_pairs_in_keys_and_values_keep_the_table_readable() {
        let source = r#""key\UD800\UDC00" = "a\UD83D\UDE03\UDBFF\UDFFFz"; "ok" = "known";"#;
        let strings = decode(source.as_bytes()).unwrap();
        assert_eq!(strings["key\u{10000}"], "a😃\u{10ffff}z");
        assert_eq!(strings["ok"], "known");
    }

    #[test]
    fn invalid_utf16_escapes_still_refuse_the_table() {
        for value in [
            r"\UD800",
            r"\UDC00",
            r"\UDC00\UD800",
            r"\UD800\U0041",
            r"\UD800\UDE0",
            r"\UD800\UZZZZ",
        ] {
            assert!(decode(format!(r#""key" = "{value}";"#).as_bytes()).is_none());
        }
    }

    #[test]
    fn accepts_both_orders_and_escaped_strings() {
        let text = "/* ignored */ \"a\" = \"ok\";\n// title\n\"a\" = \"Привет\\n\\\"🙂\\\"\";";
        for bytes in [
            text.as_bytes().to_owned(),
            format!("\u{feff}{text}")
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect(),
            format!("\u{feff}{text}")
                .encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect(),
        ] {
            assert_eq!(decode(&bytes).unwrap()["a"], "Привет\n\"🙂\"")
        }
        assert!(decode(&[0xfe, 0xff, 0x20]).is_none());
    }

    #[test]
    fn keys_without_quotes_and_comments_between_words_keep_the_table() {
        let text = r#"/* header comment */
"Demo.Title" = "Catalog \"Heading\"\nLine 2";
SimpleKey = "Plain \U0041";
"path" /* where */ = // here
    images/photo-1.png ;
'single "quoted"' = 'it\'s';
Shorthand;
"#;
        let expected = [
            ("Demo.Title", "Catalog \"Heading\"\nLine 2"),
            ("SimpleKey", "Plain A"),
            ("path", "images/photo-1.png"),
            ("single \"quoted\"", "it's"),
            ("Shorthand", "Shorthand"),
        ]
        .map(|(key, value)| (key.into(), value.into()));
        assert_eq!(decode(text.as_bytes()).unwrap(), expected.into());
        assert_eq!(decode(b"Name = value; /* unfinished").unwrap()["Name"], "value");
        assert!(decode(b"Name = value; Next = /* unfinished").is_none());
        for broken in ["a = ;", "= \"1\";", "a b;", "a = \"1\"", "'a = 1;"] {
            assert!(decode(broken.as_bytes()).is_none(), "{broken}");
        }
    }

    #[test]
    fn a_table_is_read_in_every_encoding_and_not_from_a_broken_file() {
        let dir = std::env::temp_dir().join(format!("loom-strings-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("Localizable.strings");
        let text = r#"/* top */
"a" = "Привет, \"%1$@\"\n"; // tail"#;
        let text = format!("{text}\r\n\"b\"=\"\";");
        let utf16 = format!("\u{feff}{text}")
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        let expected =
            [("a", "Привет, \"%1$@\"\n"), ("b", "")].map(|(key, value)| (key.into(), value.into()));
        let expected = HashMap::from(expected);
        for bytes in [text.as_bytes(), &utf16] {
            std::fs::write(&file, bytes).unwrap();
            assert_eq!(load(&file).unwrap(), expected);
        }
        std::fs::write(&file, "\"a\" = \"1\";\n\"b\" = ").unwrap();
        assert!(load(&file).unwrap_err().ends_with("invalid strings"));
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
