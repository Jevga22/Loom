#![forbid(unsafe_code)]

use loom_regex::{Cache, Filter, extract, find_all, matches};

#[test]
fn word_boundaries_restart_after_failed_assertions() {
    let input = "...cat_1 cat bobcat cat2 CAT cat";
    assert_eq!(find_all(input, r"\bcat\b", 32, 0), Some(vec!["cat", "cat"]));
    assert_eq!(extract(input, r"\Bcat\b", 0), Some("cat"));
    assert_eq!(matches("...cat", r"\bcat$"), Some(true));
    assert_eq!(matches("cat_2", r"^cat\b"), Some(false));
    assert_eq!(extract("  aa!", r"^z|\b(a{2})\b", 1), Some("aa"));

    assert_eq!(find_all("", r"\b", 32, 0), Some(vec![]));
    assert_eq!(find_all("", r"\B", 32, 0), Some(vec![""]));
    assert_eq!(find_all("ab cd", r"(\b)", 32, 1), Some(vec!["", "", "", ""]));
    assert_eq!(find_all("ab cd", r"\B", 32, 0), Some(vec!["", ""]));
    assert_eq!(find_all("!", r"\B", 32, 0), Some(vec!["", ""]));
    assert_eq!(find_all(&"a ".repeat(100), r"\b", 80, 0).unwrap().len(), 64);
    assert_eq!(extract(&format!("{}a", "!".repeat(4095)), r"\ba", 0), Some("a"));
}

#[test]
fn cached_search_keeps_absolute_neighbors_and_capture_priority() {
    let cache = Cache::default();
    for _ in 0..2 {
        assert_eq!(cache.find_all("abcd", r"\b\w", 32, 0), Some(vec!["a"]));
        assert_eq!(cache.find_all("abcd", r"\B\w", 32, 0), Some(vec!["b", "c", "d"]));
        assert_eq!(cache.find_all("xy a", r"(\b\w)|(\B\w)", 32, 2), Some(vec!["y"]));
        assert_eq!(cache.matches("!a", r"\b\w"), Some(true));
        assert_eq!(extract("foo", r"(\b)*foo\b", 0), Some("foo"));
    }

    let mixed = "🧾idЖ_2éa\u{301}3\0X";
    assert_eq!(find_all(mixed, r"\b\w+\b", 32, 0), Some(vec!["id", "_2", "a", "3", "X"]));
    assert_eq!(matches("é🧾", r"\b"), Some(false));
    assert_eq!(matches("🧾a", r"🧾\ba"), Some(true));
    assert_eq!(matches("x\0", "x$"), Some(false));
    assert_eq!(matches(r"a\b", r"\\b"), Some(true));
}

#[test]
fn boundary_filters_and_unsupported_forms() {
    let word_filter = Filter::new(r"\b[a-z]+\b").unwrap();
    assert!(word_filter.matches("cat") && !word_filter.matches("cat2"));
    assert!(!Filter::new(r"\b[a-z]\b").unwrap().matches("ab"));
    for pattern in [r"[\b]", r"[\B]", r"\b+", r"\B{2}", r"\b?"] {
        assert_eq!(matches("a", pattern), None, "{pattern}");
        assert_eq!(find_all("a", pattern, 32, 0), None, "{pattern}");
        assert!(Filter::new(pattern).is_none(), "{pattern}");
    }
}
