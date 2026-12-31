use crate::{
    desktop_input::{Screen, near},
    picture::Picture,
    pointer::surface,
};
use loom_runtime::{
    layout::tree::Kind,
    page::{AccessAction, Surface},
    session::Input,
};
use std::ops::RangeInclusive;

const TIMES: &str = r#"["1h", "1d", "1w", "Never"]"#;
const LETTERS: &str = r#"["A", "B", "C"]"#;
const PADDING: &str = ".padding(h: 14, v: 12)";

#[derive(Clone, Copy)]
struct Setup<'a> {
    steps: &'a str,
    value: &'a str,
    modifier: &'a str,
    change: &'a str,
    meta: &'a str,
    surface: Surface,
}

impl Default for Setup<'_> {
    fn default() -> Self {
        Self {
            steps: TIMES,
            value: "0",
            modifier: PADDING,
            change: "step = newValue; ",
            meta: "",
            surface: surface(400., 70.),
        }
    }
}

impl Setup<'_> {
    fn open(self) -> Screen {
        let Self { steps, value, modifier, change, meta, surface } = self;
        let source = format!("{meta}\nstate step = {value}\nStepSlider(value: step, steps: {steps}){modifier}.fillWidth().onChange {{ {change}emit(\"pick\", newValue) }}");
        Screen::open(&source, surface)
    }

    fn mirrored(self) -> Self {
        Self { surface: Surface { right_to_left: true, ..self.surface }, ..self }
    }
}

fn open(steps: &str) -> Screen {
    Setup { steps, ..Setup::default() }.open()
}

impl Screen {
    pub fn picked(&mut self) -> Vec<String> {
        self.take().iter().map(|event| event.strip_prefix("pick ").unwrap().to_owned()).collect()
    }

    fn pick(&mut self, x: f64, y: f64) -> Option<String> {
        self.take();
        self.click(x, y);
        self.frame_at(self.now + 0.42);
        self.picked().pop()
    }

    fn picks(&mut self, places: &[f64]) -> Vec<Option<String>> {
        places.iter().map(|&x| self.pick(x, 47.)).collect()
    }

    fn slider(&self) -> u64 {
        let session = self.page.session();
        let step = session.instances().iter().find(|item| item.kind == Kind::StepSlider as u8);
        step.unwrap().identity.0
    }

    fn thumb(&self) -> (Option<f64>, Option<f64>) {
        self.page.step_thumb(self.slider(), self.now).map_or((None, None), |(place, wake)| (Some(place), wake))
    }

    fn hold(&mut self, places: &[f64]) {
        self.down(places[0], 47.);
        for &x in &places[1..] {
            self.drag_to(x, 10.);
            self.frame();
        }
    }

    fn let_go(&mut self, x: f64) {
        self.up(x, 10.);
        self.frame_at(self.now + 0.42);
    }

    fn spoken_step(&self) -> &str {
        self.spoken().value.as_deref().unwrap()
    }
}

fn some(steps: &[&str]) -> Vec<Option<String>> {
    steps.iter().map(|step| (!step.is_empty()).then(|| (*step).to_owned())).collect()
}

fn titles(count: usize, shown: &[(usize, &str)]) -> String {
    let title = |at| shown.iter().find(|item| item.0 == at).map_or("", |item| item.1);
    let steps: Vec<_> = (0..count).map(|at| format!("[\"title\": \"{}\"]", title(at))).collect();
    format!("[{}]", steps.join(", "))
}

fn all_differ(pictures: &[Picture]) {
    for (at, picture) in pictures.iter().enumerate() {
        assert!(pictures[..at].iter().all(|other| other != picture), "picture {at}");
    }
}

#[test]
fn a_press_picks_the_nearest_drawn_step() {
    let picked = open(TIMES).picks(&[388., 87., 86., 256., 199., 200., 325.]);
    assert_eq!(picked, some(&["3", "1", "0", "2", "1", "2", "3"]));
}

#[test]
fn a_right_to_left_slider_puts_its_first_step_on_the_right() {
    let mut screen = Setup { steps: r#"["1h", "1d", "1w", "Never"]"#, value: "1", ..Setup::default() }.mirrored().open();
    assert_eq!(screen.pick(370., 47.).as_deref(), Some("0"));
    screen.tab();
    screen.key("left");
    screen.frame_at(screen.now + 0.6);
    assert_eq!(screen.picked(), ["1"]);
}

#[test]
fn a_press_above_the_track_does_nothing() {
    let mut screen = open(TIMES);
    assert_eq!(screen.pick(262., 19.), None);
    assert_eq!(screen.pick(262., 32.).as_deref(), Some("2"));
}

#[test]
fn a_drag_reports_its_step_on_release() {
    let mut screen = open(TIMES);
    screen.hold(&[14., 77., 201., 500.]);
    assert!(screen.take().is_empty());
    screen.let_go(500.);
    assert_eq!(screen.picked(), ["3"]);
    screen.hold(&[386., 201., 77., 386.]);
    screen.let_go(386.);
    assert!(screen.take().is_empty());
}

#[test]
fn the_thumb_follows_the_pointer_and_snaps_on_release() {
    let steps = r#"[["label": "1h"], ["label": "1d"], ["label": "1w"], ["label": "Never"]]"#;
    let mut screen = open(steps);
    let first = screen.picture();
    let second = Setup { steps, value: "1", ..Setup::default() }.open().picture();
    screen.down(14., 30.);
    screen.drag_to(90., 30.);
    screen.frame();
    let held = screen.picture();
    all_differ(&[held, first, Setup { steps, value: "1", ..Setup::default() }.open().picture()]);
    screen.let_go(90.);
    screen.frame_at(screen.now + 2.);
    assert_eq!(screen.picture(), second);
}

#[test]
fn a_disabled_or_busy_slider_drops_its_drag() {
    for modifier in ["disabled", "busy"] {
        let modifier = format!("{PADDING}.{modifier}(locked)");
        let mut screen = Setup { modifier: &modifier, meta: "state locked = false", ..Setup::default() }.open();
        screen.hold(&[14., 201.]);
        screen.set("locked", Input::Bool(true));
        screen.frame();
        assert_eq!(screen.thumb().0, None, "{modifier}");
        screen.let_go(201.);
        assert!(screen.take().is_empty(), "{modifier}");
    }
}

#[test]
fn a_click_reports_its_step_once_the_thumb_has_settled() {
    let mut screen = open(TIMES);
    screen.click(386., 47.);
    assert!(screen.events.is_empty());
    screen.frame_at(0.1);
    let (place, wake) = screen.thumb();
    assert!(place.is_some_and(|place| place > 1. && place < 2.5), "{place:?}");
    assert!(wake.is_some_and(|wake| near(wake, 1. / 60., 1e-9)), "{wake:?}");
    screen.frame_at(0.36);
    assert_eq!(screen.thumb().0, Some(3.));
    assert!(screen.events.is_empty());
    screen.frame_at(0.42);
    assert_eq!(screen.picked(), ["3"]);
    assert_eq!(screen.thumb().1, None);
}

#[test]
fn reduced_motion_moves_the_thumb_at_once_and_reports_as_late() {
    let calm = Surface { reduces_motion: true, ..surface(400., 70.) };
    let mut screen = Setup { surface: calm, ..Setup::default() }.open();
    screen.click(386., 47.);
    screen.frame();
    assert_eq!(screen.thumb().0, Some(3.));
    screen.frame_at(0.41);
    assert!(screen.events.is_empty());
    screen.frame_at(0.42);
    assert_eq!(screen.picked(), ["3"]);
}

#[test]
fn only_an_effective_step_replaces_a_pending_click() {
    for keyboard in [false, true] {
        for up in [false, true] {
            let mut screen = open(TIMES);
            screen.click(386., 47.);
            screen.frame_at(0.1);
            if keyboard {
                screen.tab();
                screen.key(if up { "right" } else { "left" });
            } else {
                screen.perform(if up { AccessAction::Increment } else { AccessAction::Decrement });
            }
            let mut picked = screen.picked();
            assert_eq!(picked, if up { vec![] } else { vec!["2"] }, "{keyboard} {up}");
            screen.frame_at(1.);
            picked.extend(screen.picked());
            assert_eq!(picked, [if up { "3" } else { "2" }], "{keyboard} {up}");
        }
    }
}

#[test]
fn a_disabled_slider_drops_its_pending_click() {
    let modifier = format!("{PADDING}.disabled(locked)");
    let mut screen = Setup { modifier: &modifier, meta: "state locked = false", ..Setup::default() }.open();
    screen.click(386., 47.);
    screen.set("locked", Input::Bool(true));
    screen.frame_at(0.2);
    assert_eq!(screen.thumb().0, None);
    screen.set("locked", Input::Bool(false));
    screen.frame_at(0.3);
    screen.frame_at(0.5);
    assert!(screen.take().is_empty());
}

#[test]
fn a_busy_slider_reports_an_earlier_click_and_keeps_its_thumb() {
    for busy_at in [0.2, 0.42] {
        let modifier = format!("{PADDING}.busy(saving)");
        let setup = Setup { modifier: &modifier, change: "saving = true; ", meta: "state saving = false", ..Setup::default() };
        let mut screen = setup.open();
        screen.click(386., 47.);
        if busy_at < 0.42 {
            screen.set("saving", Input::Bool(true));
        }
        let mut picked = Vec::new();
        for time in [busy_at, 0.42, 1.] {
            screen.frame_at(time);
            let told = screen.told();
            assert_eq!(told.value, "Never, Loading", "{busy_at} {time}");
            assert_eq!(told.range.map(|range| range[0]), Some(3.));
            picked.extend(screen.picked());
            assert_eq!(picked, if time < 0.42 { vec![] } else { vec!["3"] });
        }
        screen.set("step", Input::Int(3));
        screen.set("saving", Input::Bool(false));
        screen.frame_at(1.1);
        assert_eq!(screen.spoken_step(), "Never");
        screen.frame_at(3.);
        assert!(screen.take().is_empty());
    }
}

#[test]
fn a_click_taken_back_before_its_report_reports_nothing() {
    let mut screen = open(TIMES);
    screen.click(386., 47.);
    assert_eq!(screen.pick(14., 47.), None);
}

#[test]
fn every_slider_reports_its_own_click_unless_it_is_gone() {
    let slider = |name: &str| format!("StepSlider(value: 0, steps: {LETTERS}){PADDING}.fillWidth().onChange {{ emit(\"{name}\", newValue) }}");
    let source = format!("state shown = true\nVStack(spacing: 0) {{ {}; if shown {{ {} }} }}", slider("first"), slider("second"));
    let mut screen = Screen::open(&source, surface(400., 140.));
    screen.click(386., 47.);
    screen.frame_at(0.1);
    screen.click(200., 117.);
    screen.frame_at(0.45);
    assert_eq!(screen.take(), ["first 2"]);
    screen.frame_at(0.6);
    assert_eq!(screen.take(), ["second 1"]);
    screen.click(386., 117.);
    screen.set("shown", Input::Bool(false));
    screen.frame_at(0.8);
    screen.frame_at(2.);
    assert!(screen.take().is_empty());
}

#[test]
fn a_refused_step_can_be_picked_again() {
    let mut screen = Setup { change: "", ..Setup::default() }.open();
    assert_eq!(screen.picks(&[386., 386., 14., 386.]), some(&["3", "3", "0", "3"]));
    let wake = screen.thumb().1;
    assert!(wake.is_some_and(|wake| near(wake, 1., 0.001)), "{wake:?}");
    assert_eq!(screen.spoken_step(), "Never");
    screen.frame_at(3.);
    assert_eq!(screen.thumb().1, None);
    assert_eq!(screen.spoken_step(), "1h");
    assert_eq!(screen.pick(386., 47.).as_deref(), Some("3"));
}

#[test]
fn a_value_set_during_a_drag_counts_as_the_old_step() {
    let mut screen = open(TIMES);
    screen.hold(&[14., 201.]);
    screen.set("step", Input::Int(1));
    screen.frame();
    screen.drag_to(14., 10.);
    screen.let_go(14.);
    assert_eq!(screen.picked(), ["0"]);
}

#[test]
fn a_value_set_during_a_drag_matches_the_swift_trace() {
    use loom_runtime::model::Value;

    let mut screen = open(TIMES);
    let checkpoint = |screen: &mut Screen| (screen.value("step"), screen.take());
    let mut trace = Vec::new();
    trace.push(checkpoint(&mut screen));
    screen.down(14., 47.);
    trace.push(checkpoint(&mut screen));
    screen.drag_to(201., 10.);
    screen.frame();
    trace.push(checkpoint(&mut screen));
    screen.set("step", Input::Int(1));
    trace.push(checkpoint(&mut screen));
    screen.drag_to(14., 10.);
    screen.frame();
    trace.push(checkpoint(&mut screen));
    screen.up(14., 10.);
    screen.frame_at(screen.now + 0.42);
    trace.push(checkpoint(&mut screen));
    assert_eq!(
        trace,
        vec![
            (Value::Int(0), vec![]),
            (Value::Int(0), vec![]),
            (Value::Int(0), vec![]),
            (Value::Int(1), vec![]),
            (Value::Int(1), vec![]),
            (Value::Int(0), vec!["pick 0".to_owned()]),
        ]
    );
}

#[test]
fn screen_readers_hear_the_step_under_the_thumb() {
    let mut screen = Setup { change: "", ..Setup::default() }.open();
    assert_eq!(screen.pick(386., 47.).as_deref(), Some("3"));
    screen.frame_at(0.5);
    assert_eq!(screen.spoken_step(), "Never");
    assert!(screen.perform(AccessAction::Decrement));
    assert_eq!(screen.picked(), ["2"]);
    screen.frame_at(2.);
    assert_eq!(screen.spoken_step(), "1h");
}

#[test]
fn steps_taken_before_a_frame_add_up() {
    use AccessAction::{Decrement, Increment};
    let mut screen = open(LETTERS);
    for action in [Increment, Increment, Increment, Decrement] {
        screen.perform(action);
    }
    assert_eq!(screen.picked(), ["1", "2", "1"]);
    screen.frame();
    assert_eq!(screen.spoken_step(), "B");
}

#[test]
fn a_value_outside_the_steps_is_not_a_change() {
    use AccessAction::{Decrement, Increment};
    for (steps, value, action) in [(LETTERS, "100000.0 * 1000000.0", Increment), (LETTERS, "-5", Decrement), ("[]", "5", Increment)] {
        let mut screen = Setup { steps, value, ..Setup::default() }.open();
        screen.perform(action);
        assert!(screen.take().is_empty(), "{steps} {value}");
    }
}

#[test]
fn every_part_is_drawn() {
    let markers = r#"["A", "B", "C"], markers: [11, 15]"#;
    let (three, four) = (titles(3, &[]), titles(4, &[]));
    let base = Setup::default();
    let pictures = [
        Setup { steps: &three, ..base },
        Setup { steps: &three, value: "1", ..base },
        Setup { steps: &four, ..base },
        Setup { steps: LETTERS, ..base },
        Setup { steps: markers, ..base },
        Setup { steps: markers, meta: r#"meta tokens = ["text": "accent"]"#, ..base },
        Setup { steps: markers, meta: r#"meta tokens = ["card": "accent"]"#, ..base },
    ];
    all_differ(&pictures.map(|setup| setup.open().picture()));
}

#[test]
fn crowded_steps_keep_their_titles() {
    let shown: [&[(usize, &str)]; 4] = [&[], &[(0, "First")], &[(100, "Last")], &[(0, "First"), (50, "Middle"), (100, "Last")]];
    all_differ(&shown.map(|shown| open(&titles(101, shown)).picture()));
}

#[test]
fn eighty_steps_share_the_track() {
    let setup = Setup { steps: "range(80)", value: "79", surface: surface(200., 70.), ..Setup::default() };
    let place = |step: usize| 30. + 140. * step as f64 / 79.;
    let steps = [0, 1, 40, 78];
    let named: Vec<_> = steps.iter().map(|step| Some(step.to_string())).collect();
    assert_eq!(setup.open().picks(&steps.map(place)), named);
    assert_eq!(setup.mirrored().open().picks(&steps.map(|step| 200. - place(step))), named);
    all_differ(&["0", "1", "40", "79"].map(|value| Setup { value, ..setup }.open().picture()));
}

#[test]
fn right_to_left_steps_start_on_the_right() {
    let modifier = ".padding(leading: 60, top: 12, bottom: 12, trailing: 20)";
    let mut screen = Setup { steps: r#"["1h", "1d", "1w"]"#, modifier, ..Setup::default() }.mirrored().open();
    let picked = screen.picks(&[20., 251., 253., 324., 109., 107.]);
    assert_eq!(picked, some(&["2", "1", "0", "", "1", "2"]));
}

struct Letters {
    columns: RangeInclusive<usize>,
    pixels: Vec<Vec<[u8; 4]>>,
}

fn letters(picture: &Picture, part: RangeInclusive<f64>) -> Letters {
    let column = |x: usize| (0..30).map(|y| picture.pixels[y * picture.width + x]).collect::<Vec<_>>();
    let page = picture.pixels[0];
    let edge = |part: f64| (part * picture.width as f64) as usize;
    let shown: Vec<_> = (edge(*part.start())..edge(*part.end()))
        .filter(|&x| column(x).iter().any(|&pixel| pixel != page))
        .collect();
    let columns = shown[0]..=shown[shown.len() - 1];
    Letters { pixels: columns.clone().map(column).collect(), columns }
}

#[test]
fn right_to_left_steps_keep_their_titles_and_pictures_readable() {
    for steps in [r#"["", "Rag", ""]"#, r#"["Rag"]"#, r#"["", ["title": "", "image": "flag"], ""]"#] {
        let setup = Setup { steps, ..Setup::default() };
        let read = |setup: Setup<'_>| letters(&setup.open().picture(), 0. ..=1.).pixels;
        let (left, right) = (read(setup), read(setup.mirrored()));
        assert!(left.iter().rev().ne(left.iter()), "{steps}");
        assert!(left == right, "{steps}");
    }
}

#[test]
fn right_to_left_titles_keep_their_distance_to_the_other_edge() {
    let setup = Setup { steps: r#"["Rag", "", "Forever"]"#, ..Setup::default() };
    let (left, right) = (setup.open().picture(), setup.mirrored().open().picture());
    let last = left.width - 1;
    let halves = [0. ..=0.5, 0.5..=1.];
    let [first, long] = halves.clone().map(|half| letters(&left, half));
    let [long_mirrored, first_mirrored] = halves.map(|half| letters(&right, half));
    for (title, mirrored) in [(&first, first_mirrored), (&long, long_mirrored)] {
        assert!(mirrored.columns.start().abs_diff(last - title.columns.end()) <= 2);
        assert!(mirrored.columns.end().abs_diff(last - title.columns.start()) <= 2);
        assert!(mirrored.pixels == title.pixels);
    }
    assert!(long.columns.count() > first.columns.count() + 10);
}

#[test]
fn a_left_to_right_part_of_a_right_to_left_page_keeps_its_steps() {
    let picture = |modifier: &str, right_to_left| {
        let steps = r#"["Rag", "", "Forever"]"#;
        let source = format!("VStack {{ StepSlider(value: 1, steps: {steps}){PADDING}.fillWidth() }}.fillWidth(){modifier}");
        Screen::open(&source, Surface { right_to_left, ..surface(400., 70.) }).picture()
    };
    let left = picture("", false);
    assert_eq!(picture(".layoutDirection(.leftToRight)", true), left);
    assert_ne!(picture("", true), left);
}

#[test]
fn screen_readers_hear_the_step() {
    let mut screen = open(r#"[["title": "1h", "label": "1 hour"], ["title": "1d"], ["label": "1 week"]]"#);
    assert_eq!(screen.spoken().label, "1 hour \u{2013} 1 week");
    assert_eq!(screen.spoken_step(), "1 hour");
    for spoken in ["1d", "1 week", "1 week"] {
        screen.perform(AccessAction::Increment);
        screen.frame();
        assert_eq!(screen.spoken_step(), spoken);
    }
}

#[test]
fn a_step_slider_keeps_its_own_label_and_value() {
    let modifier = ".accessibility(label: \"Size\", value: \"Small\")";
    let screen = Setup { steps: r#"["A", "B"]"#, modifier, ..Setup::default() }.open();
    assert_eq!((screen.spoken().label.as_str(), screen.spoken_step()), ("Size", "Small"));
}

#[test]
fn values_outside_the_steps_use_the_nearest_one() {
    let outside = [(-1., "A", "B"), (1e300, "C", "C"), (-1e300, "A", "B"), (f64::INFINITY, "A", "B"), (f64::NAN, "A", "B")];
    for (value, spoken, next) in outside {
        let open = || {
            let mut screen = open(LETTERS);
            screen.set("step", Input::Double(value));
            screen.frame();
            screen
        };
        assert_eq!(open().pick(200., 47.).as_deref(), Some("1"), "{value}");
        let mut screen = open();
        assert_eq!(screen.spoken_step(), spoken, "{value}");
        screen.perform(AccessAction::Increment);
        screen.frame();
        assert_eq!(screen.spoken_step(), next, "{value}");
    }
}

#[test]
fn a_step_removed_before_its_delayed_report_is_not_selected() {
    for rtl in [false, true] {
        let setup = Setup { steps: "options", meta: r#"state options = ["1h", "1d", "1w", "Never"]"#, ..Setup::default() };
        let mut screen = if rtl { setup.mirrored().open() } else { setup.open() };
        let last = if rtl { 14. } else { 386. };
        screen.click(last, 47.);
        screen.frame_at(0.1);
        assert!(screen.take().is_empty());
        screen.set("options", Input::List(&[Input::Text("1h"), Input::Text("1d")]));
        screen.frame_at(0.2);
        screen.frame_at(0.5);
        assert!(screen.picked().is_empty(), "removed option: rtl={rtl}");
        assert_eq!(screen.spoken_step(), "1h", "{rtl}");
        screen.frame_at(2.);
        assert!(screen.take().is_empty());
        assert_eq!(screen.pick(last, 47.).as_deref(), Some("1"), "{rtl}");
    }
}

#[test]
fn a_step_removed_and_then_restored_is_not_selected_by_an_old_click() {
    for rtl in [false, true] {
        let setup = Setup { steps: "options", meta: r#"state options = ["1h", "1d", "1w", "Never"]"#, ..Setup::default() };
        let mut screen = if rtl { setup.mirrored().open() } else { setup.open() };
        let last = if rtl { 14. } else { 386. };
        screen.click(last, 47.);
        screen.frame_at(0.1);
        assert!(screen.take().is_empty());
        screen.set("options", Input::List(&[Input::Text("1h"), Input::Text("1d")]));
        screen.frame_at(0.2);
        screen.set("options", Input::List(&[
            Input::Text("1h"), Input::Text("1d"), Input::Text("1w"), Input::Text("Forever"),
        ]));
        screen.frame_at(0.3);
        screen.frame_at(0.5);
        assert_eq!(screen.picked(), Vec::<String>::new(), "removed old option: rtl={rtl}");
        assert_eq!(screen.spoken_step(), "1h", "{rtl}");
        assert_eq!(screen.pick(last, 47.).as_deref(), Some("3"), "{rtl}");
    }
}
