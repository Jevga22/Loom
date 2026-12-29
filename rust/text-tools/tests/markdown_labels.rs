use loom_text_tools::{Markdown, each_run, parse};
use std::ops::Range;

fn basic_links<'a>(parsed: &'a Markdown<'_>) -> Vec<(Range<usize>, &'a str)> {
    parsed.links.iter().map(|link| (link.range.clone(), link.target.as_ref())).collect()
}

fn basic_targets<'a>(parsed: &'a Markdown<'_>) -> Vec<&'a str> {
    parsed.links.iter().map(|link| link.target.as_ref()).collect()
}

fn link_ranges(parsed: &Markdown<'_>) -> Vec<Range<usize>> {
    parsed.links.iter().map(|link| link.range.clone()).collect()
}

#[test]
fn markers_next_to_escaped_stars_still_open_and_close_bold() {
    let parsed = parse(r"**[é\] \*](x)** and **y**", true);
    assert_eq!(parsed.text, "é] * and y");
    assert_eq!(parsed.bold, [0..4, 9..10]);
    assert_eq!(parsed.links.len(), 1);
    assert_eq!(parsed.links[0].range, 0..4);
}

#[test]
fn escaped_brackets_do_not_change_label_depth() {
    let source = r"[a \[b [c\]d] **e**](p\)q)";
    let plain = parse(source, true);
    assert_eq!(plain.text, "a [b [c]d] e");
    assert_eq!(plain.bold, [11..12]);
    assert_eq!(basic_links(&plain), [(0..12, "p)q")]);
    let only = parse(source, false);
    assert_eq!(only.text, "a [b [c]d] **e**");
    assert!(only.bold.is_empty());
    assert_eq!(only.links.len(), 1);
    assert_eq!(only.links[0].range, 0..16);
}

#[test]
fn escaped_opening_brackets_do_not_start_links() {
    for source in [r"\[x](y)", r"a\[x](y)"] {
        let escaped = parse(source, true);
        assert_eq!(escaped.text, source);
        assert!(escaped.links.is_empty());
    }
    let unescaped = parse(r"\\[x](y)", true);
    assert_eq!(unescaped.text, r"\\x");
    assert_eq!(basic_links(&unescaped), [(2..3, "y")]);
}

#[test]
fn escaped_backslashes_can_precede_escaped_terminators() {
    let slashes = "\\".repeat(3);
    let source = format!("[\u{301}x{slashes}]y](地{slashes})図)");
    let parsed = parse(&source, true);
    assert_eq!(parsed.text, "\u{301}x\\]y");
    assert_eq!(basic_links(&parsed), [(0..5, r"地\)図")]);
}

#[test]
fn even_backslashes_do_not_escape_brackets_or_target_ends() {
    let linked = parse(r"[a\\](x)", true);
    assert_eq!(linked.text, r"a\");
    assert_eq!(basic_links(&linked), [(0..2, "x")]);
    assert_eq!(parse(r"[a\\\](x)", true).text, r"[a\\\](x)");
    let target = parse(r"[x](a\\))", true);
    assert_eq!(target.text, "x)");
    assert_eq!(basic_targets(&target), [r"a\"]);
}

#[test]
fn inner_link_wins_without_capturing_surrounding_text() {
    let source = "[broken [outer [ok](a[b]) tail](b) [end](c)";
    for keep in [true, false] {
        let mut labels = Vec::new();
        let mut targets = Vec::new();
        each_run(source, keep, |label, target| {
            labels.push(label.to_owned());
            targets.push(target.map(str::to_owned));
        });
        let mut expected = if keep { vec!["[broken [outer "] } else { vec!["broken ", "outer "] };
        let mut destinations = vec![None; expected.len()];
        expected.extend(["ok", " tail](b) ", "end"]);
        destinations.extend([Some("a[b]"), None, Some("c")]);
        assert_eq!(labels, expected);
        assert_eq!(targets.iter().map(Option::as_deref).collect::<Vec<_>>(), destinations);
    }
}

#[test]
fn bold_markers_straddling_both_label_edges() {
    let parsed = parse("🧭*[*[地図]*](map)*!", true);
    assert_eq!(parsed.text, "🧭[地図]!");
    assert_eq!(parsed.bold.len(), 1);
    assert_eq!(parsed.bold[0], 2..6);
    assert_eq!(basic_links(&parsed), [(2..6, "map")]);
}

#[test]
fn deep_labels_and_unmatched_openers_do_not_hide_later_links() {
    let opens = "[".repeat(20_000);
    let label = format!("{opens}x{}", "]".repeat(20_000));
    let source = format!("{opens}[{label}](one)[y](two)");
    let parsed = parse(&source, true);
    assert_eq!(parsed.text, format!("{opens}{label}y"));
    assert_eq!(basic_links(&parsed), [(20_000..60_001, "one"), (60_001..60_002, "two")]);
}

#[test]
fn stars_joined_with_a_combining_mark_stay_text() {
    for mark in ["\u{301}", "\u{FE0F}\u{20E3}"] {
        let source = format!("**a** **{mark}b [c](u) **d**");
        let parsed = parse(&source, true);
        assert!(parsed.text.encode_utf16().eq(format!("a **{mark}b c d").encode_utf16()));
        assert_eq!(parsed.bold.iter().map(Range::len).collect::<Vec<_>>(), [1, 1]);
        assert_eq!(parsed.links.iter().map(|l| l.range.len()).collect::<Vec<_>>(), [1]);
    }
}

#[test]
fn bold_and_links_keep_their_places_in_mixed_scripts() {
    let words = ["bold", "привет", "你好", "🔥 x", "👍🏽", "e\u{301}", "שלום", "“q”", "€ 5", "a\u{0}b", " "];
    let mut state = 5u64;
    let mut next = |limit: usize| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % limit
    };
    for _ in 0..2_000 {
        let mut source = String::new();
        let mut text = String::new();
        let mut bold = Vec::new();
        let mut links = Vec::new();
        for _ in 0..1 + next(8) {
            let word = words[next(words.len())];
            let start = text.encode_utf16().count();
            let range = start..start + word.encode_utf16().count();
            match next(4) {
                0 => {
                    source += &format!("**{word}**");
                    bold.push(range);
                }
                1 => {
                    source += &format!("[{word}](u)");
                    links.push(range);
                }
                2 => {
                    source += &format!("[**{word}**](u)");
                    bold.push(range.clone());
                    links.push(range);
                }
                _ => source += word,
            }
            source.push('.');
            text += word;
            text.push('.');
        }
        let parsed = parse(&source, true);
        assert_eq!(parsed.text.as_bytes(), text.as_bytes(), "{source}");
        assert_eq!(parsed.bold, bold, "{source}");
        assert_eq!(link_ranges(&parsed), links, "{source}");
    }
}
