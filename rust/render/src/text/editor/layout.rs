use super::{
    lines::{Edges, Edit, Given, Height, Line, Paragraph, Window, common, union},
    selection::Typing,
    source::{Edge, Font, ParagraphStyle, Styled, Text, breaks_line},
};
use crate::text::line_geometry::Caret;
use loom_runtime::{
    controls::{Point, tooltip::starts_right_to_left},
    model::Frame,
};
use std::{ops::Range, sync::Arc};

pub const UNLIMITED: f64 = 10_000_000.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Room {
    pub x: f64,
    pub width: f64,
    pub before: f64,
    pub after: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    pub plain: Room,
    pub first: Room,
    pub following: Room,
    pub blocks: Vec<Range<usize>>,
}

impl Rules {
    fn room(&self, character: usize, edge: impl Fn(&Range<usize>) -> usize) -> &Room {
        let index = self.blocks.partition_point(|block| block.end <= character);
        match self.blocks.get(index).filter(|it| it.start <= character) {
            Some(block) if edge(block) == character => &self.first,
            Some(_) => &self.following,
            None => &self.plain,
        }
    }

    fn opening(&self, character: usize) -> &Room {
        self.room(character, |block| block.start)
    }

    fn closing(&self, character: usize) -> &Room {
        self.room(character, |block| block.end - 1)
    }

    fn within(&self, range: &Range<usize>) -> Vec<Range<usize>> {
        let first = self
            .blocks
            .partition_point(|block| block.end <= range.start);
        self.blocks[first..]
            .iter()
            .take_while(|block| block.start < range.end)
            .map(|block| {
                (block.start + 1).saturating_sub(range.start)
                    ..block.end.min(range.end + 1) - range.start
            })
            .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub width: f64,
    pub padding: f64,
    pub one_line: bool,
    pub rules: Option<Rules>,
    pub plain: Arc<Font>,
}

impl Settings {
    pub(super) fn rect(&self, height: f64, character: usize) -> Frame {
        let full = Frame {
            x: 0.,
            y: 0.,
            width: if self.width > 0. {
                self.width
            } else {
                UNLIMITED
            },
            height,
        };
        let room = self.rules.as_ref().map(|rules| rules.opening(character));
        room.map_or(full, |room| {
            let width = full.width + room.width;
            Frame {
                x: room.x + width.min(0.),
                width: width.abs(),
                ..full
            }
        })
    }

    fn lays_like(&self, other: &Self) -> bool {
        let rooms = |it: &Self| {
            it.rules
                .as_ref()
                .map(|it| [it.plain, it.first, it.following])
        };
        rooms(self) == rooms(other)
            && self.width == other.width
            && self.padding == other.padding
            && self.one_line == other.one_line
            && self.plain == other.plain
    }

    pub(super) fn blocks(&self, range: &Range<usize>) -> Vec<Range<usize>> {
        self.rules
            .as_ref()
            .map_or_else(Vec::new, |rules| rules.within(range))
    }

    pub(super) fn edges(&self, rect: &Frame, style: &ParagraphStyle, first: bool) -> Edges {
        let left = rect.x + self.padding + style.start(first);
        let start = if style.tail_indent > 0. {
            rect.x + self.padding
        } else {
            rect.x + rect.width - self.padding
        };
        Edges {
            left,
            right: left.max(start + style.tail_indent),
        }
    }

    pub(super) fn before(&self, style: &ParagraphStyle, first: bool, character: usize) -> f64 {
        match &self.rules {
            Some(rules) => rules.opening(character).before,
            None if first => 0.,
            None => style.before,
        }
    }

    pub(super) fn after(&self, style: &ParagraphStyle, character: usize) -> f64 {
        self.rules
            .as_ref()
            .map_or(style.after, |rules| rules.closing(character).after)
    }
}

struct Entry {
    length: usize,
    known: Option<Arc<Paragraph>>,
    edited: Option<(Arc<Paragraph>, Edit)>,
}

impl Entry {
    fn new(length: usize) -> Self {
        Self {
            length,
            known: None,
            edited: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub range: Range<usize>,
    pub rect: Frame,
    pub used: Frame,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub row: Row,
    pub range: Range<usize>,
    pub line: Frame,
    pub bounds: Frame,
    pub baseline: f64,
    pub continues: bool,
    pub words: Vec<(Range<usize>, f64)>,
}

impl Segment {
    pub fn whole(&self) -> Frame {
        Frame {
            x: self.bounds.x,
            width: self.bounds.width,
            ..self.line
        }
    }
}

#[derive(Default)]
pub struct Layout {
    text: Text,
    settings: Settings,
    entries: Vec<Entry>,
    starts: Vec<usize>,
    tops: Vec<f64>,
    used: Option<Option<Frame>>,
    given: Option<(Frame, Frame)>,
    pub typing: Typing,
}

struct Place {
    paragraph: Arc<Paragraph>,
    window: usize,
    line: usize,
    start: usize,
    top: f64,
}

impl Place {
    fn window(&self) -> &Window {
        &self.paragraph.windows[self.window]
    }

    fn line(&self) -> &Line {
        &self.window().lines[self.line]
    }

    fn row(&self) -> Row {
        let line = self.line();
        Row {
            range: moved(&line.range, self.start),
            rect: self.lowered(&line.rect),
            used: self.lowered(&line.used),
        }
    }

    fn lowered(&self, frame: &Frame) -> Frame {
        Frame {
            y: frame.y + self.top,
            ..*frame
        }
    }
}

fn moved(range: &Range<usize>, start: usize) -> Range<usize> {
    range.start + start..range.end + start
}

impl Layout {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            starts: vec![0],
            tops: vec![0.],
            ..Self::default()
        }
    }

    pub fn text(&self) -> &Text {
        &self.text
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn set(&mut self, settings: Settings) {
        let old = std::mem::replace(&mut self.settings, settings);
        let is_same = old == self.settings && old.rules.is_none();
        if is_same || self.given.is_some() {
            return;
        }
        let kept = old.lays_like(&self.settings);
        for (index, entry) in self.entries.iter_mut().enumerate() {
            let range = self.starts[index]..self.starts[index] + entry.length;
            let known = entry.known.as_ref();
            if !kept || known.is_some_and(|known| known.blocks != self.settings.blocks(&range)) {
                *entry = Entry::new(entry.length);
            }
        }
        self.moved(0);
    }

    pub fn give(&mut self, used: Frame, extra: Frame, lines: &[Given]) {
        self.given = Some((used, extra));
        let is_joined = |line: &Given, next: &Given| {
            self.paragraph(line.range.start) == self.paragraph(next.range.start)
        };
        let paragraphs: Vec<_> = lines.chunk_by(is_joined).collect();
        for lines in paragraphs {
            let index = self.paragraph(lines[0].range.start);
            let whole = self.starts[index]
                ..self.starts[index] + self.entries.get(index).map_or(0, |entry| entry.length);
            let is_whole = lines[0].range.start == whole.start
                && lines[lines.len() - 1].range.end == whole.end
                && lines
                    .windows(2)
                    .all(|pair| pair[0].range.end == pair[1].range.start);
            if is_whole && !whole.is_empty() {
                self.entries[index] = Entry {
                    known: Some(Arc::new(Paragraph::given(&self.text, whole, lines))),
                    ..Entry::new(self.entries[index].length)
                };
            }
        }
        self.moved(0);
    }

    pub(super) fn is_given(&self) -> bool {
        self.given.is_some()
    }

    pub fn invalidate(&mut self) {
        for entry in &mut self.entries {
            *entry = Entry::new(entry.length);
        }
        self.moved(0);
    }

    pub fn replace(
        &mut self,
        range: Range<usize>,
        units: &[u16],
        styles: impl IntoIterator<Item = Styled>,
    ) {
        let last = self.text.len();
        let region = self.paragraphs(range.start.saturating_sub(1), last.min(range.end));
        self.text.replace(range.clone(), units, styles);
        self.split(region, range, units.len());
    }

    fn paragraphs(&self, first: usize, last: usize) -> Range<usize> {
        if self.entries.is_empty() {
            0..0
        } else {
            self.paragraph(first)..self.paragraph(last) + 1
        }
    }

    fn paragraph(&self, character: usize) -> usize {
        self.starts
            .partition_point(|&start| start <= character)
            .saturating_sub(1)
            .min(self.entries.len().saturating_sub(1))
    }

    fn split(&mut self, region: Range<usize>, edit: Range<usize>, length: usize) {
        let delta = length as isize - edit.len() as isize;
        let end = self.starts[region.end].saturating_add_signed(delta);
        let mut fresh = Vec::new();
        let mut location = self.starts[region.start];
        while location < end {
            let next = self.text.paragraph(location).2;
            fresh.push(Entry::new(next - location));
            location = next;
        }
        if fresh.len() == region.len() {
            for (entry, old) in fresh.iter_mut().zip(region.clone()) {
                let (start, length) = (self.starts[old], self.entries[old].length);
                let known = self.entries[old].known.take();
                if (edit.start >= start + length || edit.end <= start) && entry.length == length {
                    entry.known = known;
                } else if edit.start >= start && edit.end <= start + length {
                    entry.edited = known.map(|known| {
                        (
                            known,
                            Edit {
                                location: edit.start - start,
                                length: edit.len().saturating_add_signed(delta),
                                delta,
                            },
                        )
                    });
                }
            }
        }
        self.entries.splice(region.clone(), fresh);
        self.starts.truncate(region.start + 1);
        let mut start = self.starts[region.start];
        self.starts
            .extend(self.entries[region.start..].iter().map(|entry| {
                start += entry.length;
                start
            }));
        self.moved(region.start.saturating_sub(1));
    }

    fn moved(&mut self, index: usize) {
        self.tops.truncate(index + 1);
        self.used = None;
    }

    fn typeset(&mut self, index: usize) -> Arc<Paragraph> {
        let entry = &mut self.entries[index];
        if let Some(known) = entry
            .known
            .as_ref()
            .filter(|known| known.first == (index == 0) || !known.spaced)
        {
            return known.clone();
        }
        let range = self.starts[index]..self.starts[index] + entry.length;
        let paragraph = Arc::new(Paragraph::new(
            &self.text,
            range,
            index == 0,
            &self.settings,
            entry.edited.take(),
        ));
        entry.known = Some(paragraph.clone());
        paragraph
    }

    fn top(&mut self, index: usize) -> f64 {
        while self.tops.len() <= index {
            let last = self.tops.len() - 1;
            let height = self.typeset(last).height;
            self.tops.push(self.tops[last] + height);
        }
        self.tops[index]
    }

    fn shown(&self) -> Range<usize> {
        0..if self.settings.one_line {
            self.entries.len().min(1)
        } else {
            self.entries.len()
        }
    }

    fn place(&mut self, character: usize) -> Option<Place> {
        if self.entries.is_empty() {
            return None;
        }
        let index = self.paragraph(character);
        let paragraph = self.typeset(index);
        let local = character - self.starts[index];
        let window = paragraph
            .windows
            .partition_point(|window| window.start <= local)
            .saturating_sub(1);
        let start = paragraph.windows[window].start;
        let line = paragraph.windows[window]
            .lines
            .partition_point(|line| line.range.start <= local - start)
            .saturating_sub(1);
        let top = self.top(index) + paragraph.windows[window].top;
        Some(Place {
            window,
            line,
            start: self.starts[index] + start,
            top,
            paragraph,
        })
    }

    fn visit(&mut self, range: &Range<usize>, mut body: impl FnMut(&Place, Range<usize>)) {
        if range.is_empty() || self.entries.is_empty() {
            return;
        }
        let shown = common(&self.paragraphs(range.start, range.end - 1), &self.shown());
        for index in shown {
            let paragraph = self.typeset(index);
            let (top, first) = (self.top(index), self.starts[index]);
            let from = paragraph
                .windows
                .partition_point(|window| window.start + first <= range.start)
                .saturating_sub(1);
            for window in from..paragraph.windows.len() {
                let start = first + paragraph.windows[window].start;
                if start >= range.end {
                    break;
                }
                let local = range.start.saturating_sub(start)..range.end - start;
                let lines = paragraph.windows[window].lines.len();
                let from = paragraph.windows[window]
                    .lines
                    .partition_point(|line| line.range.start <= local.start)
                    .saturating_sub(1);
                for line in from..lines {
                    let place = Place {
                        window,
                        line,
                        start,
                        top: top + paragraph.windows[window].top,
                        paragraph: paragraph.clone(),
                    };
                    let part = common(&place.line().range, &local);
                    if part.is_empty() {
                        break;
                    }
                    body(&place, part);
                }
            }
        }
    }

    pub fn used(&mut self) -> Option<Frame> {
        if let Some((used, _)) = self.given {
            return Some(used);
        }
        if let Some(used) = self.used {
            return used;
        }
        let mut result = None;
        for index in self.shown() {
            let top = self.top(index);
            if let Some(used) = self.typeset(index).used {
                result = Some(union(
                    result,
                    Frame {
                        y: used.y + top,
                        ..used
                    },
                ));
            }
        }
        if let Some((_, used)) = self.ending() {
            result = Some(union(result, used));
        }
        self.used = Some(result);
        result
    }

    pub fn last_empty_line(&mut self) -> Frame {
        self.ending().map_or(Frame::default(), |ending| ending.0)
    }

    pub(super) fn ending(&mut self) -> Option<(Frame, Frame)> {
        if let Some((_, extra)) = self.given {
            return (extra.height > 0.).then_some((extra, extra));
        }
        let length = self.text.len();
        if length > 0 && (self.settings.one_line || !breaks_line(self.text.units()[length - 1])) {
            return None;
        }
        let last = length
            .checked_sub(1)
            .and_then(|last| self.text.style(last))
            .cloned();
        let style = last
            .as_ref()
            .map(|style| style.paragraph)
            .unwrap_or_default();
        let height = Height::of(
            last.as_ref()
                .map_or(&self.settings.plain, |style| &style.font),
        )
        .ending(&style);
        let before = self.settings.before(&style, length == 0, length);
        let top = self.top(self.entries.len());
        let rect = self.settings.rect(before + height, length);
        let edges = self.settings.edges(&rect, &style, true);
        let x = match style.edge() {
            Edge::Right => edges.right,
            Edge::Center => (edges.left + edges.right) / 2.,
            _ => edges.left,
        };
        let padding = self.settings.padding;
        Some((
            Frame { y: top, ..rect },
            Frame {
                x: x - padding,
                y: top + before,
                width: padding * 2.,
                height,
            },
        ))
    }

    pub fn typed_height(font: &Font) -> f64 {
        Height::of(font).typed()
    }

    pub fn line(&mut self, character: usize) -> Row {
        let Some(place) = self.place(character) else {
            return Row {
                range: 0..0,
                rect: self.last_empty_line(),
                used: self.used().unwrap_or_default(),
            };
        };
        place.row()
    }

    pub fn segments(&mut self, range: &Range<usize>) -> Vec<Segment> {
        self.frame_segments(range, false)
    }

    pub fn frame_segments(&mut self, range: &Range<usize>, include_words: bool) -> Vec<Segment> {
        let mut segments = Vec::new();
        self.visit(range, |place, part| {
            let line = place.line();
            let Some((extent, min, max)) = line.extent(&part) else {
                return;
            };
            let row = place.row();
            segments.push(Segment {
                range: moved(&extent, place.start),
                line: row.rect,
                bounds: Frame {
                    x: min,
                    width: max - min,
                    ..row.used
                },
                baseline: row.rect.y + line.baseline + place.window().drop(part.start),
                continues: range.end > row.range.end,
                words: if include_words && part == line.range {
                    line.words()
                        .map(|(range, x)| (moved(range, place.start), x))
                        .collect()
                } else {
                    Vec::new()
                },
                row,
            });
        });
        segments
    }

    pub fn frame(&mut self, range: &Range<usize>) -> Option<Frame> {
        self.segments(range)
            .iter()
            .fold(None, |all, segment| Some(union(all, segment.bounds)))
    }

    pub fn boxes(&mut self, range: &Range<usize>) -> Vec<Frame> {
        let mut boxes = Vec::new();
        self.visit(range, |place, part| {
            let used = place.lowered(&place.line().used);
            let cells = place
                .line()
                .cells()
                .iter()
                .filter(|cell| !common(&cell.range(), &part).is_empty());
            boxes.extend(cells.map(|cell| Frame {
                x: cell.min,
                width: cell.max - cell.min,
                ..used
            }));
        });
        boxes
    }

    pub fn glyph(&mut self, character: usize) -> Point {
        let Some(place) = self.place(character) else {
            return Point::default();
        };
        let (line, local) = (place.line(), character - place.start);
        let Some(cell) = line.cell(local) else {
            return Point::default();
        };
        let x = if cell.start == local || cell.rtl {
            cell.min
        } else {
            cell.max
        };
        Point {
            x: x - line.rect.x,
            y: line.baseline + place.window().drop(local),
        }
    }

    pub fn trailing(&mut self, character: usize) -> f64 {
        self.place(character)
            .and_then(|place| {
                place
                    .line()
                    .cell(character - place.start)
                    .map(|cell| cell.max)
            })
            .unwrap_or(0.)
    }

    pub(super) fn line_caret(&mut self, line: usize, at: usize) -> Caret {
        self.place(line).map_or(Caret::default(), |place| {
            place.line().caret(at - place.start)
        })
    }

    pub(super) fn right_to_left(&mut self, range: &Range<usize>) -> Vec<Range<usize>> {
        let Some(place) = self.place(range.start) else {
            return Vec::new();
        };
        place
            .line()
            .right_to_left()
            .iter()
            .map(|run| common(&moved(run, place.start), range))
            .filter(|run| !run.is_empty())
            .collect()
    }

    pub fn hit(&mut self, point: Point) -> (usize, f64) {
        if self.entries.is_empty() || point.y < 0. {
            return (0, 0.);
        }
        while self.tops.len() <= self.entries.len() && self.tops[self.tops.len() - 1] <= point.y {
            self.top(self.tops.len());
        }
        if self.tops[self.tops.len() - 1] <= point.y {
            return (self.text.len() - 1, 1.);
        }
        let index = self.tops.partition_point(|&top| top <= point.y) - 1;
        let (paragraph, y) = (self.typeset(index), point.y - self.tops[index]);
        let window = paragraph.window_at(y);
        let (character, fraction) = window.line_at(y - window.top).hit(point.x);
        (self.starts[index] + window.start + character, fraction)
    }

    pub fn attachments(&mut self) -> Vec<(usize, Frame, Point)> {
        let items: Vec<_> = self
            .text
            .runs(0..self.text.len())
            .filter(|(_, style)| style.attachment.is_some())
            .flat_map(|(range, _)| range)
            .collect();
        items
            .into_iter()
            .map(|at| {
                let Some(place) = self.place(at) else {
                    return (at, self.last_empty_line(), Point::default());
                };
                let line = place.line();
                let rect = place.lowered(&line.rect);
                let local = at - place.start;
                let glyph = match line.cell(local) {
                    Some(cell) => {
                        let x = if cell.start == local || cell.rtl {
                            cell.min
                        } else {
                            cell.max
                        };
                        Point {
                            x: x - line.rect.x,
                            y: line.baseline + place.window().drop(local),
                        }
                    }
                    None => Point::default(),
                };
                (at, rect, glyph)
            })
            .collect()
    }

    pub(super) fn drawn(&mut self, area: Frame, mut body: impl FnMut(&Text, &Line, usize, f64)) {
        let bottom = area.y + area.height;
        for index in self.shown() {
            let top = self.top(index);
            if top >= bottom {
                return;
            }
            let paragraph = self.typeset(index);
            if top + paragraph.height <= area.y {
                continue;
            }
            for window in &paragraph.windows {
                let top = top + window.top;
                let shown = window.lines.iter().filter(|line| {
                    line.rect.y + top < bottom && line.rect.y + line.rect.height + top > area.y
                });
                for line in shown {
                    body(&self.text, line, self.starts[index] + window.start, top);
                }
            }
        }
    }

    pub fn is_right_to_left(&self, index: usize) -> bool {
        let (start, contents, end) = self.text.paragraph(index);
        let base = self
            .text
            .style(start)
            .and_then(|style| style.paragraph.base);
        end > start
            && base.unwrap_or_else(|| starts_right_to_left(&self.text.string(start..contents)))
    }

    #[cfg(test)]
    pub(super) fn paragraph_known(&self, index: usize) -> Option<Arc<Paragraph>> {
        self.entries[index].known.clone()
    }

    pub fn paragraph_at(&self, index: usize) -> Range<usize> {
        if self.entries.is_empty() {
            return 0..0;
        }
        let paragraph = self.paragraph(index);
        self.starts[paragraph]..self.starts[paragraph + 1]
    }
}
