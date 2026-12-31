use super::{LivePage, PageHandle, find, frame::Writer, interaction};
use loom_runtime::{controls::field::TextEdit, identity::InstanceId};
use loom_spelling::{Edited, FieldSpelling, Speller};
use std::{ops::Range, sync::Arc};

#[derive(Default)]
pub(super) struct Field {
    pub identity: InstanceId,
    text: Arc<str>,
    spelling: FieldSpelling,
    seen: Range<usize>,
    left: bool,
    queries: usize,
}

#[derive(Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub(crate) struct Progress {
    revision: usize,
    start: usize,
    end: usize,
    changed: bool,
    pending: bool,
    tracked: bool,
    settled: bool,
    pub(crate) word: crate::LoomBridgeAnswer,
}

impl Field {
    fn update(&mut self, edit: Option<&TextEdit>, speller: &Arc<Speller>, waits: bool, lookup: Option<usize>, result: &mut Progress) -> bool {
        self.left = edit.is_none();
        let letters = edit.and_then(|edit| {
            let text = edit.shared_text();
            if Arc::ptr_eq(&self.text, &text) || self.text == text {
                return None;
            }
            self.text = text;
            Some(self.text.encode_utf16().collect())
        });
        let mut changed = letters.is_some() && !self.spelling.marks().is_empty();
        let edit = Edited {
            letters,
            selection: edit.map_or(0..0, TextEdit::selection),
            is_typing: edit.is_some_and(TextEdit::is_typing),
            is_composing: edit.map_or_else(|| self.spelling.composing(), |edit| edit.marked().is_some()),
            is_left: self.left,
        };
        let seen = if lookup.is_some() { 0..usize::MAX } else { self.seen.clone() };
        if let Some(turn) = self.spelling.prepare(edit, result.revision, seen) {
            let letters = self.spelling.letters();
            let found = if waits { crate::spelling::inspect(speller, letters, &turn, true) } else { crate::spelling::checked(speller, letters, &turn) };
            if waits { result.revision = found.revision }
            changed |= self.spelling.finish(found.checked, found.typed, found.misspellings);
        }
        if !self.spelling.composing() {
            result.pending |= self.spelling.waits_in(self.seen.clone());
            if let Some(word) = lookup.and_then(|offset| self.spelling.mark_at(offset)) {
                (result.start, result.end) = (word.start, word.end);
                result.word = crate::text_editor::proposal(None, Some(speller.clone()), self.spelling.letters()[word].to_vec());
            }
        }
        changed
    }

    pub(super) fn describe(&self, out: &mut Writer) -> Option<()> {
        out.count(self.seen.start)?;
        out.count(self.seen.end)?;
        out.count(self.queries)?;
        out.byte(self.left.into())?;
        out.byte(self.spelling.is_pending().into())?;
        out.byte(self.spelling.waits_in(self.seen.clone()).into())?;
        for word in self.spelling.marks() {
            out.count(word.start)?;
            out.count(word.end)?;
        }
        Some(())
    }
}

impl LivePage {
    fn spell(&mut self, speller: &Arc<Speller>, revision: usize, waits: bool, focused: bool, lookup: Option<usize>) -> Option<Progress> {
        let revision = if waits { revision } else { speller.news().0 };
        let mut result = Progress { revision, settled: true, ..Progress::default() };
        let active = if focused && !self.page.types_secret() { self.page.focused_identity() } else { None };
        if let Some(identity) = active
            && !self.spelling.iter().any(|field| field.identity == identity)
        {
            self.spelling.push(Field { identity, ..Field::default() });
        }
        let mut at = 0;
        while at < self.spelling.len() {
            let identity = self.spelling[at].identity;
            let snapshot = self.page.snapshot().ok()?;
            let Some(element) = snapshot.layout.spelling_element(snapshot.session, identity).ok()? else {
                self.spelling.swap_remove(at);
                continue;
            };
            at += 1;
            if snapshot.layout.is_hidden(element) { continue }
            let focused = active == Some(identity);
            let seen = if focused { Some(interaction::seen_units(self)?) } else { None };
            let field = &mut self.spelling[at - 1];
            let (edit, lookup) = if let Some(seen) = seen {
                result.settled = !field.left && field.queries != 0 && field.seen == seen;
                field.queries += 1;
                field.seen = seen;
                (Some(self.page.field_edit()?), lookup)
            } else {
                if field.left && !field.spelling.needs_update(revision, field.seen.clone()) {
                    continue;
                }
                (None, None)
            };
            if field.update(edit, speller, waits, lookup, &mut result) {
                self.page.mark_misspelled(field.identity, &field.text, field.spelling.marks()).ok()?;
                result.changed = true;
            }
        }
        result.tracked = !self.spelling.is_empty();
        if !waits {
            let (latest, is_busy) = speller.news();
            result.pending |= is_busy || latest != revision;
            result.revision = latest;
        }
        Some(result)
    }
}

pub(crate) fn check(page: u64, speller: u64, revision: usize, waits: bool, focused: bool, lookup: Option<usize>) -> Option<Progress> {
    let handle = find::<PageHandle>(page)?;
    let speller = find::<Speller>(speller)?;
    let mut guard = handle.try_lock().ok()?;
    let live = guard.as_mut()?;
    let _fonts = live.library.lend_fonts();
    live.spell(&speller, revision, waits, focused, lookup)
}

pub struct Spelled {
    pub revision: usize,
    pub is_pending: bool,
    pub is_changed: bool,
}

pub fn spell_page(page: u64, speller: u64, revision: usize, waits: bool) -> Option<Spelled> {
    let is_typing = super::program::with_page(page, |page| page.field_edit().is_some_and(|edit| edit.multiline))?;
    let found = check(page, speller, revision, waits, is_typing, None)?;
    Some(Spelled { revision: found.revision, is_pending: found.pending, is_changed: found.changed })
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_runtime::controls::field::EditKind;
    use loom_spelling::{Dictionary, Script, Turn};

    fn checker() -> Arc<Speller> {
        let words = Dictionary::read(b"SET UTF-8\nTRY aehlorstw\nSFX S Y 1\nSFX S 0 s .\n", b"3\nhello\nworld/S\nthe\n").unwrap();
        Arc::new(Speller::of(Script::Latin, words))
    }

    #[test]
    fn marks_match_the_whole_text_after_edits_undo_and_redo() {
        let checker = checker();
        let rules = interaction::field_rules(None);
        let long = "hello wrold ".repeat(90);
        let run = "wrold,".repeat(30);
        let pieces = [&long, &format!("{long}teh"), &run, &run.repeat(2), "wrold", " ", "hello", ",", "-", "teh", "@", "\n", "the", "'", ".", "é", "👍", "s"];
        let mut state = 0x5EEDu64;
        let mut random = |limit: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % limit.max(1) as u64) as usize
        };
        let mut result = Progress::default();
        for _ in 0..40 {
            let mut edit = TextEdit::new("", 0, true);
            let mut field = Field::default();
            for _ in 0..60 {
                let start = random(edit.length() + 1);
                let length = if random(3) == 0 { random(8) } else { 0 };
                match random(8) {
                    0 => edit.select(start, start),
                    1 => edit.undo(),
                    2 => edit.redo(),
                    _ => {
                        let piece = pieces[random(pieces.len())];
                        let kind = if random(2) == 0 { EditKind::Typing } else { EditKind::Other };
                        edit.replace_range(&rules, Some(start..edit.length().min(start + length)), piece, kind).unwrap();
                    }
                }
                if random(3) > 0 {
                    let from = random(edit.length() + 1);
                    field.seen = if random(2) == 0 { 0..usize::MAX } else { from..from + random(400) };
                    field.update(Some(&edit), &checker, true, None, &mut result);
                }
                if edit.length() > 6000 {
                    edit.replace_range(&rules, Some(0..random(edit.length())), "", EditKind::Other).unwrap();
                }
            }
            field.seen = 0..usize::MAX;
            field.update(Some(&edit), &checker, true, None, &mut result);
            loop {
                field.update(None, &checker, true, None, &mut result);
                if !field.spelling.is_pending() { break }
            }
            let text = edit.text().encode_utf16().collect::<Vec<_>>();
            let full = checker.settled(&text, &Turn::whole(&text)).0;
            assert_eq!(field.spelling.marks(), full.misspellings, "{:?}", edit.text());
        }
    }

    #[test]
    fn marks_stay_while_a_long_text_is_checked_again() {
        let checker = checker();
        let text = "hello wrold teh ".repeat(800);
        let edit = TextEdit::new(&text, 0, true);
        let mut field = Field { seen: 0..usize::MAX, ..Field::default() };
        let mut result = Progress::default();
        field.update(Some(&edit), &checker, true, None, &mut result);
        while field.spelling.is_pending() {
            field.update(None, &checker, true, None, &mut result);
        }
        assert_eq!(field.spelling.marks().len(), 1600);
        result.revision = checker.ignore(&"teh".encode_utf16().collect::<Vec<_>>()).revision;
        field.update(None, &checker, true, None, &mut result);
        assert!(field.spelling.is_pending());
        assert!(field.spelling.marks().len() > 1200);
        while field.spelling.is_pending() {
            field.update(None, &checker, true, None, &mut result);
        }
        let letters = field.spelling.letters();
        assert_eq!(field.spelling.marks(), checker.settled(letters, &Turn::whole(letters)).0.misspellings);
        assert_eq!(field.spelling.marks().len(), 800);
    }
}
