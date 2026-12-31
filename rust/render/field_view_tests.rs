use super::super::desktop_field::{drawn, laid_room, laid_spot, words};
use super::field_arrow_tests::{BACKSPACE, END, HOME, Seat, exclusive, units};

use super::*;
use loom_render::{
    page_text::{field_display::FieldGeometry, keyboard, typing::Typed},
    runtime::{PageEvent, PageInput, Point, SlotId, StateInput, TimedInput, WheelPhase},
};

fn note(text: &str, options: &str, kind: &str) -> Seat {
    let source = format!(
        "state note = \"\"\nVStack {{ {kind}(\"Note\", text: $note){options}.id(\"note\").fillWidth() }}"
    );
    Seat::from_source(&source, [300., 400.], text, false)
}

fn within(area: loom_render::Frame, inner: loom_render::Frame, slack: f64) -> bool {
    inner.x >= area.x - slack
        && inner.x + inner.width <= area.x + area.width + slack
        && inner.y >= area.y - slack
        && inner.y + inner.height <= area.y + area.height + slack
}

impl Seat {
    /// The caret and the text area, from the left and top edges of the field.
    fn caret_in_area(&self) -> (loom_render::Frame, loom_render::Frame) {
        let (frame, edit) = (self.frame_of_field(), self.edit());
        let (caret, area) = drawn(self.page.snapshot().unwrap().layout, edit, |field| {
            (field.caret(edit.caret(), None), field.placement.area)
        })
        .unwrap();
        let local = |rect: loom_render::Frame| loom_render::Frame {
            x: rect.x - frame.x,
            y: rect.y - frame.y,
            ..rect
        };
        (local(caret), local(area))
    }

    /// Where the first line starts, and the left edge of the text area.
    fn lead(&self) -> (f64, f64) {
        drawn(self.page.snapshot().unwrap().layout, self.edit(), |field| {
            (
                field.placement.left + field.placement.hang + field.lines[0].lead,
                field.placement.area.x,
            )
        })
        .unwrap()
    }
}

#[test]
fn a_letter_has_one_place_for_the_caret_and_the_screen_reader() {
    let _guard = exclusive();
    for text in ["ab שלום 12", "שלום ab 12", "plain text"] {
        let seat = Seat::open("TextField", "", 300., text, false);
        let layout = seat.page.snapshot().unwrap().layout;
        let speech = drawn(layout, seat.edit(), |field| field.speech(true, words)).unwrap().unwrap();
        let rows = seat.rows();
        let mut at = 0;
        for (run, line) in speech.runs.runs().zip(&speech.lines) {
            let line = line.as_ref().unwrap();
            for letter in &line.characters {
                let frame = rows.frame(at..at + 1, false);
                let x = if run.is_backwards {
                    line.frame.x + line.frame.width - letter.x - letter.width
                } else {
                    line.frame.x + letter.x
                };
                assert!((frame.x - x).abs() < 0.6, "{text} {at}: {frame:?} {x}");
                assert!((frame.width - letter.width).abs() < 0.6, "{text} {at}: {frame:?} {letter:?}");
                at += 1;
            }
        }
        assert_eq!(at, units(text));
    }
}

#[test]
fn a_growing_field_is_as_tall_as_the_lines_it_draws() {
    let _guard = exclusive();
    let mut wrong = Vec::new();
    for padding in ["", ".padding(leading: 30)", ".padding(h: 16)"] {
        for width in (120..=200).step_by(2) {
            let seat = Seat::open(
                "TextField",
                &format!(".lineLimit(4){padding}"),
                f64::from(width),
                "hello wonderful world of things",
                false,
            );
            let rows = seat.rows();
            let (overflow, height) = (
                drawn(seat.page.snapshot().unwrap().layout, seat.edit(), |field| {
                    field.placement.overflow
                })
                .unwrap(),
                seat.frame_of_field().height,
            );
            // The line pitch, which the next line starts at; a single line is under the least height anyway.
            let pitch = rows
                .rows
                .get(1)
                .map_or(rows.rows[0].height, |row| row.y - rows.rows[0].y);
            let lines = rows.rows.len() as f64 * pitch;
            if overflow != 0. || height != (lines + 12.).max(28.) {
                wrong.push(format!(
                    "{width} {padding}: overflow {overflow}, height {height}, {} lines of {}",
                    rows.rows.len(),
                    rows.rows[0].height
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_caret_stays_in_view_after_trailing_spaces() {
    let _guard = exclusive();
    for (kind, text, right_to_left) in [
        (
            "TextField",
            "a line that is longer than its field     ",
            false,
        ),
        ("TextField", "one     ", true),
        ("SearchField", "one     ", true),
    ] {
        let mut seat = Seat::open(kind, "", 160., "", right_to_left);
        seat.type_text(text);
        seat.frame();
        assert_eq!(seat.at(), text.len());
        let (caret, area) = seat.caret_in_area();
        assert!(caret.x > seat.x(seat.at() - 1), "{kind} {text:?}");
        assert!(
            caret.x + caret.width <= area.x + area.width,
            "{kind} {caret:?} {area:?}"
        );
    }
}

#[test]
fn selected_spaces_at_the_end_of_a_line_are_highlighted() {
    let _guard = exclusive();
    let mut wrong = Vec::new();
    for (text, options) in [
        ("hi     ", ""),
        ("     ", ""),
        ("hi     ", ".lineLimit(3)"),
        ("שלום     ", ""),
        ("שלום hi     ", ""),
        ("hi שלום     ", ""),
    ] {
        let seat = note(text, options, "TextField");
        let end = units(text);
        for range in (end - 5..end)
            .map(|space| space..space + 1)
            .chain([end - 5..end])
        {
            let mut edges = [seat.x(range.start), seat.x(range.end)];
            edges.sort_by(f64::total_cmp);
            let rects = seat.rects(range.clone());
            let held = rects.len() == 1
                && rects[0].width > range.len() as f64 * 2.
                && (rects[0].x - edges[0]).abs() <= 0.01
                && (rects[0].x + rects[0].width - edges[1]).abs() <= 0.01;
            if !held {
                wrong.push(format!(
                    "{text:?} {options} {range:?}: {rects:?}, carets at {edges:?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_selected_line_break_is_highlighted() {
    let _guard = exclusive();
    for (right_to_left, range, count) in [
        (false, 3..4, 1),
        (false, 2..3, 1),
        (false, 0..7, 3),
        (true, 3..4, 1),
    ] {
        let seat = Seat::open(
            "TextField",
            ".lineLimit(5)",
            300.,
            "hi\n\nyou",
            right_to_left,
        );
        let rects = seat.rects(range.clone());
        assert_eq!(rects.len(), count, "{range:?} {rects:?}");
        let (_, area) = seat.caret_in_area();
        assert!(
            rects
                .iter()
                .all(|rect| rect.width >= 4. && within(area, *rect, 0.5)),
            "{rects:?} {area:?}"
        );
    }
}

#[test]
fn the_caret_stays_in_view_after_spaces_behind_right_to_left_text() {
    let _guard = exclusive();
    let long = "שלום ".repeat(12) + "עולם";
    for (kind, right_to_left) in [
        ("TextField", false),
        ("TextField", true),
        ("SearchField", false),
        ("SearchField", true),
    ] {
        for word in ["שלום", "مرحبا", long.as_str()] {
            let mut seat = Seat::open(kind, "", 160., "", right_to_left);
            seat.type_text(word);
            let name = format!("{kind} {right_to_left} {word}");
            let check = |seat: &Seat, step: &str| {
                let (caret, area) = seat.caret_in_area();
                assert!(
                    caret.x >= area.x - 0.01 && caret.x + caret.width <= area.x + area.width + 0.01,
                    "{name} {step}: {caret:?} {area:?}"
                );
            };
            check(&seat, "word");
            for count in 1..=4 {
                seat.type_text(" ");
                check(&seat, &format!("{count} spaces"));
                assert!(seat.x(seat.at()) < seat.x(seat.at() - 1), "{name}");
            }
            seat.press(HOME);
            check(&seat, "home");
            seat.press(END);
            check(&seat, "end");
            for _ in 0..4 {
                seat.press(BACKSPACE);
            }
            assert_eq!(seat.edit().text(), word);
            check(&seat, "backspace");
        }
    }
}

#[test]
fn the_caret_of_a_growing_field_stays_in_view_after_spaces_at_the_end_of_a_line() {
    let _guard = exclusive();
    for right_to_left in [false, true] {
        for word in ["one", "שלום"] {
            let mut seat = Seat::open("TextField", ".lineLimit(3)", 90., "", right_to_left);
            seat.type_text(word);
            for count in 1..=30 {
                seat.type_text(" ");
                let (caret, area) = seat.caret_in_area();
                assert!(
                    caret.x >= area.x - 0.01 && caret.x + caret.width <= area.x + area.width + 0.01,
                    "{right_to_left} {word} {count}: {caret:?} {area:?}"
                );
            }
        }
    }
}

#[test]
fn only_spaces_behind_right_to_left_text_move_a_field() {
    let _guard = exclusive();
    let mut wrong = Vec::new();
    for (kind, hint, text, options, moves) in [
        ("TextField", "Note", "שלום ", "", true),
        ("SearchField", "Note", "שלום ", "", true),
        ("TextField", "Note", "", ".prefix(\"שלום \")", true),
        ("TextField", "Note", "שלום", "", false),
        ("TextField", "Note", "hi ", "", false),
        ("TextField", "Note", "hi שלום ", "", false),
        ("TextField", "שלום ", "", "", false),
        ("SearchField", "שלום ", "", "", false),
        (
            "TextField",
            "שלום עולם שלום עולם שלום עולם",
            "",
            ".placeholderLines(3)",
            false,
        ),
    ] {
        let source = format!(
            "state note = \"\"\nVStack {{ {kind}(\"{hint}\", text: $note){options}.id(\"note\").frame(width: 160) }}"
        );
        let seat = Seat::from_source(&source, [200., 80.], text, false);
        let (lead, left) = seat.lead();
        let (caret, area) = seat.caret_in_area();
        // A placeholder is centred by its own rule in a search field, so there the field's own shift tells.
        let moved = if kind == "SearchField" && text.is_empty() && !options.contains("prefix") {
            laid_room(seat.page.snapshot().unwrap().layout).is_some_and(|room| room.view[0] != 0.)
        } else {
            lead > left + 1.
        };
        if moved != moves || caret.x < area.x - 0.01 {
            wrong.push(format!(
                "{kind} {hint} {text:?} {options}: lead {lead}, area {left}, caret {} of {}",
                caret.x, area.x
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_caret_stays_in_view_when_the_field_changes_its_size() {
    let _guard = exclusive();
    for lines in [1, 3] {
        let source = format!(
            "state note = \"\"\nHStack(alignment: .top) {{\n    TextField(\"Note\", text: $note).lineLimit({lines}).id(\"note\").frame(height: 40).fillWidth()\n    if count(note) > 40 {{ Rect().frame(width: 60, height: 40) }}\n}}"
        );
        let mut seat = Seat::from_source(
            &source,
            [200., 40.],
            "a line that is longer than its field",
            false,
        );
        let check = |seat: &mut Seat, step: &str, width: f64| {
            seat.surface.viewport.width = width;
            seat.frame();
            let (caret, area) = seat.caret_in_area();
            let wider = loom_render::Frame {
                x: area.x - 1.,
                width: area.width + 2.,
                ..area
            };
            // The caret is as tall as the ascent and descent, which pass the line pitch by a fraction.
            assert!(
                within(wider, caret, 0.5),
                "{lines} {step}: {caret:?} in {area:?}"
            );
        };
        check(&mut seat, "focus", 200.);
        seat.type_text("12345");
        check(&mut seat, "a button beside the field", 200.);
        check(&mut seat, "a narrow window", 150.);
        seat.press(HOME);
        check(&mut seat, "the first letter", 100.);
        seat.press(END);
        check(&mut seat, "a wide window", 600.);
        assert_eq!(
            laid_room(seat.page.snapshot().unwrap().layout).map(|room| room.view),
            Some([0., 0.]),
            "{lines}"
        );
    }
}

#[test]
fn the_caret_stays_in_view_when_the_field_changes_its_look() {
    let _guard = exclusive();
    for (options, right_to_left) in [
        (".secure(!changed)", false),
        (".padding(leading: changed ? 60 : 8)", false),
        (".padding(leading: changed ? 60 : 8)", true),
        (".font(changed ? 24 : 13)", false),
    ] {
        let source = format!(
            "state note = \"\"\nstate changed = false\nVStack {{ TextField(\"Note\", text: $note){options}.id(\"note\").frame(width: 120, height: 40) }}"
        );
        let mut seat = Seat::from_source(
            &source,
            [120., 40.],
            "correct horse battery staple",
            right_to_left,
        );
        seat.press(END);
        seat.frame();
        let sizes = |seat: &Seat| {
            let rows = seat.rows();
            (
                seat.caret_in_area().1,
                rows.rows[0].height,
                seat.x(seat.at()),
            )
        };
        let before = sizes(&seat);
        seat.surface.now += 0.1;
        seat.page
            .step(
                &[PageEvent::Set(SlotId(1), StateInput::Bool(true))],
                &[],
                seat.surface,
                &mut seat.measure,
            )
            .unwrap();
        seat.frame();
        assert_ne!(sizes(&seat), before, "{options}");
        let (caret, area) = seat.caret_in_area();
        let middle = Point {
            x: caret.x + caret.width / 2.,
            y: caret.y + caret.height / 2.,
        };
        assert!(
            middle.x >= area.x - 1.
                && middle.x <= area.x + area.width + 1.
                && middle.y >= area.y
                && middle.y <= area.y + area.height,
            "{options}: {caret:?} in {area:?}"
        );
    }
}

#[test]
fn a_wheel_is_for_the_focused_field_only_where_its_text_is_longer() {
    let _guard = exclusive();
    let text = |lines: usize| vec!["line"; lines].join("\n");
    for (kind, options, lines, turns) in [
        ("TextField", ".lineLimit(3).frame(height: 60)", 12, true),
        ("TextField", ".lineLimit(3).frame(height: 60)", 1, false),
        ("TextField", ".frame(height: 20)", 1, false),
        ("SearchField", "", 1, false),
    ] {
        let mut seat = note(&text(lines), options, kind);
        seat.press(END);
        seat.frame();
        let frame = seat.frame_of_field();
        let room = laid_room(seat.page.snapshot().unwrap().layout);
        let inside = Point {
            x: frame.x + frame.width / 2.,
            y: frame.y + frame.height / 2.,
        };
        let below = Point {
            y: frame.y + frame.height + 20.,
            ..inside
        };
        let mut over = |room, point| seat.page.wheel_is_over_field(room, point).unwrap();
        assert_eq!(over(room, inside), turns, "{kind}{options}, {lines} lines");
        assert!(!over(room, below) && !over(None, inside), "{kind}{options}");
    }
}

#[test]
fn a_scrolled_field_stays_where_it_is() {
    let _guard = exclusive();
    let text = (1..=12)
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let mut seat = note(&text, ".lineLimit(3).frame(height: 60)", "TextField");
    seat.send(super::field_arrow_tests::key(END, keyboard::COMMAND));
    seat.frame();
    let scroll = |seat: &Seat| {
        laid_room(seat.page.snapshot().unwrap().layout)
            .unwrap()
            .view[1]
    };
    let bottom = scroll(&seat);
    let (caret, _) = seat.caret_in_area();
    let frame = seat.frame_of_field();
    let point = Point {
        x: frame.x + caret.x,
        y: frame.y + caret.y + caret.height / 2.,
    };
    // What the bridge does with a wheel over the focused field.
    seat.surface.now += 0.1;
    let room = laid_room(seat.page.snapshot().unwrap().layout);
    assert!(seat.page.offer_field_wheel(room));
    let before = seat.page.snapshot().unwrap().revision;
    let event = PageInput::Wheel {
        point,
        dx: 0.,
        dy: 40.,
        phase: WheelPhase::None,
        momentum: WheelPhase::None,
        precise: true,
        modifiers: 0,
        inverted: false,
    };
    let inputs = [TimedInput {
        time: seat.surface.now,
        event,
    }];
    seat.page
        .step_inputs(
            &[],
            &inputs,
            seat.surface,
            &mut seat.measure,
            |_, _, _| unreachable!(),
        )
        .unwrap();
    assert!(
        seat.page
            .take_field_wheel(room, seat.surface, &mut seat.measure)
            .unwrap()
    );
    assert_ne!(seat.page.snapshot().unwrap().revision, before);
    seat.frame();
    assert_eq!(scroll(&seat), bottom - 40.);
    seat.frame();
    assert_eq!(scroll(&seat), bottom - 40.);
}

impl Seat {
    /// The pointer goes down, as the bridge hands a press to the focused field.
    fn down(&mut self, point: Point) {
        let room = laid_room(self.page.snapshot().unwrap().layout);
        let focused = self.page.focused_identity();
        let hit = self.spot(point);
        self.page.press_field(room, focused, true, self.surface.now);
        self.send(Typed::hit(hit, 1, false));
    }

    fn spot(&self, point: Point) -> loom_render::page_text::typing::Caret {
        laid_spot(self.page.snapshot().unwrap().layout, point, false).unwrap()
    }

    fn drag(&mut self, point: Point) {
        if let Some(hit) = self
            .page
            .drag_field(point, self.surface.now, laid_room, laid_spot)
        {
            self.send(Typed::hit(hit, 1, true));
        }
    }

    /// Time passes with the pointer held, which scrolls a field it rests outside.
    fn wait(&mut self, seconds: f64) {
        self.surface.now += seconds;
        let scroll = self
            .page
            .typing()
            .and_then(|typing| typing.drag.take_scroll(self.surface.now));
        match scroll {
            Some(point) => self.drag(point),
            None => self.frame(),
        }
    }

    fn up(&mut self) {
        self.page.typing().unwrap().drag.release();
        self.frame();
    }

    fn view(&self) -> [f64; 2] {
        laid_room(self.page.snapshot().unwrap().layout)
            .unwrap()
            .view
    }

    /// The middle of the caret before this unit, on the page.
    fn point(&self, index: usize) -> Point {
        let mut edit = loom_render::page_text::field::TextEdit::new(
            self.edit().text(),
            0,
            self.edit().multiline,
        );
        edit.select(index, index);
        let caret = drawn(self.page.snapshot().unwrap().layout, &edit, |field| {
            field.caret(index, None)
        })
        .unwrap();
        Point {
            x: caret.x,
            y: caret.y + caret.height / 2.,
        }
    }
}

#[test]
fn dragging_past_the_edge_reaches_the_end_of_a_line_of_two_directions() {
    let _guard = exclusive();
    // Swift presses at 286; here that is past the middle of the first letter, so the press is nearer to the edge.
    for (text, from, to) in [("שלום abc", 288., -12.), ("abc שלום", 11., 312.)] {
        for options in ["", ".lineLimit(4)"] {
            let mut seat = note(text, options, "TextField");
            let y = seat.point(0).y;
            seat.down(Point { x: from, y });
            assert_eq!(seat.at(), 0, "{text} {options}");
            seat.drag(Point { x: to, y });
            assert_eq!(seat.selection(), 0..units(text), "{text} {options}");
            seat.up();
        }
    }
}

#[test]
fn dragging_into_trailing_spaces_in_a_right_to_left_field_selects_the_caret_range() {
    let _guard = exclusive();
    let mut seat = note("שלום   ", ".lineLimit(4)", "TextField");
    let [from, to] = [3, 5].map(|index| seat.point(index));
    assert_eq!(seat.spot(to).index, 5);
    seat.down(from);
    seat.drag(to);
    assert_eq!(seat.selection(), 3..5);
    seat.up();
}

#[test]
fn a_right_to_left_field_scrolls_toward_the_pointer_and_stops_at_its_start() {
    let _guard = exclusive();
    for text in [
        "שלום עולם ".repeat(30),
        "שלום abc עולם 123 def ".repeat(14),
        "שלום abc ".repeat(34) + "def",
    ] {
        let mut seat = note(&text, "", "TextField");
        let path = |seat: &mut Seat, code: u16, x: f64| {
            seat.send(super::field_arrow_tests::key(code, keyboard::COMMAND));
            let caret = seat.point(seat.at());
            seat.down(Point {
                x: caret.x.max(14.).min(286.),
                y: caret.y,
            });
            seat.drag(Point { x, y: caret.y });
            let mut path = vec![seat.view()[0]];
            for _ in 0..200 {
                seat.wait(0.06);
                path.push(seat.view()[0]);
            }
            seat.up();
            path
        };
        let left = path(&mut seat, HOME, -12.);
        let start = left[0];
        assert!(start > 1000., "{start}");
        assert!(left.windows(2).all(|pair| pair[0] >= pair[1]), "{left:?}");
        assert_eq!(left[left.len() - 1], 0.);
        assert_eq!(seat.selection().end, units(&text));
        let right = path(&mut seat, END, 312.);
        assert!(right.windows(2).all(|pair| pair[0] <= pair[1]), "{right:?}");
        assert!(
            (right[right.len() - 1] - start).abs() <= 30.,
            "{} {start}",
            right[right.len() - 1]
        );
        assert_eq!(seat.selection().start, 0);
        let mut rest = path(&mut seat, HOME, 312.);
        rest.dedup();
        assert_eq!(rest.len(), 1, "{rest:?}");
        assert!(seat.selection().end < 3);
    }
}

/// The host gives the field a new text, as a state change of the page does.
fn replaced(seat: &mut Seat, text: &str) {
    seat.surface.now += 0.1;
    seat.page
        .step(&[PageEvent::Set(SlotId(0), StateInput::Text(text))], &[], seat.surface, &mut seat.measure)
        .unwrap();
    seat.page.follow_field_text(&super::field_arrow_tests::RULES).unwrap();
    seat.frame();
}

#[test]
fn a_field_emptied_by_the_host_shows_its_start() {
    let _guard = exclusive();
    let source = "state note = \"\"\non clear() { note = \"\" }\nVStack { TextField(\"Note\", text: $note).id(\"note\").frame(width: 120, height: 32) }";
    for by_the_document in [false, true] {
        let mut seat = Seat::from_source(source, [200., 100.], "", false);
        seat.type_text(&"a long message ".repeat(12));
        assert!(seat.view()[0] > 0.);
        if by_the_document {
            seat.surface.now += 0.1;
            seat.page.step(&[PageEvent::Handler("clear", &[])], &[], seat.surface, &mut seat.measure).unwrap();
            seat.page.follow_field_text(&super::field_arrow_tests::RULES).unwrap();
            seat.frame();
        } else {
            replaced(&mut seat, "");
        }
        assert_eq!(seat.edit().text(), "", "{by_the_document}");
        assert_eq!(seat.view()[0], 0., "{by_the_document}");
    }
}

#[test]
fn a_field_keeps_scrolling_while_the_pointer_rests_outside_it() {
    let _guard = exclusive();
    let lines = (1..=40).map(|line| line.to_string()).collect::<Vec<_>>().join("\n");
    for (text, options, [right, down]) in [(lines, ".lineLimit(4)", [0., 20.]), ("long line ".repeat(40), "", [12., 0.])] {
        let mut seat = note(&text, options, "TextField");
        seat.send(super::field_arrow_tests::key(HOME, keyboard::COMMAND));
        seat.frame();
        let frame = seat.frame_of_field();
        let start = seat.point(1);
        let outside = Point {
            x: if right > 0. { frame.x + frame.width + right } else { start.x },
            y: if down > 0. { frame.y + frame.height + down } else { start.y },
        };
        let scrolled = |seat: &Seat| seat.view()[0] + seat.view()[1];
        let caret_inside = |seat: &Seat| {
            let (caret, _) = seat.caret_in_area();
            [caret.x + caret.width > 0. && caret.x < frame.width && caret.y + caret.height > 0. && caret.y < frame.height,
             caret.x >= 0. && caret.x + caret.width <= frame.width && caret.y >= 0. && caret.y + caret.height <= frame.height]
        };
        seat.down(start);
        seat.drag(outside);
        let (mut last, mut selected) = (scrolled(&seat), seat.selection().len());
        assert!(last > 0., "{options}");
        for _ in 0..4 {
            seat.wait(0.06);
            assert!(scrolled(&seat) > last, "{options}");
            assert!(seat.selection().len() > selected, "{options}");
            (last, selected) = (scrolled(&seat), seat.selection().len());
        }
        seat.drag(start);
        last = scrolled(&seat);
        seat.wait(0.06);
        assert_eq!(scrolled(&seat), last, "{options}");
        seat.drag(Point {
            x: if right > 0. { frame.x + frame.width - 12. } else { start.x },
            y: if down > 0. { frame.y + frame.height - 2. } else { start.y },
        });
        assert!(caret_inside(&seat)[1], "{options}");
        last = scrolled(&seat);
        seat.wait(0.06);
        assert_eq!(scrolled(&seat), last, "{options}");
        seat.send(super::field_arrow_tests::key(HOME, keyboard::COMMAND));
        seat.drag(Point { x: outside.x + right * 8., y: outside.y + down * 8. });
        assert!(caret_inside(&seat)[0], "{options}");
        last = scrolled(&seat);
        seat.wait(0.06);
        assert!(scrolled(&seat) > last && scrolled(&seat) < last + 50., "{options} {last} {}", scrolled(&seat));
        seat.up();
        last = scrolled(&seat);
        seat.wait(0.2);
        assert_eq!(scrolled(&seat), last, "{options}");
    }
}

#[test]
fn a_text_replaced_by_the_host_forgets_the_column_of_the_arrows() {
    let _guard = exclusive();
    let mut seat = Seat::open("TextField", ".lineLimit(4)", 300., "abcdef\nab\nabcde\u{e9}", false);
    let down = 125;
    seat.place(5);
    seat.press(down);
    assert_eq!(seat.at(), 9);
    replaced(&mut seat, "abcdef\nab\nabcdeF");
    assert_eq!(seat.edit().text(), "abcdef\nab\nabcdeF");
    // The caret follows the change to the end; the old column of five is gone.
    assert_eq!(seat.at(), 16);
    let up = 126;
    seat.press(up);
    seat.press(up);
    assert_eq!(seat.at(), 6);
}
