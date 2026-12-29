use super::*;

fn char_range(editor: &FieldEditor, range: Range<usize>) -> Range<usize> {
    let index = |offset| {
        editor
            .edit
            .character_for_utf16(&FixtureCharacters, offset, false)
            .unwrap()
    };
    index(range.start)..index(range.end)
}

fn query(editor: &FieldEditor, limit: i64, before: bool) -> &str {
    let n = limit.max(0) as usize;
    let s = editor
        .surrounding(
            &FixtureCharacters,
            if before { n } else { 0 },
            if before { 0 } else { n },
        )
        .unwrap();
    if before {
        &s.text[..position(s.text, s.selection.start).0]
    } else {
        &s.text[position(s.text, s.selection.end).0..]
    }
}

#[test]
fn utf16_round_trip_and_boundaries() {
    let editor = FieldEditor::new("a😀b👨‍👩‍👧‍👦e\u{0301}你", false, 0, 0);
    assert_eq!(count(&FixtureCharacters, editor.edit.text()).unwrap(), 6);
    assert_eq!(editor.edit.length(), 1 + 2 + 1 + 11 + 2 + 1);
    let expected_utf16 = [0, 1, 3, 4, 15, 17, 18];
    for (char_index, utf16) in expected_utf16.into_iter().enumerate() {
        assert_eq!(
            editor
                .edit
                .utf16_for_character(&FixtureCharacters, char_index)
                .unwrap(),
            utf16
        );
        assert_eq!(
            editor
                .edit
                .character_for_utf16(&FixtureCharacters, utf16, false)
                .unwrap(),
            char_index
        );
        assert_eq!(
            editor
                .edit
                .character_for_utf16(&FixtureCharacters, utf16, true)
                .unwrap(),
            char_index
        );
    }
    assert_eq!(
        editor
            .edit
            .character_for_utf16(&FixtureCharacters, 2, false)
            .unwrap(),
        1
    );
    assert_eq!(
        editor
            .edit
            .character_for_utf16(&FixtureCharacters, 2, true)
            .unwrap(),
        2
    );
    assert_eq!(
        editor
            .edit
            .character_for_utf16(&FixtureCharacters, 7, false)
            .unwrap(),
        3
    );
    assert_eq!(
        editor
            .edit
            .character_for_utf16(&FixtureCharacters, 7, true)
            .unwrap(),
        4
    );
    assert_eq!(
        editor
            .edit
            .character_for_utf16(&FixtureCharacters, 16, false)
            .unwrap(),
        4
    );
    assert_eq!(
        editor
            .edit
            .character_for_utf16(&FixtureCharacters, 16, true)
            .unwrap(),
        5
    );
    let below = editor.span(&FixtureCharacters, -100, -100).unwrap();
    assert_eq!(below, 0..0);
    assert_eq!(
        editor
            .edit
            .character_for_utf16(&FixtureCharacters, below.start, false)
            .unwrap(),
        0
    );
    assert_eq!(
        editor
            .edit
            .character_for_utf16(&FixtureCharacters, 999, true)
            .unwrap(),
        6
    );
}
#[test]
fn bounds_clamping_on_ranges_and_queries() {
    let mut editor = FieldEditor::new("hi😀", false, 0, 1);
    apply(
        &mut editor,
        Some(1),
        Select {
            start: -50,
            end: 500,
        },
    );
    assert_eq!(char_range(&editor, editor.edit.selection()), 0..3);
    assert_eq!(editor.edit.selection(), 0..4);
    apply(&mut editor, Some(1), Select { start: 3, end: 3 });
    assert_eq!(char_range(&editor, editor.edit.selection()), 2..2);
    assert_eq!(editor.edit.selection(), 2..2);
    apply(&mut editor, Some(1), Select { start: 4, end: 1 });
    assert_eq!(char_range(&editor, editor.edit.selection()), 1..3);
    assert_eq!(editor.edit.selected(), "i😀");
    apply(&mut editor, Some(1), ComposeRegion { start: 3, end: -4 });
    assert_eq!(
        editor.edit.marked().map(|r| char_range(&editor, r)),
        Some(0..3)
    );
    let negative_delete = apply(
        &mut editor,
        Some(1),
        DeleteSurrounding {
            before: -1,
            after: 0,
            keeping_composition: true,
        },
    );
    assert!(negative_delete.rejected);
    assert_eq!(editor.edit.text(), "hi😀");
    let negative_code_point_delete = apply(
        &mut editor,
        Some(1),
        DeleteCodePoints {
            before: 0,
            after: -2,
        },
    );
    assert!(negative_code_point_delete.rejected);
    assert_eq!(editor.edit.text(), "hi😀");
    assert_eq!(query(&editor, -5, true), "");
    assert_eq!(query(&editor, -5, false), "");
}
#[test]
fn latin_autocorrection_single_final_commit() {
    let mut editor = FieldEditor::new("", false, 0, 1);
    for step in ["t", "te", "teh"] {
        let result = apply(
            &mut editor,
            Some(1),
            Compose {
                text: step,
                cursor: 1,
            },
        );
        assert!(!(result.committed));
        assert_eq!(marked_text(&editor), Some(step));
    }
    assert_eq!(editor.commit_count, 0);
    assert!(!apply(&mut editor, Some(1), BeginBatch).rejected);
    let replace = apply(
        &mut editor,
        Some(1),
        Commit {
            text: "the",
            cursor: 1,
        },
    );
    assert!(!(replace.committed));
    let space = apply(
        &mut editor,
        Some(1),
        Commit {
            text: " ",
            cursor: 1,
        },
    );
    assert!(!(space.committed));
    let end = apply(&mut editor, Some(1), EndBatch);
    assert!(end.committed);
    assert_eq!(editor.edit.text(), "the ");
    assert!((editor.edit.marked().map(|r| char_range(&editor, r))).is_none());
    assert_eq!(editor.edit.selection(), 4..4);
    assert_eq!(editor.commit_count, 1);
}
#[test]
fn cjk_composition_and_finish() {
    let mut editor = FieldEditor::new("", false, 0, 2);
    for prefix in ["n", "ni", "nih", "niha", "nihao"] {
        let result = apply(
            &mut editor,
            Some(2),
            Compose {
                text: prefix,
                cursor: 1,
            },
        );
        assert!(!(result.committed));
        assert_eq!(editor.edit.text(), prefix);
        assert_eq!(editor.edit.marked(), Some(0..prefix.encode_utf16().count()));
    }
    assert_eq!(editor.commit_count, 0);
    let commit = apply(
        &mut editor,
        Some(2),
        Commit {
            text: "你好",
            cursor: 1,
        },
    );
    assert!(commit.committed);
    assert_eq!(editor.edit.text(), "你好");
    assert!((editor.edit.marked().map(|r| char_range(&editor, r))).is_none());
    assert_eq!(editor.edit.selection(), 2..2);
    assert_eq!(editor.commit_count, 1);
    apply(
        &mut editor,
        Some(2),
        Compose {
            text: "世界",
            cursor: 1,
        },
    );
    assert_eq!(editor.edit.text(), "你好世界");
    assert_eq!(editor.edit.marked(), Some(2..4));
    let finished = apply(&mut editor, Some(2), FinishComposition);
    assert!(finished.committed);
    assert!((editor.edit.marked().map(|r| char_range(&editor, r))).is_none());
    assert_eq!(editor.commit_count, 2);
}
#[test]
fn empty_composing_region_commits_draft_once() {
    let mut editor = FieldEditor::new("", false, 0, 1);
    assert!(
        !(apply(
            &mut editor,
            Some(1),
            Compose {
                text: "に",
                cursor: 1
            }
        )
        .committed)
    );
    assert!(apply(&mut editor, Some(2), ComposeRegion { start: 1, end: 1 }).rejected);
    assert_eq!(marked_text(&editor), Some("に"));
    assert!(apply(&mut editor, Some(1), ComposeRegion { start: 1, end: 1 }).committed);
    assert_eq!(editor.edit.text(), "に");
    assert!((editor.edit.marked().map(|r| char_range(&editor, r))).is_none());
    assert!(!(apply(&mut editor, Some(1), FinishComposition).committed));
    assert!(!(apply(&mut editor, None, EndSession).committed));
    assert_eq!(editor.commit_count, 1);
}
#[test]
fn empty_composing_text_commits_deletion_of_selected_or_marked_text() {
    for composing in [false, true] {
        let mut editor = FieldEditor::new("a😀b", false, 0, 1);
        apply(&mut editor, Some(1), Select { start: 1, end: 3 });
        if composing {
            apply(
                &mut editor,
                Some(1),
                Compose {
                    text: "に",
                    cursor: 1,
                },
            );
        }
        assert!(
            apply(
                &mut editor,
                Some(1),
                Compose {
                    text: "",
                    cursor: 1
                }
            )
            .committed
        );
        assert_eq!(editor.edit.text(), "ab");
        assert!((editor.edit.marked().map(|r| char_range(&editor, r))).is_none());
        assert!(!(apply(&mut editor, Some(1), FinishComposition).committed));
        assert_eq!(editor.commit_count, 1);
        apply(&mut editor, None, Undo);
        assert_eq!(editor.edit.text(), "a😀b");
    }
}
#[test]
fn empty_composing_region_defers_commit_until_batch_ends() {
    let mut editor = FieldEditor::new("a", false, 2, 0);
    apply(&mut editor, None, BeginBatch);
    apply(
        &mut editor,
        None,
        Compose {
            text: "ni",
            cursor: 1,
        },
    );
    assert!(!(apply(&mut editor, None, ComposeRegion { start: 3, end: 3 }).committed));
    assert_eq!(editor.edit.text(), "an");
    assert!(!(apply(&mut editor, None, FinishComposition).committed));
    assert!(apply(&mut editor, None, EndBatch).committed);
    assert_eq!(editor.commit_count, 1);
}
#[test]
fn batch_does_not_publish_the_next_draft() {
    let mut editor = FieldEditor::new("", false, 1, 0);
    apply(&mut editor, None, BeginBatch);
    apply(&mut editor, None, BeginBatch);
    apply(
        &mut editor,
        None,
        Compose {
            text: "a",
            cursor: 1,
        },
    );
    assert!(!(apply(&mut editor, None, ComposeRegion { start: 1, end: 1 }).committed));
    apply(
        &mut editor,
        None,
        Compose {
            text: "bad",
            cursor: 1,
        },
    );
    assert!(!(apply(&mut editor, None, EndBatch).committed));
    assert!(!(apply(&mut editor, None, EndBatch).committed));
    assert_eq!(marked_text(&editor), Some("bad"));
    assert_eq!(editor.commit_count, 0);
    let current = editor.edit.text().to_owned();
    assert!(!(apply(&mut editor, None, Reset(&current)).changed()));
    assert!(
        apply(
            &mut editor,
            None,
            Compose {
                text: "",
                cursor: 1
            }
        )
        .committed
    );
    assert_eq!(editor.edit.text(), "a");
    assert!(!(apply(&mut editor, None, EndSession).committed));
    assert_eq!(editor.commit_count, 1);
}
#[test]
fn external_reset_discards_deferred_batch_commit() {
    let mut editor = FieldEditor::new("", false, 0, 0);
    apply(&mut editor, None, BeginBatch);
    apply(
        &mut editor,
        None,
        Commit {
            text: "a",
            cursor: 1,
        },
    );
    apply(
        &mut editor,
        None,
        Compose {
            text: "draft",
            cursor: 1,
        },
    );
    assert!(!(apply(&mut editor, None, EndBatch).committed));
    assert!(apply(&mut editor, None, Reset("external")).text_changed);
    assert!(!(apply(&mut editor, None, EndSession).committed));
    assert_eq!(editor.commit_count, 0);
}
#[test]
fn moving_the_composing_region_does_not_commit_rejected_input() {
    for limit in [0, 1] {
        let mut editor = FieldEditor::new("", false, limit, 0);
        editor.edit.allow = "[0-9]".into();
        apply(
            &mut editor,
            None,
            Compose {
                text: "xx",
                cursor: 1,
            },
        );
        assert!(!(apply(&mut editor, None, ComposeRegion { start: 1, end: 2 }).committed));
        assert!(
            !(apply(
                &mut editor,
                None,
                Compose {
                    text: "",
                    cursor: 1
                }
            )
            .committed)
        );
        assert_eq!(editor.edit.text(), "");
        assert!((editor.edit.marked().map(|r| char_range(&editor, r))).is_none());
        assert_eq!(editor.commit_count, 0);
    }
}
#[test]
fn moving_the_composing_region_before_rejected_draft_replaces_committed_text() {
    let mut editor = FieldEditor::new("12", false, 2, 1);
    editor.edit.allow = "[0-9]".into();
    assert!(
        !(apply(
            &mut editor,
            Some(1),
            Compose {
                text: "x",
                cursor: 1
            }
        )
        .committed)
    );
    assert_eq!(editor.edit.text(), "12x");
    assert!(!(apply(&mut editor, Some(1), ComposeRegion { start: 0, end: 2 }).committed));
    assert_eq!(editor.edit.text(), "12");
    assert_eq!(marked_text(&editor), Some("12"));
    assert_eq!(editor.commit_count, 0);
    assert_eq!(editor.edit.undo_depth(), 0);
    assert!(
        apply(
            &mut editor,
            Some(1),
            Commit {
                text: "3",
                cursor: 1
            }
        )
        .committed
    );
    assert_eq!(editor.edit.text(), "3");
    assert!((editor.edit.marked().map(|r| char_range(&editor, r))).is_none());
    assert_eq!(editor.commit_count, 1);
    assert_eq!(editor.edit.undo_depth(), 1);
    apply(&mut editor, None, Undo);
    assert_eq!(editor.edit.text(), "12");
    assert_eq!(editor.edit.selection(), 2..2);
}
#[test]
fn moving_the_composing_region_after_rejected_draft_tracks_utf16_suffix() {
    for (start, end, draft) in [(1, 1, "💡x"), (3, 1, "x")] {
        let mut editor = FieldEditor::new("1😀23", false, 4, 1);
        editor.edit.allow = "[0-9]".into();
        apply(
            &mut editor,
            Some(1),
            Select {
                start: start,
                end: end,
            },
        );
        apply(
            &mut editor,
            Some(1),
            Compose {
                text: draft,
                cursor: 1,
            },
        );
        let suffix = editor.edit.length() as i64 - 2;
        assert!(
            !(apply(
                &mut editor,
                Some(1),
                ComposeRegion {
                    start: suffix,
                    end: suffix + 2
                }
            )
            .committed)
        );
        assert_eq!(editor.edit.text(), "1😀23");
        assert_eq!(editor.edit.marked(), Some(3..5));
        assert_eq!(editor.edit.anchor(), start as usize);
        assert_eq!(editor.edit.caret(), end as usize);
        assert!(
            apply(
                &mut editor,
                Some(1),
                Commit {
                    text: "4",
                    cursor: 1
                }
            )
            .committed
        );
        assert_eq!(editor.edit.text(), "1😀4");
        assert_eq!(editor.edit.undo_depth(), 1);
        apply(&mut editor, None, Undo);
        assert_eq!(editor.edit.text(), "1😀23");
        assert_eq!(editor.edit.anchor(), start as usize);
        assert_eq!(editor.edit.caret(), end as usize);
    }
}
#[test]
fn moving_the_composing_region_after_expanding_rejected_draft_keeps_the_prefix() {
    let mut editor = FieldEditor::new("12", false, 2, 1);
    editor.edit.allow = "[0-9]".into();
    apply(
        &mut editor,
        Some(1),
        Compose {
            text: "x",
            cursor: 1,
        },
    );
    assert!(!(apply(&mut editor, Some(1), ComposeRegion { start: 1, end: 3 }).committed));
    assert_eq!(marked_text(&editor), Some("2x"));
    assert!(!(apply(&mut editor, Some(1), ComposeRegion { start: 0, end: 1 }).committed));
    assert_eq!(editor.edit.text(), "12");
    assert_eq!(marked_text(&editor), Some("1"));
    assert!(
        apply(
            &mut editor,
            Some(1),
            Commit {
                text: "3",
                cursor: 1
            }
        )
        .committed
    );
    assert_eq!(editor.edit.text(), "32");
    assert_eq!(editor.edit.undo_depth(), 1);
    apply(&mut editor, None, Undo);
    assert_eq!(editor.edit.text(), "12");
    assert_eq!(editor.edit.selection(), 2..2);
}
#[test]
fn moving_the_composing_region_after_expanding_rejected_draft_tracks_utf16_suffix() {
    let mut editor = FieldEditor::new("1😀243", false, 5, 1);
    editor.edit.allow = "[0-9]".into();
    apply(&mut editor, Some(1), Select { start: 1, end: 3 });
    apply(
        &mut editor,
        Some(1),
        Compose {
            text: "x",
            cursor: 1,
        },
    );
    assert_eq!(editor.edit.text(), "1x243");
    assert!(!(apply(&mut editor, Some(1), ComposeRegion { start: 0, end: 4 }).committed));
    assert_eq!(marked_text(&editor), Some("1x24"));
    assert!(!(apply(&mut editor, Some(1), ComposeRegion { start: 4, end: 5 }).committed));
    assert_eq!(editor.edit.text(), "1😀243");
    assert_eq!(editor.edit.marked(), Some(5..6));
    assert!(
        apply(
            &mut editor,
            Some(1),
            Commit {
                text: "5",
                cursor: 1
            }
        )
        .committed
    );
    assert_eq!(editor.edit.text(), "1😀245");
    apply(&mut editor, None, Undo);
    assert_eq!(editor.edit.text(), "1😀243");
    assert_eq!(editor.edit.selection(), 1..3);
}
#[test]
fn moving_the_composing_region_over_part_of_rejected_draft_restores_selection() {
    let mut editor = FieldEditor::new("1234", false, 0, 1);
    editor.edit.allow = "[0-9]".into();
    apply(&mut editor, Some(1), Select { start: 3, end: 1 });
    apply(
        &mut editor,
        Some(1),
        Compose {
            text: "xx",
            cursor: 1,
        },
    );
    assert_eq!(editor.edit.text(), "1xx4");
    assert!(!(apply(&mut editor, Some(1), ComposeRegion { start: 2, end: 4 }).committed));
    assert_eq!(editor.edit.text(), "1234");
    assert!((editor.edit.marked().map(|r| char_range(&editor, r))).is_none());
    assert_eq!(editor.edit.anchor(), 3);
    assert_eq!(editor.edit.caret(), 1);
    assert_eq!(editor.edit.undo_depth(), 0);
}
#[test]
fn moving_the_composing_region_does_not_split_restored_flag() {
    let mut editor = FieldEditor::new("1🇧🇷3", false, 0, 1);
    editor.edit.allow = "[0-9]".into();
    apply(&mut editor, Some(1), Select { start: 0, end: 1 });
    apply(
        &mut editor,
        Some(1),
        Compose {
            text: "🇦",
            cursor: 1,
        },
    );
    assert_eq!(editor.edit.text(), "🇦🇧🇷3");
    assert!(!(apply(&mut editor, Some(1), ComposeRegion { start: 4, end: 6 }).committed));
    assert_eq!(editor.edit.text(), "1🇧🇷3");
    assert!((editor.edit.marked().map(|r| char_range(&editor, r))).is_none());
    assert_eq!(editor.edit.selected(), "1");
}
#[test]
fn moving_the_composing_region_after_surrounding_deletion_restores_selection() {
    let mut editor = FieldEditor::new("12333", false, 5, 1);
    editor.edit.allow = "[0-9]".into();
    apply(&mut editor, Some(1), Select { start: 2, end: 2 });
    apply(
        &mut editor,
        Some(1),
        Compose {
            text: "x",
            cursor: 1,
        },
    );
    apply(&mut editor, Some(1), Select { start: 6, end: 6 });
    apply(
        &mut editor,
        Some(1),
        DeleteSurrounding {
            before: 1,
            after: 0,
            keeping_composition: true,
        },
    );
    assert_eq!(editor.edit.text(), "12x33");
    assert!(!(apply(&mut editor, Some(1), ComposeRegion { start: 3, end: 4 }).committed));
    assert_eq!(editor.edit.text(), "12333");
    assert!((editor.edit.marked().map(|r| char_range(&editor, r))).is_none());
    assert_eq!(editor.edit.selection(), 2..2);
    assert_eq!(editor.edit.undo_depth(), 0);
}
#[test]
fn emoji_deletion_preserves_valid_graphemes() {
    let mut editor = FieldEditor::new("Hi 👋🏽👨‍👩‍👧‍👦😀", false, 0, 3);
    assert_eq!(count(&FixtureCharacters, editor.edit.text()).unwrap(), 6);
    apply(
        &mut editor,
        Some(3),
        DeleteSurrounding {
            before: 1,
            after: 0,
            keeping_composition: true,
        },
    );
    assert_eq!(editor.edit.text(), "Hi 👋🏽👨‍👩‍👧‍👦");
    assert_eq!(char_range(&editor, editor.edit.selection()), 5..5);
    apply(
        &mut editor,
        Some(3),
        DeleteSurrounding {
            before: 1,
            after: 0,
            keeping_composition: true,
        },
    );
    assert_eq!(editor.edit.text(), "Hi 👋🏽");
    assert_eq!(char_range(&editor, editor.edit.selection()), 4..4);
    apply(
        &mut editor,
        Some(3),
        DeleteCodePoints {
            before: 1,
            after: 0,
        },
    );
    assert_eq!(editor.edit.text(), "Hi ");
    assert_eq!(char_range(&editor, editor.edit.selection()), 3..3);
    apply(&mut editor, Some(3), Select { start: 0, end: 0 });
    apply(
        &mut editor,
        Some(3),
        Commit {
            text: "😀",
            cursor: 0,
        },
    );
    assert_eq!(editor.edit.text(), "😀Hi ");
    assert_eq!(editor.edit.selection(), 0..0);
    apply(
        &mut editor,
        Some(3),
        DeleteSurrounding {
            before: 0,
            after: 1,
            keeping_composition: true,
        },
    );
    assert_eq!(editor.edit.text(), "Hi ");
    assert_eq!(editor.edit.selection(), 0..0);
}
#[test]
fn surrounding_deletion_keeps_composing_text() {
    let mut editor = FieldEditor::new("hello ", false, 0, 8);
    apply(
        &mut editor,
        Some(8),
        Compose {
            text: "wor",
            cursor: 1,
        },
    );
    apply(
        &mut editor,
        Some(8),
        DeleteSurrounding {
            before: 1,
            after: 0,
            keeping_composition: true,
        },
    );
    assert_eq!(editor.edit.text(), "hellowor");
    assert_eq!(marked_text(&editor), Some("wor"));
    apply(
        &mut editor,
        Some(8),
        DeleteCodePoints {
            before: 1,
            after: 0,
        },
    );
    assert_eq!(editor.edit.text(), "hellwor");
    assert_eq!(marked_text(&editor), Some("wor"));
    apply(&mut editor, Some(8), Select { start: 5, end: 5 });
    apply(
        &mut editor,
        Some(8),
        DeleteSurrounding {
            before: 1,
            after: 0,
            keeping_composition: true,
        },
    );
    assert_eq!(editor.edit.text(), "helwor");
    assert_eq!(marked_text(&editor), Some("wor"));
}
#[test]
fn replacement_limit_and_multiline() {
    let mut single = FieldEditor::new("hello world", false, 12, 4);
    apply(
        &mut single,
        Some(4),
        Replace {
            start: 6,
            end: 11,
            text: "loom\nandroid",
            cursor: 1,
        },
    );
    assert_eq!(single.edit.text(), "hello looman");
    assert_eq!(single.edit.text().chars().count(), 12);
    assert_eq!(single.edit.selection(), 12..12);
    let mut multi = FieldEditor::new("line1", true, 0, 5);
    apply(
        &mut multi,
        Some(5),
        Commit {
            text: "\r\nline2",
            cursor: 1,
        },
    );
    assert_eq!(multi.edit.text(), "line1\nline2");
    assert_eq!(multi.edit.selection(), 11..11);
}
#[test]
fn filtered_ime_input_preserves_selection_until_explicit_deletion() {
    let mut editor = FieldEditor::new("hello world", false, 0, 1);
    apply(&mut editor, Some(1), Select { start: 11, end: 6 });
    let before = editor.clone();
    assert_eq!(
        apply(
            &mut editor,
            Some(1),
            Commit {
                text: "\r\n",
                cursor: 0
            }
        ),
        EditResult::default()
    );
    assert_eq!(
        apply(
            &mut editor,
            Some(1),
            Replace {
                start: 6,
                end: 11,
                text: "\r\n",
                cursor: 0
            }
        ),
        EditResult::default()
    );
    assert_eq!(editor, before);
    apply(
        &mut editor,
        Some(1),
        Replace {
            start: 6,
            end: 11,
            text: "",
            cursor: 1,
        },
    );
    assert_eq!(editor.edit.text(), "hello ");
    assert_eq!(editor.edit.caret(), 6);
    assert_eq!(editor.edit.undo_depth(), 1);
    apply(&mut editor, None, Undo);
    assert_eq!(editor.edit.text(), before.edit.text());
    assert_eq!(editor.edit.anchor(), 11);
    assert_eq!(editor.edit.caret(), 6);
}
#[test]
fn filtered_ime_input_keeps_preedit_until_explicit_empty_commit() {
    let mut editor = FieldEditor::new("abc", false, 0, 1);
    apply(&mut editor, Some(1), ComposeRegion { start: 1, end: 2 });
    let before = editor.clone();
    assert_eq!(
        apply(
            &mut editor,
            Some(1),
            Compose {
                text: "\r\n",
                cursor: 0
            }
        ),
        EditResult::default()
    );
    assert_eq!(
        apply(
            &mut editor,
            Some(1),
            Commit {
                text: "\r\n",
                cursor: 0
            }
        ),
        EditResult::default()
    );
    assert_eq!(
        apply(
            &mut editor,
            Some(1),
            Replace {
                start: 1,
                end: 2,
                text: "\r\n",
                cursor: 0
            }
        ),
        EditResult::default()
    );
    assert_eq!(editor, before);
    assert!(
        apply(
            &mut editor,
            Some(1),
            Commit {
                text: "",
                cursor: 1
            }
        )
        .committed
    );
    assert_eq!(editor.edit.text(), "ac");
    assert!((editor.edit.marked().map(|r| char_range(&editor, r))).is_none());
    apply(&mut editor, None, Undo);
    assert_eq!(editor.edit.text(), before.edit.text());
}
#[test]
fn surrounding_text_queries_do_not_split_surrogates() {
    let mut editor = FieldEditor::new("a😀b😀c", false, 0, 6);
    apply(&mut editor, Some(6), Select { start: 3, end: 4 });
    assert_eq!(editor.edit.selected(), "b");
    assert_eq!(query(&editor, 1, true), "");
    assert_eq!(query(&editor, 2, true), "😀");
    assert_eq!(query(&editor, 3, true), "a😀");
    assert_eq!(query(&editor, 1, false), "");
    assert_eq!(query(&editor, 2, false), "😀");
    assert_eq!(query(&editor, 3, false), "😀c");
    let surrounding = editor.surrounding(&FixtureCharacters, 2, 2).unwrap();
    assert_eq!(surrounding.text, "😀b😀");
    assert_eq!(surrounding.offset, 1);
    assert_eq!(surrounding.selection.start, 2);
    assert_eq!(surrounding.selection.end, 3);
}
#[test]
fn stale_callbacks_rejected_across_fifty_focus_swaps() {
    let mut first = FieldEditor::new("", false, 0, 1);
    let mut second = FieldEditor::new("", false, 0, 0);
    let mut next_session: u64 = 1;
    for step in 0..50 {
        let stale_session = next_session;
        next_session += 1;
        if step % 2 == 0 {
            apply(
                &mut first,
                Some(stale_session),
                Compose {
                    text: &format!("draft{step}"),
                    cursor: 1,
                },
            );
            apply(&mut first, None, EndSession);
            second
                .begin_session(&FixtureCharacters, next_session)
                .unwrap();
            let stale_commit = apply(
                &mut second,
                Some(stale_session),
                Commit {
                    text: "leaked",
                    cursor: 1,
                },
            );
            assert!(stale_commit.rejected);
            let stale_compose = apply(
                &mut second,
                Some(stale_session),
                Compose {
                    text: "leaked",
                    cursor: 1,
                },
            );
            assert!(stale_compose.rejected);
            let stale_delete = apply(
                &mut second,
                Some(stale_session),
                DeleteSurrounding {
                    before: 1,
                    after: 0,
                    keeping_composition: true,
                },
            );
            assert!(stale_delete.rejected);
            let stale_select = apply(
                &mut second,
                Some(stale_session),
                Select { start: 0, end: 1 },
            );
            assert!(stale_select.rejected);
            assert_eq!(second.edit.text(), "");
            assert_eq!(second.edit.selection(), 0..0);
        } else {
            apply(&mut second, None, EndSession);
            first
                .begin_session(&FixtureCharacters, next_session)
                .unwrap();
            let stale_commit = apply(
                &mut first,
                Some(stale_session),
                Commit {
                    text: "leaked",
                    cursor: 1,
                },
            );
            assert!(stale_commit.rejected);
            assert!((first.edit.marked().map(|r| char_range(&first, r))).is_none());
            assert!(
                (0..=count(&FixtureCharacters, first.edit.text()).unwrap()).contains(
                    &first
                        .edit
                        .character_for_utf16(&FixtureCharacters, first.edit.caret(), false)
                        .unwrap()
                )
            );
        }
    }
    assert_eq!(second.edit.text(), "");
    assert_eq!(second.commit_count, 0);
}
#[test]
fn ime_trace_composing_region_replacement_and_undo() {
    let mut editor = FieldEditor::new("helLo wrld", true, 0, 10);
    apply(&mut editor, Some(10), ComposeRegion { start: 6, end: 10 });
    assert_eq!(marked_text(&editor), Some("wrld"));
    assert_eq!(editor.commit_count, 0);
    let composed = apply(
        &mut editor,
        Some(10),
        Compose {
            text: "worl",
            cursor: 1,
        },
    );
    assert!(!(composed.committed));
    assert_eq!(editor.edit.text(), "helLo worl");
    assert_eq!(editor.edit.marked(), Some(6..10));
    assert_eq!(editor.commit_count, 0);
    let committed = apply(
        &mut editor,
        Some(10),
        Commit {
            text: "world!",
            cursor: 1,
        },
    );
    assert!(committed.committed);
    assert_eq!(editor.edit.text(), "helLo world!");
    assert!((editor.edit.marked().map(|r| char_range(&editor, r))).is_none());
    assert_eq!(editor.edit.selection(), 12..12);
    assert_eq!(editor.commit_count, 1);
    apply(&mut editor, Some(10), Select { start: 3, end: 4 });
    assert_eq!(editor.edit.selected(), "L");
    apply(
        &mut editor,
        Some(10),
        Commit {
            text: "l",
            cursor: 1,
        },
    );
    assert_eq!(editor.edit.text(), "hello world!");
    assert_eq!(editor.edit.selection(), 4..4);
    assert_eq!(editor.commit_count, 2);
    apply(&mut editor, None, Undo);
    assert_eq!(editor.edit.text(), "helLo world!");
}
#[test]
fn ime_trace_multiline_cjk_and_emoji_flags() {
    let mut editor = FieldEditor::new("", true, 0, 11);
    apply(
        &mut editor,
        Some(11),
        Compose {
            text: "zhong",
            cursor: 1,
        },
    );
    apply(
        &mut editor,
        Some(11),
        Compose {
            text: "zhongguo",
            cursor: 1,
        },
    );
    assert_eq!(editor.commit_count, 0);
    apply(
        &mut editor,
        Some(11),
        Commit {
            text: "中国",
            cursor: 1,
        },
    );
    assert_eq!(editor.commit_count, 1);
    apply(
        &mut editor,
        Some(11),
        Commit {
            text: "\n🇺🇳👍🏽",
            cursor: 1,
        },
    );
    assert_eq!(editor.edit.text(), "中国\n🇺🇳👍🏽");
    assert_eq!(count(&FixtureCharacters, editor.edit.text()).unwrap(), 5);
    assert_eq!(editor.edit.length(), 2 + 1 + 4 + 4);
    apply(
        &mut editor,
        Some(11),
        DeleteSurrounding {
            before: 1,
            after: 0,
            keeping_composition: true,
        },
    );
    assert_eq!(editor.edit.text(), "中国\n🇺🇳");
    assert_eq!(editor.edit.selection(), 7..7);
    apply(
        &mut editor,
        Some(11),
        DeleteSurrounding {
            before: 1,
            after: 0,
            keeping_composition: true,
        },
    );
    assert_eq!(editor.edit.text(), "中国\n");
    assert_eq!(editor.edit.selection(), 3..3);
}
