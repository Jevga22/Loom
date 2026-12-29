#![forbid(unsafe_code)]

use loom_regex::{Filter, extract, find_all, matches};

#[test]
fn literals_anchors_dot_alternation_escapes_and_classes() {
    for (text, pattern, expected) in [
        ("hello world", "world", true),
        ("hello world", "^hello", true),
        ("hello world", "^world", false),
        ("hello world", "world$", true),
        ("hello world", "hello$", false),
        ("abc", "^abc$", true),
        ("", "^$", true),
        ("", "", true),
        ("a", "", true),
        ("axb", "a.b", true),
        ("a\nb", "a.b", false),
        ("a\rb", "a.b", false),
        ("a\tb", "a.b", true),
        ("cat", "dog|cat|bird", true),
        ("fish", "dog|cat|bird", false),
        ("", "a|", true),
        ("", "|a", true),
        ("color", "^colou?r$", true),
        ("colour", "^colou?r$", true),
        ("colouur", "^colou?r$", false),
        ("ab", "^a*b+$", true),
        ("b", "^a*b+$", true),
        ("aa", "^a*b+$", false),
        ("ababab", "^(ab)+$", true),
        ("aba", "^(ab)+$", false),
        ("42", r"^\d+$", true),
        ("4a", r"^\d+$", false),
        ("abc!", r"^\D+$", true),
        ("ab1", r"^\D+$", false),
        ("Az_09", r"^\w+$", true),
        ("a-b", r"^\w+$", false),
        ("-! ", r"^\W+$", true),
        ("_", r"^\W+$", false),
        (" \t\n\r\u{000B}\u{000C}", r"^\s+$", true),
        ("a", r"^\s+$", false),
        ("abc", r"^\S+$", true),
        ("a b", r"^\S+$", false),
        ("\n\r\t", r"^\n\r\t$", true),
        (r"\.[](){}|?*+^$-", r"^\\\.\[\]\(\)\{\}\|\?\*\+\^\$\-$", true),
        ("az09_-", "^[a-z0-9_-]+$", true),
        ("AZ", "^[a-z]+$", false),
        ("xyz", "^[^0-9]+$", true),
        ("x5z", "^[^0-9]+$", false),
        ("a-", "^[a-]+$", true),
        ("5_", r"^[\d\w]+$", true),
        ("5-", r"^[\d-]+$", true),
        ("a-z", r"^[a\-z]+$", true),
        ("😀🎉", "^😀.+$", true),
        ("привет 42", r"привет \d+", true),
    ] {
        assert_eq!(matches(text, pattern), Some(expected), "{pattern} on {text:?}");
    }
    assert_eq!(extract("café=42😀", r"([a-zé]+)=(\d+)", 1), Some("café"));
    assert_eq!(extract("café=42😀", r"([a-zé]+)=(\d+)", 2), Some("42"));
}

#[test]
fn extract_find_all_limits_and_captures_across_repetitions() {
    assert_eq!(extract("order #1234 total $56", r"#(\d+)", 0), Some("#1234"));
    assert_eq!(extract("order #1234 total $56", r"#(\d+)", 1), Some("1234"));
    assert_eq!(extract("order #1234", r"#(\d+)", 2), None);
    assert_eq!(extract("order #1234", r"#(\d+)", -1), None);
    assert_eq!(extract("order #1234", r"#(\d+)", 9), None);
    assert_eq!(extract("y1 x2", "(x)|(y)", 1), None);
    assert_eq!(extract("y1 x2", "(x)|(y)", 2), Some("y"));

    assert_eq!(find_all("a1 b22 c333", r"[a-z](\d+)", 32, 0), Some(vec!["a1", "b22", "c333"]));
    assert_eq!(find_all("a1 b22 c333", r"[a-z](\d+)", 32, 1), Some(vec!["1", "22", "333"]));
    assert_eq!(find_all("a1 b22 c333", r"[a-z](\d+)", 2, 1), Some(vec!["1", "22"]));
    assert_eq!(find_all("a1 b22 c333", r"[a-z](\d+)", 0, 1), Some(vec!["1"]));
    assert_eq!(find_all("a1 b22 c333", r"[a-z](\d+)", -5, 1), Some(vec!["1"]));
    assert_eq!(find_all("a1 b22 c333", r"[a-z](\d+)", 32, 5), Some(vec![]));
    assert_eq!(find_all(&"x".repeat(80), "x", 100, 0).unwrap().len(), 64);

    assert_eq!(find_all("ab", "a*", 10, 0), Some(vec!["a", "", ""]));
    assert_eq!(find_all("x1y2", "(x)|(y)", 32, 1), Some(vec!["x"]));
    assert_eq!(find_all("x1y2", "(x)|(y)", 32, 2), Some(vec!["y"]));
    assert_eq!(find_all("x1y2", r"((x|y)(\d))", 32, 1), Some(vec!["x1", "y2"]));
    assert_eq!(find_all("x1y2", r"((x|y)(\d))", 32, 2), Some(vec!["x", "y"]));
    assert_eq!(find_all("x1y2", r"((x|y)(\d))", 32, 3), Some(vec!["1", "2"]));
    let nine = "(a)(b)(c)(d)(e)(f)(g)(h)(i)";
    assert_eq!(extract("abcdefghi", nine, 8), Some("h"));
    assert_eq!(extract("abcdefghi", nine, 9), None);
    assert_eq!(find_all("hello world", "^hello", 10, 0), Some(vec!["hello"]));
    assert_eq!(find_all("hello world", "world$", 10, 0), Some(vec!["world"]));
}

#[test]
fn extraction_reaches_the_suffix_within_the_work_limit() {
    for (pattern, input) in [
        ("(a|b|c|d)+!".to_owned(), format!("{}!", "abcd".repeat(1_000))),
        ("a?a?a?a?a?a?a?b$".to_owned(), format!("{}b", "a".repeat(3_800))),
        (r"((.|\n)*)z".to_owned(), format!("{}z", "y".repeat(4_000))),
        ("(a|b)*".repeat(21), "ab".repeat(250)),
    ] {
        assert_eq!(matches(&input, &pattern), Some(true), "{pattern}");
        let found = extract(&input, &pattern, 0).unwrap();
        assert!(input.ends_with(found), "{pattern}");
        assert_eq!(find_all(&input, &pattern, 1, 0), Some(vec![found]), "{pattern}");
    }

    let prefix = "a".repeat(2500);
    let repeated = format!("({})(b)", "a*".repeat(8));
    let input = format!("{prefix}b");
    assert_eq!(extract(&input, &repeated, 1), Some(prefix.as_str()));
    assert_eq!(find_all(&input, &repeated, 32, 2), Some(vec!["b"]));
}

#[test]
fn literal_search_keeps_scalar_boundaries_and_end_checks() {
    let suffix = "📦".repeat(512);
    assert_eq!(matches(&format!("x{suffix}ok"), "^ok"), Some(false));
    assert_eq!(matches(&format!("x{suffix}ok"), "^no|ok$"), Some(true));
    assert_eq!(matches("ab", "^(a|ab)$"), Some(true));
    assert_eq!(matches("ab!", "^(a|ab)$"), Some(false));
    assert_eq!(matches("", "^a*$"), Some(true));
    assert_eq!(matches("a", "^a*$"), Some(true));
    assert_eq!(matches("x", "^$"), Some(false));
    assert_eq!(matches(&format!("x{}", "a".repeat(4096)), "^ok"), None);

    let prefix = "商品 📦 ".repeat(40);
    for (tail, pattern, expected) in [
        ("", "#[0-9]+", false),
        ("#tag #42", "#[0-9]+$", true),
        ("aaab", "aab$", true),
        ("e\u{301}", "e\u{301}$", true),
        ("\r\n", r"\n$", true),
        ("\0", "\0$", true),
        ("a", "a^", false),
        ("b", "a?b$", true),
        ("b", "a|b$", true),
        ("📦", "📦$", true),
    ] {
        assert_eq!(matches(&format!("{prefix}{tail}"), pattern), Some(expected), "{pattern}");
    }
    assert_eq!(matches("", "a"), Some(false));
    assert_eq!(matches(&"x".repeat(4097), "#"), None);
}

#[test]
fn filters_repeat_across_the_whole_input() {
    let digits = Filter::new("[0-9]").unwrap();
    assert!(digits.matches("") && digits.matches("0123456789") && !digits.matches("123a"));
    let pair = Filter::new("ab").unwrap();
    assert!(pair.matches("") && pair.matches("abab") && !pair.matches("aba"));
    assert!(Filter::new(&"a".repeat(129)).is_none());
}

#[test]
fn invalid_patterns_and_excessive_work_return_none() {
    let deep17 = format!("{}a{}", "(".repeat(17), ")".repeat(17));
    for pattern in [
        "*a",
        "+a",
        "?a",
        "a++",
        "a**",
        "a??",
        "]",
        "{",
        "}",
        "a)",
        "(a",
        "((a)",
        "[]",
        "[^]",
        "[a",
        "[z-a]",
        r"[\d-9]",
        r"[a-\d]",
        r"[\D]",
        r"[\W]",
        r"[\S]",
        r"\",
        r"\x",
        "^*",
        "$+",
        deep17.as_str(),
    ] {
        assert_eq!(matches("abc", pattern), None, "{pattern}");
        assert_eq!(find_all("abc", pattern, 32, 0), None, "{pattern}");
    }
    let deep16 = format!("{}a{}", "(".repeat(16), ")".repeat(16));
    assert_eq!(matches("a", &deep16), Some(true));
    assert_eq!(extract("a", &deep16, 8), Some("a"));
    assert_eq!(matches(&"a".repeat(600), &"a".repeat(120)), None);
}
