use super::*;

const SHADES: &str = "<defs><linearGradient id='across'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient>
    <linearGradient id='clear'><stop stop-color='red' stop-opacity='0'/><stop offset='1' stop-color='red'/></linearGradient>
    <radialGradient id='round'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></radialGradient>
    <clipPath id='box'><rect x='10' y='10' width='80' height='80'/></clipPath>
    <clipPath id='circle'><circle cx='50' cy='50' r='40'/></clipPath>
    <clipPath id='half'><rect width='50' height='100'/></clipPath>
    <clipPath id='halfCircle' clip-path='url(#half)'><circle cx='50' cy='50' r='40'/></clipPath>
    <clipPath id='circleHalf' clip-path='url(#circle)'><rect width='50' height='100'/></clipPath></defs>";
const SIDES: &str = "<rect width='50' height='100' fill='red'/><rect x='50' width='50' height='100' fill='red'/>";
const ROWS: &str = "<rect width='100' height='50' fill='red'/><rect y='50' width='100' height='50' fill='red'/>";

fn placed(body: &str, width: u32, height: u32, modifiers: &str) -> Shot {
    let svg = format!("<svg viewBox='0 0 100 100' preserveAspectRatio='none'>{SHADES}{body}</svg>");
    Shown::open(&format!("ZStack {{ Svg(\"\"\"{svg}\"\"\").frame(width: {width}, height: {height}){modifiers} }}.frame(width: 200, height: 100)"), 200., 100., 2.).shot()
}

fn shot(body: &str) -> Shot {
    placed(body, 100, 100, "")
}

fn render(source: &str) -> Shot {
    Shown::open(source, 100., 100., 2.).shot()
}

fn drawing(body: &str) -> Shot {
    render(&format!("Svg(\"\"\"<svg viewBox=\"0 0 100 100\">{body}</svg>\"\"\").frame(width: 100, height: 100)"))
}

#[test]
fn a_blur_reaches_into_the_frame_from_outside() {
    let wide = "<rect x='-80' y='-80' width='260' height='260' fill='red'";
    assert_eq!(shot(&format!("<g filter='blur(6px)'>{wide} filter='blur(8px)'/></g>")), shot(&format!("{wide}/>")));
    assert_eq!(shot(&format!("{wide} filter='blur(8px)'/>")), shot(&format!("{wide}/>")));
    let near = "<rect x='20' y='20' width='60' height='60' fill='red'";
    assert_ne!(shot(&format!("{near} filter='blur(8px)'/>")), shot(&format!("{near}/>")));
}

#[test]
fn a_tinted_translucent_gradient_keeps_its_alpha_through_a_clip() {
    let tinted = |shade: &str| placed(&format!("<rect width='100' height='100' fill='url(#{shade})' clip-path='url(#circle)'/>"), 100, 100, ".tint(\"red\")");
    assert_ne!(tinted("clear"), tinted("across"));
}

#[test]
fn a_clipped_group_keeps_the_outline_of_its_clip() {
    let clipped = |clip: &str, shapes: &str| shot(&format!("<g clip-path='url(#{clip})'>{shapes}</g>"));
    let round = clipped("circle", SIDES);
    assert_eq!(round, clipped("circle", ROWS));
    assert_ne!(round, clipped("box", SIDES));
    let cut = clipped("halfCircle", ROWS);
    assert_eq!(cut, clipped("circleHalf", ROWS));
    assert_ne!(cut, clipped("circle", ROWS));
    assert_ne!(cut, clipped("half", ROWS));
}

#[test]
fn a_clip_cannot_fill_a_hole_in_its_source_path() {
    let hole = "<path d='M0 0 H100 V100 H0 Z M5 5 H95 V95 H5 Z' fill-rule='evenodd' fill='red' clip-path='url(#circle)'/>";
    assert_eq!(shot(hole), shot(""));
}

#[test]
fn overlapping_shapes_fade_together() {
    let two = "<rect width='60' height='100' fill='red'/><rect x='40' width='60' height='100' fill='red'/>";
    let faded = |shapes: &str| shot(&format!("<g opacity='.5'>{shapes}</g>"));
    assert_eq!(faded(two), faded(&format!("{two}<rect x='20' width='60' height='100' fill='red'/>")));
    assert_ne!(faded(two), shot(two));
}

#[test]
fn a_stretched_stroke_matches_the_stretched_outline() {
    let wide = |body: &str| placed(body, 200, 50, "");
    assert_eq!(wide("<path d='M50 0 V100' stroke='red' stroke-width='10'/>"), wide("<path d='M45 0 H55 V100 H45 Z' fill='red'/>"));
}

#[test]
fn a_drawing_stays_inside_its_frame_and_its_turned_frame() {
    let same = "<defs><radialGradient id='same' gradientUnits='userSpaceOnUse' cx='50' cy='50' r='100'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></radialGradient></defs>";
    let turned = |rect: &str| placed(&format!("{same}<rect {rect} fill='url(#same)'/>"), 100, 100, ".rotation(90)");
    assert_eq!(turned("width='100' height='100'"), turned("x='-50' y='-50' width='200' height='200'"));
    assert_eq!(shot("<rect x='-20' width='140' height='100' fill='red'/>"), shot("<rect width='100' height='100' fill='red'/>"));
}

#[test]
fn the_trim_cap_and_join_of_a_view_override_those_of_the_drawing() {
    let full = "<path d='M10 50 H90' stroke='red' stroke-width='8' fill='none'/>";
    let half = "<path d='M10 50 H50' stroke='red' stroke-width='8' stroke-linecap='round' fill='none'/>";
    assert_ne!(shot(full), shot(half));
    assert_eq!(placed(full, 100, 100, ".stroke(start: 0, end: 0.5).lineCap(\"round\")"), shot(half));
    let path = "<path d='M10 85 L50 15 L90 85' stroke='red' stroke-width='10' fill='none'/>";
    let bevel = path.replace("fill=", "stroke-linejoin='bevel' fill=");
    assert_ne!(placed(path, 100, 50, ""), placed(&bevel, 100, 50, ""));
    assert_eq!(placed(path, 100, 50, ".lineJoin(\"bevel\")"), placed(&bevel, 100, 50, ""));
}

#[test]
fn a_kept_drawing_follows_its_place_color_size_and_content() {
    let curves: Vec<_> = (0..8).map(|at| format!("C{} {} {} {} {} {}", at * 9, 90 - at * 7, 30 + at * 5, at * 8, 20 + at * 9, 80 - at * 9)).collect();
    let curves = curves.join(" ");
    for shape in [
        "<path d='M5 5 H80 V60 Z' fill='currentColor' stroke='#0000ff' stroke-width='3'/>".to_owned(),
        format!("<g transform='rotate(9)'><path d='M5 5 {curves} Z' fill='currentColor' fill-rule='evenodd' stroke='#00ff00' stroke-width='2'/></g>"),
    ] {
        let source = |step: u32| {
            let svg = |body: &str| format!("Svg(\"\"\"<svg viewBox=\"0 0 100 100\">{body}</svg>\"\"\")");
            let look = ".color(step >= 2 ? \"red\" : \"text\").frame(width: step >= 3 ? 61 : 40, height: step >= 3 ? 61 : 40).offset(x: step >= 1 ? 7.3 : 2, y: step >= 1 ? 3.7 : 2)";
            format!(
                "state step = {step}\non next() {{ step = step + 1 }}\nZStack(alignment: .topLeading) {{\nif step >= 4 {{ {}{look} }} else {{ {}{look} }}\n}}.frame(width: 100, height: 100).background(\"#888888\")",
                svg("<path d='M50 5 L90 90 L10 90 Z' fill='currentColor'/>"),
                svg(&shape)
            )
        };
        let mut kept = Shown::open(&source(0), 100., 100., 2.);
        let mut shots = Vec::new();
        for step in 0..=4 {
            for _ in 0..3 {
                kept.at(f64::from(step));
                kept.shot();
            }
            let fresh = render(&source(step));
            assert_eq!(kept.shot(), fresh, "{step}");
            shots.push(fresh);
            kept.send("next", &[]);
        }
        assert_eq!(distinct(&shots), 5);
    }
}

#[test]
fn a_quadratic_curve_after_a_close_starts_at_the_start_of_the_subpath() {
    let path = |data: &str| drawing(&format!("<path d='{data}' fill='#ff0000'/>"));
    let implicit = path("M20 10 L80 10 L80 50 Z Q50 90 20 90 Z");
    assert_eq!(implicit, path("M20 10 L80 10 L80 50 Z M20 10 Q50 90 20 90 Z"));
    assert_ne!(implicit, path("M20 10 L80 10 L80 50 Z"));
}

fn doubled(group: &str, attributes: &str, width: u32) -> String {
    let path = format!("<path d='M10 25 H40' stroke='#ff0000' stroke-width='{width}' fill='none' {attributes}/>");
    format!("Svg(\"\"\"<svg viewBox=\"0 0 50 50\"><g {group}>{path}{path}</g></svg>\"\"\")")
}

#[test]
fn a_view_dashes_the_strokes_of_its_drawing() {
    for group in ["", "opacity='0.5'"] {
        let line = |attributes: &str, modifiers: &str, side: u32| {
            let svg = doubled(group, attributes, 6);
            render(&format!("ZStack {{ {svg}{modifiers}.frame(width: {side}, height: {side}).scale({}) }}.frame(width: 100, height: 100)", 100 / side))
        };
        let shots = [line("", "", 100), line("stroke-dasharray='6 4'", "", 100), line("stroke-dasharray='3 4 6 4 6 4 6 4'", "", 100), line("", ".dash([6, 4])", 100)];
        assert_eq!(distinct(&shots), 4, "{group}");
        let [_, dashed, moved, _] = shots;
        assert_eq!(line("", ".dash([12, 8])", 100), dashed, "{group}");
        assert_eq!(line("", ".dash([6, 4])", 50), dashed, "{group}");
        assert_eq!(line("stroke-dasharray='2 1' stroke-dashoffset='1'", ".dash([12, 8])", 100), dashed, "{group}");
        assert_eq!(line("", ".dash([\"pattern\": [12, 8], \"phase\": 6])", 100), moved, "{group}");
    }
}

#[test]
fn stroke_keyframes_run_along_the_strokes_of_a_drawing() {
    for group in ["", "opacity='0.5'"] {
        let line = |attributes: &str, modifiers: &str, tracks: &str, width: u32| {
            let frames = if tracks.is_empty() { String::new() } else { format!(".keyframes({tracks}, duration: 1, curve: \"linear\").scrub(by: 0.5)") };
            render(&format!("{}{modifiers}{frames}.frame(width: 100, height: 100)", doubled(group, attributes, width)))
        };
        let trimmed = line("", ".stroke(start: 0.25, end: 0.75)", "", 6);
        let moved = line("", ".dash([\"pattern\": [12, 8], \"phase\": 6])", "", 6);
        assert_eq!(line("", "", "strokeStart: [0, 0.5], strokeEnd: [0.5, 1]", 6), trimmed, "{group}");
        assert_eq!(line("", ".stroke(start: 0.25, end: 1)", "strokeEnd: [0.5, 1]", 6), trimmed, "{group}");
        assert_eq!(line("", ".dash([12, 8])", "lineDashPhase: [0, 12]", 6), moved, "{group}");
        assert_eq!(line("stroke-dasharray='6 4' stroke-dashoffset='1'", "", "lineDashPhase: [0, 12]", 6), moved, "{group}");
        assert_eq!(line("", "", "lineWidth: [2, 6]", 6), line("", "", "", 2), "{group}");
        assert_eq!(line("", ".border(\"#0000ff\", 8)", "lineWidth: [2, 6]", 6), line("", ".border(\"#0000ff\", 8)", "", 2), "{group}");
        assert_eq!(line("", "", "lineWidth: [0, 0]", 6), line("", ".stroke(end: 0)", "", 6), "{group}");
    }
    let rails = |width: u32, modifiers: &str| {
        let lines: String = [20, 30].iter().map(|y| format!("<path d='M10 {y} H40' stroke='#ff0000' stroke-width='{width}' fill='none'/>")).collect();
        render(&format!("Svg(\"\"\"<svg viewBox=\"0 0 50 50\"><g opacity='0.5'>{lines}</g></svg>\"\"\"){modifiers}.frame(width: 100, height: 100)"))
    };
    assert_eq!(rails(2, ".keyframes(lineWidth: [28, 28], duration: 1).scrub(by: 0)"), rails(14, ""));
}

#[test]
fn drawings_with_other_dashes_do_not_share_a_picture() {
    let svg = doubled("opacity=\"0.5\"", "", 6);
    let dashed = |dash: &str, side: u32| format!("{svg}.dash([{dash}]).frame(width: {side}, height: {side})");
    let (short, long) = (dashed("3, 2", 48), dashed("6, 4", 48));
    let grown = format!("ZStack {{ {}.scale(2) }}.frame(width: 48, height: 48)", dashed("3, 2", 24));
    let pair = |left: &str, right: &str| render(&format!("HStack(spacing: 0) {{\n{left}\n{right}\n}}.frame(width: 100, height: 100)"));
    assert_ne!(pair(&short, &long), pair(&short, &short));
    assert_eq!(pair(&short, &grown), pair(&short, &long));
}

#[test]
fn an_empty_clip_path_hides_what_it_clips() {
    let kept = "<rect x='60' y='60' width='20' height='20' fill='#0000ff'/>";
    let expected = drawing(kept);
    let red = "<rect width='40' height='40' fill='#ff0000'/>";
    for units in ["userSpaceOnUse", "objectBoundingBox"] {
        let empty = format!("<defs><clipPath id='c' clipPathUnits='{units}'></clipPath></defs>");
        assert_eq!(drawing(&format!("{empty}<rect width='40' height='40' fill='#ff0000' clip-path='url(#c)'/>{kept}")), expected);
        assert_eq!(drawing(&format!("{empty}<g clip-path='url(#c)'>{red}<circle cx='30' cy='30' r='20'/></g>{kept}")), expected);
    }
    let round = "<defs><clipPath id='c'></clipPath><clipPath id='r'><circle cx='20' cy='20' r='15'/></clipPath></defs>";
    assert_eq!(drawing(&format!("{round}<g clip-path='url(#r)'><rect width='40' height='40' fill='#ff0000' clip-path='url(#c)'/></g>{kept}")), expected);
    assert_eq!(drawing(&format!("{round}<g clip-path='url(#r)'><g clip-path='url(#c)'>{red}</g></g>{kept}")), expected);
    assert_ne!(drawing(&format!("{red}{kept}")), expected);
}

#[test]
fn an_empty_group_with_an_empty_clip_keeps_the_round_edge() {
    let clips = "<defs><g id='e'></g><clipPath id='c'></clipPath><clipPath id='r'><circle cx='50' cy='50' r='40'/></clipPath></defs>";
    let filled = "<rect width='100' height='100' fill='#0000ff'/>";
    let round = drawing(&format!("{clips}<g clip-path='url(#r)'>{filled}</g>"));
    assert_eq!(drawing(&format!("{clips}<g clip-path='url(#r)'><use href='#e' clip-path='url(#c)'/>{filled}</g>")), round);
    assert_ne!(drawing("<rect x='10' y='10' width='80' height='80' fill='#0000ff'/>"), round);
}

#[test]
fn a_curved_path_fills_its_frame() {
    let drawn = |mode: &str| render(&format!("ZStack {{ Path(\"M0 0 Q50 100 100 0 Z\").fill(.red){mode}.frame(width: 100, height: 50) }}"));
    assert_eq!(drawn(""), drawn(".contentMode(\"original\")"));
}

const TRACED: &str = r##"
    state shift = 0
    state wide = 40
    state thick = 2
    state tint = "#3366cc"
    on change(shifted, widened, thickened, tinted) { shift = shifted; wide = widened; thick = thickened; tint = tinted }
    let bars = join(map(range(20), i => "M\(i * 5 + 3) 4v\(6 + i % 7)"), "")
    ZStack(alignment: .topLeading) {
        Path(bars).contentMode("original").border(tint, thick).lineCap("round").frame(width: 120, height: 20).id("whole")
        ZStack(alignment: .topLeading) {
            Path(bars).contentMode("original").border("#cc3333", thick).lineCap("round").frame(width: 120, height: 20)
        }.frame(width: wide, height: 20).clip()
        Path(bars + "z").fill(tint).border("#22aa55", 1).frame(width: 100 + wide, height: 40).offset(x: shift, y: 30).opacity(0.8).id("filled")
        Path(bars).border("#884400", 2, dash: [3, 2]).frame(width: 90, height: 30).offset(x: 10, y: 90)
    }.frame(width: 200, height: 160)"##;

#[test]
fn a_kept_path_follows_its_place_size_and_style() {
    let fresh = |values: &[StateInput<'_>]| {
        let mut shown = Shown::open(TRACED, 200., 160., 1.);
        shown.send("change", values);
        shown.at(0.).shot()
    };
    let start = [StateInput::Double(0.), StateInput::Int(40), StateInput::Int(2), StateInput::Text("#3366cc")];
    let mut kept = Shown::open(TRACED, 200., 160., 1.);
    let mut earlier = kept.at(0.1).shot();
    assert_eq!(kept.at(0.2).shot(), earlier);
    assert_eq!(fresh(&start), earlier);
    let changes = [StateInput::Double(12.5), StateInput::Int(71), StateInput::Int(4), StateInput::Text("#aa00aa")];
    let mut values = start;
    for (at, change) in changes.into_iter().enumerate() {
        values[at] = change;
        kept.send("change", &values);
        kept.at(0.3).shot();
        let shot = kept.at(0.4).shot();
        assert_eq!(shot, fresh(&values), "{at}");
        assert_ne!(shot, earlier, "{at}");
        earlier = shot;
    }
    Shown::open("Rect().fill(\"#ff0000\").frame(width: 20, height: 20)", 200., 160., 1.).shot();
    assert_eq!(kept.at(0.5).shot(), earlier);
}

#[test]
fn a_compound_cutout_keeps_its_coverage() {
    const SWATCH: &str = "<circle cx='5' cy='5' r='3' fill='url(#round)'/>";
    let shades = "<defs><radialGradient id='round'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></radialGradient></defs>";
    let shot = |body: &str| {
        let svg = format!("<svg viewBox='0 0 100 100' preserveAspectRatio='none'>{shades}{body}{SWATCH}</svg>");
        Shown::open(&format!("ZStack {{ Svg(\"\"\"{svg}\"\"\").frame(width: 100, height: 100) }}.frame(width: 200, height: 100)"), 200., 100., 1.).shot()
    };
    for (rule, hole) in [("evenodd", "M32 32 H68 V68 H32 Z"), ("nonzero", "M32 32 V68 H68 V32 Z")] {
        let ring = format!("M10.25 10.25 H89.75 V89.75 H10.25 Z {hole}");
        let clip = format!("<defs><clipPath id='ring'><path d='{ring}' clip-rule='{rule}'/></clipPath></defs>");
        let cut = |x: &str, width: &str| shot(&format!("{clip}<rect x='{x}' y='10.25' width='{width}' height='79.5' fill='red' clip-path='url(#ring)'/>"));
        let expected = shot(&format!("<path d='{ring}' fill-rule='{rule}' fill='red'/>"));
        assert_eq!(cut("10.25", "79.5").differs(&expected), 0, "{rule}");
        let partial = cut("50", "39.75");
        assert_ne!(partial, expected, "{rule}");
        assert_ne!(partial, shot(""), "{rule}");
    }
}
