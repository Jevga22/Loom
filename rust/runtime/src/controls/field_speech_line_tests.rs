use super::*;
use crate::controls::field_geometry::{Line, Placement};
use std::ops::RangeInclusive;

struct Monospace<'a> {
    lines: &'a [Line],
    prefix: usize,
    text: &'a str,
}

impl ShapedField for Monospace<'_> {
    fn glyph_x(&self, line: usize, byte: usize) -> f64 {
        let start = self.lines[line].start;
        let label = ["@".repeat(self.prefix), self.text.to_owned()].concat();
        label
            .get(start..byte)
            .map_or(byte - start, |part| part.chars().count()) as f64
            * 10.
    }
    fn byte_at(&self, _: usize, _: f64) -> usize {
        unreachable!()
    }
    fn extents(&self, line: usize, bytes: Range<usize>, mut emit: impl FnMut(RangeInclusive<f64>)) {
        emit(self.glyph_x(line, bytes.start)..=self.glyph_x(line, bytes.end));
    }
}

fn line(start: usize, end: usize, index: usize) -> Line {
    Line {
        start,
        end,
        lead: 0.,
        baseline: 8. + 10. * index as f64,
    }
}

fn told<R>(
    edit: &TextEdit,
    lines: &[Line],
    prefix: usize,
    spot: Option<usize>,
    look: impl FnOnce(FieldSpeech, &FieldLayout<'_, Monospace<'_>>) -> R,
) -> R {
    let area = Frame {
        x: 10.,
        y: 0.,
        width: 300.,
        height: 60.,
    };
    let shape = Monospace {
        lines,
        prefix,
        text: edit.text(),
    };
    let layout = FieldLayout {
        edit,
        bytes: FieldBytes::Plain { prefix },
        shape: &shape,
        lines,
        placement: Placement {
            area,
            clip: area,
            left: area.x,
            top: 0.,
            hang: 0.,
            text_width: 300.,
            overflow: 0.,
        },
        ascent: 8.,
        descent: 2.,
        hint_at_end: false,
        wraps: edit.multiline,
        spot: spot.map(|line| FieldSpot {
            offset: edit.caret(),
            line,
            at_glyph: false,
        }),
    };
    look(layout.speech(true, |_| Vec::new()).unwrap(), &layout)
}

fn texts(speech: &FieldSpeech, text: &str) -> Vec<String> {
    speech
        .runs
        .runs()
        .map(|run| text[run.bytes].to_owned())
        .collect()
}

#[test]
fn the_places_of_characters_stand_side_by_side_where_the_caret_goes() {
    let mut edit = TextEdit::new("one 👍🏽", 0, false);
    edit.select(8, 1);
    told(
        &edit,
        &[line(0, "one 👍🏽".len(), 0)],
        0,
        None,
        |speech, layout| {
            let spoken = speech.lines[0].as_ref().unwrap();
            assert_eq!(spoken.characters.len(), 5);
            for pair in spoken.characters.windows(2) {
                assert_eq!(pair[0].x + pair[0].width, pair[1].x);
            }
            assert_eq!(
                spoken.frame.x + spoken.characters[1].x,
                layout.caret(1, None).x
            );
            assert_eq!(
                spoken
                    .characters
                    .iter()
                    .map(|character| character.width)
                    .sum::<f64>(),
                spoken.frame.width
            );
        },
    );
}

#[test]
fn the_places_of_characters_leave_out_the_affixes() {
    let edit = TextEdit::new("news", 0, false);
    told(
        &edit,
        &[line(0, "@newsbot".len(), 0)],
        1,
        None,
        |speech, layout| {
            let spoken = speech.lines[0].as_ref().unwrap();
            assert_eq!(spoken.characters.len(), 4);
            for (index, character) in spoken.characters.iter().enumerate() {
                assert_eq!(spoken.frame.x + character.x, layout.caret(index, None).x);
                assert_eq!(
                    character.width,
                    layout.caret(index + 1, None).x - layout.caret(index, None).x
                );
            }
        },
    );
}

#[test]
fn a_prefix_of_two_lines_stands_before_the_lines_of_the_text() {
    let prefix = "名\n@".len();
    let edit = TextEdit::new("ab\ncd", 0, true);
    told(
        &edit,
        &[
            line(0, 4, 0),
            line(4, prefix + 3, 1),
            line(prefix + 3, prefix + 5, 2),
        ],
        prefix,
        None,
        |speech, _| {
            assert_eq!(
                texts(&speech, "ab\ncd"),
                ["", "ab\n", "cd"]
                    .into_iter()
                    .filter(|run| !run.is_empty())
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                speech.runs.runs().map(|run| run.line).collect::<Vec<_>>(),
                [1, 2]
            );
        },
    );
}

#[test]
fn wrapped_lines_and_breaks_are_runs_of_their_lines() {
    let text = "one two three four five six\n\nend\n";
    let starts = [0, 8, 19, 28, 29, 33];
    let ends = [8, 19, 28, 29, 33, 33];
    let lines: Vec<_> = (0..6).map(|i| line(starts[i], ends[i], i)).collect();
    let mut edit = TextEdit::new(text, 0, true);
    let wrap = 8;
    edit.select(0, 0);
    told(&edit, &lines, 0, None, |speech, _| {
        let made = texts(&speech, text);
        assert_eq!(made.concat(), text);
        assert!(made.len() > 5);
        assert_eq!(&made[made.len() - 3..], ["\n", "end\n", ""]);
        assert_eq!(
            speech.runs.runs().map(|run| run.line).collect::<Vec<_>>(),
            (0..made.len()).collect::<Vec<_>>()
        );
        assert!(speech.runs.runs().all(|run| !run.joins_previous));
        let tops: Vec<_> = speech
            .lines
            .iter()
            .flatten()
            .map(|line| line.frame.y)
            .collect();
        assert!(tops.windows(2).all(|pair| pair[0] < pair[1]));
    });
    edit.select(wrap, wrap);
    for (spot, expected) in [
        (
            0,
            Position {
                run: 0,
                character: wrap,
            },
        ),
        (
            1,
            Position {
                run: 1,
                character: 0,
            },
        ),
    ] {
        told(&edit, &lines, 0, Some(spot), |speech, _| {
            assert_eq!(speech.selection.unwrap().caret, expected)
        });
    }
    edit.select(edit.length(), edit.length());
    told(&edit, &lines, 0, None, |speech, _| {
        assert_eq!(
            speech.selection.unwrap().caret,
            Position {
                run: 5,
                character: 0
            }
        )
    });
}

#[test]
fn only_the_lines_in_sight_have_places() {
    let text = (1..=40)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let starts: Vec<_> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let lines: Vec<_> = starts
        .iter()
        .enumerate()
        .map(|(i, &start)| line(start, starts.get(i + 1).copied().unwrap_or(text.len()), i))
        .collect();
    let edit = TextEdit::new(&text, 0, true);
    told(&edit, &lines, 0, None, |speech, _| {
        assert_eq!(speech.lines.len(), 40);
        assert!(speech.lines[0].is_some());
        assert!(speech.lines[20].is_none());
    });
}
