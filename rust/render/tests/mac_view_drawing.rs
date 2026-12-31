//! What the Mac's layer tests asked of static drawing, grid zoom and relayout, asked of the Rust page.
//! Each test keeps the document and the numbers of the Swift test it replaces.
#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    binary::DecodeProfile,
    display::{Command, Effect, GradientShape, Op, Step},
    layout::{box_model::Size, engine::TextAnswer, page::{TextHost, TextItem}},
    model::{Frame, Trust},
    page::{Page, Surface},
    session::Event,
};

struct Cells;
impl AccessHost for Cells {}
impl TextHost for Cells {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size { width: item.text.len() as f64 * 8., height: 16. }, reusable: true }
    }
    fn image(&mut self, _: &str) -> Size {
        Size { width: 16., height: 16. }
    }
}

fn compiled(source: &str) -> Vec<u8> {
    let options = Options { trust: loom_compiler::Trust::App, prelude: None, libraries: &Libraries::standard(), resolver: None, source_id: None, lints: false, pixels: false };
    loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap()
}

/// A thing that is drawn, with the groups around it applied: its place, its opacity and its blur.
#[derive(Debug, Clone)]
struct Drawn {
    kind: Kind,
    element: u32,
    frame: Frame,
    scale: f64,
    scale_y: f64,
    opacity: f64,
    blur: f64,
    radius: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Fill,
    Text,
    Shadow,
    Shade,
    Border,
}

/// An element that is leaving, as its exit shows it.
#[derive(Debug, Clone, Copy)]
struct Leaving {
    frame: Frame,
    opacity: f64,
    scale: f64,
    offset: [f64; 2],
    blur: f64,
    inside: bool,
    before: Option<usize>,
}

struct Shot {
    steps: Vec<Step>,
    gradients: Vec<(GradientShape, Vec<f64>)>,
    dashes: Vec<f64>,
    drawn: Vec<Drawn>,
    /// Matched places inside leaving content, which the exit does not draw again.
    taken_over: usize,
    leaving: Vec<Leaving>,
    moves_on: bool,
}

impl Shot {
    fn fills(&self) -> Vec<&Drawn> {
        self.drawn.iter().filter(|drawn| drawn.kind == Kind::Fill).collect()
    }
    /// The only filled shape.
    fn one(&self) -> &Drawn {
        let fills = self.fills();
        assert_eq!(fills.len(), 1, "{:?}", self.drawn);
        fills[0]
    }
    fn wide(&self, width: f64) -> &Drawn {
        let found = self.fills().into_iter().find(|drawn| (drawn.frame.width - width).abs() < 0.01);
        found.unwrap_or_else(|| panic!("no shape of width {width}: {:?}", self.drawn))
    }
}

struct Screen {
    page: Page<'static>,
    surface: Surface,
}

fn open(source: &str, width: f64, height: f64) -> Screen {
    let bytes: &'static [u8] = compiled(source).leak();
    let surface = Surface { viewport: Size { width, height }, ..Default::default() };
    let page = Page::open_scene_only_with_environment(bytes, Trust::App, &[], &[], Default::default(), surface, &mut Cells).unwrap();
    Screen { page, surface }
}

fn placed(commands: &[Command], index: usize) -> Option<Drawn> {
    let command = &commands[index];
    let (kind, frame, radius) = match command.step {
        Step::Fill { shell, .. } => (Kind::Fill, shell.frame, shell.radii[0]),
        Step::Shadow { shell, .. } => (Kind::Shadow, shell.frame, shell.radii[0]),
        Step::Content(Op::Text { frame, .. }) => (Kind::Text, frame, 0.),
        Step::Shade { shell, .. } => (Kind::Shade, shell.frame, shell.radii[0]),
        Step::Border { shell, .. } => (Kind::Border, shell.frame, shell.radii[0]),
        _ => return None,
    };
    let mut drawn = Drawn { kind, element: command.element, frame, scale: 1., scale_y: 1., opacity: 1., blur: 0., radius };
    for (at, group) in commands[..index].iter().enumerate() {
        let Step::Group { effect, end } = group.step else { continue };
        if !(at < index && index < end as usize) {
            continue;
        }
        match effect {
            Effect::Transform(by) => {
                let f = drawn.frame;
                drawn.scale *= by.a;
                drawn.scale_y *= by.d;
                drawn.frame = Frame { x: by.a * f.x + by.tx, y: by.d * f.y + by.ty, width: by.a * f.width, height: by.d * f.height };
            }
            Effect::Opacity(value) => drawn.opacity *= value,
            Effect::Blur(value) => drawn.blur = value,
            _ => {}
        }
    }
    Some(drawn)
}

impl Screen {
    fn at(&mut self, time: f64, handler: &str) -> Shot {
        self.surface.now = time;
        let call = [Event::Handler(handler, &[])];
        let events: &[Event<'_>] = if handler.is_empty() { &[] } else { &call };
        let snapshot = self.page.step(events, &[], self.surface, &mut Cells).unwrap();
        let moves_on = snapshot.moves_on;
        let scene = snapshot.display.drawing().unwrap();
        let drawn = (0..scene.commands.len()).filter_map(|index| placed(&scene.commands, index)).collect();
        let leaving = scene.exits.samples.iter().map(|sample| Leaving {
            frame: sample.frame,
            opacity: sample.pose.opacity,
            scale: sample.pose.scale,
            offset: [sample.pose.offset.x, sample.pose.offset.y],
            blur: sample.pose.blur_radius,
            inside: sample.inside.is_some(),
            before: sample.before,
        }).collect();
        let taken_over = scene.exits.sources.iter().map(|source| source.matched.len()).sum();
        let steps = scene.commands.iter().map(|command| command.step).collect();
        let gradients = scene.gradients.iter().map(|gradient| (gradient.shape, scene.stops[gradient.stops.start as usize..][..gradient.stops.count as usize].iter().map(|stop| stop.0).collect())).collect();
        let dashes = scene.dashes.clone();
        Shot { steps, gradients, dashes, drawn, taken_over, leaving, moves_on }
    }
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

/// Within a hundredth.
fn about(a: f64, b: f64) {
    assert!((a - b).abs() < 0.01, "{a} != {b}");
}

fn shells(shot: &Shot) -> Vec<(Kind, f64, f64, [f64; 4], bool)> {
    shot.steps.iter().filter_map(|step| match *step {
        Step::Fill { shell, .. } => Some((Kind::Fill, shell.frame.width, shell.frame.height, shell.radii, shell.smooth)),
        Step::Shade { shell, .. } => Some((Kind::Shade, shell.frame.width, shell.frame.height, shell.radii, shell.smooth)),
        _ => None,
    }).collect()
}

fn still(source: &str) -> Shot {
    open(source, 300., 400.).at(1., "")
}

// EffectsTests

// testLinearAndRadialGradients
#[test]
fn linear_and_radial_gradients_keep_their_stops_and_corners() {
    let shot = still(r#"VStack {
    Rect().frame(width: 100, height: 40).cornerRadius(8).gradient(colors: ["red", "blue"], angle: 0)
    Rect().frame(width: 100, height: 40).gradient(colors: ["red", "green", "blue"], stops: [0, 0.2, 1], type: "radial")
}"#);
    let shaded = shells(&shot);
    assert_eq!(shaded.len(), 2, "a gradient replaces the fill: {shaded:?}");
    assert!(shaded.iter().all(|s| s.0 == Kind::Shade && s.1 == 100. && s.2 == 40.));
    assert_eq!(shaded[0].3, [8.; 4]);
    assert!(matches!(shot.gradients[0].0, GradientShape::Linear { angle } if angle == 90.), "left to right: {:?}", shot.gradients[0].0);
    assert_eq!(shot.gradients[0].1, [0., 1.]);
    let GradientShape::Radial { center, radius } = shot.gradients[1].0 else { panic!("{:?}", shot.gradients[1].0) };
    assert_eq!(center, [50., 20.]);
    assert_eq!(radius, [50., 20.]);
    assert_eq!(shot.gradients[1].1, [0., 0.2, 1.]);
}

// testRadialGradientTakesAnOffCentreStartAndEnd
#[test]
fn a_radial_gradient_takes_an_off_centre_start_and_end() {
    let shot = still(r#"VStack { Circle().frame(width: 60, height: 60).gradient(colors: ["red", "blue"], type: "radial", start: [0.46, 0.43], end: [0.98, 0.94]) }"#);
    let GradientShape::Radial { center, radius } = shot.gradients[0].0 else { panic!("{:?}", shot.gradients[0].0) };
    // Points inside the shape: the parts of its 60 the Swift layer held.
    near(center[0], 0.46 * 60.);
    near(center[1], 0.43 * 60.);
    near(radius[0], (0.98 - 0.46) * 60.);
    near(radius[1], (0.94 - 0.43) * 60.);
}

// testGradientStartEndPointsAndContinuousCorners
#[test]
fn continuous_corners_of_a_gradient_stop_at_half_its_height() {
    let shot = still(r#"VStack {
    Rect().frame(width: 200, height: 40).gradient(colors: ["red", "green", "blue"], start: [0, 1], end: [1, 0]).cornerRadius(20, curve: "continuous")
    Rect().frame(width: 120, height: 32).gradient(colors: ["red", "blue"], angle: 0).cornerRadius(999, curve: "continuous")
    Rect().frame(width: 100, height: 40).gradient(colors: ["red", "blue"], start: [0, 1])
}"#);
    // The start and end points as the angle of the line between them: up and to the right, then straight down.
    let angles: Vec<f64> = shot.gradients.iter().map(|gradient| match gradient.0 {
        GradientShape::Linear { angle } => angle,
        other => panic!("{other:?}"),
    }).collect();
    about(angles[0], (40.0_f64 / 200.).atan().to_degrees());
    assert_eq!(angles[1..], [90., 180.]);
    let shaded = shells(&shot);
    assert_eq!((shaded[0].3, shaded[0].4), ([20.; 4], true));
    assert_eq!((shaded[1].3, shaded[1].4), ([16.; 4], true));
}

// testShadowStyleAndPlainShadow
#[test]
fn a_styled_and_a_plain_shadow_keep_their_radius_offset_and_opacity() {
    let shot = still(r#"VStack {
    Rect().frame(width: 50, height: 50).fill("white").shadow(color: "red", radius: 10, x: 2, y: 4, opacity: 0.5)
    Rect().frame(width: 50, height: 50).fill("white").shadow(4)
}"#);
    let shadows: Vec<_> = shot.steps.iter().filter_map(|step| match *step {
        Step::Shadow { offset, radius, color, .. } => Some((offset, radius, color)),
        _ => None,
    }).collect();
    assert_eq!(shadows.len(), 2, "{:?}", shot.steps);
    assert_eq!((shadows[0].0, shadows[0].1), ([2., 4.], 10.));
    assert!((shadows[0].2[3] - 0.5).abs() < 0.01 && shadows[0].2[0] > shadows[0].2[2], "{:?}", shadows[0].2);
    assert_eq!(shadows[1].1, 4.);
    assert!((shadows[1].2[3] - 0.18).abs() < 0.01, "{:?}", shadows[1].2);
}

// BoxModelRenderTests

fn borders(shot: &Shot) -> Vec<(f64, f64, f64, Vec<f64>, [f64; 4])> {
    shot.steps.iter().filter_map(|step| match *step {
        Step::Border { shell, stroke } => Some((shell.frame.width, shell.frame.height, stroke.width, shot.dashes[stroke.dash.start as usize..][..stroke.dash.count as usize].to_vec(), shell.radii)),
        _ => None,
    }).collect()
}

// testDrawnBorderFollowsTheInsetCornersAndDisappearsAtZeroWidth
#[test]
fn a_drawn_border_follows_its_width_and_goes_at_zero() {
    let mut screen = open(r#"state width = 1
on thin() { width = 0.25 }
on none() { width = 0 }
VStack { Rect().frame(width: 31, height: 15).cornerRadius(2.5, curve: "drawn").border("accent", width: width) }"#, 300., 400.);
    let first = borders(&screen.at(1., ""));
    assert_eq!(first.len(), 1);
    assert_eq!((first[0].0, first[0].1, first[0].2), (31., 15., 1.));
    let thin = borders(&screen.at(2., "thin"));
    assert!(thin[0].2 > 0. && thin[0].2 < 1., "{thin:?}");
    assert!(borders(&screen.at(3., "none")).is_empty());
}

// testCornersBordersAndDash
#[test]
fn each_corner_and_a_dashed_border_keep_their_numbers() {
    let shot = still(r#"VStack {
    Rect().frame(width: 40, height: 20).fill(.blue).cornerRadius(topLeading: 6, topTrailing: 6)
    Rect().frame(width: 40, height: 20).fill(.blue).cornerRadius(10).cornerRadius(bottomLeading: 2)
    Rect().frame(width: 40, height: 20).border(.separator, 1, dash: [4, 2]).cornerRadius(4)
    Rect().frame(width: 40, height: 20).fill(.blue).cornerRadius(8)
}"#);
    let filled: Vec<_> = shells(&shot).iter().map(|s| s.3).collect();
    assert!(filled.contains(&[6., 6., 0., 0.]), "{filled:?}");
    assert!(filled.iter().any(|r| r.iter().filter(|&&r| r == 10.).count() == 3 && r.contains(&2.)), "{filled:?}");
    assert!(filled.contains(&[8.; 4]), "{filled:?}");
    let drawn = borders(&shot);
    assert_eq!(drawn.len(), 1);
    assert_eq!((drawn[0].2, drawn[0].3.clone(), drawn[0].4), (1., vec![4., 2.], [4.; 4]));
}

// testOversizedCornerRadiusClampsToACapsule
#[test]
fn an_oversized_corner_radius_is_a_capsule() {
    let shot = still(r##"VStack(spacing: 4) {
    HStack { Text("a") }.frame(width: 60, height: 26).background("#ff0000").cornerRadius(999)
    HStack { Text("b") }.frame(width: 60, height: 26).background("#ff0000").cornerRadius(999, curve: "continuous").clip()
    Rect().frame(width: 40, height: 20).background("#ff0000").cornerRadius(999)
    Rect().frame(width: 40, height: 20).background("#ff0000").cornerRadius(6)
}"##);
    let filled = shells(&shot);
    let radii: Vec<f64> = filled.iter().map(|s| s.3[0]).collect();
    for wanted in [13., 10., 6.] {
        assert!(radii.contains(&wanted), "{filled:?}");
    }
    assert!(radii.iter().all(|&r| r <= 13.), "{filled:?}");
    assert!(filled.iter().any(|s| s.3[0] == 13. && s.4), "{filled:?}");
}

// testADashedBorderFollowsACircle
#[test]
fn a_dashed_border_follows_a_circle() {
    let mut screen = open(r#"state dashed = true
on solid() { dashed = false }
VStack { Circle().fill(.yellow).border(.blue, 2, dash: dashed ? [4, 2] : []).frame(width: 40, height: 40) }"#, 300., 400.);
    let first = borders(&screen.at(1., ""));
    assert_eq!((first[0].0, first[0].1, first[0].2, first[0].3.clone(), first[0].4), (40., 40., 2., vec![4., 2.], [20.; 4]));
    let solid = borders(&screen.at(2., "solid"));
    assert_eq!((solid[0].2, solid[0].3.len()), (2., 0));
}

// testMarginLeavesTheHitAreaAlone
#[test]
fn a_margin_moves_the_shape_and_keeps_its_size() {
    let shot = still(r#"state taps = 0
VStack(spacing: 0, alignment: .leading) {
    Rect().frame(width: 100, height: 30).fill(.blue).margin(top: 20, leading: 20).onTap { taps += 1 }
}.frame(width: 300, height: 400).justify(.start)"#);
    let frame = shot.one().frame;
    assert_eq!((frame.x, frame.y, frame.width, frame.height), (20., 20., 100., 30.));
}

// RenderBugTests

/// Every shape and text, by place: what two pages that show the same draw.
fn picture(shot: &Shot) -> Vec<(u8, i64, i64, i64, i64)> {
    let mut all: Vec<_> = shot.drawn.iter().filter(|d| d.opacity > 0.).map(|d| {
        let f = d.frame;
        (d.kind as u8, (f.x * 100.).round() as i64, (f.y * 100.).round() as i64, (f.width * 100.).round() as i64, (f.height * 100.).round() as i64)
    }).collect();
    all.sort_unstable();
    all
}

/// Plays each handler to its end and holds the page against one opened in that state.
fn settles_like_fresh(source: &str, width: f64, height: f64, steps: &[(&str, &[(&str, &str)])]) {
    let mut screen = open(source, width, height);
    screen.at(1., "");
    for (number, (handler, state)) in steps.iter().enumerate() {
        let time = 2. + 10. * number as f64;
        screen.at(time, handler);
        let settled = picture(&screen.at(time + 5., ""));
        let mut changed = source.to_owned();
        for (from, to) in *state {
            assert!(changed.contains(from), "{from}");
            changed = changed.replacen(from, to, 1);
        }
        let fresh = picture(&open(&changed, width, height).at(1., ""));
        assert_eq!(settled, fresh, "after {handler}");
    }
}

// testAccordionRowsMoveWhenAnEarlierRowCloses
#[test]
fn accordion_rows_are_where_a_fresh_page_puts_them() {
    let source = r##"state open = 0
state faq = [["q": "One", "a": "First answer"], ["q": "Two", "a": "Second answer that is long enough to wrap onto a second line in the card"], ["q": "Three", "a": "Third"], ["q": "Four", "a": "Fourth"]]
on two() { open = 2 }
on shut() { open = -1 }
on one() { open = 1 }
VStack(spacing: 0, alignment: .leading) {
    for f, i in faq {
        if i > 0 { Rect().frame(height: 1).fillWidth().background("#0000001a") }
        VStack(spacing: 0, alignment: .leading) {
            HStack(spacing: 0) {
                Text(f.q).grow()
                Text(open == i ? "-" : "+").frame(width: 22, height: 22).background(open == i ? .blue : "#7f7f7f1f").cornerRadius(11)
            }.padding(v: 10).fillWidth().onTap { open = open == i ? -1 : i }
            if open == i { Text(f.a).color("#6e6e73").padding(bottom: 12) }
        }
    }
    Spacer()
}.padding(10).background("#ffffff")"##;
    settles_like_fresh(source, 400., 600., &[("two", &[("state open = 0", "state open = 2")]), ("shut", &[("state open = 0", "state open = -1")]), ("one", &[("state open = 0", "state open = 1")])]);
}

// testFilteredSortedAndHiddenRowsMove
#[test]
fn filtered_reversed_and_hidden_rows_are_where_a_fresh_page_puts_them() {
    let source = r##"state items = [["n": "a", "t": "x"], ["n": "b", "t": "y"], ["n": "c", "t": "x"], ["n": "d", "t": "y"], ["n": "e", "t": "x"]]
state tag = "all"
state showFirst = true
state reversed = false
on onlyY() { tag = "y" }
on every() { tag = "all" }
on hide() { showFirst = false }
on turn() { reversed = true }
VStack(spacing: 4, alignment: .leading) {
    if showFirst { Text("Header").padding(8).background("#eeeeee") }
    for it in reversed ? reverse(tag == "all" ? items : filterEq(items, "t", tag)) : (tag == "all" ? items : filterEq(items, "t", tag)) {
        HStack(spacing: 6) {
            Circle().frame(width: 8, height: 8).fill(.accent)
            Text(it.n)
            Spacer()
            Text(it.t).color(.secondary)
        }.padding(6)
    }
    Spacer()
}.background("#ffffff")"##;
    settles_like_fresh(source, 400., 600., &[
        ("onlyY", &[("state tag = \"all\"", "state tag = \"y\"")]),
        ("every", &[]),
        ("hide", &[("state showFirst = true", "state showFirst = false")]),
        ("turn", &[("state showFirst = true", "state showFirst = false"), ("state reversed = false", "state reversed = true")]),
    ]);
}

// testListRowsMoveWhenAnEarlierRowGrows
#[test]
fn list_rows_below_a_grown_row_are_where_a_fresh_page_puts_them() {
    let source = r##"state open = -1
on grow() { open = 1 }
on shut() { open = -1 }
ScrollView {
    List {
        for i in range(40) {
            VStack(spacing: 0, alignment: .leading) {
                Text("Row \(i)").padding(8)
                if open == i { Text("Details for row \(i)").padding(8) }
            }
        }
    }.background("#ffffff")
}"##;
    settles_like_fresh(source, 400., 600., &[("grow", &[("state open = -1", "state open = 1")]), ("shut", &[])]);
}

// testChildLayersFollowAContainerThatGainsALayerForAnimation
#[test]
fn a_child_moves_together_with_its_container() {
    let mut screen = open(r##"state y = 0
on down() { y = 48 }
ZStack(alignment: .topLeading) {
    ZStack(alignment: .topLeading) {
        Rect().frame(width: 40, height: 40).background("#ff0000")
    }.frame(width: 40, height: 40).opacity(1).animation(duration: 0.2).margin(leading: 12, top: y)
}.frame(width: 200, height: 200)"##, 400., 600.);
    let start = screen.at(1., "").one().frame;
    near(screen.at(2., "down").one().frame.y, start.y);
    let middle = screen.at(2.1, "").one().frame.y;
    assert!(middle > start.y && middle < start.y + 48., "{middle}");
    near(screen.at(3., "").one().frame.y, start.y + 48.);
}

// testAnAnimatedChildKeepsItsPlaceWhenItsContainerGainsOrLosesALayer
#[test]
fn a_child_keeps_its_place_when_its_container_stops_or_starts_animating() {
    let mut screen = open(r##"state d = 0.2
state y = 0
on jump() { d = 0; y = 24 }
on glide() { d = 0.2; y = 48 }
ZStack(alignment: .topLeading) {
    ZStack(alignment: .topLeading) {
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 40, height: 40).background("#ff0000")
        }.frame(width: 40, height: 40).opacity(1).animation(duration: 0.2)
    }.frame(width: 40, height: 40).animation(duration: d).margin(leading: 12, top: y)
}.frame(width: 200, height: 200)"##, 400., 600.);
    let start = screen.at(1., "").one().frame;
    near(screen.at(2., "jump").one().frame.y, start.y + 24.);
    near(screen.at(3., "glide").one().frame.y, start.y + 24.);
    let middle = screen.at(3.1, "").one().frame.y;
    assert!(middle > start.y + 24. && middle < start.y + 48., "{middle}");
}

// testGradientOnTextDrawsTheTextAboveTheGradient
#[test]
fn a_gradient_behind_a_text_is_drawn_under_it_and_goes_without_colours() {
    let mut screen = open(r##"state fill = true
on plain() { fill = false }
on shade() { fill = true }
VStack {
    Text("WWWW").font(size: 24, weight: .heavy).color("#ffffff").padding(8).gradient(colors: fill ? ["#ff0000", "#0000ff"] : [])
    Spacer()
}"##, 400., 600.);
    let order = |shot: &Shot| shot.drawn.iter().map(|d| d.kind).collect::<Vec<_>>();
    assert_eq!(order(&screen.at(1., "")), [Kind::Shade, Kind::Text]);
    assert_eq!(order(&screen.at(2., "plain")), [Kind::Text]);
    assert_eq!(order(&screen.at(3., "shade")), [Kind::Shade, Kind::Text]);
}

// ResizeStateTests

fn resized(meta: &str, size: Size) -> (f64, f64) {
    let source = format!("{meta}\nstate seenWidth = 300\nstate seenHeight = 400\nVStack(spacing: 0, alignment: .leading) {{\n    Rect().fill(.accent).frame(width: seenWidth, height: 10)\n    Rect().fill(.accent).frame(width: 10, height: seenHeight)\n}}.frame(width: 1000, height: 1000)");
    let mut screen = open(&source, 300., 400.);
    screen.at(1., "");
    screen.surface.viewport = size;
    let shot = screen.at(2., "");
    let fills = shot.fills();
    (fills[0].frame.width, fills[1].frame.height)
}

// testWidthStateIsRenderedInOneResizePassAndRepeatedSizeHasNoPass
#[test]
fn a_width_state_follows_the_view_in_whole_points() {
    assert_eq!(resized("meta widthState = \"seenWidth\"", Size { width: 420.75, height: 400. }).0, 420.);
}

// testHeightStateIsRenderedInOneResizePass
#[test]
fn a_height_state_follows_the_view_in_whole_points() {
    assert_eq!(resized("meta heightState = \"seenHeight\"", Size { width: 300., height: 520.75 }).1, 520.);
}

#[test]
fn a_size_state_keeps_what_a_handler_wrote_until_the_window_changes() {
    let mut screen = open(r#"meta widthState = "wide"
meta heightState = "tall"
state wide = 300
state tall = 500
on mark() { wide = 91 }
VStack(spacing: 0, alignment: .leading) {
    Rect().fill(.accent).frame(width: wide, height: 10)
    Rect().fill(.accent).frame(width: 10, height: tall)
}.frame(width: 1000, height: 1000)"#, 400., 700.);
    let mut sizes = |time, width, height, handler| {
        screen.surface.viewport = Size { width, height };
        let shot = screen.at(time, handler);
        [shot.fills()[0].frame.width, shot.fills()[1].frame.height]
    };
    assert_eq!(sizes(1., 400., 700., ""), [400., 700.]);
    assert_eq!(sizes(2., 160.5, 360.5, ""), [160., 360.]);
    assert_eq!(sizes(3., 160.5, 360.5, "mark"), [91., 360.]);
    assert_eq!(sizes(4., 160.5, 360.5, ""), [91., 360.]);
    assert_eq!(sizes(5., 400., 700., ""), [400., 700.]);
}

// testResizeWithoutMetaLeavesStateAloneAndOnlyLaysOutOnce
#[test]
fn a_resize_without_the_meta_leaves_the_states_alone() {
    assert_eq!(resized("", Size { width: 420., height: 520. }), (300., 400.));
}

// testResizeAppliesBreakpointInOnePassWithoutImplicitAnimation
#[test]
fn a_breakpoint_crossed_by_a_resize_swaps_the_views_at_once() {
    let mut screen = open(r#"meta widthState = "viewportWidth"
state viewportWidth = 300
VStack {
    if viewportWidth < 400 {
        Rect().fill(.accent).frame(width: 40, height: 20)
    } else {
        Rect().fill(.accent).frame(width: 80, height: 20)
    }
}"#, 300., 400.);
    near(screen.at(1., "").one().frame.width, 40.);
    screen.surface.viewport = Size { width: 420., height: 400. };
    let shot = screen.at(2., "");
    near(shot.one().frame.width, 80.);
    near(shot.one().opacity, 1.);
    assert!(shot.leaving.is_empty() && !shot.moves_on);
}

// ShortCircuitRenderTests

// testTheViewRedrawsWhenTheLeftSideFlips
#[test]
fn texts_behind_a_short_circuit_are_redrawn_when_the_left_side_flips() {
    let mut screen = open(r#"state gate = false
state value = 1
on two() { value = 2 }
on flip() { gate = true }
on off() { gate = false }
func label(x) = "value \(x)"
VStack(spacing: 1) {
    for i in range(3) {
        Text(gate && label(value + i) != "" ? label(value + i) : "off")
        Text(gate && value * 2 + i > 5 ? "big" : "small")
    }
}"#, 300., 400.);
    let widths = |shot: &Shot| shot.drawn.iter().map(|d| d.frame.width / 8.).collect::<Vec<_>>();
    let off = [3., 5., 3., 5., 3., 5.];
    assert_eq!(widths(&screen.at(1., "")), off);
    assert_eq!(widths(&screen.at(2., "two")), off);
    assert_eq!(widths(&screen.at(3., "flip")), [7., 5., 7., 5., 7., 3.]);
    assert_eq!(widths(&screen.at(4., "off")), off);
}

// DesktopMotionTests

// testOpposingSlidesKeepTheSelectionBarEdgesTogether
#[test]
fn opposing_slides_keep_the_edges_of_the_two_bars_together() {
    let mut screen = open(r##"state selected = false
on pick() { selected = true }
ZStack {
    if selected {
        Rect().frame(width: 380, height: 54).background("#112233").transition("slideTop/0.15/easeOutCirc|slideTop/0.15/easeOutCirc")
    } else {
        Rect().frame(width: 380, height: 54).background("#334455").transition("|slideBottom/0.15/easeOutCirc")
    }
}.frame(width: 380, height: 54).clip()"##, 380., 54.);
    screen.at(1., "");
    screen.at(2., "pick");
    for frame in 1..9 {
        let t = f64::from(frame) / 10.;
        let shot = screen.at(2. + 0.15 * t, "");
        let entering = shot.one().frame.y;
        let leaving = shot.leaving[0].offset[1];
        assert!((entering + 54. - leaving).abs() < 0.001, "{frame}: {entering} {leaving}");
        let circ = (1. - (1. - t) * (1. - t)).sqrt();
        assert!((leaving - 54. * circ).abs() < 0.1, "{frame}: {leaving} {circ}");
    }
}

// SlideTransitionTests

// testDrawnViewSlidesInAndOut
#[test]
fn a_drawn_view_slides_in_and_out_opaque() {
    let mut screen = open(r##"state open = false
on show() { open = true }
on hide() { open = false }
ZStack(alignment: .topLeading) {
    if open { Rect().background("#ff0000").frame(width: 120, height: 80).transition("slideRight/0.4/spring|slideRight/0.4/spring") }
}.frame(width: 300, height: 300)"##, 300., 300.);
    screen.at(1., "");
    screen.at(2., "show");
    let entering = screen.at(2.02, "").one().clone();
    near(entering.opacity, 1.);
    let rest = screen.at(3., "").one().frame.x;
    assert!(entering.frame.x > rest + 80. && entering.frame.x <= rest + 120., "{} {rest}", entering.frame.x);
    screen.at(4., "hide");
    let leaving = screen.at(4.2, "").leaving[0];
    assert!(leaving.offset[0] > 0. && leaving.offset[0] <= 120., "{leaving:?}");
    near(leaving.opacity, 1.);
    assert!(screen.at(5., "").leaving.is_empty());
}

// MediaGridZoomTests

const ZOOM: &str = r##"state columns = 3
state clipPhoto = false
state fade = 1
on six() { withAnimation(0.3) { columns = 6 } }
on four() { withAnimation(0.3) { columns = 4 } }
on five() { withAnimation(0.3) { columns = 5 } }
on dim() { withAnimation(0.3) { columns = 6; fade = 0.2 } }
on clipIt() { clipPhoto = true }
ScrollView {
    LazyGrid(columns: columns, spacing: 2) {
        for it in range(24) key it {
            ZStack {
                Rect().fill("#3366cc").fillWidth().fillHeight().clip(clipPhoto).opacity(fade)
                Rect().fill("#ffffff").frame(width: 18, height: 10).margin(4)
            }.frame(width: "100%").aspect(1).cornerRadius(columns < 4 ? 8 : 2).clip().animation(.snappy)
        }
    }
}"##;

/// The first `count` tiles: the wide fill of each.
fn tiles(shot: &Shot) -> Vec<Drawn> {
    shot.fills().into_iter().filter(|d| d.frame.width > 20.).cloned().collect()
}

fn badges(shot: &Shot) -> Vec<Drawn> {
    shot.fills().into_iter().filter(|d| d.frame.width <= 20.).cloned().collect()
}

fn zoomed() -> (Screen, Shot) {
    let mut screen = open(ZOOM, 360., 360.);
    let first = screen.at(1., "");
    (screen, first)
}

// testUniformGridZoomUsesOneTransformAndLeavesFillSublayersStill, testZoomKeepsStartAndEndGeometryAndClipping
#[test]
fn a_grid_zoom_starts_where_the_tiles_were_and_ends_on_the_new_layout() {
    let (mut screen, first) = zoomed();
    let start = screen.at(2., "six");
    near(tiles(&start)[1].frame.x, tiles(&first)[1].frame.x);
    near(tiles(&start)[1].frame.width, tiles(&first)[1].frame.width);
    let middle = tiles(&screen.at(2.1, ""))[1].frame;
    let done = screen.at(4., "");
    let end = tiles(&done)[1].frame;
    assert!(middle.width < tiles(&first)[1].frame.width && middle.width > end.width, "{middle:?} {end:?}");
    assert!((end.width - (360. - 10.) / 6.).abs() < 1., "{end:?}");
    assert!(!done.moves_on);
}

// testFillSharesTheSnappedTileEdgesAtBothScales, testMaskedPhotoClipFollowsTheTileAtTheEndOfZoom
#[test]
fn a_clipped_fill_keeps_the_edges_of_its_tile_while_zooming() {
    let (mut screen, _) = zoomed();
    screen.at(1.5, "clipIt");
    screen.at(2., "five");
    for time in [2.05, 2.15, 4.] {
        let shot = screen.at(time, "");
        let tile = &tiles(&shot)[3];
        assert!((tile.frame.width - tile.frame.height).abs() < 1., "{tile:?}");
    }
}

// testInterruptedZoomRetargetsFromThePresentedFrame
#[test]
fn an_interrupted_zoom_turns_from_where_the_tiles_are() {
    let (mut screen, _) = zoomed();
    screen.at(2., "six");
    let shown = tiles(&screen.at(2.05, ""))[2].frame;
    let turned = tiles(&screen.at(2.05, "four"))[2].frame;
    assert!((turned.x - shown.x).abs() < 1.5 && (turned.y - shown.y).abs() < 1.5 && (turned.width - shown.width).abs() < 1.5, "{shown:?} {turned:?}");
    let end = tiles(&screen.at(4., ""))[2].frame;
    assert!((end.width - (360. - 6.) / 4.).abs() < 1., "{end:?}");
}

// testBadgeKeepsItsOwnStartSizeWhileTheTileZooms, testSettledZoomClearsTheTransformAndMatchesLayout
#[test]
fn a_badge_keeps_its_size_while_its_tile_zooms() {
    let (mut screen, _) = zoomed();
    for (time, handler) in [(2., "six"), (2.1, ""), (4., "")] {
        let shot = screen.at(time, handler);
        let badge = &badges(&shot)[0];
        near(badge.frame.width, 18.);
        near(badge.frame.height, 10.);
    }
}

// testNonUniformResizeKeepsBoundsAnimation, testPlainGridCellWithoutSublayersKeepsBoundsAnimation
#[test]
fn a_shape_that_grows_taller_grows_without_stretching_its_width() {
    let mut screen = open(r##"state tall = false
on grow() { withAnimation(0.3) { tall = true } }
VStack { Rect().fill("#3366cc").frame(width: 80, height: tall ? 80 : 40).animation(.snappy) }"##, 120., 120.);
    screen.at(1., "");
    screen.at(2., "grow");
    let middle = screen.at(2.1, "").one().clone();
    near(middle.frame.width, 80.);
    near(middle.scale, 1.);
    assert!(middle.frame.height > 40. && middle.frame.height < 80., "{middle:?}");
}

// testIndependentOpacityAnimationStillRunsOnAZoomingTile
#[test]
fn an_opacity_change_plays_along_with_the_zoom() {
    let (mut screen, _) = zoomed();
    screen.at(2., "dim");
    let middle = tiles(&screen.at(2.1, ""))[0].opacity;
    assert!(middle > 0.2 && middle < 1., "{middle}");
    about(tiles(&screen.at(4., ""))[0].opacity, 0.2);
}

// testTilesEnteringTheViewportDuringZoomDoNotFlipFromNowhere, testOffscreenTilesDoNotAnimateAZoom
#[test]
fn tiles_that_were_out_of_sight_do_not_cross_the_window() {
    let (mut screen, first) = zoomed();
    let lowest = tiles(&first).iter().map(|d| d.frame.y).fold(0., f64::max);
    screen.at(2., "six");
    let middle = screen.at(2.1, "");
    let end = screen.at(4., "");
    for tile in tiles(&middle).iter().filter(|tile| !tiles(&first).iter().any(|old| old.element == tile.element)) {
        let last = tiles(&end).into_iter().find(|other| other.element == tile.element).unwrap();
        assert!(tile.frame.y >= last.frame.y.min(lowest) - 1., "{tile:?} {last:?}");
    }
}

// testDescendantStyleTransformSurvivesAZoom
#[test]
fn a_turned_badge_keeps_its_turn_through_a_zoom() {
    let source = r##"state columns = 3
on six() { withAnimation(0.3) { columns = 6 } }
ScrollView {
    LazyGrid(columns: columns, spacing: 2) {
        for it in range(6) key it {
            ZStack {
                Rect().fill("#3366cc").fillWidth().fillHeight()
                Rect().fill("#ffffff").frame(width: 18, height: 10).scale(0.8).rotation(12)
            }.frame(width: "100%").aspect(1).clip().animation(.snappy)
        }
    }
}"##;
    let mut screen = open(source, 360., 360.);
    let turns = |shot: &Shot| shot.steps.iter().filter_map(|step| match *step {
        Step::Group { effect: Effect::Transform(by), .. } if by.b != 0. => Some([by.a, by.b, by.c, by.d]),
        _ => None,
    }).collect::<Vec<_>>();
    let before = turns(&screen.at(1., ""));
    assert_eq!(before.len(), 6);
    screen.at(2., "six");
    assert_eq!(turns(&screen.at(2.1, ""))[0], before[0]);
}

// testVideoBadgeChildrenAreNotDoubleCounterScaledDuringZoom
#[test]
fn a_badge_with_a_text_keeps_its_size_and_so_does_what_it_holds() {
    let mut screen = open(r##"state columns = 3
on six() { withAnimation(0.3) { columns = 6 } }
ScrollView {
    LazyGrid(columns: columns, spacing: 2) {
        for it in range(18) key it {
            ZStack(align: .bottomTrailing) {
                Rect().fill("#3366cc").fillWidth().fillHeight()
                HStack(spacing: 2) {
                    Rect().fill("#ffffff").frame(width: 8, height: 8)
                    Text("0:44").font(size: 10).foreground("#ffffff")
                }.padding(h: 4, v: 2).background("#000000@0.6").cornerRadius(4).margin(4)
            }.frame(width: "100%").aspect(1).clip().animation(.snappy)
        }
    }
}"##, 360., 360.);
    let parts = |shot: &Shot| shot.drawn.iter().filter(|d| d.frame.width < 60.).map(|d| (d.frame.width, d.frame.height, d.scale)).take(3).collect::<Vec<_>>();
    let before = parts(&screen.at(1., ""));
    screen.at(2., "six");
    for (was, now) in before.iter().zip(parts(&screen.at(2.1, ""))) {
        assert!((was.0 - now.0).abs() < 1.5 && (was.1 - now.1).abs() < 1.5, "{was:?} {now:?}");
        near(now.2, 1.);
    }
}

// PlainViewFadeTests

/// How many shapes are still clear a tenth of a second after `on` turns true.
fn fading(document: &str) -> usize {
    let source = format!("state on = false\non show() {{ withAnimation(1) {{ on = true }} }}\n{document}");
    let mut screen = open(&source, 200., 200.);
    screen.at(1., "");
    screen.at(2., "show");
    screen.at(2.1, "").fills().iter().filter(|d| d.opacity < 0.999).count()
}

const RECTS: &str = "Rect().fill(.blue).frame(width: 40, height: 40) Rect().fill(.blue).frame(width: 40, height: 40)";

// testEachNewViewWithALayerFades
#[test]
fn each_new_drawn_view_fades_in() {
    assert_eq!(fading(&format!("ZStack {{ if on {{ VStack {{ {RECTS} }} }} }}")), 2);
    assert_eq!(fading(&format!("ZStack {{ if on {{ VStack {{ {RECTS} }}.background(\"#ff0000\") }} }}")), 3);
}

// testNoneOnAParentWithoutALayerStopsTheFadeOfItsNewViews
#[test]
fn a_none_transition_stops_the_fade_only_from_a_parent_that_draws_nothing() {
    assert_eq!(fading(&format!("VStack {{ if on {{ {RECTS} }} }}.transition(\"none\")")), 0);
    assert_eq!(fading(&format!("VStack {{ ZStack {{ if on {{ {RECTS} }} }} }}.transition(\"none\")")), 0);
    assert_eq!(fading(&format!("VStack {{ ZStack {{ if on {{ {RECTS} }} }}.background(\"#ff0000\") }}.transition(\"none\")")), 2);
}

// LayerMotionTests

// testColorAnimationFadesTheShadowWhileTheFrameSnaps
#[test]
fn a_colour_animation_fades_the_shadow_while_the_text_jumps() {
    let mut screen = open(r##"state covered = false
on cover() { covered = true }
ZStack(alignment: .topLeading) {
    Text("12").font(size: 14).shadow(color: "#000000", radius: 2, x: 0, y: 1, opacity: covered ? 0.42 : 0, path: false)
        .colorAnimation(duration: 0.45, curve: "easeInOut").margin(leading: covered ? 10 : 0)
}"##, 80., 80.);
    let shadow = |shot: &Shot| shot.steps.iter().find_map(|step| match *step {
        Step::Shadow { color, .. } | Step::Group { effect: Effect::Shadow { color, .. }, .. } => Some(f64::from(color[3])),
        _ => None,
    }).unwrap_or(0.);
    let text = |shot: &Shot| shot.drawn.iter().find(|d| d.kind == Kind::Text).unwrap().frame.x;
    let before = screen.at(1., "");
    near(shadow(&before), 0.);
    let start = screen.at(2., "cover");
    let middle = screen.at(2.225, "");
    let done = screen.at(2.5, "");
    near(text(&start), text(&done));
    assert!(shadow(&middle) > 0.05 && shadow(&middle) < 0.4, "{}", shadow(&middle));
    assert!((shadow(&done) - 0.42).abs() < 0.01 && !done.moves_on);
}

// SampledKeyframesTests

// testKeyframesThatShareTheirFirstTimeStartAtTheLastOfThem
#[test]
fn keyframes_that_share_their_first_time_start_at_the_last_of_them() {
    for sampled in ["true", "false"] {
        let source = format!(r#"Rect().frame(width: 10, height: 10).fill(.accent).opacity(0).keyframes(opacity: [0, 0, 1, 1], times: [0, 0, 0, 1], duration: 1, curve: "linear", since: 1, sampled: {sampled})"#);
        let shot = open(&source, 100., 100.).at(1., "");
        near(shot.one().opacity, 1.);
    }
}

// testARepaintDuringTheTrackKeepsTheSampledValues
#[test]
fn a_repaint_during_a_track_keeps_its_value() {
    let mut screen = open(r#"state tint = "red"
on paint() { tint = "blue" }
ZStack(alignment: .topLeading) {
    Rect().fill(tint).frame(width: 10, height: 10).opacity(0).keyframes(opacity: [0, 1], duration: 1, curve: "linear", since: 1, sampled: true)
}"#, 100., 100.);
    screen.at(1., "");
    let before = screen.at(1.3, "").one().opacity;
    about(before, 0.3);
    near(screen.at(1.3, "paint").one().opacity, before);
}

// KeyframeTrackTests

// ListUpdateAnimationTests

const ROWS: &str = r##"state ids = []
on fill() { ids = range(15) }
on add() { withAnimation(0.2) { ids = [0, 1, 2, 100, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14] } }
ScrollView {
    List(spacing: 0) {
        for item in ids key item {
            Rect().fill("#3366cc").frame(height: 44).fillWidth()
        }
    }
}"##;

// testInsertedRowFadesInWithEaseOutAndExistingRowsDoNot, testRowsRealizedByTheUpdateWithoutBeingNewDoNotFade
#[test]
fn only_an_inserted_row_fades_in_and_the_rows_below_slide() {
    let mut screen = open(ROWS, 400., 600.);
    screen.at(0.5, "fill");
    screen.at(1., "");
    screen.at(2., "add");
    let middle = screen.at(2.1, "");
    let clear: Vec<_> = middle.fills().into_iter().filter(|d| d.opacity < 0.999).collect();
    assert_eq!(clear.len(), 1, "{:?}", middle.drawn);
    assert!(clear[0].opacity > 0.5, "ease out is past half: {:?}", clear[0]);
    assert!(middle.fills().iter().any(|d| (d.frame.y / 44.).fract().abs() > 0.01), "rows below are on their way: {:?}", middle.drawn);
    let done = screen.at(2.21, "");
    assert!(done.fills().iter().all(|d| d.opacity > 0.999 && (d.frame.y / 44.).fract() == 0.));
}
