use gpui::{
    Bounds, Font, FontFeatures, FontStyle, FontWeight, Hsla, LineLayout, Pixels, ShapedGlyph, ShapedRun, SharedString,
    TextRun, UnderlineStyle, StrikethroughStyle, Window, WindowTextSystem, fill, font, point, px, rgba, size,
};
use icu_segmenter::{GraphemeClusterSegmenter, LineSegmenter};
use safer_ffi::prelude::*;
use std::{borrow::Cow, cell::RefCell, collections::HashMap, ops::Range, rc::Rc, sync::Arc};

const ELLIPSIS: &str = "\u{2026}";
const MAX_TEXT: usize = 1 << 20;

#[derive(Clone, PartialEq)]
struct Style {
    font: Font,
    size: f32,
    color: Hsla,
    background: Hsla,
    underline: bool,
    strike: bool,
    kern: f32,
    attachment: Option<f32>,
}

struct Span {
    range: Range<usize>,
    style: Style,
}

struct Segment {
    x: f32,
    width: f32,
    start: usize,
    len: usize,
    text: SharedString,
    layout: Option<Arc<LineLayout>>,
    styles: Vec<(usize, Style)>,
}

#[derive(Clone, PartialEq, Debug)]
struct Row {
    range: Range<usize>,
    cut: Option<Range<usize>>,
}

struct Line {
    row: Row,
    width: f32,
    segments: Vec<Segment>,
}

struct Source {
    text: String,
    spans: Vec<Span>,
    base: Style,
}

pub struct Block {
    lines: Vec<Rc<Line>>,
    source: Option<Source>,
    ascent: f32,
    descent: f32,
}

#[derive(Default)]
struct State {
    system: Option<Rc<WindowTextSystem>>,
    text: String,
    spans: Vec<Span>,
    base: Option<Style>,
    rows: Vec<Row>,
    clusters: Vec<LoomTextCluster>,
    breaks: Vec<u32>,
    blocks: HashMap<u32, Rc<Block>>,
    next: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

pub fn install(system: Rc<WindowTextSystem>) {
    STATE.with_borrow_mut(|s| s.system = Some(system));
}

pub fn system() -> Option<Rc<WindowTextSystem>> {
    STATE.with_borrow(|s| s.system.clone())
}

pub fn block(id: u32) -> Option<Rc<Block>> {
    STATE.with_borrow(|s| s.blocks.get(&id).cloned())
}

pub fn count() -> u32 {
    STATE.with_borrow(|s| s.blocks.len() as u32)
}

pub fn reset() {
    STATE.with_borrow_mut(|s| {
        s.blocks.clear();
        s.text.clear();
        s.spans.clear();
        s.rows.clear();
        s.base = None;
        s.clusters.clear();
        s.breaks.clear();
        s.next = 0;
    });
}

pub fn finite(v: f32) -> f32 {
    if v.is_finite() { v.clamp(-1e6, 1e6) } else { 0. }
}

fn joins(c: char) -> bool {
    c.is_alphabetic() && matches!(c as u32, 0x600..=0x8ff | 0xfb50..=0xfdff | 0xfe70..=0xfefc)
}

fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x610..=0x61a | 0x64b..=0x65f | 0x670 | 0x6d6..=0x6ed | 0x8d3..=0x8ff)
}

fn right_to_left(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfefc))
}

struct Shaper<'a> {
    system: &'a WindowTextSystem,
    text: &'a str,
    spans: &'a [Span],
}

impl Shaper<'_> {
    fn unchanged(&self, known: &Source) -> usize {
        let text = self.text.bytes().zip(known.text.bytes()).take_while(|(a, b)| a == b).count();
        let mut end = 0;
        for (a, b) in self.spans.iter().zip(&known.spans) {
            if a.style != b.style {
                break;
            }
            end = a.range.end.min(b.range.end);
            if a.range != b.range {
                break;
            }
        }
        let shared = text.min(end);
        (0..=shared).rev().find(|&i| self.text.is_char_boundary(i)).unwrap_or(0)
    }

    fn shape(&self, range: Range<usize>) -> Line {
        let mut segments = Vec::<Segment>::new();
        let mut x = 0.;
        let mut i = self.spans.partition_point(|s| s.range.end <= range.start);
        while i < self.spans.len() && self.spans[i].range.start < range.end {
            let first = &self.spans[i].style;
            let start = self.spans[i].range.start.max(range.start);
            let mut end = self.spans[i].range.end.min(range.end);
            if let Some(width) = first.attachment {
                segments.push(Segment { x, width, start, len: end - start, text: SharedString::default(), layout: None, styles: vec![] });
                x += width;
                i += 1;
                continue;
            }
            let mut styles = vec![(end - start, first.clone())];
            i += 1;
            while i < self.spans.len()
                && self.spans[i].range.start < range.end
                && self.spans[i].style.attachment.is_none()
                && self.spans[i].style.size == first.size
                && self.spans[i].style.kern == first.kern
            {
                end = self.spans[i].range.end.min(range.end);
                styles.push((end - start, self.spans[i].style.clone()));
                i += 1;
            }
            let (text, before, after) = (&self.text[start..end], self.letter_before(start), self.letter_after(end));
            let segment = if before.is_empty() && after.is_empty() {
                self.segment(x, text, start, styles)
            } else {
                placed(x, text, start, self.layout_in_word(text, before, after, &styles), styles)
            };
            x += segment.width;
            segments.push(segment);
        }
        Line { row: Row { range, cut: None }, width: x, segments }
    }

    fn cuts_word(&self, index: usize) -> bool {
        if !self.text[..index].ends_with(joins) || !self.text[index..].starts_with(joins) {
            return false;
        }
        let [a, b] = [index - 1, index].map(|i| &self.spans[self.spans.partition_point(|s| s.range.end <= i)].style);
        a.font == b.font && a.size == b.size && a.kern == b.kern && a.attachment.is_none() && b.attachment.is_none()
    }

    fn letter_before(&self, index: usize) -> &str {
        let mut letters = self.text[..index].char_indices().rev().take(8);
        let start = letters.find(|(_, c)| !is_mark(*c)).filter(|_| self.cuts_word(index)).map_or(index, |(i, _)| i);
        &self.text[start..index]
    }

    fn letter_after(&self, index: usize) -> &str {
        let letter = self.text[index..].chars().next().filter(|_| self.cuts_word(index));
        &self.text[index..index + letter.map_or(0, char::len_utf8)]
    }

    fn layout_in_word(&self, text: &str, before: &str, after: &str, styles: &[(usize, Style)]) -> Arc<LineLayout> {
        let line = SharedString::from(format!("{before}{}{after}", clean_line(text)));
        let shape = |splits: &[usize]| {
            let mut runs = runs(styles, splits);
            runs[0].len += before.len();
            runs[styles.len() - 1].len += after.len();
            within(&self.system.layout_line(line.clone(), px(styles[0].1.size), &runs, None), before.len()..before.len() + text.len())
        };
        let layout = shape(&[]);
        let splits = changes_inside_glyphs(&layout, styles);
        Arc::new(if splits.is_empty() { layout } else { shape(&splits) })
    }

    fn segment(&self, x: f32, text: &str, start: usize, styles: Vec<(usize, Style)>) -> Segment {
        let layout = self.layout(text, &styles);
        placed(x, text, start, layout, styles)
    }

    fn layout(&self, text: &str, styles: &[(usize, Style)]) -> Arc<LineLayout> {
        let clean = clean_line(text);
        let size = px(styles[0].1.size);
        if let [(len, style)] = styles {
            let run = [plain_run(*len, &style.font)];
            self.system.layout_line(clean, size, &run, None)
        } else if styles.len() <= 4 {
            let mut from = 0;
            let buf: [TextRun; 4] = std::array::from_fn(|i| {
                let (end, style) = styles.get(i).unwrap_or(&styles[0]);
                let len = if i < styles.len() { *end - std::mem::replace(&mut from, *end) } else { 0 };
                plain_run(len, &style.font)
            });
            let mut layout = self.system.layout_line(clean.as_ref(), size, &buf[..styles.len()], None);
            let splits = changes_inside_glyphs(&layout, styles);
            if !splits.is_empty() {
                layout = self.system.layout_line(clean, size, &runs(styles, &splits), None);
            }
            layout
        } else {
            let mut layout = self.system.layout_line(clean.as_ref(), size, &runs(styles, &[]), None);
            let splits = changes_inside_glyphs(&layout, styles);
            if !splits.is_empty() {
                layout = self.system.layout_line(clean, size, &runs(styles, &splits), None);
            }
            layout
        }
    }

    fn trimmed(&self, range: Range<usize>) -> Range<usize> {
        range.start..range.start + self.text[range].trim_end().len()
    }

    fn line(&self, row: &Row, base: &Style) -> Line {
        let Some(cut) = row.cut.clone() else {
            let mut line = self.shape(row.range.clone());
            let ink = self.trimmed(row.range.clone());
            if ink != row.range {
                line.width = self.shape(ink).width;
            }
            return line;
        };
        let mut line = self.shape(row.range.start..cut.start);
        let mut dots = self.segment(line.width, ELLIPSIS, cut.start, vec![(ELLIPSIS.len(), base.clone())]);
        dots.len = 0;
        line.width += dots.width;
        line.segments.push(dots);
        let tail = self.shape(self.trimmed(cut.end..row.range.end));
        for mut segment in tail.segments {
            segment.x += line.width;
            line.segments.push(segment);
        }
        line.width += tail.width;
        line.row = row.clone();
        line
    }

    fn block(&self, rows: &[Row], base: &Style, known: Option<&Block>) -> Block {
        let id = self.system.resolve_font(&base.font);
        let ascent = f32::from(self.system.ascent(id, px(base.size)));
        let descent = f32::from(self.system.descent(id, px(base.size))).abs();
        let kept = known.map_or(0, |b| b.source.as_ref().filter(|s| s.base == *base).map_or(0, |s| self.unchanged(s)));
        let lines = rows.iter().enumerate().map(|(i, row)| {
            let same = known.and_then(|b| b.lines.get(i)).filter(|l| l.row == *row && row.range.end < kept);
            same.cloned().unwrap_or_else(|| Rc::new(self.line(row, base)))
        });
        Block { lines: lines.collect(), source: None, ascent, descent }
    }

    fn clusters(&self) -> Vec<LoomTextCluster> {
        let advances = self.shape(0..self.text.len()).glyphs();
        let mut graphemes = GraphemeClusterSegmenter::new().segment_str(self.text).peekable();
        let mut clusters = Vec::<LoomTextCluster>::new();
        let (mut at, mut units) = (0, 0);
        while let (Some(from), Some(&to)) = (graphemes.next(), graphemes.peek()) {
            let glyphs = advances[at..].iter().take_while(|(i, _)| *i < to).count();
            let advance: f32 = advances[at..at + glyphs].iter().map(|(_, x)| x).sum();
            at += glyphs;
            let piece = &self.text[from..to];
            let length = piece.encode_utf16().count() as u32;
            match clusters.last_mut().filter(|_| glyphs == 0) {
                Some(last) => last.length += length,
                None => clusters.push(LoomTextCluster { start: units, length, advance, rtl: right_to_left(piece) }),
            }
            units += length;
        }
        clusters
    }
}

fn clean_line(text: &str) -> Cow<'_, str> {
    if text.bytes().any(|b| matches!(b, b'\n' | b'\r')) {
        Cow::Owned(text.replace(['\n', '\r'], " "))
    } else {
        Cow::Borrowed(text)
    }
}

fn plain_run(len: usize, font: &Font) -> TextRun {
    TextRun {
        len,
        font: font.clone(),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

fn runs(styles: &[(usize, Style)], splits: &[usize]) -> Vec<TextRun> {
    let mut start = 0;
    let mut color = Hsla::default();
    styles
        .iter()
        .map(|(end, style)| {
            if splits.binary_search(&start).is_ok() {
                color.a = 1. - color.a;
            }
            TextRun {
                len: end - std::mem::replace(&mut start, *end),
                font: style.font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            }
        })
        .collect()
}

fn placed(x: f32, text: &str, start: usize, mut layout: Arc<LineLayout>, styles: Vec<(usize, Style)>) -> Segment {
    if styles[0].1.kern != 0. {
        layout = Arc::new(spaced(&layout, px(styles[0].1.kern)));
    }
    Segment { x, width: layout.width.into(), start, len: text.len(), text: SharedString::from(text), layout: Some(layout), styles }
}

fn within(layout: &LineLayout, range: Range<usize>) -> LineLayout {
    let places = layout.runs.iter().flat_map(|r| r.glyphs.iter()).map(|g| g.position.x).skip(1).chain([layout.width]);
    let mut next = places.collect::<Vec<_>>().into_iter();
    let mut dropped = px(0.);
    let mut kept = |run: &ShapedRun| {
        let glyphs = run.glyphs.iter().filter_map(|glyph| {
            let end = next.next()?;
            if !range.contains(&glyph.index) {
                dropped += end - glyph.position.x;
                return None;
            }
            let position = point(glyph.position.x - dropped, glyph.position.y);
            Some(ShapedGlyph { index: glyph.index - range.start, position, ..glyph.clone() })
        });
        ShapedRun { font_id: run.font_id, glyphs: glyphs.collect() }
    };
    LineLayout { runs: layout.runs.iter().map(&mut kept).collect(), width: layout.width - dropped, len: range.len(), ..*layout }
}

fn spaced(layout: &LineLayout, kern: Pixels) -> LineLayout {
    let mut letter = None;
    let mut letters = 0;
    let mut space = |run: &ShapedRun| ShapedRun {
        font_id: run.font_id,
        glyphs: run.glyphs.iter().map(|glyph| {
            letters += usize::from(letter.replace(glyph.index) != Some(glyph.index));
            let position = point(glyph.position.x + kern * (letters - 1), glyph.position.y);
            ShapedGlyph { position, ..glyph.clone() }
        }).collect(),
    };
    LineLayout { runs: layout.runs.iter().map(&mut space).collect(), width: layout.width + kern * letters, ..*layout }
}

fn changes_inside_glyphs(layout: &LineLayout, styles: &[(usize, Style)]) -> Vec<usize> {
    let changes = &styles[..styles.len() - 1];
    if changes.is_empty() {
        return vec![];
    }
    if changes.len() <= 4 {
        let at_glyph = |end| layout.runs.iter().flat_map(|r| r.glyphs.iter()).any(|g| g.index == end);
        if changes.iter().all(|(end, _)| at_glyph(*end)) {
            return vec![];
        }
    }
    let mut starts: Vec<_> = layout.runs.iter().flat_map(|r| r.glyphs.iter()).map(|g| g.index).collect();
    starts.sort_unstable();
    changes.iter().map(|(end, _)| *end).filter(|end| starts.binary_search(end).is_err()).collect()
}

impl Line {
    fn glyphs(&self) -> Vec<(usize, f32)> {
        let mut advances = vec![];
        for s in &self.segments {
            let Some(layout) = &s.layout else {
                advances.push((s.start, s.width));
                continue;
            };
            let mut glyphs = layout.runs.iter().flat_map(|r| r.glyphs.iter()).peekable();
            while let Some(glyph) = glyphs.next() {
                let end = glyphs.peek().map_or(layout.width, |next| next.position.x);
                advances.push((s.start + glyph.index, f32::from(end - glyph.position.x)));
            }
        }
        advances.sort_by_key(|(i, _)| *i);
        advances
    }

    fn x(&self, index: usize) -> f32 {
        for s in &self.segments {
            if index >= s.start + s.len {
                continue;
            }
            if index <= s.start {
                return s.x;
            }
            return s.x + s.offset(index - s.start);
        }
        self.segments.last().map_or(0., |s| s.x + s.width)
    }

    fn index(&self, x: f32) -> usize {
        for s in &self.segments {
            if x < s.x + s.width {
                let local = x - s.x;
                let Some(layout) = &s.layout else {
                    return if local * 2. < s.width { s.start } else { s.start + s.len };
                };
                let index = layout.index_for_x(px(local)).and_then(|glyph| s.ligature(glyph + 1)).map(|ligature| ligature.index(local));
                return s.start + index.unwrap_or_else(|| layout.closest_index_for_x(px(local))).min(s.len);
            }
        }
        self.row.range.end
    }
}

struct Ligature {
    letters: Vec<usize>,
    left: f32,
    right: f32,
}

impl Ligature {
    fn letter(&self) -> f32 {
        (self.right - self.left) / (self.letters.len() - 1) as f32
    }

    fn x(&self, index: usize) -> f32 {
        self.left + self.letter() * self.letters.partition_point(|&i| i < index) as f32
    }

    fn index(&self, x: f32) -> usize {
        let place = ((x - self.left) / self.letter()).round().max(0.) as usize;
        self.letters[place.min(self.letters.len() - 1)]
    }
}

impl Segment {
    fn offset(&self, index: usize) -> f32 {
        let Some(layout) = &self.layout else { return 0. };
        self.ligature(index).map_or_else(|| layout.x_for_index(index).into(), |ligature| ligature.x(index))
    }

    fn ligature(&self, index: usize) -> Option<Ligature> {
        let layout = self.layout.as_ref()?;
        let starts_glyph = |r: &ShapedRun| r.glyphs.binary_search_by_key(&index, |g| g.index).is_ok();
        if index >= self.len || layout.runs.iter().any(starts_glyph) {
            return None;
        }
        let starts = || layout.runs.iter().flat_map(|r| r.glyphs.iter()).map(|g| g.index);
        let start = starts().filter(|&i| i < index).max()?;
        let end = starts().filter(|&i| i > start).min().unwrap_or(self.len);
        let letters: Vec<usize> = GraphemeClusterSegmenter::new().segment_str(&self.text[start..end]).map(|i| start + i).collect();
        let (left, right) = (layout.x_for_index(start).into(), layout.x_for_index(end).into());
        (letters.len() > 2 && left < right).then_some(Ligature { letters, left, right })
    }

    fn style(&self, index: usize) -> &Style {
        let i = self.styles.partition_point(|(end, _)| *end <= index).min(self.styles.len() - 1);
        &self.styles[i].1
    }
}

impl Block {
    pub fn paint(&self, line: usize, x: f32, baseline: f32, scale: f32, opacity: f32, ink: Option<Hsla>, window: &mut Window) {
        let Some(line) = self.lines.get(line) else { return };
        for s in &line.segments {
            let Some(layout) = &s.layout else { continue };
            let mut from = 0;
            for (end, style) in &s.styles {
                let (a, b) = (s.offset(from), if *end >= s.len.max(1) { s.width } else { s.offset(*end) });
                from = *end;
                let left = px(x + (s.x + a.min(b)) * scale);
                let width = px((b - a).abs() * scale);
                let color = ink.unwrap_or(style.color).opacity(opacity);
                if style.background.a > 0. {
                    let top = baseline - self.ascent * scale;
                    let bounds = Bounds::new(point(left, px(top)), size(width, px((self.ascent + self.descent) * scale)));
                    window.paint_quad(fill(bounds, style.background.opacity(opacity)).corner_radii(px(4. * scale)));
                }
                let thickness = px((style.size * scale / 14.).max(1.));
                if style.underline {
                    let line = UnderlineStyle { thickness, color: Some(color), wavy: false };
                    window.paint_underline(point(left, px(baseline + style.size * scale * 0.12)), width, &line);
                }
                if style.strike {
                    let line = StrikethroughStyle { thickness, color: Some(color) };
                    window.paint_strikethrough(point(left, px(baseline - style.size * scale * 0.28)), width, &line);
                }
            }
            for run in &layout.runs {
                for glyph in run.glyphs.iter() {
                    let style = s.style(glyph.index);
                    let gx = s.x + f32::from(glyph.position.x);
                    let origin = point(px(x + gx * scale), px(baseline + f32::from(glyph.position.y) * scale));
                    let side = px(style.size * scale);
                    let color = ink.unwrap_or(style.color).opacity(opacity);
                    let result = if !glyph.is_emoji {
                        window.paint_glyph(origin, run.font_id, glyph.id, side, color)
                    } else if color.a > 0. {
                        window.paint_emoji(origin, run.font_id, glyph.id, side)
                    } else {
                        Ok(())
                    };
                    if let Err(e) = result {
                        eprintln!("Loom text: {e}");
                    }
                }
            }
        }
    }
}

#[ffi_export]
pub fn loom_text_begin() {
    STATE.with_borrow_mut(|s| {
        s.text.clear();
        s.spans.clear();
        s.rows.clear();
        s.base = None;
    });
}

fn push(text: &str, style: Style) {
    STATE.with_borrow_mut(|s| {
        if text.is_empty() || s.text.len() + text.len() > MAX_TEXT {
            return;
        }
        let start = s.text.len();
        s.text.push_str(text);
        s.spans.push(Span { range: start..s.text.len(), style });
    });
}

fn text_style(family: char_p::Ref<'_>, size: f32, weight: f32, flags: u32, color: u32, background: u32, kern: f32) -> Style {
    let mut face: Font = font(SharedString::from(family.to_str()));
    face.weight = FontWeight(finite(weight).clamp(100., 900.));
    if flags & 1 != 0 {
        face.style = FontStyle::Italic;
    }
    let kern = finite(kern);
    let features = [("tnum", 1, flags & 8 != 0), ("liga", 0, kern != 0.), ("clig", 0, kern != 0.)];
    let chosen = features.into_iter().filter(|(_, _, chosen)| *chosen);
    face.features = FontFeatures::new(chosen.filter_map(|(tag, value, _)| Some((tag.parse().ok()?, value))));
    Style {
        font: face,
        size: finite(size).clamp(1., 400.),
        color: rgba(color).into(),
        background: rgba(background).into(),
        underline: flags & 2 != 0,
        strike: flags & 4 != 0,
        kern,
        attachment: None,
    }
}

#[ffi_export]
pub fn loom_text_span(
    text: char_p::Ref<'_>,
    family: char_p::Ref<'_>,
    size: f32,
    weight: f32,
    flags: u32,
    color: u32,
    background: u32,
    kern: f32,
) {
    push(text.to_str(), text_style(family, size, weight, flags, color, background, kern));
}

#[ffi_export]
pub fn loom_text_base(family: char_p::Ref<'_>, size: f32, weight: f32, flags: u32, color: u32) {
    let style = text_style(family, size, weight, flags, color, 0, 0.);
    STATE.with_borrow_mut(|s| s.base = Some(style));
}

#[ffi_export]
pub fn loom_text_line(start: u32, end: u32, truncated: bool, head: u32, tail: u32) {
    STATE.with_borrow_mut(|s| {
        let place = |index: u32, low: usize| {
            let mut index = (index as usize).clamp(low, s.text.len().max(low));
            while !s.text.is_char_boundary(index) {
                index += 1;
            }
            index
        };
        let start = place(start, 0);
        let end = place(end, start);
        let head = place(head, start).min(end);
        let cut = truncated.then(|| head..place(tail, head).min(end));
        s.rows.push(Row { range: start..end, cut });
    });
}

#[ffi_export]
pub fn loom_text_attachment(text: char_p::Ref<'_>, size: f32, width: f32) {
    push(
        text.to_str(),
        Style {
            font: font(".SystemUIFont"),
            size: finite(size).clamp(1., 400.),
            color: rgba(0).into(),
            background: rgba(0).into(),
            underline: false,
            strike: false,
            kern: 0.,
            attachment: Some(finite(width).max(0.)),
        },
    );
}

#[ffi_export]
pub fn loom_text_end() -> u32 {
    STATE.with_borrow_mut(|s| {
        let Some(system) = s.system.clone() else { return 0 };
        let Some(base) = s.base.take().or_else(|| s.spans.first().map(|span| span.style.clone())) else { return 0 };
        let shaper = Shaper { system: &system, text: &s.text, spans: &s.spans };
        let sources = s.blocks.values().filter(|b| b.source.is_some());
        let known = sources.max_by_key(|b| b.source.as_ref().map(|source| shaper.unchanged(source)));
        let mut block = shaper.block(&s.rows, &base, known.map(|b| &**b));
        if block.lines.len() > 2 {
            block.source = Some(Source { text: std::mem::take(&mut s.text), spans: std::mem::take(&mut s.spans), base });
        }
        s.next = s.next.wrapping_add(1).max(1);
        s.blocks.insert(s.next, Rc::new(block));
        s.next
    })
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct LoomTextCluster {
    pub start: u32,
    pub length: u32,
    pub advance: f32,
    pub rtl: bool,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LoomTextFace {
    pub ascent: f32,
    pub descent: f32,
    pub cap_height: f32,
}

#[ffi_export]
pub fn loom_text_shape(text: char_p::Ref<'_>, family: char_p::Ref<'_>, size: f32, weight: f32, flags: u32, kern: f32) -> u32 {
    let Some(system) = system() else { return 0 };
    let text = text.to_str();
    if text.is_empty() || text.len() > MAX_TEXT {
        return 0;
    }
    let spans = [Span { range: 0..text.len(), style: text_style(family, size, weight, flags, 0, 0, kern) }];
    let clusters = Shaper { system: &system, text, spans: &spans }.clusters();
    STATE.with_borrow_mut(|s| {
        s.clusters = clusters;
        s.clusters.len() as u32
    })
}

#[ffi_export]
pub fn loom_text_cluster(index: u32) -> LoomTextCluster {
    STATE.with_borrow(|s| s.clusters.get(index as usize).copied().unwrap_or_default())
}

#[ffi_export]
pub fn loom_text_breaks(text: char_p::Ref<'_>) -> u32 {
    let text = text.to_str();
    let (mut from, mut units) = (0, 0);
    let breaks = LineSegmenter::new_for_non_complex_scripts(Default::default()).segment_str(text).map(|index| {
        units += text[std::mem::replace(&mut from, index)..index].encode_utf16().count() as u32;
        units
    });
    let breaks: Vec<_> = breaks.filter(|&index| index > 0).collect();
    STATE.with_borrow_mut(|s| {
        s.breaks = breaks;
        s.breaks.len() as u32
    })
}

#[ffi_export]
pub fn loom_text_break(index: u32) -> u32 {
    STATE.with_borrow(|s| s.breaks.get(index as usize).copied().unwrap_or_default())
}

#[ffi_export]
pub fn loom_text_face(family: char_p::Ref<'_>, size: f32, weight: f32, flags: u32) -> LoomTextFace {
    let Some(system) = system() else { return LoomTextFace::default() };
    let style = text_style(family, size, weight, flags, 0, 0, 0.);
    let id = system.resolve_font(&style.font);
    LoomTextFace {
        ascent: system.ascent(id, px(style.size)).into(),
        descent: f32::from(system.descent(id, px(style.size))).abs(),
        cap_height: system.cap_height(id, px(style.size)).into(),
    }
}

#[ffi_export]
pub fn loom_text_free(id: u32) {
    STATE.with_borrow_mut(|s| s.blocks.remove(&id));
}

fn read<T: Default>(id: u32, f: impl FnOnce(&Block) -> T) -> T {
    block(id).map_or_else(T::default, |b| f(&b))
}

fn read_line<T: Default>(id: u32, line: u32, f: impl FnOnce(&Line) -> T) -> T {
    read(id, |b| b.lines.get(line as usize).map_or_else(T::default, |l| f(l)))
}

#[ffi_export]
pub fn loom_text_ascent(id: u32) -> f32 {
    read(id, |b| b.ascent)
}

#[ffi_export]
pub fn loom_text_descent(id: u32) -> f32 {
    read(id, |b| b.descent)
}

#[ffi_export]
pub fn loom_text_line_width(id: u32, line: u32) -> f32 {
    read_line(id, line, |l| l.width)
}

#[ffi_export]
pub fn loom_text_x(id: u32, line: u32, byte: u32) -> f32 {
    read_line(id, line, |l| l.x(byte as usize))
}

#[ffi_export]
pub fn loom_text_byte(id: u32, line: u32, x: f32) -> u32 {
    read_line(id, line, |l| l.index(finite(x)) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, TestDispatcher};

    fn system() -> Rc<WindowTextSystem> {
        let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, gpui_platform::current_text_system());
        cx.add_empty_window().update(|window, _| window.text_system().clone())
    }

    fn style(weight: f32, kern: f32) -> Style {
        let mut font = font(".SystemUIFont");
        font.weight = FontWeight(weight);
        Style { font, size: 13., color: rgba(255).into(), background: rgba(0).into(), underline: false, strike: false, kern, attachment: None }
    }

    fn rows(text: &str, width: usize) -> Vec<Row> {
        let mut rows = vec![];
        let mut from = 0;
        for end in text.char_indices().map(|(i, c)| i + c.len_utf8()).filter(|end| end % width < 2 || *end == text.len()) {
            rows.push(Row { range: from..end, cut: None });
            from = end;
        }
        rows
    }

    fn shown(block: &Block) -> Vec<(Row, f32, Vec<(usize, usize, f32, f32)>)> {
        let segments = |l: &Line| l.segments.iter().map(|s| (s.start, s.len, s.x, s.width)).collect();
        block.lines.iter().map(|l| (l.row.clone(), l.width, segments(l))).collect()
    }

    #[test]
    fn a_text_that_grows_keeps_its_first_lines() {
        let system = system();
        let base = style(400., 0.);
        let words = ["one", "שלום", "streaming", "مرحبا", "(12:45)", "layout,", "👩‍👩‍👧", "a-b", "end.\n"];
        let (mut text, mut known, mut kept) = (String::new(), None::<Block>, 0);
        for i in 0..160 {
            text = if i == 120 { text.replacen("streaming", "changed", 3) } else { format!("{text}{} ", words[(i * 5 + i / 7) % words.len()]) };
            let spans = [Span { range: 0..text.len(), style: base.clone() }];
            let shaper = Shaper { system: &system, text: &text, spans: &spans };
            let rows = rows(&text, 40);
            let mut block = shaper.block(&rows, &base, known.as_ref());
            assert_eq!(shown(&block), shown(&shaper.block(&rows, &base, None)), "{text}");
            kept += known.as_ref().map_or(0, |b| b.lines.iter().zip(&block.lines).filter(|(a, b)| Rc::ptr_eq(a, b)).count());
            block.source = Some(Source { text: text.clone(), spans: spans.into(), base: base.clone() });
            known = Some(block);
        }
        assert!(kept > 1000, "{kept}");
    }

    #[test]
    fn clusters_cover_the_text_and_add_up_to_its_width() {
        let system = system();
        for text in ["Résumé fi 👋🏽 e\u{301}", "שלום, one (12:45)", "مرحبا بالعالم لا", "日本語 a\nb"] {
            for kern in [0., 1.5] {
                let spans = [Span { range: 0..text.len(), style: style(400., kern) }];
                let shaper = Shaper { system: &system, text, spans: &spans };
                let clusters = shaper.clusters();
                let mut at = 0;
                for cluster in &clusters {
                    assert_eq!(cluster.start, at, "{text}");
                    at += cluster.length;
                }
                assert_eq!(at as usize, text.encode_utf16().count(), "{text}");
                let width: f32 = clusters.iter().map(|c| c.advance).sum();
                assert!((width - shaper.shape(0..text.len()).width).abs() < 0.01, "{text}");
            }
        }
    }

    #[test]
    fn a_cut_line_shows_its_head_the_ellipsis_and_its_tail() {
        let system = system();
        let text = "one two three";
        let spans = [Span { range: 0..text.len(), style: style(400., 0.) }];
        let shaper = Shaper { system: &system, text, spans: &spans };
        let row = Row { range: 0..text.len(), cut: Some(3..8) };
        let line = shaper.line(&row, &style(700., 0.));
        let parts: Vec<_> = line.segments.iter().map(|s| (s.start, s.len)).collect();
        assert_eq!(parts, [(0, 3), (3, 0), (8, 5)]);
        assert_eq!(line.segments[1].styles[0].1.font.weight.0, 700.);
        assert_eq!(line.width, line.segments[2].x + line.segments[2].width);
        assert_eq!(line.row, row);
    }

    fn colored(text: &str, changes: &[usize]) -> Vec<Span> {
        let ends = changes.iter().copied().chain([text.len()]);
        let starts = [0].into_iter().chain(changes.iter().copied());
        let color = |i: usize| if i % 2 == 0 { rgba(0x000000ff) } else { rgba(0x3390ecff) };
        starts.zip(ends).enumerate().map(|(i, (start, end))| Span { range: start..end, style: Style { color: color(i).into(), ..style(400., 0.) } }).collect()
    }

    #[test]
    fn a_text_keeps_its_layout_when_a_highlight_moves() {
        let system = system();
        for text in ["Mara met Ty and the office staff at the station", "Привет, встреча на станции", "مرحبا بالعالم"] {
            let segment = |changes: &[usize]| {
                let spans = colored(text, changes);
                Shaper { system: &system, text, spans: &spans }.shape(0..text.len()).segments.remove(0)
            };
            let plain = segment(&[]);
            let layout = plain.layout.clone().unwrap();
            let places: Vec<_> = text.char_indices().map(|(i, _)| i).filter(|i| *i > 0 && layout.runs.iter().any(|r| r.glyphs.iter().any(|g| g.index == *i))).collect();
            assert!(places.len() > 8, "{text}");
            for pair in places.windows(3).map(|p| [p[0], p[2]]) {
                let highlighted = segment(&pair);
                assert!(Arc::ptr_eq(&layout, highlighted.layout.as_ref().unwrap()), "{text} {pair:?}");
                assert_eq!(highlighted.width, plain.width);
                for glyph in layout.runs.iter().flat_map(|r| r.glyphs.iter()) {
                    let accent = highlighted.style(glyph.index).color == rgba(0x3390ecff).into();
                    assert_eq!(accent, (pair[0]..pair[1]).contains(&glyph.index), "{text} {pair:?}");
                }
            }
        }
    }

    #[test]
    fn a_click_on_a_kerned_letter_edge_returns_that_letter() {
        let system = system();
        let spans = [Span { range: 0..12, style: style(400., 10.) }];
        let line = Shaper { system: &system, text: "iiiiiiWWWWWW", spans: &spans }.shape(0..12);
        let found: Vec<_> = (0..=12).map(|byte| line.index(line.x(byte))).collect();
        assert_eq!(found, (0..=12).collect::<Vec<_>>());
    }

    #[test]
    fn only_a_color_change_inside_a_glyph_splits_the_text() {
        let system = system();
        let text = "Ty met 👩\u{200d}👩\u{200d}👧 there";
        let inside = text.find('\u{200d}').unwrap() + 3;
        let spans = colored(text, &[1, inside]);
        let shaper = Shaper { system: &system, text, spans: &spans };
        let styles: Vec<_> = spans.iter().map(|s| (s.range.end, s.style.clone())).collect();
        let whole = system.layout_line(SharedString::from(text), px(13.), &runs(&styles, &[]), None);
        assert_eq!(changes_inside_glyphs(&whole, &styles), [inside]);
        let split = system.layout_line(SharedString::from(text), px(13.), &runs(&styles, &[inside]), None);
        assert!(Arc::ptr_eq(&split, shaper.shape(0..text.len()).segments[0].layout.as_ref().unwrap()));
        assert_eq!(split.x_for_index(1), whole.x_for_index(1));
        assert_eq!(split.x_for_index(2), whole.x_for_index(2));
    }

    #[test]
    fn thousands_of_colors_in_one_line_are_placed_quickly() {
        let system = system();
        let text = "ab ".repeat(20_000);
        let changes: Vec<_> = (1..text.len()).filter(|i| i % 3 == 1).collect();
        let styles: Vec<_> = colored(&text, &changes).into_iter().map(|s| (s.range.end, s.style)).collect();
        let layout = system.layout_line(SharedString::from(text.clone()), px(13.), &runs(&styles, &[]), None);
        let begun = std::time::Instant::now();
        assert!(changes_inside_glyphs(&layout, &styles).is_empty());
        assert!(begun.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn line_breaks_and_carriage_returns_inside_a_segment_match_spaces_across_run_counts() {
        let system = system();
        let raw = "Mara\rmet\nTy\r\nand the office staff";
        let expected = "Mara met Ty  and the office staff";
        for cuts in [
            &[][..],
            &[5][..],
            &[5, 9, 13][..],
            &[2, 5, 9, 13, 17, 21][..],
        ] {
            let raw_spans = colored(raw, cuts);
            let expected_spans = colored(expected, cuts);
            let raw_styles: Vec<_> = raw_spans.iter().map(|s| (s.range.end, s.style.clone())).collect();
            let expected_styles: Vec<_> = expected_spans.iter().map(|s| (s.range.end, s.style.clone())).collect();
            let raw_shaper = Shaper { system: &system, text: raw, spans: &raw_spans };
            let expected_shaper = Shaper { system: &system, text: expected, spans: &expected_spans };
            let raw_segment = raw_shaper.segment(0., raw, 0, raw_styles);
            let expected_segment = expected_shaper.segment(0., expected, 0, expected_styles.clone());
            assert_eq!(raw_segment.len, raw.len());
            assert_eq!(raw_segment.width, expected_segment.width);
            assert!(Arc::ptr_eq(
                raw_segment.layout.as_ref().unwrap(),
                expected_segment.layout.as_ref().unwrap(),
            ));
            let direct = system.layout_line(SharedString::from(expected), px(13.), &runs(&expected_styles, &[]), None);
            assert!(Arc::ptr_eq(expected_segment.layout.as_ref().unwrap(), &direct));
        }
    }

    #[test]
    fn a_point_in_spaced_text_finds_the_letter_drawn_there() {
        let system = system();
        let text = "iiiiiiiiWWWWWWWW";
        let line = |kern: f32| {
            let spans = [Span { range: 0..text.len(), style: style(400., kern) }];
            Shaper { system: &system, text, spans: &spans }.shape(0..text.len())
        };
        let spaced = line(5.);
        assert!((spaced.width - line(0.).width - 5. * text.len() as f32).abs() < 0.01);
        for i in 0..text.len() {
            let (left, right) = (spaced.x(i), spaced.x(i + 1));
            assert_eq!(spaced.index(left + (right - left) * 0.25), i);
            assert_eq!(spaced.index(left + (right - left) * 0.75), i + 1);
        }
    }

    #[test]
    fn arabic_letters_stay_joined_where_a_word_is_cut() {
        let system = system();
        let text = "السلام عليكم مُحَمَّد";
        let spans = [Span { range: 0..text.len(), style: style(400., 0.) }];
        let shaper = Shaper { system: &system, text, spans: &spans };
        let glyphs = |line: &Line| -> Vec<(usize, u32)> {
            let runs = line.segments.iter().filter(|s| s.len > 0).flat_map(|s| s.layout.iter().map(move |l| (s.start, l)));
            let mut glyphs: Vec<_> = runs.flat_map(|(start, l)| l.runs.iter().flat_map(move |r| r.glyphs.iter().map(move |g| (start + g.index, g.id.0)))).collect();
            glyphs.sort_unstable();
            glyphs
        };
        let whole = glyphs(&shaper.shape(0..text.len()));
        for cut in text.char_indices().map(|(i, _)| i).filter(|&i| i > 0 && whole.iter().any(|(index, _)| *index == i)) {
            let parts = [0..cut, cut..text.len()].map(|range| glyphs(&shaper.shape(range)));
            assert_eq!(parts.concat(), whole, "{cut}");
            let row = Row { range: 0..text.len(), cut: Some(cut..text.len()) };
            assert_eq!(glyphs(&shaper.line(&row, &spans[0].style)), parts[0], "{cut}");
            let widths = [0..cut, cut..text.len(), 0..text.len()].map(|range| shaper.shape(range).width);
            assert!((widths[0] + widths[1] - widths[2]).abs() < 0.01, "{cut}");
        }
    }

    fn bundled() -> Rc<WindowTextSystem> {
        let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, gpui_platform::current_text_system());
        cx.update(super::super::window::load_fonts);
        cx.add_empty_window().update(|window, _| window.text_system().clone())
    }

    #[test]
    fn a_caret_stands_between_the_letters_of_a_ligature() {
        let system = bundled();
        for text in ["office fix", "e\u{301} fi", "👩\u{200d}👩\u{200d}👧 fi"] {
            let spans = [Span { range: 0..text.len(), style: style(400., 0.) }];
            let line = Shaper { system: &system, text, spans: &spans }.shape(0..text.len());
            let letters: Vec<usize> = GraphemeClusterSegmenter::new().segment_str(text).collect();
            for letter in letters.windows(2) {
                let (left, right) = (line.x(letter[0]), line.x(letter[1]));
                assert!(right - left > 1., "{text} {letter:?} {left} {right}");
                assert_eq!(line.index(left + (right - left) * 0.25), letter[0], "{text}");
                assert_eq!(line.index(left + (right - left) * 0.75), letter[1], "{text}");
            }
        }
    }

    #[test]
    fn kerning_follows_every_character() {
        install(bundled());
        let line = |text: &std::ffi::CStr, kern: f32| {
            loom_text_begin();
            loom_text_span(text.into(), c".SystemUIFont".into(), 20., 400., 0, 0xff, 0, kern);
            loom_text_line(0, u32::MAX, false, 0, 0);
            let id = loom_text_end();
            let line = block(id).unwrap().lines[0].clone();
            loom_text_free(id);
            line
        };
        let first_letter = |line: &Line| -> Vec<f32> {
            let glyphs = line.segments[0].layout.iter().flat_map(|l| &l.runs).flat_map(|r| r.glyphs.iter());
            glyphs.filter(|g| g.index == 0).map(|g| g.position.x.into()).collect()
        };
        let (accented, spaced) = (line(c"x\u{301}y", 0.), line(c"x\u{301}y", 4.));
        assert!((spaced.width - accented.width - 8.).abs() < 0.01);
        assert_eq!(first_letter(&spaced), first_letter(&accented));
        let ligature = line(c"fix", 4.);
        assert!(ligature.x(0) < ligature.x(1) && ligature.x(1) < ligature.x(2));
    }
}

#[cfg(all(test, feature = "capture"))]
mod painted_emoji_tests {
    use super::*;
    use gpui::{AppContext, Context, HeadlessAppContext, IntoElement, Render, Styled, canvas};
    use std::ffi::CStr;

    struct Label {
        text: &'static CStr,
        color: u32,
        opacity: f32,
    }

    impl Render for Label {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let Label { text, color, opacity } = *self;
            let paint = move |_, _, window: &mut Window, _: &mut gpui::App| {
                install(window.text_system().clone());
                loom_text_begin();
                loom_text_span(text.into(), c".SystemUIFont".into(), 20., 400., 0, color, 0, 0.);
                loom_text_line(0, u32::MAX, false, 0, 0);
                let id = loom_text_end();
                if let Some(block) = block(id) {
                    block.paint(0, 4., 28., 1., opacity, None, window);
                }
                loom_text_free(id);
            };
            canvas(|_, _, _| {}, paint).size_full()
        }
    }

    fn pixels(text: &'static CStr, color: u32, opacity: f32) -> Vec<u8> {
        let mut cx = HeadlessAppContext::with_platform(
            gpui_platform::current_text_system(),
            Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        let label = Label { text, color, opacity };
        let window = cx.open_window(size(px(80.), px(40.)), |_, cx| cx.new(|_| label)).unwrap();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx)).unwrap();
        cx.capture_screenshot(window.into()).unwrap().into_bytes()
    }

    #[test]
    fn transparent_emoji_are_not_painted() {
        let blank = pixels(c" ", 0xff, 1.);
        assert_ne!(pixels(c"👋", 0xff, 1.), blank);
        let hidden = [pixels(c"👋", 0, 1.), pixels(c"👋", 0xff, 0.)];
        assert_eq!(hidden.map(|shown| shown != blank), [false, false]);
    }
}
