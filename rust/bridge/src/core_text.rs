#![forbid(unsafe_code)]

use crate::border::system::{Attributes, Chars, Line, List, Object, Setter, Text, Value};
use loom_render::text::{
    label::{
        self,
        walk::{self, LineSource, Measure, Room},
    },
    letter_breaks,
    stack::Stacking,
};

const LINE_OFFSET: f64 = 100.;
const WINDOW: usize = 64;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Ask {
    pub label: label::Ask,
    pub exact: bool,
    pub hard_breaks: bool,
    pub prose: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Found {
    pub width: f64,
    pub truncated: bool,
    pub stacking: Stacking,
}

pub struct Marks<'a> {
    pub ellipsis: &'a Object<Chars>,
    pub filler: &'a Object<Chars>,
    pub attributes: &'a Object<Attributes>,
    pub font: (&'a Object<Chars>, &'a Object<Value>),
    pub styled: Option<(&'a Object<Chars>, &'a Object<Value>)>,
    pub colours: Option<Colours<'a>>,
}

pub struct Colours<'a> {
    pub key: &'a Object<Chars>,
    pub values: &'a Object<List>,
    pub starts: &'a [isize],
}

#[derive(Clone)]
pub struct Piece {
    line: Object<Line>,
    start: isize,
    length: isize,
}

struct Units {
    held: [u16; WINDOW],
    first: isize,
    count: isize,
}

impl Units {
    fn at(&mut self, text: &Object<Text>, at: isize) -> u16 {
        if at < self.first || at >= self.first + self.count {
            let length = text.len();
            self.count = length.min(WINDOW as isize);
            self.first = (at - WINDOW as isize / 2).clamp(0, length - self.count);
            if !text.characters(self.first, &mut self.held[..self.count as usize]) {
                self.count = 0;
            }
        }
        let place = usize::try_from(at - self.first).unwrap_or_default();
        self.held.get(place).copied().unwrap_or_default()
    }
}

struct Typeset<'a> {
    text: &'a Object<Text>,
    length: isize,
    setter: Setter,
    marks: &'a Marks<'a>,
    held: Option<Object<Line>>,
    units: Units,
    prose: bool,
}

fn whole(text: &Object<Chars>, attributes: &Object<Attributes>) -> Option<Object<Line>> {
    Object::<Line>::new(&Object::<Text>::new(text, attributes)?)
}

impl Typeset<'_> {
    fn piece(&self, start: isize, count: isize, offset: f64) -> Result<Piece, ()> {
        let length = count.min(self.length - start);
        let line = self.setter.line(start, length, offset).ok_or(())?;
        Ok(Piece { line, start, length })
    }

    fn attributes(&self, at: isize, styled: bool) -> Option<Object<Attributes>> {
        let marks = self.marks;
        if let (Some((key, value)), true) = (&marks.styled, styled) {
            return self.text.attributes(at)?.with(key, value);
        }
        let attributes = marks.attributes.with(marks.font.0, marks.font.1)?;
        let Some(colours) = &marks.colours else { return Some(attributes) };
        let run = colours.starts.partition_point(|&start| start <= at).saturating_sub(1);
        attributes.with(colours.key, &colours.values.value(run)?)
    }
}

impl LineSource for Typeset<'_> {
    type Line = Piece;
    type Stop = ();

    fn len(&self) -> isize {
        self.length
    }

    fn suggested(&mut self, start: isize, width: f64) -> Result<isize, ()> {
        if self.prose {
            let (units, text, setter) = (&mut self.units, self.text, &self.setter);
            let count = letter_breaks::length_of_line(
                |at| units.at(text, at),
                self.length,
                start,
                width,
                || setter.suggest_cluster(start, width).unwrap_or_default(),
            );
            if let Some(count) = count {
                return Ok(count);
            }
        }
        self.setter.suggest_line(start, width).ok_or(())
    }

    fn cluster_end(&mut self, start: isize, width: f64) -> Result<isize, ()> {
        Ok(start + self.setter.suggest_cluster(start, width).ok_or(())?.max(1) - 1)
    }

    fn composed(&mut self, start: isize) -> isize {
        self.text.composed_length(start).unwrap_or(self.length - start)
    }

    fn paragraph(&mut self, start: isize) -> Result<(isize, isize), ()> {
        self.text.line_bounds(start).ok_or(())
    }

    fn line(&mut self, start: isize, count: isize) -> Result<Piece, ()> {
        self.piece(start, count, LINE_OFFSET)
    }

    fn closing(&mut self, start: isize, count: isize) -> Result<Piece, ()> {
        self.piece(start, count, 0.)
    }

    fn mark(&mut self, at: isize, styled: bool) -> Result<f64, ()> {
        let attributes = self.attributes(at, styled).ok_or(())?;
        let mark = whole(self.marks.ellipsis, &attributes).ok_or(())?;
        let width = mark.width();
        self.held = Some(mark);
        Ok(width)
    }

    fn cut(&mut self, piece: &Piece, room: f64, truncation: u8) -> Result<Option<Piece>, ()> {
        let kind = match truncation {
            1 => 2,
            2 => 0,
            _ => 1,
        };
        let mark = self.held.as_ref().ok_or(())?;
        Ok(piece.line.truncated(room, kind, mark).map(|line| Piece { line, ..*piece }))
    }

    fn marked(&mut self) -> Result<Piece, ()> {
        let line = self.held.clone().ok_or(())?;
        Ok(Piece { line, start: 0, length: 0 })
    }

    fn measure(&self, piece: &Piece) -> Measure {
        Measure {
            start: piece.start,
            length: piece.length,
            width: piece.line.width(),
            trailing: piece.line.trailing(),
        }
    }

    fn broken(
        &mut self,
        start: isize,
        contents_end: isize,
        width: f64,
        mark: f64,
    ) -> Result<Piece, ()> {
        let overflow = self.text.attributes(contents_end).and_then(|held| held.with_kern(width));
        let filler = Object::<Text>::new(self.marks.filler, &overflow.ok_or(())?).ok_or(())?;
        let kept = self.text.prefix(contents_end).and_then(|kept| kept.followed_by(&filler));
        let kept = kept.ok_or(())?;
        let setter = Setter::new(&kept).ok_or(())?;
        let paragraph = if contents_end > start {
            setter.line(start, contents_end - start, 0.).ok_or(())?.width()
        } else {
            0.
        };
        let length = kept.len() - start;
        let line = setter.line(start, length, 0.).ok_or(())?;
        let held = self.held.as_ref().ok_or(())?;
        let room = width.min((paragraph + mark).ceil());
        let line = line.truncated(room, 1, held).unwrap_or_else(|| held.clone());
        Ok(Piece { line, start, length })
    }
}

pub fn stack(text: &Object<Text>, marks: &Marks, ask: Ask) -> Option<(Object<List>, Found)> {
    let label::Ask { width, height, spacing, lift, stack, alignment, truncation, .. } = ask.label;
    let length = text.len();
    if length <= 0 || !width.is_finite() || width <= 0. {
        return None;
    }
    let setter = Setter::new(text)?;
    let units = Units { held: [0; WINDOW], first: 0, count: 0 };
    let mut source = Typeset { text, length, setter, marks, held: None, units, prose: ask.prose };
    let stacking = stack.stacking(alignment, height, spacing, lift);
    let room = Room { width, truncation, hard_breaks: ask.hard_breaks };
    let mut lines = Vec::new();
    let truncated = walk::stack(&mut source, stacking, room, &mut lines).ok()??;
    if lines.is_empty() {
        return None;
    }
    let width = lines.iter().fold(0f64, |widest, piece| {
        let ink = source.measure(piece).ink();
        widest.max(if ask.exact { ink } else { ink.ceil() })
    });
    let list = Object::<List>::of(lines.iter().map(|piece| &piece.line))?;
    Some((list, Found { width, truncated, stacking }))
}
