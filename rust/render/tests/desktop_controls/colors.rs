use crate::{
    desktop_input::{Host, Screen, near},
    pointer::surface,
};
use loom_runtime::{
    controls::batch::Input as Touch,
    session::{Event, Input},
};

const BLUE: &str = "#2481cc";
const LEFTMOST: f64 = 22.5 / 350.;
const RIGHTMOST: f64 = 327.5 / 350.;

fn picker(color: &str, keeps: bool, width: f64, height: f64) -> Screen {
    let change = if keeps { "color = newValue; " } else { "" };
    let source = format!(
        "state color = \"{color}\"
        state locked = false
        state saving = false
        on paint(c) {{ color = c }}
        VStack(spacing: 0) {{
            ColorPicker(color: color).frame(width: {width}, height: {height}).disabled(locked).onTap {{ emit(\"tap\") }}
                .onChange {{ {change}emit(\"color\", newValue) }}
        }}.busy(saving)"
    );
    Screen::open(&source, surface(width, height))
}

fn open(color: &str) -> Screen {
    picker(color, true, 350., 122.)
}

#[derive(Debug)]
struct Shown {
    hex: String,
    hue: f64,
    saturation: f64,
    brightness: f64,
}

impl Screen {
    fn colors(&mut self) -> Vec<String> {
        self.take().iter().map(|event| event.strip_prefix("color ").unwrap_or(event).to_owned()).collect()
    }

    fn paint(&mut self, color: Input<'_>) {
        self.page.step(&[Event::Handler("paint", &[color])], &[], self.surface, &mut Host).unwrap();
        self.hear();
        self.frame();
    }

    fn sweep(&mut self, points: &[(f64, f64)]) {
        self.down(points[0].0, points[0].1);
        self.frame();
        for &(x, y) in &points[1..] {
            self.drag_to(x, y);
            self.frame();
        }
    }

    fn gesture(&mut self, points: &[(f64, f64)]) {
        self.sweep(points);
        let &(x, y) = points.last().unwrap();
        self.up(x, y);
        self.frame();
    }

    fn color(&self) -> Shown {
        let page = self.page.snapshot().unwrap();
        let scene = page.display.drawing().unwrap();
        let [(_, gray), (disc, color)] = self.fills()[..] else { panic!("no picker") };
        let disc = disc.frame;
        let hex = color[..3].iter().map(|part| format!("{:02x}", (part * 255.).round() as u8)).collect::<String>();
        let bright = scene.stops[9].1;
        let low = bright[..3].iter().copied().fold(1., f64::min);
        Shown {
            hex: format!("#{hex}"),
            hue: (disc.x + disc.width / 2.) / 350.,
            saturation: 1. - low,
            brightness: gray[0],
        }
    }

    fn hex(&self) -> String {
        self.color().hex
    }

    fn shows(&self, hue: f64, saturation: f64, brightness: f64) {
        let shown = self.color();
        for (value, wanted) in [(shown.hue, hue), (shown.saturation, saturation), (shown.brightness, brightness)] {
            assert!(near(value, wanted, 1e-9), "{shown:?} {hue} {saturation} {brightness}");
        }
    }
}

#[test]
fn every_colour_survives_the_conversion() {
    let mut screen = open(BLUE);
    for channel in (0..=255).step_by(15) {
        for [r, g, b] in [
            [channel, 40, 200],
            [200, channel, 40],
            [40, 200, channel],
            [channel, channel, channel],
            [channel, channel, 90],
        ] {
            let hex = format!("#{r:02x}{g:02x}{b:02x}");
            screen.paint(Input::Text(&hex));
            assert_eq!(screen.hex(), hex);
        }
    }
}

#[test]
fn press_drag_and_release_report_the_colour() {
    let mut screen = open("#ff0000");
    screen.gesture(&[(175., 41.), (175., 41.), (70., 0.)]);
    assert_eq!(screen.colors(), ["#80ffff", "#ccff00", "#ccff00"]);
}

#[test]
fn a_gesture_keeps_its_part() {
    let mut screen = open("#ff0000");
    screen.gesture(&[(175., 97.), (241.5, 10.)]);
    screen.shows(LEFTMOST, 1., 0.25);
    screen.gesture(&[(241.5, 77.), (42., 40.)]);
    assert_eq!(screen.color().brightness, 1.);
    screen.gesture(&[(70., 41.), (140., 97.)]);
    screen.shows(0.4, 0., 1.);
}

#[test]
fn padding_keeps_the_color_under_the_pointer_on_press_and_drag() {
    let colors = |modifier: &str, x: f64| {
        let source = format!(r##"
            ZStack(alignment: .topLeading) {{
                Rect().frame(width: 260, height: 400).onTap {{ emit("back") }}
                ColorPicker(color: "#2481cc"){modifier}.onChange {{ emit("color", newValue) }}
            }}"##);
        let mut screen = Screen::open(&source, surface(260., 400.));
        screen.down(x + 50., 30.);
        screen.drag_to(x + 90., 20.);
        screen.up(x + 90., 20.);
        screen.take()
    };
    let plain = colors(".frame(width: 200, height: 122)", 0.);
    assert_eq!(plain.iter().collect::<std::collections::BTreeSet<_>>().len(), 2);
    assert_eq!(colors(".frame(width: 240, height: 122).padding(leading: 40)", 40.), plain);
}

#[test]
fn a_drag_outside_is_clamped() {
    let mut screen = open(BLUE);
    let brightness = screen.color().brightness;
    screen.gesture(&[(100., 30.), (-900., -900.)]);
    screen.shows(LEFTMOST, 1., brightness);
    screen.gesture(&[(100., 30.), (f64::INFINITY, 900.)]);
    screen.shows(RIGHTMOST, 0., brightness);
    screen.gesture(&[(100., 97.), (900., 900.)]);
    assert_eq!(screen.colors().last().unwrap(), "#000000");
    screen.gesture(&[(100., 97.), (-900., 97.)]);
    assert_eq!(screen.colors().last().unwrap(), "#ffffff");
}

#[test]
fn black_white_and_gray_keep_the_hue() {
    let mut screen = open(BLUE);
    let first = screen.color();
    screen.gesture(&[(100., 97.), (500., 97.)]);
    assert_eq!(screen.colors().last().unwrap(), "#000000");
    screen.shows(first.hue, first.saturation, 0.);
    screen.gesture(&[(100., 97.), (0., 97.)]);
    screen.gesture(&[(140., 40.), (140., 300.)]);
    assert_eq!(screen.colors().last().unwrap(), "#ffffff");
    screen.shows(0.4, 0., 1.);
}

#[test]
fn the_screens_colour_wins_and_its_echo_does_not() {
    let mut screen = picker(BLUE, false, 350., 122.);
    screen.sweep(&[(175., 41.)]);
    let picked = screen.hex();
    assert_ne!(picked, BLUE);
    screen.paint(Input::Text("#ff6a00"));
    assert_eq!(screen.hex(), "#ff6a00");
    screen.drag_to(175., 41.);
    assert_eq!(screen.colors(), [picked.as_str(), "#80ffff"]);
    screen.up(175., 41.);
    screen.paint(Input::Text("#123456"));
    assert_eq!(screen.hex(), "#123456");
    let texts = ["", "#12345", "+12345", "red", "#zzzzzz"].map(Input::Text);
    for bad in [Input::Null, Input::Int(5), Input::Double(f64::NAN)].into_iter().chain(texts) {
        screen.paint(bad);
        assert_eq!(screen.hex(), "#123456");
    }
}

#[test]
fn a_disabled_or_busy_picker_ends_the_drag_without_a_release() {
    for block in ["locked", "saving"] {
        let mut screen = open(BLUE);
        screen.sweep(&[(100., 30.)]);
        for on in [true, false] {
            screen.set(block, Input::Bool(on));
            screen.frame();
        }
        screen.drag_to(200., 50.);
        screen.up(200., 50.);
        assert_eq!(screen.colors().len(), 1, "{block}");
        screen.set(block, Input::Bool(true));
        screen.frame();
        screen.gesture(&[(100., 30.), (200., 50.)]);
        assert!(screen.take().is_empty(), "{block}");
    }
}

#[test]
fn a_removed_picker_ends_the_drag() {
    let source = r##"state shown = true
        VStack { if shown { HStack { ColorPicker(color: "#2481cc").frame(width: 350, height: 122).onChange { emit("color") } } } }"##;
    let mut screen = Screen::open(source, surface(350., 122.));
    screen.sweep(&[(100., 30.)]);
    screen.set("shown", Input::Bool(false));
    screen.frame();
    screen.drag_to(200., 50.);
    screen.up(200., 50.);
    assert_eq!(screen.take(), ["color"]);
}

#[test]
fn a_picker_can_be_the_whole_screen() {
    let source = r##"ColorPicker(color: "#ff0000").fillWidth().fillHeight().onChange { emit("color", newValue) }"##;
    let mut screen = Screen::open(source, surface(350., 122.));
    screen.gesture(&[(175., 41.), (70., 0.)]);
    assert_eq!(screen.colors(), ["#80ffff", "#ccff00", "#ccff00"]);
}

#[test]
fn a_press_keeps_the_focused_field() {
    let source = r##"state name = ""
        VStack(spacing: 0) {
            TextField("Name", text: $name).id("name").frame(width: 350, height: 30)
            ColorPicker(color: "#2481cc").frame(width: 350, height: 122)
        }"##;
    let mut screen = Screen::open(source, surface(350., 152.));
    screen.input(&[Touch::Focus(screen.page.named_instance("name"))]);
    let name = screen.page.focused_identity();
    assert!(name.is_some());
    screen.click(60., 60.);
    assert_eq!(screen.page.focused_identity(), name);
}

#[test]
fn tiny_pickers_stay_safe() {
    for (width, height) in [(1., 1.), (60., 122.), (84., 41.), (350., 20.)] {
        let mut screen = picker(BLUE, true, width, height);
        screen.gesture(&[(width / 2., height / 2.), (-10., 900.), (900., -10.)]);
        let seen = screen.colors();
        assert!(seen.iter().all(|color| color.len() == 7 && color.starts_with('#')), "{seen:?}");
        assert!(seen.len() >= 2, "{seen:?}");
    }
}

#[test]
fn a_framed_color_picker_keeps_its_disc_inside_the_hue_plane() {
    for (width, height) in [(350., 122.), (350., 60.), (30., 122.), (84., 41.)] {
        for color in ["#ff0000", "#2481cc", "#ffffff"] {
            let screen = picker(color, true, width, height);
            let [_, (disc, _)] = &screen.fills()[..] else { panic!("no picker disc") };
            let disc = disc.frame;
            assert!(disc.width > 0. && disc.height > 0. && disc.x >= 0. && disc.y >= 0.
                && disc.x + disc.width <= width && disc.y + disc.height <= height - 40.,
                "{width}x{height} {color}: {disc:?}");
            if width == 350. && height == 122. {
                assert_eq!((disc.width, disc.height), (39., 39.));
            }
        }
    }
}

#[test]
fn a_short_color_picker_does_not_paint_its_disc_over_the_brightness_row() {
    let mut screen = picker("#ff0000", true, 350., 60.);
    let picture = screen.picture();
    assert_eq!(picture.pixels[30 * picture.width + 19], [255, 255, 255, 255]);
}

#[test]
fn a_hidden_and_restored_picker_does_not_continue_the_old_drag() {
    for parent in [false, true] {
        let hidden = ".hidden(off)";
        let (own, outer) = if parent { ("", hidden) } else { (hidden, "") };
        let source = format!(r##"state off = false
            VStack {{ ColorPicker(color: "#2481cc").frame(width: 350, height: 122){own}.onChange {{ emit("color", newValue) }} }}{outer}"##);
        let mut screen = Screen::open(&source, surface(350., 122.));
        screen.sweep(&[(100., 30.)]);
        assert_eq!(screen.colors().len(), 1);
        screen.set("off", Input::Bool(true));
        screen.frame();
        screen.set("off", Input::Bool(false));
        screen.frame();
        screen.drag_to(200., 50.);
        screen.up(200., 50.);
        let events = screen.colors();
        assert!(events.is_empty(), "parent={parent}: {events:?}");
        screen.gesture(&[(100., 30.), (200., 50.)]);
        assert!(!screen.colors().is_empty());
    }
}

#[test]
fn an_explicitly_transparent_picker_keeps_its_drag() {
    let source = r##"state off = false
        ColorPicker(color: "#2481cc").frame(width: 350, height: 122).opacity(off ? 0 : 1).onChange { emit("color", newValue) }"##;
    let mut screen = Screen::open(source, surface(350., 122.));
    screen.sweep(&[(100., 30.)]);
    assert_eq!(screen.colors().len(), 1);
    for off in [true, false] {
        screen.set("off", Input::Bool(off));
        screen.frame();
    }
    screen.drag_to(200., 50.);
    screen.up(200., 50.);
    assert_eq!(screen.colors().len(), 2);
}

#[test]
fn a_padded_picker_picks_as_one_with_a_margin() {
    for right_to_left in [false, true] {
        let picked = |frame: &str| {
            let source = format!("ZStack(alignment: .topLeading) {{ ColorPicker(color: \"{BLUE}\"){frame}.onChange {{ emit(\"color\", newValue) }} }}.fillWidth().fillHeight()");
            let mut screen = Screen::open(&source, loom_runtime::page::Surface { right_to_left, ..surface(400., 140.) });
            screen.sweep(&[(200., 40.), (240., 30.)]);
            screen.up(240., 30.);
            screen.colors()
        };
        let padded = picked(".frame(width: 390, height: 132).padding(leading: 40, top: 10)");
        assert!(!padded.is_empty());
        assert_eq!(padded, picked(".frame(width: 350, height: 122).margin(leading: 40, top: 10)"), "{right_to_left}");
    }
}
