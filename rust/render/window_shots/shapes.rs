use super::*;

const GLASS: &str = "ZStack {}.frame(width: 80, height: 40).glass(radius: 0, tint: \"#c03020\")";

fn stage(body: &str) -> Shown {
    Shown::open(&format!("ZStack {{ {body} }}.fillWidth().fillHeight().background(\"#ffffff\").color(\"#000000\")"), 120., 80., 2.)
}

fn shot(body: &str) -> Shot {
    stage(body).shot()
}

fn glass(body: &str) -> Shot {
    stage(body).lit().shot()
}

fn clipped(content: &str, radius: u32) -> String {
    format!("ZStack {{ ZStack {{ {content} }}.frame(width: 80, height: 40).cornerRadius({radius}).clip() }}")
}

fn square(color: &str) -> String {
    format!("Rect().fill(\"{color}\").frame(width: 40, height: 40)")
}

#[test]
fn a_rounded_clip_cuts_every_kind_of_content() {
    for content in [
        "Path(\"M0 0 L80 0 L80 40 L0 40 Z\").fill(\"#2060c0\").frame(width: 80, height: 40)",
        "Rect().gradient(type: \"radial\", colors: [\"#ffff00\", \"#c03020\"]).frame(width: 80, height: 40)",
        "Rect().frame(width: 80, height: 40).border(\"#2060c0\", 6, dash: [500, 1])",
        "Text(\"🙂\").font(50).offset(x: -24)",
        "Text(\"M\").font(40).weight(.bold).offset(x: -28)",
        "Circle().fill(\"#2060c0\").frame(width: 20, height: 20).shadow(color: \"#000000\", radius: 14, x: 30, y: 10, opacity: 1)",
    ] {
        assert_ne!(shot(&clipped(content, 20)), shot(&clipped(content, 0)), "{content}");
    }
    assert_ne!(glass(&clipped(GLASS, 20)), glass(&clipped(GLASS, 0)));
    let inside = "Text(\"abc\").font(12)";
    assert_eq!(shot(&clipped(inside, 6)), shot(&clipped(inside, 0)));
}

#[test]
fn a_glass_group_is_cut_by_its_own_rounded_clip() {
    let group = |radius: u32| glass(&format!("ZStack {{ {GLASS} }}.frame(width: 80, height: 40).cornerRadius({radius}).clip().glassGroup(spacing: 4)"));
    assert_ne!(group(20), group(0));
    assert_eq!(group(20), glass(&clipped(GLASS, 20)));
}

#[test]
fn a_scaled_view_cuts_its_glass_where_its_corners_are_drawn() {
    let scaled = |radius: u32, cover: &str| glass(&format!("ZStack {{ {GLASS} }}.frame(width: 80, height: 40).cornerRadius({radius}).clip().scale(0.75) {cover}"));
    let corner = "Rect().fill(\"#ffffff\").frame(width: 4, height: 4).offset(x: -28, y: -13)";
    assert_eq!(scaled(20, ""), scaled(20, corner));
    assert_ne!(scaled(0, ""), scaled(0, corner));
}

#[test]
fn a_covered_child_does_not_show_through() {
    let (red, blue) = (square("#ff0000"), square("#0000ff"));
    let (covered, same) = (format!("{red} {blue}"), format!("{blue} {blue}"));
    let views: [fn(&str, &str) -> String; 4] = [
        |pair, _| format!("ZStack {{ {pair} }}.opacity(0.5)"),
        |pair, _| format!("ZStack {{ {pair} }}.offset(x: 5, y: 3).opacity(0.5)"),
        |pair, _| format!("ZStack {{ {pair} Text(\"🙂\") }}.opacity(0.5)"),
        |pair, top| format!("ZStack {{ ZStack {{ {pair} }}.opacity(0.5) {top} }}.rotation(20)"),
    ];
    for view in views {
        assert_eq!(shot(&view(&covered, &blue)), shot(&view(&same, &blue)), "{}", view("pair", "top"));
    }
    assert_ne!(shot(&format!("ZStack {{ {red}.opacity(0.5) {blue}.opacity(0.5) }}")), shot(&views[0](&covered, &blue)));
}

#[test]
fn a_shadow_follows_the_content_only_where_asked() {
    for view in ["Text(\"Glow\").font(24)", "ZStack { Circle().fill(\"red\").frame(width: 20, height: 20) }.frame(width: 60, height: 40)"] {
        let cast = |opacity: u32, path: &str| shot(&format!("{view}.shadow(color: \"#000000\", radius: 3, x: 0, y: 4, opacity: {opacity}{path})"));
        let shots = [shot(view), cast(1, ""), cast(1, ", path: false")];
        assert_eq!(distinct(&shots), 3, "{view}");
        assert_eq!(shots[1], cast(1, ", path: true"), "{view}");
        assert_eq!(shots[0], cast(0, ", path: false"), "{view}");
    }
}

fn inked(view: &str) -> Vec<(u32, u32)> {
    let picture = Shown::open(&format!("state level = 0.5\nZStack {{ {view} }}.frame(width: 100, height: 100).background(\"#ffffff\")"), 100., 100., 1.).shot();
    let points = (0..100).flat_map(|y| (0..100).map(move |x| (x, y)));
    points.filter(|&(x, y)| picture.rgb(x.into(), y.into()) != [255; 3]).collect()
}

#[test]
fn a_view_without_children_is_cut_by_its_own_round_clip() {
    let drawing = "Svg(\"\"\"<svg viewBox=\"0 0 10 10\"><rect width='10' height='10' fill='#ff0000'/></svg>\"\"\")";
    for view in [
        format!("{drawing}.frame(width: 60, height: 60)"),
        format!("{drawing}.padding(20).frame(width: 100, height: 100)"),
        "Text(\"M\").font(size: 100).foreground(\"#ff0000\").frame(width: 60, height: 60)".to_owned(),
    ] {
        let split = |view: &str| {
            let distance = |&(x, y): &(u32, u32)| (f64::from(x) - 49.5).hypot(f64::from(y) - 49.5);
            let points = inked(view);
            let part = |keeps: fn(f64) -> bool| points.iter().filter(|point| keeps(distance(point))).copied().collect::<Vec<_>>();
            (part(|away| away > 31.), part(|away| away < 29.))
        };
        let ((outside, inside), (cut, kept)) = (split(&view), split(&format!("{view}.cornerRadius(30).clip()")));
        assert!(!outside.is_empty() && cut.is_empty() && !kept.is_empty(), "{view}");
        assert_eq!(kept, inside, "{view}");
    }
}

#[test]
fn a_corner_radius_rounds_only_what_the_mac_rounds() {
    let divider = "Divider().frame(width: 80, height: 40)";
    for view in ["Slider(value: $level, lineWidth: 30).linear(\"accent\").frame(width: 80, height: 30)", divider, "ColorPicker(color: \"#2481cc\").frame(width: 80, height: 80)"] {
        let whole = inked(view);
        assert!(!whole.is_empty(), "{view}");
        assert_eq!(inked(&format!("{view}.cornerRadius(15).clip()")), whole, "{view}");
    }
    assert!(inked(&format!("{divider}.cornerRadius(topLeading: 15).clip()")).len() < inked(divider).len());
}

const LINE: &str = "Divider().foreground(\"#ff0000\")";

fn line(view: &str, scale: f64, is_upright: bool) -> Vec<u32> {
    let mut shown = Shown::open(&format!("ZStack(alignment: .topLeading) {{ {view} }}.frame(width: 40, height: 40).background(\"#ffffff\")"), 40., 40., scale as f32);
    let picture = shown.shot().picture;
    let (side, middle) = (picture.width(), picture.width() / 2);
    let green = |at: u32| if is_upright { picture.get_pixel(at, middle) } else { picture.get_pixel(middle, at) }.0[1];
    let inked: Vec<_> = (0..side).filter(|&at| green(at) < 250).collect();
    assert!(inked.iter().all(|&at| green(at) == 0), "{view}");
    inked
}

#[test]
fn a_line_fills_its_slot_but_a_thin_one_is_one_pixel() {
    for scale in [1, 2, 3] {
        let slot: Vec<_> = (10 * scale..11 * scale).collect();
        assert_eq!(line(&format!("VStack(spacing: 0) {{ Spacer().frame(height: 10) {LINE} }}.fillWidth()"), scale.into(), false), slot, "{scale}");
        assert_eq!(line(&format!("HStack(spacing: 0) {{ Spacer().frame(width: 10) {LINE} }}.fillHeight()"), scale.into(), true), slot, "{scale}");
    }
    for (height, scale, count) in [(0.5, 2., 1), (0.25, 2., 1), (0.33, 3., 1), (0.5, 1., 1), (0.5, 1.5, 1), (3., 2., 6), (2., 1., 2)] {
        let first = (10. * scale) as u32;
        let view = format!("VStack(spacing: 0) {{ Spacer().frame(height: 10) {LINE}.frame(height: {height}) }}.fillWidth()");
        assert_eq!(line(&view, scale, false), (first..first + count).collect::<Vec<_>>(), "{height} at {scale}");
    }
    let hairline = format!("ScrollView(.horizontal, spacing: 0) {{ Spacer().frame(width: 10, height: 40) {LINE}.frame(width: 0.2, height: 40) }}.frame(width: 40, height: 40)");
    assert_eq!(line(&hairline, 2., true), [20]);
}

#[test]
fn a_radial_gradient_stays_inside_the_corners_of_its_view() {
    for look in [".cornerRadius(22)", ".cornerRadius(topLeading: 22, bottomTrailing: 8)", ".cornerRadius(22).rotation(30)"] {
        let filled = |kind: &str| shot(&format!("Rect().frame(width: 80, height: 60).gradient(type: {kind}, colors: [\"#ff0000\", \"#ff0000\"]){look}"));
        assert_eq!(filled("\"radial\", start: [0.1, 0.1], end: [1, 1]"), filled("\"conic\""), "{look}");
    }
}

#[test]
fn a_slanted_view_is_the_same_in_every_way_to_write_its_matrix() {
    for dark in [false, true] {
        let shot = |view: &str| Shown::open(&format!("ZStack {{ {view} }}.fillWidth().fillHeight().background(.background)"), 160., 120., 1.).dark(dark).shot();
        let turned = |view: &str, matrix: &str| shot(&format!("{view}.transform(matrix: [{matrix}])"));
        for view in [
            "Text(\"Loom\").font(24).foreground(.text)",
            "Rect().frame(width: 60, height: 40).gradient(colors: [.accent, .red]).border(.text, width: 3)",
            "Rect().fill(.accent).frame(width: 60, height: 40).shadow(radius: 6, y: 8)",
            "Path(\"M0 0 L60 20 L0 40 Z\").frame(width: 60, height: 40).fill(.accent)",
        ] {
            let (base, tilted) = (shot(view), turned(view, "1, 0, 0.5, 1, 0, 0"));
            assert_eq!(base, turned(view, "1, 0, 0, 1, 0, 0"), "{view}");
            assert_eq!(tilted, turned(view, "1, 0, 0, 0, 0.5, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1"), "{view}");
            assert_eq!(distinct(&[base, tilted, turned(view, "1, 0, -0.5, 1, 0, 0")]), 3, "{view}");
        }
        let text = "Text(\"Loom\").font(24).foreground(.text)";
        assert_eq!(shot(&format!("{text}.keyframes(matrix: [[2, 0, 0, 1, 0, 0], [2, 0, 0, 1, 0, 0]], duration: 1).scrub(by: 0.5)")), turned(text, "2, 0, 0, 1, 0, 0"));
        let over = |look: &str| shot(&format!("Rect().fill(.red).frame(width: 60, height: 60)\nRect().fill(.accent).frame(width: 30, height: 40).cornerRadius(10).blend(\"multiply\"){look}"));
        assert_eq!(over(".transform(matrix: [2, 0, 0, 1, 0, 0])"), over(".scale(x: 2, y: 1)"));
        let moved = "ZStack { Rect().fill(.accent).frame(width: 40, height: 40).transform(matrix: [1, 0, 0, 1, 50, 0]) }.frame(width: 40, height: 40)";
        assert_eq!(shot(&format!("{moved}.clip()")), shot("ZStack {}"));
        assert_ne!(shot(moved), shot("ZStack {}"));
    }
}

#[test]
fn a_turned_control_with_a_path_keeps_its_plate_with_and_without_glass() {
    let control = "ZStack { Segments(titles: [\"One\", \"Two\"], selected: 0).pathData(\"M0 0 L200 0 L200 40 Z\").rotation(10) }";
    assert_eq!(glass(control), shot(control));
}

#[test]
fn a_mask_of_two_closed_paths_leaves_a_hole_under_the_even_odd_rule() {
    let view = |hole: &str, rule: &str| {
        let source = format!("ZStack {{ Rect().fill(\"#ff0000\").frame(width: 80, height: 48).mask(path: \"M0 0 H80 V48 H0 Z {hole}\"{rule}) }}.frame(width: 80, height: 48).background(\"#ffffff\")");
        Shown::open(&source, 80., 48., 2.).shot()
    };
    let bars = "ZStack(alignment: .topLeading) { Rect().fill(\"#ff0000\").frame(width: 80, height: 48); Rect().fill(\"#ffffff\").frame(width: 40, height: 20).offset(x: 20, y: 12) }.frame(width: 80, height: 48)";
    let rule = ", fillRule: \"evenOdd\"";
    let square = "M20 12 H60 V32 H20 Z";
    assert_eq!(view(square, rule), Shown::open(bars, 80., 48., 2.).shot());
    assert_eq!(view(square, ""), view("", ""));
    let triangle = view("M12 8 H68 L40 40 Z", rule);
    for ([x, y], inside) in [([40., 12.], true), ([40., 34.], true), ([20., 12.], true), ([20., 34.], false), ([60., 34.], false), ([40., 44.], false), ([4., 4.], false)] {
        assert_eq!(triangle.rgb(x, y), if inside { [255; 3] } else { [255, 0, 0] }, "{x} {y}");
    }
}
