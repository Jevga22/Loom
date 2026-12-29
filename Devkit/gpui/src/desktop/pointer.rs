use super::window;
use gpui::CursorStyle;
use safer_ffi::prelude::*;
use std::cell::RefCell;

const CONCEALED: u32 = u32::MAX;
const PUSHED_LIMIT: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    Ask(u32),
    Hold(u32),
    Release,
}

#[derive(Default)]
struct Pushed(Vec<u32>);

impl Pushed {
    fn set(&mut self, kind: u32) -> Change {
        match self.0.last_mut() {
            Some(top) => {
                *top = kind;
                Change::Hold(kind)
            }
            None => Change::Ask(kind),
        }
    }

    fn push(&mut self, kind: u32) -> Change {
        if self.0.len() < PUSHED_LIMIT {
            self.0.push(kind);
            return Change::Hold(kind);
        }
        self.set(kind)
    }

    fn pop(&mut self) -> Option<Change> {
        self.0.pop()?;
        Some(self.0.last().map_or(Change::Release, |kind| Change::Hold(*kind)))
    }
}

#[derive(Default)]
pub struct Pointer {
    page: u32,
    asked: Option<u32>,
    held: Option<u32>,
    pushed: Pushed,
}

impl Pointer {
    fn show(&mut self, page: u32) -> u32 {
        if page != self.page {
            self.page = page;
            self.asked = None;
        }
        self.current()
    }

    fn current(&self) -> u32 {
        self.held.or(self.asked).unwrap_or(self.page)
    }
}

thread_local! {
    static POINTER: RefCell<Pointer> = RefCell::default();
}

pub fn reset() {
    POINTER.take();
}

pub fn swap(kept: &mut Pointer) {
    POINTER.with_borrow_mut(|p| std::mem::swap(p, kept));
}

pub fn show(page: u32) -> u32 {
    let shown = POINTER.with_borrow_mut(|p| p.show(page));
    if super::pointer_lock::is_held() { CONCEALED } else { shown }
}

pub fn style(kind: u32) -> CursorStyle {
    match kind {
        1 => CursorStyle::PointingHand,
        2 => CursorStyle::IBeam,
        3 => CursorStyle::ResizeLeftRight,
        4 => CursorStyle::ResizeUpDown,
        5 | 6 | 9 if cfg!(target_os = "windows") => CursorStyle::PointingHand,
        5 => CursorStyle::OpenHand,
        6 => CursorStyle::ClosedHand,
        7 => CursorStyle::Crosshair,
        8 => CursorStyle::OperationNotAllowed,
        9 => CursorStyle::DragCopy,
        10 => CursorStyle::ContextualMenu,
        11 => CursorStyle::ResizeUpLeftDownRight,
        12 => CursorStyle::ResizeUpRightDownLeft,
        13 => CursorStyle::ResizeLeft,
        14 => CursorStyle::ResizeRight,
        15 => CursorStyle::ResizeUp,
        16 => CursorStyle::ResizeDown,
        17 => CursorStyle::IBeamCursorForVerticalLayout,
        18 => CursorStyle::DragLink,
        #[cfg(not(target_os = "android"))]
        19 => CursorStyle::ScrollUpDown,
        #[cfg(not(target_os = "android"))]
        20 => CursorStyle::ScrollUp,
        #[cfg(not(target_os = "android"))]
        21 => CursorStyle::ScrollDown,
        CONCEALED => CursorStyle::ResizeColumn,
        _ => CursorStyle::Arrow,
    }
}

fn change(f: impl FnOnce(&mut Pointer)) {
    let changed = POINTER.with_borrow_mut(|pointer| {
        let before = pointer.current();
        f(pointer);
        pointer.current() != before
    });
    if changed {
        window::loom_host_redraw();
    }
}

#[ffi_export]
pub fn loom_cursor_ask(kind: u32) {
    change(|p| p.asked = Some(kind));
}

#[ffi_export]
pub fn loom_cursor_hold(kind: u32) {
    change(|p| p.held = Some(kind));
}

#[ffi_export]
pub fn loom_cursor_release() {
    change(|p| {
        p.held = None;
        p.asked = None;
    });
}

fn apply(change: Change) {
    match change {
        Change::Ask(kind) => loom_cursor_ask(kind),
        Change::Hold(kind) => loom_cursor_hold(kind),
        Change::Release => loom_cursor_release(),
    }
}

#[ffi_export]
pub fn loom_cursor_set(kind: u32) {
    apply(POINTER.with_borrow_mut(|p| p.pushed.set(kind)));
}

#[ffi_export]
pub fn loom_cursor_push(kind: u32) {
    apply(POINTER.with_borrow_mut(|p| p.pushed.push(kind)));
}

#[ffi_export]
pub fn loom_cursor_pop() {
    if let Some(change) = POINTER.with_borrow_mut(|p| p.pushed.pop()) {
        apply(change);
    }
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_cursor_visible(visible: bool) {
    winsafe::ShowCursor(visible);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recycled_surface_does_not_keep_the_previous_cursor() {
        use crate::desktop::{media, surface};

        let _guard = media::tests::exclusive();
        surface::recycle();
        loom_cursor_ask(1);
        assert_eq!(show(0), 1);
        surface::recycle();
        assert_eq!(show(0), 0);
        loom_cursor_push(2);
        assert_eq!(show(0), 2);
        surface::recycle();
        assert_eq!(show(1), 1);
        loom_cursor_set(3);
        assert_eq!(show(0), 0);
    }

    #[test]
    fn a_pop_in_another_pane_cannot_take_the_first_cursor() {
        let mut other = Default::default();
        loom_cursor_push(1);
        swap(&mut other);
        loom_cursor_pop();
        swap(&mut other);
        assert_eq!(show(0), 1);
        loom_cursor_pop();
        assert_eq!(show(0), 0);
    }

    #[test]
    fn an_asked_cursor_lasts_until_the_page_shows_another() {
        let mut pointer = Pointer::default();
        assert_eq!(pointer.show(1), 1);
        pointer.asked = Some(5);
        assert_eq!([pointer.show(1), pointer.show(1)], [5, 5]);
        assert_eq!([pointer.show(0), pointer.show(1)], [0, 1]);
    }

    #[test]
    fn a_held_cursor_stays_over_every_part_of_the_page() {
        let mut pointer = Pointer { held: Some(6), ..Pointer::default() };
        assert_eq!([pointer.show(0), pointer.show(1), pointer.show(2)], [6, 6, 6]);
        pointer.asked = Some(7);
        assert_eq!(pointer.show(2), 6);
        pointer.held = None;
        assert_eq!([pointer.show(2), pointer.show(3)], [7, 3]);
    }

    const ARROW: u32 = 0;
    const OPEN_HAND: u32 = 5;
    const CLOSED_HAND: u32 = 6;
    const CROSSHAIR: u32 = 7;

    #[test]
    fn a_pushed_cursor_is_held_until_the_last_pop() {
        let mut pushed = Pushed::default();
        let changes = [
            Some(pushed.set(OPEN_HAND)),
            Some(pushed.push(CLOSED_HAND)),
            Some(pushed.push(CROSSHAIR)),
            pushed.pop(),
            pushed.pop(),
            pushed.pop(),
        ];
        let expected = [Change::Ask(OPEN_HAND), Change::Hold(CLOSED_HAND), Change::Hold(CROSSHAIR), Change::Hold(CLOSED_HAND), Change::Release];
        assert_eq!(changes.iter().flatten().copied().collect::<Vec<_>>(), expected);
        assert_eq!(changes[5], None);
    }

    #[test]
    fn a_cursor_set_during_a_push_replaces_the_pushed_one() {
        let mut pushed = Pushed::default();
        let changes = [Some(pushed.push(CLOSED_HAND)), Some(pushed.set(ARROW)), Some(pushed.push(OPEN_HAND)), pushed.pop()];
        let expected = [Change::Hold(CLOSED_HAND), Change::Hold(ARROW), Change::Hold(OPEN_HAND), Change::Hold(ARROW)];
        assert_eq!(changes.map(Option::unwrap), expected);
    }

    #[test]
    fn a_push_past_the_limit_replaces_the_top_cursor() {
        let mut pushed = Pushed::default();
        for kind in 0..PUSHED_LIMIT as u32 {
            assert_eq!(pushed.push(kind), Change::Hold(kind));
        }
        assert_eq!(pushed.push(CROSSHAIR), Change::Hold(CROSSHAIR));
        assert_eq!(pushed.0.len(), PUSHED_LIMIT);
        assert_eq!(pushed.pop(), Some(Change::Hold(PUSHED_LIMIT as u32 - 2)));
    }

    #[test]
    fn the_pushed_cursors_reach_the_pointer_of_the_thread() {
        loom_cursor_set(OPEN_HAND);
        assert_eq!(POINTER.with_borrow(|p| (p.asked, p.held)), (Some(OPEN_HAND), None));
        loom_cursor_push(CLOSED_HAND);
        assert_eq!(POINTER.with_borrow(|p| p.held), Some(CLOSED_HAND));
        loom_cursor_pop();
        assert_eq!(POINTER.with_borrow(|p| (p.asked, p.held)), (None, None));
        loom_cursor_pop();
        assert_eq!(POINTER.with_borrow(|p| p.pushed.0.len()), 0);
    }
}
