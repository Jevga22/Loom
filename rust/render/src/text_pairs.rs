use loom_motion::letter_morph::MAX_LETTERS;
use loom_text_tools::{Kind, Pairs, Window, clusters, pairs as paired, pairs_in, window};
use std::ops::Range;

type Bytes = Range<usize>;

fn starts(text: &str, letters: &[Bytes]) -> Vec<usize> {
    let (mut byte, mut unit) = (0, 0);
    letters
        .iter()
        .map(|letter| {
            unit += text[byte..letter.start].encode_utf16().count();
            byte = letter.start;
            unit
        })
        .collect()
}

fn joined(found: &Pairs, [old, new]: [&str; 2], a: &[Bytes], b: &[Bytes]) -> Vec<Option<usize>> {
    let targets = starts(new, b);
    starts(old, a)
        .into_iter()
        .map(|unit| targets.binary_search(&found.get(unit)?).ok())
        .collect()
}

fn byte(text: &str, unit: usize) -> usize {
    let mut units = 0;
    text.chars()
        .take_while(|letter| {
            let is_before = units < unit;
            units += letter.len_utf16();
            is_before
        })
        .map(char::len_utf8)
        .sum()
}

pub fn pairs(old: &str, a: &[Bytes], new: &str, b: &[Bytes]) -> Vec<Option<usize>> {
    let [x, y] = [old, new].map(|text| text.encode_utf16().collect::<Vec<_>>());
    joined(&paired(&x, &y), [old, new], a, b)
}

pub fn is_space(letter: char) -> bool {
    loom_text_tools::kind(letter) == Kind::Space
}

pub fn trimmed(text: &str, bytes: Bytes) -> Bytes {
    let shown = &text[bytes.clone()];
    let rest = shown.trim_start_matches(is_space);
    let start = bytes.end - rest.len();
    start..start + rest.trim_end_matches(is_space).len()
}

pub fn letters(text: &str) -> Option<Vec<Bytes>> {
    if text.len() > MAX_LETTERS * 8 {
        return None;
    }
    let units: Vec<_> = text.encode_utf16().collect();
    letters_in(text, 0, &units, 0..units.len())
}

fn letters_in(text: &str, mut byte: usize, units: &[u16], within: Range<usize>) -> Option<Vec<Bytes>> {
    let mut chars = text[byte..].chars();
    let mut found = Vec::new();
    for (range, kind) in clusters(units, within) {
        let (start, mut left) = (byte, range.len());
        while left > 0 {
            let letter = chars.next()?;
            byte += letter.len_utf8();
            left = left.saturating_sub(letter.len_utf16());
        }
        if kind != Kind::Space {
            found.push(start..byte);
        }
    }
    (found.len() <= MAX_LETTERS).then_some(found)
}

pub struct Edit<'a> {
    texts: [&'a str; 2],
    units: [Vec<u16>; 2],
    window: Window,
    pub old: Bytes,
    pub new: Bytes,
}

impl<'a> Edit<'a> {
    pub fn new(old: &'a str, new: &'a str) -> Self {
        let units = [old, new].map(|text| text.encode_utf16().collect::<Vec<_>>());
        let window = window(&units[0], &units[1], true);
        let bytes = |text: &str, range: &Range<usize>| byte(text, range.start)..byte(text, range.end);
        Self {
            texts: [old, new],
            old: bytes(old, &window.old),
            new: bytes(new, &window.new),
            units,
            window,
        }
    }

    pub fn letters(&self) -> Option<[Vec<Bytes>; 2]> {
        if self.old.len().max(self.new.len()) > MAX_LETTERS * 8 {
            return None;
        }
        let [old, new] = self.texts;
        Some([
            letters_in(old, self.old.start, &self.units[0], self.window.old.clone())?,
            letters_in(new, self.new.start, &self.units[1], self.window.new.clone())?,
        ])
    }

    pub fn pairs(&self, a: &[Bytes], b: &[Bytes]) -> Vec<Option<usize>> {
        joined(&pairs_in(&self.units[0], &self.units[1], &self.window), self.texts, a, b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn links(a: &str, b: &str) -> Vec<Option<usize>> {
        pairs(a, &letters(a).unwrap(), b, &letters(b).unwrap())
    }

    #[test]
    fn matches_for_letter_motion() {
        assert!(links("Follow", "Following").into_iter().eq((0..6).map(Some)));
        assert!(links("Following", "Follow").into_iter().eq((0..6).map(Some).chain([None; 3])));
        assert_eq!(links("a", "a"), [Some(0)]);
        assert_eq!(links("ab cd ef", "xy cd uv"), [None, None, Some(2), Some(3), None, None]);
        assert_eq!(links("cd", "cd"), [Some(0), Some(1)]);
        assert_eq!(links("ab", "ab c"), [Some(0), Some(1)]);
        let same = "a".repeat(300);
        assert!(links(&same, &same).into_iter().eq((0..300).map(Some)));
    }

    #[test]
    fn text_morph_pairs_keep_edges_and_require_half_of_an_edited_word() {
        assert_eq!(links("125", "456"), [None, None, None]);
        assert_eq!(links("125", "12"), [Some(0), Some(1), None]);
        assert_eq!(links("125", "125 +30"), [Some(0), Some(1), Some(2)]);
        assert_eq!(links("a12b", "c12d"), [None, Some(1), Some(2), None]);
        assert_eq!(links("a ✦ b", "xyz ✦ uv"), [None, Some(3), None]);
        assert_eq!(links("Chats", "Connecting…"), [None, None, None, None, None]);
        assert_eq!(links("dogs", "penguins"), [None, None, None, None]);
        assert_eq!(links("Chats now", "Connecting now"), [None, None, None, None, None, Some(10), Some(11), Some(12)]);
    }

    #[test]
    fn letters_skip_spaces_and_count_whole_signs() {
        let text = "a \u{e9}\u{1f44d}\u{1f3fd}\u{431}";
        let bytes = letters(text).unwrap();
        assert_eq!(bytes, [0..1, 2..4, 4..12, 12..14]);
        assert_eq!(starts(text, &bytes), [0, 2, 3, 7]);
        let units: Vec<_> = text.encode_utf16().collect();
        let found = clusters(&units, 0..units.len());
        assert!(found.into_iter().map(|(range, _)| range).eq([0..1, 1..2, 2..3, 3..7, 7..8]));
        assert_eq!(letters("").unwrap(), []);
        assert_eq!(letters(" ").unwrap(), []);
        assert_eq!(letters(" \n").unwrap(), []);
        assert_eq!(letters(&"a".repeat(MAX_LETTERS)).unwrap().len(), MAX_LETTERS);
        assert!(letters(&"a".repeat(MAX_LETTERS + 1)).is_none());
    }

    #[test]
    fn a_letter_written_in_two_ways_is_the_same_letter() {
        let [old, new] = ["caf\u{e9}", "cafe\u{301} au"];
        let found = pairs(old, &letters(old).unwrap(), new, &letters(new).unwrap());
        assert_eq!(found, [Some(0), Some(1), Some(2), Some(3)]);
    }

    #[test]
    fn only_the_window_of_a_long_text_changes() {
        let side = "a".repeat(700);
        let [old, new] = ["one", "sixth"].map(|word| format!("{side} {word} {side}"));
        let edit = Edit::new(&old, &new);
        assert_eq!([edit.old.clone(), edit.new.clone()], [701..704, 701..706]);
        let [a, b] = edit.letters().unwrap();
        assert_eq!([a.len(), b.len()], [3, 5]);
        assert_eq!([a[0].clone(), b[4].clone()], [701..702, 705..706]);
        assert_eq!(edit.pairs(&a, &b), [None; 3]);
    }

    #[test]
    fn the_window_counts_bytes_behind_wide_letters() {
        let [old, new] = ["\u{1f44d}\u{431} one", "\u{1f44d}\u{431} two"];
        let edit = Edit::new(old, new);
        assert_eq!([&old[edit.old.clone()], &new[edit.new.clone()]], ["one", "two"]);
        let [a, b] = edit.letters().unwrap();
        let expected = vec![7..8, 8..9, 9..10];
        assert_eq!([a, b], [expected.clone(), expected]);
    }

    #[test]
    fn spaces_around_a_part_are_not_drawn() {
        let spaced = "\u{a0} hi \u{2003}";
        assert_eq!(&spaced[trimmed(spaced, 0..spaced.len())], "hi");
        assert_eq!(trimmed("\u{1}x\u{2}", 0..3), 0..3);
    }
}
