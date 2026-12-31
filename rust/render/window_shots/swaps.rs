use super::*;
use loom_render::{drawing::{Edge, SwapMove}, motion::Curve};

const WHITE: &str = ".background(\"#ffffff\")";

#[derive(Clone, Copy)]
struct Change {
    movement: SwapMove,
    seconds: f64,
    curve: &'static str,
}

impl Change {
    fn eased(movement: SwapMove, seconds: f64) -> Self {
        Self { movement, seconds, curve: "easeOut" }
    }

    fn time_of(self, progress: f64) -> f64 {
        let curve = Curve::named(self.curve, self.seconds, 0.);
        let (mut early, mut late) = (0., self.seconds);
        for _ in 0..50 {
            let middle = (early + late) / 2.;
            if curve.progress(middle) < progress { early = middle } else { late = middle }
        }
        late
    }
}

fn pictures() -> Pictures {
    Pictures::new()
        .bitmap("old", [40, 40], 1., |_, _| [255, 0, 0, 255])
        .bitmap("new", [40, 40], 1., |x, _| if (10..30).contains(&x) { [0, 0, 255, 128] } else { [0; 4] })
}

fn open(view: &str) -> Shown {
    let mut shown = Shown::open(&format!("state on = false\non turn() {{ on = true }}\nZStack {{ {view} }}.fillWidth().fillHeight(){WHITE}"), 120., 80., 1.);
    glass::set_window_effects(true);
    shown.lit();
    shown
}

fn turned(view: &str, after: f64) -> Shot {
    let mut shown = open(view);
    shown.shot();
    shown.send("turn", &[]).shot();
    shown.at(after).shot()
}

fn with(view: &str, on: bool) -> String {
    let mut words = String::new();
    let mut rest = view;
    while let Some(at) = rest.find("on") {
        let is_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        words.push_str(&rest[..at]);
        let whole = !is_word(rest[..at].chars().next_back()) && !is_word(rest[at + 2..].chars().next());
        words.push_str(match (whole, on) { (false, _) => "on", (true, true) => "true", _ => "false" });
        rest = &rest[at + 2..];
    }
    words + rest
}

fn unswapped(view: &str) -> String {
    let start = view.find(".contentTransition(").unwrap();
    let end = start + view[start..].find(')').unwrap() + 1;
    format!("{}{}", &view[..start], &view[end..])
}

fn moves(view: &str, change: Change, size: [f64; 2], progress: f64) {
    let plain = unswapped(view);
    let mut stills: Vec<_> = change.movement.poses(progress, size).into_iter().zip([false, true]).map(|(pose, on)| {
        format!("ZStack {{ {} }}.offset(x: {}, y: {}).opacity({})", with(&plain, on), pose.offset[0], pose.offset[1], pose.opacity)
    }).collect();
    if !matches!(change.movement, SwapMove::MoveIn(_)) {
        stills.reverse();
    }
    let shown = turned(view, change.time_of(progress));
    let expected = open(&format!("Group {{ {} }}", stills.join(" "))).shot();
    assert!(shown.differs(&expected) <= 2, "{progress} {view}: {}", shown.differs(&expected));
}

fn mixes(view: &str, change: Change) {
    let (old, new) = (open(view).shot(), turned(view, change.seconds + 1.));
    assert!(old.differs(&new) > 40, "{view}");
    for progress in [0., 0.25, 0.75] {
        let shown = turned(view, change.time_of(progress));
        let furthest = old.picture.iter().zip(new.picture.iter()).zip(shown.picture.iter())
            .map(|((a, b), c)| (f64::from(*a) * (1. - progress) + f64::from(*b) * progress - f64::from(*c)).abs()).fold(0., f64::max);
        assert!(furthest <= 2.5, "{progress} {view}: {furthest}");
    }
}

fn text(name: &str) -> Change {
    Change::eased(match name { "push" => SwapMove::Push(Edge::Bottom), "pushUp" => SwapMove::Push(Edge::Top), _ => SwapMove::Fade }, 0.22)
}

fn page(name: &str) -> Change {
    let movement = match name {
        "pushFromLeft" => SwapMove::Push(Edge::Left),
        "pushFromRight" => SwapMove::Push(Edge::Right),
        "moveInFromTop" => SwapMove::MoveIn(Edge::Bottom),
        _ => SwapMove::Fade,
    };
    Change { curve: if name == "fadeWithDefaultTiming" { "linear" } else { "easeOut" }, ..Change::eased(movement, 0.18) }
}

fn swap(view: &str, first: &str, steps: &[(f64, Option<&str>)]) -> Shot {
    let mut shown = Shown::open(&format!("state text = \"{first}\"\non turn(value) {{ text = value }}\n{view}.fillWidth().fillHeight(){WHITE}"), 200., 100., 1.);
    let mut last = shown.shot();
    for &(now, text) in steps {
        last = match text {
            Some(text) => shown.send_at(now, "turn", &[StateInput::Text(text)]).shot(),
            None => shown.at(now).shot(),
        };
    }
    last
}

#[test]
fn a_change_during_a_swap_starts_again_from_the_last_text() {
    let view = "VStack { Text(text).color(\"#000000\").contentTransition(\"fade\") }";
    let one = swap(view, "one", &[]);
    assert_eq!(swap(view, "one", &[(1., Some("two"))]), one);
    assert_ne!(swap(view, "one", &[(1., Some("two")), (1.1, None)]), one);
    assert_eq!(swap(view, "one", &[(1., Some("two")), (1.1, None), (1.1, Some("three"))]), swap(view, "two", &[(1.1, None)]));
}

#[test]
fn a_text_that_is_drawn_twice_keeps_its_swap() {
    let view = "VStack { VStack { Text(text).color(\"#000000\").contentTransition(\"push\") }.replicate(2, x: 40) }";
    let one = swap(view, "one", &[]);
    assert_eq!(swap(view, "one", &[(1., Some("two"))]), one);
    assert_ne!(swap(view, "one", &[(1., Some("two")), (1.1, None)]), one);
}

fn stage(source: &str) -> Shown {
    Shown::open(source, 200., 100., 1.)
}

#[test]
fn a_conditional_transition_knows_the_text_shown_before_it() {
    let mut shown = stage("state text = \"one\"\nstate moves = false\non show(value, moving) { text = value; moves = moving }\nVStack { Text(text).color(\"#000000\").contentTransition(moves ? \"push\" : \"\") }.fillWidth().fillHeight().background(\"#ffffff\")");
    shown.shot();
    let two = shown.send_at(1., "show", &[StateInput::Text("two"), StateInput::Bool(false)]).shot();
    assert_eq!(shown.send_at(2., "show", &[StateInput::Text("three"), StateInput::Bool(true)]).shot(), two);
}

#[test]
fn a_changed_text_takes_its_whole_view_along() {
    for modifiers in [
        "", r##".background("#d0e0ff").cornerRadius(6).border(on ? "#2e7d32" : "#ff3b30", 2)"##, r##".shadow(color: "#ff0000", radius: 3, x: 0, y: 2, opacity: 1)"##, ".rotation(30)", ".scale(1.5)", ".opacity(0.5)",
        r##".foreground(on ? "#ff3b30" : "#34c759")"##, ".offset(x: on ? 20 : -20)",
    ] {
        for (name, progress) in [("push", 0.25), ("pushUp", 0.75)] {
            moves(&format!("Text(on ? \"Two\" : \"One\").color(\"#000000\").fontSize(16).frame(width: 40, height: 24){modifiers}.contentTransition(\"{name}\")"), text(name), [40., 24.], progress);
        }
    }
}

#[test]
fn a_changed_text_leaves_from_its_old_place_in_a_row_that_grows() {
    for name in ["push", "pushUp"] {
        moves(&format!("HStack(spacing: 0) {{ Text(on ? \"Two\" : \"One\").color(\"#000000\").fontSize(16).frame(width: 40, height: 24).contentTransition(\"{name}\") Rect().fill(\"#ffffff00\").frame(width: on ? 50 : 10, height: 10) }}"), text(name), [40., 24.], 0.75);
    }
}

#[test]
fn a_changed_text_leaves_as_it_looked_last() {
    let open = || stage(r##"
        state text = "one"
        state lead = 0
        state tone = 1.0
        state ink = "#ff0000"
        on lead(value) { lead = value }
        on tone(value) { tone = value }
        on ink(value) { ink = value }
        on all() { text = "two"; lead = 60; tone = 0.25; ink = "#0000ff" }
        VStack(align: .start) { HStack(spacing: 0) { Rect().frame(width: lead, height: 10) HStack { Text(text).foreground(ink).opacity(tone).contentTransition("push") } } }.fillWidth()"##);
    for (name, value) in [("lead", StateInput::Int(30)), ("tone", StateInput::Double(0.5)), ("ink", StateInput::Text("#00ff00"))] {
        let mut shown = open();
        let first = shown.shot();
        let last = shown.send_at(1., name, &[value]).shot();
        assert_ne!(first, last, "{name}");
        assert_eq!(shown.send_at(2., "all", &[]).shot(), last, "{name}");
    }
}

#[test]
fn an_emptied_text_fades_in_its_place() {
    moves("Text(on ? \"\" : \"One\").color(\"#000000\").fontSize(16).frame(width: 40, height: 24).contentTransition(\"push\")", text("push"), [40., 0.], 0.75);
}

#[test]
fn a_fade_mixes_both_pictures() {
    for (old, new, modifiers) in [("Total 124", "Total 125", ""), ("One", "Eleven", r##".padding(6).background(on ? "#ffd0d0" : "#d0e0ff")"##), ("One", "", "")] {
        mixes(&format!("Text(on ? \"{new}\" : \"{old}\").color(\"#000000\").fontSize(16){modifiers}.contentTransition(\"fade\")"), text("fade"));
    }
}

#[test]
fn a_text_that_was_not_on_the_screen_does_not_animate() {
    let mut shown = stage("state n = 1\nstate shown = true\non hide() { shown = false }\non count() { n = 2; shown = true }\nVStack { Text(\"\\(n)\").counter().opacity(shown ? 1 : 0) }");
    shown.shot();
    for (now, name) in [(1., "hide"), (2., "count")] {
        shown.send_at(now, name, &[]).shot();
        assert_eq!(shown.wake(), None, "{name}");
    }
}

#[test]
fn a_picture_fades_to_its_new_name() {
    let pictures = Pictures::new().bitmap("a", [1, 1], 1., |_, _| [255, 0, 0, 255]).bitmap("b", [1, 1], 1., |_, _| [0, 0, 255, 255]);
    pictures.show();
    for repeated in [false, true] {
        let image = "Image(on ? \"b\" : \"a\").contentMode(\"stretch\").crossfade(0.4).frame(width: 20, height: 20)";
        let view = if repeated { format!("VStack {{ {image} }}.replicate(2, x: 30)") } else { image.to_owned() };
        let mut shown = stage(&format!("state on = false\non turn() {{ on = !on }}\nVStack {{ {view} }}.fillWidth().fillHeight().background(\"#ffffff\")"));
        let places = if repeated { vec![100., 130.] } else { vec![100.] };
        let red = shown.shot();
        assert_eq!(red.rgb(100., 50.), [255, 0, 0]);
        assert_eq!(shown.send_at(1., "turn", &[]).shot(), red);
        let half = shown.at(1.2).shot();
        for &x in &places {
            let [r, _, b] = half.rgb(x, 50.);
            assert!((60..200).contains(&r) && (60..200).contains(&b), "{r} {b}");
        }
        let blue = shown.at(2.).shot();
        for &x in &places {
            assert_eq!(blue.rgb(x, 50.), [0, 0, 255]);
        }
        assert_eq!(shown.send_at(3., "turn", &[]).shot(), blue);
        assert_eq!(shown.at(4.).shot(), red);
    }
}

#[test]
fn fading_icons_keep_their_own_size() {
    let icon = |width: u32, height: u32| format!("<svg width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\"><path d=\"M0 0H{width}V{height}H0Z\" fill=\"#00aa44\"/></svg>");
    let pictures = Pictures::new().icon("wide", &icon(24, 12), PictureLook::default()).icon("tall", &icon(12, 24), PictureLook::default());
    pictures.show();
    let mut shown = Shown::open("state tall = false\non turn() { tall = true }\nZStack { Image(tall ? \"tall\" : \"wide\").symbol(size: 12).frame(width: 40, height: 40).crossfade(0.3) }.fillWidth().fillHeight().background(\"#ffffff\")", 60., 60., 2.);
    let ink = |shot: &Shot| {
        let places = || shot.picture.enumerate_pixels().filter(|(_, _, pixel)| pixel.0 != [255; 4]);
        let span = |values: Vec<u32>| f64::from(values.iter().max().unwrap() + 1 - values.iter().min().unwrap()) / 2.;
        [span(places().map(|p| p.0).collect()), span(places().map(|p| p.1).collect())]
    };
    assert_eq!(ink(&shown.shot()), [12., 6.]);
    assert_eq!(ink(&shown.send_at(1., "turn", &[]).shot()), [12., 6.]);
    assert_eq!(ink(&shown.at(1.15).shot()), [12., 12.]);
    assert_eq!(ink(&shown.at(1.4).shot()), [6., 12.]);
}

#[test]
fn live_content_leaves_with_its_page() {
    let pictures = pictures();
    pictures.show();
    for part in ["Media(\"old\")", "TextField(\"\")", "Rect().backdrop(material: \"window\")"] {
        let view = format!(r##"
            ZStack {{
                if on {{ Rect().fill("#ff3b30") }}
                else {{ ZStack {{ Rect().fill("#3478f6"); {part}.frame(width: 16, height: 10) }} }}
            }}.frame(width: 80, height: 40).contentTransition("pushFromRight")"##);
        for progress in [0., 0.5] {
            moves(&view, page("pushFromRight"), [80., 40.], progress);
        }
    }
}

#[test]
fn a_pushed_page_takes_its_whole_view_along() {
    let pages = r##"ZStack { if on { Rect().fill("#ff3b30").frame(width: 30, height: 20) } else { Rect().fill("#3478f6").frame(width: 40, height: 10) } }.frame(width: 40, height: 20)"##;
    for modifiers in ["", ".clip()", r##".background("#c8e6c9").cornerRadius(6).border("#2e7d32", 2)"##, r##".shadow(color: "#000000", radius: 6, x: 0, y: 3, opacity: 0.6)"##, ".opacity(0.5)", ".rotation(20)", ".glass().cornerRadius(8)"] {
        for (name, progress) in [("pushFromLeft", 0.25), ("pushFromRight", 0.75), ("moveInFromTop", 0.25)] {
            moves(&format!("{pages}{modifiers}.contentTransition(\"{name}\")"), page(name), [40., 20.], progress);
        }
    }
}

#[test]
fn a_pushed_page_leaves_from_its_old_place_in_a_row_that_grows() {
    for name in ["pushFromLeft", "moveInFromTop"] {
        let pages = format!("ZStack {{ if on {{ Rect().fill(\"#ff3b30\") }} else {{ Rect().fill(\"#3478f6\") }} }}.frame(width: 40, height: 20).contentTransition(\"{name}\")");
        moves(&format!("HStack(spacing: 0) {{ {pages} Rect().fill(\"#ffffff00\").frame(width: on ? 50 : 10, height: 10) }}"), page(name), [40., 20.], 0.75);
    }
}

#[test]
fn a_push_travels_the_width_of_that_moment() {
    let square = ".frame(width: 20, height: 20)";
    let pages = format!("ZStack(alignment: .leading) {{ if on {{ Rect().fill(\"#ff3b30\"){square} }} else {{ Rect().fill(\"#3478f6\"){square} }} }}.frame(width: on ? 80 : 40, height: 20)");
    let change = Change { seconds: 0.4, ..page("pushFromRight") };
    let progress = Curve::named("easeOut", 0.4, 0.).progress(0.1);
    moves(&format!("HStack(spacing: 0) {{ {pages}.contentTransition(\"pushFromRight\").animation(\"linear\", duration: 0.4) Spacer() }}"), change, [50., 20.], progress);
}

#[test]
fn a_faded_page_mixes_both_pictures() {
    for (name, old, new, modifiers) in [
        ("fade", "#3478f6", "#ff3b30", ""), ("fadeWithDefaultTiming", "#3478f680", "#ff3b3080", r##".padding(10).background("#c8e6c9").cornerRadius(10).clip()"##),
        ("fade", "#3478f6", "#ff3b30", r##".opacity(0.5).shadow(color: "#000000", radius: 6, x: 0, y: 3, opacity: 0.6)"##),
    ] {
        let pages = format!("if on {{ Rect().fill(\"{new}\").frame(width: 60, height: 40) }} else {{ Rect().fill(\"{old}\").frame(width: 40, height: 50) }}");
        mixes(&format!("ZStack {{ Rect().fill(\"#c8e6c9\").frame(width: 80, height: 30); {pages} }}{modifiers}.contentTransition(\"{name}\")"), page(name));
    }
}

#[test]
fn a_page_leaves_with_the_look_it_had() {
    let pages = r##"Rect().fill("#ffffff").frame(width: 8, height: 8); if on { Rect().fill("#ff3b30").frame(width: 30, height: 20) } else { Rect().fill("#3478f6").frame(width: 50, height: 10) }"##;
    for (look, size) in [
        (r##".frame(width: on ? 60 : 90, height: 50).background(on ? "#c8e6c9" : "#ffcc80").cornerRadius(on ? 4 : 14).clip()"##, [60., 50.]),
        (r##".padding(on ? 4 : 12).background("#c8e6c9").border(on ? "#2e7d32" : "#1565c0", on ? 1 : 4).cornerRadius(8).clip()"##, [38., 28.]),
        (r##".padding(8).background(on ? "#c8e6c9" : "#ffcc80").opacity(on ? 1 : 0.5)"##, [46., 36.]),
        (r##".padding(8).background("#ffcc80").shadow(color: "#000000", radius: on ? 2 : 8, x: 0, y: 3, opacity: 0.6).opacity(0.8)"##, [46., 36.]),
        (r##".padding(8).background(on ? "#c8e6c9" : "#ffcc80")"##, [46., 36.]),
    ] {
        mixes(&format!("ZStack {{ {pages} }}{look}.contentTransition(\"fade\")"), page("fade"));
        moves(&format!("ZStack {{ {pages} }}{look}.contentTransition(\"moveInFromTop\")"), page("moveInFromTop"), size, 0.75);
    }
}

#[test]
fn a_child_that_stays_is_pushed_with_the_old_page_from_its_old_place() {
    let view = r##"ZStack { Rect().fill(.red).frame(width: 10, height: 10).offset(x: 32).id("stays"); if !on { Rect().fill("#3478f6").frame(width: 40, height: 20) } }.frame(width: 80, height: 40).contentTransition("pushFromRight")"##;
    moves(view, page("pushFromRight"), [80., 40.], 0.5);
}

#[test]
fn a_flipping_card_gets_narrower_until_its_middle() {
    let view = r##"ZStack { if on { Rect().fill("#0000ff") } else { Rect().fill("#ff0000") } }.frame(width: 80, height: 40).contentTransition("flip")"##;
    let mut width = 81;
    for step in 1..=3 {
        let face = turned(view, f64::from(step) * 0.04);
        let red = (0..120).filter(|&x| { let [r, _, b, _] = face.picture.get_pixel(x, 40).0; r > b }).count();
        assert!(red > 0 && red < width, "{step} {red}");
        width = red;
    }
}

#[test]
fn a_swap_starts_from_the_old_picture_and_ends_with_the_new_one() {
    let pages = r##"ZStack { if on { Rect().fill("#0000ff") } else { Rect().fill("#ff0000") } }.frame(width: 80, height: 40)"##;
    let (old, new) = (open(pages).shot(), turned(pages, 0.));
    assert_ne!(old, new);
    for transition in ["fade", "pushFromRight", "moveInFromTop"] {
        let view = format!("{pages}.contentTransition(\"{transition}\").animation(duration: 10)");
        let half = turned(&view, 5.);
        assert_eq!(turned(&view, 0.), old, "{transition}");
        assert!(half != old && half != new, "{transition}");
        assert_eq!(turned(&view, 11.), new, "{transition}");
    }
}

fn pages(transition: &str, old: &str, new: &str) -> Shown {
    let mut shown = Shown::open(&format!(r#"
        state page = 0
        state inner = 0
        on turn(value) {{ page = value }}
        on inside() {{ inner = 1 }}
        ZStack {{
            ZStack {{ if page == 0 {{ {old}.frame(width: 80, height: 40) }} else {{ {new}.frame(width: 80, height: 40) }} }}.contentTransition("{transition}")
        }}.fillWidth().fillHeight()"#), 200., 120., 1.);
    shown.shot();
    shown
}

impl Shown {
    fn turn(&mut self, page: i64, now: f64) -> &mut Self {
        self.send_at(now, "turn", &[StateInput::Int(page)]).shot();
        self
    }

    fn leaves(&self) -> Option<(std::rc::Weak<crate::desktop::stage::Frame>, bool)> {
        self.window.departing().map(|(record, drawn)| (std::rc::Rc::downgrade(&record), drawn))
    }
}

const ACCENT: &str = "Rect().fill(\"#ff0000\")";
const CARD: &str = "Rect().fill(\"#00ff00\")";

#[test]
fn the_old_picture_stays_until_the_swap_ends() {
    let mut shown = pages("fade", ACCENT, CARD);
    assert!(shown.leaves().is_none());
    let (old, drawn) = shown.turn(1, 1.).leaves().unwrap();
    assert!(drawn && shown.wake().is_some());
    shown.dark(true).at(1.1).shot();
    assert!(shown.leaves().unwrap().0.ptr_eq(&old));
    shown.at(1.2).shot();
    assert!(shown.leaves().is_none() && old.upgrade().is_none());
    assert_eq!(shown.wake(), None);
    let (old, _) = shown.turn(0, 2.).leaves().unwrap();
    shown.surface.reduces_motion = true;
    shown.at(2.05).shot();
    assert!(old.upgrade().is_none());
}

#[test]
fn a_child_that_only_appears_does_not_swap() {
    let mut shown = pages("pushFromRight", "Spacer()", CARD);
    shown.at(1.).shot();
    assert!(shown.leaves().is_none());
}

#[test]
fn a_swap_starts_only_from_the_children_of_the_frame_before() {
    let mut shown = pages("fade", ACCENT, "Rect().fill(\"#00000000\")");
    let (first, _) = shown.turn(1, 1.).leaves().unwrap();
    let (_, drawn) = shown.turn(0, 1.05).leaves().unwrap();
    assert!(first.upgrade().is_none() && !drawn);
    for (now, running) in [(1.22, true), (1.24, false)] {
        shown.at(now);
        assert_eq!(shown.page.snapshot().unwrap().display.drawing().unwrap().swaps()[0].motion.is_some(), running, "{now}");
    }
}

#[test]
fn an_empty_name_or_reduced_motion_swaps_at_once() {
    for name in ["", "flip"] {
        let mut shown = pages(name, ACCENT, CARD);
        shown.surface.reduces_motion = !name.is_empty();
        assert!(shown.turn(1, 1.).leaves().is_none(), "{name}");
    }
}

#[test]
fn a_removed_page_lets_the_picture_of_its_own_swap_go() {
    let inner = "ZStack { if inner == 0 { Rect().fill(.red) } else { Rect().fill(.blue) } }.contentTransition(\"fade\")";
    let mut shown = pages("push", inner, CARD);
    shown.send_at(1., "inside", &[]).shot();
    let (old, _) = shown.leaves().unwrap();
    let next = shown.turn(1, 1.05).leaves();
    assert!(old.upgrade().is_none() && next.is_some());
}

#[test]
fn a_swap_uses_the_last_frame_of_a_picture_that_is_gone() {
    let pictures = pictures();
    pictures.show();
    let mut shown = pages("fade", "Media(\"old\").contentMode(\"stretch\")", CARD);
    let old = shown.shot();
    assert_eq!(old.rgb(100., 60.), [255, 0, 0]);
    drop(pictures);
    assert_eq!(shown.send_at(1., "turn", &[StateInput::Int(1)]).shot().rgb(100., 60.), [255, 0, 0]);
}

#[test]
fn a_counter_stays_on_one_whole_line() {
    let size = |modifiers: &str, width: u32| stage(&format!("ZStack {{ VStack {{ Text(\"1234 5678 9012 3456\"){modifiers}.id(\"text\") }}.frame(width: {width}) }}")).size_of("text");
    let line = size(".counter()", 200);
    for modifiers in [".counter()", ".counter().lineLimit(1)", ".counter().lineLimit(3)"] {
        assert_eq!(size(modifiers, 40)[1], line[1], "{modifiers}");
    }
    assert!(size("", 40)[1] > line[1]);
}

#[test]
fn a_picture_and_its_tint_change_in_one_fade() {
    let half = |x: u32| format!("<svg width=\"20\" height=\"20\" viewBox=\"0 0 20 20\"><path d=\"M{x} 0H{}V20H{x}Z\" fill=\"#000000\"/></svg>", x + 10);
    let look = PictureLook { is_template: true, ..PictureLook::default() };
    let pictures = Pictures::new().icon("left", &half(0), look).icon("right", &half(10), look);
    pictures.show();
    let image = "Image(on ? \"right\" : \"left\").tint(on ? \"#ff0000\" : \"#0000ff\").crossfade(0.4).frame(width: 20, height: 20)";
    let mut shown = stage(&format!("state on = false\non turn() {{ on = true }}\nVStack {{ {image} }}.fillWidth().fillHeight().background(\"#ffffff\")"));
    let sides = |shot: Shot| [95., 105.].map(|x| shot.rgb(x, 50.));
    assert_eq!(sides(shown.shot()), [[0, 0, 255], [255; 3]]);
    shown.send_at(1., "turn", &[]).shot();
    let [old, new] = sides(shown.at(1.2).shot());
    assert!(old[0] == old[1] && (60..200).contains(&old[0]) && old[2] == 255, "{old:?}");
    assert!(new[1] == new[2] && (60..200).contains(&new[1]) && new[0] == 255, "{new:?}");
    assert_eq!(sides(shown.at(2.).shot()), [[255; 3], [255, 0, 0]]);
}

#[test]
fn a_larger_faded_text_swaps_as_a_whole() {
    let view = |name: &str| format!("Text(on ? \"World\" : \"Hello\").color(\"#000000\").fontSize(17).frame(width: 60, height: 24).opacity(0.5).scale(1.4).contentTransition(\"{name}\")");
    for progress in [0.25, 0.75] {
        moves(&view("push"), text("push"), [60., 24.], progress);
    }
    mixes(&view("opacity"), text("opacity"));
}

#[test]
fn a_page_that_turns_back_halfway_starts_a_new_swap() {
    let faces = r##"ZStack { if on { Rect().fill("#cc6633").frame(width: 60, height: 40) } else { Rect().fill("#003399").frame(width: 40, height: 24) } }.frame(width: 90, height: 50)"##;
    for look in [
        ".contentTransition(\"flip\")", ".contentTransition(\"flip\").cornerRadius(12)", ".contentTransition(\"flip\").background(\"#dddddd\").cornerRadius(12)",
        ".contentTransition(\"flip\").offset(x: 9, y: 4)", ".contentTransition(\"flip\").scale(1.2)", ".contentTransition(\"fade\")", ".contentTransition(\"pushFromLeft\")",
    ] {
        let open = |on: bool| Shown::open(&format!("state on = {on}\non turn() {{ on = !on }}\nZStack {{ {faces}{look} }}.fillWidth().fillHeight(){WHITE}"), 120., 80., 1.);
        let mut back = open(false);
        let first = back.shot();
        back.send_at(1., "turn", &[]).shot();
        assert_ne!(back.at(1.11).shot(), first, "{look}");
        let mut fresh = open(true);
        let second = fresh.shot();
        assert_eq!(back.send_at(1.11, "turn", &[]).shot(), second, "{look}");
        fresh.send_at(1.11, "turn", &[]).shot();
        for now in [1.17, 1.26] {
            assert_eq!(back.at(now).shot(), fresh.at(now).shot(), "{look} {now}");
        }
        assert_eq!(back.at(2.).shot(), first, "{look}");
    }
}

#[test]
fn a_counter_draws_outside_its_frame() {
    let drawn = |body: &str| {
        let source = format!("ZStack(alignment: .topLeading) {{ {body} }}.font(size: 14).color(\"#000000\").padding(40).fillWidth().fillHeight().background(\"#ffffff\")");
        Shown::open(&source, 640., 240., 2.).shot()
    };
    let empty = drawn("");
    assert_ne!(drawn("Text(\"128\").counter().frame(width: 0)"), empty);
    assert_eq!(drawn("Text(\"1234567\").counter().frame(width: 20)"), drawn("Text(\"1234567\").counter()"));
}
