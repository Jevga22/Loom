use crate::text::stack::{FIT, LAST, Stacking, WHOLE};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measure {
    pub start: isize,
    pub length: isize,
    pub width: f64,
    pub trailing: f64,
}

impl Measure {
    pub fn ink(self) -> f64 {
        self.width - self.trailing
    }
}

#[derive(Clone, Copy)]
pub struct Room {
    pub width: f64,
    pub truncation: u8,
    pub hard_breaks: bool,
}

pub trait LineSource {
    type Line: Clone;
    type Stop;

    fn len(&self) -> isize;
    fn is_empty(&self) -> bool {
        self.len() <= 0
    }
    fn suggested(&mut self, start: isize, width: f64) -> Result<isize, Self::Stop>;
    fn cluster_end(&mut self, start: isize, width: f64) -> Result<isize, Self::Stop>;
    fn composed(&mut self, start: isize) -> isize;
    fn paragraph(&mut self, start: isize) -> Result<(isize, isize), Self::Stop>;
    fn line(&mut self, start: isize, count: isize) -> Result<Self::Line, Self::Stop>;
    fn mark(&mut self, at: isize, styled: bool) -> Result<f64, Self::Stop>;
    fn cut(
        &mut self,
        line: &Self::Line,
        room: f64,
        truncation: u8,
    ) -> Result<Option<Self::Line>, Self::Stop>;
    fn marked(&mut self) -> Result<Self::Line, Self::Stop>;
    fn measure(&self, line: &Self::Line) -> Measure;

    fn closing(&mut self, start: isize, count: isize) -> Result<Self::Line, Self::Stop> {
        self.line(start, count)
    }

    fn reaches_last(&mut self, _start: isize, _width: f64) -> Result<(), Self::Stop> {
        Ok(())
    }

    fn overfull(&mut self, _start: isize, _width: f64) -> Result<Option<Self::Line>, Self::Stop> {
        Ok(None)
    }

    fn broken(
        &mut self,
        start: isize,
        contents_end: isize,
        width: f64,
        mark: f64,
    ) -> Result<Self::Line, Self::Stop> {
        let paragraph = self.line(start, contents_end - start)?;
        let room = width.min((self.measure(&paragraph).width + mark).ceil());
        self.shortened(&paragraph, room, 0)
    }

    fn shortened(
        &mut self,
        line: &Self::Line,
        room: f64,
        truncation: u8,
    ) -> Result<Self::Line, Self::Stop> {
        match self.cut(line, room, truncation)? {
            Some(cut) => Ok(cut),
            None => self.marked(),
        }
    }
}

pub fn stack<S: LineSource>(
    source: &mut S,
    stacking: Stacking,
    room: Room,
    lines: &mut Vec<S::Line>,
) -> Result<Option<bool>, S::Stop> {
    let Room { width, truncation, .. } = room;
    let length = source.len();
    let mut start = lines.last().map_or(0, |line| {
        let measure = source.measure(line);
        measure.start + measure.length
    });
    while start < length {
        let ending = if lines.len() as isize + 1 == stacking.ends_at { stacking.end } else { 0 };
        if ending == WHOLE {
            let line = source.closing(0, length)?;
            let truncated = source.measure(&line).ink() > width;
            lines.push(if truncated {
                source.mark(0, true)?;
                source.shortened(&line, width, truncation)?
            } else {
                line
            });
            return Ok(Some(truncated));
        }
        if ending == LAST {
            let (line, truncated) = last(source, start, room)?;
            lines.push(line);
            return Ok(Some(truncated));
        }
        let mut count = source.suggested(start, width)?.max(0);
        if count == 0 {
            if !stacking.composes {
                break;
            }
            count = source.composed(start);
        }
        if ending != FIT || count >= length - start {
            lines.push(source.line(start, count)?);
            start += count;
            continue;
        }
        let rest = source.line(start, length - start)?;
        source.mark(start + count - 1, true)?;
        let mut limit = width;
        let mut result = rest.clone();
        if source.measure(&rest).width > width {
            let Some(cut) = source.cut(&rest, limit, truncation)? else {
                return Ok(None);
            };
            result = cut;
            for _ in 0..4 {
                let overflow = source.measure(&result).width - width;
                if !(overflow > 0. && limit - overflow > 1.) {
                    break;
                }
                let Some(narrower) = source.cut(&rest, limit - overflow, truncation)? else {
                    break;
                };
                result = narrower;
                limit -= overflow;
            }
        }
        lines.push(result);
        return Ok(Some(true));
    }
    Ok(Some(false))
}

fn last<S: LineSource>(
    source: &mut S,
    start: isize,
    room: Room,
) -> Result<(S::Line, bool), S::Stop> {
    let Room { width, truncation, hard_breaks } = room;
    let length = source.len();
    source.reaches_last(start, width)?;
    if hard_breaks && truncation == 0 {
        let (contents_end, end) = source.paragraph(start)?;
        if contents_end < end && end < length {
            let mark = closing_mark(source, start, width)?;
            return Ok((source.broken(start, contents_end, width, mark)?, true));
        }
    }
    let line = source.closing(start, length - start)?;
    if source.measure(&line).ink() > width {
        if closing_mark(source, start, width)? > width
            && let Some(line) = source.overfull(start, width)?
        {
            return Ok((line, true));
        }
        return Ok((source.shortened(&line, width, truncation)?, true));
    }
    Ok((line, false))
}

fn closing_mark<S: LineSource>(source: &mut S, start: isize, width: f64) -> Result<f64, S::Stop> {
    let at = (source.len() - 1).min(source.cluster_end(start, width)?);
    source.mark(at, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::stack::Stack;

    #[derive(Clone, Debug, PartialEq)]
    enum Made {
        Line(isize, isize),
        Closing(isize, isize),
        Cut(Box<Made>, f64),
        Mark,
    }

    struct Letters {
        text: &'static str,
        mark: f64,
        refuses: bool,
        stuck: Option<f64>,
        marked_at: Vec<(isize, bool)>,
    }

    impl Letters {
        fn new(text: &'static str) -> Self {
            Self { text, mark: 1., refuses: false, stuck: None, marked_at: Vec::new() }
        }

        fn width(&self, made: &Made) -> (f64, f64) {
            match made {
                Made::Line(start, count) | Made::Closing(start, count) => {
                    let part = &self.text[*start as usize..(*start + *count) as usize];
                    (part.len() as f64, (part.len() - part.trim_end().len()) as f64)
                }
                Made::Cut(_, room) => (self.stuck.unwrap_or(*room), 0.),
                Made::Mark => (self.mark, 0.),
            }
        }
    }

    impl LineSource for Letters {
        type Line = Made;
        type Stop = ();

        fn len(&self) -> isize {
            self.text.len() as isize
        }

        fn suggested(&mut self, start: isize, width: f64) -> Result<isize, ()> {
            let rest = &self.text[start as usize..];
            if let Some(at) = rest.find('\n').filter(|&at| at as f64 <= width) {
                return Ok(at as isize + 1);
            }
            Ok((width.max(0.) as isize).min(rest.len() as isize))
        }

        fn cluster_end(&mut self, start: isize, width: f64) -> Result<isize, ()> {
            Ok(start + (width as isize).max(1) - 1)
        }

        fn composed(&mut self, _start: isize) -> isize {
            2
        }

        fn paragraph(&mut self, start: isize) -> Result<(isize, isize), ()> {
            let length = self.len();
            Ok(self.text[start as usize..]
                .find('\n')
                .map_or((length, length), |at| (start + at as isize, start + at as isize + 1)))
        }

        fn line(&mut self, start: isize, count: isize) -> Result<Made, ()> {
            Ok(Made::Line(start, count))
        }

        fn closing(&mut self, start: isize, count: isize) -> Result<Made, ()> {
            Ok(Made::Closing(start, count))
        }

        fn mark(&mut self, at: isize, styled: bool) -> Result<f64, ()> {
            self.marked_at.push((at, styled));
            Ok(self.mark)
        }

        fn cut(&mut self, line: &Made, room: f64, _truncation: u8) -> Result<Option<Made>, ()> {
            Ok((!self.refuses).then(|| Made::Cut(Box::new(line.clone()), room)))
        }

        fn marked(&mut self) -> Result<Made, ()> {
            Ok(Made::Mark)
        }

        fn measure(&self, line: &Made) -> Measure {
            let (width, trailing) = self.width(line);
            let (start, length) = match line {
                Made::Line(start, count) | Made::Closing(start, count) => (*start, *count),
                _ => (0, 0),
            };
            Measure { start, length, width, trailing }
        }
    }

    const STANDARD: u8 = 0;
    const COMPACT: u8 = 1;
    const SINGLE: u8 = 3;

    fn run(
        source: &mut Letters,
        mode: u8,
        limit: isize,
        wraps: bool,
        width: f64,
    ) -> (Option<bool>, Vec<Made>) {
        let stacking = Stack { mode, limit, wraps }.stacking(0, 17., 2., 0.);
        let mut lines = Vec::new();
        let room = Room { width, truncation: 0, hard_breaks: true };
        let truncated = stack(source, stacking, room, &mut lines).unwrap();
        (truncated, lines)
    }

    #[test]
    fn a_single_line_is_cut_only_when_its_ink_is_wider_than_the_room() {
        let whole = Made::Closing(0, 6);
        let mut source = Letters::new("abcd  ");
        assert_eq!(run(&mut source, SINGLE, 1, false, 4.), (Some(false), vec![whole.clone()]));
        assert!(source.marked_at.is_empty());
        assert_eq!(
            run(&mut source, SINGLE, 1, false, 3.),
            (Some(true), vec![Made::Cut(Box::new(whole), 3.)])
        );
        assert_eq!(source.marked_at, [(0, true)]);
        source.refuses = true;
        assert_eq!(run(&mut source, SINGLE, 1, false, 3.), (Some(true), vec![Made::Mark]));
    }

    #[test]
    fn the_last_allowed_line_takes_the_rest_and_the_mark_of_the_cut_place() {
        let mut source = Letters::new("abcdefghij");
        assert_eq!(
            run(&mut source, STANDARD, 2, false, 4.),
            (Some(true), vec![Made::Line(0, 4), Made::Cut(Box::new(Made::Closing(4, 6)), 4.)])
        );
        assert_eq!(source.marked_at, [(7, false)]);
        assert_eq!(
            run(&mut source, STANDARD, 3, false, 4.),
            (Some(false), vec![Made::Line(0, 4), Made::Line(4, 4), Made::Closing(8, 2)])
        );
        source.mark = 9.;
        source.refuses = true;
        assert_eq!(run(&mut source, STANDARD, 1, false, 4.), (Some(true), vec![Made::Mark]));
    }

    #[test]
    fn a_hard_break_ends_the_last_line_with_the_mark_after_the_paragraph() {
        let mut source = Letters::new("abc\ndefgh");
        let paragraph = Made::Cut(Box::new(Made::Line(0, 3)), 4.);
        assert_eq!(run(&mut source, STANDARD, 1, false, 8.), (Some(true), vec![paragraph]));
        assert_eq!(source.marked_at, [(7, false)]);
        let stacking = Stack { mode: STANDARD, limit: 1, wraps: false }.stacking(0, 17., 2., 0.);
        let mut lines = Vec::new();
        let room = Room { width: 8., truncation: 0, hard_breaks: false };
        assert_eq!(stack(&mut source, stacking, room, &mut lines), Ok(Some(true)));
        assert_eq!(lines, [Made::Cut(Box::new(Made::Closing(0, 9)), 8.)]);
    }

    #[test]
    fn a_fitted_line_narrows_at_most_four_times_and_fails_without_a_first_cut() {
        let rest = Box::new(Made::Line(4, 6));
        let mut source = Letters::new("abcdefghij");
        source.stuck = Some(4.25);
        assert_eq!(
            run(&mut source, COMPACT, 2, false, 4.),
            (Some(true), vec![Made::Line(0, 4), Made::Cut(rest, 3.)])
        );
        assert_eq!(source.marked_at, [(7, true)]);
        source.refuses = true;
        assert_eq!(run(&mut source, COMPACT, 2, false, 4.).0, None);
    }

    #[test]
    fn a_line_that_fits_no_letter_takes_a_whole_character_or_ends_a_compact_text() {
        let mut source = Letters::new("abcd");
        assert_eq!(
            run(&mut source, STANDARD, 0, false, 0.5),
            (Some(false), vec![Made::Line(0, 2), Made::Line(2, 2)])
        );
        assert_eq!(run(&mut source, COMPACT, 0, false, 0.5), (Some(false), vec![]));
    }
}
