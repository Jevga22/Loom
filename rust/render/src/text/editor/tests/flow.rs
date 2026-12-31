//! What `PortableTextFlowTests` of the app asks of the text inside a block, asked of its layout.

use super::*;
use loom_text_tools::composed_sequence;

const HEBREW: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";

fn stems(laid: &mut Layout) -> Vec<f64> {
    (0..=laid.text().len()).map(|at| laid.stem(at).x).collect()
}

#[test]
fn lines_cover_the_text_and_stand_on_each_other() {
    let text = "Several words that wrap in a narrow column\nshort\n\nend\n";
    let mut laid = plain(text, width("Several words"));
    let rows = rows(&mut laid);
    assert!(rows.len() > 5);
    assert_eq!(pieces(&mut laid).concat(), text);
    let mut starts: Vec<_> = rows
        .iter()
        .map(|row| laid.text().paragraph(row.range.start).0)
        .collect();
    starts.dedup();
    assert_eq!(starts, [0, 43, 49, 50]);
    for pair in rows.windows(2) {
        near(bottom(&pair[0].used), pair[1].used.y);
    }
    let whole = 0..laid.text().len();
    let segments = laid.segments(&whole);
    assert_eq!(segments.len(), rows.len());
    for segment in segments
        .iter()
        .filter(|segment| segment.row.used.width > 0.)
    {
        let used = segment.row.used;
        assert!(used.y < segment.baseline && segment.baseline < bottom(&used));
    }
    assert!(bottom(&laid.used().unwrap()) > bottom(&rows.last().unwrap().used));
}

#[test]
fn a_point_finds_its_character_in_every_line() {
    let hebrew = format!("{HEBREW} \u{5e2}\u{5d5}\u{5dc}\u{5dd}");
    let samples = [
        ("Hello wide world of words", "Hello wide ", 3),
        (&hebrew, HEBREW, 2),
        (
            "a\u{1f468}\u{200d}\u{1f469}b",
            "a\u{1f468}\u{200d}\u{1f469}b",
            1,
        ),
    ];
    for (text, line, count) in samples {
        let mut laid = plain(text, width(line) + 1.);
        assert_eq!(rows(&mut laid).len(), count, "{text}");
        let mut at = 0;
        while at < laid.text().len() {
            let letter = composed_sequence(laid.text().units(), at);
            let place = laid.frame(&letter).unwrap();
            if place.width > 1. {
                let hit = laid.pick(Point {
                    x: place.x + place.width / 2.,
                    y: place.y + place.height / 2.,
                });
                assert_eq!(hit.letter, letter.start, "{text}");
                assert!((letter.start..=letter.end).contains(&hit.nearest), "{text}");
            }
            at = letter.end;
        }
    }
}

#[test]
fn a_right_to_left_text_starts_at_the_right_edge() {
    let mut laid = styled(HEBREW, 200., 0., |style| style.alignment = Edge::Right);
    let places = stems(&mut laid);
    near(places[0], 200.);
    assert!(places.is_sorted_by(|one, next| one > next), "{places:?}");
}

#[test]
fn the_caret_stands_after_a_wrap_and_after_a_line_break() {
    let word = plain("abc ", 200.).frame(&(0..4)).unwrap().width;
    let mut laid = plain("abc def\nghi\n", word + 4.);
    let lines = rows(&mut laid);
    assert!(lines.len() > 2);
    near(laid.stem(4).y, lines[1].used.y);
    near(laid.stem(7).y, lines[1].used.y);
    assert!(laid.stem(7).x > laid.stem(6).x);
    near(laid.stem(12).x, 0.);
    assert!(laid.stem(12).y > laid.stem(11).y);
}

#[test]
fn mixed_directions_keep_one_caret_for_every_place() {
    let places = stems(&mut plain(&format!("abc {HEBREW} def"), 300.));
    assert!(
        places[..3].is_sorted_by(|one, next| one < next),
        "{places:?}"
    );
    assert!(
        places[5..8].is_sorted_by(|one, next| one > next),
        "{places:?}"
    );
    assert!(
        places[..12].iter().all(|place| *place < places[12]),
        "{places:?}"
    );
}

#[test]
fn a_point_beside_a_mixed_line_finds_the_letter_at_that_edge() {
    let mut laid = plain(&format!("abc {HEBREW}"), 300.);
    let used = laid.line(0).used;
    let mut nearest = |x| laid.pick(Point { x, y: 5. }).nearest;
    assert_eq!(nearest(right(&used) + 90.), 4);
    assert_eq!(nearest(used.x - 90.), 0);
}
