use crate::{desktop_input::{Screen, at}, pointer::surface};
use loom_runtime::model::Value;

const TILT: &str = ".transform(matrix: [1, 0, 0, -0.004, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1])";

fn open(body: &str, states: &str) -> Screen {
    Screen::open(&format!("{states}\nZStack {{\n{body}\n}}.fillWidth().fillHeight()"), surface(240., 160.))
}

fn drawn(x: f64, y: f64) -> (f64, f64) {
    let (across, down) = (x - 50., y - 30.);
    let depth = 1. - 0.004 * across;
    (120. + across / depth, 80. + down / depth)
}

fn click(screen: &mut Screen, (x, y): (f64, f64)) -> Vec<[f64; 2]> {
    screen.click(x, y);
    let told = |event: String| {
        let mut words = event.split(' ').skip(1).map(|word| word.parse().unwrap());
        [words.next().unwrap(), words.next().unwrap()]
    };
    screen.take().into_iter().map(told).collect()
}

fn near([x, y]: [f64; 2], wanted: [f64; 2]) -> bool {
    (x - wanted[0]).abs() < 0.01 && (y - wanted[1]).abs() < 0.01
}

#[test]
fn a_click_lands_on_a_tilted_view_as_it_is_drawn() {
    let mut screen = open(&format!(r#"Rect().fill("red").frame(width: 100, height: 60).onTap {{ emit("tap", x, y) }}{TILT}"#), "");
    for (x, y) in [(1., 1.), (1., 59.), (50., 30.), (99., 1.), (99., 59.), (80., 20.)] {
        let told = click(&mut screen, drawn(x, y));
        assert!(told.len() == 1 && near(told[0], [x, y]), "{x} {y}: {told:?}");
    }
    for (x, y) in [(-2., 30.), (102., 30.), (2., -2.), (2., 62.), (98., -2.), (98., 62.)] {
        assert!(click(&mut screen, drawn(x, y)).is_empty(), "{x} {y}");
    }
}

#[test]
fn a_view_inside_a_tilted_card_gets_its_own_point() {
    let mut screen = open(
        &format!(r#"ZStack(alignment: .topLeading) {{
    Rect().fill("red").frame(width: 30, height: 20).offset(x: 60, y: 30).onTap {{ emit("tap", x, y) }}.onPress {{ emit("press", x, y) }}
}}.frame(width: 100, height: 60){TILT}"#),
        "",
    );
    let told = click(&mut screen, drawn(85., 45.));
    assert_eq!(told.len(), 3, "{told:?}");
    assert!(told.iter().all(|&point| near(point, [25., 15.])), "{told:?}");
}

#[test]
fn a_slider_on_a_tilted_card_takes_the_value_under_the_pointer() {
    let value = |look: &str, (x, y): (f64, f64)| {
        let mut screen = open(&format!("Slider(value: $level, min: 0, max: 1).frame(width: 100, height: 60){look}"), "state level = 0.5");
        screen.click(x, y);
        let Value::Double(value) = screen.value("level") else { panic!("{:?}", screen.value("level")) };
        value
    };
    for x in [10., 25., 70., 90.] {
        let flat = value("", (70. + x, 80.));
        assert_ne!(flat, 0.5, "{x}");
        assert!((value(TILT, drawn(x, 30.)) - flat).abs() < 0.001, "{x}");
    }
}

#[test]
fn a_busy_list_does_not_scroll() {
    for (look, offset) in [("", 40.), (".busy(true)", 0.)] {
        let mut screen = open(
            &format!("ScrollView(offset: $top) {{\nRect().fill(\"red\").frame(width: 60, height: 400)\n}}.frame(width: 100, height: 60){look}"),
            "state top = 0.0",
        );
        screen.move_to(120., 80.);
        screen.scroll(at(120., 80.), 0., -40., true);
        screen.frame();
        let top = match screen.value("top") {
            Value::Int(top) => top as f64,
            Value::Double(top) => top,
            other => panic!("{other:?}"),
        };
        assert_eq!(top, offset, "{look}");
    }
}
