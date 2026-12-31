use super::*;

const SQUARE: &str = "Rect().fill(\"#FF0000\").frame(width: 60, height: 40)";
const BLUE: &str = "Rect().fill(\"#0000FF\").frame(width: 60, height: 40)";
const TINT: &str = ".colorEffect(\"tint\", \"#0000FF\")";

fn open(body: &str) -> Shown {
    open_at(body, 0.)
}

fn open_at(body: &str, now: f64) -> Shown {
    Shown::open_at(&format!("ZStack {{ {body} }}.fillWidth().fillHeight().background(\"#ffffff\").color(\"#000000\")"), [160., 100.], 2., now)
}

fn shot(body: &str) -> Shot {
    open(body).shot()
}

#[test]
fn color_effects_recolor_the_whole_view() {
    assert_eq!(shot(&format!("{SQUARE}.colorEffect(\"grayscale\", 1)")), shot(&SQUARE.replace("#FF0000", "#363636")));
    assert_eq!(shot(&format!("{SQUARE}{TINT}")), shot(BLUE));
    let pair = |square: &str| format!("VStack(spacing: 0) {{ {square} {square} }}");
    assert_eq!(shot(&format!("{}.shader(\"tint\", args: [\"#0000FF\"])", pair(SQUARE))), shot(&pair(BLUE)));
    assert_eq!(shot(&format!("{SQUARE}{TINT}.shadow(radius: 6)")), shot(&format!("{BLUE}.shadow(radius: 6)")));
}

#[test]
fn a_shadow_takes_the_shape_of_the_effect() {
    let plain = |square: &str, effect: &str| format!("HStack {{ {square} }}.frame(width: 100, height: 60){effect}");
    let view = |square: &str, effect: &str, path: bool| shot(&format!("{}.shadow(color: \"#000000\", radius: 4, x: 0, y: 12, opacity: 1, path: {path})", plain(square, effect)));
    for path in [false, true] {
        assert_eq!(view(SQUARE, TINT, path), view(BLUE, "", path), "{path}");
    }
    assert_ne!(view(SQUARE, TINT, false), view(SQUARE, TINT, true));
    for effect in [".distortionEffect(\"wave\", 6, 40, 2)", ".layerEffect(\"glow\", \"#0000FF\", 8, 1)", ".alphaMorphology(radius: 4, color: \"#0000FF\")"] {
        let shown = view(SQUARE, effect, false);
        for other in [view(SQUARE, effect, true), view(SQUARE, "", false), shot(&plain(SQUARE, effect))] {
            assert_ne!(shown, other, "{effect}");
        }
    }
}

#[test]
fn every_effect_changes_its_content() {
    let shot = |effect: &str| shot(&format!("VStack {{ Text(\"Name\").font(20) Circle().fill(\"red\").frame(width: 20, height: 20) }}.frame(width: 100, height: 60){effect}"));
    let effects = [
        "", ".colorEffect(\"grayscale\", 1)", ".colorEffect(\"tint\", \"#00FF00\", 0.5)", ".colorEffect(\"noise\", 0.9)", ".distortionEffect(\"wave\", 6, 40, 2)",
        ".layerEffect(\"pixellate\", 8)", ".layerEffect(\"mosaic\", [5, 3], 0.08)", ".layerEffect(\"glow\", \"#0000FF\", 8, 1)",
    ];
    assert_eq!(distinct(&effects.map(shot)), effects.len());
    for effect in [".shader(\"identity\")", ".colorEffect(\"grayscale\", 0)", ".layerEffect(\"identity\", passes: [])"] {
        assert_eq!(shot(""), shot(effect), "{effect}");
    }
}

#[test]
fn blur_passes_run_after_the_effect() {
    let view = |square: &str| format!("HStack {{ {square} }}.frame(width: 100, height: 60)");
    let blurred = |view: &str, pass: &str, effect: &str| shot(&format!("{view}.layerEffect({effect}, passes: [[{pass}]])"));
    let same = "\"identity\"";
    assert_eq!(blurred(&view(SQUARE), "\"blur\": 4", "\"tint\", \"#0000FF\""), blurred(&view(BLUE), "\"blur\": 4", same));
    for pass in ["\"blur\": [6, 3], \"edge\": \"extend\"", "\"blur\": 6, \"within\": [0, 10, 60, 5]"] {
        assert_eq!(blurred(SQUARE, pass, same), shot(SQUARE), "{pass}");
    }
    let passes = ["\"blur\": 4", "\"blur\": [4, 0]", "\"blur\": [0, 4]", "\"blur\": 4, \"within\": [0, 0, 60, 60]"];
    let shots: Vec<_> = passes.iter().map(|pass| blurred(&view(SQUARE), pass, same)).chain([shot(&view(SQUARE))]).collect();
    assert_eq!(distinct(&shots), 5);
}

#[test]
fn an_effect_stays_inside_its_clip() {
    let half = |square: &str, effect: &str| shot(&format!("HStack(spacing: 0) {{ {square}{effect} }}.frame(width: 30, height: 40, alignment: \"leading\").clip()"));
    assert_eq!(half(SQUARE, TINT), half(BLUE, ""));
    assert_ne!(half(SQUARE, ""), half(SQUARE, ".distortionEffect(\"wave\", 6, 40, 2)"));
}

#[test]
fn a_turned_view_keeps_its_effect() {
    let label = format!("HStack {{ Text(\"Turned\").font(24) {SQUARE} }}");
    for turn in [".rotation(20)", ".rotation(180)", ".scale(x: -1, y: 1)"] {
        for effect in [TINT, ".layerEffect(\"pixellate\", 8)", ".alphaMorphology(radius: 2, color: \"#0000FF\")"] {
            let shown = shot(&format!("{label}{effect}{turn}"));
            assert_ne!(shown, shot(&format!("{label}{effect}")), "{effect}{turn}");
            assert_ne!(shown, shot(&format!("{label}{turn}")), "{effect}{turn}");
        }
    }
}

#[test]
fn only_a_moving_effect_asks_for_frames() {
    for (effect, moves) in [("grayscale", false), ("tint", false), ("pixellate", false), ("glow", false), ("shimmer", true), ("noise", true), ("wave", true), ("ripple", true), ("scatter", true)] {
        let view = |animated: bool| open(&format!("{SQUARE}.shader(\"{effect}\", animated: {animated})"));
        assert!(!view(false).moves(0.), "{effect}");
        let mut moving = view(true);
        assert_eq!(moving.moves(0.), moves, "{effect}");
        moving.surface.reduces_motion = true;
        assert!(!moving.moves(1.), "{effect}");
    }
}

fn check(shown: &mut Shown, times: &[(f64, bool)]) {
    for &(now, moves) in times {
        assert_eq!(shown.moves(now), moves, "{now}");
    }
}

#[test]
fn a_mosaic_or_a_scatter_stops_when_its_last_part_is_done() {
    let mut mosaic = open_at(&format!("{SQUARE}.layerEffect(\"mosaic\", [2, 1], 0.1, textures: [[\"values\": [0, 0.5], \"width\": 2, \"height\": 1]], animated: true)"), 3.);
    check(&mut mosaic, &[(3., true), (3.6, true), (3.8, false)]);
    let wide = "let starts = map(range(300), i => i == 299 ? 0.5 : 0)";
    let mut wide = Shown::open_at(&format!("{wide}\n{SQUARE}.layerEffect(\"mosaic\", [300, 1], 0.1, textures: [[\"values\": starts, \"width\": 300, \"height\": 1]], animated: true)"), [160., 100.], 1., 1.);
    check(&mut wide, &[(1., true), (1.6, true), (1.8, false)]);
    let scatter = |animated: bool| open_at(&format!("{SQUARE}.layerEffect(\"scatter\", [4], [0.5], [1, 0], [40], null, [0.2, 0.3], animated: {animated})"), 3.);
    check(&mut scatter(true), &[(3., true), (3.5, true), (3.9, false)]);
    assert_eq!(scatter(false).shot(), shot(SQUARE));
}

fn clocked(state: &str, seconds: f64, animated: &str) -> Shown {
    Shown::open_at(&format!("{state}\non speed(value) {{ speed = value }}\non move(on) {{ moving = on }}\n{SQUARE}.layerEffect(\"mosaic\", [2, 1], {seconds}, animated: {animated}, clock: [\"speed\": speed])"), [160., 100.], 1., 10.)
}

#[test]
fn the_clock_of_an_effect_governs_when_a_mosaic_is_done() {
    let mut stage = clocked("state moving = true\nstate speed = 0.0", 0.25, "moving");
    check(&mut stage, &[(10., false), (12., false)]);
    stage.send_at(20., "speed", &[StateInput::Double(2.)]);
    check(&mut stage, &[(20., true), (20.0625, true)]);
    stage.send_at(20.125, "speed", &[StateInput::Double(0.5)]);
    check(&mut stage, &[(20.125, true), (20.1875, true)]);
    stage.send_at(21., "move", &[StateInput::Bool(false)]);
    check(&mut stage, &[(21., false)]);
    stage.send_at(30., "move", &[StateInput::Bool(true)]);
    check(&mut stage, &[(30., true)]);
    stage.send_at(30.0625, "speed", &[StateInput::Double(4.)]);
    check(&mut stage, &[(30.0625, true), (30.09375, true), (30.125, false)]);
}

#[test]
fn the_clock_of_a_mosaic_can_run_in_reverse_after_its_last_cell_is_sharp() {
    let mut stage = clocked("state moving = true\nstate speed = 4.0", 0.125, "true");
    check(&mut stage, &[(10., true), (10.0625, false)]);
    stage.send_at(10.125, "speed", &[StateInput::Double(-4.)]);
    check(&mut stage, &[(10.125, true), (10.1875, true), (10.25, true), (10.3125, false)]);
}

#[test]
fn effects_tween_their_arguments_and_blur_passes() {
    for effect in ["colorEffect(\"grayscale\", 1 - k, animatesArgs: true)", "layerEffect(\"identity\", passes: [[\"blur\": k * 8]])"] {
        let mut stage = Shown::open(&format!("state k = 0.0\non turn() {{ k = 1 }}\n{SQUARE}.{effect}.animation(duration: 1, curve: \"linear\")"), 160., 100., 1.);
        check(&mut stage, &[(0., false)]);
        stage.at(1.).send("turn", &[]);
        check(&mut stage, &[(1., true), (1.5, true), (2.1, false)]);
    }
}

#[test]
fn a_variable_blur_uses_its_tint_only_with_glass() {
    let draw = |modifiers: &str| {
        let bars = format!("HStack(spacing: 4) {{ {} }}", "Rect().fill(\"#00aa00\").frame(width: 4, height: 100)\n".repeat(40));
        let source = format!("ZStack {{ {bars}; Segments(titles: [\"One\", \"Two\"], selected: 0){modifiers} }}.fillWidth().fillHeight().background(\"#ffffff\")");
        Shown::open(&source, 320., 100., 1.)
    };
    let [blur, tinted] = ["", ", tint: \"#5d8ce8\""].map(|tint| format!(".backdrop(material: \"variableBlur\", blur: 8, fade: \"top\"{tint})"));
    for turn in ["", ".rotation(10)"] {
        let [mut blur, mut tinted] = [&blur, &tinted].map(|look| draw(&format!("{look}{turn}")));
        let soft = blur.shot();
        assert_eq!(tinted.shot(), soft, "{turn}");
        assert_eq!(soft == draw(turn).shot(), !turn.is_empty(), "{turn}");
        assert_ne!(tinted.lit().shot(), blur.lit().shot(), "{turn}");
        tinted.surface.flat_glass = true;
        assert_eq!(tinted.at(0.).shot(), soft, "{turn}");
    }
}
