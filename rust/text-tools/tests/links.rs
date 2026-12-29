use loom_text_tools::{has_complete_tail, links};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn found(text: &str) -> Vec<String> {
    let text = units(text);
    links(&text).into_iter().map(|range| String::from_utf16(&text[range]).unwrap()).collect()
}

#[test]
fn finds_addresses_whole_and_leaves_sentence_marks_out() {
    let cases: [(&str, &[&str]); 16] = [
        ("see http://example.com/a/b?c=d&e=f#g now", &["http://example.com/a/b?c=d&e=f#g"]),
        ("смотриhttps://example.com/путь", &["https://example.com/путь"]),
        ("(see https://en.wikipedia.org/wiki/Swift_(language))", &["https://en.wikipedia.org/wiki/Swift_(language)"]),
        ("https://example.com/a, https://example.com/b!", &["https://example.com/a", "https://example.com/b"]),
        ("example.com/page\u{61F}", &["example.com/page"]),
        ("example.com:8080/x and example.com:soon", &["example.com:8080/x", "example.com"]),
        ("EXAMPLE.COM Example.De wait...example.com", &["EXAMPLE.COM", "example.com"]),
        ("www.example.unknownzone/a", &["www.example.unknownzone/a"]),
        ("report.pdf README.md version 1.2.3 at 10.am", &[]),
        ("https:// example x://example.com ftp:/a.com", &["a.com"]),
        ("first.last+tag@example.com", &["first.last+tag@example.com"]),
        ("mailto:a@b.com,c@d.org?subject=x", &["mailto:a@b.com,c@d.org?subject=x"]),
        ("mailto:nobody (example.com)", &["example.com"]),
        ("1@2.3 1.2 10:30", &["1@2.3"]),
        ("https://[::1]/path", &["https://[::1]/path"]),
        ("a@", &[]),
    ];
    for (text, expected) in cases {
        assert_eq!(found(text), expected, "{text}");
    }
}

#[test]
fn reads_other_alphabets_and_counts_utf16_units() {
    let cases: [(&str, &[&str]); 8] = [
        ("пример.рф/страница", &["пример.рф/страница"]),
        ("詳見example.com", &["example.com"]),
        ("詳見𐓘𐓻𐓣.com", &["𐓘𐓻𐓣.com"]),
        ("か\u{3099}.jp", &["か\u{3099}.jp"]),
        ("\u{308}example.com example.\u{308}com cafe\u{FE0F}.com", &["example.com"]),
        ("سلام.السعودية", &["سلام.السعودية"]),
        ("उदाहरण.भारत", &["उदाहरण.भारत"]),
        ("٣.com", &["٣.com"]),
    ];
    for (text, expected) in cases {
        assert_eq!(found(text), expected, "{text}");
    }
    assert_eq!(links(&units("🌍 (bu\u{308}cher.de/docs) a.de")), [4..19, 21..25]);
}

#[test]
fn damaged_and_huge_texts_end() {
    let halves = [0xD83D, 97, 46, 99, 111, 109, 0xDC4D, 46, 0xD800, 32, 98, 46, 100, 101];
    assert_eq!(links(&halves), [1..6, 10..14]);
    for part in ["a.", "a@", "a+", "a例.", "(https://a.com/", "mailto:(", "mailto:a@b.com,", ".", ":", "\u{301}."] {
        let text = units(&part.repeat(100_000));
        assert!(links(&text).iter().all(|link| link.start < link.end && link.end <= text.len()), "{part}");
    }
}

#[test]
fn a_complete_tail_ends_with_its_link() {
    let text = units("ton://a/(b), c) x");
    assert!(has_complete_tail(&text, 0..11));
    assert!(!has_complete_tail(&text, 0..12));
    assert!(!has_complete_tail(&text, 0..17));
    assert!(!has_complete_tail(&text, 0..99));
}

#[test]
fn the_links_are_those_that_swift_found() {
    for line in include_str!("links.txt").lines() {
        let (expected, text) = line.split_once('|').unwrap();
        let found: Vec<_> = links(&units(text)).iter().map(|link| format!("{}-{}", link.start, link.end)).collect();
        assert_eq!(found.join(" "), expected, "{text}");
    }
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn check_links(text: &str, expected: &[(usize, &str)]) {
    let source = units(text);
    let ranges = links(&source);
    assert_eq!(ranges.len(), expected.len(), "{text}");
    for (range, &(start, value)) in ranges.into_iter().zip(expected) {
        assert_eq!(range, start..start + utf16_len(value), "{text}");
        assert_eq!(String::from_utf16(&source[range]).unwrap(), value, "{text}");
    }
}

#[test]
fn mail_names_skip_marks_without_a_base() {
    let address = "bob@example.com";
    for prefix in ["\u{301}", "a+\u{301}\u{345}", "a\u{34F}", "a\u{FE0F}", "a#️⃣", "詳\u{301}"] {
        check_links(&format!("{prefix}{address}"), &[(utf16_len(prefix), address)]);
    }
}

#[test]
fn unicode_numbers_can_separate_a_domain_or_mail_name_from_a_prefix() {
    for number in ["²", "①"] {
        check_links(&format!("foo{number}bar.com"), &[(4, "bar.com")]);
    }
    for digit in ["２", "𝟙"] {
        check_links(&format!("foo{digit}bar@example.com"), &[(3 + utf16_len(digit), "bar@example.com")]);
    }
}

#[test]
fn mailto_stops_before_a_separate_link() {
    let first = "mailto:a@x.com";
    let list = "mailto:a@x.com,b@y.org";
    check_links(&format!("{list},"), &[(0, list)]);
    for (separator, next) in [(", ", "b@y.org"), (",,", "b@y.org"), (",", "b#tag@y.org"), (",", "mailto:b@y.org")] {
        check_links(
            &format!("{first}{separator}{next}"),
            &[(0, first), (utf16_len(first) + utf16_len(separator), next)],
        );
    }
    let url = "https://z.net";
    check_links(&format!("{list},{url}"), &[(0, list), (utf16_len(list) + 1, url)]);
    for address in [first, list] {
        let mail = format!("{address}?subject=Hi");
        for (start, next, end) in
            [(",", url, ""), ("[", url, "]"), ("(", url, ")"), ("{", url, "}"), (",", "HTTPS://z.net", "")]
        {
            check_links(
                &format!("{mail}{start}{next}{end}"),
                &[(0, &mail), (utf16_len(&mail) + utf16_len(start), next)],
            );
        }
    }
}

#[test]
fn invalid_mailto_leaves_an_adjacent_link_outside_its_brackets() {
    let address = "mailto:john#tag@example.com";
    let url = "https://example.org";
    check_links(&format!("{address}({url})"), &[(utf16_len(address) + 1, url)]);
    check_links(&format!("[{address}]{url}"), &[(utf16_len(address) + 2, url)]);
    check_links(&format!("{{{address}}}{url}"), &[(utf16_len(address) + 2, url)]);
}

#[test]
fn long_mail_mark_runs_and_recipient_lists_stay_whole() {
    for text in [
        format!("jet.li+e{}@example.com", "\u{301}".repeat(64_000)),
        format!("mailto:{}b@y.org?subject=Hi", "a@x.com,".repeat(8_000)),
    ] {
        check_links(&text, &[(0, &text)]);
    }
}

#[test]
fn bidi_isolates_separate_adjacent_links() {
    let a = "https://example.com/a";
    let b = "https://example.org/b";
    let c = "https://example.net/c";
    for opener in ["\u{2066}", "\u{2067}", "\u{2068}"] {
        check_links(&format!("👍🏽 {a}{opener}{b}\u{2069}{c}"), &[(5, a), (27, b), (49, c)]);
    }
}
