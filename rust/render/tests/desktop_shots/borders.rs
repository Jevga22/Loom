use crate::{desktop_input::Screen, picture::Picture, pointer::surface};

const WIDE: &str = r##"Rect().fill("#ffffff").frame(width: 120, height: 50)"##;
const BOX: &str = r##"Rect().fill("#ffffff").frame(width: 100, height: 40)"##;
const DASHED: &str = r##".border("#ff0000", 4, dash: [12, 8])"##;
const SHARP: &str = "M2 2 H98 V38 H2 V2 Z";

fn shot(source: &str) -> Picture {
    Screen::open(source, surface(120., 50.)).picture()
}

fn sides(values: &str) -> Picture {
    shot(&format!(r##"{WIDE}.border("#000000", opacity: 0.5, {values})"##))
}

fn tile(top: u32) -> Picture {
    shot(&format!(
        r##"ZStack {{ Rect().fill("#ffffff").frame(width: 60, height: 18).border("#ff0000", top: {top}) }}.fillWidth().fillHeight()"##
    ))
}

fn border(modifiers: &str, tracks: Option<&str>) -> Picture {
    let frames = tracks.map_or(String::new(), |tracks| format!(r#".keyframes({tracks}, duration: 1, curve: "linear").scrub(by: 0.5)"#));
    shot(&format!("ZStack {{ {BOX}{modifiers}{frames} }}.fillWidth().fillHeight()"))
}

fn outline(data: &str, width: u32, modifiers: &str, corners: &str) -> Picture {
    shot(&format!(
        "ZStack {{\n{BOX}{corners}\nPath(\"{data}\").contentMode(\"original\").border(\"#ff0000\", {width}){modifiers}.frame(width: 100, height: 40)\n}}.fillWidth().fillHeight()"
    ))
}

fn rounded(pattern: &str) -> Picture {
    shot(&format!(r##"{WIDE}.cornerRadius(16).border("#000000", 1.5, dash: {pattern})"##))
}

fn frames(source: &str) -> [Picture; 3] {
    [0.25, 0.5, 0.75].map(|wait| {
        let mut screen = Screen::open(source, surface(120., 120.));
        screen.frame_at(wait);
        screen.picture()
    })
}

#[test]
fn translucent_sides_paint_each_corner_once() {
    let frame = sides("top: 8, bottom: 8, leading: 8, trailing: 8");
    assert_eq!(frame, shot(&format!(r##"{WIDE}.border("#000000", 8, opacity: 0.5)"##)));
    let filled = sides("top: 50");
    assert_eq!(sides("top: 34, bottom: 36, leading: 80, trailing: 80"), filled);
    assert_eq!(sides("leading: 80, trailing: 80"), filled);
    let moving = format!(
        "state on = false\n{WIDE}.border(\"#000000\", opacity: 0.5, top: 34, bottom: 36, leading: on ? 80 : 60).animation(duration: 10).pressOpacity(1).onTap {{ on = true }}"
    );
    let mut screen = Screen::open(&moving, surface(120., 50.));
    screen.click(60., 25.);
    screen.frame_at(5.);
    assert_eq!(screen.picture(), filled);
    assert_ne!(frame, filled);
}

#[test]
fn thick_sides_stay_inside_the_frame() {
    assert_eq!(tile(42), tile(18));
    assert_ne!(tile(9), tile(18));
}

#[test]
fn stroke_keyframes_run_along_a_dashed_or_shaped_border() {
    assert_eq!(border(DASHED, None), outline(SHARP, 4, ".dash([12, 8])", ""));
    assert_eq!(
        border(DASHED, Some("lineDashPhase: [0, 14]")),
        outline(SHARP, 4, r#".dash(["pattern": [12, 8], "phase": 7])"#, "")
    );
    assert_eq!(border(DASHED, Some("lineDashPhase: [0, 40]")), border(DASHED, None));
    assert_eq!(
        border(DASHED, Some("strokeStart: [0, 0.5], strokeEnd: [0.5, 1]")),
        outline(SHARP, 4, ".dash([12, 8]).stroke(start: 0.25, end: 0.75)", "")
    );
    assert_eq!(border(DASHED, Some("lineWidth: [4, 12]")), outline(SHARP, 8, ".dash([12, 8])", ""));
    let cut = format!(
        "ZStack {{\n{BOX}\nPath(\"{SHARP}\").contentMode(\"original\").border(\"#ff0000\", 8).dash([12, 8]).frame(width: 100, height: 40)\n}}.frame(width: 100, height: 40).clip()"
    );
    assert_eq!(
        border(&format!("{DASHED}.clip()"), Some("lineWidth: [4, 12]")),
        shot(&format!("ZStack {{ {cut} }}.fillWidth().fillHeight()"))
    );
    let corners = ".cornerRadius(topLeading: 10, bottomTrailing: 6)";
    let round = "M10 2 L98 2 L98 34 C98 36.2091389992 96.2091389992 38 94 38 L2 38 L2 10 C2 5.5817220016 5.5817220016 2 10 2 Z";
    assert_eq!(
        border(&format!(r##"{corners}.border("#ff0000", 4)"##), Some("strokeEnd: [0, 1]")),
        outline(round, 4, ".stroke(end: 0.5)", corners)
    );
    let plain = r##".border("#ff0000", 4)"##;
    assert_eq!(border(plain, Some("strokeEnd: [0, 1], lineWidth: [0, 20]")), border(plain, None));
}

#[test]
fn zero_length_intervals_preserve_dash_and_gap_parity() {
    let whole = format!("{WIDE}.cornerRadius(16)");
    assert_eq!(rounded("[6, 0, 4, 8]"), rounded("[10, 8]"));
    assert_eq!(rounded("[6, 4, 0, 4]"), rounded("[6, 8]"));
    assert_eq!(rounded("[6, 0]"), shot(&format!(r##"{whole}.border("#000000", 1.5)"##)));
    assert_eq!(rounded("[0, 4]"), shot(&whole));
    assert_eq!(rounded("[0, 2, 0, 4]"), shot(&whole));
    assert_eq!(rounded("[6, 0, 4]"), rounded("[10, 10]"));
    assert_ne!(rounded("[10, 8]"), rounded("[6, 4, 8]"));
}

#[test]
fn dashed_and_shaped_border_keyframes_move_across_frames() {
    let ants = r##"VStack { Rect().fill("#eeeeee").frame(width: 100, height: 100).border("#000000", 6, dash: [30, 20]).keyframes(lineDashPhase: [0, 50], duration: 1, curve: "linear", repeat: true) }.fillWidth().fillHeight().background("#ffffff")"##;
    let shaped = r##"VStack { Rect().fill("#eeeeee").frame(width: 100, height: 100).cornerRadius(topLeading: 40, bottomTrailing: 20).border("#000000", 6).keyframes(strokeEnd: [0, 1], duration: 1, curve: "linear") }.fillWidth().fillHeight().background("#ffffff")"##;
    for source in [ants, shaped] {
        let [first, second, third] = frames(source);
        assert_ne!(first, second);
        assert_ne!(second, third);
        assert_ne!(first, third);
    }
}

#[test]
fn dashed_and_clipped_borders_draw_above_children() {
    let clipped = shot(r##"VStack(spacing: 0) { Rect().fill("#3388ff").fillWidth().fillHeight() }.frame(width: 120, height: 50).cornerRadius(10).clip().border("#ff0000", 4)"##);
    let dashed = shot(r##"ZStack(alignment: .topLeading) { HStack { Rect().fill("#3388ff").fillWidth().fillHeight() }.frame(width: 60, height: 40).cornerRadius(16).border("#000000", 4, dash: [6, 4]) }.frame(width: 120, height: 50)"##);
    let at = |picture: &Picture, x: usize, y: usize| picture.pixels[y * picture.width + x];
    assert_eq!(at(&clipped, 60, 1), [0, 0, 255, 255]);
    assert_eq!(at(&clipped, 60, 25), [255, 136, 51, 255]);
    let black = (16..44).filter(|&x| at(&dashed, x, 1) == [0, 0, 0, 255]).count();
    let blue = (16..44).filter(|&x| at(&dashed, x, 1) == [255, 136, 51, 255]).count();
    assert!(black > 0 && blue > 0, "{black} {blue}");
}
