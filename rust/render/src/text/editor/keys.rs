use super::{drawing::Underline, layout::Layout, selection::Shown, source::Spans};
use loom_runtime::{
    controls::{
        Point,
        characters::Characters,
        editing::{Caret, Editing, Motion, MotionKind, TextGeometry, direction},
        field::{Grapheme, TextEdit},
        typing::Segmented,
    },
    display::Rgba,
};
use std::{borrow::Cow, cell::RefCell, collections::HashSet, ops::Range, sync::Arc};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
    pub upstream: bool,
    pub goal: Option<Point>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Words<'a> {
    Cuts(&'a [usize]),
    Edges(Range<usize>),
}

impl Words<'_> {
    fn edges(&self) -> Option<&Range<usize>> {
        match self {
            Self::Edges(edges) => Some(edges),
            Self::Cuts(_) => None,
        }
    }

    fn letters(&self) -> Letters<'_> {
        match self {
            Self::Cuts(cuts) => Letters(cuts),
            Self::Edges(_) => Letters(&[]),
        }
    }
}

struct Letters<'a>(&'a [usize]);

impl Characters for Letters<'_> {
    fn breaks_at(&self, start: usize, run: &str) -> Cow<'_, [usize]> {
        let end = start + run.encode_utf16().count();
        let first = self.0.partition_point(|&cut| cut <= start);
        let inside = self.0[first..].iter().take_while(|&&cut| cut < end);
        Cow::Owned(inside.map(|cut| cut - start).collect())
    }

    fn non_ascii(&self, text: &str) -> Option<Cow<'_, [Grapheme]>> {
        let rules = Segmented {
            clusters: letters,
            words: |_| Vec::new(),
        };
        let found = rules.non_ascii(text)?.into_owned();
        Some(Cow::Owned(found))
    }
}

pub struct Editor {
    pub layout: Layout,
    pub editing: Editing,
    pub marks: loom_runtime::controls::text_checking::Marks,
    pub checking: loom_runtime::controls::text_checking::Session,
    pub corrections: Corrections,
    pub wheel: loom_runtime::controls::native_scroll::EditorWheel,
    pub underlines: Spans<Underline>,
    pub inks: Spans<Rgba>,
}

pub struct Place {
    pub start: usize,
    pub letters: Vec<u16>,
}

impl Place {
    pub fn stands(&self, units: &[u16], caret: usize) -> bool {
        let end = self.start + self.letters.len();
        end <= caret && units.get(self.start..end) == Some(self.letters.as_slice())
    }

    fn written(&self, range: Range<usize>) -> Option<String> {
        let word = self.letters.get(range.start.checked_sub(self.start)?..range.end.checked_sub(self.start)?)?;
        (!word.is_empty()).then(|| String::from_utf16_lossy(word))
    }
}

#[derive(Default)]
pub struct Corrections {
    waiting: Option<Arc<Place>>,
    last: Option<(usize, String)>,
    kept: HashSet<String>,
}

impl Corrections {
    pub fn start(&mut self, units: &[u16], range: Range<usize>) -> Option<Arc<Place>> {
        let letters = units.get(range.clone())?;
        let (&space, before) = letters.split_last()?;
        let whitespace = |c: u16| char::from_u32(c.into()).is_some_and(char::is_whitespace);
        if !whitespace(space) || whitespace(*before.last()?) { return None }
        let place = Arc::new(Place { start: range.start, letters: letters.to_vec() });
        self.waiting = Some(place.clone());
        Some(place)
    }

    pub fn resume(&mut self, units: &[u16], caret: usize) -> Option<Arc<Place>> {
        if !self.waiting.as_ref()?.stands(units, caret) {
            self.waiting = None;
        }
        self.waiting.clone()
    }

    pub fn check(&mut self, place: &Arc<Place>, units: &[u16], caret: usize, range: Range<usize>) -> bool {
        self.waiting.take_if(|waiting| Arc::ptr_eq(waiting, place));
        if !place.stands(units, caret) { return false }
        let Some(written) = place.written(range.clone()) else { return false };
        let key = loom_strings::canonical(&written);
        if self.last.as_ref().is_some_and(|(at, last)| *at == range.start && loom_strings::equal(last, &written)) {
            self.kept.insert(key.into_owned());
            return false;
        }
        !self.kept.contains(key.as_ref())
    }

    pub fn applied(&mut self, place: &Place, range: Range<usize>) {
        self.last = place.written(range.clone()).map(|word| (range.start, word))
    }

    pub fn forget_places(&mut self) {
        self.last = None;
        self.waiting = None;
    }
}

fn letters(text: &str) -> Vec<usize> {
    let mut end = 0;
    loom_strings::characters(text)
        .map(|letter| {
            end += letter.len();
            end
        })
        .collect()
}

impl Editor {
    pub fn new(layout: Layout) -> Self {
        Self {
            layout,
            editing: Editing::default(),
            marks: Default::default(),
            checking: Default::default(),
            corrections: Default::default(),
            wheel: Default::default(),
            underlines: Default::default(),
            inks: Default::default(),
        }
    }

    pub fn shown_marks(&self, showing: Option<Range<usize>>) -> (Vec<(Range<usize>, Underline)>, Vec<(Range<usize>, Rgba)>) {
        let length = self.layout.text().len();
        let Some(showing) = showing.filter(|range| range.start > 0 || range.end < length) else {
            return (self.underlines.runs().to_vec(), self.inks.runs().to_vec());
        };
        let mut underlines = self.underlines.clone();
        let mut inks = self.inks.clone();
        for hidden in [0..showing.start.min(length), showing.end.min(length)..length] {
            inks.set(hidden.clone(), [0., 0., 0., 0.]);
            underlines.clear(hidden);
        }
        (underlines.runs().to_vec(), inks.runs().to_vec())
    }

    fn begin(&mut self, selection: &Selection, height: f64) -> (TextEdit, Shown<'_>, &mut Editing) {
        let text = self.layout.text();
        let mut edit = TextEdit::new(&text.string(0..text.len()), 0, true);
        edit.select(selection.anchor, selection.head);
        self.editing.upstream = selection.upstream.then_some(edit.caret());
        self.editing.goal = selection.goal;
        (
            edit,
            Shown {
                layout: RefCell::new(&mut self.layout),
                height,
            },
            &mut self.editing,
        )
    }

    pub fn moved(
        &mut self,
        selection: &Selection,
        name: &str,
        height: f64,
        words: &Words<'_>,
    ) -> Option<Selection> {
        let motion = Motion::selector(name)?;
        let (mut edit, shown, editing) = self.begin(selection, height);
        let edges = words.edges().filter(|_| motion.kind == MotionKind::Word);
        if let Some(words) = edges {
            let rtl = motion.visual && shown.right_to_left(selection.head);
            let forward = direction(
                selection.anchor,
                selection.head,
                motion.forward,
                rtl,
                motion.extending,
            )
            .forward;
            let head = if forward { words.end } else { words.start };
            return Some(Selection {
                anchor: if motion.extending {
                    selection.anchor
                } else {
                    head
                },
                head,
                ..Selection::default()
            });
        }
        editing
            .moved(&mut edit, &words.letters(), &shown, motion)
            .ok()?;
        let Caret { index, upstream } = editing.caret(&edit);
        Some(Selection {
            anchor: edit.anchor(),
            head: index,
            upstream,
            goal: editing.goal,
        })
    }

    pub fn erased(
        &mut self,
        selection: &Selection,
        name: &str,
        words: &Words<'_>,
    ) -> Option<Range<usize>> {
        let (edit, shown, editing) = self.begin(selection, 0.);
        let range = editing
            .erased(&edit, &words.letters(), &shown, name)
            .ok()??;
        let Some(words) = words
            .edges()
            .filter(|_| edit.selection().is_empty() && name.starts_with("deleteWord"))
        else {
            return Some(range);
        };
        Some(if name == "deleteWordForward:" {
            edit.caret()..words.end
        } else {
            words.start..edit.caret()
        })
    }
}
