use super::*;
use loom_render::motion::Curve;

const DOT: &str = "Rect().fill(\"accent\").frame(width: 12, height: 20)";
const RED: &str = "Rect().fill(\"#ff0000\").frame(width: 12, height: 20)";
const SLIDING: &str = ".keyframes(x: [0, 80], duration: 1, repeat: false)";

fn open(source: &str) -> Shown {
    Shown::open(source, 200., 160., 1.)
}

fn placed(modifiers: &str, mark: &str) -> String {
    format!("ZStack {{ ZStack {{ {mark} }}.frame(width: 60, height: 60){modifiers} }}.frame(width: 200, height: 160)")
}

fn copies(poses: &[&str]) -> String {
    let copies: String = poses.iter().map(|pose| format!("ZStack {{ {DOT} }}.frame(width: 60, height: 60){pose}\n")).collect();
    format!("ZStack {{ {copies} }}.frame(width: 200, height: 160)")
}

#[test]
fn copies_move_turn_scale_and_fade_from_the_previous_one() {
    for dark in [false, true] {
        let shot = |source: &str| open(source).dark(dark).shot();
        let faded = RED.replace("#ff0000", "#ff000099");
        for (replicate, mark, expected) in [
            ("count: 1, x: 30", DOT, placed("", DOT)),
            ("count: 3, x: 20, y: -10", DOT, copies(&["", ".offset(x: 20, y: -10)", ".offset(x: 40, y: -20)"])),
            ("count: 2, rotation: 90", DOT, copies(&["", ".rotation(90)"])),
            ("count: 2, x: 40, scale: 0.5", DOT, copies(&["", ".scale(0.5).offset(x: 40)"])),
            ("count: 2, x: 40, opacity: -0.4", RED, placed("", &format!("ZStack {{ {RED}\n{faded}.offset(x: 40) }}"))),
            ("count: 9, x: 40, opacity: -1", RED, placed("", RED)),
        ] {
            assert_eq!(shot(&placed(&format!(".replicate({replicate})"), mark)), shot(&expected), "{replicate}");
        }
        assert_ne!(shot(&placed(".replicate(count: 2, x: 40)", DOT)), shot(&placed("", DOT)));
    }
}

#[test]
fn copies_of_a_text_turn_with_it() {
    let words = "HStack(spacing: 4) { Text(\"first\").font(size: 12).color(\"#ff0000\"); Text(\"next\").font(size: 12).color(\"#ff0000\") }.frame(width: 60, height: 60)";
    let copies = open(&placed(".replicate(count: 3, rotation: 30)", words)).shot();
    let turned = |angles: &[u32]| {
        let views: String = angles.iter().map(|angle| format!("{words}.rotation({angle})\n")).collect();
        open(&placed("", &format!("ZStack {{ {views} }}"))).shot()
    };
    let apart = copies.differs(&turned(&[0, 30, 60]));
    assert!(apart <= 2, "{apart}");
    let missing = copies.differs(&turned(&[0, 30]));
    assert!(missing > 100, "{missing}");
}

#[test]
fn the_view_itself_is_drawn_once() {
    let plate = |marks: &str, modifier: &str| open(&placed(&format!(".background(\"card\"){modifier}"), marks)).shot();
    assert_eq!(plate(DOT, ".replicate(count: 2, x: 20)"), plate(&format!("{DOT}\n{DOT}.offset(x: 20)"), ""));
}

#[test]
fn a_delay_shifts_the_animations_of_every_copy() {
    let mut moving = open(&placed(".replicate(count: 3, y: 24, delay: 0.25)", &format!("{DOT}{SLIDING}")));
    let still: String = [(40, 0), (20, 24), (0, 48)].map(|(x, y)| format!("ZStack {{ {DOT}.offset(x: {x}) }}.frame(width: 60, height: 60).offset(y: {y})\n")).concat();
    assert_eq!(moving.shots(&[0., 0.5]), open(&format!("ZStack {{ {still} }}.frame(width: 200, height: 160)")).shot());
    assert!(moving.moves(1.4));
    assert!(!moving.moves(1.6));
}

#[test]
fn delayed_copies_move_with_a_view_that_an_animated_update_moves() {
    let marks = |views: &str, y: &str| format!("ZStack {{ ZStack {{ {views} }}.offset(y: {y}) }}.frame(width: 200, height: 160)");
    let mark = |x: &str, radius: &str, modifiers: &str| {
        format!("ZStack {{ {DOT}.shadow(radius: {radius}, y: 4, opacity: 0.5).offset(x: {x}) }}.frame(width: 60, height: 60){modifiers}\n")
    };
    let curve = Curve::named("easeOut", 1., 0.);
    let [half, quarter] = [0.5, 0.25].map(|time| curve.progress(time));
    let mut moving = open(&format!(
        "state on = false\non turn() {{ withAnimation(1) {{ on = !on }} }}\n{}",
        marks(&mark("on ? 80 : 0", "on ? 12 : 4", ".replicate(count: 2, y: 24, delay: 0.25)"), "on ? 40 : 0")
    ));
    assert!(!moving.moves(0.));
    moving.at(1.).send("turn", &[]);
    let place = |share: f64, modifiers: &str| mark(&format!("{}", 80. * share), &format!("{}", 4. + 8. * share), modifiers);
    let still = marks(&(place(half, "") + &place(quarter, ".offset(y: 24)")), &format!("{}", 40. * half));
    assert_eq!(moving.shots(&[1., 1.5]), open(&still).shot());
    assert_eq!([2.1, 2.3, 2.4].map(|time| moving.moves(time)), [true, false, false]);
}

#[test]
fn delayed_copies_slide_their_border_to_another_side() {
    let edge = "Rect().frame(width: 40, height: 40).border(\"#ff0000\", top: on ? 0 : 8, bottom: on ? 8 : 0).animation(duration: 1, curve: \"linear\")";
    let mut moving = open(&format!("state on = false\non turn() {{ on = !on }}\n{}", placed(".replicate(count: 2, x: 70, delay: 0.5)", edge)));
    assert!(!moving.moves(0.));
    moving.at(1.).send("turn", &[]);
    let bar = |x: i32, y: i32| format!("Rect().fill(\"#ff0000\").frame(width: 40, height: 8).offset(x: {x}, y: {y})\n");
    assert_eq!(moving.shots(&[1., 1.75]), open(&placed("", &(bar(0, 8) + &bar(70, -8)))).shot());
}

#[test]
fn reduced_motion_keeps_copies_still() {
    let mut calm = open(&placed(".replicate(count: 3, y: 24, delay: 0.25)", &format!("{DOT}{SLIDING}")));
    calm.surface.reduces_motion = true;
    assert!(!calm.moves(0.) && !calm.moves(0.5));
    assert_eq!(calm.at(0.7).shot(), open(&placed(".replicate(count: 3, y: 24)", DOT)).shot());
}

#[test]
fn delayed_copies_take_the_colors_of_a_new_theme() {
    let source = placed(".replicate(count: 3, y: 24, delay: 0.25)", "Rect().fill(\"card\").frame(width: 12, height: 20).offset(x: 20).animation(duration: 1)");
    let mut worn = open(&source);
    assert!(!worn.moves(0.) && !worn.moves(1.));
    let day = worn.shot();
    let night = worn.dark(true).at(2.).shot();
    assert_eq!(night, open(&source).dark(true).shot());
    assert_ne!(night, day);
}

#[test]
fn a_gradient_runs_across_the_marks_of_a_ring() {
    let ring = |colors: &str, count: u32| {
        let marks = format!("ZStack {{ Rect().fill(\"#000000\").frame(width: 4, height: 14).cornerRadius(2).offset(y: -40) }}.frame(width: 120, height: 120).replicate(count: {count}, rotation: 30, opacity: -0.05)");
        open(&format!("ZStack {{ Rect().gradient(colors: [{colors}], angle: 90).frame(width: 120, height: 120).mask {{ {marks} }} }}.frame(width: 200, height: 160)")).shot()
    };
    let blended = ring("\"#ff0000\", \"#0000ff\"", 12);
    assert_ne!(blended, ring("\"#ff0000\", \"#ff0000\"", 12));
    assert_ne!(blended, ring("\"#ff0000\", \"#0000ff\"", 1));
}
