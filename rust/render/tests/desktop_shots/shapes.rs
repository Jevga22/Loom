use crate::{
    desktop_input::{Screen, at},
    picture::Picture,
    pointer::surface,
};
use loom_runtime::session::Input;

const EVEN_ODD: &str = r#", fillRule: "evenOdd""#;
const FLAT: &str = "M10 40 H70";
const BLUE: &str = "#0000FF";
const SIDE: usize = 200;
const TIP: usize = 80;

fn shot(source: &str, side: f64, scale: f32) -> Picture {
    Screen::open(source, surface(side, side)).picture_at(scale)
}

const FRACTIONAL_BOX: &str = r##"Rect().fill("#d02020").frame(width: 40.796, height: 22.4)"##;

#[test]
fn a_click_follows_the_fractional_frame() {
    let source = format!(r##"ZStack {{ {FRACTIONAL_BOX}.pixelSnap(false).onTap {{ emit("rect") }} }}.frame(width: 64, height: 44)"##);
    let mut screen = Screen::open(&source, surface(64., 44.));
    for (x, hits) in [(11.55, false), (11.65, true), (52.35, true), (52.45, false)] {
        screen.click(x, 20.);
        assert_eq!(screen.take(), if hits { &["rect"][..] } else { &[] }, "{x}");
    }
}

fn guarded(screen: &Screen) -> bool {
    screen.page.snapshot().unwrap().display.drawing().is_some_and(|drawing| drawing.guarded)
}

#[test]
fn hidden_protected_views_do_not_raise_the_shield_but_visible_children_do() {
    let face = "Rect().fill(.red).frame(width: 40, height: 40)";
    for (source, protected) in [
        (format!("ZStack {{ {face}.preventsCapture().hidden() }}"), false),
        (format!("ZStack {{ {face}.preventsCapture().opacity(0) }}"), false),
        (format!("ZStack {{ ZStack {{ {face}.preventsCapture() }}.hidden() }}"), false),
    ] {
        assert_eq!(guarded(&Screen::open(&source, surface(200., 200.))), protected, "{source}");
    }
    let moved_back = r#"
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                Rect().fill(.red).frame(width: 40, height: 40).offset(x: 300)
            }.frame(width: 40, height: 40).offset(x: -300).preventsCapture()
        }.frame(width: 200, height: 200, alignment: .topLeading)
    "#;
    assert!(guarded(&Screen::open(moved_back, surface(200., 200.))));
}

#[test]
fn the_shield_follows_the_state_beside_scrolled_and_turned_views() {
    let mut screen = Screen::open(
        "state secret = false\nZStack { Rect().fill(.red).frame(width: 40, height: 40).preventsCapture(secret) }",
        surface(200., 200.),
    );
    for (time, secret) in [(0., false), (1., true), (2., false)] {
        screen.now = time;
        screen.set("secret", Input::Bool(secret));
        screen.frame();
        assert_eq!(guarded(&screen), secret, "{time}");
    }
    let mut screen = Screen::open(
        r#"state angle = 0.0
        state opacity = 1.0
        ZStack {
            ScrollView(.horizontal) { Rect().frame(width: 400, height: 40) }.id("first").frame(width: 120, height: 40)
            ZStack {
                ScrollView(.horizontal) { Rect().frame(width: 400, height: 40).preventsCapture() }.id("second").frame(width: 120, height: 40)
            }.rotation(angle).opacity(opacity)
            Rect().frame(width: 10, height: 10)
        }"#,
        surface(200., 200.),
    );
    for (index, angle) in [0., 30., 0., 0.].into_iter().enumerate() {
        screen.now = index as f64 + 1.;
        screen.set("angle", Input::Double(angle));
        screen.set("opacity", Input::Double(if index == 1 || index == 2 { 0.6 } else { 1. }));
        screen.frame();
        assert!(guarded(&screen), "{index}");
    }
}

#[test]
fn a_protected_row_counts_while_it_is_in_view() {
    let mut screen = Screen::open(
        r#"ScrollView {
            VStack(spacing: 0) {
                Rect().fill(.blue).frame(width: 200, height: 600)
                Rect().fill(.red).frame(width: 200, height: 100).preventsCapture()
            }
        }.frame(width: 200, height: 200)"#,
        surface(200., 200.),
    );
    assert!(!guarded(&screen));
    for (time, dy, protected) in [(1., -500., true), (2., 500., false)] {
        screen.scroll(at(100., 100.), 0., dy, true);
        screen.now = time;
        screen.frame();
        assert_eq!(guarded(&screen), protected, "{dy}");
    }
}

fn masked(mask: &str, modifiers: &str, scale: f32, depth: usize) -> Picture {
    let mut view = format!(
        r#"ZStack {{ Rect().fill("red") Rect().fill("blue").frame(width: 30, height: 80) }}.frame(width: 80, height: 80).mask(path: {mask}){modifiers}"#
    );
    for _ in 0..depth {
        view = format!(r#"ZStack {{ {view} }}.frame(width: 80, height: 80).mask(path: "M0 0 H80 V80 H0 Z")"#);
    }
    shot(&format!("ZStack {{ {view} }}.frame(width: 100, height: 100)"), 100., scale)
}

fn mask(mask: &str) -> Picture {
    masked(mask, "", 1., 0)
}

fn bands(rows: &[(u32, u32)]) -> String {
    let rows: Vec<String> = rows.iter().map(|(from, to)| format!("M10 {from} H70 V{to} H10 Z")).collect();
    format!("\"{}\"", rows.join(" "))
}

fn line(widths: &str, rule: &str, path: &str) -> String {
    format!("\"{path}\", outline: {widths}{rule}")
}

#[test]
fn even_odd_leaves_the_ring_between_two_widths() {
    let ring = bands(&[(30, 36), (44, 50)]);
    for modifiers in ["", ".rotation(90)", ".rotation(180)", ".scale(x: -1, y: 1)", ".opacity(0.5)", ".cornerRadius(8).clip()"] {
        let expected = masked(&ring, modifiers, 1., 0);
        for widths in ["[20, 8]", "[8, 20]"] {
            assert_eq!(masked(&line(widths, EVEN_ODD, FLAT), modifiers, 1., 0), expected, "{widths}{modifiers}");
        }
        assert_ne!(masked(&line("[20]", EVEN_ODD, FLAT), modifiers, 1., 0), expected, "{modifiers}");
    }
    assert_eq!(masked(&line("[20, 8]", EVEN_ODD, FLAT), "", 2., 0), masked(&ring, "", 2., 0));
}

#[test]
fn every_further_width_fills_or_opens_the_ring_again() {
    assert_eq!(mask(&line("[8, 32, 20]", EVEN_ODD, FLAT)), mask(&bands(&[(24, 30), (36, 44), (50, 56)])));
    assert_eq!(mask(&line("[40, 32, 20, 8]", EVEN_ODD, FLAT)), mask(&bands(&[(20, 24), (30, 36), (44, 50), (56, 60)])));
}

#[test]
fn equal_widths_cancel_each_other() {
    for path in [FLAT, "M12 58 Q40 4 68 58"] {
        let nothing = masked(&line("[20.6]", EVEN_ODD, path), ".opacity(0)", 1., 0);
        for widths in ["[2.8, 2.8]", "[20.6, 8.4, 8.4, 20.6]"] {
            assert_eq!(mask(&line(widths, EVEN_ODD, path)), nothing, "{widths} {path}");
        }
        assert_eq!(mask(&line("[20.6, 20.6, 8.4]", EVEN_ODD, path)), mask(&line("[8.4]", EVEN_ODD, path)), "{path}");
        for widths in ["[20.6, 8.4, 8.4]", "[20.6, 20.6, 20.6]"] {
            assert_eq!(mask(&line(widths, EVEN_ODD, path)), mask(&line("[20.6]", EVEN_ODD, path)), "{widths} {path}");
        }
        assert_ne!(mask(&line("[8.4]", EVEN_ODD, path)), nothing, "{path}");
    }
}

#[test]
fn other_outlines_are_filled_as_one_shape() {
    let solid = mask(&bands(&[(30, 50)]));
    assert_eq!(mask(&line("[20, 8]", "", FLAT)), solid);
    assert_eq!(mask(&line("[8, 20]", r#", fillRule: "nonZero""#, FLAT)), solid);
    assert_eq!(mask(&line("[20]", EVEN_ODD, FLAT)), solid);
    assert_eq!(mask(r#""M10 40 H70", stroke: 20, fillRule: "evenOdd""#), solid);
}

fn square(side: u32, color: &str) -> String {
    format!(r#"Rect().fill("{color}").frame(width: {side}, height: {side})"#)
}

fn framed(side: u32, look: &str, color: &str) -> String {
    format!("ZStack {{ {} }}.frame(width: 60, height: 60){look}", square(side, color))
}

fn red(side: u32, look: &str) -> String {
    framed(side, look, "#FF0000")
}

fn filled(body: &str) -> Picture {
    shot(&format!("ZStack {{ {body} }}.fillWidth().fillHeight()"), 100., 2.)
}

#[test]
fn a_shape_takes_one_color() {
    let blue = filled(&framed(20, "", BLUE));
    assert_eq!(filled(&red(20, r##".alphaMorphology(color: "#0000FF")"##)), blue);
    assert_ne!(filled(&red(20, "")), blue);
    let two = format!("HStack(spacing: 0) {{ {} {} }}.frame(width: 60, height: 60)", square(20, "#FF0000"), square(20, "#00FF00"));
    let one = format!("HStack(spacing: 0) {{ {} {} }}.frame(width: 60, height: 60)", square(20, BLUE), square(20, BLUE));
    assert_eq!(filled(&format!(r##"{two}.alphaMorphology(color: "#0000FF")"##)), filled(&one));
}

#[test]
fn a_full_view_erodes_to_a_smaller_one() {
    let eroded = r##".alphaMorphology(radius: -10, color: "#0000FF")"##;
    assert_eq!(filled(&format!("{}{eroded}", square(60, "#FF0000"))), filled(&framed(40, "", BLUE)));
    assert_eq!(filled(&red(20, eroded)), filled(&red(20, ".opacity(0)")));
}

#[test]
fn a_positive_radius_grows_only_inside_the_view() {
    let morph = |radius| format!(r##".alphaMorphology(radius: {radius}, color: "#0000FF")"##);
    for scale in [1., 2.] {
        let render = |body: &str| shot(&format!("ZStack {{ {body} }}.fillWidth().fillHeight()"), 100., scale);
        let grown = render(&red(20, &morph(6)));
        assert_ne!(grown, render(&framed(20, "", BLUE)));
        assert_ne!(grown, render(&red(20, &morph(7))));
        assert_eq!(render(&format!("{}{}", square(60, "#FF0000"), morph(6))), render(&square(60, BLUE)));
    }
}

#[test]
fn an_inverted_shape_leaves_a_hole() {
    let hole = format!(r##"ZStack {{ {} {}.alphaMorphology(invert: true, color: "#0000FF") }}"##, square(60, BLUE), square(60, "#FF0000"));
    assert_eq!(filled(&hole), filled(&square(60, BLUE)));
    assert_eq!(
        filled(r##"Rect().fill("clear").frame(width: 60, height: 60).alphaMorphology(invert: true, color: "#0000FF")"##),
        filled(r#"Rect().fill("clear").frame(width: 60, height: 60)"#)
    );
    assert_ne!(filled(&red(20, r##".alphaMorphology(invert: true, color: "#0000FF")"##)), filled(&framed(20, "", BLUE)));
}

#[test]
fn an_effect_is_inside_the_silhouette() {
    let look = r##".alphaMorphology(radius: 2, color: "#0000FF")"##;
    assert_eq!(filled(&red(20, &format!(r##".colorEffect("tint", "#00FF00"){look}"##))), filled(&red(20, look)));
    assert_ne!(filled(&red(20, &format!("{look}.blur(3)"))), filled(&red(20, look)));
}

fn wedge(degrees: f64) -> String {
    let side = 100. * (degrees / 2. * std::f64::consts::PI / 180.).tan();
    format!("M{:?} {} L100 {TIP} L{:?} {}", 100. - side, TIP + 100, 100. + side, TIP + 100)
}

fn pointed(degrees: f64, modifiers: &str) -> String {
    format!(
        r##"Path("{}").contentMode("original").border("#000000", width: 8){modifiers}.frame(width: {SIDE}, height: {SIDE})"##,
        wedge(degrees)
    )
}

fn height(body: &str) -> i64 {
    let picture = shot(&format!(r##"ZStack {{ {body} }}.frame(width: {SIDE}, height: {SIDE}).background("#ffffff")"##), SIDE as f64, 1.);
    let first = picture.pixels.chunks(picture.width).position(|row| row.iter().any(|pixel| pixel[2] < 200));
    TIP as i64 - first.unwrap() as i64
}

#[test]
fn a_path_keeps_its_point_up_to_the_limit_of_loom_ui() {
    for (degrees, reach) in [(11., 0..=5), (12., 34..=39), (19.75, 21..=24), (28., 14..=17), (60., 6..=8)] {
        assert!(reach.contains(&height(&pointed(degrees, ""))), "{degrees}");
        assert!(reach.contains(&height(&pointed(degrees, r##".fill("#000000").opacity(0.5)"##))), "{degrees} in a group");
        let masked = format!(r##"Rect().fill("#000000").frame(width: {SIDE}, height: {SIDE}).mask(path: "{}", stroke: 8)"##, wedge(degrees));
        assert!(reach.contains(&height(&masked)), "{degrees} as a mask");
    }
    for join in ["round", "bevel"] {
        assert!(height(&pointed(19.75, &format!(r#".lineJoin("{join}")"#))) <= 5, "{join}");
    }
}

#[test]
fn a_drawing_keeps_its_own_miter_limit() {
    let drawing = |degrees: f64, attributes: &str| {
        let line = format!("<path d='{}' fill='none' stroke='#000000' stroke-width='8' {attributes}/>", wedge(degrees));
        height(&format!("Svg(\"\"\"<svg viewBox=\"0 0 200 200\">{line}</svg>\"\"\").frame(width: {SIDE}, height: {SIDE})"))
    };
    assert!(drawing(28., "") <= 5);
    assert!(drawing(30., "") > 12);
    assert!(drawing(28., "stroke-miterlimit='10'") > 13);
    assert!(drawing(60., "stroke-miterlimit='1'") <= 5);
}

fn paper(body: &str) -> Picture {
    Screen::open(&format!(r##"ZStack {{ {body} }}.fillWidth().fillHeight().background("#ffffff")"##), surface(120., 80.)).picture_at(2.)
}

fn shadow(path: &str) -> String {
    format!(r##".shadow(color: "#000000", radius: 3, x: 0, y: 4, opacity: 1.0{path})"##)
}

#[test]
fn a_path_casts_its_own_shape() {
    let path = r##"Path("M0 40 L30 0 L60 40 Z").fill("#ff9500").frame(width: 60, height: 40)"##;
    let cast = paper(&format!("{path}{}", shadow("")));
    assert_eq!(cast, paper(&format!("{path}{}", shadow(", path: false"))));
    assert_ne!(cast, paper(path));
    assert_ne!(cast, paper(&format!("ZStack {{ Rect().frame(width: 60, height: 40){} {path} }}", shadow(""))));
}

#[test]
fn an_empty_view_casts_nothing() {
    let empty = "ZStack { }.frame(width: 60, height: 40)";
    assert_eq!(paper(&format!("{empty}{}", shadow(", path: false"))), paper(empty));
}

#[test]
fn corners_of_a_path_shrink_only_when_a_side_is_too_short_for_both() {
    let rounded = |corners: &str| paper(&format!(r##"Rect().fill("#2060c0").frame(width: 80, height: 40).cornerRadius({corners})"##));
    assert_ne!(rounded(r#"topLeading: 30, curve: "path""#), rounded(r#"topLeading: 20, curve: "path""#));
    assert_eq!(rounded(r#"topLeading: 30, curve: "path""#), rounded(r#"topLeading: 30, bottomLeading: 0, curve: "path""#));
    assert_eq!(rounded(r#"topLeading: 30, bottomLeading: 30, curve: "path""#), rounded(r#"topLeading: 20, bottomLeading: 20, curve: "path""#));
    assert_eq!(rounded("topLeading: 30"), rounded("topLeading: 20"));
}
