use super::pointer_tests::{Pointer, at};
use loom_runtime::{controls::batch::Input as Touch, session::Input};

const PICKER: &str = r#"
    state taps = 0
    state size = 0.5
    state text = ""
    state tabbable = false
    ZStack(alignment: .topLeading) {
        Rect().frame(width: 32, height: 32).margin(leading: 20, top: 20).onTap { taps += 1 }.id("close")
        Rect().frame(width: 32, height: 32).margin(leading: 100, top: 20).onTap { taps += 1 }.focusable(false).id("swatch")
        Button("Done") { taps += 10 }.margin(leading: 160, top: 20).focusable(false).id("done")
        Slider(size).frame(width: 100, height: 20).margin(leading: 220, top: 20).onChange { size = newValue }.focusable(false).id("slider")
        TextField("Hex", text: $text).frame(width: 100, height: 22).margin(leading: 20, top: 100).id("hex")
    }
"#;

impl Pointer {
    fn stops(&mut self) -> Vec<u32> {
        let mut stops: Vec<u32> = vec![];
        while let Some(next) = self.page.tab_stop(stops.last().copied(), true).unwrap() {
            if stops.first() == Some(&next) {
                break;
            }
            assert!(!stops.contains(&next), "Tab cycled without returning to the first control");
            stops.push(next);
        }
        stops
    }

    fn all(&self, names: &[&str]) -> Vec<u32> {
        names.iter().map(|name| self.named(name)).collect()
    }

    fn tab(&mut self) -> Option<u32> {
        self.send(&[Touch::Traverse { forward: true }]);
        self.focused()
    }

    fn focused(&self) -> Option<u32> {
        self.page.snapshot().unwrap().access.iter().find(|node| node.focused).map(|node| node.instance)
    }
}

#[test]
fn a_control_that_opts_out_is_no_tab_stop() {
    for (modifier, names) in [
        (".focusable(false)", &["close", "hex"][..]),
        ("", &["close", "swatch", "done", "slider", "hex"]),
        (".focusable()", &["close", "swatch", "done", "slider", "hex"]),
    ] {
        let mut view = Pointer::open(&PICKER.replace(".focusable(false)", modifier));
        assert_eq!(view.stops(), view.all(names), "{modifier}");
    }
}

#[test]
fn tab_skips_a_control_that_opts_out() {
    let mut view = Pointer::open(&format!("state taps = 0\n{}", include_str!("../../../../Tests/Fixtures/skip-tab-control.loom")));
    let [close, eyedropper] = ["close", "eyedropper"].map(|name| Some(view.named(name)));
    assert_eq!([view.tab(), view.tab(), view.tab()], [close, eyedropper, close]);
}

#[test]
fn a_control_that_opts_out_still_takes_clicks_and_leaves_the_focus() {
    let mut view = Pointer::open(PICKER);
    view.click(at(116., 36.));
    assert_eq!((view.state()[0].as_str(), view.focused()), ("1", None));
}

#[test]
fn tab_skips_disabled_controls_and_goes_on_from_one_that_became_disabled() {
    let mut view = Pointer::open(&format!("state taps = 0\nstate tabbable = false\n{}", include_str!("../../../../Tests/Fixtures/skip-disabled-tab.loom")));
    let save = view.named("save");
    view.send(&[Touch::Focus(Some(save))]);
    view.set(1, Input::Bool(true));
    assert_eq!(view.stops(), view.all(&["first", "last"]));
    assert_eq!(view.tab(), Some(view.named("last")));
}

#[test]
fn keys_run_a_row_and_each_control_inside_it_separately() {
    for key in ["return", "space"] {
        let mut view = Pointer::open(r#"
            state log = ""
            VStack {
                for i in range(2) key i {
                    HStack {
                        Button("Accept") { log = log + "accept \(i) " }.id("accept\(i)")
                        Text("Decline").onTap { log = log + "decline \(i) " }.id("decline\(i)")
                    }.onTap { log = log + "row \(i) " }.id("row\(i)")
                }
            }
        "#);
        let first = view.named("row0");
        let count = view.page.snapshot().unwrap().access.len();
        for name in ["row0", "accept0", "decline0", "row1", "accept1", "decline1"] {
            assert_eq!(view.tab(), Some(view.named(name)), "{key} {name}");
            view.send(&[Touch::Key(key)]);
        }
        assert_eq!(view.state()[0], "row 0 accept 0 decline 0 row 1 accept 1 decline 1 ", "{key}");
        assert_eq!(view.tab(), Some(first));
        assert_eq!(view.page.snapshot().unwrap().access.len(), count);
    }
}

#[test]
fn opting_out_covers_everything_inside() {
    let mut view = Pointer::open(r#"
        state taps = 0
        state text = ""
        VStack {
            Rect().frame(width: 32, height: 32).onTap { taps += 1 }.id("first")
            HStack {
                Rect().frame(width: 32, height: 32).onTap { taps += 1 }
                TextField("Hex", text: $text).frame(width: 100, height: 22)
            }.focusable(false)
        }
    "#);
    assert_eq!(view.stops(), view.all(&["first"]));
}

#[test]
fn opting_out_follows_state() {
    let mut view = Pointer::open(r#"
        state taps = 0
        state tabbable = false
        HStack {
            Rect().frame(width: 32, height: 32).onTap { taps += 1 }.id("first")
            Rect().frame(width: 32, height: 32).onTap { taps += 1 }.focusable(tabbable).id("second")
        }
    "#);
    assert_eq!(view.stops(), view.all(&["first"]));
    view.set(1, Input::Bool(true));
    assert_eq!(view.stops(), view.all(&["first", "second"]));
}

#[test]
fn a_view_that_appears_under_a_resting_pointer_is_hovered_once() {
    let mut view = Pointer::open(include_str!("../../../../Tests/Fixtures/pointer-duplicate-hover.loom"));
    let (rest, away) = (at(50., 50.), at(200., 150.));
    view.hover(rest);
    view.hover(rest);
    assert_eq!(view.state()[0], "0");
    view.set(1, Input::Bool(true));
    view.hover(rest);
    view.hover(rest);
    assert_eq!(view.state()[0], "1");
    view.hover(away);
    view.hover(rest);
    assert_eq!(view.state()[0], "2");
}
