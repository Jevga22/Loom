use super::{loom_editor_follow, loom_text_service};
use loom_runtime::controls::text_drop::{self, Action, DragOffer, Offer, Transfer};
use loom_runtime::controls::text_checking::{NOT_FOUND, Span};
use crate::text_tools::{self, EditorPositions};

#[test]
fn only_a_place_within_the_dragged_text_is_inside() {
    let hover = |i| Offer::local(0).hover(i, text_tools::dragged(4, 3).as_ref(), true);
    let inside: Vec<usize> = (3..=8).filter(|&i| !hover(i).caret).collect();
    assert_eq!(inside, [5, 6]);
    assert_eq!(hover(5).action, Action::None);
    assert_eq!(hover(4).action, Action::Move);
    assert_eq!(hover(7).action, Action::Move);
    assert!(!Offer::local(0).hover(5, text_tools::dragged(-1, 0).as_ref(), true).caret);
    assert!(Offer::local(0).hover(5, text_tools::dragged(-1, 0).as_ref(), false).caret);
}

#[test]
fn text_moves_within_its_editor_and_is_copied_from_elsewhere() {
    let action = |copy, movable, generic, same| {
        let offer = Offer { copy, movable, generic };
        offer.hover(0, text_tools::dragged(4, 3).as_ref(), same).action
    };
    assert_eq!(action(true, true, false, true), Action::Move);
    assert_eq!(action(true, true, false, false), Action::Copy);
    assert_eq!(action(true, false, false, true), Action::Copy);
    assert_eq!(action(false, false, true, false), Action::Generic);
    assert_eq!(action(false, true, false, false), Action::None);
}

#[test]
fn a_drop_rechecks_the_source_after_unmarking_even_for_a_copy() {
    for moving in [false, true] {
        assert!(Transfer::new(1, text_tools::dragged(-1, 0), true, moving, 6).finished);
        assert!(Transfer::new(1, text_tools::dragged(4, 3), true, moving, 6).finished);
        let valid = Transfer::new(1, text_tools::dragged(4, 3), true, moving, 7);
        assert!(!valid.finished);
        assert_eq!(valid.erase, moving);
        assert_eq!(valid.grouped, moving);
    }
    let outside = Transfer::new(1, text_tools::dragged(-1, 0), false, false, 6);
    assert!(!outside.finished && !outside.erase && !outside.grouped);
}

#[test]
fn the_dragged_text_goes_away_only_when_it_was_moved() {
    assert!(text_drop::removed(text_tools::dragged(4, 3), true, 7).is_some());
    assert!(text_drop::removed(text_tools::dragged(4, 3), false, 7).is_none());
    assert!(text_drop::removed(text_tools::dragged(4, 3), true, 6).is_none());
}

#[test]
fn a_read_only_editor_offers_only_a_copy() {
    let offer = |copy, movable, delete| DragOffer {
        copy,
        movable,
        delete,
    };
    assert_eq!(text_drop::offer(true, true), offer(true, true, false));
    assert_eq!(text_drop::offer(false, true), offer(true, false, true));
    assert_eq!(text_drop::offer(true, false), offer(true, false, false));
    assert_eq!(text_drop::offer(false, false), offer(true, false, false));
}

#[test]
fn dragged_text_follows_edits_around_it_and_is_lost_when_edited() {
    let start = |location, length, delta| {
        let state = EditorPositions {
            dragged: Span::new(4, 3),
            pending: Span::new(4, 3),
            press: 5,
            replacement: Span::new(location, length),
            ..Default::default()
        };
        let next = loom_editor_follow(state, delta, 10, -1, false);
        assert_eq!(next.dragged, next.pending);
        if next.dragged.location == NOT_FOUND { return -1 }
        assert_eq!(next.press, next.pending.location + 1);
        next.dragged.location
    };
    assert_eq!(start(0, 2, 2), 6);
    assert_eq!(start(1, 0, -2), 2);
    assert_eq!(start(4, 1, 1), 5);
    assert_eq!(start(7, 5, 5), 4);
    assert!(start(5, 1, 1) < 0);
    assert!(start(3, 1, -1) < 0);
}

#[test]
fn outside_changes_preserve_direction_and_only_collapse_overlapping_selections() {
    let state = EditorPositions { anchor: 7, head: 3, caret: 5, replacement: Span::new(4, 2), ..Default::default() };
    let inserted = loom_editor_follow(state, 2, 10, -1, true);
    assert_eq!((inserted.anchor, inserted.head, inserted.caret), (9, 3, 7));
    let replaced = loom_editor_follow(state, -1, 7, -1, true);
    assert_eq!((replaced.anchor, replaced.head, replaced.caret), (6, 6, 6));
    let caret = EditorPositions { anchor: 5, head: 5, ..state };
    assert_eq!(loom_editor_follow(caret, -1, 7, -1, true).head, 6);
}

#[test]
fn composition_keeps_edits_on_both_sides_and_discards_an_interior_insertion() {
    let state = EditorPositions { marked: Span::new(2, 3), saved: Span::new(2, 1), ..Default::default() };
    let insert = |at| loom_editor_follow(EditorPositions { replacement: Span::new(at, 2), ..state }, 2, 9, 5, true);
    let before = insert(2);
    assert_eq!(before.marked, Span::new(4, 3));
    assert_eq!(before.saved, Span::new(4, 1));
    assert_eq!(before.replacement, Span::new(2, 0));
    let after = insert(5);
    assert_eq!(after.marked, state.marked);
    assert_eq!(after.saved, state.saved);
    assert_eq!(after.replacement, Span::new(3, 0));
    assert_eq!(insert(3).marked.location, NOT_FOUND);
}

#[test]
fn a_service_needs_a_selection_to_send_and_an_editor_to_return() {
    assert!(!loom_text_service(false, false, false, false, true, true));
    assert!(loom_text_service(true, true, false, false, true, false));
    assert!(!loom_text_service(true, true, false, false, false, true));
    assert!(!loom_text_service(true, false, false, false, true, true));
    assert!(loom_text_service(false, false, true, true, false, true));
    assert!(!loom_text_service(false, false, true, true, true, false));
    assert!(!loom_text_service(true, true, true, false, true, true));
    assert!(loom_text_service(true, true, true, true, true, true));
}
