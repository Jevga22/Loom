#![forbid(unsafe_code)]

use crate::{LoomBridgeAnswer, bytes, find, keep, spelling, with};
use loom_render::text::editor::{
    Attachment, Cell, Edge, Editor, Font, Given, Hit, Layout, ParagraphStyle, Room, Rules, Selection,
    Place, Settings, Style, Styled, Typing, Underline, Words,
};
use loom_runtime::{controls::{Point, text_checking::{self, Span}}, model::Frame};
use loom_spelling::{Speller, Turn};
use std::{
    ops::Range,
    time::Duration,
    sync::{Arc, Mutex, PoisonError},
};

struct Input<'a>(&'a [u8]);

impl Input<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*head)
    }

    fn flag(&mut self) -> Option<bool> {
        self.take::<1>().map(|byte| byte != [0])
    }

    fn count(&mut self) -> Option<usize> {
        self.take().map(|bytes| u32::from_le_bytes(bytes) as usize)
    }

    fn number(&mut self) -> Option<f64> {
        self.take()
            .map(f64::from_le_bytes)
            .filter(|number| number.is_finite())
    }

    fn text(&mut self) -> Option<String> {
        let count = self.count()?;
        let (text, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        String::from_utf8(text.to_vec()).ok()
    }

    fn list<T>(&mut self, mut item: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.count()?;
        (0..count).map(|_| item(self)).collect()
    }

    fn some<T>(&mut self, item: impl FnOnce(&mut Self) -> Option<T>) -> Option<Option<T>> {
        if self.flag()? {
            item(self).map(Some)
        } else {
            Some(None)
        }
    }

    fn range(&mut self) -> Option<Range<usize>> {
        let range = self.count()?..self.count()?;
        (range.start <= range.end).then_some(range)
    }

    fn point(&mut self) -> Option<Point> {
        Some(Point {
            x: self.number()?,
            y: self.number()?,
        })
    }

    fn frame(&mut self) -> Option<Frame> {
        Some(Frame {
            x: self.number()?,
            y: self.number()?,
            width: self.number()?,
            height: self.number()?,
        })
    }

    fn font(&mut self) -> Option<Arc<Font>> {
        Some(Arc::new(Font {
            face: self.text()?,
            family: self.text()?,
            features: self.text()?,
            size: self.number()?,
            weight: self.number()?,
            flags: self.count()? as u32,
            monospaced: self.flag()?,
            ascender: self.number()?,
            descender: self.number()?,
            leading: self.number()?,
            underline: self.number()?,
            thickness: self.number()?,
        }))
    }

    fn paragraph(&mut self) -> Option<ParagraphStyle> {
        Some(ParagraphStyle {
            alignment: match self.take()? {
                [0] => Edge::Natural,
                [1] => Edge::Left,
                [2] => Edge::Right,
                [3] => Edge::Center,
                _ => return None,
            },
            justified: self.flag()?,
            base: self.some(Self::flag)?,
            first_indent: self.number()?,
            indent: self.number()?,
            tail_indent: self.number()?,
            line_spacing: self.number()?,
            before: self.number()?,
            after: self.number()?,
            multiple: self.number()?,
            minimum: self.number()?,
            maximum: self.number()?,
        })
    }

    fn style(&mut self, fonts: &[Arc<Font>]) -> Option<Arc<Style>> {
        Some(Arc::new(Style {
            font: fonts.get(self.count()?)?.clone(),
            kern: self.number()?,
            color: self.some(|i| Some([i.number()?, i.number()?, i.number()?, i.number()?]))?,
            decorations: u32::from(self.flag()?) * 2 | u32::from(self.flag()?) * 4,
            paragraph: self.paragraph()?,
            attachment: self.some(|input| {
                Some(Attachment {
                    width: input.number()?,
                    height: input.number()?,
                    offset: input.number()?,
                })
            })?,
        }))
    }

    fn room(&mut self) -> Option<Room> {
        Some(Room {
            x: self.number()?,
            width: self.number()?,
            before: self.number()?,
            after: self.number()?,
        })
    }

    fn rules(&mut self) -> Option<Rules> {
        Some(Rules {
            plain: self.room()?,
            first: self.room()?,
            following: self.room()?,
            blocks: self.list(Self::range)?,
        })
    }

    fn line(&mut self) -> Option<Given> {
        Some(Given {
            range: self.range()?,
            rect: self.frame()?,
            used: self.frame()?,
            baseline: self.number()?,
            cells: self.list(|input| {
                let range = input.range()?;
                Some(Cell {
                    start: range.start,
                    length: range.len(),
                    min: input.number()?,
                    max: input.number()?,
                    rtl: input.flag()?,
                })
            })?,
            carets: self.list(|input| Some((input.count()?, input.number()?)))?,
            turned: self.list(Self::range)?,
        })
    }

    fn mark_op(&mut self) -> Option<MarkOp> {
        match self.take()? {
            [0] => Some(MarkOp::ClearUnderlines),
            [1] => Some(MarkOp::Underline(self.range()?, Underline::Marked)),
            [2] => Some(MarkOp::Underline(self.range()?, Underline::Clause)),
            [3] => Some(MarkOp::Ink(
                self.range()?,
                self.some(|i| Some([i.number()?, i.number()?, i.number()?, i.number()?]))?,
            )),
            [4] => Some(MarkOp::Edit(self.range()?, self.count()?)),
            _ => None,
        }
    }

    fn end<T>(&self, value: T) -> Option<T> {
        self.0.is_empty().then_some(value)
    }
}

#[derive(Default)]
struct Output(Vec<u8>);

impl Output {
    fn flag(&mut self, flag: bool) { self.0.push(flag.into()); }

    fn count(&mut self, count: usize) { self.0.extend((count as u32).to_le_bytes()); }

    fn number(&mut self, number: f64) { self.0.extend(number.to_le_bytes()); }

    fn list<T>(&mut self, items: impl ExactSizeIterator<Item = T>, mut item: impl FnMut(&mut Self, T)) {
        self.count(items.len());
        for value in items {
            item(self, value);
        }
    }

    fn some<T>(&mut self, value: Option<T>, item: impl FnOnce(&mut Self, T)) {
        self.flag(value.is_some());
        if let Some(value) = value {
            item(self, value);
        }
    }

    fn range(&mut self, range: &Range<usize>) {
        self.count(range.start);
        self.count(range.end);
    }

    fn point(&mut self, point: Point) {
        self.number(point.x);
        self.number(point.y);
    }

    fn frame(&mut self, frame: Frame) {
        for number in [frame.x, frame.y, frame.width, frame.height] {
            self.number(number);
        }
    }
}

enum MarkOp {
    ClearUnderlines,
    Underline(Range<usize>, Underline),
    Ink(Range<usize>, Option<[f64; 4]>),
    Edit(Range<usize>, usize),
}

struct State {
    range: Range<usize>,
    units: Vec<u16>,
    runs: Vec<Styled>,
    settings: Settings,
    typing: Typing,
    given: Option<(Frame, Frame, Vec<Given>)>,
    marks: Vec<MarkOp>,
}

impl State {
    fn read(input: &mut Input) -> Option<Self> {
        let range = input.range()?;
        let units = input.list(|input| input.take().map(u16::from_le_bytes))?;
        let fonts = input.list(Input::font)?;
        let styles = input.list(|input| input.style(&fonts))?;
        let runs = input.list(|input| Some((input.count()?, styles.get(input.count()?)?.clone())))?;
        let settings = Settings {
            width: input.number()?,
            padding: input.number()?,
            one_line: input.flag()?,
            plain: fonts.get(input.count()?)?.clone(),
            rules: input.some(Input::rules)?,
        };
        let style = styles.get(input.count()?)?.clone();
        let plain = fonts.get(input.count()?)?;
        let caret_width = input.number()?;
        let heights = input.some(Input::point)?;
        let given = input.some(|input| Some((input.frame()?, input.frame()?, input.list(Input::line)?)))?;
        let marks = input.list(Input::mark_op)?;
        let typing = Typing {
            height: heights.map_or_else(|| Layout::typed_height(&style.font), |heights| heights.x),
            line_height: heights.map_or_else(|| Layout::typed_height(plain), |heights| heights.y),
            style,
            caret_width,
        };
        input.end(Self { range, units, runs, settings, typing, given, marks })
    }

    fn apply(self, editor: &mut Editor) -> Option<()> {
        let layout = &mut editor.layout;
        let length = self.runs.iter().try_fold(0, |all: usize, run| all.checked_add(run.0))?;
        if self.range.end > layout.text().len() || length != self.units.len() {
            return None;
        }
        if !self.range.is_empty() || !self.units.is_empty() {
            layout.replace(self.range, &self.units, self.runs);
        }
        layout.set(self.settings);
        layout.typing = self.typing;
        if let Some((used, extra, lines)) = self.given {
            layout.give(used, extra, &lines);
        }
        for mark in self.marks {
            match mark {
                MarkOp::ClearUnderlines => editor.underlines.clear_all(),
                MarkOp::Underline(range, kind) => editor.underlines.set(range, kind),
                MarkOp::Ink(range, Some(color)) => editor.inks.set(range, color),
                MarkOp::Ink(range, None) => editor.inks.clear(range),
                MarkOp::Edit(range, inserted) => {
                    editor.underlines.edit(range.clone(), inserted);
                    editor.inks.edit(range, inserted);
                }
            }
        }
        Some(())
    }
}

pub(crate) struct Kept(pub(crate) Mutex<Editor>, Mutex<spelling::Asked>);

fn answer(id: u64, work: impl FnOnce(&mut Editor, &mut Output) -> Option<()>) -> LoomBridgeAnswer {
    bytes(|| {
        with::<Kept, _>(id, |editor| {
            let mut output = Output::default();
            work(&mut editor.0.lock().unwrap_or_else(PoisonError::into_inner), &mut output)?;
            Some(output.0)
        })?
    })
}

pub fn open(previous: u64, _: &[u8]) -> LoomBridgeAnswer {
    let mut editor = Editor::new(Layout::new(Settings::default()));
    if previous != 0 {
        edit(previous, |old| {
            editor.marks = std::mem::take(&mut old.marks);
            editor.checking = std::mem::take(&mut old.checking);
            editor.corrections = std::mem::take(&mut old.corrections);
            editor.wheel = std::mem::take(&mut old.wheel);
            editor.underlines = old.underlines.clone();
            editor.inks = old.inks.clone();
        });
    }
    keep(|_: &Kept| 0, || Some(Kept(Mutex::new(editor), Default::default())))
}

pub fn edit<T: Default>(id: u64, work: impl FnOnce(&mut Editor) -> T) -> T {
    with::<Kept, _>(id, |editor| {
        work(&mut editor.0.lock().unwrap_or_else(PoisonError::into_inner))
    }).unwrap_or_default()
}

#[repr(C)]
pub struct Proposal {
    token: LoomBridgeAnswer,
    start: usize,
    length: usize,
    pending: bool,
}

impl Proposal {
    pub const NONE: Self = Self { token: LoomBridgeAnswer::empty(crate::DONE), start: 0, length: 0, pending: false };
}

struct Correction {
    place: Option<Arc<Place>>,
    search: Arc<spelling::Search>,
}

pub(crate) fn proposal(place: Option<Arc<Place>>, speller: Option<Arc<Speller>>, letters: Vec<u16>) -> LoomBridgeAnswer {
    let found = Arc::new(Correction { place, search: spelling::search(speller, letters) });
    keep(|_| 0, || Some(found))
}

pub fn completed(id: u64, caret: usize, typed: bool, speller: u64) -> Proposal {
    let place = edit(id, |editor| {
        let units = editor.layout.text().units();
        if !typed { return editor.corrections.resume(units, caret) }
        let start = editor.layout.paragraph_at(caret.checked_sub(1)?).start.max(caret.saturating_sub(600));
        editor.corrections.start(units, start..caret)
    });
    let Some(place) = place else { return Proposal::NONE };
    let Some(end) = place.letters.len().checked_sub(1) else { return Proposal::NONE };
    let turn = Turn { range: end..end, caret: usize::MAX, most: usize::MAX, longest: Duration::MAX };
    let Some((wrong, pending)) = spelling::look(speller, &place.letters, &turn) else { return Proposal::NONE };
    let waiting = Proposal { pending, ..Proposal::NONE };
    let Some(word) = wrong.last() else { return waiting };
    let range = place.start + word.start..place.start + word.end;
    if !edit(id, |editor| editor.corrections.check(&place, editor.layout.text().units(), caret, range.clone())) { return waiting }
    let letters = place.letters.clone();
    Proposal { token: proposal(Some(place), find(speller), letters), start: range.start, length: range.len(), pending: false }
}

pub fn correction(id: u64, token: u64, speller: u64, caret: usize, range: Range<usize>) -> LoomBridgeAnswer {
    spelling::numbers(|| {
        if token == 0 {
            let word = edit(id, |editor| editor.layout.text().units().get(range).map(<[u16]>::to_vec))?;
            return with(id, |kept: &Kept| spelling::guesses(&mut kept.1.lock().unwrap_or_else(PoisonError::into_inner), speller, &word));
        }
        with(token, |found: &Arc<Correction>| {
            let lines = spelling::lines(&found.search);
            let stands = lines[0] != spelling::ANSWERED
                || found.place.as_ref().is_none_or(|place| edit(id, |editor| editor.corrections.check(place, editor.layout.text().units(), caret, range)));
            if stands { lines } else { vec![spelling::FALLEN] }
        })
    })
}

pub fn corrected(id: u64, token: u64, range: Range<usize>) {
    with(token, |found: &Arc<Correction>| {
        if let Some(place) = &found.place {
            edit(id, |editor| editor.corrections.applied(place, range));
        }
    });
}

pub fn checked(id: u64, speller: u64, scope: Span, caret: Option<isize>) -> Option<(Vec<isize>, bool)> {
    let (at, letters) = edit(id, |editor| {
        let units = editor.layout.text().units();
        let scope = scope.clamp(units.len() as isize);
        (scope.location, units.get(scope.location as usize..scope.end() as usize).map(<[u16]>::to_vec).unwrap_or_default())
    });
    let caret = caret.and_then(|caret| usize::try_from(caret - at).ok()).unwrap_or(usize::MAX);
    let turn = Turn { range: 0..letters.len(), caret, most: usize::MAX, longest: Duration::MAX };
    let (wrong, pending) = spelling::look(speller, &letters, &turn)?;
    let rows = wrong.iter().flat_map(|word| [text_checking::SPELLING, 0, at + word.start as isize, word.len() as isize]).collect();
    Some((rows, pending))
}

#[repr(C)]
#[derive(Default)]
pub struct Mark {
    state: isize,
    spelling: Span,
    has_skipped: bool,
}

pub fn mark(id: u64, index: isize) -> Mark {
    edit(id, |editor| {
        let (_, state) = editor.marks.at(index).unwrap_or_default();
        Mark {
            state,
            spelling: editor.marks.misspelling(index).unwrap_or_default(),
            has_skipped: editor.checking.skipped.is_some(),
        }
    })
}

pub fn typed_range(id: u64, caret: usize) -> Span {
    edit(id, |editor| {
        editor
            .layout
            .text()
            .typed_range(caret)
            .map_or(Span::default(), |range| Span::new(range.start as isize, range.len() as isize))
    })
}

pub fn spelling_frames(id: u64, x: f64, y: f64) -> LoomBridgeAnswer {
    answer(id, |editor, output| {
        if !x.is_finite() || !y.is_finite() { return None }
        output.number(text_checking::DOT);
        for kind in [text_checking::SPELLING, text_checking::GRAMMAR] {
            let start = output.0.len();
            output.count(0);
            let mut count = 0;
            for &(range, state) in editor.marks.runs() {
                if state != kind || range.end() as usize > editor.layout.text().len() { continue }
                for part in editor.layout.segments(&(range.location as usize..range.end() as usize)) {
                    let line = [part.line.y, part.line.y + part.line.height];
                    let bounds = [part.bounds.x, part.bounds.x + part.bounds.width];
                    text_checking::visit_dots(line, part.baseline - part.line.y, bounds, x, y, |x, y| {
                        output.point(Point { x, y });
                        count += 1u32;
                    });
                }
            }
            output.0[start..start + 4].copy_from_slice(&count.to_le_bytes());
        }
        Some(())
    })
}

pub fn lay(id: u64, input: &[u8]) -> LoomBridgeAnswer {
    answer(id, |editor, output| {
        State::read(&mut Input(input))?.apply(editor)?;
        let layout = &mut editor.layout;
        output.some(layout.used(), Output::frame);
        output.frame(layout.last_empty_line());
        output.number(layout.typing.height);
        output.list(layout.attachments().into_iter(), |output, (at, line, glyph)| {
            output.count(at);
            output.frame(line);
            output.point(glyph);
        });
        output.flag(!editor.underlines.is_empty() || !editor.inks.is_empty());
        output.list(editor.underlines.runs().iter(), |output, (range, kind)| {
            output.range(range);
            output.flag(*kind == Underline::Clause);
        });
        Some(())
    })
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    anchor: usize,
    head: usize,
    upstream: bool,
    has_goal: bool,
    x: f64,
    y: f64,
}

impl Default for Pose {
    fn default() -> Self {
        Self { anchor: isize::MAX as usize, head: 0, upstream: false, has_goal: false, x: 0., y: 0. }
    }
}

pub fn target(id: u64, name: &str, pose: Pose, height: Option<f64>, windows: bool, mac: bool, words: Words<'_>) -> Option<Pose> {
    edit(id, |editor| {
        let length = editor.layout.text().len();
        if pose.anchor > length || pose.head > length || height.is_some_and(|h| !h.is_finite())
            || pose.has_goal && !(pose.x.is_finite() && pose.y.is_finite())
            || matches!(&words, Words::Edges(range) if range.end > length)
        {
            return None;
        }
        let selection = Selection {
            anchor: pose.anchor, head: pose.head, upstream: pose.upstream,
            goal: pose.has_goal.then_some(Point { x: pose.x, y: pose.y }),
        };
        editor.editing.windows = windows;
        editor.editing.mac = mac;
        if let Some(height) = height {
            let next = editor.moved(&selection, name, height, &words)?;
            let goal = next.goal.unwrap_or_default();
            Some(Pose { anchor: next.anchor, head: next.head, upstream: next.upstream,
                has_goal: next.goal.is_some(), x: goal.x, y: goal.y })
        } else {
            let range = editor.erased(&selection, name, &words)?;
            Some(Pose { anchor: range.start, head: range.end, ..Pose::default() })
        }
    })
}

pub fn hit(id: u64, x: f64, y: f64) -> Hit {
    edit(id, |editor| editor.layout.pick(Point { x, y }))
}

pub fn frames(id: u64, input: &[u8]) -> LoomBridgeAnswer {
    answer(id, |editor, output| {
        let mut input = Input(input);
        let (range, upstream) = (input.range()?, input.flag()?);
        let picture = if input.0.is_empty() {
            None
        } else {
            let area = input.frame()?;
            let scale = input.number()?;
            let showing = input.some(Input::range)?;
            if scale <= 0. || range != (0..editor.layout.text().len()) {
                return None;
            }
            input.end(Some((area, scale, showing)))?
        };
        let layout = &mut editor.layout;
        if range.end > layout.text().len() {
            return None;
        }
        output.frame(layout.caret_frame(range.start, upstream));
        output.flag(layout.is_soft_start(range.start));
        output.frame(layout.stem(range.start));
        output.list(layout.segments(&range).into_iter(), |output, part| {
            output.range(&part.row.range);
            output.frame(part.row.rect);
            output.frame(part.row.used);
            output.number(part.baseline);
            output.range(&part.range);
            output.number(part.bounds.x);
            output.number(part.bounds.width);
            output.list(layout.turned(&part.row).iter(), Output::range);
        });
        output.list(layout.bands(&range).into_iter(), Output::frame);
        if let Some((area, scale, showing)) = picture {
            let (underlines, inks) = editor.shown_marks(showing);
            let (letters, fills) = editor.layout.picture_frames(area, scale, &underlines)?;
            output.list(inks.into_iter(), |output, (range, rgba)| {
                output.range(&range);
                for channel in rgba {
                    output.number(channel);
                }
            });
            output.list(letters.into_iter(), |output, (range, origin, token)| {
                output.range(&range);
                output.point(origin);
                output.flag(token);
            });
            output.list(fills.into_iter(), |output, (at, rect, _)| {
                output.count(at);
                output.frame(rect);
            });
        }
        Some(())
    })
}

#[cfg(test)]
pub(crate) mod tests;
