use super::{
    Lexer, SyntaxScan, Token,
    TokenKind::{self, Eof, Ident, Number, Symbol},
};

fn units(s: &str) -> u64 {
    s.encode_utf16().count() as u64
}

fn kinds(tokens: &[Token]) -> Vec<TokenKind> {
    tokens.iter().map(|t| t.kind.clone()).collect()
}

fn offsets(tokens: &[Token]) -> Vec<u64> {
    tokens.iter().map(|t| t.loc.offset).collect()
}

fn columns(tokens: &[Token]) -> Vec<u32> {
    tokens.iter().map(|t| t.loc.column).collect()
}

fn lines(tokens: &[Token]) -> Vec<u32> {
    tokens.iter().map(|t| t.loc.line).collect()
}

fn ident(s: &str) -> TokenKind {
    Ident(s.into())
}
fn string(s: &str) -> TokenKind {
    TokenKind::String(s.into())
}

fn tokens(s: &str) -> Vec<Token> {
    Lexer::new(s, 0, 1).tokens().unwrap()
}

fn scan(s: &str) -> SyntaxScan {
    let (scan, _, error) = SyntaxScan::strict(s, true);
    assert_eq!(error, None);
    scan
}

fn restarts(s: &str, offset: u64) -> Vec<(u64, usize)> {
    let scan = scan(s);
    scan.restart_points
        .iter()
        .map(|&(at, _)| (at + offset, scan.tokens.partition_point(|t| t.loc.offset < at)))
        .collect()
}

fn compare(first: &str, second: &str, base: u64, line: u32) -> Vec<Token> {
    let a = Lexer::new(first, base, line).tokens().unwrap();
    let b = Lexer::new(second, base, line).tokens().unwrap();
    assert_eq!(kinds(&a), kinds(&b));
    assert_eq!(a.last().unwrap().end, base + units(first));
    assert_eq!(restarts(first, base), restarts(second, base));
    for (left, right) in a[..a.len() - 1].iter().zip(b) {
        assert_eq!(left.loc, right.loc);
        assert_eq!(left.end, right.end);
        assert_eq!(left.interpolations, right.interpolations);
    }
    a
}

#[test]
fn leading_combining_marks_keep_the_string_delimiters() {
    for padding in [String::new(), " ".repeat(520), "📨".repeat(80)] {
        let prefix = format!("/*{padding}*/\r\n");
        let value = "\u{301}\u{308}e\u{301}👩🏽‍💻";
        let input = format!("skip{prefix}\"{value}\" next");
        let source = &input[4..];
        let t = Lexer::new(source, 0, 7).tokens().unwrap();
        assert_eq!(kinds(&t), [string(value), ident("next"), Eof]);
        let start = units(&prefix);
        let end = start + units(value) + 2;
        assert_eq!(offsets(&t), [start, end + 1, end + 5]);
        assert_eq!(lines(&t), [8, 8, 8]);
        assert_eq!(columns(&t), [1, 7, 11]);
        assert_eq!(restarts(source, 0), [(start, 0)]);
    }
}

#[test]
fn sparse_and_dense_unicode_agree() {
    let text =
        format!("skip{}{}\r\n{}\u{37e}\n", " ".repeat(540), r#"let naïve值 = "👩🏽‍💻 \(naïve值) | á""#, r#"Text("x•🤡")"#);
    let source = &text[4..];
    let dense = format!("{source}/*{}*/", "𐐀".repeat(130));
    let t = compare(source, &dense, 37, 7);
    assert_eq!(t[1].kind, ident("naïve值"));
    assert_eq!(t[3].kind, string("👩🏽‍💻 \u{1}naïve值\u{2} | á"));
    assert_eq!((t[4].loc.column, t[4].loc.line), (1, 8));
}

#[test]
fn many_distinct_characters_keep_their_places() {
    let names: Vec<_> = (0..400).map(|i| char::from_u32(0x4e00 + i).unwrap().to_string()).collect();
    let source: String = names.iter().enumerate().map(|(i, n)| format!("{n} \"{n}я{i}\" // {n}\r\n")).collect();
    let scan = scan(&source);
    let t = scan.tokens;
    let utf16: Vec<_> = source.encode_utf16().collect();
    let slice = |a: u64, b: u64| String::from_utf16(&utf16[a as usize..b as usize]).unwrap();
    assert_eq!(scan.comments.len(), 400);
    assert_eq!(t.len(), 801);
    for (i, n) in names.iter().enumerate() {
        let pair = &t[i * 2..i * 2 + 2];
        assert_eq!(kinds(pair), [ident(n), string(&format!("{n}я{i}"))]);
        assert_eq!(lines(pair), [i as u32 + 1; 2]);
        assert_eq!(columns(pair), [1, 3]);
        assert_eq!(slice(pair[0].loc.offset, pair[0].end), *n);
        assert_eq!(slice(pair[1].loc.offset, pair[1].end), format!("\"{n}я{i}\""));
        let (a, b) = scan.comments[i];
        assert_eq!(slice(a, b), format!("// {n}"));
    }
    assert_eq!(t[800].kind, Eof);
    assert_eq!((t[800].loc.line, t[800].loc.column, t[800].end), (401, 1, units(&source)));
}

#[test]
fn equivalent_characters_keep_their_scalars() {
    let forms = ["й", "и\u{306}", "é", "e\u{301}", "\u{212b}", "\u{c5}", "A\u{30a}", "\u{37e}", ";"];
    let source = forms.map(|s| format!("\"{s}\"")).join("\n");
    let t = tokens(&source);
    assert_eq!(kinds(&t[..t.len() - 1]), forms.map(string));
    assert_eq!(t.last().unwrap().end, units(&source));
}

#[test]
fn quoted_text_keeps_scalars_and_positions() {
    let quoted = r#""Привет, \(имя + "ё") — 👩🏽‍💻 éя́""#;
    let raw = "\"\"\"\r\nстрока\r\n\u{1}ещё\u{2}\"\"\"";
    let source = format!("{quoted} {raw} конец \"до\r\nпосле\"");
    let (scan, spanning, error) = SyntaxScan::strict(&source, false);
    assert_eq!(error, None);
    let t = scan.tokens;
    assert_eq!(
        kinds(&t),
        [
            string("Привет, \u{1}имя + \"ё\"\u{2} — 👩🏽‍💻 éя́"),
            string("строка\r\n ещё "),
            ident("конец"),
            string("до\r\nпосле"),
            Eof
        ]
    );
    assert_eq!(lines(&t), [1, 1, 3, 3, 4]);
    assert_eq!(columns(&t), [1, 31, 10, 16, 7]);
    assert_eq!(t[1].loc.offset, units(quoted) + 1);
    assert_eq!(t[1].end, units(quoted) + 1 + units(raw));
    assert_eq!(t[4].end, units(&source));
    assert_eq!(spanning, [t[3].loc]);
}

#[test]
fn compact_unicode_at_both_ends() {
    let source = format!("é{}值", " ".repeat(507));
    assert_eq!(source.len(), 512);
    let t = tokens(&source);
    assert_eq!(kinds(&t), [ident("é"), ident("值"), Eof]);
    assert_eq!(offsets(&t), [0, 508, 509]);
}

#[test]
fn compact_slice_keeps_the_first_combining_mark_and_last_crlf() {
    let spaces = " ".repeat(256);
    let text = format!("🦉{spaces}e\u{301} X\r\nY{spaces}");
    let source = &text['🦉'.len_utf8()..];
    let t = Lexer::new(source, 37, 7).tokens().unwrap();
    assert_eq!(kinds(&t), [ident("e\u{301}"), ident("X"), ident("Y"), Eof]);
    assert_eq!(offsets(&t), [293, 296, 299, 556]);
    assert_eq!(columns(&t), [257, 259, 1, 258]);
    assert_eq!(lines(&t), [7, 7, 8, 8]);
    assert_eq!(restarts(source, 37), [(299, 2)]);
}

#[test]
fn ascii_slices_match_unicode_strings_and_interpolation() {
    let source = r#"@item_0?.name ?? "a long plain string with an escaped \"quote\" and \\"
Text("before \(item.title + "suffix") middle\tpart \(item.count) after")
Text("line one
line two") 1_024.50"#;
    let text = format!("skip{}{source}", " ".repeat(260));
    let ascii = &text[4..];
    compare(ascii, &format!("{ascii}/*🌙*/"), 17, 3);
}

#[test]
fn space_runs_keep_comments_columns_and_restart_points() {
    let spaces = " ".repeat(300);
    for newline in ["\n", "\r\n"] {
        let first = format!("{spaces}A     /*🌙*/  {newline}");
        let mixed = "   \t  \u{2003}   \u{301}  ;  ";
        let source = format!("{first}{mixed}B{spaces}");
        let t = Lexer::new(&source, 14, 8).tokens().unwrap();
        let start = 14 + units(&first);
        assert_eq!(kinds(&t), [ident("A"), ident("B"), Eof]);
        assert_eq!(columns(&t), [301, 16, 317]);
        assert_eq!(lines(&t), [8, 9, 9]);
        assert_eq!(offsets(&t), [314, start + units(mixed), 14 + units(&source)]);
        assert_eq!(scan(&source).comments, [(320 - 14, 326 - 14)]);
        assert_eq!(restarts(&source, 14), [(start, 1)]);
    }
}

#[test]
fn tokens_start_after_trivia() {
    for padding in [String::new(), " ".repeat(520), "🌙".repeat(140)] {
        let mut source = format!("/*{padding}*/   ");
        let mut expected = Vec::new();
        for (separator, part) in
            ["", "  ", "\t ", " ; ", " //🌙\r\n    ", "\u{2003}  "].into_iter().zip(["A", "/", "2", "=", "值", "/"])
        {
            source.push_str(separator);
            expected.push(units(&source));
            source.push_str(part);
        }
        expected.push(units(&source));
        let scan = scan(&source);
        let t = scan.tokens;
        assert_eq!(kinds(&t), [ident("A"), Symbol("/"), Number(2., true), Symbol("="), ident("值"), Symbol("/"), Eof]);
        assert_eq!(offsets(&t), expected);
        assert_eq!((t[4].loc.line, t[4].loc.column), (2, 5));
        assert_eq!(scan.comments.len(), 2);
    }
}

#[test]
fn indentation_ends_at_token_or_eof() {
    for n in [1u64, 2, 17, 255, 256, 513] {
        let spaces = " ".repeat(n as usize);
        let t = tokens(&format!("{spaces}A{spaces}/ B{spaces}"));
        assert_eq!(kinds(&t), [ident("A"), Symbol("/"), ident("B"), Eof]);
        assert_eq!(offsets(&t), [n, 2 * n + 1, 2 * n + 3, 3 * n + 4]);
    }
}

#[test]
fn canonical_semicolon_separates_tokens() {
    let t = tokens("a\u{37e}b;c");
    assert_eq!(kinds(&t), [ident("a"), ident("b"), ident("c"), Eof]);
    assert_eq!(offsets(&t), [0, 2, 4, 5]);
}

#[test]
fn whitespace_and_numbers_keep_unicode_semantics() {
    for byte in 0u8..=127 {
        let c = char::from(byte);
        let source = format!("a{c}b");
        let result = Lexer::new(&source, 0, 1).tokens();
        let expected = [ident("a"), ident("b"), Eof];
        if c.is_whitespace() || c == ';' {
            let t = result.unwrap();
            assert_eq!(kinds(&t), expected);
            assert_eq!(t[1].loc.offset, 2);
        } else if let Ok(t) = result {
            assert_ne!(kinds(&t), expected);
        }
    }
    let t = tokens("a\u{A0}1_024.5\u{2003}70%\r\n\tb");
    assert_eq!(kinds(&t), [ident("a"), Number(1024.5, false), string("70%"), ident("b"), Eof]);
    assert_eq!((t[3].loc.column, t[3].loc.line), (2, 2));
    assert_eq!(Lexer::new("2٣", 0, 1).tokens().unwrap_err().message, "bad number 2٣");
}

#[test]
fn symbol_lookahead_respects_graphemes_and_short_prefixes() {
    for symbol in ["&", "|"] {
        assert_eq!(Lexer::new(symbol, 0, 1).tokens().unwrap_err().message, format!("unexpected character '{symbol}'"));
    }
    for prefix in [String::new(), "/*🌙*/".into(), format!("/*🌙*/{}", " ".repeat(512))] {
        let t = tokens(&format!("{prefix}..?->?."));
        assert_eq!(kinds(&t), [Symbol("."), Symbol("."), Symbol("?"), Symbol("->"), Symbol("?."), Eof]);
        assert_eq!(t.last().unwrap().loc.offset, units(&prefix) + 7);
        for (s, first, n) in
            [("==\u{301}", "=", 1), ("??\u{301}", "?", 1), ("..\u{301}.", ".", 1), ("...\u{301}", ".", 2)]
        {
            let (scan, _, error) = SyntaxScan::strict(&format!("{prefix}{s}"), false);
            assert!(error.is_some());
            assert_eq!(kinds(&scan.tokens), vec![Symbol(first); n]);
            assert_eq!(scan.tokens.last().unwrap().end, units(&prefix) + n as u64);
        }
    }
}

#[test]
fn longer_operators_win_and_keep_their_locations() {
    let symbols = [
        "...", "&&", "||", "=>", "==", "!=", "<=", ">=", "+=", "-=", "*=", "??", "?.", "->", "{", "}", "(", ")", "[",
        "]", ",", ":", ".", "=", "+", "-", "*", "/", "%", "<", ">", "!", "?", "$",
    ];
    let expected = |list: &[&'static str]| list.iter().copied().map(Symbol).chain([Eof]).collect::<Vec<_>>();
    let t = Lexer::new(&symbols.join(" "), 123, 1).tokens().unwrap();
    assert_eq!(kinds(&t), expected(&symbols));
    let mut start = 0;
    for (symbol, token) in symbols.into_iter().zip(t) {
        assert_eq!(token.loc.column as u64, start + 1);
        assert_eq!(token.loc.offset, 123 + start);
        assert_eq!(token.end, 123 + start + units(symbol));
        start += units(symbol) + 1;
    }
    for first in symbols {
        for second in symbols {
            let pair = format!("{first}{second}");
            if pair.starts_with("//") || pair.starts_with("/*") {
                continue;
            }
            let mut remaining = pair.as_str();
            let mut found = Vec::new();
            while let Some(&symbol) = symbols.iter().find(|s| remaining.starts_with(**s)) {
                found.push(symbol);
                remaining = &remaining[symbol.len()..];
            }
            assert_eq!(kinds(&tokens(&pair)), expected(&found), "{pair}");
        }
    }
    assert_eq!(kinds(&tokens("....?....!====")), expected(&["...", ".", "?.", "...", "!=", "==", "="]));
}

#[test]
fn unfinished_comments_consume_the_final_grapheme() {
    for tail in ["/*", "/*x", "/*note 1", "/*}", "/**", "/*👩🏽‍💻", "/*e\u{301}", "/*\r\n"] {
        let source = format!("Text(\"draft\") {tail}");
        let scan = scan(&source);
        let last = scan.tokens.last().unwrap();
        assert_eq!(last.kind, Eof);
        assert_eq!(last.loc.offset, units(&source));
        assert!(!scan.is_closed);
        assert!(scan.restart_points.is_empty());
    }
    assert_eq!(kinds(&tokens("/*note*/x")), [ident("x"), Eof]);
}

#[test]
fn long_identifiers_and_comments_keep_columns_and_offsets() {
    for (name, count) in [(format!("@name_{}", "abc09".repeat(70)), 356), ("cafe\u{301}_𐐀2".into(), 7)] {
        for newline in ["\n", "\r\n"] {
            let text = format!("  {name}/*note*/ / {name}// tail{newline}{name}+1");
            let source = &text[2..];
            let t = Lexer::new(source, 31, 7).tokens().unwrap();
            assert_eq!(
                kinds(&t),
                [ident(&name), Symbol("/"), ident(&name), ident(&name), Symbol("+"), Number(1., true), Eof]
            );
            assert_eq!(t[1].loc.column, count + 10);
            assert_eq!(t[1].loc.offset, 31 + units(&name) + 9);
            assert_eq!(t[2].end, 31 + 2 * units(&name) + 11);
            assert_eq!(t[3].loc.line, 8);
            assert_eq!(t[4].loc.column, count + 1);
            assert_eq!(t[6].end, 31 + units(source));
            assert_eq!(scan(source).comments.iter().map(|(a, _)| a + 31).collect::<Vec<_>>(), [t[0].end, t[2].end]);
            if name.is_ascii() {
                assert_eq!(restarts(source, 31).first(), Some(&(t[3].loc.offset, 3)));
            }
        }
    }
}

#[test]
fn ascii_and_unicode_identifiers() {
    let names = ["@Mixed9", "_first", "Ångstrom₂", "cafe\u{301}_2", "京３", "allCAPS"];
    assert_eq!(kinds(&tokens(&names.join(" "))), names.into_iter().map(ident).chain([Eof]).collect::<Vec<_>>());
    assert_eq!(
        kinds(&tokens("9abc _tail+next")),
        [Number(9., true), ident("abc"), ident("_tail"), Symbol("+"), ident("next"), Eof]
    );
}

#[test]
fn grapheme_columns_and_utf16_across_line_endings() {
    let source = "Text(\"e\u{301}👩🏽‍💻\")\r\nText(\"é\")\n\tText(\"β\")\rText(\"A\")";
    let t = tokens(source);
    let calls: Vec<_> = t.iter().filter(|t| t.kind == ident("Text")).cloned().collect();
    assert_eq!(lines(&calls), [1, 2, 3, 3]);
    assert_eq!(columns(&calls), [1, 1, 2, 12]);
    let ranges: Vec<_> =
        t.iter().filter(|t| matches!(t.kind, TokenKind::String(_))).map(|t| t.loc.offset..t.end).collect();
    assert_eq!(
        ranges,
        ["\"e\u{301}👩🏽‍💻\"", "\"é\"", "\"β\"", "\"A\""].map(|s| {
            let start = units(&source[..source.find(s).unwrap()]);
            start..start + units(s)
        })
    );
}
