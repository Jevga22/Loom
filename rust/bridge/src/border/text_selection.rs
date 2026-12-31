use super::*;
use loom_render::{Frame, selection_shape};
use std::ops::Range;

const BYTES: bool = false;
const UNITS: bool = true;

fn part(text: &str, offset: isize, utf16: bool, paragraph: bool) -> Option<Range<isize>> {
    let found = loom_shown_range(text.as_ptr(), text.len(), offset, utf16, paragraph);
    (found.start >= 0).then_some(found.start..found.end)
}

fn word(text: &str, offset: isize, utf16: bool) -> Option<Range<isize>> {
    part(text, offset, utf16, false)
}

fn paragraph(text: &str, offset: isize, utf16: bool) -> Range<isize> {
    part(text, offset, utf16, true).unwrap()
}

fn copy(text: &str, range: Range<isize>, utf16: bool) -> String {
    let answer = loom_shown_copy(text.as_ptr(), text.len(), range.start, range.end, utf16);
    assert_eq!(answer.state, DONE);
    let mut bytes = vec![0; answer.length];
    if answer.id != 0 {
        assert!(loom_bridge_read(answer.id, bytes.as_mut_ptr(), bytes.len()));
        assert!(loom_bridge_free(answer.id));
    }
    String::from_utf8(bytes).unwrap()
}

fn length(text: &str, utf16: bool) -> isize {
    (if utf16 { text.encode_utf16().count() } else { text.len() }) as isize
}

#[test]
fn a_word_is_the_same_at_every_position_in_both_encodings() {
    for shown in ["e\u{301}_Б9", "hello", "שלום", "!"] {
        let text = format!("before {shown} after");
        for utf16 in [UNITS, BYTES] {
            let whole = 7..7 + length(shown, utf16);
            for offset in whole.clone() {
                assert_eq!(word(&text, offset, utf16), Some(whole.clone()), "{shown} {offset}");
            }
            assert_eq!(copy(&text, whole, utf16), shown);
        }
    }
}

#[test]
fn a_word_of_a_text_without_spaces_is_the_one_of_the_dictionary() {
    crate::page::interaction::tests::install_field_host();
    let text = "(我们明天去北京)";
    for utf16 in [UNITS, BYTES] {
        let mut at = 1;
        for shown in ["我们", "明天", "去", "北京"] {
            let whole = at..at + length(shown, utf16);
            for offset in whole.clone() {
                assert_eq!(word(text, offset, utf16), Some(whole.clone()), "{shown} {offset}");
            }
            assert_eq!(copy(text, whole.clone(), utf16), shown);
            at = whole.end;
        }
    }
}

#[test]
fn ascii_letters_digits_and_three_marks_join_a_word() {
    for unit in 0..0x80_u8 {
        let mark = char::from(unit);
        let text = format!("a{mark}b");
        let wanted = if "_'.".contains(mark) || mark.is_ascii_alphanumeric() { 0..3 } else { 1..2 };
        for utf16 in [UNITS, BYTES] {
            assert_eq!(word(&text, 1, utf16), Some(wanted.clone()), "{unit}");
        }
    }
}

#[test]
fn a_mark_inside_a_word_keeps_it_whole() {
    for shown in ["don't", "It\u{2019}s", "3.14", "1,234.5", "example.com", "l\u{2019}e\u{301}t\u{e9}", "e\u{301}'a"] {
        let text = format!("({shown}).");
        for utf16 in [UNITS, BYTES] {
            let whole = 1..1 + length(shown, utf16);
            for offset in whole.clone() {
                assert_eq!(word(&text, offset, utf16), Some(whole.clone()), "{shown} {offset}");
            }
        }
    }
    for (text, offset, wanted) in [
        ("I don't know", 3, "don't"),
        ("I don't know", 5, "don't"),
        ("It\u{2019}s 3.14, or 1,234.5", 1, "It\u{2019}s"),
        ("Pi is 3.14, or 1,234.5", 7, "3.14"),
        ("Pi is 3.14, or 1,234.5", 16, "1,234.5"),
        ("see example.com.", 6, "example.com"),
        ("see example.com.", 15, "."),
        ("one,two 'three'", 1, "one"),
        ("one,two 'three'", 10, "three"),
        ("Wait...", 5, "."),
    ] {
        assert_eq!(copy(text, word(text, offset, BYTES).unwrap(), BYTES), wanted, "{text} {offset}");
    }
}

#[test]
fn a_mark_beside_a_word_is_not_part_of_it() {
    for (text, offset, wanted) in [
        ("one,two", 1, 0..3),
        ("one,two", 3, 3..4),
        ("'three'", 3, 1..6),
        ("'three'", 6, 6..7),
        ("Wait...", 5, 5..6),
        ("a.1", 1, 1..2),
    ] {
        for utf16 in [UNITS, BYTES] {
            assert_eq!(word(text, offset, utf16), Some(wanted.clone()), "{text} {offset}");
        }
    }
}

#[test]
fn a_word_keeps_an_emoji_whole_and_ends_with_the_text() {
    let text = "one,👩‍👧,two.";
    let emoji = 4..4 + length("👩‍👧", BYTES);
    for offset in emoji.clone() {
        assert_eq!(word(text, offset, BYTES), Some(emoji.clone()));
    }
    assert_eq!(word(text, 3, BYTES), Some(3..4));
    assert_eq!(word(" x🙂y\u{fffd} ", 3, BYTES), Some(1..10));
    assert_eq!(word(text, length(text, UNITS), UNITS), None);
    assert_eq!(word(text, -1, UNITS), None);
    assert_eq!(word("", 0, UNITS), None);
    assert_eq!(word("hello", isize::MAX, BYTES), Some(5..5));
    assert_eq!(word("", 3, BYTES), Some(0..0));
}

#[test]
fn a_paragraph_ends_at_a_line_feed_in_both_encodings() {
    let middle = "漢🙂\r";
    let text = format!("\n{middle}\nlast\n");
    for utf16 in [UNITS, BYTES] {
        let whole = 1..1 + length(middle, utf16);
        for offset in whole.clone() {
            assert_eq!(paragraph(&text, offset, utf16), whole);
        }
        assert_eq!(copy(&text, whole.clone(), utf16), middle);
        assert_eq!(paragraph(&text, 0, utf16), 1..1);
        assert_eq!(paragraph(&text, whole.end, utf16), whole.end + 1..whole.end + 1);
    }
    let end = length(&text, BYTES);
    assert_eq!(paragraph(&text, end, BYTES), end..end);
    assert_eq!(paragraph("", isize::MAX, UNITS), 0..0);
    assert_eq!(paragraph("a\u{2028}b", 2, BYTES), 0..5);
}

#[test]
fn the_corner_of_a_selection_is_a_quarter_of_its_line() {
    assert_eq!([20., 3., 0., f64::NAN].map(|height| selection_shape::radius(height)), [5., 0.75, 0., 0.]);
}

fn groups(rects: [Frame; 2]) -> Vec<Vec<Frame>> {
    let marks = selection_shape::groups(&rects, selection_shape::LINE_WIDTH);
    marks.chunk_by(|_, next| next.kind != 1).map(|group| group.iter().map(|mark| mark.rect).collect()).collect()
}

#[test]
fn overlapping_rows_share_one_group_and_separated_rows_do_not() {
    let first = Frame { x: 0., y: 0., width: 100., height: 10. };
    let next = |y| Frame { x: 10., y, width: 50., height: 10. };
    let joined = groups([first, next(8.)]);
    assert_eq!(joined.len(), 1);
    let edges: Vec<_> = joined[0].iter().map(|r| [r.y, r.y + r.height]).collect();
    assert_eq!(edges, [[0., 9.], [9., 18.]]);
    assert_eq!(groups([first, next(30.)]).len(), 2);
}
