use loom_text_tools::{FieldTextRuns, Position, TextEdits, TextMark};

#[test]
fn selection_offsets_use_utf16_lengths_independently_in_each_run() {
    let text = format!("{}שלום😀a\u{301}\r\nконец", "а".repeat(260));
    let wrap = 520;
    let last = text.find("конец").unwrap();
    let field = FieldTextRuns::new(&text, &[0, wrap, last], |_, r| (wrap..wrap + 8).contains(&r.start));
    assert_eq!(field.position(260, Some(0)), Position { run: 1, character: 5 });
    assert_eq!(field.position(260, Some(1)), Position { run: 2, character: 0 });
    assert_eq!(field.position(265, None), Position { run: 3, character: 0 });
    assert_eq!(field.position(267, None), Position { run: 3, character: 1 });
    for (run, item) in field.runs().enumerate() {
        let (mut offset, lengths) = field.run_units(run).unwrap();
        for (character, &length) in lengths.iter().enumerate() {
            let p = Position { run, character };
            assert_eq!(field.offset(p), Some((offset, item.line)));
            for unit in offset..offset + usize::from(length) {
                assert_eq!(field.position(unit, Some(item.line)), p);
            }
            offset += usize::from(length);
        }
        assert_eq!(field.offset(Position { run, character: usize::MAX }), Some((offset, item.line)));
    }
    assert_eq!(field.position(usize::MAX, None), Position { run: 4, character: 5 });
}

#[test]
fn a_keycap_starts_a_word_of_its_own() -> Result<(), &'static str> {
    for (text, words) in [
        ("Shore1️⃣", &[0, 5][..]),
        ("12#️⃣*️⃣🙂 7", &[0, 2, 6]),
        ("1\u{20e3}2", &[0, 1]),
        ("1️⃣,2️⃣", &[0, 2]),
        ("1️⃣'я", &[0, 2]),
        ("aℹ️b", &[0, 1, 2]),
        ("1#*2", &[0, 3]),
    ] {
        let field = FieldTextRuns::new(text, &[0], |_, _| false);
        assert_eq!(field.run(0).ok_or("run")?.words, words, "{text}");
    }
    Ok(())
}

#[test]
fn numeric_letters_join_digits_across_punctuation() -> Result<(), &'static str> {
    for text in ["一,二", "一.2", "2;\u{12038}", "1,2", "一\u{66b}1"] {
        let field = FieldTextRuns::new(text, &[0], |_, _| false);
        assert_eq!(field.run(0).ok_or("run")?.words, [0], "{text}");
    }
    let letters = FieldTextRuns::new("a,b", &[0], |_, _| false);
    assert_eq!(letters.run(0).ok_or("run")?.words, [0, 2]);
    Ok(())
}

fn cut(text: &str) -> Vec<usize> {
    match text {
        "我们明天去北京" => vec![0, 2, 4, 5, 7],
        "abc我们'去3.5万" => vec![0, 3, 5, 6, 7, 10],
        "𠮷野家で" => vec![1, 2, 4, 5, 90],
        _ => panic!("{text}"),
    }
}

#[test]
fn a_dictionary_starts_words_inside_a_run_without_spaces() {
    let told = |text: &str, lines: &[usize], turned: usize| {
        let runs = FieldTextRuns::with_dictionary(text, lines, cut, |_, bytes| bytes.start >= turned);
        runs.runs().map(|run| run.words.to_vec()).collect::<Vec<_>>()
    };
    assert_eq!(told("say 我们明天去北京, ok 👍", &[0], usize::MAX), [[0, 4, 6, 8, 9, 13, 16]]);
    assert_eq!(told("我们明天去北京", &[0, 9], usize::MAX), [vec![0, 2], vec![1, 2]]);
    assert_eq!(told("我们明天去北京", &[0], 12), [vec![0, 2], vec![0, 1]]);
    assert_eq!(told("abc我们'去3.5万", &[0], usize::MAX), [[0, 3, 6, 7, 10]]);
    assert_eq!(told("𠮷野家で", &[0], usize::MAX), [[0, 1, 3]]);
    assert_eq!(told("don't stop, слово", &[0], usize::MAX), [[0, 6, 12]]);
    let long = "我".repeat(300);
    let each = FieldTextRuns::with_dictionary(&long, &[0], |run| (0..=run.chars().count()).step_by(100).collect(), |_, _| false);
    assert_eq!(each.runs().map(|run| run.words.to_vec()).collect::<Vec<_>>(), [vec![0, 100, 200], vec![]]);
}

fn mark(offset: i64, length: i64, replacement: Option<&str>) -> TextMark<'_> {
    TextMark { offset, length, replacement }
}

#[test]
fn canonically_equivalent_punctuation_joins_words() -> Result<(), &'static str> {
    for text in ["1;2", "1\u{37e}2", "a·b", "a\u{387}b"] {
        let field = FieldTextRuns::new(text, &[0], |_, _| false);
        assert_eq!(field.run(0).ok_or("run")?.words, [0], "{text}");
    }
    Ok(())
}

#[test]
fn insertions_precede_replacements_and_keep_the_input_order() -> Result<(), &'static str> {
    let edits = TextEdits::new(
        "abcdef",
        &[mark(0, 5, Some("LONG")), mark(0, 3, Some("S")), mark(0, 0, Some("+")), mark(0, 0, Some("-"))],
    )
    .ok_or("edits")?;
    assert_eq!(edits.text(), "+-LONGf");
    assert_eq!(edits.ranges, [Some(2..6), None, Some(0..1), Some(1..2)]);
    Ok(())
}

#[test]
fn edits_keep_ascii_and_surrogate_boundaries() -> Result<(), &'static str> {
    let ascii: String = (0..=127u8).map(char::from).collect();
    let edits = TextEdits::new(&ascii, &[]).ok_or("ascii")?;
    assert_eq!(edits.units, ascii.encode_utf16().collect::<Vec<_>>());

    let mixed = format!("{ascii}\u{d7ff}\u{e000}\u{ffff}\u{10000}\u{10ffff}");
    let edits = TextEdits::new(&mixed, &[mark(132, 1, None)]).ok_or("mixed")?;
    assert_eq!(edits.units, mixed.encode_utf16().collect::<Vec<_>>());
    assert_eq!(edits.ranges, [Some(131..133)]);
    Ok(())
}

#[test]
fn ascii_edits_remap_styles_across_unicode_insertions() -> Result<(), &'static str> {
    let edits = TextEdits::new(
        "abcde",
        &[
            mark(0, 5, None),
            mark(1, 2, Some("🌿字")),
            mark(2, 1, Some("ignored")),
            mark(3, 0, Some("!")),
            mark(3, 1, None),
            mark(4, i64::MAX, Some("")),
        ],
    )
    .ok_or("edits")?;
    assert_eq!(edits.text(), "a🌿字!d");
    assert_eq!(edits.ranges, [Some(0..6), Some(1..4), None, Some(4..5), Some(5..6), None]);
    Ok(())
}

#[test]
fn ascii_removal_frees_bytes_for_multibyte_replacement() {
    let text = "x".repeat(TextEdits::MAX_BYTES);
    assert!(TextEdits::new(&text, &[mark(1, 4, Some("🌿"))]).is_some());
    assert!(TextEdits::new(&text, &[mark(1, 3, Some("🌿"))]).is_none());
}

#[test]
fn edits_snap_surrogate_pairs_and_clip_marks() -> Result<(), &'static str> {
    let edits = TextEdits::new(
        "😀bc",
        &[
            mark(3, 1, None),
            mark(1, 2, Some("x")),
            mark(i64::MAX, i64::MAX, Some("ignored")),
            mark(2, 1, Some("overlap")),
            mark(0, 1, None),
            mark(-1, 2, None),
            mark(1, -1, None),
        ],
    )
    .ok_or("edits")?;
    assert_eq!(edits.text(), "xc");
    assert_eq!(edits.ranges, [Some(1..2), Some(0..1), None, None, None, None, None]);
    let clipped = TextEdits::new(
        "abcde",
        &[mark(2, 2, Some("later")), mark(1, 2, Some("X")), mark(3, i64::MAX, Some("")), mark(0, 4, None)],
    )
    .ok_or("clipped")?;
    assert_eq!(clipped.text(), "aX");
    assert_eq!(clipped.ranges, [None, Some(1..2), None, Some(0..2)]);
    Ok(())
}

#[test]
fn insertion_belongs_to_neither_neighbour() -> Result<(), &'static str> {
    let edits = TextEdits::new("ab", &[mark(0, 1, None), mark(1, 0, Some("📅")), mark(1, 1, None)]).ok_or("edits")?;
    assert_eq!(edits.text(), "a📅b");
    assert_eq!(edits.ranges, [Some(0..1), Some(1..3), Some(3..4)]);
    Ok(())
}

#[test]
fn limits_count_utf8_bytes_and_input_marks() {
    let large = "😀".repeat((1 << 20) / 4);
    assert!(TextEdits::new("", &[mark(0, 0, Some(&large))]).is_some());
    assert!(TextEdits::new("a", &[mark(0, 0, Some(&large))]).is_none());
    assert!(TextEdits::new(&(large + "a"), &[]).is_none());
    let marks = vec![mark(0, 1, None); 100_001];
    assert!(TextEdits::new("a", &marks).is_none());
    assert!(TextEdits::new("a", &marks[..100_000]).is_some());
}

#[test]
fn caret_counts_graphemes_and_offsets_count_utf16() -> Result<(), &'static str> {
    let field = FieldTextRuns::new("e\u{301}a 👨‍👩‍👧🇺🇦я", &[0], |_, _| false);
    assert_eq!(field.run(0).ok_or("run")?.characters, [3, 1, 1, 18, 8, 2]);
    assert_eq!(field.offsets(0), [0, 2, 3, 4, 12, 16, 17]);
    assert_eq!(field.position(1, None), Position { run: 0, character: 0 });
    assert_eq!(field.position(7, None), Position { run: 0, character: 3 });
    assert_eq!(field.offset(Position { run: 0, character: 99 }), Some((17, 0)));
    assert_eq!(field.offset(Position { run: 1, character: 0 }), None);
    Ok(())
}

#[test]
fn wraps_allow_both_caret_positions_but_breaks_do_not() {
    let field = FieldTextRuns::new("one two", &[0, 4], |_, _| false);
    assert_eq!(field.position(4, None), Position { run: 1, character: 0 });
    assert_eq!(field.position(4, Some(0)), Position { run: 0, character: 4 });
    assert_eq!(field.position(2, Some(1)), Position { run: 0, character: 2 });
    let breaks = FieldTextRuns::new("ab\n\ncd\r\n", &[0, 3, 4, 8], |_, _| false);
    assert_eq!(breaks.position(3, Some(0)), Position { run: 1, character: 0 });
    assert_eq!(breaks.position(8, None), Position { run: 3, character: 0 });
    assert_eq!(breaks.runs().map(|r| r.bytes).collect::<Vec<_>>(), [0..3, 3..4, 4..8, 8..8]);
}

#[test]
fn words_and_long_clusters_cross_run_boundaries() -> Result<(), &'static str> {
    let field = FieldTextRuns::new("  don't stop, v2.0 👍 я_1\nта же", &[0], |_, _| false);
    let mut words = Vec::new();
    for (index, run) in field.runs().enumerate() {
        let offsets = field.offsets(index);
        words.extend(run.words.iter().map(|&at| offsets[usize::from(at)]));
    }
    assert_eq!(words, [2, 8, 14, 19, 22, 26, 29]);
    let long = FieldTextRuns::new(&"a".repeat(300), &[0], |_, _| false);
    assert_eq!(long.run(0).ok_or("run")?.characters.len(), 255);
    assert!(long.run(1).ok_or("run")?.joins_previous);
    assert!(long.run(1).ok_or("run")?.words.is_empty());
    let cluster = FieldTextRuns::new(&format!("a{}b", "\u{301}".repeat(200)), &[0], |_, _| false);
    assert_eq!(cluster.run(0).ok_or("run")?.characters, [255, 146, 1]);
    assert_eq!(cluster.offsets(0), [0, 128, 201, 202]);
    Ok(())
}

#[test]
fn direction_and_empty_lines() -> Result<(), &'static str> {
    let empty = FieldTextRuns::new("", &[], |_, _| false);
    assert_eq!(empty.run(0).ok_or("empty")?.bytes, 0..0);
    let field = FieldTextRuns::new("של\n", &[0, 5], |_, _| true);
    assert!(field.run(0).ok_or("first")?.is_backwards);
    assert!(field.run(0).ok_or("first")?.ends_with_break);
    assert!(!field.run(1).ok_or("second")?.is_backwards);
    let text = "ab שלום 12\ncd";
    let field = FieldTextRuns::new(text, &[0, 15], |_, bytes| text.as_bytes()[bytes.start] == 0xd7);
    assert_eq!(field.runs().map(|r| &text[r.bytes]).collect::<Vec<_>>(), ["ab ", "שלום", " 12\n", "cd"]);
    assert_eq!(field.runs().map(|r| r.joins_previous).collect::<Vec<_>>(), [false, true, true, false]);
    Ok(())
}

#[test]
fn a_replacement_keeps_every_script_beside_it() -> Result<(), &'static str> {
    let edits = TextEdits::new("Привет 👍 world", &[mark(7, 2, Some("今日 😀"))]).ok_or("edits")?;
    assert_eq!(edits.text(), "Привет 今日 😀 world");
    assert_eq!(edits.ranges, [Some(7..12)]);
    Ok(())
}
