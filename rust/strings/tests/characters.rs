use loom_strings::{character_length, characters, splits_between};

fn check(parts: &[&str]) {
    assert_eq!(characters(&parts.concat()).collect::<Vec<_>>(), parts);
}

#[test]
fn a_letter_keeps_its_marks() {
    check(&["e\u{301}", "x"]);
    check(&["น้ำ", "ใ", "จ"]);
    check(&["বাং", "লা"]);
    check(&["த", "மி", "ழ்"]);
    check(&["\u{304b}\u{3099}", "\u{304b}"]);
}

#[test]
fn letters_of_a_syllable_are_one() {
    check(&["\u{1100}\u{1161}\u{11a8}", "\u{1100}\u{1161}"]);
    check(&["\u{ac00}\u{11a8}", "\u{ac01}", "\u{1100}\u{ac00}"]);
    check(&["\u{ac01}", "\u{1161}"]);
}

#[test]
fn decomposed_kirat_rai_vowels_stay_one_character() {
    for vowel in ["\u{16d67}\u{16d67}", "\u{16d63}\u{16d67}", "\u{16d69}\u{16d67}", "\u{16d63}\u{16d67}\u{16d67}"] {
        check(&["a", vowel, "b"]);
        assert_eq!(character_length(&format!("{vowel}b")), vowel.len());
    }
    for vowel in ['\u{16d63}', '\u{16d67}', '\u{16d68}', '\u{16d69}', '\u{16d6a}'] {
        assert!(!splits_between(vowel, '\u{16d67}'));
    }
    check(&["\u{16d66}", "\u{16d67}", "\u{16d6b}"]);
}

#[test]
fn a_linker_joins_two_consonants() {
    check(&["क्ष", "त्रि", "य"]);
    check(&["क\u{94d}\u{200d}ष", "क\u{94d}\u{200c}", "ष"]);
    check(&["का\u{94d}", "क"]);
    check(&["\u{1000}\u{1039}\u{1000}"]);
}

#[test]
fn all_unicode_17_conjunct_linkers_join_consonants() {
    for (first, linker, last) in [
        ('क', '\u{094d}', 'ष'), ('ক', '\u{09cd}', 'ষ'), ('ક', '\u{0acd}', 'ષ'),
        ('କ', '\u{0b4d}', 'ଷ'), ('క', '\u{0c4d}', 'ష'), ('ക', '\u{0d4d}', 'ഷ'),
        ('မ', '\u{1039}', 'ဘ'), ('ស', '\u{17d2}', 'ត'), ('ᩔ', '\u{1a60}', 'ᩓ'),
        ('ᬲ', '\u{1b44}', 'ᬯ'), ('ᮮ', '\u{1bab}', 'ᮯ'), ('ꦲ', '\u{a9c0}', 'ꦱ'),
        ('ꫪ', '\u{aaf6}', 'ꫩ'), ('𐨵', '\u{10a3f}', '𐨴'), ('𑄦', '\u{11133}', '𑄥'),
        ('𑎵', '\u{113d0}', '𑎴'), ('𑤯', '\u{1193e}', '𑤮'), ('𑩐', '\u{11a47}', '𑨲'),
        ('𑪃', '\u{11a99}', '𑪂'), ('𑼳', '\u{11f42}', '𑼲'),
    ] {
        for joiner in ["", "\u{0301}", "\u{200d}"] {
            let conjunct = format!("{first}{linker}{joiner}{last}");
            check(&[&conjunct, "x"]);
            assert_eq!(character_length(&format!("{conjunct}x")), conjunct.len());
        }
        let separated = format!("{first}{linker}\u{200c}");
        check(&[&separated, &last.to_string()]);
        let no_linker = format!("{first}\u{0301}");
        check(&[&no_linker, &last.to_string()]);
        let no_consonant = format!("a{linker}");
        check(&[&no_consonant, &last.to_string()]);
    }
}

#[test]
fn conjuncts_can_contain_multiple_linkers() {
    check(&["င\u{103a}\u{1039}ထ\u{1039}ထ"]);
    check(&["ស\u{17d2}ត\u{17d2}រ\u{17b8}"]);
    check(&["ᬲ\u{1b44}ᬢ\u{1b44}ᬬ", "ᬲ\u{1b44}ᬢ\u{1b38}"]);
}

#[test]
fn pictures_join_and_flags_go_in_pairs() {
    check(&["👩\u{200d}👩\u{200d}👧", "👍🏽", "❤\u{fe0f}"]);
    check(&["👩\u{200d}\u{200d}", "👧"]);
    check(&["👩\u{200d}", "a"]);
    check(&["🇷🇺", "🇮🇹", "🇫"]);
    check(&["🇷\u{301}", "🇺"]);
}

#[test]
fn pieces_side_by_side_count_as_in_swift() {
    let pieces = ["a", " ", "\r", "\n", "e\u{301}", "\u{301}", "\u{200d}", "👩", "🏽", "💻", "👩🏽\u{200d}💻", "🇫", "🇫🇮"];
    // `(start + piece).count` in Swift 6.4.4 on Linux: a row per start, a digit per piece.
    let starts = pieces.into_iter().chain(["👩\u{200d}", "🇫🇮🇫"]);
    let counts = [
        "2222211212222", "2222211212222", "2221222222222", "2222222222222", "2222211212222",
        "2222211212222", "2222211212222", "2222211212222", "2222211212222", "2222211212222",
        "2222211212222", "2222211212212", "2222211212222", "2222211111122", "3333322323323",
    ];
    for (start, counts) in starts.zip(counts) {
        for (piece, count) in pieces.into_iter().zip(counts.bytes()) {
            let text = format!("{start}{piece}");
            assert_eq!(characters(&text).count(), usize::from(count - b'0'), "{text:?}");
        }
    }
}

#[test]
fn controls_stand_alone() {
    check(&["a", "\r\n", "\n", "\r", "\u{301}"]);
    check(&["a", "\u{200e}", "\u{301}"]);
    check(&["\u{600}1", "\u{ad}"]);
    check(&[]);
}

#[test]
fn letters_that_always_split_split_in_every_text() {
    let letters = [
        'a', '\r', '\n', 'й', '\u{301}', '\u{200d}', '👩', '🇷', '\u{1100}', '\u{1161}', '가', '각', '\u{11a8}', 'क',
        '\u{94d}', 'ា', '\u{600}',
    ];
    for before in letters {
        for after in letters {
            for start in ["", "a", "🇷", "क\u{94d}", "👩\u{200d}"] {
                let text = format!("{start}{before}{after}");
                let edge = text.len() - after.len_utf8();
                let mut end = 0;
                let has_edge = characters(&text).any(|character| {
                    end += character.len();
                    end == edge
                });
                assert!(!splits_between(before, after) || has_edge, "{text:?}");
            }
        }
    }
    for (before, after) in [
        ('м', 'и'),
        ('각', '가'),
        ('a', ' '),
        ('т', '\n'),
        ('\n', 'м'),
        ('\r', 'a'),
        ('|', '👋'),
        ('👋', ' '),
        ('©', '2'),
        ('\u{947}', ' '),
        ('न', 'म'),
        (' ', 'द'),
        ('\u{200e}', '\u{301}'),
    ] {
        assert!(splits_between(before, after), "{before:?} {after:?}");
    }
}
