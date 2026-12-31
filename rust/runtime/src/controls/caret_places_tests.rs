use super::*;

fn letter(i: usize, from: f64, to: f64, rtl: bool) -> Letter {
    Letter {
        start: i,
        end: i + 1,
        leading: from,
        trailing: to,
        rtl,
    }
}
fn layout(levels: &[usize], base: usize) -> CaretPlaces {
    let mut order: Vec<_> = (0..levels.len()).collect();
    for level in (1..=levels.iter().copied().max().unwrap_or(0)).rev() {
        let mut at = 0;
        while at < order.len() {
            let end = at
                + order[at..]
                    .iter()
                    .position(|&i| levels[i] < level)
                    .unwrap_or(order.len() - at);
            order[at..end].reverse();
            at = end + 1;
        }
    }
    let mut edges = vec![0.; levels.len()];
    for (i, &logical) in order.iter().enumerate() {
        edges[logical] = i as f64 * 10.;
    }
    let letters: Vec<_> = levels
        .iter()
        .enumerate()
        .map(|(i, level)| {
            let x = edges[i];
            if level % 2 == 1 {
                letter(i, x + 10., x, true)
            } else {
                letter(i, x, x + 10., false)
            }
        })
        .collect();
    CaretPlaces::new(&letters, base == 1, false)
}
fn advance(s: &mut u64) -> u64 {
    *s = s
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *s
}
fn units(places: &[Place]) -> Vec<usize> {
    places.iter().map(|p| p.unit).collect()
}

#[test]
fn a_letter_beside_another_direction_has_its_own_frame() {
    use crate::controls::typing::{Row, Rows};
    let row = Row { units: 0..10, height: 20., places: layout(&[0, 0, 0, 1, 1, 1, 1, 1, 2, 2], 0), ..Default::default() };
    let rows = Rows { rows: vec![row], area: crate::model::Frame { x: 0., y: 0., width: 200., height: 20. } };
    let across = |units| {
        let frame = rows.frame(units, false);
        (frame.x, frame.width)
    };
    let letters: Vec<_> = (0..10).map(|at| across(at..at + 1)).collect();
    assert_eq!(letters, [0., 10., 20., 90., 80., 70., 60., 50., 30., 40.].map(|x| (x, 10.)));
    assert_eq!([across(3..7), across(2..4), across(3..3)], [(60., 40.), (20., 80.), (30., 1.)]);
    let covers = |x| rows.rows[0].places.covers(2..4, x);
    assert_eq!([25., 55., 95., 105.].map(covers), [true, false, true, false]);
}

#[test]
fn visual_positions_match_the_text_view() {
    let cases: &[(&[(usize, usize)], usize, &[usize])] = &[
        (
            &[(0, 5), (1, 8), (0, 6)],
            0,
            &[
                0, 1, 2, 3, 4, 5, 12, 11, 10, 9, 8, 7, 6, 13, 14, 15, 16, 17, 18, 19,
            ],
        ),
        (
            &[(1, 5), (2, 5), (1, 9)],
            1,
            &[
                19, 18, 17, 16, 15, 14, 13, 12, 11, 10, 6, 7, 8, 9, 5, 4, 3, 2, 1, 0,
            ],
        ),
        (
            &[(1, 5), (2, 8), (1, 2)],
            1,
            &[15, 14, 13, 6, 7, 8, 9, 10, 11, 12, 5, 4, 3, 2, 1, 0],
        ),
        (&[(0, 6), (1, 4)], 0, &[0, 1, 2, 3, 4, 5, 6, 9, 8, 7, 10]),
        (&[(0, 3)], 0, &[0, 1, 2, 3]),
        (&[(1, 3)], 1, &[3, 2, 1, 0]),
        (&[], 0, &[]),
    ];
    for &(runs, base, expected) in cases {
        let levels: Vec<_> = runs
            .iter()
            .flat_map(|&(v, n)| std::iter::repeat_n(v, n))
            .collect();
        assert_eq!(units(layout(&levels, base).places()), expected);
    }
}

#[test]
fn every_visual_place_is_reached_once() {
    let mut state = 7;
    let mut next = |limit: usize| (advance(&mut state) >> 33) as usize % limit;
    for _ in 0..20_000 {
        let base = next(2);
        let mut level = base;
        let levels: Vec<_> = (0..1 + next(24))
            .map(|_| {
                if next(3) == 0 {
                    level = (level + next(3)).saturating_sub(1).clamp(base, base + 4);
                }
                level
            })
            .collect();
        let line = layout(&levels, base);
        let mut seen = units(line.places());
        seen.sort_unstable();
        assert_eq!(seen, (0..=levels.len()).collect::<Vec<_>>());
        for (i, p) in line.places().iter().enumerate() {
            assert_eq!(p.x, i as f64 * 10.);
        }
    }
}

#[test]
fn invisible_letters_share_their_neighbours_place() {
    let mut state = 13;
    for _ in 0..20_000 {
        let v = advance(&mut state);
        let rtl = v >> 60 & 1 == 1;
        let widths: Vec<_> = (0..9)
            .map(|i| if v >> (33 + i) & 3 == 0 { 0. } else { 10. })
            .collect();
        let total: f64 = widths.iter().sum();
        let mut at = 0.;
        let letters: Vec<_> = widths
            .iter()
            .enumerate()
            .map(|(i, &w)| {
                let l = if rtl && w == 0. {
                    letter(i, 0., 0., rtl)
                } else if rtl {
                    letter(i, total - at, total - at - w, rtl)
                } else {
                    letter(i, at, at + w, rtl)
                };
                at += w;
                l
            })
            .collect();
        let line = CaretPlaces::new(&letters, rtl, false);
        let mut expected = vec![0];
        expected.extend((0..9).filter(|&i| widths[i] > 0.).skip(1));
        expected.push(9);
        if rtl {
            expected.reverse();
        }
        assert_eq!(units(line.places()), expected);
        assert!(line.places().windows(2).all(|p| p[0].x <= p[1].x));
        assert!((0..=9).all(|i| line.place(i).is_some()));
    }
}

#[test]
fn arbitrary_glyph_positions_keep_every_visible_boundary() {
    let mut state = 11;
    for _ in 0..20_000 {
        let letters: Vec<_> = (0..9)
            .map(|i| {
                let v = advance(&mut state);
                let from = (v >> 33 & 7) as f64;
                let rtl = v >> 40 & 1 == 1;
                let w = (v >> 45 & 3) as f64;
                letter(i, from, if rtl { from - w } else { from + w }, rtl)
            })
            .collect();
        let line = CaretPlaces::new(&letters, state >> 50 & 1 == 1, false);
        let mut expected = vec![0];
        expected.extend((0..9).filter(|&i| letters[i].seen()).skip(1));
        expected.push(9);
        let mut seen = units(line.places());
        seen.sort_unstable();
        assert_eq!(seen, expected);
    }
}

#[test]
fn stop_follows_the_nearest_place_on_its_side() {
    let letters = [
        Letter {
            end: 2,
            ..letter(0, 0., 10., false)
        },
        letter(2, 10., 10., false),
        letter(3, 10., 18., false),
    ];
    let line = CaretPlaces::new(&letters, false, false);
    assert_eq!(units(line.stops()), [0, 3, 4]);
    for (i, x, right, next) in [
        (Some(0), 0., true, Some(3)),
        (Some(2), 10., true, Some(4)),
        (Some(3), 10., true, Some(4)),
        (Some(3), 10., false, Some(0)),
        (None, 14., false, Some(3)),
        (Some(4), 18., true, None),
        (Some(0), 0., false, None),
    ] {
        assert_eq!(line.stop(i, x, right).map(|p| p.unit), next);
    }
    assert_eq!(line.place(2).unwrap().x, 10.);
    assert_eq!(line.place(1), None);
}

#[test]
fn a_continued_line_skips_its_last_stop() {
    let letters = [letter(0, 0., 10., false), letter(1, 10., 20., false)];
    assert_eq!(
        units(CaretPlaces::new(&letters, false, true).stops()),
        [0, 1]
    );
    assert_eq!(
        units(CaretPlaces::new(&letters, false, false).stops()),
        [0, 1, 2]
    );
}

#[test]
fn rounded_edges_touch() {
    let letters = [
        letter(0, 24.000001, 32., false),
        letter(1, 24.000002, 16., true),
    ];
    let line = CaretPlaces::new(&letters, true, false);
    assert_eq!(units(line.places()), [2, 1, 0]);
    assert_eq!(
        line.places().iter().map(|p| p.x).collect::<Vec<_>>(),
        [16., 24.000002, 32.]
    );
}

#[test]
fn a_line_without_width_keeps_both_ends() {
    let letters: Vec<_> = (0..3).map(|i| letter(i, 4., 4., true)).collect();
    assert_eq!(
        units(CaretPlaces::new(&letters, true, false).stops()),
        [3, 0]
    );
}

#[test]
fn ligature_parts_use_the_shaper_advances_between_letters() {
    let glyph = GlyphEdges {
        byte: 3,
        left: 12.0,
        right: 32.0,
        rtl: true,
        count: 1,
    };
    let x = |byte: usize| [30., 22., 13.][byte - 3];
    let first = Letter::from_glyph(2..3, 3..4, x, glyph, Some(3));
    let second = Letter::from_glyph(3..4, 4..5, x, glyph, None);
    let only = Letter::from_glyph(2..3, 3..5, x, glyph, None);
    assert_eq!((first.leading, first.trailing), (30., 22.));
    assert_eq!((second.leading, second.trailing), (22., 12.));
    assert_eq!((only.leading, only.trailing), (32., 12.));
}

fn field_places(prefix: &str, text: &str, starts: &[usize], line: usize) -> Option<CaretPlaces> {
    let edit = TextEdit::new(text, 0, starts.len() > 1);
    let whole = [prefix, text].concat();
    let ends = starts[1..].iter().copied().chain([whole.len()]);
    let lines: Vec<_> = starts.iter().zip(ends).map(|(&start, end)| Line { start, end, ..Line::default() }).collect();
    let start = starts[line];
    let row = whole[start..lines[line].end].trim_end_matches(LINE_BREAKS);
    let is_hebrew = |byte: usize| row[byte - start..].starts_with(|c| ('א'..='ת').contains(&c));
    let column = |byte: usize| row[..byte - start].chars().count();
    let glyph = |byte: usize| {
        let same = |c: char| ('א'..='ת').contains(&c) == is_hebrew(byte);
        let run = row[..byte - start].trim_end_matches(same);
        let first = run.chars().count();
        let rtl = is_hebrew(byte);
        let length = row[run.len()..].chars().take_while(|&c| same(c)).count();
        let left = if rtl { 2 * first + length - column(byte) - 1 } else { column(byte) } as f64;
        GlyphEdges { byte, left, right: left + 1., rtl, count: 1 }
    };
    FieldText { prefix, edit: &edit, lines: &lines, directions: Default::default() }.caret_places(line, |byte| column(byte) as f64, glyph)
}

fn shown(places: Option<CaretPlaces>) -> Vec<(usize, f64)> {
    let mut places: Vec<_> = places.unwrap().places().iter().map(|place| (place.unit, place.x)).collect();
    places.sort_by_key(|place| place.0);
    places
}

#[test]
fn a_line_of_a_field_reads_its_letters_from_the_glyphs() {
    let places = shown(field_places("", "ab אבגc", &[0], 0));
    assert_eq!(places, [(0, 0.), (1, 1.), (2, 2.), (3, 3.), (4, 5.), (5, 4.), (6, 6.), (7, 7.)]);
    let behind = shown(field_places("x ", "אב", &[0], 0));
    assert_eq!(behind, [(0, 2.), (1, 3.), (2, 4.)]);
    let hebrew = shown(field_places("ש ", "ab", &[0], 0));
    assert_eq!(hebrew, [(0, 4.), (1, 3.), (2, 2.)]);
}

#[test]
fn a_line_of_a_field_ends_before_its_line_break_and_counts_in_utf16() {
    let text = "a😀\nאב\r\nc";
    let starts = [0, 6, 12];
    assert_eq!(shown(field_places("", text, &starts, 0)), [(0, 0.), (1, 1.), (3, 2.)]);
    assert_eq!(shown(field_places("", text, &starts, 1)), [(4, 2.), (5, 1.), (6, 0.)]);
    assert_eq!(shown(field_places("", text, &starts, 2)), [(8, 0.), (9, 1.)]);
    assert_eq!(field_places("", text, &starts, 1).unwrap().stops().len(), 3);
    let wrapped = field_places("", "אבגד", &[0, 4], 0).unwrap();
    assert_eq!(units(wrapped.stops()), [1, 0]);
}

#[test]
fn an_empty_or_very_long_line_has_no_places_of_its_own() {
    assert!(field_places("", "", &[0], 0).is_none());
    assert!(field_places("ab", "", &[0], 0).is_none());
    assert!(field_places("", "אב\n", &[0, 5], 1).is_none());
    assert!(field_places("", &"א".repeat(2048), &[0], 0).is_some());
    assert!(field_places("", &"א".repeat(2049), &[0], 0).is_none());
}
