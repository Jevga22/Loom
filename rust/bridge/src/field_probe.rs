use super::{Editor, FAILED_ANSWER, LoomBridgeAnswer, code_text, field_rules, find, guard, lend};
use loom_runtime::{
    controls::{
        Point, caret_places::{CaretPlaces, FieldText, GlyphEdges}, field::TextEdit, field_display::{FieldGeometry, FieldSpot},
        field_geometry::{FieldBytes, FieldLayout, Line, Placement, ShapedField},
    },
    model::Frame,
};

#[repr(C)]
#[derive(Clone, Copy)]
struct Row {
    start: usize,
    end: usize,
    lead: f64,
    baseline: f64,
    width: f64,
    rtl: bool,
}

impl super::super::Number for Row {}

#[repr(C)]
#[derive(Clone, Copy)]
struct Glyph {
    byte: u32,
    left: f32,
    right: f32,
    count: u32,
    rtl: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Shape {
    x: extern "C" fn(u32, u32, u32) -> f32,
    byte: extern "C" fn(u32, u32, f32) -> u32,
    glyph: extern "C" fn(u32, u32, u32) -> Glyph,
    extents: extern "C" fn(u32, u32, u32, u32) -> u32,
    edge: extern "C" fn(u32, u32, u32, u32, u32, bool) -> f32,
    block: u32,
    mixed: bool,
    secure: bool,
    wraps: bool,
    hint: bool,
    trailing: bool,
    suffix: bool,
    multiline: bool,
    scroll: f64,
    shift: f64,
    overflow: f64,
    text_width: f64,
    left: f64,
    hang: f64,
    top: f64,
    ascent: f64,
    descent: f64,
    area_x: f64,
    area_y: f64,
    width: f64,
    height: f64,
    held: usize,
    row: usize,
    at_glyph: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Hit {
    offset: usize,
    line: usize,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    column: f64,
    at_glyph: bool,
    available: bool,
    parts: LoomBridgeAnswer,
}

const EMPTY: Hit = Hit {
    offset: 0, line: 0, x: 0., y: 0., width: 0., height: 0., column: f64::NAN,
    at_glyph: false, available: false, parts: FAILED_ANSWER,
};

#[derive(Default)]
struct Stops {
    prefix: usize,
    size: usize,
    rtl: Option<bool>,
    measured: usize,
    boundaries: Vec<usize>,
    lines: std::collections::HashMap<usize, Option<CaretPlaces>>,
}

type Saved = std::sync::Mutex<Stops>;

struct Block<'a> {
    shape: Shape,
    rows: &'a [Row],
    stops: Option<&'a Saved>,
    text: FieldText<'a>,
}

impl Block<'_> {
    fn measure(&self, line: usize) -> Option<CaretPlaces> {
        if !self.shape.mixed { return None; }
        self.text.caret_places(line, |byte| self.glyph_x(line, byte), |byte| {
            let g = (self.shape.glyph)(self.shape.block, line as u32, byte as u32);
            GlyphEdges { byte: g.byte as usize, left: g.left.into(), right: g.right.into(), count: g.count as usize, rtl: g.rtl }
        })
    }

    fn places<T>(&self, line: usize, read: impl FnOnce(Option<&CaretPlaces>) -> T) -> T {
        if let Some(mut stops) = self.stops.and_then(|s| s.try_lock().ok()) {
            let Stops { lines, measured, .. } = &mut *stops;
            let saved = lines.entry(line).or_insert_with(|| {
                *measured += 1;
                self.measure(line)
            });
            return read(saved.as_ref());
        }
        read(self.measure(line).as_ref())
    }
}

impl ShapedField for Block<'_> {
    fn glyph_x(&self, line: usize, byte: usize) -> f64 {
        (self.shape.x)(self.shape.block, line as u32, byte as u32).into()
    }

    fn byte_at(&self, line: usize, x: f64) -> usize {
        (self.shape.byte)(self.shape.block, line as u32, x as f32) as usize
    }

    fn width(&self, line: usize, _: usize) -> f64 { self.rows[line].width }

    fn caret_places(&self, line: usize) -> Option<CaretPlaces> {
        self.places(line, |places| places.cloned())
    }

    fn caret_x(&self, line: usize, unit: usize) -> Option<f64> {
        self.places(line, |places| places?.place(unit).map(|p| p.x))
    }

    fn logical_step(&self, offset: usize, forward: bool) -> Option<usize> {
        let mut stops = self.stops?.try_lock().ok()?;
        let boundaries = &mut stops.boundaries;
        if boundaries.is_empty() {
            let text = self.text.edit.text();
            if text.len() > 1 << 20 || text.is_ascii() { return None; }
            let mut unit = 0;
            boundaries.push(0);
            for cluster in loom_strings::characters(text) {
                unit += cluster.encode_utf16().count();
                boundaries.push(unit);
            }
        }
        let index = if forward {
            boundaries.partition_point(|&i| i <= offset).min(boundaries.len() - 1)
        } else {
            boundaries.partition_point(|&i| i < offset).saturating_sub(1)
        };
        boundaries.get(index).copied()
    }

    fn is_right_to_left(&self, line: usize) -> bool {
        if self.rows.get(line).is_some_and(|row| row.rtl) { return true; }
        if !self.shape.mixed || self.rows.len() != 1 { return false; }
        if let Some(mut stops) = self.stops.and_then(|s| s.try_lock().ok()) {
            return *stops.rtl.get_or_insert_with(|| self.text.is_right_to_left(line));
        }
        self.text.is_right_to_left(line)
    }

    fn extents(&self, line: usize, bytes: std::ops::Range<usize>, mut emit: impl FnMut(std::ops::RangeInclusive<f64>)) {
        let (id, line, a, b) = (self.shape.block, line as u32, bytes.start as u32, bytes.end as u32);
        for i in 0..(self.shape.extents)(id, line, a, b) {
            let edge = |end| f64::from((self.shape.edge)(id, line, a, b, i, end));
            let left = edge(false);
            emit(left..=edge(true).max(left));
        }
    }
}

struct Query {
    shape: Shape,
    kind: u32,
    offset: usize,
    step: i64,
    point: Point,
}

impl Query {
    fn perform(self, edit: &TextEdit, prefix: &str, rows: &[Row], stops: Option<&Saved>) -> Option<Hit> {
        let Query { shape: s, kind, offset, step, point } = self;
        let lines = rows.iter().map(|r| Line { start: r.start, end: r.end, lead: r.lead, baseline: r.baseline }).collect::<Vec<_>>();
        if let Some(mut saved) = stops.and_then(|s| s.try_lock().ok())
            && (saved.prefix != prefix.len() || saved.size != edit.text().len())
        {
            *saved = Stops { prefix: prefix.len(), size: edit.text().len(), ..Stops::default() };
        }
        let block = Block { rows, stops, shape: s, text: FieldText { edit, prefix, lines: &lines } };
        let rules = field_rules(None);
        let ends;
        let bytes = if s.secure {
            let mut units = 0;
            ends = loom_strings::characters(edit.text()).map(|ch| { units += ch.encode_utf16().count(); units }).collect::<Vec<_>>();
            FieldBytes::Secure { grapheme_ends: &ends }
        } else {
            FieldBytes::Plain { prefix: prefix.len() }
        };
        let area = Frame { x: s.area_x, y: s.area_y, width: s.width, height: s.height };
        let layout = FieldLayout {
            edit, bytes, shape: &block, lines: &lines,
            placement: Placement { area, clip: area, left: s.left, top: s.top, hang: s.hang, text_width: s.text_width, overflow: s.overflow },
            ascent: s.ascent, descent: s.descent, wraps: s.wraps, hint_at_end: s.hint && s.trailing,
            spot: (s.held != usize::MAX).then_some(FieldSpot { offset: s.held, line: s.row, at_glyph: s.at_glyph }),
        };
        let mut hit = Hit { available: true, ..EMPTY };
        let spot = match kind {
            1 => layout.spot_at(&rules, point).ok()?,
            2 if s.mixed => layout.beside(&rules, offset, step != 0).ok()??,
            3 => layout.edge(offset, step != 0),
            4 => {
                let (spot, column) = layout.vertical(&rules, offset, step, point.x.is_finite().then_some(point.x)).ok()?;
                hit.column = column.unwrap_or(f64::NAN);
                spot
            }
            5 => {
                hit.offset = layout.character_under(&rules, point, s.mixed).ok()?;
                return Some(hit);
            }
            6 => {
                let rect = layout.caret(offset, None);
                (hit.x, hit.y, hit.width, hit.height) = (rect.x, rect.y, rect.width, rect.height);
                return Some(hit);
            }
            7 | 10 => {
                let mut view = loom_runtime::controls::field_viewport::FieldViewport::default();
                (view.scroll, view.shift) = (s.scroll, s.shift);
                hit.available = if kind == 7 {
                    view.reveal_caret(&layout, s.multiline, s.hint, s.suffix)
                } else {
                    view.pull(&mut layout.placement.clone(), s.multiline, point)
                };
                (hit.x, hit.y) = (view.scroll, view.shift);
                return Some(hit);
            }
            12 => {
                hit.offset = stops?.try_lock().ok()?.measured;
                return Some(hit);
            }
            11 => {
                hit.available = layout.holds_selection(point);
                return Some(hit);
            }
            8 => {
                hit.available = layout.direction_at(offset);
                return Some(hit);
            }
            9 => {
                hit.parts = crate::bytes(|| {
                    let mut parts = Vec::new();
                    layout.rects(offset..usize::try_from(step).ok()?, |r| {
                        for x in [r.x, r.y, r.width, r.height] { parts.extend_from_slice(&x.to_le_bytes()); }
                    });
                    Some(parts)
                });
                return Some(hit);
            }
            _ => return None,
        };
        (hit.offset, hit.line, hit.at_glyph) = (spot.offset, spot.line, spot.at_glyph);
        Some(hit)
    }
}

use super::super::{ShownRange, NO_RANGE};
use loom_runtime::controls::{characters::WordMap, caret::location};

fn with_text<T: Copy>(id: u64, text: *const u8, size: usize, missing: T, action: impl FnOnce(&TextEdit) -> Option<T>) -> T {
    if id == 0 {
        return code_text(text, size, missing, |text| action(&TextEdit::new(text, 0, false)).unwrap_or(missing));
    }
    find::<Editor>(id).and_then(|editor| action(&editor.lock().ok()?.edit)).unwrap_or(missing)
}

fn unit(edit: &TextEdit, cuts: &[usize], offset: usize, action: u32, forward: bool, windows: bool) -> Option<ShownRange> {
    let rules = field_rules(None);
    let mut words = WordMap::default();
    let at = edit.snapped(offset);
    if action <= 2 {
        words.update(&rules, edit.text()).ok()?;
    } else if action <= 5 {
        words.update_with_breaks(&rules, edit.text(), |start, run| {
            let lo = cuts.partition_point(|&cut| cut <= start);
            let end = start + run.encode_utf16().count();
            std::borrow::Cow::Owned(cuts[lo..].iter().take_while(|&&cut| cut < end).map(|&cut| cut - start).collect())
        }).ok()?;
    }
    let point = |at| at..at;
    let range = match action {
        1 => words.word_at(at),
        2 => point(words.move_word(at, forward)),
        3 => words.dictionary_word(at),
        4 => point(words.dictionary_step(edit, at, forward, windows)),
        5 => words.double_click(at)?,
        6 => point(edit.before(&rules, at).ok()?),
        7 => point(edit.after(&rules, at).ok()?),
        8 => point(edit.erased_before(&rules, at).ok()?),
        9 => point(edit.grapheme_boundary(&rules, at, false).ok()?),
        10 => point(edit.character_for_utf16(&rules, at, false).ok()?),
        11 => point(edit.utf16_for_character(&rules, offset).ok()?),
        _ => return None,
    };
    Some(ShownRange { start: range.start as isize, end: range.end as isize })
}

control_calls! {
    fn loom_field_location(text:*const u8, length:usize, old:*const u8, size:usize, start:usize, end:usize) -> usize = 0,
        code_text(text, length, 0, |text| code_text(old, size, 0, |old| location(&field_rules(None), text, old, start..end).unwrap_or(0)));
    fn loom_field_unit(id:u64, text:*const u8, size:usize, cuts:*const usize, count:usize, offset:usize, action:u32, forward:bool, windows:bool) -> ShownRange = NO_RANGE,
        lend(cuts, count, |cuts| with_text(id, text, size, NO_RANGE, |edit| unit(edit, cuts.unwrap_or_default(), offset, action, forward, windows)));
    fn loom_field_stops() -> LoomBridgeAnswer = FAILED_ANSWER, crate::keep(|_| 0, || Some(Saved::default()));
    fn loom_field_hit(id:u64, stops:u64, shape:Shape, rows:*const Row, count:usize, text:*const u8, size:usize, prefix:*const u8, head:usize, kind:u32, offset:usize, step:i64, x:f64, y:f64) -> Hit = EMPTY,
        code_text(prefix, head, EMPTY, |prefix| lend(rows, count, |rows| {
            let Some(rows) = rows else { return EMPTY };
            let query = Query { shape, kind, offset, step, point: Point { x, y } };
            let stops = (stops != 0).then(|| find::<Saved>(stops)).flatten();
            with_text(id, text, size, EMPTY, |edit| query.perform(edit, prefix, rows, stops.as_deref()))
        }));
}
