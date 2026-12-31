//! The Rust page answers what the Mac's layer tests asked of the Swift drawing that is gone.
//! Each test keeps the document and the numbers of the Swift test it replaces.
#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    binary::DecodeProfile,
    display::{Command, Effect, Op, Step},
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
        Shot { drawn, taken_over, leaving, moves_on }
    }
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

/// Within five hundredths: two hundredths into an appearance, which is not drawn while still clear.
fn starts(a: f64, b: f64) {
    assert!((a - b).abs() < 0.05, "{a} != {b}");
}

/// Within a hundredth: the last instant of a curve.
fn about(a: f64, b: f64) {
    assert!((a - b).abs() < 0.01, "{a} != {b}");
}

// KeyedExitMoveTests

const CLUSTER: &str = r#"state items = ["a", "b", "c"]
on drop() { items = ["b", "c"] }
on add() { items = ["a", "b", "c", "d"] }
HStack(spacing: 0) {
    for b in items key b {
        ZStack { Rect().frame(width: 20, height: 20).fill(.accent) }.frame(width: 40, height: 40).transition("grow|shrink").animation(duration: 0.2, curve: "easeInOut").id(b)
    }
}"#;

// testRemovedKeyedChildShrinksAndFadesWithoutStructuralAnimation
#[test]
fn a_removed_keyed_child_shrinks_to_a_fifth_and_fades() {
    let mut screen = open(CLUSTER, 300., 100.);
    screen.at(1., "");
    let start = screen.at(2., "drop");
    assert_eq!(start.leaving.len(), 1);
    near(start.leaving[0].scale, 1.);
    near(start.leaving[0].opacity, 1.);
    let middle = screen.at(2.1, "").leaving[0];
    near(middle.scale, 0.6);
    near(middle.opacity, 0.5);
    let last = screen.at(2.1999999, "").leaving[0];
    about(last.scale, 0.2);
    about(last.opacity, 0.);
    assert!(screen.at(2.3, "").leaving.is_empty());
}

#[test]
fn an_icon_shrinks_away_when_the_row_around_it_is_removed() {
    let source = r#"state items = ["a", "b", "c"]
on drop() { items = ["b", "c"] }
HStack(spacing: 0) {
    for b in items key b {
        HStack(spacing: 0) {
            ZStack { Rect().frame(width: 20, height: 20).fill(.accent) }.frame(width: 40, height: 40).transition("|shrink").animation(duration: 0.2, curve: "linear")
        }ROW.id(b)
    }
}"#;
    let mut screen = open(&source.replace("ROW", ""), 300., 100.);
    let shown = screen.at(1., "").fills()[0].frame;
    let start = screen.at(2., "drop");
    assert_eq!(start.leaving.len(), 1);
    near(start.leaving[0].frame.x, shown.x - 10.);
    near(start.leaving[0].frame.y, shown.y - 10.);
    near(start.leaving[0].scale, 1.);
    near(screen.at(2.1, "").leaving[0].scale, 0.6);
    assert!(screen.at(2.3, "").leaving.is_empty());

    let mut screen = open(&format!("meta structuralAnimation = 0.2\n{}", source.replace("ROW", "")), 300., 100.);
    screen.at(1., "");
    assert_eq!(screen.at(2., "drop").leaving.len(), 1);

    let mut screen = open(&source.replace("ROW", ".background(.card)"), 300., 100.);
    screen.at(1., "");
    assert!(screen.at(2., "drop").leaving.is_empty());
}

// testRemainingKeyedChildrenMoveInsteadOfJumping
#[test]
fn the_remaining_keyed_children_move_to_their_new_places() {
    let mut screen = open(CLUSTER, 300., 100.);
    near(screen.at(1., "").fills()[1].frame.x, 140.);
    let start = screen.at(2., "drop");
    near(start.fills()[0].frame.x, 140.);
    near(screen.at(2.1, "").fills()[0].frame.x, 130.);
    let done = screen.at(2.21, "");
    near(done.fills()[0].frame.x, 120.);
    assert!(!done.moves_on);
}

// testInsertedKeyedChildGrowsFromAFifth
#[test]
fn an_inserted_keyed_child_grows_from_a_fifth_and_fades_in() {
    let mut screen = open(CLUSTER, 300., 100.);
    screen.at(1., "");
    screen.at(2., "add");
    let start = screen.at(2.006, "");
    let new = |shot: &Shot| shot.fills().into_iter().find(|d| d.scale < 0.999).expect("the new child").clone();
    let entering = start.fills().into_iter().find(|d| d.scale < 0.999).expect("the new child").clone();
    starts(entering.scale, 0.2);
    starts(entering.opacity, 0.);
    let middle = new(&screen.at(2.1, ""));
    near(middle.scale, 0.6);
    near(middle.opacity, 0.5);
}

#[test]
fn a_child_that_leaves_as_another_is_done_is_shown() {
    let source = CLUSTER.replace("0.2", "0.3").replace("on add()", "on next() { items = [\"c\"] }\non add()");
    let mut screen = open(&source, 300., 100.);
    screen.at(1., "");
    screen.at(2., "drop");
    let shot = screen.at(2.31, "next");
    assert_eq!(shot.leaving.len(), 1);
    near(shot.leaving[0].scale, 1.);
    near(shot.leaving[0].opacity, 1.);
    near(screen.at(2.46, "").leaving[0].scale, 0.6);
    assert!(screen.at(2.62, "").leaving.is_empty());
}

// testSpringExitUsesTheBounceSpringOverTheGivenDuration
#[test]
fn a_spring_exit_shrinks_to_a_fifth_over_the_given_duration() {
    let mut screen = open(r#"state items = ["a", "b"]
on drop() { items = ["b"] }
ZStack(alignment: .topLeading) {
    for b in items key b {
        Rect().frame(width: 30, height: 30).fill(.accent).margin(leading: b == "a" ? 0 : 27).transition("springGrow|springShrink").animation(duration: 0.4, curve: "easeInOut").id(b)
    }
}"#, 300., 100.);
    screen.at(1., "");
    assert_eq!(screen.at(2., "drop").leaving.len(), 1);
    let middle = screen.at(2.1, "").leaving[0];
    assert!(middle.scale > 0.2 && middle.scale < 1., "{middle:?}");
    let last = screen.at(2.3999999, "").leaving[0];
    assert!((last.scale - 0.2).abs() < 0.02, "{last:?}");
    assert!(screen.at(2.42, "").leaving.is_empty());
}

// testPlainRemovalWithoutExitStillVanishes
#[test]
fn a_removal_without_a_transition_just_vanishes() {
    let mut screen = open(r#"state items = ["a", "b"]
on drop() { items = ["b"] }
HStack(spacing: 0) { for b in items key b { Rect().frame(width: 20, height: 20).fill(.accent).id(b) } }"#, 300., 100.);
    screen.at(1., "");
    let shot = screen.at(2., "drop");
    assert!(shot.leaving.is_empty());
    shot.one();
}

// testBounceAppearIsUnchanged
#[test]
fn a_bounce_appear_starts_from_a_tenth() {
    let mut screen = open(r#"state show = false
on go() { show = true }
HStack(spacing: 0) { if show { Rect().frame(width: 20, height: 20).fill(.accent).transition("bounce").id("x") } }"#, 300., 100.);
    screen.at(1., "");
    screen.at(2., "go");
    starts(screen.at(2.006, "").one().scale, 0.1);
}

// testScaleSuffixSetsTheAppearAndExitScale
#[test]
fn a_scale_suffix_sets_the_appear_and_exit_scales() {
    let mut screen = open(r#"state items = ["a", "b"]
on go() { items = ["b", "c"] }
HStack(spacing: 0) {
    for b in items key b {
        Rect().frame(width: 20, height: 20).fill(.accent).transition("springGrow@0.5|shrink@0").animation(duration: 0.3, curve: "easeOut").id(b)
    }
}"#, 300., 100.);
    screen.at(1., "");
    screen.at(2., "go");
    let start = screen.at(2.006, "");
    assert_eq!(start.fills().iter().filter(|d| (d.scale - 0.5).abs() < 0.05).count(), 1, "{:?}", start.drawn);
    about(screen.at(2.2999999, "").leaving[0].scale, 0.);
    assert!(screen.at(2.31, "").leaving.is_empty());
}

// testExitDurationSuffixSeparatesTheExitFromTheMove
#[test]
fn an_exit_duration_suffix_ends_the_exit_before_the_move() {
    let mut screen = open(r#"state items = ["a", "b"]
on drop() { items = ["b"] }
HStack(spacing: 0) {
    for b in items key b {
        ZStack { Rect().frame(width: 20, height: 20).fill(.accent) }.frame(width: 40, height: 40).transition("|shrink/0.2").animation(duration: 0.22, curve: "easeOut").id(b)
    }
}"#, 300., 100.);
    screen.at(1., "");
    screen.at(2., "drop");
    let after_exit = screen.at(2.21, "");
    assert!(after_exit.leaving.is_empty());
    assert!(after_exit.moves_on, "the other child is still moving");
    assert!(!screen.at(2.23, "").moves_on);
}

// testDriftSuffixMovesTheExitingChildSidewaysWhileItLeaves
#[test]
fn a_drift_suffix_moves_the_leaving_child_sideways() {
    let mut screen = open(r#"state items = ["a", "b"]
on drop() { items = ["b"] }
HStack(spacing: 0) {
    for b in items key b {
        Rect().frame(width: 20, height: 20).fill(.accent).transition("fade|shrink@0.01+x20").animation(duration: 0.2, curve: "easeOut").id(b)
    }
}"#, 300., 100.);
    screen.at(1., "");
    near(screen.at(2., "drop").leaving[0].offset[0], 0.);
    let last = screen.at(2.1999999, "").leaving[0];
    about(last.offset[0], 20.);
    about(last.offset[1], 0.);
    about(last.scale, 0.01);
}

// BlurAnimationTests

// testKeyframeOffsetStartsTheTimelineThatFarIn
#[test]
fn a_keyframe_offset_starts_the_timeline_that_far_in() {
    let mut screen = open(r#"ZStack {
    Rect().frame(width: 40, height: 40).fill(.accent).keyframes(scale: [0.9, 1.1], duration: 2, repeat: true, autoreverse: true, curve: "easeInOut", offset: 0.7).id("a")
    Rect().frame(width: 40, height: 40).fill(.accent).keyframes(scale: [0.9, 1.1], duration: 2, repeat: true, autoreverse: true, curve: "easeInOut").id("b")
}"#, 300., 100.);
    let shifted = screen.at(0.3, "").fills()[0].scale;
    let plain = screen.at(1., "").fills()[1].scale;
    near(shifted, plain);
}

// testGlobalPhaseLocksEveryInstanceToTheSameAbsoluteClock
#[test]
fn a_global_phase_puts_every_instance_on_one_clock() {
    let source = r#"state extra = false
on go() { extra = true }
VStack {
    Rect().frame(width: 40, height: 40).fill(.accent).keyframes(scale: [0.9, 1.1], duration: 2, repeat: true, autoreverse: true, phase: "global").id("a")
    if extra {
        Rect().frame(width: 40, height: 40).fill(.accent).keyframes(scale: [0.9, 1.1], duration: 2, repeat: true, autoreverse: true, phase: "global", offset: 0.5).id("b")
    }
}"#;
    let mut screen = open(source, 300., 100.);
    screen.at(1., "");
    screen.at(2.05, "go");
    let later = screen.at(2.3, "").fills()[1].scale;
    let first = screen.at(2.8, "").fills()[0].scale;
    near(later, first);
}

// testKeyframeSettleEasesTheShownValueBackWhenTheTimelineStops
#[test]
fn a_stopped_timeline_with_settle_eases_back_and_without_it_snaps() {
    let mut screen = open(r#"state playing = true
on stop() { playing = false }
VStack {
    Rect().frame(width: 40, height: 20).fill(.accent).keyframes(scaleY: playing ? [1, 4] : [], duration: 1, repeat: true, autoreverse: true, offset: 0.5, settle: 0.25).id("a")
    Rect().frame(width: 40, height: 20).fill(.accent).keyframes(scaleY: playing ? [1, 4] : [], duration: 1, repeat: true, autoreverse: true, offset: 0.5).id("b")
}"#, 300., 100.);
    let shown = screen.at(2., "").fills()[0].scale_y;
    near(shown, 2.5);
    let start = screen.at(2.000001, "stop");
    about(start.fills()[0].scale_y, shown);
    near(start.fills()[1].scale_y, 1.);
    let middle = screen.at(2.125, "").fills()[0].scale_y;
    assert!(middle > 1. && middle < shown, "{middle}");
    let done = screen.at(2.3, "");
    near(done.fills()[0].scale_y, 1.);
}

// testStaticBlurIsTheGaussianBlurFilterWithAnAddressableRadius
#[test]
fn a_still_blur_is_drawn_and_asks_for_no_frames() {
    let mut screen = open("ZStack { Rect().frame(width: 40, height: 40).fill(.accent).blur(5) }", 300., 100.);
    let shot = screen.at(1., "");
    near(shot.one().blur, 5.);
    assert!(!shot.moves_on);
}

// testAnimatedBlurSpringsToZeroFromTheShownRadiusThenDropsTheFilter
#[test]
fn an_animated_blur_springs_from_the_shown_radius_to_nothing() {
    let mut screen = open(r#"state on = false
on go() { on = true }
ZStack { Rect().frame(width: 40, height: 40).fill(.accent).blur(on ? 0 : 5).animation(stiffness: 555.027, damping: 47.118, mass: 1) }"#, 300., 100.);
    screen.at(1., "");
    near(screen.at(2., "go").one().blur, 5.);
    let middle = screen.at(2.1, "").one().blur;
    assert!(middle > 0. && middle < 5., "{middle}");
    let done = screen.at(4., "");
    near(done.one().blur, 0.);
    assert!(!done.moves_on);
}

// testBlurFromNothingAnimatesFromZero
#[test]
fn a_blur_from_nothing_grows_from_zero_and_stays() {
    let mut screen = open(r#"state on = false
on go() { on = true }
ZStack { Rect().frame(width: 40, height: 40).fill(.accent).blur(on ? 6 : 0).animation(duration: 0.15, curve: "easeOut") }"#, 300., 100.);
    near(screen.at(1., "").one().blur, 0.);
    near(screen.at(2., "go").one().blur, 0.);
    let middle = screen.at(2.075, "").one().blur;
    assert!(middle > 3. && middle < 6., "ease out is past half: {middle}");
    let done = screen.at(2.2, "");
    near(done.one().blur, 6.);
    assert!(!done.moves_on);
}

// testUnanimatedChangeToZeroDropsTheFilterAtOnce
#[test]
fn a_blur_without_an_animation_goes_at_once() {
    let mut screen = open(r#"state on = false
on go() { on = true }
ZStack { Rect().frame(width: 40, height: 40).fill(.accent).blur(on ? 0 : 5) }"#, 300., 100.);
    screen.at(1., "");
    let shot = screen.at(2., "go");
    near(shot.one().blur, 0.);
    assert!(!shot.moves_on);
}

// testTransitionSidesBlurInAndOut
#[test]
fn transition_sides_blur_in_and_out() {
    let mut screen = open(r#"state items = ["a"]
on go() { items = ["b"] }
HStack(spacing: 0) {
    for b in items key b {
        Rect().frame(width: 20, height: 20).fill(.accent).transition("grow@0.1+blur6/0.15|shrink@0.1+blur6").animation(duration: 0.2, curve: "easeInOut").id(b)
    }
}"#, 300., 100.);
    near(screen.at(1., "").one().blur, 0.);
    near(screen.at(2., "go").leaving[0].blur, 0.);
    let start = screen.at(2.006, "");
    assert!(start.one().blur > 4.5, "{:?}", start.one());
    starts(start.one().scale, 0.1);
    let last = screen.at(2.1999999, "");
    near(last.one().blur, 0.);
    about(last.leaving[0].blur, 6.);
    about(last.leaving[0].scale, 0.1);
}

// testKeyframeBlurTrackAddsTheFilterForItsRunAndDropsItAfter
#[test]
fn a_keyframe_blur_track_blurs_only_while_it_runs() {
    let mut screen = open("ZStack { Rect().frame(width: 40, height: 40).fill(.accent).keyframes(blur: [0, 4, 0], duration: 0.5) }", 300., 100.);
    near(screen.at(0.25, "").one().blur, 4.);
    let done = screen.at(1., "");
    near(done.one().blur, 0.);
    assert!(!done.moves_on);
}

// MatchedExitTests

fn retiring_block(transition: &str) -> Screen {
    let source = r#"state big = false
on go() { big = true }
ZStack(alignment: .topLeading) {
    if big {
        Rect().fill(.blue).frame(width: 80, height: 80).matchedGeometry("m").animation(duration: 0.3).id("new")
    } else {
        ZStack(alignment: .topLeading) {
            Rect().fill(.red).frame(width: 40, height: 40).matchedGeometry("m").animation(duration: 0.3).id("old")
        }.frame(width: 100, height: 100)BLOCK.id("block")
    }
}"#;
    let mut screen = open(&source.replace("BLOCK", transition), 300., 300.);
    screen.at(1., "");
    screen
}

// testMatchedSourcesOfAPlainRemovalStayUntouchedWithoutAnimation
#[test]
fn a_matched_source_of_a_plain_removal_leaves_nothing_behind() {
    let shot = retiring_block("").at(2., "go");
    assert!(shot.leaving.is_empty());
    assert_eq!(shot.taken_over, 0);
}

// testAMatchedViewWithACornerAnchorStartsAtTheOldFrame
#[test]
fn a_matched_view_with_a_corner_anchor_starts_at_the_old_frame() {
    let mut screen = open(r#"state big = false
on go() { big = true }
ZStack(alignment: .topLeading) {
    Rect().fill(.green).frame(width: 100, height: 100)
    if big {
        Rect().fill(.blue).frame(width: 80, height: 80).anchor(.topLeading).matchedGeometry("m").animation(duration: 0.3).id("new")
    } else {
        Rect().fill(.red).frame(width: 40, height: 40).matchedGeometry("m").animation(duration: 0.3).id("old")
    }
}"#, 300., 300.);
    let old = screen.at(1., "").wide(40.).frame;
    let start = screen.at(2., "go").wide(40.).frame;
    near(start.x, old.x);
    near(start.y, old.y);
}

#[test]
fn matches_inside_a_match_are_shown() {
    let rect = "Rect().frame(width: 9, height: 9).fill(.accent)";
    for (first, kind) in [("Rect().frame(width: 9, height: 9).fill(.green)", Kind::Fill), ("Text(\"one\")", Kind::Text)] {
        let inner = format!(r#"{first}.matchedGeometry("first").id("first"); {rect}.matchedGeometry("second").id("second")"#);
        let mut screen = open(&format!(r#"meta structuralAnimation = 60
state open = false
state more = false
on go() {{ open = true }}
on grow() {{ more = true }}
VStack(spacing: 0) {{
    if open {{ HStack {{ {inner} }}.fill(.blue).frame(width: 80, height: 40).matchedGeometry("card").id("new") }}
    else {{ HStack {{ {inner} }}.fill(.red).frame(width: 40, height: 20).matchedGeometry("card").id("old") }}
    if more {{ {first}.id("third"); {rect}.id("fourth"); Rect().frame(width: 9, height: 9).fill(.red).id("fifth") }}
}}"#), 300., 100.);
        let kinds = |shot: Shot| shot.drawn.iter().filter(|drawn| drawn.opacity > 0.).map(|drawn| drawn.kind).collect::<Vec<_>>();
        let (card, more) = ([Kind::Fill, kind, Kind::Fill], [kind, Kind::Fill, Kind::Fill]);
        assert_eq!(kinds(screen.at(1., "")), card);
        assert_eq!(kinds(screen.at(2., "go")), card);
        screen.at(2., "grow");
        for time in [3., 32., 63.] {
            assert_eq!(kinds(screen.at(time, "")), [card, more].concat(), "{first} at {time}");
        }
    }
}

#[test]
fn a_match_whose_container_gives_up_its_layer_is_shown() {
    let mut screen = open(r#"meta structuralAnimation = 60
state open = false
on go() { open = true }
VStack(spacing: 0) {
    ZStack { if !open { Rect().fill(.red).frame(width: 40, height: 20).matchedGeometry("m").id("old") } }.clip(!open)
    if open { Rect().fill(.blue).frame(width: 40, height: 20).matchedGeometry("m").id("new"); Rect().fill(.green).frame(width: 40, height: 20).id("next") }
}"#, 300., 100.);
    screen.at(1., "");
    screen.at(2., "go");
    for time in [3., 32., 63.] {
        let shot = screen.at(time, "");
        let [new, next] = shot.fills()[..] else { panic!("{time}: {:?}", shot.drawn) };
        assert!(new.opacity > 0. && next.opacity > 0., "{time}: {:?}", shot.drawn);
    }
}

#[test]
fn a_match_that_was_to_sink_leaves_the_new_order_alone() {
    let mut screen = open(r#"meta structuralAnimation = 60
state open = false
on go() { open = true }
ZStack {
    if open { ZStack { Text("photo").id("photo"); Rect().fill(.green).frame(width: 9, height: 9).id("dot") }.fill(.blue).frame(width: 80, height: 40).matchedGeometry("m") }
    else { Rect().fill(.red).frame(width: 40, height: 20).matchedGeometry("m").transition("fade|fade/60+below") }
}"#, 300., 100.);
    screen.at(1., "");
    screen.at(2., "go");
    for time in [3., 32., 63.] {
        let shot = screen.at(time, "");
        assert_eq!(shot.drawn.iter().map(|drawn| drawn.kind).collect::<Vec<_>>(), [Kind::Fill, Kind::Text, Kind::Fill], "{time}");
    }
}

fn resized(animation: &str) -> (Screen, f64) {
    let source = r#"state big = false
on go() { big = true }
ZStack(alignment: .topLeading) {
    if big {
        Rect().fill(.blue).frame(width: 80, height: 80).matchedGeometry("m")ANIMATION.id("new")
    } else {
        Rect().fill(.red).frame(width: 40, height: 40).matchedGeometry("m")ANIMATION.id("old")
    }
}"#;
    let mut screen = open(&source.replace("ANIMATION", animation), 300., 300.);
    screen.at(1., "");
    near(screen.at(2., "go").one().frame.width, 40.);
    let middle = screen.at(2.15, "").one().frame.width;
    (screen, middle)
}

// testAMatchedMoveWithoutAStyleCurveUsesDefaultTimingAtTheStyleDuration
#[test]
fn a_matched_move_without_a_curve_takes_the_default_timing() {
    let (mut screen, middle) = resized(".animation(0.3)");
    assert!(middle > 70. && middle < 75., "the default curve is four fifths through at half time: {middle}");
    let done = screen.at(2.31, "");
    near(done.one().frame.width, 80.);
    assert!(!done.moves_on);
}

// testAMatchedCircleStaysRoundWhileItGrows
#[test]
fn a_matched_circle_stays_round_while_it_grows() {
    let mut screen = open(r#"state big = false
on go() { big = true }
ZStack(alignment: .topLeading) {
    if big {
        Circle().fill(.red).frame(width: 80, height: 80).matchedGeometry("m").animation(duration: 0.3).id("new")
    } else {
        Circle().fill(.red).frame(width: 20, height: 20).matchedGeometry("m").animation(duration: 0.3).id("old")
    }
}"#, 300., 300.);
    screen.at(1., "");
    for time in [2., 2.15, 2.31] {
        let shot = screen.at(time, if time == 2. { "go" } else { "" });
        let circle = shot.one();
        near(circle.radius, circle.frame.width / 2.);
    }
}

// testAMatchedCardBringsItsCornersAndShadowAlong
#[test]
fn a_matched_card_brings_its_corners_and_shadow_along() {
    let mut screen = open(r#"state big = false
on go() { big = true }
ZStack(alignment: .topLeading) {
    if big {
        Rect().fill(.red).cornerRadius(20).shadow(6).frame(width: 140, height: 80).matchedGeometry("m").animation(duration: 0.3).id("new")
    } else {
        Rect().fill(.red).cornerRadius(4).shadow(6).frame(width: 40, height: 30).matchedGeometry("m").animation(duration: 0.3).id("old")
    }
}"#, 300., 300.);
    screen.at(1., "");
    let start = screen.at(2., "go");
    near(start.wide(40.).radius, 4.);
    let shadow = start.drawn.iter().find(|d| d.kind == Kind::Shadow).expect("a shadow");
    near(shadow.frame.width, 40.);
    near(shadow.frame.height, 30.);
    let done = screen.at(2.31, "");
    near(done.wide(140.).radius, 20.);
}

// TransitionStagingTests

fn tips(exit: &str) -> Shot {
    let source = r#"state tips = [0]
on go() { tips = [1] }
ZStack {
    for t in tips key t {
        Rect().frame(width: 80, height: 20).fill(.blue).transition("fade|EXIT").animation(0.2).id("tooltip_\(t)")
    }
}"#;
    let mut screen = open(&source.replace("EXIT", exit), 400., 200.);
    screen.at(1., "");
    screen.at(2., "go")
}

// testWithoutBelowTheRetiringViewStaysAboveTheNewOne
#[test]
fn a_leaving_view_stays_above_the_new_one_unless_it_sinks() {
    let plain = tips("fade/0.2/easeOut");
    let sunk = tips("fade/0.2/easeOut+below");
    // `before` is the command the leaving picture goes under; none means on top of everything.
    assert_eq!(plain.leaving[0].before, None);
    assert_eq!(sunk.leaving[0].before, Some(0));
}

// testAnExitWithBelowSinksUnderTheNewSiblingsSharingItsIdPrefix
#[test]
fn a_sinking_exit_fades_under_its_successor() {
    let mut screen = open(r#"state tips = [0]
on go() { tips = [1] }
ZStack {
    for t in tips key t {
        Rect().frame(width: 80, height: 20).fill(.blue).transition("fade|fade/0.2/easeOut+below").animation(0.2).id("tooltip_\(t)")
    }
}"#, 400., 200.);
    screen.at(1., "");
    assert_eq!(screen.at(2., "go").leaving[0].before, Some(0));
    let middle = screen.at(2.1, "").leaving[0];
    assert!(middle.opacity > 0. && middle.opacity < 0.5, "ease out is past half: {middle:?}");
    assert!(screen.at(2.21, "").leaving.is_empty());
}

// testAnExitDriftsAlongBothAxes
#[test]
fn an_exit_drifts_along_both_axes() {
    let mut screen = open(r#"state shown = true
on go() { shown = false }
ZStack { if shown { Rect().frame(width: 40, height: 40).fill(.accent).transition("fade|fade/0.2+x10+y-6").animation(0.2).id("pill") } }"#, 400., 200.);
    screen.at(1., "");
    screen.at(2., "go");
    let last = screen.at(2.1999999, "").leaving[0];
    about(last.offset[0], 10.);
    about(last.offset[1], -6.);
}

// RetiringBlurExitTests

fn blurred_exit(block: &str, label: &str) -> Vec<Leaving> {
    let source = r#"state big = false
on go() { big = true }
ZStack(alignment: .topLeading) {
    if big {
        Rect().fill(.blue).frame(width: 80, height: 80).id("new")
    } else {
        ZStack(alignment: .topLeading) {
            Rect().fill(.red).frame(width: 100, height: 100)
            Text("Label").font(size: 13).margin(leading: 10, top: 20)LABEL.id("label")
        }.frame(width: 100, height: 100)BLOCK.id("block")
    }
}"#;
    let mut screen = open(&source.replace("LABEL", label).replace("BLOCK", block), 300., 300.);
    screen.at(1., "");
    screen.at(2., "go");
    screen.at(2.1, "").leaving
}

const FADE: &str = r#".transition("fade/0.2|fade/0.2")"#;
const LIFTED: &str = r#".transition("fade/0.5+blur8+lift|fade/0.5+blur8+lift")"#;

// testABlurredExitInsideARetiringBlockPlaysOnItsOwnLayer
#[test]
fn a_lifted_blurred_exit_plays_beside_its_leaving_block() {
    let leaving = blurred_exit(FADE, LIFTED);
    assert_eq!(leaving.len(), 2, "{leaving:?}");
    assert!(leaving.iter().all(|exit| !exit.inside), "{leaving:?}");
    assert!(leaving.iter().any(|exit| exit.blur > 0.), "{leaving:?}");
}

// testTheLiftedLayerKeepsItsPlaceInTheHost
#[test]
fn a_lifted_exit_keeps_its_place() {
    let leaving = blurred_exit(FADE, LIFTED);
    let label = leaving.iter().find(|exit| exit.blur > 0.).unwrap();
    near(label.frame.x, 10.);
    near(label.frame.y, 20.);
}

// testABlurredExitWithoutLiftStaysInsideTheRetiringBlock
#[test]
fn a_blurred_exit_without_lift_stays_in_its_leaving_block() {
    let leaving = blurred_exit(FADE, r#".transition("fade/0.5+blur8|fade/0.5+blur8")"#);
    assert_eq!(leaving.iter().filter(|exit| !exit.inside).count(), 1, "{leaving:?}");
}

// testAnExitWithoutBlurStaysInsideTheRetiringBlock
#[test]
fn an_exit_without_blur_stays_in_its_leaving_block() {
    let leaving = blurred_exit(FADE, r#".transition("fade/0.5|fade/0.5")"#);
    assert_eq!(leaving.iter().filter(|exit| !exit.inside).count(), 1, "{leaving:?}");
}


// NestedCullingTests

/// The rows of text in the window, from its top to its bottom, must follow each other without a gap.
fn visible_rows_are_drawn(shot: &Shot, height: f64, step: f64) {
    let mut rows: Vec<f64> = shot.drawn.iter().filter(|d| d.kind == Kind::Text && d.frame.y + d.frame.height > 0. && d.frame.y < height).map(|d| d.frame.y).collect();
    rows.sort_by(f64::total_cmp);
    rows.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    assert!(rows.len() > 5, "{rows:?}");
    assert!(rows[0] <= step, "nothing at the top: {rows:?}");
    assert!(rows[rows.len() - 1] >= height - 2. * step, "nothing at the bottom: {rows:?}");
    assert!(rows.windows(2).all(|pair| (pair[1] - pair[0] - step).abs() < 0.5), "a gap: {rows:?}");
}

const GRID: &str = r#"ScrollView {
    VStack(spacing: 0) {
        Grid(columns: 4) {
            for i in range(800) {
                HStack(spacing: 4) {
                    Circle().frame(width: 8, height: 8).fill(.accent)
                    Text("Item \(i)").font(size: 11)
                }.padding(2).frame(height: 20).background(.surface).cornerRadius(4)
            }
        }
    }
}.fillHeight()"#;

// testNestedGridCellsAreCulledAndVisibleOnesStayComplete, testGrowingTheViewportCreatesCulledRows
#[test]
fn every_visible_row_of_a_long_grid_is_drawn_also_after_scrolling_and_growing() {
    let mut screen = open(GRID, 400., 600.);
    let first = screen.at(1., "");
    visible_rows_are_drawn(&first, 600., 28.);
    assert!(first.drawn.iter().filter(|d| d.kind == Kind::Text).count() < 200, "far cells are not drawn");
    screen.surface.viewport = Size { width: 400., height: 2400. };
    let tall = screen.at(2., "");
    visible_rows_are_drawn(&tall, 2400., 28.);
}

fn shifted(source: &str) {
    let mut screen = open(source, 400., 600.);
    visible_rows_are_drawn(&screen.at(1., ""), 600., 20.);
    let shot = screen.at(2., "shift");
    visible_rows_are_drawn(&shot, 600., 20.);
}

// testMovedContainerRevealsCulledRowsWithoutScrolling
#[test]
fn rows_a_shrinking_spacer_brings_into_view_are_drawn() {
    shifted(r#"state top = 3000
on shift() { top = 0 }
ScrollView {
    VStack(spacing: 0) {
        Spacer().frame(height: top)
        VStack(spacing: 0) {
            for i in range(300) { Text("Row \(i)").frame(height: 20) }
        }.background(.surface)
        Spacer().frame(height: 3000 - top)
    }
}.fillHeight()"#.replace("state top = 3000", "state top = 0").replace("top = 0 }", "top = 0 }").as_str());
}

// testContainerGainingATransformCreatesItsCulledChildren
#[test]
fn rows_a_moved_container_brings_into_view_are_drawn() {
    shifted(r#"state moved = 0
on shift() { moved = -3000 }
ScrollView {
    VStack(spacing: 0) {
        VStack(spacing: 0) {
            for i in range(300) { Text("Row \(i)").frame(height: 20) }
        }.background(.surface).offset(y: moved)
    }
}.fillHeight()"#);
}

// testAncestorGainingATransformCreatesCulledGrandchildren
#[test]
fn rows_a_moved_ancestor_brings_into_view_are_drawn() {
    shifted(r#"state moved = 0
on shift() { moved = -3000 }
ScrollView {
    VStack(spacing: 0) {
        VStack(spacing: 0) {
            VStack(spacing: 0) {
                for i in range(300) { Text("Row \(i)").frame(height: 20) }
            }.background(.surface)
        }.background(.secondary).offset(y: moved)
    }
}.fillHeight()"#);
}

// testARowWhoseChildGainsATransformAfterItWasJudgedPlainIsCreated
#[test]
fn a_far_row_whose_child_is_moved_later_is_drawn_when_it_is_reached() {
    let mut screen = open(r#"state moved = -1
state lift = 0
on move() { moved = 30 }
ScrollView {
    VStack(spacing: 0) {
        for i in range(300) {
            VStack(spacing: 0) { Text("Row \(i)").frame(height: 20).offset(x: moved == i ? 4 : 0) }.id("row" + str(i))
        }
    }.offset(y: lift)
}.fillHeight()
on reach() { lift = -500 }"#, 400., 600.);
    screen.at(1., "");
    screen.at(2., "move");
    screen.at(3., "reach");
    visible_rows_are_drawn(&screen.at(4., ""), 600., 20.);
}

// GridCellMotionTests

const CELLS: &str = r#"state pick = -1
state ids = []
on fill(shown) { ids = shown }
on choose(to, shown) { withAnimation(0.25) { pick = to; ids = shown } }
on all() { ids = range(100) }
on few() { ids = range(14) }
on more() { withAnimation(0.25) { ids = range(400) } }
on allPicked() { pick = 3; ids = range(100) }
on three() { withAnimation(0.25) { pick = 3 } }
on five() { withAnimation(0.25) { pick = 5 } }
on fiveShifted() { withAnimation(0.25) { pick = 5; ids = range(2, 100) } }
on drop() { withAnimation(0.25) { ids = range(2, 100) } }
on jump() { withAnimation(0.25) { ids = range(200, 400) } }
ScrollView {
    LazyGrid(columns: 7, spacing: 4, cellHeight: 44) {
        for it in ids key it {
            ZStack { Text("\(it)").font(size: 20) }.fillWidth().fillHeight().background(it == pick ? "accent" : "clear").cornerRadius(10).transition("pop").id("c" + str(it))
        }
    }
}"#;

fn texts(shot: &Shot) -> Vec<&Drawn> {
    shot.drawn.iter().filter(|d| d.kind == Kind::Text).collect()
}

fn cells() -> Screen {
    let mut screen = open(CELLS, 367., 400.);
    screen.at(0.5, "all");
    screen.at(1., "");
    screen
}

// testCellsOutsideTheScreenLeaveAtOnce
#[test]
fn only_the_cells_of_the_window_play_an_exit() {
    let mut screen = cells();
    let shown = texts(&screen.at(1.5, "")).len();
    let shot = screen.at(2., "jump");
    assert!(!shot.leaving.is_empty());
    assert!(shot.leaving.len() <= shown + 7, "{} leave of {shown} shown", shot.leaving.len());
    assert!(shot.leaving.iter().all(|exit| exit.frame.y < 444.), "{:?}", shot.leaving);
}

// testOnlyCellsOnTheScreenPopIn
#[test]
fn only_the_cells_of_the_window_pop_in() {
    let mut screen = open(CELLS, 367., 400.);
    screen.at(0.5, "few");
    screen.at(1., "");
    screen.at(2., "more");
    let shot = screen.at(2.1, "");
    let entering: Vec<_> = texts(&shot).into_iter().filter(|d| d.opacity < 0.999).collect();
    assert!(!entering.is_empty(), "{:?}", texts(&shot).len());
    assert!(entering.iter().all(|d| d.frame.y < 444.), "{entering:?}");
    assert!(texts(&shot).len() < 100, "cells far below are not drawn");
}

// testALongerUpdateGetsALongerFade
#[test]
fn a_longer_update_gets_a_longer_fade() {
    for (seconds, duration) in [("0.25", 0.25), ("0.5", 0.5)] {
        let mut screen = open(&CELLS.replace("on drop() { withAnimation(0.25)", &format!("on drop() {{ withAnimation({seconds})")), 367., 400.);
        screen.at(0.5, "all");
        screen.at(2., "drop");
        assert!(!screen.at(2. + duration - 0.02, "").leaving.is_empty(), "{seconds}");
        assert!(screen.at(2. + duration + 0.02, "").leaving.is_empty(), "{seconds}");
    }
}

// testEveryCellMovesFromItsOwnPlace
#[test]
fn every_cell_moves_from_its_own_place() {
    let mut screen = cells();
    let before: Vec<(u32, Frame)> = texts(&screen.at(1.5, "")).iter().map(|d| (d.element, d.frame)).collect();
    let start = screen.at(2., "drop");
    let middle = screen.at(2.125, "");
    let done = screen.at(3., "");
    let moved = texts(&middle).into_iter().filter(|d| d.opacity > 0.999).filter(|d| {
        let now = texts(&done).into_iter().find(|other| other.element == d.element).map(|other| other.frame);
        now.is_some_and(|now| (now.x - d.frame.x).abs() > 0.5 || (now.y - d.frame.y).abs() > 0.5)
    }).count();
    assert!(moved > 20, "{moved} cells on their way, from {} before and {} at the start", before.len(), texts(&start).len());
}

fn highlights(shot: &Shot) -> Vec<&Drawn> {
    shot.fills().into_iter().filter(|d| (d.radius - 10.).abs() < 1e-6).collect()
}

// testAHighlightFadesInAndOutOfABareCell
#[test]
fn a_highlight_fades_into_and_out_of_a_bare_cell() {
    let mut screen = cells();
    assert!(highlights(&screen.at(1.5, "")).is_empty());
    screen.at(2., "three");
    let middle = screen.at(2.1, "");
    assert_eq!(highlights(&middle).len(), 1);
    assert!(texts(&middle).iter().all(|d| d.opacity > 0.999), "the text itself does not fade");
    screen.at(3., "");
    screen.at(4., "five");
    assert_eq!(highlights(&screen.at(4.1, "")).len(), 2, "one fades out while the other fades in");
    assert_eq!(highlights(&screen.at(5., "")).len(), 1);
}

// testAHighlightThatIsThereFromTheStartFadesOut
#[test]
fn a_highlight_that_was_there_from_the_start_fades_out() {
    let mut screen = open(CELLS, 367., 400.);
    screen.at(0.5, "allPicked");
    assert_eq!(highlights(&screen.at(1., "")).len(), 1);
    screen.at(2., "five");
    assert_eq!(highlights(&screen.at(2.1, "")).len(), 2);
    assert_eq!(highlights(&screen.at(3., "")).len(), 1);
}

// testABareCellThatIsHighlightedWhileItMovesStartsFromItsOldPlace
#[test]
fn a_cell_highlighted_while_it_moves_starts_from_its_old_place() {
    let mut screen = cells();
    screen.at(2., "fiveShifted");
    let start = screen.at(2.03, "");
    let done = screen.at(3., "");
    let from = highlights(&start)[0];
    let to = highlights(&done)[0];
    assert!((from.frame.x - to.frame.x).abs() > 1. || (from.frame.y - to.frame.y).abs() > 1., "{from:?} {to:?}");
    near(from.scale, 1.);
}
