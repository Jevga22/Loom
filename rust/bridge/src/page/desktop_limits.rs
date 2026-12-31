use super::stage::{Stage, within};
use loom_compiler::Trust;
use loom_runtime::{display::MotionLimits, model::Trust as Access, session::Input};

fn open(source: &str, trust: Trust) -> Stage {
    let document = super::form_tests::compiled(source, trust).unwrap().document;
    let access = match trust {
        Trust::Untrusted => 0,
        Trust::User => 1,
        Trust::App => 2,
    };
    Stage::open_document(source, document, access)
}

fn pair(modifiers: &str) -> (Stage, Stage) {
    let source = format!(r##"state on = false
        ZStack(alignment: .topLeading) {{
            Rect().fill("#ff0000").frame(width: 40, height: 40){modifiers}.id("box")
        }}.fillWidth().fillHeight()"##);
    let mut limited = open(&source, Trust::Untrusted);
    let mut free = open(&source, Trust::App);
    limited.draw(0., &[]);
    free.draw(0., &[]);
    (limited, free)
}

#[test]
fn an_untrusted_timeline_of_sixty_seconds_ends_at_ten_seconds() {
    let (mut limited, mut free) = pair(r#".offset(x: 5).keyframes(x: [0, 100], duration: 60, curve: "linear")"#);
    limited.draw(5., &[]);
    free.draw(5., &[]);
    within(limited.look("box").offset[0], 50., 0.5);
    within(free.look("box").offset[0], 100. / 12., 0.5);
    limited.draw(11., &[]);
    within(limited.look("box").offset[0], 5., 0.01);
    assert_eq!(limited.draw(12., &[]), None);
    assert!(free.draw(12., &[]).is_some());
}

#[test]
fn an_untrusted_timeline_stops_after_a_hundred_repeats() {
    let (mut limited, mut free) = pair(r#".keyframes(opacity: [1, 0.5], duration: 1, curve: "linear", repeat: 1000)"#);
    assert!(limited.draw(99.5, &[]).is_some());
    assert!(limited.played(99.5).is_none(), "a loop with an end stays with the page");
    assert_eq!(limited.drawn_until(101., &[]), None);
    assert!(limited.played(101.).is_none());
    assert!(free.drawn_until(101., &[]).is_some());
    assert!(free.played(101.).is_some());
}

#[test]
fn animation_of_a_thousand_seconds_runs_ten_seconds_for_an_untrusted_document() {
    let (mut limited, mut free) = pair(".offset(x: on ? 100 : 0).animation(1000)");
    limited.draw(1., &[("on", Input::Bool(true))]);
    free.draw(1., &[("on", Input::Bool(true))]);
    limited.draw(12., &[]);
    free.draw(12., &[]);
    within(limited.look("box").offset[0], 100., 0.01);
    assert!(free.look("box").offset[0] < 50.);
}

#[test]
fn the_page_sets_the_limits_of_its_trust() {
    for (trust, access, limits) in [
        (Trust::Untrusted, Access::Untrusted, MotionLimits::UNTRUSTED),
        (Trust::User, Access::User, MotionLimits::USER),
        (Trust::App, Access::App, MotionLimits::TRUSTED),
    ] {
        let mut stage = open(r#"Text("a")"#, trust);
        stage.size = [100.; 2];
        stage.draw(0., &[]);
        let actual = stage.page(|live| live.page.session().trust());
        assert_eq!(actual, access);
        assert_eq!(MotionLimits::of(actual), limits);
    }
}
