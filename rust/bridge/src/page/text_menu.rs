use super::{frame::Writer, input::*, interaction::{scalar, shown_word}, selection::union};
use crate::find_text;
use loom_runtime::{controls::shown_text, session::Input};
use std::ops::Range;

const STILL_PRESSED: u8 = 0;
const NOTHING: u8 = 1;
const SELECTED: u8 = 2;

const SELECTS: u8 = 1;
const NAMES_LINK: u8 = 2;

fn span(value: Input<'_>) -> Option<Range<usize>> {
    let &[start, length] = list(value)? else { return None };
    let start: usize = integer(start)?;
    Some(start..start.checked_add(integer(length)?)?)
}

pub(super) fn answer(request: &[Input<'_>]) -> Option<Option<Vec<u8>>> {
    match request {
        [Input::Text("textMenu"), args @ ..] => Some(menu(args)),
        [Input::Text("textDrag"), args @ ..] => Some(drag(args)),
        _ => None,
    }
}

fn menu(args: &[Input<'_>]) -> Option<Vec<u8>> {
    let &[Input::Text(text), Input::Bool(anywhere), selected, link, word, Input::Bool(selection_only), Input::Bool(paragraph), Input::Bool(disabled), Input::Bool(selectable)] = args else {
        return None;
    };
    let native = paragraph || selection_only;
    if native && disabled { return None }
    let length = text.encode_utf16().count();
    let held = |value| span(value).filter(|range| !range.is_empty() && range.end <= length);
    let copy = |range: &Range<usize>| shown_text::copy(text, range.clone(), true);
    let (linked, header) = match link {
        Input::Null => (None, None),
        Input::List(&[range, header]) => (
            if matches!(range, Input::Null) { None } else { Some(span(range)?) },
            if let Input::Text(header) = header { Some(header) } else { None },
        ),
        _ => return None,
    };
    let selected = held(selected);
    let selects = selectable && selected.is_none();
    let range = if selected.is_some() {
        selected
    } else if !matches!(link, Input::Null) {
        linked.clone()
    } else if anywhere {
        held(word)
    } else {
        return None;
    };
    let copied = match &range { Some(range) => Some(copy(range)?), None => None };
    let name = linked.as_ref().and_then(copy).or(header);
    let selects = if selects && range.is_some() { SELECTS } else { 0 };
    let attributed = range.clone().or_else(|| (!native && header.is_none()).then_some(0..length));

    let mut w = Writer(Vec::new());
    for range in [range, attributed] {
        w.count(if range.is_some() { 2 } else { 0 })?;
        if let Some(range) = range {
            w.count(range.start)?;
            w.count(range.len())?;
        }
    }
    w.byte(selects | if name.is_some() { NAMES_LINK } else { 0 })?;
    w.string(copied.or(header).unwrap_or(if selection_only { "" } else { text }))?;
    w.string(name.unwrap_or_default())?;
    Some(w.0)
}

fn drag(args: &[Input<'_>]) -> Option<Vec<u8>> {
    let &[press, words, Input::Bool(whole), ends, lines] = args else { return None };
    if let &[x, y, px, py] = list(press)?
        && find_text::pressed(scalar(x)?, scalar(y)?, scalar(px)?, scalar(py)?)
    {
        return Some(vec![STILL_PRESSED]);
    }
    let words = if let Input::Text(text) = words { Some(text).filter(|text| !text.is_empty()) } else { None };
    let range = match (words, list(ends)?) {
        (Some(text), _) if whole => Some(0..text.encode_utf16().count()),
        (_, []) => None,
        (words, &[a, i, b, j]) => {
            let (a, i, b, j): (isize, isize, isize, isize) = (integer(a)?, integer(i)?, integer(b)?, integer(j)?);
            let first = a.min(b);
            let line = |at: isize| -> Option<(isize, isize)> {
                let line: &[Input<'_>] = list(*list(lines)?.get(usize::try_from(at - first).ok()?)?)?;
                let &[lower, upper] = line else { return None };
                Some((integer(lower)?, integer(upper)?))
            };
            if let Some(text) = words {
                let last = text.encode_utf16().count() - 1;
                let word = |at, index: isize| {
                    let (lower, upper) = line(at)?;
                    let index = usize::try_from(index.min(upper - 1).max(lower)).ok()?.min(last);
                    shown_word(text, index, true)
                };
                Some(union(word(a, i)?, word(b, j)?))
            } else {
                let mut selected = (isize::MAX, isize::MAX);
                for at in first..=a.max(b) {
                    selected = find_text::select_piece(selected, at, line(at)?, (a, i), (b, j))?;
                }
                (selected.0 != isize::MAX).then_some(usize::try_from(selected.0).ok()?..usize::try_from(selected.1).ok()?)
            }
        }
        _ => return None,
    };
    let mut w = Writer(Vec::new());
    w.byte(if range.is_some() { SELECTED } else { NOTHING })?;
    if let Some(range) = range {
        w.count(range.start)?;
        w.count(range.len())?;
    }
    Some(w.0)
}

#[cfg(test)]
#[path = "text_menu_tests.rs"]
mod tests;
