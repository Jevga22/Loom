#![forbid(unsafe_code)]

use loom_regex::{Cache, Filter, evaluation_cost, extract, find_all, matches};

#[test]
fn counts_apply_to_atoms_and_groups() {
    assert_eq!(find_all("code 0042 or 1234", "[0-9]{4}", 32, 0), Some(vec!["0042", "1234"]));
    assert_eq!(extract("abababc", "(ab){2,4}abc", 0), Some("abababc"));
    assert_eq!(extract("ababab", "(ab){2,}", 0), Some("ababab"));
    assert_eq!(extract("🦊🐱🦁", ".{2}", 0), Some("🦊🐱"));
    assert_eq!(extract("42Жαβ1", r"\p{L}{2,3}", 0), Some("Жαβ"));
    assert_eq!(matches("{{}}", r"^\{{2}\}{2}$"), Some(true));
    assert_eq!(matches("ab", "^a{2,}b$"), Some(false));
}

#[test]
fn captures_keep_their_numbers_and_last_iteration() {
    let cache = Cache::default();
    let numbered = r"([a-z](\d)){2,3}([A-Z])";
    for (group, value) in ["a1b2c3Z", "c3", "3", "Z"].into_iter().enumerate() {
        assert_eq!(cache.extract("a1b2c3Z", numbered, group as i64), Some(value));
    }
    assert_eq!(find_all("b", "(a){0}(b)", 32, 1), Some(vec![]));
    assert_eq!(extract("b", "(a){0}(b)", 2), Some("b"));
    assert_eq!(extract("aaa", "(a){1,3}a", 1), Some("a"));
    assert_eq!(extract("aabb", "((a|b){2}){2}", 1), Some("bb"));
}

#[test]
fn nullable_and_zero_width_counts() {
    assert_eq!(find_all("ab", "a{0}", 32, 0), Some(vec!["", "", ""]));
    assert_eq!(matches("", "^(a?){3,}$"), Some(true));
    assert_eq!(matches("aaa", "^a{0,}$"), Some(true));
    assert_eq!(matches("", "^(){0,2}$"), Some(true));
    assert_eq!(matches("ab", "a{01}b{1,1}"), Some(true));
    assert_eq!(extract("0c_c", "((x{0}|.)*)", 0), Some(""));
    assert_eq!(extract("az", "(a?|.)*", 0), Some("a"));
    assert_eq!(extract("bz", "(a?|.)*", 0), Some(""));
    assert_eq!(extract("0z", "(a?|.)*z", 0), Some("0z"));
    assert_eq!(extract("0", "(a?|.)*z", 0), None);
    for pattern in ["^(a?|b?)$", "^(a?|b?)*$"] {
        assert_eq!(extract("x", pattern, 0), None, "{pattern}");
        assert_eq!(matches("x", pattern), Some(false), "{pattern}");
    }
    assert_eq!(extract("ab", "((a?)+|b)*", 0), Some("a"));
    assert_eq!(extract("aab", "((a?)+|b)*", 0), Some("aa"));
    assert_eq!(extract("aa0", "((a?)+|a*0)*", 0), Some("aa"));
    assert_eq!(extract("ab", "((a?){1,}|b)*", 0), Some("a"));
    assert_eq!(extract("aab", "((a?){2,}|b)*", 0), Some("aa"));
    assert_eq!(extract("a", "(a*)+", 1), Some(""));
    assert_eq!(extract("ba", "(b?b?|a)*", 0), Some("b"));
    assert_eq!(extract("aba", ".?(b*b?|.?a)*", 0), Some("ab"));
    assert_eq!(extract("0b", "((0?|b)+)+", 0), Some("0"));
    assert_eq!(extract("0bz", "((0?|b)+)+z", 0), Some("0bz"));
    assert_eq!(extract("a", "(a*(a*|a))+b*", 1), Some(""));
    let repeated = "a".repeat(3000);
    assert_eq!(extract(&repeated, "^((a?)*)*$", 0), Some(repeated.as_str()));
    for count in [10, 15, 25] {
        let input = format!("{}!b", "a".repeat(count));
        assert_eq!(find_all(&input, "(a*)*b", 32, 0), Some(vec!["b"]));
        assert_eq!(extract(&input, "(a*)*b", 0), Some("b"));
        assert_eq!(matches(&input, "(a*)*b"), Some(true));
    }
}

#[test]
fn malformed_and_oversized_counts_are_rejected() {
    for invalid in [
        "{2}",
        "a{}",
        "a{,2}",
        "a{1",
        "a{2,1}",
        "a{1,,}",
        "a{1,2,}",
        "a{2}*",
        "a+{2}",
        "a{2}{3}",
        "^{1}",
        "a{-1}",
        "a{２}",
        "a{ 1}",
        "a{99999999999999999999999}",
        "a{129}",
        "(a{12}){12}",
        "(){100}",
        "🦊{33}",
        "(a{0,40}){2}",
    ] {
        assert_eq!(matches("a", invalid), None, "{invalid}");
        assert_eq!(find_all("a", invalid, 32, 0), None, "{invalid}");
        assert!(Filter::new(invalid).is_none(), "{invalid}");
    }
    assert_eq!(matches(&"a".repeat(128), "a{128}"), Some(true));
}

#[test]
fn expanded_work_is_charged() {
    assert_eq!(evaluation_cost(64, "a{64}"), evaluation_cost(64, &"a".repeat(64)));
    assert_eq!(evaluation_cost(10, "(a{8}){4}"), 11 * 41);
    assert_eq!(evaluation_cost(1024, "a{64}"), 0);
    assert_eq!(evaluation_cost(8, "a{0}"), 9 * 5);
}

#[test]
fn cache_hits_and_filters_obey_the_budget() {
    let cache = Cache::default();
    let digits = "1".repeat(64);
    let large = digits.repeat(16);
    assert_eq!(cache.matches(&digits, "1{64}"), Some(true));
    assert_eq!(cache.matches(&large, "1{64}"), None);
    assert_eq!(cache.extract(&digits, "1{64}", 0), Some(digits.as_str()));
    assert_eq!(cache.extract(&large, "1{64}", 0), None);
    assert_eq!(matches(&large, "1{64}"), None);
    let full = Filter::new("1{64}").unwrap();
    assert!(full.admits(digits.len()) && full.matches(&digits));
    assert!(!full.admits(large.len()));
    let pairs = Filter::new("[0-9]{2}").unwrap();
    assert!(pairs.matches("1234") && !pairs.matches("123"));
}
