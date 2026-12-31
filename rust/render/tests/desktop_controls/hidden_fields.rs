use crate::{desktop_input::Screen, pointer::surface};
use loom_runtime::{
    controls::{
        keyboard::{COMMAND, SHIFT},
        typing::{Found, InputTarget, Typed},
    },
    session::Input,
};

const SECURE: [(&str, &str); 2] = [(".secure(hidden)", ", text: $word"), (".secure(hidden)", "")];
const ROLE: [(&str, &str); 2] = [
    (r#".secretField(hidden ? "key" : "")"#, ""),
    (r#".secretField(hidden ? "key" : "").secure(hidden)"#, ""),
];
const WAYS: [bool; 2] = [true, false];

fn typed_in((modifiers, binding): (&str, &str), clicks: bool) -> Screen {
    let source = format!(
        r#"state hidden = false
        state word = ""
        VStack {{ TextField("Input"{binding}){modifiers}.id("field").fillWidth(); TextField("Other").id("other").fillWidth() }}"#
    );
    let mut screen = Screen::open(&source, surface(300., 100.));
    if clicks {
        let field = screen.place("field");
        screen.tap(30., field.y + field.height / 2.);
    } else {
        screen.typed(Typed::Find(InputTarget::Name("field"), Found::Caret));
    }
    screen.write("open");
    screen
}

impl Screen {
    fn conceal(&mut self, hidden: bool) {
        self.set("hidden", Input::Bool(hidden));
        self.frame();
    }

    fn told_length(&mut self) -> usize {
        self.spoken_rows()[0].value.chars().count()
    }

    fn chord(&mut self, letter: &'static str, flags: u32) -> Option<String> {
        let code = loom_runtime::controls::input_keys::code(letter).unwrap_or(0);
        let copied = self.outcome(Typed::Key { code, letter: Some(letter), flags }).copied;
        self.frame();
        copied
    }

    fn held(&self, name: &str) -> Option<usize> {
        self.page.secret_text(name).map(|text| text.chars().count())
    }
}

#[test]
fn a_text_stays_when_its_field_is_hidden_and_shown_again() {
    for kind in SECURE {
        for way in WAYS {
            let mut screen = typed_in(kind, way);
            assert_eq!(screen.told_length(), 4, "{kind:?} {way}");
            screen.conceal(true);
            assert_eq!(screen.told_length(), 0, "{kind:?} {way}");
            screen.write("xy");
            for hidden in [true, false, true, false] {
                screen.conceal(hidden);
                assert_eq!(screen.told_length(), if hidden { 0 } else { 6 }, "{kind:?} {way}");
            }
        }
    }
}

#[test]
fn undo_after_hiding_tells_nothing() {
    for kind in SECURE.into_iter().chain(ROLE) {
        for way in WAYS {
            let mut screen = typed_in(kind, way);
            screen.conceal(true);
            for flags in [COMMAND, COMMAND, COMMAND | SHIFT] {
                screen.chord("z", flags);
                assert_eq!(screen.told_length(), 0, "{kind:?} {way}");
            }
        }
    }
}

#[test]
fn a_hidden_field_keeps_its_text_without_the_focus() {
    for kind in SECURE {
        for way in WAYS {
            let mut screen = typed_in(kind, way);
            screen.conceal(true);
            screen.typed(Typed::Find(InputTarget::Name("other"), Found::Caret));
            screen.frame();
            assert_eq!(screen.told_length(), 0, "{kind:?} {way}");
            screen.conceal(false);
            assert_eq!(screen.told_length(), 4, "{kind:?} {way}");
        }
    }
}

#[test]
fn a_field_that_changes_its_kind_starts_empty() {
    for kind in ROLE {
        for way in WAYS {
            let mut screen = typed_in(kind, way);
            screen.conceal(true);
            assert_eq!(screen.told_length(), 0, "{kind:?} {way}");
            assert_eq!(screen.held("key"), Some(4), "{kind:?} {way}");
            screen.conceal(false);
            assert_eq!(screen.told_length(), 0, "{kind:?} {way}");
            assert_eq!(screen.held("key"), None, "{kind:?} {way}");
            screen.conceal(true);
            assert_eq!(screen.held("key"), Some(0), "{kind:?} {way}");
        }
    }
}

#[test]
fn a_field_that_changed_its_kind_gives_nothing_back() {
    for kind in ROLE {
        for way in WAYS {
            let mut screen = typed_in(kind, way);
            screen.conceal(true);
            let stored = screen.outcome(Typed::Text("xy")).stored;
            assert!(stored.is_none(), "{kind:?} {way}");
            screen.frame();
            assert_eq!(screen.held("key"), Some(6), "{kind:?} {way}");
            screen.conceal(false);
            for (letter, flags) in [("a", COMMAND), ("c", COMMAND), ("z", COMMAND), ("z", COMMAND), ("z", COMMAND | SHIFT)] {
                assert_eq!(screen.chord(letter, flags), None, "{kind:?} {way} {letter}");
                assert_eq!(screen.told_length(), 0, "{kind:?} {way} {letter}");
                assert_eq!(screen.page.field_edit().map(|edit| edit.text()), Some(""), "{kind:?} {way} {letter}");
            }
            screen.write("new");
            assert_eq!(screen.told_length(), 3, "{kind:?} {way}");
        }
    }
}

#[test]
fn a_field_that_changed_its_kind_without_the_focus_starts_empty() {
    for kind in ROLE {
        let mut screen = typed_in(kind, true);
        for hidden in [true, false] {
            screen.typed(Typed::Find(InputTarget::Name("other"), Found::Caret));
            screen.conceal(hidden);
            screen.typed(Typed::Find(InputTarget::Name("field"), Found::Caret));
            screen.frame();
            screen.chord("z", COMMAND);
            assert_eq!(screen.told_length(), 0, "{kind:?} {hidden}");
        }
    }
}

#[test]
fn a_new_field_does_not_take_the_text_of_one_that_changed_its_kind() {
    let source = r#"state hidden = false
        state again = false
        VStack { TextField("Input").secretField(hidden ? "key" : "").id("field"); if again { TextField("Again").id("field") } }"#;
    let mut screen = Screen::open(source, surface(300., 100.));
    screen.typed(Typed::Find(InputTarget::Name("field"), Found::Caret));
    screen.write("open");
    screen.conceal(true);
    screen.set("again", Input::Bool(true));
    screen.frame();
    assert_eq!(screen.spoken_rows()[1].value, "");
    assert_eq!(screen.held("key"), Some(4));
}
