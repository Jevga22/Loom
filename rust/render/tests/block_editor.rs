use loom_editor_blocks::{
    Block, BlockId, BlockPlacement, ClipMedia, Command, Document, Editor, Kind, Numbers, Paragraph,
    Run,
};
use loom_render::text::editor::{Font, Layout, Settings, Style};
use loom_runtime::controls::{Point, pointer::PressTravel};
use std::sync::Arc;

fn paragraph(id: &str, text: &str) -> Block {
    Block {
        id: BlockId(id.into()),
        kind: Kind::Paragraph(Paragraph {
            runs: vec![Run {
                text: text.into(),
                number: 0,
            }],
            ..Paragraph::default()
        }),
    }
}

fn layout(block: &Block) -> Layout {
    let Kind::Paragraph(paragraph) = &block.kind else {
        panic!("a paragraph")
    };
    let font = Arc::new(Font {
        size: 16.,
        ascender: 16.,
        descender: -4.,
        ..Font::default()
    });
    let mut layout = Layout::new(Settings {
        width: 368.,
        plain: font.clone(),
        ..Settings::default()
    });
    let units: Vec<_> = paragraph.runs[0].text.encode_utf16().collect();
    let style = Arc::new(Style {
        font,
        ..Style::default()
    });
    layout.replace(0..0, &units, [(units.len(), style)]);
    layout
}

fn stack(document: &Document, layouts: &mut [Layout]) -> Vec<BlockPlacement> {
    let mut spacing = [[0.; 7]; 7];
    spacing[1][0] = 8.;
    spacing[1][1] = 4.;
    let heights = layouts.iter_mut().map(|layout| {
        let used = layout.used().unwrap();
        used.y + used.height
    });
    BlockPlacement::stack(
        &document.blocks,
        0,
        Point { x: 16., y: 0. },
        368.,
        &spacing,
        heights,
    )
    .unwrap()
    .collect()
}

#[test]
fn typing_in_an_open_draft_moves_the_caret_and_the_block_below_until_undo() {
    let document = Document {
        blocks: vec![paragraph("a", "First"), paragraph("b", "Second")],
        ..Document::default()
    };
    let mut editor = Editor::new(Numbers::default(), document);
    let mut layouts: Vec<_> = editor.answer().changed.iter().map(layout).collect();
    let before = stack(editor.document(), &mut layouts);
    assert_eq!((before[0].start, before[1].start), (1, 8));
    let end = before[0].start + 5;
    editor.execute(Command::Select {
        anchor: end,
        head: end,
    });
    let caret = before[0].caret(layouts[0].stem(5));
    assert_eq!((caret.y, caret.width), (8., 2.));
    assert_eq!(before[1].frame.y, caret.y + caret.height + 4.);

    let added = " and many more words that need another line of this narrow canvas, and then one more of them";
    editor.execute(Command::InsertText(added.into()));
    let answer = editor.answer();
    assert_eq!(answer.changed.len(), 1);
    layouts[0] = layout(&answer.changed[0]);
    let after = stack(editor.document(), &mut layouts);
    let moved = after[0].caret(layouts[0].stem(answer.head - after[0].start));
    assert!(moved.y > caret.y);
    assert!(after[1].frame.y > before[1].frame.y);
    assert!(moved.y + moved.height < after[1].frame.y + 1.);
    assert_eq!(after[1].start, answer.head + 2);

    editor.execute(Command::Undo);
    let answer = editor.answer();
    assert_eq!(answer.changed.len(), 1);
    layouts[0] = layout(&answer.changed[0]);
    assert_eq!(stack(editor.document(), &mut layouts), before);
}

#[test]
fn a_press_and_drag_in_canvas_coordinates_selects_the_text_between_carets() {
    let document = Document {
        blocks: vec![paragraph("p", "Hello world")],
        ..Document::default()
    };
    let mut editor = Editor::new(Numbers::default(), document);
    let mut layouts: Vec<_> = editor.answer().changed.iter().map(layout).collect();
    let placed = stack(editor.document(), &mut layouts);
    let [down, drag] = [2, 7].map(|offset| {
        let caret = placed[0].caret(layouts[0].stem(offset));
        Point {
            x: caret.x + caret.width / 2.,
            y: caret.y + caret.height / 2.,
        }
    });
    let (index, local) = BlockPlacement::hit(&placed, down, None).unwrap();
    let hit = layouts[index].pick(local);
    assert_eq!((hit.index, hit.nearest), (2, 2));
    let anchor = placed[index].start + hit.nearest;
    editor.execute(Command::Select {
        anchor,
        head: anchor,
    });
    assert_eq!(editor.selection(), (3, 3));

    let mut press = PressTravel::new(down);
    let near = Point {
        x: down.x + 3.,
        ..down
    };
    assert_eq!(BlockPlacement::hit(&placed, near, Some(&mut press)), None);
    let (index, local) = BlockPlacement::hit(&placed, drag, Some(&mut press)).unwrap();
    let hit = layouts[index].pick(local);
    assert_eq!((hit.index, hit.nearest), (7, 7));
    let head = placed[index].start + hit.nearest;
    editor.execute(Command::Select { anchor, head });
    assert_eq!(editor.copy(ClipMedia::Withheld).unwrap().text, "llo w");
    assert!(BlockPlacement::hit(&placed, near, Some(&mut press)).is_some());
}

#[test]
fn a_drag_across_paragraph_insets_keeps_its_column_and_utf16_positions() {
    let document = Document {
        blocks: vec![paragraph("a", "ABC😀"), paragraph("b", "DEF")],
        ..Document::default()
    };
    let mut editor = Editor::new(Numbers::default(), document);
    let mut layouts: Vec<_> = editor.answer().changed.iter().map(layout).collect();
    let placed = stack(editor.document(), &mut layouts);
    let x = placed[0].caret(layouts[0].stem(1)).x + 1.;
    let edge = placed[1].frame.y;
    let down = Point { x, y: edge - 4. };
    let (first, at) = BlockPlacement::hit(&placed, down, None).unwrap();
    let hit = layouts[first].pick(at);
    assert_eq!((hit.index, hit.nearest), (1, 1));
    let anchor = placed[first].start + hit.nearest;
    let mut press = PressTravel::new(down);
    let (last, at) = BlockPlacement::hit(&placed, Point { x, y: edge }, Some(&mut press)).unwrap();
    let hit = layouts[last].pick(at);
    assert_eq!((hit.index, hit.nearest), (1, 1));
    let head = placed[last].start + hit.nearest;
    editor.execute(Command::Select { anchor, head });
    assert_eq!(editor.selection(), (2, 9));
    assert_eq!(editor.copy(ClipMedia::Withheld).unwrap().text, "BC😀\nD");
}

#[test]
fn dragging_at_the_right_edge_reaches_the_clicked_line_in_each_block() {
    let document = Document {
        blocks: vec![paragraph("a", "abc\ndef"), paragraph("b", "abc אבג")],
        ..Document::default()
    };
    let mut layouts: Vec<_> = document.blocks.iter().map(layout).collect();
    let placed = stack(&document, &mut layouts);
    let right = Point { x: 360., y: 10. };
    let down = Point { x: 376., y: 18. };
    let (first, at) = BlockPlacement::hit(&placed, down, None).unwrap();
    assert_eq!((first, at), (0, right));
    let letter = layouts[first].pick(at).letter;
    assert_eq!(letter, 3);
    let before = placed[first].caret(layouts[first].stem(letter));
    let after = placed[first].caret(layouts[first].stem(4));
    assert!(before.y <= down.y && down.y < after.y);

    let mut press = PressTravel::new(down);
    let drag = Point {
        x: down.x,
        y: placed[1].content_y + 10.,
    };
    let (last, at) = BlockPlacement::hit(&placed, drag, Some(&mut press)).unwrap();
    assert_eq!((last, at), (1, right));
    let letter = layouts[last].pick(at).letter;
    assert_eq!(letter, 4);
    let start = placed[last].caret(layouts[last].stem(letter));
    let end = placed[last].caret(layouts[last].stem(7));
    assert!(end.x < start.x && start.x < drag.x);
}
