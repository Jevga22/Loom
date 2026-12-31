use super::*;

const HINT: &str = "Rect().fill(\"#33cc66\").frame(width: 80, height: 10)";
const BOX: &str = "Rect().fill(\"#cc6633\").frame(width: 40, height: 24)";
const TEXT: &str = "Text(\"Ab12\").font(size: 15).color(\"#ffffff\")";
const GONE: &str = ".transition(\"|fade/0.4/linear\")";

fn open(body: &str) -> Shown {
    Shown::open(&format!("state step = 0\nstate here = true\non go() {{ step = 1 }}\non hide() {{ here = false }}\nZStack {{\n{body}\n}}.frame(width: 160, height: 80).background(\"#242424\")"), 160., 80., 2.)
}

fn played(body: &str, leaves: bool) -> [Shot; 3] {
    let mut shown = open(body);
    shown.shots(&[0., 1.]);
    shown.send("go", &[]).shot();
    shown.at(1.1).shot();
    if leaves {
        shown.send("hide", &[]).shot();
    }
    [1.2, 1.4, 3.].map(|now| shown.at(now).shot())
}

fn fades(view: &str, slack: u8) {
    let leaving = played(&format!("if here {{ {view}{GONE} }}\n{HINT}.offset(y: 37)"), true);
    for (at, opacity) in [(0, 0.75), (1, 0.25)] {
        let stays = &played(&format!("{view}.opacity({opacity})\n{HINT}.offset(y: 37)"), false)[at];
        let apart = leaving[at].differs(stays);
        assert!(apart <= slack, "{view} at {opacity}: {apart}");
    }
    assert!(leaving[0].differs(&leaving[1]) > 20, "{view}");
    assert_eq!(leaving[2], played(&format!("{HINT}.offset(y: 37)"), false)[2], "{view}");
}

#[test]
fn a_text_goes_on_moving_while_its_view_leaves() {
    for motion in [".offset(y: step > 0 ? 14 : 0).animation(0.5)", ".scale(step > 0 ? 0.6 : 1).animation(0.5)"] {
        fades(&format!("VStack(spacing: 2) {{ {TEXT}{motion}\n{HINT} }}"), 3);
    }
}

#[test]
fn a_mask_goes_on_moving_while_its_view_leaves() {
    let spot = "Circle().fill(\"#ffffff\").frame(width: 20, height: 20)";
    let view = |part: &str| format!("Rect().fill(\"#cc6633\").frame(width: 60, height: 34).mask {{ {spot}{part} }}");
    let frames = ".keyframes(x: [-20, 20], duration: 1, repeat: true, curve: \"linear\")";
    fades(&format!("VStack(spacing: 2) {{ {}\n{HINT} }}", view(frames)), 3);
    fades(&format!("VStack(spacing: 2) {{ {}{frames}\n{HINT} }}", view("")), 3);
}

#[test]
fn the_light_over_a_text_goes_on_while_its_view_leaves() {
    let light = "Text(\"Thinking about it\").font(size: 15).color(\"#ffffff\").mask(\"shimmer\")";
    for view in [
        format!("VStack {{ {light} }}"),
        format!("VStack {{ {HINT}\n{light}\n{HINT} }}"),
        format!("VStack {{ {light}\n{HINT}\n{light} }}"),
        format!("VStack {{ {} }}", light.replace(".mask", ".opacity(0.6).mask")),
        format!("ZStack {{ {light} }}.frame(width: 110, height: 30).background(\"#003399\").cornerRadius(12).clip()"),
    ] {
        fades(&view, 3);
    }
}

#[test]
fn a_view_with_its_own_blend_leaves_with_it() {
    let back = "Rect().fill(\"#3388ff\").frame(width: 140, height: 60)";
    for (view, own) in [
        (format!("ZStack {{ {BOX} }}.blend(\"screen\")"), 0.5),
        (format!("ZStack {{ {BOX}.blend(\"screen\") }}"), 1.),
        (format!("{BOX}.blend(\"multiply\")"), 1.),
    ] {
        let leaving = played(&format!("{back}\nif here {{ {view}.opacity({own}){GONE} }}"), true);
        for (at, part) in [(0, 0.75), (1, 0.25)] {
            let stays = &played(&format!("{back}\n{view}.opacity({})", own * part), false)[at];
            let apart = leaving[at].differs(stays);
            assert!(apart <= 3, "{view} at {part}: {apart}");
        }
        assert!(leaving[0].differs(&leaving[2]) > 20, "{view}");
    }
}

#[test]
fn views_that_leave_two_stacks_keep_their_place_among_the_others() {
    let [old, green, new] = [("#cc6633", 60, 40), ("#33cc66", 50, 50), ("#003399", 30, 60)].map(|(color, width, height)| format!("ZStack {{ Rect().fill(\"{color}\").frame(width: {width}, height: {height}) }}"));
    let bodies = |look: &str, [before, after]: [&str; 2]| {
        let part = |view: &str, shown: &str| if shown.is_empty() { format!("VStack {{ {view}{look} }}.frame(width: 60, height: 50)") } else { format!("VStack {{ if {shown} {{ {view}{look} }} }}.frame(width: 60, height: 50)") };
        let (first, second) = (part(&old, before), part(&green, before));
        let fresh = if after.is_empty() { new.clone() } else { format!("if {after} {{ {new} }}") };
        [format!("{first}\n{second}\n{fresh}"), format!("{first}\n{fresh}\n{second}"), format!("{fresh}\n{first}\n{second}")]
    };
    let leaving = bodies(GONE, ["here", "!here"]).map(|body| played(&body, true));
    for (at, opacity) in [(0, 0.75), (1, 0.25)] {
        let still = bodies(&format!(".opacity({opacity})"), ["", ""]).map(|body| played(&body, false));
        for (order, (leaving, still)) in leaving.iter().zip(&still).enumerate() {
            let apart = leaving[at].differs(&still[at]);
            assert!(apart <= 3, "order {order} at {opacity}: {apart}");
        }
        assert!(still[0][at].differs(&still[1][at]) > 20 && still[1][at].differs(&still[2][at]) > 20);
    }
}

#[test]
fn a_picture_and_joined_glass_leave_with_their_group() {
    let pictures = Pictures::new().bitmap("photo", [32, 32], 1., |x, y| [x as u8 * 8, y as u8 * 8, 90, 255]);
    pictures.show();
    fades("ZStack { Rect().fill(\"#ffffff\").frame(width: 110, height: 52)\nZStack { Media(\"photo\").frame(width: 32, height: 32).transition(\"springGrow@0.1|fade\") }.frame(width: 88, height: 42) }", 3);
    let glass = "ZStack {}.frame(width: 44, height: 36).glass(radius: 18, tint: \"#33cc66\", tintAlpha: 0.7)";
    fades(&format!("HStack(spacing: 6) {{ {glass} {glass} }}.glassGroup(spacing: 24)"), 3);
}

#[test]
fn a_view_that_slides_out_of_a_round_card_stays_inside_it() {
    let card = |body: &str| format!("ZStack {{ {body} }}.frame(width: 110, height: 60).background(\"#003399\").cornerRadius(20).clip()");
    let part = format!("VStack(spacing: 0) {{ {TEXT} Rect().fill(\"#cc6633\").frame(width: 30, height: 20) }}");
    let blank = open(&card("")).at(1.).shot();
    for view in [BOX, &part, "ZStack { Rect().fill(\"#cc6633\").frame(width: 130, height: 60) }.frame(width: 130, height: 60).clip()", &format!("ZStack {{ {part} }}.frame(width: 34, height: 30).background(\"#33cc66\").cornerRadius(6).clip()")] {
        for transition in ["slideLeft/0.4/linear", "slideRight/0.4/linear"] {
            let shots = played(&card(&format!("if here {{ {view}.transition(\"|{transition}\") }}")), true);
            for shot in &shots[..2] {
                assert_ne!(*shot, blank, "{view} {transition}");
                for (x, y, pixel) in shot.picture.enumerate_pixels() {
                    let under = blank.picture.get_pixel(x, y);
                    let [across, down] = [(f64::from(x) / 2. - 79.75).abs() - 35., (f64::from(y) / 2. - 39.75).abs() - 10.];
                    let outside = across.max(0.).hypot(down.max(0.)) > 21.;
                    assert!(!outside || pixel == under, "{view} {transition}: {x} {y} {pixel:?}");
                }
            }
            assert_eq!(shots[2], blank, "{view} {transition}");
        }
    }
}

#[test]
fn a_ring_turns_from_the_page_opening_under_an_empty_clip_and_from_its_arrival_when_it_was_away() {
    let ring = "InfiniteProgress(nil, lineWidth: 2).color(\"#66ccff\").frame(width: 30, height: 30)";
    let mut turning = open(ring);
    let [arrival, opening] = [[0.05, 0.2, 0.45], [1.35, 1.5, 1.75]].map(|times| times.map(|now| turning.at(now).shot()));
    assert!(opening[0].differs(&arrival[0]) > 20);
    for (hidden, turns) in [
        (ring.replace("\"#66ccff\"", "step > 0 ? \"#66ccff\" : \"#00000000\""), &opening),
        (ring.replace("width: 30", "width: step > 0 ? 30 : 0"), &opening),
        (format!("ZStack {{ {ring} }}.frame(width: step > 0 ? 40 : 0, height: 40).clip()"), &opening),
        (format!("ZStack {{ {ring} }}.frame(width: 40, height: step > 0 ? 40 : 0).clip()"), &opening),
        (format!("ZStack {{ {ring}.offset(x: step > 0 ? 0 : 200) }}.frame(width: 60, height: 40).clip()"), &arrival),
    ] {
        let mut shown = open(&hidden);
        shown.shots(&[0., 0.3, 1.3]);
        shown.send("go", &[]).shot();
        assert_eq!([1.35, 1.5, 1.75].map(|now| shown.at(now).shot()), *turns, "{hidden}");
    }
}

#[test]
fn a_text_that_comes_back_halfway_goes_on_from_the_opacity_it_has() {
    let source = "state here = true\non hide() { here = false }\non show() { here = true }\nZStack { HStack(spacing: 6) {\nRect().fill(\"#eaa456\").frame(width: 20, height: 20)\nZStack { if here { ZStack { Text(\"Loom\").font(size: 20).color(\"#ffffff\") }.transition(\"fade/0.4/linear|fade/0.4/linear\") } }.frame(width: 60, height: 30)\n}.frame(width: 140, height: 40, alignment: .leading).background(\"#336699\").cornerRadius(9).border(\"#35dd99\", width: 2).clip().shadow(radius: 4).opacity(0.75) }.frame(width: 160, height: 80).background(\"#242424\")";
    for right_to_left in [false, true] {
        let mut shown = Shown::directed(&compiled(source, Trust::App), [160., 80.], 2., 0., Trust::App, right_to_left);
        let rest = shown.shots(&[0., 1.]);
        assert_eq!(shown.send("hide", &[]).shot(), rest, "{right_to_left}");
        let half = shown.at(1.2).shot();
        assert!(half.differs(&rest) > 20, "{right_to_left}");
        let turned = shown.send("show", &[]).shot().differs(&half);
        assert!(turned <= 3, "{right_to_left}: {turned}");
        let back = shown.at(1.3).shot();
        shown.send("hide", &[]);
        let again = shown.shot().differs(&back);
        assert!(again <= 3, "{right_to_left}: {again}");
        let gone = shown.at(3.).shot();
        assert!(gone.differs(&rest) > 20, "{right_to_left}");
        shown.send("show", &[]).shot();
        assert_eq!(shown.at(5.).shot(), rest, "{right_to_left}");
    }
}
