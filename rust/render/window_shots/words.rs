use super::*;

const INSET: f64 = 40.;

fn open(body: &str) -> Shown {
    Shown::open(&format!("state on = true\nZStack(alignment: .topLeading) {{ {body} }}.font(size: 14).color(\"#000000\").padding(40).fillWidth().fillHeight().background(\"#ffffff\")"), 640., 240., 2.)
}

fn shot(body: &str) -> Shot {
    open(body).shot()
}

fn ink(shot: &Shot) -> Option<[f64; 4]> {
    let inked = shot.picture.enumerate_pixels().filter(|(.., pixel)| pixel.0 != [255; 4]);
    let bounds = inked.fold(None, |bounds: Option<[u32; 4]>, (x, y, _)| {
        let [left, top, right, bottom] = bounds.unwrap_or([x, y, x + 1, y + 1]);
        Some([left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)])
    });
    bounds.map(|bounds| bounds.map(|edge| f64::from(edge) / 2. - INSET))
}

fn drawn(body: &str) -> [f64; 4] {
    ink(&shot(body)).unwrap_or_else(|| panic!("{body}"))
}

#[test]
fn spans_of_several_styles_are_drawn_like_lines_of_their_own() {
    let first = "Span(\"Loom \").bold().color(\"#cc0000\"); Span(\"Привет\").font(size: 18)";
    let last = "Span(\"mixed words\").italic().color(\"#808080\")";
    let together = shot(&format!("Text {{ {first}; Span(\"\\n\"); {last} }}.lineLimit(3)"));
    assert_eq!(together, shot(&format!("VStack(alignment: .leading, spacing: 0) {{ Text {{ {first} }} Text {{ {last} }} }}")));
    for plain in [first.replace(".bold()", ""), first.replace(".font(size: 18)", ""), first.replace(".color(\"#cc0000\")", "")] {
        assert_ne!(together, shot(&format!("Text {{ {plain}; Span(\"\\n\"); {last} }}.lineLimit(3)")), "{plain}");
    }
    assert_ne!(together, shot(&format!("Text {{ {first}; Span(\"\\n\"); {} }}.lineLimit(3)", last.replace(".italic()", ""))));
}

#[test]
fn a_text_without_width_or_height_is_not_drawn() {
    for text in [
        "Text(\"Zero\")", "Text(\"Zero\").lineLimit(1)", "Text(\"Zero\").underline().strikethrough()",
        "Text { Span(\"Zero \"); Span(\"red\").background(.red) }", "Text(spans: [[\"text\": \"Zero\", \"quote\": [\"id\": \"q\"]]])",
    ] {
        drawn(text);
        for frame in [".frame(width: 0)", ".frame(height: 0)", ".frame(maxWidth: 0)", ".frame(width: 0, height: 0)", ".frame(width: 60, height: 0)"] {
            assert_eq!(ink(&shot(&format!("{text}{frame}"))), None, "{text}{frame}");
        }
    }
}

#[test]
fn a_toggle_does_not_draw_a_title_it_has_no_room_for() {
    assert_eq!(shot("Toggle(\"Title\", isOn: $on)"), shot("Toggle(\"\", isOn: $on)"));
}

#[test]
fn lines_below_the_frame_are_cut_at_the_margin_of_the_mac() {
    let words = "Text(\"one two three four five six seven eight nine ten\")";
    let [whole, cut] = ["", ", height: 16"].map(|height| shot(&format!("{words}.frame(width: 100{height})")));
    let bottom = (40 + 16 + 3) * 2;
    let mut below = 0;
    for (x, y, pixel) in whole.picture.enumerate_pixels() {
        let left = cut.picture.get_pixel(x, y);
        assert_eq!(left.0, if y < bottom { pixel.0 } else { [255; 4] }, "{x} {y}");
        below += usize::from(y >= bottom && pixel.0 != [255; 4]);
    }
    assert!(below > 0);
}

#[test]
fn a_wide_letter_is_cut_at_the_sides() {
    for modifiers in ["", ".textAlign(.center)", ".textAlign(.trailing)"] {
        let [left, _, right, _] = drawn(&format!("Text(\"W\").font(size: 40).frame(width: 10){modifiers}"));
        assert!(left >= -2. && right <= 12., "{modifiers} {left} {right}");
    }
}

#[test]
fn a_text_that_fits_keeps_every_pixel() {
    for text in [
        "Text(\"ÅẾgjpqy, Ấ\")", "Text(\"fjord off\").italic().font(size: 60)", "Text(\"a 👩‍👩‍👧‍👦 b 🇺🇳\")", "Text(\"tall ÅẾgj\\nlines\").lineHeight(points: 8)",
        "Text { Span(\"See \"); Span(\"Hiking club\").pill(.red) }", "Text { Span(\"big\").font(size: 40).background(.red); Span(\" small\") }.lineHeight(points: 16)",
        "Text(spans: [[\"text\": \"One line\", \"background\": \"red\", \"block\": true]])", "Text(\"under\").underline()",
    ] {
        assert_eq!(shot(&format!("ZStack {{ {text} }}.offset(x: 20, y: 20)")), shot(&format!("ZStack {{ {text}.padding(60) }}.offset(x: -40, y: -40)")), "{text}");
    }
}

#[test]
fn the_margin_grows_with_tall_letters_and_backgrounds() {
    let framed = |text: &str| drawn(&format!("{text}.frame(width: 60, height: 10)"));
    assert!(framed("Text(\"one two three four five\")")[3] <= 13.);
    assert!(framed("Text(\"ÅÅ one two three four\").font(size: 24).lineHeight(points: 11)")[1] < -3.);
    assert!(framed("Text { Span(\"big big big\").font(size: 24).background(.red) }.lineHeight(points: 11)")[3] > 13.);
}

#[test]
fn a_shadow_falls_outside_the_cut() {
    assert!(drawn("Text(\"one two three four five six\").frame(width: 60, height: 16).shadow(color: .red, radius: 2, x: 0, y: 12)")[3] > 20.);
}

fn blob(arguments: &str, look: &str) -> Shown {
    Shown::open(&format!("VoiceBlob({arguments}).frame(width: 100, height: 100){look}"), 100., 100., 1.)
}

#[test]
fn a_voice_blob_stands_still_with_reduced_motion_and_has_its_color() {
    let animated = "level: 0.5, animated: true";
    let mut calm = blob(animated, "");
    calm.surface.reduces_motion = true;
    assert_eq!([0., 1.].map(|now| calm.moves(now)), [false; 2]);
    let still = calm.shot();
    assert_eq!(calm.at(2.).shot(), still);
    let mut moving = blob(animated, "");
    assert!(moving.moves(1.));
    let first = moving.shot();
    assert_ne!(moving.at(2.).shot(), first);
    let colored = |color: &str| blob("level: 1, animated: true", &format!(".color(\"{color}\")")).at(1.).shot();
    let shots = [blob("level: 1, animated: false", "").at(1.).shot(), colored("#ff0000"), colored("#0000ff")];
    assert_eq!(distinct(&shots), 3);
}

#[test]
fn a_placeholder_takes_the_lines_it_is_given_and_keeps_its_height() {
    let height = |modifiers: &str, text: &str| {
        let mut shown = Shown::open(&format!("state text = \"\"\non fill(value) {{ text = value }}\nVStack(alignment: .leading) {{ TextField(\"Tell the people who join what this group is about, who runs it and how to behave\", text: $text).fillWidth(){modifiers}.id(\"field\") }}"), 160., 300., 1.);
        if !text.is_empty() {
            shown.send("fill", &[StateInput::Text(text)]).at(0.1);
        }
        shown.size_of("field")[1]
    };
    let [one, two, all] = ["", ".placeholderLines(2)", ".placeholderLines(0)"].map(|lines| height(lines, ""));
    let line = two - one;
    assert!(line > 0. && all > two, "{one} {two} {all}");
    let lines = ((all - one) / line).round() + 1.;
    assert_eq!(height(&format!(".placeholderLines({lines})"), ""), all);
    assert_eq!(height(".placeholderLines(0)", "A group for everyone who likes long walks and short talks"), all);
    let several = height(".lineLimit(2).placeholderLines(0)", "");
    assert!(several >= all);
    assert_eq!(height(".lineLimit(2).placeholderLines(0)", "Walks"), several);
}

#[test]
fn parts_without_words_leave_no_trace_and_other_values_are_written_out() {
    let mixed = "Text(spans: [nil, \"A\", [\"text\": nil], [\"text\": 42], true, [\"text\": \"Z\", \"design\": \"app\"]])";
    assert_eq!(shot(mixed), shot("Text(spans: [\"A\", \"42\", \"true\", [\"text\": \"Z\", \"design\": \"app\"]])"));
    let line = |status: &str| format!("Text {{ Span(\"Loom\").fontWeight(.medium); Span(\"  \"); Span({status}).color(\"#808080\") }}.font(size: 13).lineLimit(1).lineBreak(.middle)");
    let mut page = Shown::open(&format!("state status = nil\non finish() {{ status = \"Ready\" }}\n{}", line("status")), 200., 60., 2.);
    let still = |status: &str| Shown::open(&line(status), 200., 60., 2.).shot();
    assert_eq!(page.shot(), still("\"\""));
    assert_eq!(page.send("finish", &[]).shot(), still("\"Ready\""));
    assert_ne!(still("\"\""), still("\"Ready\""));
}

#[test]
fn a_pill_holds_its_word_at_each_size() {
    let bounds = |shot: &Shot, found: fn([u8; 4]) -> bool| {
        let rows: Vec<_> = shot.picture.enumerate_pixels().filter(|(.., pixel)| found(pixel.0)).map(|(_, y, _)| y).collect();
        [*rows.iter().min().unwrap(), *rows.iter().max().unwrap()]
    };
    let heights = [("", 13), (" here", 13), (" large", 21)].map(|(after, size)| {
        let shown = shot(&format!("Text {{ Span(\"pill\").pill(\"#ffcc00\"); Span(\"{after}\").color(\"#ffffff\") }}.font(size: {size})"));
        let pill = bounds(&shown, |[r, g, b, _]| r > 240 && (180..220).contains(&g) && b < 40);
        let word = bounds(&shown, |[r, g, b, _]| r < 60 && g < 60 && b < 60);
        assert!(pill[0] <= word[0] && word[1] <= pill[1], "{after} {size}: {pill:?} {word:?}");
        f64::from(pill[1] - pill[0])
    });
    assert_eq!(heights[0], heights[1]);
    assert!((heights[2] / heights[1] - 21. / 13.).abs() < 0.2, "{heights:?}");
}
