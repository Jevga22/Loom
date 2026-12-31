use super::*;
use crate::{DONE, REFUSED, find, free};

#[derive(Default)]
struct Packet(Output);

impl Packet {
    fn counts(mut self, counts: &[usize]) -> Self {
        for &count in counts {
            self.0.count(count);
        }
        self
    }

    fn numbers(mut self, numbers: &[f64]) -> Self {
        for &number in numbers {
            self.0.number(number);
        }
        self
    }

    fn flags(mut self, flags: &[bool]) -> Self {
        for &flag in flags {
            self.0.flag(flag);
        }
        self
    }

    fn text(mut self, text: &str) -> Self {
        self.0.count(text.len());
        self.0.0.extend(text.as_bytes());
        self
    }
}

const FONT: [f64; 7] = [10. / 0.62, 400., 15., -5., 0., -2., 1.];

fn state(range: Range<usize>, text: &str, width: f64) -> Packet {
    let units: Vec<_> = text.encode_utf16().collect();
    let mut packet = Packet::default().counts(&[range.start, range.end, units.len()]);
    for unit in &units {
        packet.0.0.extend(unit.to_le_bytes());
    }
    let mut packet = packet.counts(&[1]).text("").text("").text("").numbers(&FONT[..2]);
    packet = packet.counts(&[0]).flags(&[true]).numbers(&FONT[2..]);
    packet = packet.counts(&[1, 0]).numbers(&[0.]).flags(&[false; 6]).numbers(&[0.; 9]).flags(&[false]);
    packet = if units.is_empty() { packet.counts(&[0]) } else { packet.counts(&[1, units.len(), 0]) };
    packet.numbers(&[width, 0.]).flags(&[false]).counts(&[0]).flags(&[false])
}

fn typed(packet: Packet) -> Vec<u8> {
    packet.counts(&[0, 0]).numbers(&[1.]).flags(&[false, false]).counts(&[0]).0.0
}

pub(crate) fn opened(text: &str, width: f64) -> u64 {
    let id = open(0, &[]).id;
    read(lay(id, &typed(state(0..0, text, width))));
    id
}

fn read(answer: LoomBridgeAnswer) -> Vec<u8> {
    assert_eq!(answer.state, DONE);
    let bytes = find::<Vec<u8>>(answer.id).unwrap().to_vec();
    assert!(free(answer.id));
    bytes
}

fn text(id: u64) -> String {
    with(id, |kept: &Kept| {
        let editor = kept.0.lock().unwrap();
        editor.layout.text().string(0..editor.layout.text().len())
    })
    .unwrap()
}

fn speller() -> u64 {
    let id = crate::spelling::given(b"SET UTF-8\n", b"3\nhi\nthe\nworld\n").id;
    let letters: Vec<u16> = "the".encode_utf16().collect();
    find::<loom_spelling::Speller>(id).unwrap().settled(&letters, &loom_spelling::Turn::whole(&letters));
    id
}

fn stands(id: u64, token: u64, caret: usize, range: std::ops::Range<usize>) -> bool {
    loop {
        let bytes = read(correction(id, token, 0, caret, range.clone()));
        match u32::from_le_bytes(bytes[..4].try_into().unwrap()) {
            0 => std::thread::yield_now(),
            state => return state == 1,
        }
    }
}

#[test]
fn pending_corrections_and_marks_follow_the_live_editor() {
    let speller = speller();
    let id = opened("🦆\nteh, ", 100.);
    let first = completed(id, 8, true, speller);
    assert_eq!((first.start, first.length), (3, 3));
    assert_eq!(completed(id, 8, true, 0).token.id, 0);
    edit(id, |editor| editor.marks.checked(Span::new(0, 8), &[1, 3, 3, 0]));
    let live = open(id, &[]).id;
    read(lay(live, &typed(state(0..0, "🦆\nteh, wo", 100.))));
    assert_eq!(mark(live, 6).spelling, Span::new(3, 3));
    assert_eq!(mark(id, 6).spelling, Span::default());
    let waiting = completed(live, 10, false, speller);
    assert_eq!((waiting.start, waiting.length), (3, 3));
    assert!(stands(live, waiting.token.id, 10, 3..6));
    assert_eq!(completed(live, 10, false, speller).token.id, 0);
    assert!(!stands(live, waiting.token.id, 6, 3..6));
    read(lay(live, &typed(state(6..7, "!", 100.))));
    assert!(!stands(live, waiting.token.id, 10, 3..6));
    read(lay(live, &typed(state(6..7, ",", 100.))));
    assert!(stands(live, first.token.id, 10, 3..6));
    corrected(live, first.token.id, 3..6);
    assert_eq!(completed(live, 8, true, speller).token.id, 0);
    edit(live, |editor| editor.corrections.forget_places());
    assert_eq!(completed(live, 8, true, speller).token.id, 0);
    for handle in [first.token.id, waiting.token.id, live, id, speller] { assert!(free(handle)) }
}

#[test]
fn a_late_correction_requires_the_same_utf16_context_through_the_space() {
    let speller = speller();
    let id = opened("Hi. Wrold,  ", 100.);
    let place = completed(id, 11, true, speller);
    assert_eq!((place.start, place.length), (4, 5));
    assert_eq!(completed(id, 12, true, speller).token.id, 0);
    assert!(!stands(id, place.token.id, 10, 4..9));
    assert!(stands(id, place.token.id, 12, 4..9));
    for (range, replacement) in [(2..3, ","), (2..3, "."), (10..11, "\t")] {
        read(lay(id, &typed(state(range, replacement, 100.))));
        assert_eq!(stands(id, place.token.id, 12, 4..9), replacement == ".");
    }
    assert!(free(place.token.id) && free(id));
    let id = opened(&("x".repeat(605) + " teh "), 100.);
    let place = completed(id, 610, true, speller);
    assert_eq!((place.start, place.length), (606, 3));
    for (at, still) in [(0, true), (9, true), (10, false)] {
        read(lay(id, &typed(state(at..at + 1, "z", 100.))));
        assert_eq!(stands(id, place.token.id, 610, 606..609), still);
    }
    assert!(free(place.token.id) && free(id) && free(speller));
}

#[test]
fn the_words_of_a_checked_part_are_rows_at_their_places_in_the_text() {
    let speller = speller();
    let id = opened("the\nwrold the wrold", 200.);
    let (mut rows, pending) = checked(id, speller, Span::new(4, 15), None).unwrap();
    assert!(!pending);
    assert_eq!(rows, [1, 0, 4, 5, 1, 0, 14, 5]);
    assert_eq!(text_checking::classify(&mut rows, None, 19).0, 2);
    assert_eq!(rows, [1, 4, 5, 0, 1, 14, 5, 0]);
    let (mut rows, _) = checked(id, speller, Span::new(4, 15), Some(19)).unwrap();
    assert_eq!(text_checking::classify(&mut rows, Some(19), 19), (1, Some(Span::new(14, 5))));
    assert!(checked(id, 0, Span::new(0, 3), None).is_none());
    assert_eq!(checked(id, speller, Span::default(), None), Some((vec![], false)));
    let loading = crate::spelling::given(b"SET UTF-8\n", b"1\nthe\n").id;
    let turn = |letters| loom_spelling::Turn::whole(letters);
    let letters: Vec<u16> = "wrold".encode_utf16().collect();
    find::<loom_spelling::Speller>(loading).unwrap().check(&letters, &turn(&letters));
    assert_eq!(checked(id, loading, Span::default(), None), Some((vec![], true)));
    find::<loom_spelling::Speller>(loading).unwrap().run();
    assert_eq!(checked(id, loading, Span::default(), None), Some((vec![], false)));
    assert!(free(loading));
    assert!(free(id) && free(speller));
}

#[test]
fn a_change_answers_with_the_places_of_the_text() {
    let id = opened("abcdef\n", 40.);
    let bytes = read(lay(id, &typed(state(1..3, "X", 40.))));
    assert_eq!(text(id), "aXdef\n");
    let mut answer = Input(&bytes);
    let used = answer.some(Input::frame).unwrap().unwrap();
    assert_eq!((used.x, used.y, used.width, used.height), (0., 0., 40., 60.));
    let empty = answer.frame().unwrap();
    assert_eq!((empty.y, empty.height), (40., 20.));
    assert_eq!(answer.number(), Some(20.));
    assert_eq!(answer.list(|_| Some(())), Some(vec![]));
    assert_eq!(answer.flag(), Some(false));
    assert_eq!(answer.list(|_| Some(())), Some(vec![]));
    assert_eq!(answer.end(()), Some(()));
}

#[test]
fn a_text_brings_the_rules_of_its_lines() {
    let id = opened("", 40.);
    let mut packet = state(0..0, "ab\ncdefgh\n", 40.);
    packet.0.0.pop();
    packet = packet
        .flags(&[true])
        .numbers(&[0., 0., 0., 0., 5., -5., 3., 4., 10., -10., 0., 0.]);
    let bytes = read(lay(id, &typed(packet.counts(&[1, 3, 10]))));
    let mut answer = Input(&bytes);
    let used = answer.some(Input::frame).unwrap().unwrap();
    assert_eq!(
        (used.x, used.y, used.width, used.height),
        (0., 0., 40., 87.)
    );
    let empty = answer.frame().unwrap();
    assert_eq!((empty.x, empty.y, empty.width), (0., 67., 40.));
    assert_eq!(answer.number(), Some(20.));
    assert_eq!(answer.list(|_| Some(())), Some(vec![]));
    assert_eq!(answer.flag(), Some(false));
    assert_eq!(answer.list(|_| Some(())), Some(vec![]));
    assert_eq!(answer.end(()), Some(()));
    let request = Packet::default().counts(&[0, 10]).flags(&[false]);
    let bytes = read(frames(id, &request.0.0));
    let mut answer = Input(&bytes);
    (
        answer.frame().unwrap(),
        answer.flag().unwrap(),
        answer.frame().unwrap(),
    );
    let lines = answer.list(|answer| {
        let (row, rect) = (answer.range()?, answer.frame()?);
        (
            answer.frame()?,
            answer.number()?,
            answer.range()?,
            answer.point()?,
        );
        answer.list(Input::range)?;
        Some((row, [rect.x, rect.y, rect.width, rect.height]))
    });
    assert_eq!(
        lines.unwrap(),
        [
            (0..3, [0., 0., 40., 20.]),
            (3..6, [5., 20., 35., 23.]),
            (6..10, [10., 43., 30., 24.])
        ]
    );
    answer.list(Input::frame).unwrap();
    assert_eq!(answer.end(()), Some(()));
    let picture = request.numbers(&[0., 0., 40., 87., 2.]).flags(&[false]);
    let reply = read(frames(id, &picture.0.0));
    let mut placed = Input(reply.strip_prefix(bytes.as_slice()).unwrap());
    assert_eq!(placed.count(), Some(0));
    let runs = placed.list(|input| Some((input.range()?, input.point()?.x, input.flag()?)));
    assert_eq!(
        runs.unwrap(),
        [(0..2, 0., false), (3..6, 5., false), (6..9, 10., false)]
    );
    assert_eq!(placed.count(), Some(0));
    assert_eq!(placed.end(()), Some(()));
}

#[test]
fn a_broken_packet_changes_nothing() {
    let id = opened("abc", 40.);
    let whole = typed(state(0..3, "x", 40.));
    for end in 0..whole.len() {
        assert_eq!(lay(id, &whole[..end]).state, REFUSED, "{end}");
    }
    assert_eq!(lay(id, &[&whole[..], &[0]].concat()).state, REFUSED);
    assert_eq!(lay(id, &typed(state(0..4, "x", 40.))).state, REFUSED);
    assert_eq!(lay(id, &typed(state(0..3, "x", f64::NAN))).state, REFUSED);
    assert_eq!(text(id), "abc");
    assert_eq!(lay(0, &whole).state, REFUSED);
    read(lay(id, &whole));
    assert_eq!(text(id), "x");
}

#[test]
fn a_key_moves_the_caret_or_names_what_it_erases() {
    let id = opened("ab cd\nef", 200.);
    let ask = |name: &str, anchor, head, height| {
        target(id, name, Pose { anchor, head, ..Pose::default() }, height, false, false, Words::Cuts(&[]))
    };
    let move_of = |name: &str, anchor, head| {
        ask(name, anchor, head, Some(100.)).map(|p| ((p.anchor, p.head, p.upstream), p.has_goal))
    };
    let deletion_of = |name: &str, anchor, head| {
        ask(name, anchor, head, None).map(|p| p.anchor..p.head)
    };
    assert_eq!(move_of("moveRight:", 1, 1), Some(((2, 2, false), false)));
    assert_eq!(move_of("moveDown:", 1, 1), Some(((7, 7, false), true)));
    assert_eq!(move_of("moveToEndOfLineAndModifySelection:", 1, 1), Some(((1, 5, false), false)));
    assert_eq!(deletion_of("deleteBackward:", 2, 2), Some(1..2));
    assert_eq!(deletion_of("deleteToEndOfLine:", 1, 1), Some(1..5));
    for other in ["deleteBackward:", "insertNewline:"] {
        assert_eq!(move_of(other, 1, 1), None);
    }
    for other in ["moveRight:", "insertNewline:"] {
        assert_eq!(deletion_of(other, 1, 1), None);
    }
    assert_eq!(move_of("moveRight:", 9, 9), None);
    assert_eq!(deletion_of("deleteBackward:", 9, 9), None);
    let down = ask("moveDown:", 1, 1, Some(100.)).unwrap();
    let up = target(id, "moveUp:", down, Some(100.), false, false, Words::Cuts(&[])).unwrap();
    assert_eq!((up.anchor, up.head, up.has_goal), (1, 1, true));
    assert_eq!(target(id, "moveUp:", down, Some(f64::NAN), false, false, Words::Cuts(&[])), None);
    assert_eq!(target(id, "moveUp:", Pose { x: f64::NAN, ..down }, Some(100.), false, false, Words::Cuts(&[])), None);
    assert_eq!(target(id, "deleteWordBackward:", down, None, false, true, Words::Edges(0..9)), None);
}

#[test]
fn a_point_and_a_range_have_places() {
    let id = opened("abcdefgh\nab", 40.);
    assert_eq!(hit(0, 27., 25.), Hit::default());
    assert_eq!(hit(id, f64::NAN, 25.), Hit::default());
    assert_eq!(hit(id, 27., f64::INFINITY), Hit::default());
    assert_eq!(hit(id, 27., 25.), Hit { index: 7, character: 6, letter: 6, nearest: 7, upstream: false });
    let bytes = read(frames(id, &Packet::default().counts(&[2, 10]).flags(&[false]).0.0));
    let mut answer = Input(&bytes);
    let caret = answer.frame().unwrap();
    assert_eq!((caret.x, caret.y, caret.width, caret.height), (20., 0., 1., 20.));
    assert_eq!(answer.flag(), Some(false));
    assert_eq!(answer.frame().unwrap().width, 0.);
    let lines = answer.list(|answer| {
        let row = answer.range()?;
        (answer.frame()?, answer.frame()?);
        assert_eq!(answer.number()? % 20., 15.);
        let part = answer.range()?;
        let place = (answer.number()?, answer.number()?);
        answer.list(Input::range)?;
        Some((row, part, place))
    });
    assert_eq!(
        lines.unwrap(),
        [(0..4, 2..4, (20., 20.)), (4..9, 4..9, (0., 40.)), (9..11, 9..10, (0., 10.))]
    );
    let bands = answer.list(Input::frame).unwrap();
    let bands: Vec<_> = bands.iter().map(|band| (band.x, band.y, band.width)).collect();
    assert_eq!(bands, [(20., 0., 20.), (0., 20., 40.), (0., 40., 10.)]);
    assert_eq!(answer.end(()), Some(()));
    assert_eq!(frames(id, &Packet::default().counts(&[2, 12]).flags(&[false]).0.0).state, REFUSED);
}

#[test]
fn lines_given_by_the_mac_are_used_as_they_are() {
    let id = open(0, &[]).id;
    let mut packet = state(0..0, "ab\u{5d0}\n", 90.).counts(&[0, 0]).numbers(&[1.]);
    packet = packet.flags(&[true]).numbers(&[17., 18.]).flags(&[true]);
    packet = packet.numbers(&[0., 0., 33., 36.]).numbers(&[0., 21., 90., 15.]).counts(&[1, 0, 4]);
    packet = packet.numbers(&[0., 0., 90., 21., 5., 0., 33., 21., 16.]).counts(&[4]);
    for (at, left, right, rtl) in [(0, 5., 12., false), (1, 12., 20., false), (2, 20., 33., true), (3, 33., 90., false)] {
        packet = packet.counts(&[at, at + 1]).numbers(&[left, right]).flags(&[rtl]);
    }
    packet = packet.counts(&[4]);
    for (at, x) in [(0, 5.), (1, 12.), (2, 33.), (3, 20.)] {
        packet = packet.counts(&[at]).numbers(&[x]);
    }
    let bytes = read(lay(id, &packet.counts(&[1, 2, 3, 0]).0.0));
    let mut answer = Input(&bytes);
    assert_eq!(answer.some(Input::frame).unwrap().unwrap().height, 36.);
    assert_eq!(answer.frame().unwrap().y, 21.);
    assert_eq!(answer.number(), Some(17.));
    let caret = |at: usize| {
        let bytes = read(frames(id, &Packet::default().counts(&[at, at]).flags(&[false]).0.0));
        let frame = Input(&bytes).frame().unwrap();
        (frame.x, frame.y, frame.height)
    };
    assert_eq!([caret(1), caret(2), caret(3)], [(12., 0., 21.), (33., 0., 21.), (20., 0., 21.)]);
    assert_eq!(caret(4), (0., 21., 17.));
    assert_eq!(hit(id, 22., 3.).index, 3);
}

#[test]
fn typing_request_checks_the_paragraph_up_to_the_caret() {
    let text = "one two\nthree 👍 four\n";
    let id = opened(text, 200.);
    assert_eq!(typed_range(id, 0), Span::default());
    assert_eq!(typed_range(id, 3), Span::new(0, 3));
    assert_eq!(typed_range(id, 8), Span::new(0, 8));
    assert_eq!(typed_range(id, 16), Span::new(8, 8));
    assert_eq!(typed_range(id, text.encode_utf16().count()), Span::new(8, text.encode_utf16().count() as isize - 8));
    assert!(free(id));
    let empty = opened("", 200.);
    assert_eq!(typed_range(empty, 0), Span::default());
    assert!(free(empty));
}

#[test]
fn underlines_and_inks_follow_edits_and_snapshots_in_the_editor() {
    let id = opened("abcdef", 200.);
    let mut marks = state(0..0, "", 200.).counts(&[0, 0]).numbers(&[1.]).flags(&[false, false]).counts(&[3]);
    marks.0.0.push(1);
    marks = marks.counts(&[1, 5]);
    marks.0.0.push(2);
    marks = marks.counts(&[2, 3]);
    marks.0.0.push(3);
    marks = marks.counts(&[0, 6]).flags(&[true]).numbers(&[1., 0., 0., 1.]);
    let bytes = read(lay(id, &marks.0.0));
    let mut answer = Input(&bytes);
    answer.some(Input::frame).unwrap();
    answer.frame().unwrap();
    answer.number().unwrap();
    answer.list(|_| Some(())).unwrap();
    assert_eq!(answer.flag(), Some(true));
    let underlines = answer.list(|input| Some((input.range()?, input.flag()?))).unwrap();
    assert_eq!(underlines, [(1..2, false), (2..3, true), (3..5, false)]);
    let live = open(id, &[]).id;
    let mut shifted = state(0..0, "abXYef", 200.).counts(&[0, 0]).numbers(&[1.]).flags(&[false, false]).counts(&[2]);
    shifted.0.0.push(4);
    shifted = shifted.counts(&[2, 4, 2]);
    shifted.0.0.push(3);
    shifted = shifted.counts(&[0, 2]).flags(&[false]);
    read(lay(live, &shifted.0.0));
    assert_eq!(edit(id, |e| e.underlines.runs().to_vec()), [(1..2, Underline::Marked), (2..3, Underline::Clause), (3..5, Underline::Marked)]);
    assert_eq!(edit(live, |e| e.underlines.runs().to_vec()), [(1..2, Underline::Marked), (4..5, Underline::Marked)]);
    assert_eq!(edit(id, |e| e.inks.runs().to_vec()), [(0..6, [1., 0., 0., 1.])]);
    assert_eq!(edit(live, |e| e.inks.runs().to_vec()), [(4..6, [1., 0., 0., 1.])]);
    assert_eq!(edit(live, |e| e.shown_marks(Some(1..5))), (vec![(1..2, Underline::Marked), (4..5, Underline::Marked)], vec![(0..1, [0., 0., 0., 0.]), (4..5, [1., 0., 0., 1.]), (5..6, [0., 0., 0., 0.])]));
    assert!(free(live) && free(id));
}
