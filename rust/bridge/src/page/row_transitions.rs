use super::{queries::query, stage::{Picture, Reply, Stage, ease, eased, near, numbers, within}};
use loom_motion::{Curve, CurveKind, element_transition::{Moving, Pose}};
use loom_runtime::{layout::tree::Kind, model::Frame, session::{Input, Input::{Bool, List, Text}}};

const FADES: &str = r#".transition("fade/1/linear|fade/1/linear")"#;
const ROWS: &str = "List(spacing: 0)";

const STRUCTURAL: &str = "meta structuralAnimation = 1";

fn transition_box(on: bool, modifiers: &str) -> Stage {
    let stage = Stage::ready(&format!(r#"
        state on = {on}
        ZStack(alignment: .topLeading) {{
            if on {{ Image("a").frame(width: 40, height: 40){modifiers} }}
        }}.fillWidth().fillHeight()
    "#));
    stage.art();
    stage
}

fn box_art(alpha: f64, inset: f64, size: f64) -> [Picture; 1] {
    [Picture {
        name: "a".to_owned(), alpha,
        frame: Frame { x: inset, y: inset, width: size, height: size },
    }]
}

#[test]
fn grow_and_shrink_scale_around_the_middle() {
    let mut stage = transition_box(false, r#".transition("grow@0.5/1/linear|shrink@0.5/1/linear")"#);
    stage.drawn(1., &[("on", Bool(true))]);
    assert_eq!(stage.drawn(1.5, &[]), box_art(0.5, 5., 30.));
    assert_eq!(stage.drawn(2., &[]), box_art(1., 0., 40.));
    stage.drawn(3., &[("on", Bool(false))]);
    assert_eq!(stage.drawn(3.5, &[]), box_art(0.5, 5., 30.));
    assert!(stage.drawn(4., &[]).is_empty());
    assert_eq!(stage.wake(), None);
}

#[test]
fn an_interrupted_fade_keeps_its_shown_opacity() {
    for (starts_shown, samples) in [
        (false, &[(2., &[0.25][..]), (2.5, &[][..])][..]),
        (true, &[(1.75, &[0.25, 0.25][..]), (2.6, &[1.][..])][..]),
    ] {
        let mut stage = transition_box(starts_shown, FADES);
        stage.drawn(1., &[("on", Bool(!starts_shown))]);
        assert_eq!(alphas(&stage.drawn(1.5, &[("on", Bool(starts_shown))])), [0.5]);
        for &(time, expected) in samples {
            assert_eq!(alphas(&stage.drawn(time, &[])), expected, "{starts_shown} at {time}");
        }
        assert_eq!(stage.wake(), None);
    }
}

#[test]
fn a_view_without_an_exit_fades_on_from_what_is_shown() {
    let linear = Curve::named("linear", 8., 0.);
    for (modifiers, comes) in [("", ease(8.)), (r#".transition("fade").animation(duration: 8, curve: "linear")"#, linear)] {
        let mut stage = transition_box(false, modifiers);
        let shown = comes.progress(0.4);
        assert!(shown < 0.5, "{modifiers}");
        for (time, on) in [(1., true), (1.4, false)] {
            stage.draw(time, &[]);
            if modifiers.is_empty() { stage.animate(ease(8.)); }
            stage.draw(time, &[("on", Bool(on))]);
        }
        for after in [0., 2., 4., 7.9] {
            stage.draw(1.4 + after, &[]);
            let [pose] = stage.leaving()[..] else { panic!("{modifiers} at {after}") };
            near(pose.opacity, shown * (1. - linear.progress(after)));
        }
        stage.draw(9.41, &[]);
        assert_eq!((stage.leaving(), stage.wake()), (vec![], None), "{modifiers}");
    }
}

#[test]
fn a_view_at_rest_fades_from_its_own_opacity() {
    for (modifiers, opacity, update, lasts) in [
        ("", 1., Some(0.3), 0.3),
        (".opacity(0.6)", 0.6, Some(0.3), 0.3),
        (r#".opacity(0.6).transition("fade").animation(duration: 0.4, curve: "linear")"#, 0.6, None, 0.4),
    ] {
        let mut stage = transition_box(true, modifiers);
        if let Some(update) = update { stage.animate(ease(update)); }
        assert_eq!(alphas(&stage.drawn(1., &[("on", Bool(false))])), [opacity], "{modifiers}");
        assert_eq!(alphas(&stage.drawn(1. + lasts / 2., &[])), [opacity / 2.], "{modifiers}");
        assert_eq!(stage.drawn(1. + lasts - 0.01, &[]).len(), 1, "{modifiers}");
        assert_eq!(stage.drawn(1. + lasts + 0.01, &[]), [], "{modifiers}");
    }
}

#[test]
fn a_leaving_picture_keeps_its_place_and_order() {
    for (level, order) in [(0, ["a", "b", "c"]), (2, ["b", "c", "a"])] {
        let mut stage = Stage::ready(&format!(r#"
            state on = true
            ZStack(alignment: .topLeading) {{
                VStack(alignment: .leading, spacing: 0) {{
                    Image("a").frame(width: 40, height: 40).zIndex({level})
                    if on {{ Image("b").frame(width: 40, height: 40).transition("|fade/1/linear") }}
                    Image("c").frame(width: 40, height: 40)
                }}
            }}.fillWidth().fillHeight()
        "#));
        let exits = |stage: &Stage| query(stage.id, &[Text("transitionState")]).unwrap();
        assert_eq!(exits(&stage), [0, 0, 0, 0, 0]);
        let before = stage.pictures();
        assert_eq!(names(&stage.art()), order);
        stage.drawn(1., &[("on", Bool(false))]);
        assert_eq!(exits(&stage), [1, 1, 0, 0, 0]);
        assert_eq!(names(&stage.drawn(1.5, &[])), order);
        let shown = stage.pictures();
        assert_eq!(shown["a"], before["a"]);
        assert_eq!(shown["b"], before["b"]);
        assert_eq!(shown["c"], before["b"]);
        assert_eq!(names(&stage.drawn(2., &[])), order.into_iter().filter(|&name| name != "b").collect::<Vec<_>>());
        stage.draw(3., &[]);
        assert_eq!(exits(&stage), [0, 0, 0, 0, 0]);
    }
}

#[test]
fn only_the_root_of_a_removed_branch_plays_its_exit() {
    for (exit, expected) in [(r#".transition("|fade/1/linear")"#, &["a", "b"][..]), ("", &[][..])] {
        let mut stage = Stage::ready(&format!(r#"
            state on = true
            ZStack {{
                if on {{ VStack(spacing: 0) {{
                    Image("a").frame(width: 40, height: 40)
                    Image("b").frame(width: 40, height: 40).transition("|fade/1/linear")
                }}{exit} }}
            }}.fillWidth().fillHeight()
        "#));
        stage.art();
        stage.drawn(1., &[("on", Bool(false))]);
        assert_eq!(names(&stage.drawn(1.5, &[])), expected, "{exit}");
    }
}

#[test]
fn a_short_exit_ends_an_interrupted_entrance() {
    let mut stage = transition_box(false, r#".transition("pop|slideRight/0.2/linear")"#);
    stage.drawn(1., &[("on", Bool(true))]);
    stage.drawn(1.1, &[("on", Bool(false))]);
    assert_eq!(stage.drawn(1.2, &[]).len(), 1);
    assert!(stage.drawn(1.31, &[]).is_empty());
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_quiet_picture_appears_and_leaves_in_one_frame() {
    for (modifiers, animated) in [("", false), (r#".transition("none")"#, true)] {
        let mut stage = transition_box(false, modifiers);
        for (time, on) in [(1., true), (2., false)] {
            if animated { stage.animate(ease(1.)); }
            let shown = stage.drawn(time, &[("on", Bool(on))]);
            let expected = box_art(1., 0., 40.);
            assert_eq!(shown, if on { &expected[..] } else { &[] }, "{modifiers} at {time}");
            assert_eq!(stage.wake(), None);
        }
    }
}

#[test]
fn a_hidden_picture_never_requests_a_frame() {
    for view in [r#"Image("a").hidden(true)"#, r#"VStack { Image("a") }.hidden(true)"#] {
        let mut stage = Stage::ready(&format!(r#"
            state on = false
            ZStack {{ if on {{ {view} }} }}.fillWidth().fillHeight()
        "#));
        for (time, on) in [(1., true), (2., false)] {
            stage.animate(ease(1.));
            assert!(stage.drawn(time, &[("on", Bool(on))]).is_empty(), "{view}");
            assert_eq!(stage.wake(), None, "{view}");
        }
    }
}

#[test]
fn only_the_shown_alternative_fades_out() {
    for (width, other, before, during) in [
        (100, 60, "a", &["a", "b"][..]), (400, 60, "c", &["c", "b"][..]), (400, 300, "b", &["b"][..]),
    ] {
        let mut stage = Stage::ready(&format!(r#"
            state on = true
            ZStack(alignment: .topLeading) {{
                ViewThatFits {{
                    if on {{ Image("a").frame(width: {width}, height: 40) }}
                    if on {{ Image("c").frame(width: {other}, height: 40) }}
                    Image("b").frame(width: 40, height: 40)
                }}
            }}.fillWidth().fillHeight()
        "#));
        assert_eq!(names(&stage.art()), [before]);
        stage.animate(ease(1.));
        stage.drawn(1., &[("on", Bool(false))]);
        assert_eq!(names(&stage.drawn(1.5, &[])), during);
    }
}

#[test]
fn extreme_transition_sides_still_end() {
    for side in ["slideLeft@inf", "slideTopFade@nan", "slideRight@-5", "fade+x1e300+y-1e300", "grow@1e300",
                 "springGrow@-1e300", "softShrink@1e300", "bounce/0", "slideLeft/-1/spring"] {
        let mut stage = transition_box(false, &format!(r#".transition("{side}|{side}")"#));
        for (start, on) in [(1., true), (4., false)] {
            for step in 0..4 {
                stage.drawn(start + f64::from(step) / 10., &[("on", Bool(on))]);
            }
            let shown = stage.drawn(start + 2., &[]);
            let expected = box_art(1., 0., 40.);
            assert_eq!(shown, if on { &expected[..] } else { &[] }, "{side}");
            assert_eq!(stage.wake(), None, "{side}");
        }
    }
}

#[test]
fn an_animated_update_fades_a_plain_picture_in_and_out() {
    let mut stage = transition_box(false, "");
    stage.animate(ease(1.));
    assert!(stage.drawn(1., &[("on", Bool(true))]).is_empty());
    assert!(stage.wake().is_some());
    assert_eq!(stage.drawn(1.5, &[]), box_art(0.685, 0., 40.));
    assert_eq!(stage.drawn(2.1, &[]), box_art(1., 0., 40.));
    assert_eq!(stage.wake(), None);
    stage.animate(ease(1.));
    assert_eq!(stage.drawn(3., &[("on", Bool(false))]), box_art(1., 0., 40.));
    assert!(stage.wake().is_some());
    assert_eq!(stage.drawn(3.25, &[]), box_art(0.75, 0., 40.));
    assert!(stage.drawn(4., &[]).is_empty());
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_group_stays_in_its_block_but_a_lifted_image_leaves_independently() {
    let text = r#"Image("text").frame(width: 40, height: 40).id("text")"#;
    for grouped in [true, false] {
        let view = if grouped { format!("Group {{ {text} }}") } else { text.to_owned() };
        let mut stage = Stage::open(&format!(r#"
            state on = true
            ZStack(alignment: .topLeading) {{
                if on {{
                    ZStack(alignment: .topLeading) {{
                        {view}.transition("|fade/1/linear+blur8+lift")
                        Image("photo").frame(width: 40, height: 40).id("photo")
                    }}.transition("|fade/0.2/linear")
                }}
            }}.fillWidth().fillHeight()
        "#));
        stage.size = [100.; 2];
        let before = stage.drawn(0., &[]);
        assert_eq!(names(&before), ["text", "photo"]);
        stage.drawn(1., &[("on", Bool(false))]);
        let fading = stage.drawn(1.1, &[]);
        let later = stage.drawn(1.5, &[]);
        if grouped {
            assert_eq!(names(&fading), ["text", "photo"]);
            for picture in &fading {
                near(picture.alpha, 0.5);
            }
            assert!(later.is_empty());
            assert_eq!(stage.wake(), None);
        } else {
            assert_eq!(names(&fading), ["photo", "text"]);
            near(fading[0].alpha, 0.5);
            near(fading[1].alpha, 0.9);
            assert_eq!(names(&later), ["text"]);
            near(later[0].alpha, 0.5);
            assert_eq!(later[0].frame, before[0].frame);
        }
        assert!(stage.drawn(2., &[]).is_empty());
        assert_eq!(stage.wake(), None);
    }
}

#[test]
fn a_view_lifts_out_of_a_block_that_waits_and_not_out_of_one_that_goes_at_once() {
    for (exit, lifts) in [("none", false), ("none/0.2", true)] {
        let mut stage = Stage::open(&format!(r#"
            state on = true
            ZStack(alignment: .topLeading) {{
                if on {{
                    ZStack(alignment: .topLeading) {{
                        Image("text").frame(width: 40, height: 40).transition("|fade/1/linear+blur8+lift")
                        Image("photo").frame(width: 40, height: 40)
                    }}.transition("|{exit}")
                }}
            }}.fillWidth().fillHeight()
        "#));
        stage.drawn(0., &[]);
        stage.drawn(1., &[("on", Bool(false))]);
        assert_eq!(names(&stage.drawn(1.5, &[])), if lifts { vec!["text"] } else { vec![] }, "{exit}");
        assert!(stage.drawn(2.1, &[]).is_empty(), "{exit}");
    }
}

impl Stage {
    fn drawn(&mut self, time: f64, changes: &[(&str, Input<'_>)]) -> Vec<Picture> {
        self.draw(time, changes);
        self.art()
    }

    fn transitioning(&self) -> bool {
        query(self.id, &[Text("transitioning")]).unwrap()[0] != 0
    }

    fn entering(&self) -> Option<Pose> {
        self.page(|live| {
            let s = live.page.snapshot().unwrap();
            (0..s.session.instances().len()).filter_map(|at| s.layout.element(at)).find_map(|element| s.layout.transition_pose(element))
        })
    }

    fn leaving(&self) -> Vec<Pose> {
        self.page(|live| live.page.snapshot().unwrap().display.drawing().unwrap().exits.samples.iter().map(|sample| sample.pose).collect())
    }

    fn made(&self) -> usize {
        self.page(|live| {
            let s = live.page.snapshot().unwrap();
            let elements = (0..s.session.instances().len()).filter_map(|at| s.layout.element(at));
            elements.filter(|&element| s.layout.layout.tree.n(element).kind == Kind::Image).count()
        })
    }
}

fn rows(count: i64, modifiers: &str, container: &str, meta: &str) -> Stage {
    let rows: Vec<_> = (0..count).collect();
    Stage::open(&format!(r#"{meta}
        state rows = {rows:?}
        ScrollView {{ {container} {{ for row in rows key row {{ Image("\(row)").frame(width: 40, height: 40){modifiers} }} }} }}.scrollIndicators(false).fillWidth().fillHeight().id("scroll")"#))
}

fn marked(row: &str, exit: &str) -> Stage {
    let rows: Vec<_> = (0..60).collect();
    Stage::open(&format!(r#"
        state on = false
        state rows = {rows:?}
        ScrollView {{ List(spacing: 0) {{ for row in rows key row {{ {row} {{ Image("\(row)").frame(width: 40, height: 40) if on {{ Image("mark").frame(width: 10, height: 10).transition("fade/1/linear|{exit}") }} }} }} }} }}.scrollIndicators(false).fillWidth().fillHeight().id("scroll")"#))
}

fn joined(parts: &[&[i64]], rest: std::ops::Range<i64>) -> Vec<Input<'static>> {
    numbers(parts.concat().into_iter().chain(rest))
}

fn names(pictures: &[Picture]) -> Vec<&str> {
    pictures.iter().map(|picture| picture.name.as_str()).collect()
}

fn sorted(pictures: &[Picture]) -> Vec<&str> {
    let mut names = names(pictures);
    names.sort_unstable();
    names
}

fn alphas(pictures: &[Picture]) -> Vec<f64> {
    pictures.iter().map(|picture| picture.alpha).collect()
}

fn named(pictures: &[Picture], wanted: &[&str]) -> Vec<Picture> {
    pictures.iter().filter(|picture| wanted.contains(&picture.name.as_str())).cloned().collect()
}

fn faded(pictures: &[Picture]) -> Vec<Picture> {
    pictures.iter().filter(|picture| picture.alpha != 1.).cloned().collect()
}

fn half_shown(pictures: &[Picture]) -> Vec<Picture> {
    pictures.iter().map(|picture| Picture { alpha: 0.5, ..picture.clone() }).collect()
}

fn in_view(pictures: &[Picture]) -> Vec<Picture> {
    pictures.iter().filter(|picture| (0. ..200.).contains(&picture.frame.y)).cloned().collect()
}

fn marks(pictures: &[Picture]) -> Vec<Picture> {
    in_view(&named(pictures, &["mark"]))
}

#[test]
fn a_fade_asks_for_its_first_frame_even_at_zero_opacity() {
    let mut stage = Stage::ready(r#"
        state on = false
        ZStack(alignment: .topLeading) {
            if on { Image("a").frame(width: 40, height: 40).transition("fade/1/linear|fade/1/linear") }
        }.fillWidth().fillHeight()
    "#);
    assert!(stage.art().is_empty());
    assert_eq!(stage.draw(1., &[("on", Bool(true))]), Some(1. / 60.));
    assert!(stage.transitioning());
    assert_eq!(alphas(&stage.drawn(1.5, &[])), [0.5]);
    let shown = stage.drawn(2.1, &[]);
    assert_eq!(alphas(&shown), [1.]);
    assert_eq!(stage.wake(), None);
    assert_eq!(stage.drawn(3., &[("on", Bool(false))]), shown);
    assert_eq!(stage.wake(), Some(1. / 60.));
    assert_eq!(stage.drawn(3.25, &[]), box_art(0.75, 0., 40.));
    assert_eq!(stage.draw(4., &[]), None);
    assert!(stage.art().is_empty());
}

#[test]
fn a_delayed_fade_sleeps_until_it_can_show_its_first_frame() {
    let mut stage = Stage::ready(r#"
        state on = false
        ZStack(alignment: .topLeading) {
            if on {
                Image("a").frame(width: 40, height: 40).transition("fade")
                    .animation(duration: 1, curve: "linear", delay: 0.5)
            }
        }.fillWidth().fillHeight()
    "#);
    assert_eq!(stage.draw(1., &[("on", Bool(true))]), Some(0.5));
    assert_eq!(stage.draw(1.25, &[]), Some(0.25));
    assert_eq!(stage.draw(1.5, &[]), Some(1. / 60.));
    assert_eq!(alphas(&stage.drawn(2., &[])), [0.5]);
    assert_eq!(stage.draw(2.6, &[]), None);
}

#[test]
fn a_fade_in_a_distant_row_does_not_wake_the_page() {
    let mut stage = Stage::open(r#"
        state on = false
        state rows = range(40)
        ScrollView {
            List(spacing: 0) {
                for i in rows key i {
                    ZStack {
                        Rect().frame(width: 100, height: 20)
                        if on && i == 30 {
                            Image("a").frame(width: 8, height: 8).transition("fade/1/linear")
                        }
                    }.frame(width: 100, height: 20)
                }
            }
        }.frame(width: 100, height: 100)
    "#);
    stage.size = [100.; 2];
    assert_eq!(stage.draw(0., &[]), None);
    assert_eq!(stage.draw(1., &[("on", Bool(true))]), None);
    assert_eq!(stage.draw(1.25, &[]), None);
    assert!(stage.art().is_empty());
}

#[test]
fn a_lifted_exit_restores_its_own_scale() {
    lifted_exit(true);
}

#[test]
fn a_lifted_exit_preserves_its_composited_photo() {
    lifted_exit(false);
}

fn lifted_exit(scaled: bool) {
    let parent = if scaled { ".scale(0.5)" } else { "" };
    let raised = if scaled { r#"Image("raised").frame(width: 40, height: 40).zIndex(1)"# } else { "" };
    let mut stage = Stage::open(&format!(r#"
        state on = true
        ZStack(alignment: .topLeading) {{
            if on {{
                ZStack(alignment: .topLeading) {{
                    ZStack(alignment: .topLeading) {{
                        Image("text").frame(width: 40, height: 40).id("text").transition("|fade/1/linear+blur8+lift")
                    }}.padding(leading: 10, top: 20)
                    Image("photo").frame(width: 40, height: 40).id("photo")
                }}{parent}.transition("|fade/0.2/linear").id("block")
            }}
            Image("next").frame(width: 40, height: 40).id("next")
            {raised}
        }}.fillWidth().fillHeight()
    "#));
    stage.size = [100.; 2];
    let before = stage.drawn(0., &[]);
    assert_eq!(&names(&before)[..3], ["text", "photo", "next"]);
    stage.drawn(1., &[("on", Bool(false))]);
    let early = stage.drawn(1.1, &[]);
    let later = stage.drawn(1.5, &[]);
    if scaled {
        assert_eq!(names(&later), ["next", "text", "raised"]);
        let first = before[0].frame;
        let lifted = later[1].frame;
        near(first.width, 20.);
        near(lifted.width, 40.);
        near(lifted.height, 40.);
        near(lifted.x + 20., first.x + 10.);
        near(lifted.y + 20., first.y + 10.);
    } else {
        assert_eq!(names(&early), ["photo", "next", "text"]);
        assert_eq!(early[0], half_shown(&before[1..2])[0]);
        assert_eq!(early[1], before[2]);
        near(early[2].alpha, 0.9);
        assert_eq!(early[2].frame, before[0].frame);
        assert_eq!(names(&later), ["next", "text"]);
        assert_eq!(later[1], half_shown(&before[..1])[0]);
    }
    let end = stage.drawn(2.1, &[]);
    assert_eq!(names(&end), names(&before[2..]));
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_lifted_exit_keeps_the_scale_of_a_surviving_ancestor() {
    let mut stage = Stage::open(r#"
        state on = true
        ZStack(alignment: .topLeading) {
            if on {
                ZStack(alignment: .topLeading) {
                    Image("text").frame(width: 40, height: 40).transition("|fade/1/linear+blur8+lift")
                    Image("photo").frame(width: 40, height: 40)
                }.scale(0.5).transition("|fade/0.2/linear")
            }
            Image("next").frame(width: 40, height: 40)
        }.fillWidth().fillHeight().scale(0.5).transition("|fade/1/linear")
    "#);
    stage.size = [100.; 2];
    let before = stage.drawn(0., &[]);
    let first = before[0].frame;
    near(first.width, 10.);
    stage.drawn(1., &[("on", Bool(false))]);
    let later = stage.drawn(1.5, &[]);
    assert_eq!(names(&later), ["next", "text"]);
    let lifted = later[1].frame;
    near(lifted.width, 20.);
    near(lifted.height, 20.);
    near(lifted.x + 10., first.x + 5.);
    near(lifted.y + 10., first.y + 5.);
    assert_eq!(stage.drawn(2.1, &[]), before[2..]);
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_content_transition_container_takes_no_exit() {
    let mut stage = Stage::ready(r#"
        state on = true
        ZStack { if on { Image("a").frame(width: 40, height: 40).transition("|fade/1/linear") } }
            .contentTransition("fade").fillWidth().fillHeight().id("container")
    "#);
    assert_eq!(names(&stage.art()), ["a"]);
    stage.draw(1., &[("on", Bool(false))]);
    assert_eq!((stage.art(), stage.transitioning()), (vec![], false));
    assert_eq!(query(stage.id, &[Text("swappingChildren"), Text("container")]).unwrap(), [1]);
    assert_eq!((stage.drawn(1.5, &[]), stage.wake()), (vec![], None));
}

#[test]
fn a_leaving_view_stays_in_place_while_its_siblings_slide() {
    let mut stage = Stage::ready(r#"
        state on = true
        state level = 0
        VStack(alignment: .leading, spacing: 0) {
            Image("a").frame(width: 40, height: 40).zIndex(level)
            if on { Image("b").frame(width: 40, height: 40).transition("|fade/1/linear") }
            Image("c").frame(width: 40, height: 40)
        }.fillWidth().fillHeight()
    "#);
    let before = stage.art();
    stage.animate(ease(1.));
    stage.drawn(1., &[("on", Bool(false))]);
    let (during, end) = (stage.drawn(1.5, &[]), stage.drawn(3., &[]));
    assert_eq!((names(&during), names(&end)), (vec!["a", "b", "c"], vec!["a", "c"]));
    assert_eq!(during[1], half_shown(&before[1..2])[0]);
    let [from, shown, to] = [&before[2], &during[2], &end[1]].map(|picture| picture.frame.y);
    assert!(to < shown && shown < from);
    near(shown, from + (to - from) * eased(0.5));
}

#[test]
fn a_removed_row_fades_out_in_its_place_while_the_rows_below_close_the_gap() {
    let mut stage = rows(10, "", ROWS, "");
    let old = stage.drawn(0., &[]);
    assert_eq!(names(&old[..5]), ["0", "1", "2", "3", "4"]);
    stage.animate(ease(1.));
    assert_eq!(stage.drawn(1., &[("rows", List(&joined(&[&[0]], 2..10)))])[..5], old[..5]);
    let half = stage.drawn(1.5, &[]);
    assert_eq!(names(&half[..5]), ["0", "1", "2", "3", "4"]);
    assert_eq!(faded(&half), half_shown(&old[1..2]));
    assert!(half[2].frame.y > 40. && half[2].frame.y < 80.);
    let end = stage.drawn(2.1, &[]);
    assert_eq!(names(&end[..4]), ["0", "2", "3", "4"]);
    assert_eq!((end[1].alpha, end[1].frame), (1., old[1].frame));
    assert_eq!(stage.wake(), None);
}

#[test]
fn an_inserted_row_fades_in_while_the_rows_below_make_room() {
    let mut stage = rows(10, "", ROWS, "");
    let old = stage.drawn(0., &[]);
    stage.animate(ease(1.));
    assert_eq!(named(&stage.drawn(1., &[("rows", List(&joined(&[&[0, 99]], 1..10)))]), &["99"]), []);
    let half = stage.drawn(1.5, &[]);
    assert_eq!(names(&half[..4]), ["0", "99", "1", "2"]);
    assert_eq!(names(&faded(&half)), ["99"]);
    assert!(half[1].alpha > 0.);
    assert_eq!(half[1].frame, old[1].frame);
    assert!(half[2].frame.y > 40. && half[2].frame.y < 80.);
    let end = stage.drawn(2.1, &[]);
    assert_eq!((names(&end[..4]), faded(&end)), (vec!["0", "99", "1", "2"], vec![]));
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_row_or_a_cell_plays_its_own_transition_without_an_animated_update() {
    for container in [ROWS, "LazyGrid(columns: 3, spacing: 10)"] {
        let mut stage = rows(9, FADES, container, "");
        let old = stage.drawn(0., &[]);
        stage.drawn(1., &[("rows", List(&joined(&[&[0, 99]], 2..9)))]);
        let half = faded(&stage.drawn(1.5, &[]));
        assert_eq!((alphas(&half), sorted(&half)), (vec![0.5; 2], vec!["1", "99"]), "{container}");
        assert!(half.iter().all(|picture| picture.frame == old[1].frame), "{container}");
        let end = stage.drawn(2.1, &[]);
        assert_eq!(names(&end), names(&old).into_iter().map(|name| if name == "1" { "99" } else { name }).collect::<Vec<_>>(), "{container}");
        assert_eq!(faded(&end), [], "{container}");
        assert_eq!(stage.wake(), None, "{container}");
    }
}

#[test]
fn a_cell_of_text_leaves_by_its_own_exit_from_what_is_shown() {
    for (transition, lasts) in [("pop", Some(8.)), ("pop|fade/0.6", Some(0.6)), ("none", None)] {
        for change in [("cells", List(&[])), ("filled", Bool(false))] {
            let mut stage = Stage::open(&format!(r#"
                meta structuralAnimation = 8
                state cells = [0]
                state filled = true
                ScrollView {{
                    LazyGrid(columns: 4, spacing: 0, cellHeight: 40) {{
                        for it in cells key it {{
                            if filled {{ ZStack {{ Text("a").font(size: 20) }}.fillWidth().fillHeight().transition("{transition}").id("c\(it)") }}
                        }}
                    }}
                }}
            "#));
            let opacities = |stage: &Stage| {
                let mut opacities: Vec<_> = stage.leaving().iter().map(|pose| pose.opacity).collect();
                opacities.sort_by(f64::total_cmp);
                opacities
            };
            let name = format!("{transition} {}", change.0);
            stage.draw(0., &[]);
            stage.draw(1., &[("cells", List(&numbers([0, 1])))]);
            stage.draw(1.04, &[]);
            stage.draw(1.04, &[change]);
            let Some(lasts) = lasts else {
                assert_eq!(stage.leaving(), [], "{name}");
                continue;
            };
            for (after, wanted) in [(0., [0.2, 1.]), (lasts / 2., [0.1, 0.5])] {
                stage.draw(1.04 + after, &[]);
                let [fresh, rested] = opacities(&stage)[..] else { panic!("{name} at {after}") };
                near(fresh, wanted[0]);
                near(rested, wanted[1]);
            }
            stage.draw(1.04 + lasts - 0.01, &[]);
            assert_eq!(stage.leaving().len(), 2, "{name}");
            stage.draw(1.04 + lasts + 0.01, &[]);
            assert_eq!(stage.leaving(), [], "{name}");
        }
    }
}

#[test]
fn the_default_animation_of_the_structure_fades_rows() {
    let mut stage = rows(10, "", ROWS, STRUCTURAL);
    stage.drawn(0., &[]);
    stage.drawn(1., &[("rows", List(&joined(&[&[0, 99]], 2..10)))]);
    assert_eq!(sorted(&faded(&stage.drawn(1.5, &[]))), ["1", "99"]);
    let end = stage.drawn(2.1, &[]);
    assert_eq!((names(&end[..3]), faded(&end)), (vec!["0", "99", "2"], vec![]));
    assert_eq!(stage.wake(), None);
}

#[test]
fn suppressed_rows_change_immediately_unless_the_update_or_the_row_asks_for_motion() {
    for (modifiers, animated, fades) in [("", false, false), (FADES, false, true), ("", true, true)] {
        let mut stage = rows(3, modifiers, ROWS, STRUCTURAL);
        stage.ask(&[Text("rowMoves"), Input::Int(2), Input::Null]);
        stage.drawn(0., &[]);
        if animated {
            stage.animate(ease(1.));
        }
        let first = stage.drawn(1., &[("rows", List(&numbers([0, 99, 2])))]);
        let wake = stage.wake();
        let half = stage.drawn(1.5, &[]);
        let middle = stage.wake();
        let end = stage.drawn(2.1, &[]);
        assert_eq!(names(&end), ["0", "99", "2"]);
        assert_eq!(stage.wake(), None);
        if fades {
            assert_eq!(sorted(&faded(&half)), ["1", "99"]);
            assert!(wake.is_some() && middle.is_some());
        } else {
            assert_eq!(first, end);
            assert_eq!(half, end);
            assert_eq!((wake, middle), (None, None));
        }
    }
}

#[test]
fn rows_that_scroll_into_sight_play_nothing() {
    for modifiers in ["", FADES] {
        let mut stage = rows(90, modifiers, ROWS, STRUCTURAL);
        assert_eq!(stage.drawn(0., &[])[0].name, "0");
        for (time, offset) in [(1., 40.), (2., 800.), (3., 1000.), (4., 0.), (5., 2400.)] {
            stage.scroll("scroll", offset);
            let drawn = stage.drawn(time, &[]);
            assert_eq!(faded(&drawn), []);
            assert!(names(&drawn).contains(&(offset / 40.).to_string().as_str()), "{offset}");
            assert!(!stage.transitioning(), "{offset}");
        }
    }
}

#[test]
fn rows_that_an_update_brings_into_sight_play_nothing() {
    let mut stage = rows(60, "", ROWS, STRUCTURAL);
    stage.drawn(0., &[]);
    stage.scroll("scroll", 800.);
    stage.drawn(1., &[]);
    stage.scroll("scroll", 0.);
    for drawn in [stage.drawn(2., &[("rows", List(&joined(&[&[99]], 22..60)))]), stage.drawn(2.5, &[])] {
        assert_eq!((names(&in_view(&drawn)), faded(&drawn)), (vec!["99", "22", "23", "24", "25"], vec![]));
    }
    assert_eq!(stage.drawn(4., &[])[0].name, "99");
    assert!(!stage.transitioning());
}

#[test]
fn the_first_rows_of_a_list_play_nothing_and_the_last_ones_fade_out() {
    let mut stage = rows(0, "", ROWS, "");
    stage.drawn(0., &[]);
    stage.animate(ease(1.));
    let old = stage.drawn(1., &[("rows", List(&numbers(0..3)))]);
    assert_eq!((names(&old), alphas(&old)), (vec!["0", "1", "2"], vec![1.; 3]));
    assert!(!stage.transitioning());
    stage.drawn(2.1, &[]);
    stage.animate(ease(1.));
    stage.drawn(3., &[("rows", List(&[]))]);
    assert_eq!(stage.drawn(3.5, &[]), half_shown(&old));
    assert_eq!(stage.drawn(4.1, &[]), []);
    assert_eq!(stage.wake(), None);
}

#[test]
fn rows_out_of_sight_play_nothing() {
    for new in [joined(&[&[0, 1, 2, 3, 4, 5]], 7..60), joined(&[&[0, 1, 2, 3, 4, 5, 99]], 6..60)] {
        let mut stage = rows(60, FADES, ROWS, "");
        stage.drawn(0., &[]);
        assert!(stage.made() > 6);
        let drawn = stage.drawn(1., &[("rows", List(&new))]);
        assert_eq!((names(&in_view(&drawn)), faded(&drawn)), (vec!["0", "1", "2", "3", "4"], vec![]));
        assert!(!stage.transitioning());
        assert_eq!(stage.wake(), None);
    }
}

#[test]
fn two_updates_before_a_frame_fade_out_the_rows_that_were_drawn() {
    let mut stage = rows(60, "", ROWS, "");
    stage.drawn(0., &[]);
    stage.scroll("scroll", 400.);
    let old = stage.drawn(1., &[]);
    for rows in [&[0, 1, 2, 3, 4, 5, 6, 9, 98, 10, 11, 97, 13][..], &[0, 1, 2, 3, 4, 5, 6, 9, 11, 13]] {
        stage.animate(ease(1.));
        stage.set("rows", List(&joined(&[rows], 14..60)));
        stage.place();
    }
    stage.drawn(2., &[]);
    let half = faded(&stage.drawn(2.5, &[]));
    assert_eq!(names(&half), ["10", "12"]);
    assert_eq!(half, half_shown(&named(&old, &["10", "12"])));
}

#[test]
fn a_removed_row_stays_on_the_screen_when_the_list_holds_the_rows_around_it() {
    for (modifiers, animated) in [("", true), (FADES, false)] {
        let mut stage = rows(60, modifiers, ROWS, "");
        stage.drawn(0., &[]);
        stage.scroll("scroll", 400.);
        let old = stage.drawn(1., &[]);
        if animated {
            stage.animate(ease(1.));
        }
        stage.drawn(2., &[("rows", List(&joined(&[&[0, 1, 2, 3, 4, 5, 6, 7, 9, 11]], 13..60)))]);
        assert_eq!(stage.offset("scroll"), 320.);
        let leaves = half_shown(&named(&old, &["10", "12"]));
        let half = stage.drawn(2.5, &[]);
        assert_eq!(names(&faded(&half)), ["10", "12"]);
        assert_eq!(faded(&half), leaves);
        assert_eq!(names(&named(&half, &["11"])), ["11"]);
        assert_eq!(named(&half, &["11"]), named(&old, &["11"]));
        stage.drawn(2.6, &[("rows", List(&joined(&[&[0, 1, 2, 3, 4, 97, 98, 5, 6, 7, 9, 11]], 13..60)))]);
        assert_eq!(stage.offset("scroll"), 400.);
        let later = faded(&stage.drawn(2.7, &[]));
        assert_eq!(half_shown(&later), leaves);
        assert_eq!(faded(&stage.drawn(3.1, &[])), []);
    }
}

#[test]
fn a_removed_row_stays_in_its_place_when_only_another_list_holds_its_rows() {
    let list = |name: &str| format!(r#"ScrollView {{ List(spacing: 0) {{ for row in rows key row {{ Image("\(row)").frame(width: 40, height: 40) }} }} }}.scrollIndicators(false).frame(width: 100, height: 200).id("{name}")"#);
    let all: Vec<_> = (0..60).collect();
    let mut stage = Stage::open(&format!("state rows = {all:?}\nHStack(spacing: 0) {{ {} {} }}", list("first"), list("other")));
    stage.drawn(0., &[]);
    stage.scroll("other", 400.);
    let old = stage.drawn(1., &[]);
    stage.animate(ease(1.));
    stage.drawn(2., &[("rows", List(&joined(&[&[0]], 2..60)))]);
    assert_eq!(stage.offset("other"), 360.);
    let left = named(&in_view(&old), &["1"]);
    assert_eq!(left, [Picture { name: "1".to_owned(), alpha: 1., frame: Frame { x: 0., y: 40., width: 100., height: 40. } }]);
    assert_eq!(faded(&stage.drawn(2.5, &[])), half_shown(&left));
}

#[test]
fn a_view_at_the_top_of_a_row_stays_on_the_screen_when_the_list_holds_its_rows() {
    let mut stage = marked("Group", "fade/1/linear");
    stage.drawn(0., &[("on", Bool(true))]);
    stage.scroll("scroll", 400.);
    let places = |pictures: &[Picture]| marks(pictures).iter().map(|mark| mark.frame.y.round()).collect::<Vec<_>>();
    let before = places(&stage.drawn(1., &[]));
    assert!(!before.is_empty());
    stage.drawn(2., &[("rows", List(&numbers(4..60))), ("on", Bool(false))]);
    assert!(stage.offset("scroll") < 400.);
    let half = stage.drawn(2.5, &[]);
    assert_eq!(alphas(&marks(&half)), vec![0.5; before.len()]);
    assert_eq!(places(&half), before);
}

#[test]
fn a_removed_row_of_a_list_in_a_row_keeps_its_place_in_that_row() {
    let groups: Vec<_> = (0..30).collect();
    let mut stage = Stage::open(&format!(r#"
        state groups = {groups:?}
        state rows = [0, 1, 2]
        ScrollView {{ List(spacing: 0) {{ for group in groups key group {{ VStack(spacing: 0) {{ List(spacing: 0) {{ for row in rows key row {{ Image("\(group)-\(row)").frame(width: 40, height: 40){FADES} }} }} }} }} }} }}.scrollIndicators(false).fillWidth().fillHeight().id("scroll")"#));
    stage.drawn(0., &[]);
    stage.scroll("scroll", 480.);
    stage.drawn(1., &[]);
    stage.drawn(2., &[("groups", List(&numbers(1..30))), ("rows", List(&numbers([0, 2])))]);
    assert!(stage.offset("scroll") < 480.);
    assert_eq!(named(&stage.drawn(2.5, &[]), &["4-1"])[0].alpha, 0.5);
    let places = stage.pictures();
    within(places["4-1"].y - places["4-0"].y, 40., 0.01);
}

#[test]
fn a_removed_row_stays_on_the_screen_when_its_list_moves_too() {
    let all: Vec<_> = (0..60).collect();
    for (modifiers, background, animated) in [("", "", true), (FADES, "", false), (FADES, ".background(.red)", false)] {
        let mut stage = Stage::open(&format!(r#"
            state on = true
            state above = [0, 1, 2]
            state rows = {all:?}
            ScrollView {{ VStack(spacing: 0) {{
                if on {{ Rect().frame(height: 40) }}
                List(spacing: 0) {{ for row in above key row {{ Rect().frame(height: 40) }} }}
                List(spacing: 0) {{ for row in rows key row {{ Image("\(row)").frame(width: 40, height: 40){modifiers} }} }}{background}
            }} }}.scrollIndicators(false).fillWidth().fillHeight().id("scroll")"#));
        stage.drawn(0., &[]);
        stage.scroll("scroll", 400.);
        let old = named(&stage.drawn(1., &[]), &["8"]);
        assert_eq!(old.len(), 1);
        if animated {
            stage.animate(ease(1.));
        }
        stage.set("rows", List(&joined(&[&[0, 1, 2, 3, 4, 5, 6, 7]], 9..60)));
        stage.drawn(2., &[("on", Bool(false))]);
        assert_eq!(stage.offset("scroll"), 360.);
        let removed = named(&stage.drawn(2.25, &[]), &["8"]);
        assert_eq!((removed.len(), removed[0].frame), (1, old[0].frame));
        stage.drawn(2.5, &[("above", List(&numbers([0, 2]))), ("rows", List(&joined(&[&[1, 2, 3, 4, 5, 6, 7]], 9..60)))]);
        assert_eq!(stage.offset("scroll"), 280.);
        assert_eq!(named(&stage.drawn(2.75, &[]), &["8"]), [Picture { alpha: 0.25, ..old[0].clone() }]);
        assert_eq!(named(&stage.drawn(3.1, &[]), &["8"]), []);
    }
}

#[test]
fn a_part_of_a_view_with_its_own_layer_stays_in_that_view() {
    let mut stage = Stage::open(&format!(r#"
        state on = true
        state rows = [0, 1, 2]
        ScrollView {{ VStack(spacing: 0) {{
            VStack(spacing: 0) {{ Image("next").frame(width: 40, height: 40) if on {{ Image("a").frame(width: 40, height: 40){FADES} }} }}.background(.red)
            List(spacing: 0) {{ for row in rows key row {{ Rect().frame(height: 40) }} }}
            List(spacing: 0) {{ for row in range(60) key row {{ Image("\(row)").frame(width: 40, height: 40) }} }}
        }} }}.scrollIndicators(false).fillWidth().fillHeight().id("scroll")"#));
    stage.drawn(0., &[]);
    stage.scroll("scroll", 50.);
    stage.drawn(1., &[]);
    stage.drawn(2., &[("rows", List(&numbers([0]))), ("on", Bool(false))]);
    stage.draw(2.5, &[]);
    let places = stage.pictures();
    assert_eq!(places["a"].y - places["next"].y, 40.);
}

#[test]
fn a_reused_row_does_not_fade_out_the_loop_of_its_old_row() {
    let all: Vec<_> = (0..90).collect();
    for modifiers in ["", FADES] {
        let mut stage = Stage::open(&format!(r#"{STRUCTURAL}
            state rows = {all:?}
            ScrollView {{ List(spacing: 0) {{ for row in rows key row {{ HStack(spacing: 0) {{ for part in range(row < 30 ? 3 : 1) key part {{ Image("\(row)-\(part)").frame(width: 40, height: 40){modifiers} }} }} }} }} }}.scrollIndicators(false).fillWidth().fillHeight().id("scroll")"#));
        stage.drawn(0., &[]);
        stage.scroll("scroll", 1600.);
        let drawn = stage.drawn(1., &[]);
        assert_eq!((names(&in_view(&drawn)), faded(&drawn)), (vec!["40-0", "41-0", "42-0", "43-0", "44-0"], vec![]));
        assert!(!stage.transitioning(), "{modifiers}");
        stage.drawn(1.1, &[]);
        stage.drawn(2., &[("rows", List(&numbers((0..41).chain([99]).chain(41..90))))]);
        assert_eq!(names(&faded(&stage.drawn(2.5, &[]))), ["99-0"], "{modifiers}");
    }
}

#[test]
fn a_part_inside_a_row_plays_after_many_rows_came_before_it() {
    let mut stage = marked("ZStack(alignment: .topLeading)", "fade/1/linear");
    stage.drawn(0., &[]);
    stage.scroll("scroll", 400.);
    stage.drawn(1., &[]);
    stage.drawn(2., &[("rows", List(&numbers((100..140).chain(0..60))))]);
    stage.drawn(3., &[("on", Bool(true))]);
    assert_eq!(alphas(&marks(&stage.drawn(3.5, &[]))), [0.5; 5]);
}

#[test]
fn a_removed_row_moves_with_its_list_when_a_view_comes_above_it() {
    let mut stage = Stage::open(r#"
        state on = false
        state rows = [0, 1, 2, 3, 4, 5, 6, 7, 8]
        ScrollView { VStack(spacing: 0) {
            if on { Rect().frame(height: 40) }
            List(spacing: 0) { for row in rows key row { Image("\(row)").frame(width: 40, height: 40) } }
        } }.scrollIndicators(false).fillWidth().fillHeight()"#);
    stage.drawn(0., &[]);
    stage.set("rows", List(&joined(&[&[0]], 2..9)));
    stage.animate(ease(1.));
    stage.drawn(1., &[("on", Bool(true))]);
    for time in [1.25, 1.5, 1.75] {
        stage.draw(time, &[]);
        let places = stage.pictures();
        assert!(places["0"].y > 0.);
        within(places["1"].y - places["0"].y, 40., 0.01);
    }
}

#[test]
fn a_removed_row_scrolls_with_its_list() {
    let mut stage = rows(60, "", ROWS, "");
    stage.drawn(0., &[]);
    let mut old = half_shown(&stage.drawn(1., &[])[3..4]);
    assert_eq!(names(&old), ["3"]);
    stage.animate(ease(1.));
    stage.drawn(2., &[("rows", List(&joined(&[&[0, 1, 2]], 4..60)))]);
    stage.scroll("scroll", 60.);
    old[0].frame.y -= 60.;
    assert_eq!(faded(&stage.drawn(2.5, &[])), old);
}

#[test]
fn a_part_inside_an_old_row_plays() {
    let mut stage = marked("ZStack(alignment: .topLeading)", "fade/1/linear");
    stage.drawn(0., &[]);
    for (start, offset) in [(1., 0.), (10., 800.)] {
        stage.scroll("scroll", offset);
        stage.drawn(start, &[]);
        stage.drawn(start + 1., &[("on", Bool(true))]);
        assert_eq!(alphas(&marks(&stage.drawn(start + 1.5, &[]))), [0.5; 5]);
        let shown = stage.drawn(start + 2.1, &[]);
        assert_eq!((alphas(&marks(&shown)), faded(&shown)), (vec![1.; 5], vec![]));
        stage.drawn(start + 3., &[("on", Bool(false))]);
        assert_eq!(alphas(&named(&stage.drawn(start + 3.5, &[]), &["mark"])), [0.5; 5]);
        assert_eq!(named(&stage.drawn(start + 4.1, &[]), &["mark"]), []);
        assert_eq!(stage.wake(), None);
    }
}

#[test]
fn a_new_view_at_the_top_of_an_old_row_shows_at_once_and_fades_out() {
    let mut stage = marked("Group", "fade/1/linear");
    stage.drawn(0., &[]);
    let shown = named(&stage.drawn(1., &[("on", Bool(true))]), &["mark"]);
    assert!(!shown.is_empty() && faded(&shown).is_empty());
    assert!(!stage.transitioning());
    stage.drawn(2., &[("on", Bool(false))]);
    let half = named(&stage.drawn(2.5, &[]), &["mark"]);
    assert!(!half.is_empty() && half.iter().all(|mark| mark.alpha == 0.5));
    assert_eq!(named(&stage.drawn(3.1, &[]), &["mark"]), []);
}

#[test]
fn a_reused_row_does_not_show_the_part_that_leaves_its_old_row() {
    let mut stage = marked("ZStack(alignment: .topLeading)", "fade/10/linear");
    stage.drawn(0., &[]);
    stage.drawn(1., &[("on", Bool(true))]);
    stage.drawn(3., &[]);
    stage.drawn(4., &[("on", Bool(false))]);
    assert!(!named(&stage.drawn(5., &[]), &["mark"]).is_empty());
    stage.scroll("scroll", 1600.);
    let drawn = stage.drawn(6., &[]);
    assert_eq!((named(&drawn, &["40"]).len(), named(&drawn, &["mark"])), (1, vec![]));
}

#[test]
fn preparing_a_row_outside_the_viewport_does_not_wake_its_page() {
    for view in [
        r##"Rect().fill("#008844").keyframes(opacity: [1, 0.2], duration: 1, repeat: true)"##,
        "InfiniteProgress(1, lineWidth: 1)",
    ] {
        let mut page = Stage::open(&format!(r##"
            state rows = range(40)
            ScrollView {{
                List(spacing: 0) {{
                    for i in rows key i {{
                        ZStack {{
                            Rect().fill("#333333").frame(width: 100, height: 20)
                            if i == 15 {{ {view}.frame(width: 8, height: 8) }}
                        }}.frame(width: 100, height: 20)
                    }}
                }}
            }}.frame(width: 100, height: 100).id("scroll")
        "##));
        page.size = [100.; 2];
        page.draw(0., &[]);
        let mut idle = Vec::new();
        for (i, y) in [180., 186., 190., 201., 201., 201., 210., 201., 201.].into_iter().enumerate() {
            if page.offset("scroll") != y {
                page.scroll("scroll", y);
            }
            let wake = page.draw((i + 1) as f64 / 90., &[]);
            assert_eq!(page.offset("scroll"), y);
            if y == 210. {
                assert!(page.due().is_some_and(|wait| wait <= 1. / 60.), "{view}");
                assert_eq!(page.played(page.time).is_some(), view.starts_with("Rect"), "{view}");
            } else {
                assert!(page.played(page.time).is_none(), "{view}");
                assert!(page.due().is_none_or(|wait| wait > 0.5), "{view}: only the scroll bar waits");
                idle.push(wake);
            }
        }
        assert!(!idle.windows(2).any(|pair| pair == [Some(0.), Some(0.)]), "{view}: {idle:?}");
        assert!(idle.iter().all(Option::is_none), "{view}: {idle:?}");
        page.time = 2.;
        assert_eq!(page.wake(), None);
        assert_eq!(page.draw(3., &[]), None);
    }
}

#[test]
fn a_fixed_offset_moves_the_entire_cycle_out_of_view() {
    let mut page = Stage::open(r##"
        state x = 500
        ZStack {
            Rect().fill("#008844").frame(width: 8, height: 8).offset(x: x)
                .keyframes(opacity: [1, 0.2], duration: 1, repeat: true)
        }.fillWidth().fillHeight()
    "##);
    for (i, x) in [500, 0, -500, 0].into_iter().enumerate() {
        let wake = page.drawn_until(i as f64, &[("x", Input::Int(x))]);
        assert_eq!(wake.is_some(), x == 0);
        assert_eq!(page.played(i as f64).is_some(), x == 0);
    }
}

fn interrupt_entrance(sides: &str, size: f64) -> Stage {
    let source = format!(r#"
        state on = false
        ZStack(alignment: .topLeading) {{
            if on {{ Image("a").frame(width: 40, height: 40).id("a").transition("{sides}") }}
        }}.fillWidth().fillHeight()
    "#);
    let mut stage = Stage::open(&source);
    stage.size = [size; 2];
    assert_eq!(stage.drawn(0., &[]), []);
    assert_eq!(stage.drawn(1., &[("on", Bool(true))]), []);
    assert!(stage.wake().is_some());
    stage
}

#[test]
fn an_interrupted_entrance_leaves_from_its_current_size_and_place() {
    let mut stage = interrupt_entrance("grow@0.5/1/linear+x20|shrink@0.25/1/linear+y40", 200.);
    for (time, alpha, scale, x, y) in [
        (1.5, 0.5, 0.75, 10., 0.),
        (1.75, 0.375, 0.625, 5., 10.),
        (2.25, 0.125, 0.375, 0., 30.),
    ] {
        let changes = [("on", Bool(false))];
        let art = stage.drawn(time, if time == 1.5 { &changes } else { &[] });
        let [view] = &art[..] else { panic!("{time}: {art:?}") };
        assert_eq!(view.name, "a");
        let side = 40. * scale;
        within(view.alpha, alpha, 0.002);
        within(view.frame.x, x + 20. - side / 2., 0.002);
        within(view.frame.y, y + 20. - side / 2., 0.002);
        within(view.frame.width, side, 0.002);
        within(view.frame.height, side, 0.002);
        assert!(stage.wake().is_some());
    }
    assert_eq!(stage.drawn(2.5, &[]), []);
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_view_that_leaves_while_it_grows_shrinks_from_the_size_on_screen() {
    let mut stage = transition_box(false, r#".transition("grow/8/linear|shrink/8/linear").animation(duration: 0.25, curve: "easeOut")"#);
    stage.draw(1., &[("on", Bool(true))]);
    stands(&stage.drawn(1.4, &[]), ("grow", 0., 0.05, 0.24, 0., 0.));
    for (time, alpha, scale) in [(1.4, 0.05, 0.24), (5.4, 0.025, 0.22)] {
        stands(&stage.drawn(time, &[("on", Bool(false))]), ("shrink", 0., alpha, scale, 0., 0.));
        let [pose] = stage.leaving()[..] else { panic!("{time}") };
        near(pose.scale, scale);
    }
}

#[test]
fn a_scaled_view_grows_to_its_own_scale_and_shrinks_from_it() {
    let mut stage = transition_box(false, r#".transition("grow@0.2|shrink@0.2").scale(0.5).animation(duration: 0.25)"#);
    let paced = Curve::named("default", 0.25, 0.);
    for (start, on) in [(1., true), (2., false)] {
        stage.draw(start, &[("on", Bool(on))]);
        for after in [0.01, 0.05, 0.125, 0.2, 0.24] {
            let shown = if on { paced.progress(after) } else { 1. - paced.progress(after) };
            stands(&stage.drawn(start + after, &[]), ("scaled", after, shown, 0.1 + 0.4 * shown, 0., 0.));
        }
        let end = stage.drawn(start + 0.26, &[]);
        if on { stands(&end, ("scaled", 0.26, 1., 0.5, 0., 0.)) } else { assert_eq!(end, []) }
    }
}

#[test]
fn a_mirrored_icon_stays_upright_while_it_grows_and_shrinks() {
    for transition in ["grow|shrink", "springGrow|springShrink", "softGrow|softShrink", "bounce|shrink", "pop|shrink"] {
        let mut stage = transition_box(false, &format!(r#".transition("{transition}").flipsForRightToLeft().animation(duration: 0.25)"#));
        stage.right_to_left = true;
        stage.draw(0.5, &[]);
        let scale = |stage: &mut Stage, time: f64, on: bool| {
            stage.draw(time, &[("on", Bool(on))]);
            let art = query(stage.id, &[Text("presentedArt")]).unwrap();
            let mut art = Reply(&art);
            assert_eq!(art.text(), "a", "{transition} at {time}");
            let [across, _, _, down, ..]: [f64; 9] = art.numbers();
            assert!(across < 0. && down > 0., "{transition} at {time}: {across} {down}");
            near(across, -down);
            down
        };
        stage.draw(1., &[("on", Bool(true))]);
        assert!(scale(&mut stage, 1.01, true) < 0.9, "{transition}");
        scale(&mut stage, 1.1, true);
        near(scale(&mut stage, 4., true), 1.);
        near(scale(&mut stage, 5., false), 1.);
        scale(&mut stage, 5.1, false);
        assert!(scale(&mut stage, 5.19, false) < 0.9, "{transition}");
    }
}

#[test]
fn an_interrupted_entrance_leaves_from_its_current_blur() {
    let mut stage = interrupt_entrance("fade/1/linear+blur8|fade/1/linear+blur16", 100.);
    for (time, alpha, radius) in [(1.5, 0.5, 4.), (2., 0.25, 10.)] {
        let changes = [("on", Bool(false))];
        let art = stage.drawn(time, if time == 1.5 { &changes } else { &[] });
        assert_eq!(names(&art), ["a"]);
        assert_eq!(alphas(&art), [alpha]);
        stage.page(|live| {
            let snapshot = live.page.snapshot().unwrap();
            let scene = snapshot.display.drawing().unwrap();
            let [sample] = &scene.exits.samples[..] else { panic!("{time}: missing exit") };
            assert_eq!(sample.pose.blur(0., 64.), radius);
        });
    }
    assert_eq!(stage.drawn(2.5, &[]), []);
    assert_eq!(stage.wake(), None);
}

#[test]
fn the_first_document_and_a_resize_show_views_at_once() {
    let mut shown = transition_box(true, FADES);
    assert_eq!(shown.drawn(0., &[]), box_art(1., 0., 40.));
    assert_eq!(shown.wake(), None);
    let mut resized = transition_box(false, FADES);
    resized.drawn(0., &[]);
    resized.size = [300., 200.];
    assert_eq!(resized.drawn(1., &[("on", Bool(true))]), box_art(1., 0., 40.));
    assert_eq!(resized.wake(), None);
}

type Moment = (&'static str, f64, f64, f64, f64, f64);

#[track_caller]
fn stands(drawn: &[Picture], (transition, _, alpha, scale, x, y): Moment) {
    let [view] = drawn else { panic!("{transition}: {drawn:?}") };
    let size = 40. * scale;
    for (shown, wanted) in [(view.alpha, alpha), (view.frame.x, x + 20. - size / 2.), (view.frame.y, y + 20. - size / 2.), (view.frame.width, size), (view.frame.height, size)] {
        assert!((shown - wanted).abs() <= 0.002, "{transition}: {view:?}");
    }
}

#[test]
fn every_kind_enters_on_its_own_curve() {
    let moments: [Moment; 15] = [
        ("springGrow/1", 0.5, 0.5, 1.02177, 0., 0.),
        ("bounce", 0.1, 0.6846, 0.1 + 0.9 * 1.061044, 0., 0.),
        ("softGrow/1", 0.1, 0.6846, 0.30901, 0., 0.),
        ("pop", 0.1, 0.5, 0.6 + 0.4 * 0.305946, 0., 0.),
        ("pop", 0.5, 1., 1.01591, 0., 0.),
        ("fade/1/spring", 0.25, 0.665, 1., 0., 0.),
        ("slide", 0.125, 0.5, 1., 0., 12. * 0.315357),
        ("slideLeading", 0.1, 0.6846, 1., -40. * 0.315357, 0.),
        ("slideLeft/1/linear", 0.25, 1., 1., -30., 0.),
        ("slideRight/1/linear", 0.25, 1., 1., 30., 0.),
        ("slideTop@100/1/spring", 0.25, 1., 1., 0., -100. * 0.334985),
        ("slideBottomFade@100/1/linear", 0.25, 0.25, 1., 0., 75.),
        ("slideLeftFade/1/spring", 0.5, 0.6846, 1., -40. * 0.057962, 0.),
        ("fade/1/linear+x10+y-20", 0.25, 0.25, 1., 7.5, -15.),
        ("slideLeft/1/linear+x10", 0.5, 1., 1., -15., 0.),
    ];
    for moment in moments {
        let (transition, after, ..) = moment;
        let mut stage = transition_box(false, &format!(r#".transition("{transition}|")"#));
        stage.drawn(0., &[]);
        stage.drawn(1., &[("on", Bool(true))]);
        assert!(stage.wake().is_some(), "{transition}");
        stands(&stage.drawn(1. + after, &[]), moment);
        assert_eq!(stage.drawn(2.1, &[]), box_art(1., 0., 40.), "{transition}");
        assert_eq!(stage.wake(), None, "{transition}");
    }
}

#[test]
fn every_kind_leaves_on_its_own_curve() {
    let moments: [Moment; 7] = [
        ("springShrink/1", 0.5, 0.5, 1. - 0.8 * 1.027215, 0., 0.),
        ("softShrink/1", 0.1, 0.3154, 1. - 0.9 * 0.23223, 0., 0.),
        ("fade/1/spring", 0.25, 0.335, 1., 0., 0.),
        ("slideRight/1/linear", 0.25, 1., 1., 10., 0.),
        ("slideTop@100/1/spring", 0.25, 1., 1., 0., -66.50153),
        ("slideBottomFade@100/1/linear", 0.25, 0.75, 1., 0., 25.),
        ("shrink@0.5/1/linear+x20", 0.5, 0.5, 0.75, 10., 0.),
    ];
    for moment in moments {
        let (transition, after, alpha, _, _, y) = moment;
        let mut stage = transition_box(true, &format!(r#".transition("|{transition}")"#));
        stage.drawn(0., &[]);
        assert_eq!(stage.drawn(1., &[("on", Bool(false))]), box_art(1., 0., 40.), "{transition}");
        let drawn = stage.drawn(1. + after, &[]);
        if transition == "slideTop@100/1/spring" {
            assert_eq!(drawn, []);
            stage.page(|live| {
                let snapshot = live.page.snapshot().unwrap();
                let [sample] = &snapshot.display.drawing().unwrap().exits.samples[..] else { panic!("{transition}") };
                within(sample.pose.opacity, alpha, 0.002);
                within(sample.pose.scale, 1., 0.002);
                within(sample.pose.offset.y, y, 0.002);
                within(sample.pose.offset.x, 0., 0.002);
            });
        } else {
            stands(&drawn, moment);
        }
        assert_eq!(stage.drawn(2., &[]), [], "{transition}");
        assert_eq!(stage.wake(), None, "{transition}");
    }
}

fn soft(duration: f64) -> Curve {
    Curve::new(CurveKind::Spring { mass: 3., stiffness: 1000., damping: 500., spring_duration: 0.5 }, duration, 0.)
}

#[test]
fn a_side_slides_shifts_and_fades_on_its_own_curves() {
    let own = Curve::named("easeIn", 0.7, 0.);
    let (quick, paced, late) = (Curve::named("easeIn", 0.3, 0.), Curve::named("easeInOut", 0.4, 0.), Curve::named("easeOut", 0.4, 0.));
    for (side, enters, comes, leaves, goes, fade) in [
        ("slideRight", [40., 0.], own, [40., 0.], own, None),
        ("slideLeftFade@30", [-30., 0.], own, [-30., 0.], own, Some(own)),
        ("slideTop/0.4/spring", [0., -30.], soft(0.4), [0., -30.], soft(0.4), None),
        ("slideBottomFade/0.4/spring", [0., 30.], soft(0.4), [0., 30.], soft(0.4), Some(late)),
        ("slideRightFade/0.3/easeIn+x5+y-7", [45., -7.], quick, [40., 0.], quick, Some(quick)),
        ("fade+y6", [0., 6.], own, [0., 6.], own, Some(own)),
        ("fade/0.4+y6", [0., 6.], paced, [0., 6.], paced, Some(paced)),
        ("fade/0.4/spring+x-9", [-9., 0.], soft(0.4), [-9., 0.], paced, Some(soft(0.4))),
        ("slideLeft@0", [0., 0.], own, [0., 0.], own, None),
    ] {
        for (on, [x, y], curve) in [(true, enters, comes), (false, leaves, goes)] {
            let name = if on { side.to_owned() } else { format!("|{side}") };
            let mut stage = Stage::ready(&format!(r#"
                state on = {}
                ZStack(alignment: .topLeading) {{
                    Rect().frame(width: 50, height: 50).fill(.red)
                    if on {{ Rect().frame(width: 40, height: 30).fill(.blue).transition("{name}").animation(duration: 0.7, curve: "easeIn").id("box") }}
                }}
            "#, !on));
            let pose = |stage: &Stage| if on { stage.entering() } else { stage.leaving().first().copied() };
            stage.draw(1., &[("on", Bool(on))]);
            for after in [0., 0.05, 0.1, 0.2, 0.29, curve.duration - 0.01] {
                stage.draw(1. + after, &[]);
                let pose = pose(&stage).or_else(|| (on && [x, y] == [0.; 2]).then(|| Moving::default().pose(0.)));
                let pose = pose.unwrap_or_else(|| panic!("{name} at {after}"));
                let away = |curve: Curve| if on { 1. - curve.progress(after) } else { curve.progress(after) };
                near(pose.offset.x, x * away(curve));
                near(pose.offset.y, y * away(curve));
                near(pose.opacity, fade.map_or(1., |fade| 1. - away(fade)));
                assert_eq!(pose.scale, 1., "{name} at {after}");
            }
            assert_eq!(stage.draw(1.01 + curve.duration, &[]), None, "{name}");
            assert_eq!(pose(&stage), None, "{name}");
        }
    }
}

#[test]
fn a_fade_keeps_the_curve_of_its_view_until_its_side_has_one() {
    let named = |name, duration| Curve::named(name, duration, 0.);
    let own = named("easeOut", 0.25);
    let bezier = Curve::new(CurveKind::Bezier([0.5, 0., 0.25, 1.]), 0.25, 0.);
    for (sides, curve, comes, goes) in [
        ("fade|fade", r#""easeOut""#, own, own),
        ("fade|fade/0.4", r#""easeOut""#, own, named("easeInOut", 0.4)),
        ("fade/0.25/easeOut|fade/0.4/easeIn", r#""easeOut""#, own, named("easeIn", 0.4)),
        ("fade/0.25/easeOut|fade/0.25/spring", r#""easeOut""#, own, soft(0.25)),
        ("fade/0.3/linear|fade/0.25/spring", r#""easeOut""#, named("linear", 0.3), soft(0.25)),
        ("fade|fade/0.25/spring", r#""easeOut""#, own, soft(0.25)),
        ("fade|fade", "cubicBezier(0.5, 0, 0.25, 1)", bezier, bezier),
    ] {
        let mut stage = transition_box(false, &format!(r#".transition("{sides}").animation(duration: 0.25, curve: {curve})"#));
        for (start, on, curve) in [(1., true, comes), (2., false, goes)] {
            let pose = |stage: &Stage| if on { stage.entering() } else { stage.leaving().first().copied() };
            stage.draw(start, &[("on", Bool(on))]);
            for after in [0., 0.05, 0.1, 0.2, curve.duration - 0.01] {
                stage.draw(start + after, &[]);
                let progress = curve.progress(after);
                near(pose(&stage).unwrap().opacity, if on { progress } else { 1. - progress });
            }
            stage.draw(start + curve.duration + 0.01, &[]);
            assert_eq!(pose(&stage), None, "{sides} {on}");
        }
    }
}

#[test]
fn a_view_shrinks_on_the_shared_springs() {
    let stiff = Curve::new(CurveKind::Spring { mass: 5., stiffness: 900., damping: 88., spring_duration: 0.8560375970676438 }, 0.4, 0.);
    for (exit, scale, curve, lasts) in [
        ("springShrink@0.5/0.4", 0.5, stiff, 0.4),
        ("softShrink/0.4", 0.1, soft(0.4), 0.2),
        ("shrink/0.4/linear", 0.2, Curve::named("linear", 0.4, 0.), 0.4),
    ] {
        let mut stage = transition_box(true, &format!(r#".transition("fade|{exit}").animation(duration: 0.25, curve: "easeOut")"#));
        stage.draw(1., &[("on", Bool(false))]);
        for after in [0., 0.05, 0.1, 0.15, 0.19, 0.2, 0.3, 0.39].into_iter().filter(|&after| after < lasts) {
            stage.draw(1. + after, &[]);
            let [pose] = stage.leaving()[..] else { panic!("{exit} at {after}") };
            near(pose.scale, 1. + (scale - 1.) * curve.progress(after));
        }
        stage.draw(1.01 + lasts, &[]);
        assert_eq!(stage.leaving(), [], "{exit}");
    }
}

#[test]
fn a_view_with_one_side_plays_the_other_in_an_animated_update() {
    let mut stage = transition_box(false, r#".transition("|slideLeft/1/linear")"#);
    stage.drawn(0., &[]);
    stage.animate(ease(1.));
    stage.drawn(1., &[("on", Bool(true))]);
    stands(&stage.drawn(1.5, &[]), ("enters", 0.5, 0.6846, 1., 0., 0.));
    let mut popped = transition_box(true, ".transition(.pop)");
    popped.drawn(0., &[]);
    popped.animate(ease(1.));
    popped.drawn(1., &[("on", Bool(false))]);
    stands(&popped.drawn(1.25, &[]), ("leaves", 0.25, 0.75, 1., 0., 0.));
    assert_eq!(popped.drawn(2., &[]), []);
}

#[test]
fn a_fade_without_sides_leaves_only_with_an_animated_update() {
    let mut stage = transition_box(false, r#".transition("fade")"#);
    stage.drawn(0., &[]);
    stage.drawn(1., &[("on", Bool(true))]);
    assert_eq!(alphas(&stage.drawn(1.1, &[])), [0.5]);
    stage.drawn(2., &[]);
    assert_eq!(stage.drawn(3., &[("on", Bool(false))]), []);
    stage.drawn(4., &[("on", Bool(true))]);
    stage.drawn(5., &[]);
    stage.animate(ease(1.));
    stage.set("on", Bool(false));
    assert_eq!(alphas(&stage.drawn(6., &[])), [1.]);
    assert_eq!(alphas(&stage.drawn(6.5, &[])), [0.5]);
    assert_eq!(stage.drawn(7., &[]), []);
}

#[test]
fn a_fade_with_its_own_animation_leaves_without_an_animated_update() {
    let mut stage = transition_box(false, r#".transition("fade").animation(duration: 1, curve: "linear")"#);
    stage.drawn(0., &[]);
    stage.drawn(1., &[("on", Bool(true))]);
    assert_eq!(alphas(&stage.drawn(1.5, &[])), [0.5]);
    stage.drawn(3., &[]);
    assert_eq!(alphas(&stage.drawn(4., &[("on", Bool(false))])), [1.]);
    assert_eq!(alphas(&stage.drawn(4.5, &[])), [0.5]);
    assert_eq!(stage.drawn(5., &[]), []);
}

#[test]
fn a_content_transition_container_wakes_until_its_swap_ends() {
    let mut stage = Stage::ready(r#"
        state on = true
        ZStack { if on { Image("a").frame(width: 40, height: 40).transition("|fade/1/linear") } }
            .contentTransition("fade").fillWidth().fillHeight()
    "#);
    stage.art();
    assert_eq!(stage.drawn(0., &[]).len(), 1);
    let wake = stage.draw(1., &[("on", Bool(false))]);
    near(wake.unwrap(), 1. / 60.);
    assert_eq!(stage.art(), []);
    near(stage.draw(1.17, &[]).unwrap(), 1. / 60.);
    assert_eq!(stage.draw(1.18_f64.next_up(), &[]), None);
    assert_eq!(stage.art(), []);
}

#[test]
fn a_plain_picture_comes_and_goes_at_once_in_a_resize_and_in_a_quiet_update() {
    for is_quiet in [false, true] {
        let mut stage = transition_box(false, "");
        stage.drawn(0., &[]);
        for (time, on) in [(1., true), (2., false)] {
            if is_quiet {
                query(stage.id, &[Text("skipEntrances")]).unwrap();
            } else {
                stage.size[0] += 100.;
            }
            stage.animate(ease(1.));
            let shown = stage.drawn(time, &[("on", Bool(on))]);
            assert_eq!(alphas(&shown), if on { vec![1.] } else { vec![] }, "{is_quiet}");
            assert_eq!(stage.wake(), None, "{is_quiet}");
        }
    }
}

#[test]
fn a_plain_picture_takes_the_duration_of_the_structure_or_of_the_update() {
    for asks_for_one in [false, true] {
        let meta = if asks_for_one { "" } else { "meta structuralAnimation = 0.2\n" };
        let mut stage = Stage::ready(&format!(r#"{meta}
            state on = false
            ZStack(alignment: .topLeading) {{ if on {{ Image("a").frame(width: 40, height: 40) }} }}.fillWidth().fillHeight()
        "#));
        stage.drawn(0., &[]);
        if asks_for_one {
            stage.animate(ease(0.2));
        }
        stage.drawn(1., &[("on", Bool(true))]);
        stands(&stage.drawn(1.1, &[]), ("enters", 0.1, 0.6846, 1., 0., 0.));
        assert_eq!(stage.drawn(1.3, &[]), box_art(1., 0., 40.), "{asks_for_one}");
        assert_eq!(stage.wake(), None, "{asks_for_one}");
    }
}

#[test]
fn none_on_a_parent_without_a_layer_stops_the_fade_of_its_new_views() {
    for (parent, alpha) in [("VStack { VIEW }", 1.), ("VStack { ZStack { VIEW } }", 1.), (r##"VStack { ZStack { VIEW }.background("#ff0000") }"##, 0.685)] {
        let view = r#"if on { Image("a").frame(width: 40, height: 40) }"#;
        let mut stage = Stage::ready(&format!("state on = false\n{}.transition(\"none\")", parent.replace("VIEW", view)));
        stage.drawn(0., &[]);
        stage.animate(ease(1.));
        stage.drawn(1., &[("on", Bool(true))]);
        assert_eq!(alphas(&stage.drawn(1.5, &[])), [alpha], "{parent}");
        stage.animate(ease(1.));
        stage.drawn(3., &[("on", Bool(false))]);
        assert_eq!(alphas(&stage.drawn(3.5, &[])), [0.5], "{parent}");
    }
}

#[test]
fn a_new_branch_fades_each_view_with_a_layer_and_leaves_as_one() {
    for (background, entering) in [("", [0.685, 0.5]), (r##".background("#ff0000")"##, [0.469, 0.342])] {
        let mut stage = Stage::ready(&format!(r#"
            state on = false
            ZStack {{
                if on {{
                    VStack(spacing: 0) {{
                        Image("a").frame(width: 40, height: 40)
                        Image("b").frame(width: 40, height: 40).transition("fade/1/linear")
                    }}{background}
                }}
            }}.fillWidth().fillHeight()
        "#));
        stage.drawn(0., &[]);
        stage.animate(ease(1.));
        stage.drawn(1., &[("on", Bool(true))]);
        let shown = stage.drawn(1.5, &[]);
        assert_eq!((names(&shown), alphas(&shown)), (vec!["a", "b"], entering.to_vec()), "{background}");
        assert_eq!(alphas(&stage.drawn(2.1, &[])), [1., 1.], "{background}");
        stage.animate(ease(1.));
        stage.drawn(3., &[("on", Bool(false))]);
        let shown = stage.drawn(3.5, &[]);
        assert_eq!((names(&shown), alphas(&shown)), (vec!["a", "b"], vec![0.5, 0.5]), "{background}");
        assert_eq!(stage.drawn(4., &[]), [], "{background}");
    }
}

#[test]
fn rows_of_a_stack_that_come_and_go_fade_in_their_places() {
    for (level, before, during) in [(0, ["a", "b", "c", "d", "f"], ["a", "e", "b", "c", "d", "f"]), (2, ["b", "c", "d", "f", "a"], ["e", "b", "c", "d", "f", "a"])] {
        let mut stage = Stage::ready(&format!(r#"
            state rows = ["a", "b", "c", "d"]
            VStack(alignment: .leading, spacing: 0) {{
                for row in rows key row {{ Image(row).frame(width: 40, height: 40).zIndex(row == "a" ? {level} : 0) }}
                Image("f").frame(width: 40, height: 40)
            }}.fillWidth().fillHeight()
        "#));
        let old = stage.drawn(0., &[]);
        assert_eq!(names(&old), before);
        stage.animate(ease(1.));
        stage.drawn(1., &[("rows", List(&[Text("a"), Text("e"), Text("d")]))]);
        let drawn = stage.drawn(1.5, &[]);
        assert_eq!(names(&drawn), during);
        let wanted = during.map(|name| match name { "b" | "c" => 0.5, "e" => 0.685, _ => 1. });
        assert_eq!(alphas(&drawn), wanted);
        assert_eq!(named(&drawn, &["b", "c"]).iter().map(|picture| picture.frame).collect::<Vec<_>>(), named(&old, &["b", "c"]).iter().map(|picture| picture.frame).collect::<Vec<_>>());
        assert_eq!(names(&stage.drawn(2.1, &[])), during.into_iter().filter(|&name| name != "b" && name != "c").collect::<Vec<_>>());
    }
}

#[test]
fn views_at_the_top_of_a_document_fade_out_in_their_places() {
    for (modifiers, rows) in [("", false), (FADES, false), ("", true), (FADES, true)] {
        let body = if rows {
            format!(r#"for row in on ? ["a", "b"] : ["b"] key row {{ Image(row).frame(width: row == "a" ? 40 : 60, height: 40){modifiers} }}"#)
        } else {
            format!(r#"if on {{ Image("a").frame(width: 40, height: 40){modifiers} }}"#)
        };
        let mut stage = Stage::ready(&format!("state on = true\n{body}"));
        let old = stage.drawn(0., &[]);
        assert_eq!(names(&old), if rows { vec!["a", "b"] } else { vec!["a"] });
        stage.animate(ease(1.));
        stage.drawn(1., &[("on", Bool(false))]);
        let half: Vec<_> = old.iter().map(|picture| Picture { alpha: if picture.name == "a" { 0.5 } else { 1. }, ..picture.clone() }).collect();
        assert_eq!(stage.drawn(1.5, &[]), half, "{body}");
        assert_eq!(stage.drawn(2.1, &[]), named(&old, &["b"]), "{body}");
        assert_eq!(stage.wake(), None, "{body}");
    }
}

#[test]
fn two_updates_of_a_stack_before_a_frame_fade_out_only_what_was_drawn() {
    let mut stage = Stage::ready(r#"
        state rows = ["a", "b", "c"]
        VStack(spacing: 0) { for row in rows key row { Image(row).frame(width: 40, height: 40) } }
    "#);
    stage.drawn(0., &[]);
    for rows in [&[Text("a"), Text("d"), Text("c")][..], &[Text("c")][..]] {
        stage.animate(ease(1.));
        stage.set("rows", List(rows));
        stage.place();
    }
    stage.drawn(1., &[]);
    let drawn = stage.drawn(1.5, &[]);
    assert_eq!((names(&drawn), alphas(&drawn)), (vec!["a", "b", "c"], vec![0.5, 0.5, 1.]));
}

#[test]
fn a_quiet_update_shows_rows_at_once() {
    let mut stage = rows(10, "", ROWS, "");
    stage.drawn(0., &[]);
    stage.animate(ease(1.));
    stage.set("rows", List(&joined(&[&[0, 99]], 2..10)));
    query(stage.id, &[Text("skipEntrances")]).unwrap();
    let drawn = stage.drawn(1., &[]);
    assert_eq!((named(&drawn, &["1"]), faded(&drawn)), (vec![], vec![]));
    assert!(!stage.transitioning());
}

#[test]
fn a_fixture_shows_its_last_state_at_once() {
    let mut stage = transition_box(false, FADES);
    stage.is_fixture = true;
    stage.drawn(0., &[]);
    assert_eq!(alphas(&stage.drawn(1., &[("on", Bool(true))])), [1.]);
    assert_eq!(stage.drawn(2., &[("on", Bool(false))]), []);
    assert_eq!(stage.wake(), None);
}
