use super::*;
use loom_runtime::{access::ToldRole, model::Frame};

const VIEWS: [(&str, u32, u32); 8] = [
    ("Image(\"\").background(\"#ff0000\").cornerRadius(10).border(\"#0000ff\", 4)", 80, 40),
    ("Media(\"\").background(\"#ff0000\").shadow(radius: 6)", 80, 40),
    ("Progress(0.25)", 120, 6),
    ("Slider(value: $amount, min: 0, max: 100)", 120, 22),
    ("Slider(value: $amount, min: 0, max: 100, knob: 12)", 120, 22),
    ("Segments(titles: [\"One\", \"Two\"], selected: 0)", 160, 40),
    ("ColorPicker(color: \"#2481cc\")", 160, 100),
    ("Toggle(value: true)", 44, 24),
];

#[test]
fn a_padding_moves_a_view_like_a_margin_without_stretching_it() {
    for (modifier, right_to_left) in [("", false), (".rotation(180)", false), (".scale(0.5)", true), (".flipsForRightToLeft()", true)] {
        let column = |row: fn(&str, u32, u32) -> String| {
            let rows = VIEWS.map(|(view, width, height)| row(view, width, height) + modifier).join("\n");
            let source = format!("state amount = 25\nZStack(alignment: .topLeading) {{ Rect().frame(width: 260, height: 400)\nVStack(alignment: .leading, spacing: 0) {{ {rows} }} }}.background(\"#ffffff\")");
            Shown::directed(&compiled(&source, Trust::App), [260., 400.], 2., 0., Trust::App, right_to_left).shot()
        };
        let padded = column(|view, width, height| format!("{view}.frame(width: {}, height: {}).padding(leading: 40, top: 10)", width + 40, height + 10));
        let moved = column(|view, width, height| format!("{view}.frame(width: {width}, height: {height}).margin(leading: 40, top: 10)"));
        assert_eq!(padded, moved, "{modifier}");
    }
}

const ENGLISH: &str = r#"["image": "english", "text": "*"], ["text": " A long English heading"]"#;
const HEBREW: &str = r#"["text": "שלום", "link": "home"], ["image": "hebrew", "text": "*"]"#;

fn lines(source: &str, modifiers: &str, right_to_left: bool) -> [[f64; 2]; 2] {
    let pictures = Pictures::new().bitmap("english", [8, 8], 1., |_, _| [255, 0, 0, 255]).bitmap("hebrew", [8, 8], 1., |_, _| [0, 255, 0, 255]);
    pictures.show();
    let source = format!("VStack(alignment: .leading) {{ Text(spans: [{source}]).font(size: 13){modifiers} }}.fillWidth().fillHeight().background(\"#ffffff\")");
    let shot = Shown::directed(&compiled(&source, Trust::App), [260., 80.], 1., 0., Trust::App, right_to_left).shots(&[0., 0.1]);
    [[255, 0, 0], [0, 255, 0]].map(|color| {
        let mut places = shot.picture.enumerate_pixels().filter(|(_, _, pixel)| pixel.0[..3] == color).map(|(x, y, _)| [x.into(), y.into()]);
        places.next().unwrap()
    })
}

#[test]
fn every_line_of_a_natural_text_starts_on_the_side_of_its_own_script() {
    for pair in [[ENGLISH, HEBREW], [HEBREW, ENGLISH]] {
        let text = pair.join(", [\"text\": \"\\n\"], ");
        for indent in ["", ".firstLineIndent(24)"] {
            let [leading, trailing] = ["leading", "trailing"].map(|side| lines(&text, &format!(".textAlign(.{side}){indent}"), false));
            assert!(trailing[1][0] > leading[1][0] + 40.);
            for modifiers in [".textAlign(.natural)", ".textAlign(.natural).fillWidth()"] {
                assert_eq!(lines(&text, &format!("{modifiers}{indent}"), false), [leading[0], trailing[1]], "{modifiers}{indent}");
            }
        }
        let natural = ".textAlign(.natural).fillWidth()";
        assert_eq!(lines(&text, natural, true), lines(&text, natural, false));
    }
}

#[test]
fn a_link_of_a_natural_text_lies_where_its_line_is_drawn() {
    let link = |pair: [&str; 2], modifiers: &str, is_late: bool| {
        let pictures = Pictures::new().bitmap("english", [8, 8], 1., |_, _| [255, 0, 0, 255]).bitmap("hebrew", [8, 8], 1., |_, _| [0, 255, 0, 255]);
        let source = format!("VStack(alignment: .leading) {{ Text(spans: [{}]).font(size: 13){modifiers} }}.onLink {{ emit(\"open\", url) }}", pair.join(", [\"text\": \"\\n\"], "));
        if !is_late {
            pictures.show();
        }
        let mut shown = Shown::open(&source, 260., 80., 1.);
        if is_late {
            pictures.show();
            shown.surface.resources += 1;
            shown.at(0.);
        }
        let area = Frame { width: 260., height: 80., ..Frame::default() };
        let rows = shown.page.told(&DesktopMeasurer::new(1.), area, &mut shown.measure).unwrap().unwrap();
        rows.into_iter().find(|row| row.role == ToldRole::Link).unwrap().frame
    };
    for pair in [[ENGLISH, HEBREW], [HEBREW, ENGLISH]] {
        for indent in ["", ".firstLineIndent(24)"] {
            let trailing = link(pair, &format!(".textAlign(.trailing){indent}"), false);
            for modifiers in [".textAlign(.natural)", ".textAlign(.natural).fillWidth()"] {
                for is_late in [false, true] {
                    assert_eq!(link(pair, &format!("{modifiers}{indent}"), is_late), trailing, "{modifiers}{indent} {is_late}");
                }
            }
        }
    }
}
