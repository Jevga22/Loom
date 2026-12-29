#![forbid(unsafe_code)]

use loom_regex::{Filter, INPUT_LIMIT, MAX_MATCHES, PATTERN_LIMIT, WORK_LIMIT, find_all, matches};

#[test]
fn unicode_classes_in_brackets_and_inverted() {
    for word in ["Ünïcode", "Привет", "مرحبا", "王小明"] {
        assert_eq!(matches(word, r"^\p{L}+$"), Some(true), "{word}");
    }
    assert_eq!(matches("e\u{301}", r"^\p{L}+$"), Some(false));
    assert_eq!(matches("e\u{301}", r"^\p{L}\p{M}$"), Some(true));
    assert_eq!(matches("٣٤½", r"^\p{N}+$"), Some(true));
    assert_eq!(matches("a_1-ж", r"^[\p{L}\p{N}_-]+$"), Some(true));
    assert_eq!(matches("a b", r"^[\p{L}\p{N}_-]+$"), Some(false));
    assert_eq!(matches("🙂 —", r"^[^\p{L}\p{N}]+$"), Some(true));
    assert_eq!(matches("!?", r"^\P{L}+$"), Some(true));
    assert_eq!(matches("a", r"\P{L}"), Some(false));
    for bad in [r"\p", r"\p{", r"\p{Z}", r"\p{L", r"\p{Lu}", r"\pL", r"[\p{L}-z]", r"[a-\p{L}]", r"[\P{L}]", r"\p{}"] {
        assert_eq!(matches("a", bad), None, "{bad}");
    }
    assert!(Filter::new(r"[\p{L}]").unwrap().matches("Привет"));
}

#[test]
fn hostile_unicode_patterns_keep_the_same_limits() {
    assert_eq!(matches("a", &r"\p{L}?".repeat(22)), None);
    assert_eq!(matches(&"ж".repeat(2100), r"\p{L}"), None);
    assert_eq!(matches(&"ж".repeat(800), r"((\p{L}+)+)+!"), Some(false));
    let long = "ж".repeat(800);
    let start = std::time::Instant::now();
    for _ in 0..20 {
        let _ = find_all(&long, r"((\p{L}+)+)+!", 32, 0);
    }
    assert!(start.elapsed().as_secs_f64() / 20.0 < 0.25);
    assert_eq!([PATTERN_LIMIT, INPUT_LIMIT, WORK_LIMIT, MAX_MATCHES], [128, 4_096, 65_536, 64]);
}
