use std::{ops::Range, sync::Arc};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Font {
    pub face: String,
    pub family: String,
    pub features: String,
    pub size: f64,
    pub weight: f64,
    pub flags: u32,
    pub monospaced: bool,
    pub ascender: f64,
    pub descender: f64,
    pub leading: f64,
    pub underline: f64,
    pub thickness: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Edge {
    #[default]
    Natural,
    Left,
    Right,
    Center,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParagraphStyle {
    pub alignment: Edge,
    pub justified: bool,
    pub base: Option<bool>,
    pub first_indent: f64,
    pub indent: f64,
    pub tail_indent: f64,
    pub line_spacing: f64,
    pub before: f64,
    pub after: f64,
    pub multiple: f64,
    pub minimum: f64,
    pub maximum: f64,
}

impl ParagraphStyle {
    pub(super) fn start(&self, opens: bool) -> f64 {
        if opens {
            self.first_indent
        } else {
            self.indent
        }
    }

    pub fn edge(&self) -> Edge {
        match self.alignment {
            Edge::Natural if self.base == Some(true) => Edge::Right,
            Edge::Natural => Edge::Left,
            edge => edge,
        }
    }

    pub(super) fn height(&self, body: f64) -> f64 {
        let scaled = self.minimum.max(if self.multiple > 0. {
            body * self.multiple
        } else {
            body
        });
        if self.maximum > 0. {
            self.maximum.min(scaled)
        } else {
            scaled
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Attachment {
    pub width: f64,
    pub height: f64,
    pub offset: f64,
}

impl Attachment {
    pub(super) fn drop(&self) -> f64 {
        self.offset.ceil()
    }

    pub(super) fn rise(&self) -> f64 {
        self.height.floor() - self.drop()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub font: Arc<Font>,
    pub kern: f64,
    pub color: Option<[f64; 4]>,
    pub decorations: u32,
    pub paragraph: ParagraphStyle,
    pub attachment: Option<Attachment>,
}

impl Style {
    pub(super) fn shapes_like(&self, other: &Self) -> bool {
        self.attachment.is_none()
            && other.attachment.is_none()
            && self.kern == other.kern
            && (Arc::ptr_eq(&self.font, &other.font) || self.font == other.font)
    }

    pub(super) fn letters(&self) -> Self {
        Self {
            attachment: None,
            ..self.clone()
        }
    }
}

#[derive(Clone, Debug)]
struct Run {
    end: usize,
    style: Arc<Style>,
}

#[derive(Clone, Debug, Default)]
pub struct Text {
    units: Vec<u16>,
    runs: Vec<Run>,
}

pub type Styled = (usize, Arc<Style>);

impl Text {
    pub fn units(&self) -> &[u16] {
        &self.units
    }

    pub fn len(&self) -> usize {
        self.units.len()
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    pub fn string(&self, range: Range<usize>) -> String {
        String::from_utf16_lossy(&self.units[range])
    }

    pub fn style(&self, at: usize) -> Option<&Arc<Style>> {
        self.runs
            .get(self.runs.partition_point(|run| run.end <= at))
            .map(|run| &run.style)
    }

    pub(super) fn runs(
        &self,
        range: Range<usize>,
    ) -> impl Iterator<Item = (Range<usize>, &Arc<Style>)> {
        let first = self.runs.partition_point(|run| run.end <= range.start);
        let mut start = range.start;
        self.runs[first..].iter().map_while(move |run| {
            let part = start..run.end.min(range.end);
            start = run.end;
            (part.start < part.end).then_some((part, &run.style))
        })
    }

    pub fn replace(
        &mut self,
        range: Range<usize>,
        units: &[u16],
        styles: impl IntoIterator<Item = Styled>,
    ) {
        self.units.splice(range.clone(), units.iter().copied());
        self.restyle(range, units.len(), styles);
    }

    pub(super) fn restyle(
        &mut self,
        range: Range<usize>,
        length: usize,
        styles: impl IntoIterator<Item = Styled>,
    ) {
        let old = std::mem::take(&mut self.runs);
        for run in &old {
            self.push(run.end.min(range.start), &run.style);
            if run.end >= range.start {
                break;
            }
        }
        let limit = range.start + length;
        let mut end = range.start;
        for (count, style) in styles {
            end = (end + count).min(limit);
            self.push(end, &style);
        }
        if end < limit {
            let style = self
                .runs
                .last()
                .map(|run| run.style.clone())
                .unwrap_or_default();
            self.push(limit, &style);
        }
        for run in old.iter().filter(|run| run.end > range.end) {
            self.push(run.end - range.end + limit, &run.style);
        }
    }

    fn push(&mut self, end: usize, style: &Arc<Style>) {
        let start = self.runs.last().map_or(0, |run| run.end);
        if end <= start {
            return;
        }
        match self.runs.last_mut() {
            Some(last) if last.style.attachment.is_none() && last.style == *style => last.end = end,
            _ => self.runs.push(Run {
                end,
                style: style.clone(),
            }),
        }
    }

    pub(super) fn paragraph(&self, at: usize) -> (usize, usize, usize) {
        let ends = |i: usize| matches!(self.units[i], 0x0a | 0x0d | 0x2029);
        let inside = |i: usize| {
            i > 0 && i < self.units.len() && self.units[i] == 0x0a && self.units[i - 1] == 0x0d
        };
        let mut start = at.min(self.units.len());
        if inside(start) {
            start -= 1;
        }
        while start > 0 && !ends(start - 1) {
            start -= 1;
        }
        let mut contents = at.min(self.units.len());
        if inside(contents) {
            contents -= 1;
        }
        while contents < self.units.len() && !ends(contents) {
            contents += 1;
        }
        let end = if contents == self.units.len() {
            contents
        } else {
            contents + 1 + usize::from(inside(contents + 1))
        };
        (start, contents, end)
    }

    pub fn typed_range(&self, caret: usize) -> Option<Range<usize>> {
        let caret = caret.min(self.units.len());
        let start = self.paragraph(caret.saturating_sub(1)).0;
        (caret > start).then_some(start..caret)
    }

    pub(super) fn break_length(&self, end: usize) -> usize {
        let Some(&last) = end.checked_sub(1).and_then(|last| self.units.get(last)) else {
            return 0;
        };
        if last == 0x0a && end > 1 && self.units[end - 2] == 0x0d {
            2
        } else {
            usize::from(breaks_line(last))
        }
    }
}

pub(super) fn breaks_line(unit: u16) -> bool {
    matches!(unit, 0x0a..=0x0d | 0x85 | 0x2028 | 0x2029)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spans<T> {
    runs: Vec<(Range<usize>, T)>,
}

impl<T> Default for Spans<T> {
    fn default() -> Self {
        Self { runs: Vec::new() }
    }
}

impl<T> Spans<T> {
    pub fn runs(&self) -> &[(Range<usize>, T)] {
        &self.runs
    }

    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    pub fn clear_all(&mut self) {
        self.runs.clear();
    }
}

impl<T: Clone + PartialEq> Spans<T> {
    pub fn set(&mut self, range: Range<usize>, value: T) {
        if range.is_empty() {
            return;
        }
        self.clear(range.clone());
        let at = self.runs.partition_point(|(run, _)| run.start <= range.start);
        self.insert((range, value), at);
    }

    pub fn clear(&mut self, range: Range<usize>) {
        self.edit(range.clone(), range.len());
    }

    pub fn edit(&mut self, range: Range<usize>, inserted: usize) {
        if self.runs.is_empty() || range.is_empty() && inserted == 0 {
            return;
        }
        let first = self.runs.partition_point(|(run, _)| run.end <= range.start);
        let end = self.runs.partition_point(|(run, _)| run.start < range.end);
        let mut split = Vec::new();
        for (run, value) in &self.runs[first..end] {
            if run.start < range.start {
                split.push((run.start..range.start, value.clone()));
            }
            if run.end > range.end {
                split.push((range.end..run.end, value.clone()));
            }
        }
        self.runs.splice(first..end, split);
        if inserted == range.len() {
            return;
        }
        let right = self.runs.partition_point(|(run, _)| run.start < range.end);
        let removed = range.len();
        for (run, _) in &mut self.runs[right..] {
            run.start = (run.start - removed).saturating_add(inserted);
            run.end = (run.end - removed).saturating_add(inserted);
        }
        if inserted == 0 && right < self.runs.len() {
            let adjacent = self.runs.remove(right);
            self.insert(adjacent, right);
        }
    }

    fn insert(&mut self, mut run: (Range<usize>, T), mut index: usize) {
        if index < self.runs.len() && self.runs[index].1 == run.1 && run.0.end == self.runs[index].0.start {
            run.0.end = self.runs.remove(index).0.end;
        }
        if index > 0 && self.runs[index - 1].1 == run.1 && self.runs[index - 1].0.end == run.0.start {
            index -= 1;
            run.0.start = self.runs.remove(index).0.start;
        }
        self.runs.insert(index, run);
    }
}
