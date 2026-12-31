#![forbid(unsafe_code)]

use loom_runtime::controls::{text_checking::{NOT_FOUND, Span}, text_drop};
use loom_text_tools::LinkKinds;

#[cfg(test)]
pub fn dragged(start: isize, count: usize) -> Option<std::ops::Range<usize>> {
    let start = usize::try_from(start).ok()?;
    Some(start..start.checked_add(count)?)
}

fn follow_drag(start: usize, count: usize, location: usize, length: usize, delta: isize) -> Option<isize> {
    let old = length.checked_add_signed(delta.checked_neg()?)?;
    let edited = location..location.checked_add(old)?;
    let next = text_drop::follow(start..start.checked_add(count)?, &edited, length)?;
    isize::try_from(next.start).ok()
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct EditorPositions {
    pub anchor: isize,
    pub head: isize,
    pub caret: isize,
    pub press: isize,
    pub marked: Span,
    pub saved: Span,
    pub dragged: Span,
    pub pending: Span,
    pub replacement: Span,
}

impl EditorPositions {
    pub fn follow(mut self, delta: isize, length: isize, original: isize, external: bool) -> Self {
        let edit = self.replacement;
        let shift = |span: Span| {
            if span.location == NOT_FOUND { return span }
            let moved = follow_drag(span.location as usize, span.length as usize, edit.location as usize, edit.length as usize, delta);
            moved.map_or(Span::new(NOT_FOUND, 0), |start| Span::new(start, span.length))
        };
        self.dragged = shift(self.dragged);
        let pressed = self.pending.location;
        self.pending = shift(self.pending);
        if self.pending.location != NOT_FOUND {
            self.press = self.press.saturating_add(self.pending.location.saturating_sub(pressed));
        }
        if !external { return self }

        let old_end = edit.end().saturating_sub(delta);
        let follow = |at: isize| {
            let moved = if at >= old_end { at.saturating_add(delta) } else if at > edit.location { edit.end() } else { at };
            moved.clamp(0, length.max(0))
        };
        let left = self.anchor.min(self.head);
        let right = self.anchor.max(self.head);
        if edit.location < old_end && left < old_end && right > edit.location {
            self.anchor = edit.end().min(length);
            self.head = self.anchor;
        } else {
            self.anchor = follow(self.anchor);
            self.head = follow(self.head);
        }
        if self.caret >= 0 { self.caret = follow(self.caret) }
        if original < 0 { return self }

        if self.marked.length > 0 && self.marked.location < old_end && edit.location < self.marked.end() {
            self.marked = Span::new(NOT_FOUND, 0);
            return self;
        }
        let precedes = old_end <= self.marked.location;
        let start = if precedes {
            self.marked.location = self.marked.location.saturating_add(delta);
            edit.location
        } else {
            edit.location.saturating_add(original.saturating_sub(length.saturating_sub(delta)))
        };
        self.replacement = Span::new(start, edit.length.saturating_sub(delta)).clamp(original);
        let start = self.replacement.location;
        if self.saved.location > start || (precedes && self.saved.location == start) {
            self.saved.location = self.saved.location.saturating_add(delta).max(start);
        }
        self.saved = self.saved.clamp(original.saturating_sub(self.replacement.length).saturating_add(edit.length));
        self
    }
}

pub(crate) fn link_batch(
    text: &[u8],
    kinds: u32,
    system: Option<&[u32]>,
    answer: &mut [u32],
) -> usize {
    let has = |bit| kinds & bit != 0;
    let kinds = LinkKinds {
        mentions: has(1),
        hashtags: has(2),
        commands: has(4),
        has_dots_in_mentions: has(8),
    };
    if !loom_text_tools::may_hold_links(text, kinds) {
        return 0;
    }
    if answer.is_empty() {
        return text.len();
    }
    let Ok(text) = std::str::from_utf8(text) else {
        return 0;
    };
    let system = system.map(|ends| {
        let ranges = ends.as_chunks::<2>().0.iter();
        ranges.map(|&[start, end]| start as usize..end as usize).collect()
    });
    let found = loom_text_tools::text_links(text, system, kinds);
    let places = answer.as_chunks_mut::<2>().0;
    for (place, link) in places.iter_mut().zip(&found) {
        *place = [link.start as u32, link.end as u32];
    }
    2 * found.len().min(places.len())
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomTextWindow {
    old_start: usize,
    old_end: usize,
    new_start: usize,
    new_end: usize,
}

impl From<loom_text_tools::Window> for LoomTextWindow {
    fn from(found: loom_text_tools::Window) -> Self {
        Self {
            old_start: found.old.start,
            old_end: found.old.end,
            new_start: found.new.start,
            new_end: found.new.end,
        }
    }
}

impl From<LoomTextWindow> for loom_text_tools::Window {
    fn from(window: LoomTextWindow) -> Self {
        Self {
            old: window.old_start..window.old_end,
            new: window.new_start..window.new_end,
        }
    }
}

pub(crate) fn mark_ranges(
    total: usize,
    requested: (isize, isize),
    fallback: (usize, usize),
    inserted: usize,
    clause: (isize, isize),
) -> LoomTextWindow {
    let bounded = |(start, count): (isize, isize), limit: usize| {
        let start = (start.max(0) as usize).min(limit);
        (start, (count.max(0) as usize).min(limit - start))
    };
    let (old_start, length) = if requested.0 == isize::MAX { fallback } else { bounded(requested, total) };
    let (offset, span) = bounded(clause, inserted);
    let new_start = old_start.saturating_add(offset);
    LoomTextWindow {
        old_start,
        old_end: old_start.saturating_add(length),
        new_start,
        new_end: new_start.saturating_add(span),
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LoomPieceGlyph {
    index: i64,
    x: f64,
    advance: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LoomPieceSpan {
    start: usize,
    end: usize,
    left: f64,
    right: f64,
}

pub(crate) fn piece(
    glyphs: &[LoomPieceGlyph],
    range: std::ops::Range<i64>,
    slabs: bool,
    token: bool,
    edge: f64,
    spans: &mut [LoomPieceSpan],
) -> usize {
    if range.is_empty() || glyphs.is_empty() || spans.len() < glyphs.len() {
        return 0;
    }
    let mut count = 0;
    if slabs {
        let mut owners: Vec<_> = glyphs.iter().filter(|g| g.advance > 0.).collect();
        owners.sort_by(|a, b| a.x.total_cmp(&b.x));
        for (i, g) in owners
            .iter()
            .enumerate()
            .filter(|(_, g)| range.contains(&g.index))
        {
            let left = if i == 0 { -edge } else { g.x };
            let right = owners.get(i + 1).map_or(edge, |g| g.x);
            if count != 0 && spans[count - 1].right == left {
                spans[count - 1].right = right;
            } else {
                spans[count] = LoomPieceSpan {
                    left,
                    right,
                    ..Default::default()
                };
                count += 1;
            }
        }
    } else if token {
        if range.contains(&-1) {
            spans[0] = LoomPieceSpan {
                end: glyphs.len(),
                ..Default::default()
            };
            count = 1;
        }
    } else {
        for (i, g) in glyphs.iter().enumerate() {
            if !range.contains(&g.index) {
                continue;
            }
            if count != 0 && spans[count - 1].end == i {
                spans[count - 1].end += 1;
            } else {
                spans[count] = LoomPieceSpan {
                    start: i,
                    end: i + 1,
                    ..Default::default()
                };
                count += 1;
            }
        }
    }
    count
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct LoomPieceClip {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

pub(crate) fn piece_clip(
    left: f64,
    right: f64,
    edge: f64,
    origin: f64,
    scale: f64,
    offset: f64,
    inverse: f64,
    underline: bool,
    y: f64,
    height: f64,
) -> LoomPieceClip {
    let snap = |x: f64| {
        let position = origin + x;
        let target = if underline { x } else { position };
        if target.abs() >= edge {
            return position;
        }
        let device = scale * position + offset;
        position + (device.round() - device) * inverse
    };
    let x = snap(left);
    LoomPieceClip {
        x,
        width: snap(right) - x,
        y: if underline { y } else { -edge },
        height: if underline { height } else { edge * 2. },
    }
}

fn number(output: &mut Vec<u8>, value: usize) -> Option<()> {
    output.extend(u32::try_from(value).ok()?.to_le_bytes());
    Some(())
}

pub(crate) fn field_runs(
    text: &[u8],
    starts: &[i64],
    backwards: &[i64],
) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(text).ok()?;
    // Negative starts are already reached at byte zero in Swift.
    let starts: Vec<_> = starts
        .iter()
        .map(|&start| usize::try_from(start.max(0)).unwrap_or(usize::MAX))
        .collect();
    let mut backwards = backwards
        .iter()
        .map(|&byte| usize::try_from(byte).unwrap_or(0))
        .peekable();
    let runs = loom_text_tools::FieldTextRuns::with_dictionary(text, &starts, crate::page::interaction::dictionary, |_, bytes| {
        while backwards.next_if(|&byte| byte < bytes.start).is_some() {}
        backwards.next_if_eq(&bytes.start).is_some()
    });
    let mut output = Vec::new();
    write_field_runs(&mut output, &runs)?;
    Some(output)
}

pub(crate) fn write_field_runs(output: &mut Vec<u8>, runs: &loom_text_tools::FieldTextRuns) -> Option<()> {
    for (index, run) in runs.runs().enumerate() {
        let (offset, units) = runs.run_units(index)?;
        for value in [
            run.line,
            run.bytes.start,
            run.bytes.end,
            offset,
            usize::from(run.joins_previous)
                | (usize::from(run.is_backwards) << 1)
                | (usize::from(run.ends_with_break) << 2),
            run.characters.len(),
            run.words.len(),
        ] {
            number(output, value)?;
        }
        output.extend(run.characters);
        output.extend(units);
        output.extend(run.words);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runs_of_a_field_start_a_word_where_the_dictionary_does() {
        crate::page::interaction::tests::install_field_host();
        let runs = field_runs("我们明天去北京".as_bytes(), &[0], &[]).unwrap();
        assert!(runs.ends_with(&[0, 2, 4, 5]), "{runs:?}");
        assert_eq!(runs[24..28], [4, 0, 0, 0]);
    }

    #[test]
    fn drag_follows_the_old_range_of_an_edit() {
        assert_eq!(follow_drag(4, 3, 0, 2, 2), Some(6));
        assert_eq!(follow_drag(4, 3, 1, 0, -2), Some(2));
        assert_eq!(follow_drag(4, 3, 3, 1, -1), None);
        assert_eq!(follow_drag(4, 3, 0, 1, 2), None);
        assert_eq!(follow_drag(4, 3, 0, 0, isize::MIN), None);
    }

    #[test]
    fn a_mark_replaces_the_fallback_or_clamped_request_and_keeps_the_clause_inside() {
        let absent = (isize::MAX, 0);
        let ranges = |requested, clause| {
            let r = mark_ranges(12, requested, (3, 5), 4, clause);
            (r.old_start..r.old_end, r.new_start..r.new_end)
        };
        assert_eq!(ranges(absent, absent), (3..8, 7..7));
        assert_eq!(ranges((10, 7), (1, 8)), (10..12, 11..14));
        assert_eq!(ranges((-2, 1), (-1, 2)), (0..1, 0..2));
        assert_eq!(ranges((15, -1), (2, -3)), (12..12, 14..14));
    }

    #[test]
    fn piece_keeps_disjoint_glyphs_tokens_and_joined_edges() {
        let mut glyphs = [3, 0, 1, 4, 2].map(|index| LoomPieceGlyph {
            index,
            x: (4 - index) as f64 * 10.,
            advance: 10.,
        });
        let mut spans = [LoomPieceSpan::default(); 5];
        assert_eq!(piece(&glyphs, 0..3, false, false, 100., &mut spans), 2);
        assert_eq!((spans[0].start, spans[0].end), (1, 3));
        assert_eq!((spans[1].start, spans[1].end), (4, 5));
        assert_eq!(piece(&glyphs, 0..3, false, true, 100., &mut spans), 0);
        assert_eq!(piece(&glyphs, -1..0, false, true, 100., &mut spans), 1);
        assert_eq!((spans[0].start, spans[0].end), (0, 5));
        glyphs[4].advance = 0.;
        assert_eq!(piece(&glyphs, 0..2, true, false, 100., &mut spans), 1);
        assert_eq!((spans[0].left, spans[0].right), (30., 100.));
        assert_eq!(piece(&glyphs, 2..5, true, false, 100., &mut spans), 1);
        assert_eq!((spans[0].left, spans[0].right), (-100., 30.));
        assert_eq!(piece(&glyphs, 0..3, true, false, 100., &mut spans[..2]), 0);
    }

    const EDGE: f64 = 100_000.;

    fn run(glyphs: &[(i64, f64, f64)]) -> Vec<LoomPieceGlyph> {
        glyphs
            .iter()
            .map(|&(index, x, advance)| LoomPieceGlyph { index, x, advance })
            .collect()
    }

    fn parts(glyphs: &[LoomPieceGlyph], range: std::ops::Range<i64>, token: bool) -> Vec<(usize, usize)> {
        let mut spans = vec![LoomPieceSpan::default(); glyphs.len()];
        let count = piece(glyphs, range, false, token, EDGE, &mut spans);
        spans[..count].iter().map(|s| (s.start, s.end)).collect()
    }

    fn slabs(glyphs: &[LoomPieceGlyph], range: std::ops::Range<i64>) -> Vec<(f64, f64)> {
        let mut spans = vec![LoomPieceSpan::default(); glyphs.len()];
        let count = piece(glyphs, range, true, false, EDGE, &mut spans);
        spans[..count].iter().map(|s| (s.left, s.right)).collect()
    }

    const WORD: [(i64, f64, f64); 5] = [(0, 0., 8.), (1, 8., 8.), (1, 12., 0.), (3, 16., 8.), (4, 24., 8.)];

    #[test]
    fn a_piece_takes_neighbouring_glyphs_together() {
        let word = run(&WORD);
        assert_eq!(parts(&word, 1..4, false), [(1, 4)]);
        assert_eq!(parts(&word, 2..3, false), []);
        let reordered = run(&[(0, 0., 8.), (5, 8., 8.), (1, 16., 8.), (2, 24., 8.)]);
        assert_eq!(parts(&reordered, 0..3, false), [(0, 1), (2, 4)]);
        assert_eq!(parts(&[], 0..9, false), []);
    }

    #[test]
    fn a_token_belongs_to_the_piece_before_the_text() {
        let token = run(&WORD);
        assert_eq!(parts(&token, -1..0, true), [(0, 5)]);
        assert_eq!(parts(&token, 0..9, true), []);
    }

    #[test]
    fn slabs_meet_at_glyph_edges_and_the_outer_ones_stay_open() {
        let arabic = run(&[(3, 0., 10.), (2, 10., 10.), (2, 14., 0.), (1, 20., 10.), (0, 30., 10.)]);
        assert_eq!(slabs(&arabic, 0..1), [(30., EDGE)]);
        assert_eq!(slabs(&arabic, 2..3), [(10., 20.)]);
        assert_eq!(slabs(&arabic, 1..3), [(10., 30.)]);
        assert_eq!(slabs(&arabic, 0..4), [(-EDGE, EDGE)]);
        assert_eq!(slabs(&arabic, 7..9), []);
    }

    #[test]
    fn piece_snaps_in_device_space_without_closing_the_outer_slab() {
        let clip = piece_clip(-100., 2.25, 100., 1., 2., 0., 0.5, true, 15., 1.);
        assert_eq!((clip.x, clip.width), (-99., 102.5));
        assert_eq!((clip.y, clip.height), (15., 1.));
        let clip = piece_clip(-2.25, 100., 100., 0., 2., 0., 0.5, false, 0., 0.);
        assert_eq!((clip.x, clip.width), (-2.5, 102.5));
        assert_eq!((clip.y, clip.height), (-100., 200.));
    }

    #[test]
    fn a_batch_without_room_says_how_much_the_links_may_need() {
        assert_eq!(link_batch(b"no links", 1, None, &mut []), 0);
        for (text, links) in [("@a", 1), ("@a@b@c@d", 4), ("a.de (b.de) @kate", 3)] {
            let mut answer = vec![0; link_batch(text.as_bytes(), 1, None, &mut [])];
            assert_eq!(link_batch(text.as_bytes(), 1, None, &mut answer), 2 * links);
        }
    }

    #[test]
    fn a_batch_writes_the_links_that_fit() {
        for (room, expected) in [(3, vec![0, 4, 0]), (7, vec![0, 4, 6, 10, 12, 17, 0])] {
            let mut answer = vec![0; room];
            let count = link_batch(b"a.de (b.de) @kate", 1, None, &mut answer);
            assert_eq!((count, answer), (room / 2 * 2, expected));
        }
    }

    #[test]
    fn a_page_that_asks_the_system_brings_its_links_back() {
        let mut answer = [0; 4];
        assert_eq!(link_batch(b"a.de b.de @kate", 1, Some(&[5, 9]), &mut answer), 4);
        assert_eq!(answer, [5, 9, 10, 15]);
        assert_eq!(link_batch(b"a.de", 0, Some(&[2, 99, 3, 1]), &mut answer), 0);
        assert_eq!(link_batch(b"a.de", 0, Some(&[]), &mut answer), 0);
    }
}
