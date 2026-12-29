use loom_code_editor::{DEFAULT_WIDTH, MinimapLayout, Raster, Rect, Role, Size};

fn rows(raster: &Raster) -> (Vec<Rect>, Vec<Role>) {
    let mut rows = (Vec::new(), Vec::new());
    raster.for_each_row(|rect, role| {
        rows.0.push(rect);
        rows.1.push(role);
    });
    rows
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 0.0001, "{a} {b}");
}

#[test]
fn empty_document_and_default_width() {
    let raster = Raster::new("", 0.0);
    assert_eq!(DEFAULT_WIDTH, 68.0);
    assert_eq!((raster.line_count, raster.logical_height, raster.pixel_width, raster.pixel_height), (1, 15, 136, 30));
    assert!(rows(&raster).0.is_empty());
}

#[test]
fn line_limit_and_bitmap_dimensions() {
    let text = vec!["state x = 1"; 2400].join("\n");
    let extra = format!("{text}\nText(1)");
    let (base, more) = (Raster::new(&text, 68.0), Raster::new(&extra, 68.0));
    assert_eq!((base.line_count, more.line_count), (2400, 2400));
    assert_eq!((base.logical_height, base.pixel_width, base.pixel_height), (7212, 136, 4800));
    near(base.scale_x, 2.0);
    near(base.scale_y(), 4800.0 / 7212.0);
    assert_eq!(rows(&base), rows(&more));
    assert_eq!(rows(&base).0.len(), 2400);
}

#[test]
fn rows_preserve_blank_lines_graphemes_and_role_precedence() {
    let source = "\r\n\t Text(\"👩🏽‍💻e\u{301}画\")\r\n\n  state x = \"a\"\n// \"comment\"\r\nword \"x\"\nplain";
    let raster = Raster::new(source, 68.0);
    let (rects, roles) = rows(&raster);
    assert_eq!(raster.line_count, 7);
    assert_eq!(rects.iter().map(Rect::min_y).collect::<Vec<_>>(), [9.0, 15.0, 18.0, 21.0, 24.0]);
    assert_eq!(roles, [Role::View, Role::Keyword, Role::Comment, Role::String, Role::Normal]);
    near(rects[0].min_x(), 8.3);
    near(rects[0].width, 7.15);
}

#[test]
fn unicode_rows_drop_a_carriage_return_only_before_a_line_feed() {
    let raster = Raster::new("\t界e\u{301}abc\r\n\t界e\u{301}abc\r", 68.0);
    let (rects, roles) = rows(&raster);
    assert_eq!(roles, [Role::Normal, Role::Normal]);
    near(rects[0].min_x(), 7.65);
    near(rects[0].width, 3.25);
    near(rects[1].width, 3.9);
}

#[test]
fn long_line_still_detects_quote_and_width_clamp() {
    let source = format!("{}\"x\"\r\n", "a".repeat(5000));
    let raster = Raster::new(&source, 20.0);
    let (rects, roles) = rows(&raster);
    assert_eq!((raster.pixel_width, raster.line_count), (96, 2));
    assert_eq!(roles, [Role::String]);
    assert_eq!(rects, [Rect::new(7.0, 6.0, 34.0, 1.5)]);
}

#[test]
fn diagnostic_slider_and_scroll_geometry() {
    let layout = MinimapLayout::new(100, Size { width: 68.0, height: 156.0 });
    near(layout.scale_y, 0.5);
    near(layout.content_height, 156.0);
    assert_eq!(layout.diagnostic_rect(0), None);
    assert_eq!(layout.diagnostic_rect(1), Some(Rect::new(2.0, 3.0, 64.0, 2.0)));
    assert_eq!(layout.diagnostic_rect(1000), Some(Rect::new(2.0, 153.0, 64.0, 2.0)));
    let slider = layout.slider_rect(1000.0, Rect::new(0.0, 250.0, 100.0, 200.0));
    near(slider.min_x(), 2.0);
    near(slider.min_y(), 39.0);
    near(slider.width, 64.0);
    near(slider.height, 31.2);
    near(layout.scroll_offset(78.0, 1000.0, 200.0), 400.0);
    near(layout.scroll_offset(-10.0, 1000.0, 200.0), 0.0);
    near(layout.scroll_offset(200.0, 1000.0, 200.0), 800.0);
}

#[test]
fn view_names_start_with_a_whole_uppercase_character() {
    let raster = Raster::new("A\u{301}bc\na\u{301}bc\nǅuro\nİsim\nßeta\n123", 68.);
    assert_eq!(rows(&raster).1, [Role::View, Role::Normal, Role::Normal, Role::View, Role::Normal, Role::Normal]);
}

fn reference_role(text: &str) -> Role {
    if text.starts_with("//") {
        Role::Comment
    } else if text.starts_with(char::is_uppercase) {
        Role::View
    } else if ["state ", "component ", "func ", "import ", "on ", "if ", "for "]
        .iter()
        .any(|keyword| text.starts_with(keyword))
    {
        Role::Keyword
    } else if text.contains('"') {
        Role::String
    } else {
        Role::Normal
    }
}

#[track_caller]
fn assert_reference(text: &str, width: f64) {
    let raster = Raster::new(text, width);
    let logical_width = 48.max(if width > 0.0 { width as usize } else { 68 });
    let count = text.split('\n').take(2400).count();
    assert_eq!(raster.line_count, count);
    assert_eq!(raster.pixel_width, logical_width * 2);
    assert_eq!(raster.logical_height, count * 3 + 12);
    assert_eq!(raster.pixel_height, ((count * 3 + 12) * 2).min(4800));

    let columns = (logical_width - 14) as f64;
    let mut expected = text.lines().take(count).enumerate().filter_map(|(row, line)| {
        let bytes =
            loom_strings::characters(line).take_while(|c| matches!(*c, " " | "\t")).map(str::len).sum::<usize>();
        let trimmed = &line[bytes..];
        if trimmed.is_empty() {
            return None;
        }
        let indent = (columns - 4.0).min(bytes as f64 * 0.65);
        let span = (columns - indent).min((loom_strings::characters(trimmed).count() as f64 * 0.65).max(3.0));
        let rect = Rect::new(7.0 + indent, (6 + row * 3) as f64, span, 1.5);
        Some((rect, reference_role(trimmed)))
    });
    raster.for_each_row(|rect, role| assert_eq!(Some((rect, role)), expected.next(), "width {width}"));
    assert_eq!(expected.next(), None, "width {width}");
}

#[test]
fn rows_match_reference_at_copy_boundaries_and_unicode() {
    for cluster in [" \u{301}", "👩🏽‍💻", "e\u{301}", "🇫🇮", "#️⃣", "🧑🏽‍💻"] {
        assert!(loom_strings::characters(cluster).eq([cluster]), "{cluster:?}");
    }
    let mixed = [
        "",
        "  ",
        "\t\t",
        "\r",
        "\u{0}\u{7f}",
        "state x = 1",
        "component a",
        "func a",
        "import a",
        "on a",
        "if a",
        "for a",
        " Text(\"hello\")",
        "// \"comment\"",
        "word \"quote\"",
        " \u{301}Text",
        "\t👩🏽‍💻e\u{301}画",
        "Äpfel",
        "🇫🇮",
        "#️⃣",
        "  \u{200f}مرحبا",
        "🇺🇸🇩🇪",
        "\rinside\rline",
    ]
    .join("\r\n");
    for n in 4094..=4098 {
        let ascii = format!(" {}\"", "a".repeat(n - 2));
        let unicode = format!("\t{}\"", "é".repeat(n - 2));
        let source = [mixed.as_str(), &ascii, &unicode, &"🧑🏽‍💻".repeat(650), ""].join("\r\n");
        let trailing_cr = format!("{source}\r");
        let round_trip = String::from_utf16(&source.encode_utf16().collect::<Vec<_>>()).unwrap();
        for width in [0.0, 20.0, 68.0, 96.8, 320.0] {
            assert_reference(&source, width);
            assert_reference(&trailing_cr, width);
            assert_reference(&round_trip, width);
        }
    }
}

#[test]
fn rows_match_reference_on_real_screen_and_edits() {
    let screen = include_str!("../../../Devkit/desktop/fixtures/chatlist.list.loom");
    let normalized = screen.replace("\r\n", "\n");
    let screen = normalized.as_str();
    assert_reference(screen, 68.0);
    assert_reference(&format!("{screen}\n{screen}"), 68.0);
    assert_reference(&screen.replace('\n', "\r\n"), 68.0);

    let mut source = screen.to_owned();
    let mut seed = 0x5EED_u64;
    let mut next = |bound: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) % bound as u64) as usize
    };
    let replacements =
        ["", " ", "\t", "\n", "\r\n", "//", "state ", "Text", "\"a\"", "👩🏽‍💻", "e\u{301}", " \u{301}", "🇫🇮"];
    let swift_utf8_offsets = [
        26350, 65830, 12294, 51431, 36995, 69340, 35168, 56527, 43807, 65161, 52645, 66942, 40820, 17584, 84641, 65584,
        18138, 38538, 81846, 10775, 16318, 16788, 44811, 1691, 2438, 65856, 37662, 56608, 26560, 77105, 76514, 9979,
        25739, 57944, 41486, 35669, 2007, 32606, 49629, 78676, 62280, 27498, 27459, 33752, 6397, 25569, 69823, 36951,
    ];
    for (i, swift_start) in swift_utf8_offsets.into_iter().enumerate() {
        let offset = next(loom_strings::characters(&source).count() + 1);
        let range = {
            let mut chars = loom_strings::characters(&source);
            let start: usize = chars.by_ref().take(offset).map(str::len).sum();
            start..start + chars.next().map_or(0, str::len)
        };
        assert_eq!(range, swift_start..swift_start + 1, "edit {i}");
        source.replace_range(range, replacements[next(replacements.len())]);
        assert_reference(&source, if i % 2 == 0 { 68.0 } else { 100.0 });
    }
}
