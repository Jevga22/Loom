use super::{queries::query, stage::{Picture, Reply, Stage, ease, near, within}};
use loom_runtime::{model::Frame, session::{Input, Input::{Bool, Text}}};

impl Stage {
    fn shot(&mut self, time: f64, changes: &[(&str, Input<'_>)]) -> Vec<Picture> {
        self.draw(time, changes);
        self.art()
    }
}

fn names(pictures: &[Picture]) -> Vec<&str> {
    pictures.iter().map(|picture| picture.name.as_str()).collect()
}

fn sided(body: &str) -> Stage {
    let mut stage = Stage::open(&sided_source(body, false));
    stage.size = [100.; 2];
    stage
}

fn sided_source(body: &str, on: bool) -> String {
    format!("state on = {on}\nstate more = false\nZStack(alignment: .topLeading) {{\n{body}\n}}.fillWidth().fillHeight()")
}

fn held(on: bool, body: &str) -> Stage {
    let mut stage = Stage::open(&sided_source(body, on));
    stage.size = [100.; 2];
    stage
}

fn image(name: &str, modifiers: &str) -> String {
    format!(r#"Image("{name}").frame(width: 40, height: 40).id("{name}"){modifiers}"#)
}

fn coming(transition: &str, modifiers: &str) -> String {
    let view = image("a", &format!(r#"{modifiers}.transition("{transition}")"#));
    format!("if on {{ {view} }}")
}

fn enter(stage: &mut Stage, time: f64) -> u64 {
    stage.shot(time - 1., &[]);
    stage.shot(time, &[("on", Bool(true))]);
    stage.identity("a")
}

fn leave(stage: &mut Stage, time: f64) -> u64 {
    stage.shot(time - 1., &[]);
    let owner = stage.identity("a");
    stage.shot(time, &[("on", Bool(false))]);
    owner
}

fn pose(stage: &Stage, owner: u64, own: f64) -> Option<[f64; 2]> {
    let answer = query(stage.id, &[Text("transitionState"), Input::Int(owner as i64), Input::Double(own)])?;
    (!answer.is_empty()).then(|| Reply(&answer).numbers())
}

fn blur(stage: &Stage, owner: u64, own: f64) -> f64 {
    pose(stage, owner, own).unwrap()[1]
}

fn soft(stage: &Stage) -> Vec<String> {
    let answer = query(stage.id, &[Text("blurredArt")]).unwrap();
    let mut reply = Reply(&answer);
    let mut names = Vec::new();
    while !reply.0.is_empty() {
        names.push(reply.text());
        let _: [f64; 9] = reply.numbers();
        reply.byte();
    }
    names
}

fn shows(pictures: &[Picture], alphas: &[f64]) {
    assert_eq!(pictures.len(), alphas.len(), "{pictures:?}");
    for (picture, &alpha) in pictures.iter().zip(alphas) {
        within(picture.alpha, alpha, 0.0006);
    }
}

fn whole(pictures: &[Picture], alpha: f64) {
    shows(pictures, &[alpha]);
    assert_eq!((pictures[0].name.as_str(), pictures[0].frame), ("a", Frame { x: 0., y: 0., width: 40., height: 40. }));
}

#[test]
fn a_side_with_only_a_blur_plays_in_and_out() {
    let mut stage = sided(&coming("+blur8|+blur8", ""));
    let owner = enter(&mut stage, 1.);
    near(blur(&stage, owner, 0.), 8.);
    whole(&stage.shot(1.1, &[]), 1.);
    assert_eq!(soft(&stage), ["a"]);
    within(blur(&stage, owner, 0.), 4., 0.01);
    whole(&stage.shot(1.25, &[]), 1.);
    assert!(soft(&stage).is_empty());
    assert_eq!(stage.wake(), None);
    leave(&mut stage, 3.);
    near(blur(&stage, owner, 0.), 0.);
    whole(&stage.shot(3.1, &[]), 0.5);
    within(blur(&stage, owner, 0.), 4., 0.01);
    assert!(stage.shot(3.25, &[]).is_empty());
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_blur_takes_the_time_and_the_curve_of_its_side() {
    let mut stage = sided(&coming("fade/1/linear+blur8|fade/2/linear+blur6", ""));
    let owner = enter(&mut stage, 1.);
    for (time, radius) in [(1.25, 6.), (1.75, 2.)] {
        stage.shot(time, &[]);
        within(blur(&stage, owner, 0.), radius, 1e-9);
    }
    leave(&mut stage, 5.);
    for (time, radius) in [(5.5, 1.5), (6.5, 4.5)] {
        stage.shot(time, &[]);
        within(blur(&stage, owner, 0.), radius, 1e-9);
    }
}

#[test]
fn a_blur_with_its_own_duration_slows_down_and_ends_by_itself() {
    let half = ease(0.5).progress(0.25);
    assert!(half > 0.6);
    let mut stage = sided(&coming("fade/1/linear+blur8/0.5|fade/1/linear+blur8/0.5", ""));
    let owner = enter(&mut stage, 1.);
    stage.shot(1.25, &[]);
    within(blur(&stage, owner, 0.), 8. * (1. - half), 1e-9);
    assert_eq!(soft(&stage), ["a"]);
    shows(&stage.shot(1.5, &[]), &[0.5]);
    near(blur(&stage, owner, 0.), 0.);
    assert!(soft(&stage).is_empty());
    leave(&mut stage, 4.);
    stage.shot(4.25, &[]);
    within(blur(&stage, owner, 0.), 8. * half, 1e-9);
    shows(&stage.shot(4.75, &[]), &[0.25]);
    near(blur(&stage, owner, 0.), 8.);
    assert!(stage.shot(5., &[]).is_empty());
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_view_goes_when_its_fade_ends_whatever_its_blur_takes() {
    let mut stage = held(true, &coming("|fade/0.2/linear+blur8/5", ""));
    let owner = leave(&mut stage, 2.);
    shows(&stage.shot(2.1, &[]), &[0.5]);
    assert!(blur(&stage, owner, 0.) > 0.);
    assert!(stage.shot(2.25, &[]).is_empty());
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_view_with_a_blur_of_its_own_enters_to_it_and_leaves_from_it() {
    let mut stage = sided(&coming("fade/1/linear+blur8|fade/1/linear+blur8", ".blur(4)"));
    let owner = enter(&mut stage, 1.);
    near(blur(&stage, owner, 4.), 8.);
    stage.shot(1.5, &[]);
    near(blur(&stage, owner, 4.), 6.);
    shows(&stage.shot(2., &[]), &[1.]);
    assert_eq!(soft(&stage), ["a"]);
    leave(&mut stage, 4.);
    near(blur(&stage, owner, 4.), 4.);
    stage.shot(4.5, &[]);
    near(blur(&stage, owner, 4.), 6.);
}

#[test]
fn a_slide_blurs_only_on_its_way_in() {
    let mut stage = sided(&coming("slideLeft/1/linear+blur8|slideLeft/1/linear+blur8", ""));
    let owner = enter(&mut stage, 1.);
    near(blur(&stage, owner, 0.), 8.);
    leave(&mut stage, 3.);
    let shown = stage.shot(3.5, &[]);
    shows(&shown, &[1.]);
    assert_eq!(shown[0].frame, Frame { x: -20., y: 0., width: 40., height: 40. });
    near(blur(&stage, owner, 0.), 0.);
    assert!(soft(&stage).is_empty());
}

#[test]
fn only_an_exit_that_does_not_slide_blurs() {
    for (exit, radius) in [("fade/0.4+blur6", 3.), ("slideRight/0.4+blur6", 0.), ("slideRightFade/0.4+blur6", 0.)] {
        let mut stage = held(true, &coming(&format!("|{exit}"), ""));
        let owner = leave(&mut stage, 1.);
        assert_eq!(stage.shot(1.2, &[]).len(), 1, "{exit}");
        near(blur(&stage, owner, 0.), radius);
        assert_eq!(soft(&stage).is_empty(), radius == 0., "{exit}");
    }
}

#[test]
fn a_blur_never_passes_the_limit_of_its_document_and_still_ends() {
    for (access, trust, limit) in [(0, loom_compiler::Trust::Untrusted, 30.), (2, loom_compiler::Trust::App, 200.)] {
        for (radius, shown) in [("1e300", limit), ("inf", limit), ("29", 29.), ("nan", 0.), ("-5", 0.), ("", 0.)] {
            let source = sided_source(&coming(&format!("fade+blur{radius}|fade+blur{radius}"), ""), false);
            let options = loom_compiler::Options {
                trust, prelude: None, libraries: &loom_compiler::libraries::Libraries::standard(),
                resolver: None, source_id: None, lints: false, pixels: false,
            };
            let mut stage = Stage::open_document(&source, loom_compiler::compile(&source, &options).unwrap().document, access);
            stage.size = [100.; 2];
            let owner = enter(&mut stage, 1.);
            near(blur(&stage, owner, 0.), shown);
            stage.shot(1.3, &[]);
            assert_eq!(stage.wake(), None, "{radius} under {limit}");
            leave(&mut stage, 3.);
            stage.shot(3.19, &[]);
            within(blur(&stage, owner, 0.), shown, 0.05 * limit);
            assert!(stage.shot(3.3, &[]).is_empty(), "{radius} under {limit}");
            assert_eq!(stage.wake(), None, "{radius} under {limit}");
        }
    }
    for duration in ["inf", "1e300", "nan", "-1", "0"] {
        let mut stage = sided(&coming(&format!("fade+blur8/{duration}|fade+blur8/{duration}"), ""));
        let owner = enter(&mut stage, 1.);
        for time in [1.1, 2., 100.] {
            stage.shot(time, &[]);
            assert!(pose(&stage, owner, 0.).is_none_or(|[_, radius]| radius <= 8.), "{duration}");
        }
        stage.shot(200., &[("on", Bool(false))]);
        assert_eq!(names(&stage.shot(200.1, &[])), ["a"], "{duration}");
        assert!(blur(&stage, owner, 0.) <= 8., "{duration}");
        assert!(stage.shot(200.3, &[]).is_empty(), "{duration}");
        assert_eq!(stage.wake(), None, "{duration}");
    }
}

#[test]
fn only_a_running_blur_is_drawn_apart() {
    for transition in ["fade|fade", "bounce+below|slideLeft+below", "none+blur8|fade", "fade+blur0|fade+blur0"] {
        let mut stage = sided(&coming(transition, ""));
        enter(&mut stage, 1.);
        for time in [1., 1.1, 1.5] {
            stage.shot(time, &[]);
            assert!(soft(&stage).is_empty(), "{transition}");
        }
        assert!(query(stage.id, &[Text("transitioning")]).unwrap()[0] == 0, "{transition}");
        stage.shot(3., &[("on", Bool(false))]);
        stage.shot(3.1, &[]);
        assert!(soft(&stage).is_empty(), "{transition}");
    }
}

#[test]
fn reduced_motion_keeps_the_blur_and_the_order_of_an_exit() {
    let leaving = image("row_2", r#".transition("|fade/1/linear+blur8+below")"#);
    let mut stage = held(true, &format!("{}\nif on {{ {leaving} }}", image("row_1", "")));
    stage.reduces_motion = true;
    stage.shot(0., &[]);
    let owner = stage.identity("row_2");
    stage.shot(1., &[("on", Bool(false))]);
    assert_eq!(names(&stage.shot(1.5, &[])), ["row_2", "row_1"]);
    near(blur(&stage, owner, 0.), 4.);
}

#[test]
fn a_view_that_sinks_leaves_under_the_first_sibling_of_its_kind() {
    let cases = [
        ("|fade/1/linear+below", "row", &["other_1", "row_3", "row_1", "row_2", "row_4"][..]),
        ("|shrink/1/linear+below", "row", &["other_1", "row_3", "row_1", "row_2", "row_4"]),
        ("|slideLeft/1/linear+below", "row", &["other_1", "row_3", "row_1", "row_2", "row_4"]),
        ("|none/1/linear+below", "row", &["other_1", "row_3", "row_1", "row_2", "row_4"]),
        ("|/1/linear+below", "row", &["other_1", "row_3", "row_1", "row_2", "row_4"]),
        ("|fade/1/linear", "row", &["other_1", "row_1", "row_2", "row_3", "row_4"]),
        ("fade/1/linear+below|fade/1/linear", "row", &["other_1", "row_1", "row_2", "row_3", "row_4"]),
        ("|fade/1/linear+below", "tile", &["other_1", "tile_1", "tile_2", "row_3", "tile_4"]),
        ("|none+below", "row", &["other_1", "row_1", "row_2", "row_4"]),
    ];
    for (transition, kind, expected) in cases {
        let [first, second, last] = ["1", "2", "4"].map(|at| image(&format!("{kind}_{at}"), ""));
        let leaving = image("row_3", &format!(r#".transition("{transition}")"#));
        let mut stage = held(true, &format!("{}\n{first}\n{second}\nif on {{ {leaving} }}\n{last}", image("other_1", "")));
        let before = stage.shot(0., &[]);
        let [one, two, four] = ["1", "2", "4"].map(|at| format!("{kind}_{at}"));
        assert_eq!(names(&before), ["other_1", &one, &two, "row_3", &four]);
        stage.shot(1., &[("on", Bool(false))]);
        assert_eq!(names(&stage.shot(1.5, &[])), expected, "{transition} {kind}");
    }
}

#[test]
fn a_view_that_sinks_keeps_its_depth() {
    let below = r#".transition("|fade/1/linear+below")"#;
    let mut stage = held(true, &format!(
        "{}\n{}\nif on {{ {} }}\nif on {{ {} }}\n{}",
        image("row_1", ".zIndex(-1)"), image("row_2", ""), image("row_3", below),
        image("row_4", &format!(".zIndex(1){below}")), image("row_5", ".zIndex(1)"),
    ));
    assert_eq!(names(&stage.shot(0., &[])), ["row_1", "row_2", "row_3", "row_4", "row_5"]);
    stage.shot(1., &[("on", Bool(false))]);
    assert_eq!(names(&stage.shot(1.5, &[])), ["row_1", "row_3", "row_2", "row_4", "row_5"]);
}

#[test]
fn a_view_that_sinks_keeps_its_depth_whatever_the_depth_of_its_sibling() {
    for (sibling, order) in [
        (".zIndex(-1)", &["row_1", "row_2", "other"][..]),
        (".zIndex(1)", &["row_2", "other", "row_1"]),
        (".hidden(true)", &["other", "row_2"]),
    ] {
        let leaving = image("row_2", r#".transition("|fade/1/linear+below")"#);
        let mut stage = held(true, &format!("{}\n{}\nif on {{ {leaving} }}", image("row_1", sibling), image("other", "")));
        stage.shot(0., &[]);
        stage.shot(1., &[("on", Bool(false))]);
        assert_eq!(names(&stage.shot(1.5, &[])), order, "{sibling}");
    }
}

#[test]
fn a_view_that_comes_back_covers_the_one_that_sinks() {
    let coming = image("row_2", r#".transition("fade/1/linear+blur8|fade/1/linear+blur8+below")"#);
    let mut stage = held(true, &format!("{}\nif on {{ {coming} }}", image("row_1", "")));
    stage.shot(0., &[]);
    let old = stage.identity("row_2");
    stage.shot(1., &[("on", Bool(false))]);
    assert_eq!(names(&stage.shot(1.5, &[("on", Bool(true))])), ["row_2", "row_1"]);
    let new = stage.identity("row_2");
    assert_ne!(old, new);
    shows(&stage.shot(1.75, &[]), &[0.25, 1., 0.25]);
    near(blur(&stage, old, 0.), 6.);
    near(blur(&stage, new, 0.), 6.);
    stage.shot(1.8, &[("on", Bool(false))]);
    shows(&stage.shot(1.9, &[]), &[0.1, 0.27, 1.]);
    assert_eq!(names(&stage.shot(2.9, &[])), ["row_1"]);
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_view_replaced_under_the_same_name_sinks_under_the_new_one() {
    let side = r#".transition("fade/1/linear|fade/1/linear+below")"#;
    let mut stage = held(true, &format!("if on {{ {} }} else {{ {} }}", image("title_a", side), image("title_b", side)));
    stage.shot(0., &[]);
    stage.shot(1., &[("on", Bool(false))]);
    assert_eq!(names(&stage.shot(1.5, &[])), ["title_a", "title_b"]);
    stage.shot(1.6, &[("on", Bool(true))]);
    let three = stage.shot(1.7, &[]);
    assert_eq!(names(&three), ["title_b", "title_a", "title_a"]);
    shows(&three, &[0.54, 0.1, 0.3]);
    assert_eq!(names(&stage.shot(3., &[])), ["title_a"]);
}

#[test]
fn a_view_stays_under_the_sibling_it_sank_below_when_that_one_leaves_too() {
    let plain = image("row_1", r#".transition("|fade/1/linear")"#);
    let sinking = image("row_3", r#".transition("|fade/1/linear+below")"#);
    let mut stage = held(true, &format!(
        "{}\nif !more {{ {plain} }}\n{}\nif on {{ {sinking} }}\n{}",
        image("low", ""), image("row_2", ""), image("top", ""),
    ));
    stage.shot(0., &[]);
    stage.shot(1., &[("on", Bool(false))]);
    assert_eq!(names(&stage.shot(1.2, &[("more", Bool(true))])), ["low", "row_3", "row_1", "row_2", "top"]);
    assert_eq!(names(&stage.shot(1.5, &[])), ["low", "row_3", "row_1", "row_2", "top"]);
    assert_eq!(names(&stage.shot(2.1, &[])), ["low", "row_1", "row_2", "top"]);
    assert_eq!(names(&stage.shot(2.3, &[])), ["low", "row_2", "top"]);
}

#[test]
fn views_that_sink_together_keep_their_order() {
    let [second, third, fourth] = [("row_2", "+below"), ("row_3", ""), ("row_4", "+below")]
        .map(|(name, sinks)| image(name, &format!(r#".transition("|fade/1/linear{sinks}")"#)));
    let mut stage = held(true, &format!("{}\nif on {{\n{second}\n{third}\n{fourth}\n}}", image("row_1", "")));
    stage.shot(0., &[]);
    stage.shot(1., &[("on", Bool(false))]);
    assert_eq!(names(&stage.shot(1.5, &[])), ["row_2", "row_4", "row_1", "row_3"]);
}

fn block(own: &str, exit: &str, modifiers: &str, around: &str) -> Stage {
    let text = image("text", &format!(r#".transition("|{own}")"#));
    held(true, &format!(
        "if on {{\nZStack(alignment: .topLeading) {{\nZStack(alignment: .topLeading) {{ {text} }}.padding(leading: 10, top: 20)\n{}\n}}{modifiers}.transition(\"{exit}\").id(\"block\")\n}}\n{}\n{around}",
        image("photo", ""), image("next", ""),
    ))
}

#[test]
fn a_lifted_view_plays_its_own_exit_and_blur_over_the_rest() {
    let mut stage = block("fade/1/linear+blur8+lift", "|fade/0.2/linear", "", "");
    let before = stage.shot(0., &[]);
    assert_eq!(names(&before), ["text", "photo", "next"]);
    let (owner, text) = (stage.identity("block"), stage.identity("text"));
    stage.shot(1., &[("on", Bool(false))]);
    let composed = stage.shot(1.1, &[]);
    let answer = query(stage.id, &[Text("transitionState"), Input::Int(owner as i64), Text("photo")]).unwrap();
    let [local, group, shown] = Reply(&answer).numbers();
    near(group, 0.5);
    near(shown, 0.5);
    near(local, before[1].alpha);
    assert_eq!(names(&composed), ["photo", "next", "text"]);
    shows(&composed, &[0.5, 1., 0.9]);
    assert_eq!((composed[0].frame, composed[1].clone(), composed[2].frame), (before[1].frame, before[2].clone(), before[0].frame));
    near(pose(&stage, owner, 0.).unwrap()[0], 0.5);
    assert_eq!(soft(&stage), ["text"]);
    let later = stage.shot(1.5, &[]);
    assert_eq!(names(&later), ["next", "text"]);
    shows(&later, &[1., 0.5]);
    assert_eq!((later[0].frame, later[1].frame), (before[2].frame, before[0].frame));
    near(blur(&stage, text, 0.), 4.);
    assert_eq!(names(&stage.shot(2., &[])), ["next"]);
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_part_of_an_old_row_blurs_and_lifts_out_too() {
    let text = image("text", r#".transition("|fade/1/linear+blur8+lift")"#);
    let mut stage = held(true, &format!(
        "ScrollView {{ List(spacing: 0) {{ for row in range(1) key row {{ ZStack(alignment: .topLeading) {{\nif on {{ ZStack(alignment: .topLeading) {{ ZStack {{ {text} }}.padding(leading: 10, top: 20) }}.transition(\"|fade/0.2/linear\") }}\n{}\n}}.fillWidth() }} }} }}.fillWidth().fillHeight()",
        image("next", ""),
    ));
    let before = stage.shot(0., &[]);
    assert_eq!(names(&before), ["text", "next"]);
    let owner = stage.identity("text");
    stage.shot(1., &[("on", Bool(false))]);
    let later = stage.shot(1.5, &[]);
    assert_eq!(names(&later), ["next", "text"]);
    shows(&later, &[1., 0.5]);
    assert_eq!((later[0].clone(), later[1].frame), (before[1].clone(), before[0].frame));
    assert_eq!(soft(&stage), ["text"]);
    near(blur(&stage, owner, 0.), 4.);
    assert_eq!(names(&stage.shot(2., &[])), ["next"]);
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_lifted_view_is_not_drawn_again_with_the_block_it_left() {
    let mut stage = block("fade/0.2/linear+blur8+lift", "|fade/1/linear", "", "");
    stage.shot(0., &[]);
    stage.shot(1., &[("on", Bool(false))]);
    assert_eq!(names(&stage.shot(1.1, &[])), ["photo", "next", "text"]);
    assert_eq!(names(&stage.shot(1.5, &[])), ["photo", "next"]);
    assert_eq!(names(&stage.shot(2., &[])), ["next"]);
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_view_stays_in_its_block_without_a_blur_or_when_the_block_goes_at_once() {
    for own in ["fade/1/linear+lift", "fade/1/linear+blur8", ""] {
        let mut stage = block(own, "|fade/0.2/linear", "", "");
        stage.shot(0., &[]);
        stage.shot(1., &[("on", Bool(false))]);
        assert_eq!(names(&stage.shot(1.1, &[])), ["text", "photo", "next"], "{own}");
        assert_eq!(names(&stage.shot(1.5, &[])), ["next"], "{own}");
    }
    let mut stage = block("fade/1/linear+blur8+lift", "|none", "", "");
    stage.shot(0., &[]);
    assert_eq!(names(&stage.shot(1., &[("on", Bool(false))])), ["next"]);
    assert_eq!(stage.wake(), None);
}

#[test]
fn a_lifted_view_keeps_its_middle_and_its_block_until_it_is_gone() {
    let mut stage = block("fade/1/linear+blur8+lift", "|fade/0.2/linear", ".scale(0.5)", &image("raised", ".zIndex(1)"));
    let before = stage.shot(0., &[]);
    let first = before[0].frame;
    near(first.width, 20.);
    let (owner, text) = (stage.identity("block"), stage.identity("text"));
    let lifts = |stage: &Stage| query(stage.id, &[Text("transitionState"), Input::Int(owner as i64), Input::Int(text as i64)]).unwrap();
    assert_eq!(lifts(&stage), [1]);
    stage.shot(1., &[("on", Bool(false))]);
    let after = stage.shot(1.5, &[]);
    assert_eq!(names(&after), ["next", "text", "raised"]);
    let lifted = after[1].frame;
    near(lifted.width, 40.);
    within(lifted.x + lifted.width / 2., first.x + first.width / 2., 0.01);
    within(lifted.y + lifted.height / 2., first.y + first.height / 2., 0.01);
    assert!(pose(&stage, text, 0.).is_some());
    stage.shot(2.1, &[]);
    assert!(pose(&stage, text, 0.).is_none());
}

#[test]
fn a_lifted_view_is_under_the_block_it_left_when_that_one_is_higher() {
    for (around, order) in [(String::new(), &["next", "text", "photo"][..]), (image("raised", ".zIndex(1)"), &["next", "text", "photo", "raised"])] {
        let mut stage = block("fade/1/linear+blur8+lift", "|fade/0.2/linear", ".zIndex(1)", &around);
        assert_eq!(names(&stage.shot(0., &[])), order);
        stage.shot(1., &[("on", Bool(false))]);
        let drawn = stage.shot(1.1, &[]);
        assert_eq!(names(&drawn), order);
        within(drawn[1].alpha, 0.9, 0.0006);
    }
}

#[test]
fn a_view_is_lifted_when_its_block_changed_just_before_it_goes() {
    let blocks: Vec<_> = (0..20).map(|at| {
        let text = image(&format!("text_{at}"), r#".transition("|fade/1/linear+blur8+lift")"#);
        format!("ZStack {{\nZStack {{\n{text}\nif !more {{ {} }}\n}}\n}}.transition(\"|fade/0.2/linear\")", image("photo", ""))
    }).collect();
    let mut stage = held(true, &format!("if on {{\n{}\n}}", blocks.join("\n")));
    stage.shot(0., &[]);
    stage.set("more", Bool(true));
    stage.shot(1., &[("on", Bool(false))]);
    let expected: Vec<_> = (0..20).map(|at| format!("text_{at}")).collect();
    assert_eq!(names(&stage.shot(1.5, &[])), expected);
}

#[test]
fn a_hidden_part_of_a_block_is_not_lifted() {
    let text = image("text", r#".transition("|fade/1/linear+blur8+lift")"#);
    let mut stage = held(true, &format!(
        "if on {{\nZStack(alignment: .topLeading) {{\nZStack {{ {text} }}.hidden(more)\n{}\n}}.transition(\"|fade/1/linear\")\n}}",
        image("photo", ""),
    ));
    assert_eq!(names(&stage.shot(0., &[])), ["text", "photo"]);
    assert_eq!(names(&stage.shot(1., &[("more", Bool(true))])), ["photo"]);
    stage.shot(2., &[("on", Bool(false))]);
    assert_eq!(names(&stage.shot(2.5, &[])), ["photo"]);
}
