use super::{PageHandle, SpokenSurface, accessibility_in, find, host::tests::hosted_document, motion_tests::test_document, pointer_tests::Pointer, recited_tree, spoken_tree, told as told_tree};
use crate::scroll::ControlRect;
use loom_runtime::{
    access::{AccessHost, Role},
    model::{Frame, Trust},
    session::Input,
};

struct Reading(bool);

impl AccessHost for Reading {
    fn reads_sensitive(&self) -> bool {
        self.0
    }
}

fn source(view: &str) -> Vec<u8> {
    test_document(&format!("state on = true\nstate pick = 1\nstate name = \"Ann\"\n{view}"))
}

fn read(view: &str, sensitive: bool) -> Vec<(Role, String, Option<u32>)> {
    let mut screen = Pointer::load(source(view), Trust::App, 320., 480.);
    let nodes = screen.page.spoken_nodes(&Reading(sensitive)).unwrap();
    nodes.into_iter().map(|node| (node.role, node.label, node.parent)).collect()
}

fn inside(view: &str) -> Vec<(Role, String, Option<u32>)> {
    read(&format!("VStack {{ {view} }}"), false)
}

fn told(role: Role, label: &str, parent: Option<u32>) -> (Role, String, Option<u32>) {
    (role, label.to_owned(), parent)
}

#[test]
fn a_view_is_read_as_one_item_or_through_its_children() {
    assert_eq!(inside(r#"Text("Hi")"#), [told(Role::StaticText, "Hi", None)]);
    assert_eq!(inside(r#"Button("Send") {}"#), [told(Role::Button, "Send", None)]);
    assert_eq!(inside(r#"HStack { Text("Hi") }"#), [told(Role::StaticText, "Hi", None)]);
    assert_eq!(inside(r#"HStack { Text("Hi") }.accessibility("Row", role: "group")"#), [told(Role::Group, "Row", None)]);
    assert_eq!(inside(r#"HStack { Text("Hi") }.accessibility("Row", role: "groupWithChildren")"#), [told(Role::Group, "Row", None), told(Role::StaticText, "Hi", Some(0))]);
    assert_eq!(inside(r#"HStack { Text("Hi") }.accessibility("Row", role: "buttonWithChildren")"#), [told(Role::Button, "Row", None), told(Role::StaticText, "Hi", Some(0))]);
}

#[test]
fn hidden_views_are_left_out_and_sensitive_ones_wait_for_a_screen_reader() {
    assert_eq!(inside(r#"Text("Hi").hidden(true)"#), []);
    assert_eq!(inside(r#"Text("Hi").accessibility("", role: "none")"#), []);
    assert_eq!(inside(r#"TextField("Name", text: $name).hidden(true)"#), []);
    assert_eq!(inside(r#"Segments(titles: ["One", "Two"], binding: $pick).hidden(true)"#), []);
    let view = r#"VStack { Text("4 5 6").accessibility("", role: "sensitive") }"#;
    assert_eq!(read(view, false), []);
    assert_eq!(read(view, true), [told(Role::StaticText, "4 5 6", None)]);
}

#[test]
fn fields_and_segments_are_listed_as_places() {
    assert_eq!(inside(r#"TextField("Name", text: $name)"#), [told(Role::TextField, "Name", None)]);
    assert_eq!(inside(r#"Segments(titles: ["One", "Two"], binding: $pick)"#), [told(Role::RadioGroup, "", None)]);
}

#[test]
fn only_a_scroll_view_that_can_move_is_a_scroll_area() {
    let list = |axis: &str, size: &str, rest: &str| {
        inside(&format!("ScrollView({axis}) {{ Rect().frame({size}) }}.frame(width: 100, height: 100){rest}"))
    };
    assert_eq!(list("", "width: 10, height: 101", ""), [told(Role::ScrollArea, "", None)]);
    assert_eq!(list("", "width: 10, height: 100", ""), []);
    assert_eq!(list(".horizontal", "width: 101, height: 10", ""), [told(Role::ScrollArea, "", None)]);
    assert_eq!(list(".horizontal", "width: 100, height: 10", ""), []);
    assert_eq!(list("", "width: 10, height: 101", r#".accessibility("Chats", role: "group")"#), [told(Role::Group, "Chats", None)]);
    assert_eq!(
        inside(r#"Pager(selection: $pick) { Text("One") Text("Two") Text("Three") }.frame(width: 100, height: 100)"#),
        [told(Role::StaticText, "Two", None)],
    );
}

#[test]
fn a_tab_group_skips_hidden_and_ignored_branches() {
    let rows = inside(r#"
        HStack {
            VStack { Text("a") }
            Text("hidden").hidden(true)
            VStack { Text("ignored") }.accessibility("", role: "none")
            VStack { VStack { Text("nested") } }
            Segments(titles: ["One", "Two"], binding: $pick)
        }.accessibility("Tabs", role: "tabGroup")
    "#);
    assert_eq!(rows, [
        told(Role::TabGroup, "Tabs", None),
        told(Role::StaticText, "a", Some(0)),
        told(Role::StaticText, "nested", Some(0)),
        told(Role::RadioGroup, "", Some(0)),
    ]);
}

#[test]
fn a_secret_is_told_only_as_the_place_its_reader_listed() {
    let id = hosted_document(&source(r#"VStack { Button { Text("Pin") Text("").secretText("word").id("secret") } Text("").secretText("word") }"#), 1);
    let instance = find::<PageHandle>(id).unwrap().lock().unwrap().as_ref().unwrap().page.named_instance("secret").unwrap();
    let bounds = ControlRect { width: 320., height: 480., ..Default::default() };
    let read = |sensitive, recited: &[u32]| {
        let answer = recited_tree(id, sensitive, SpokenSurface { bounds, slide: u32::MAX, shown: 0. }, f64::NAN, f64::NAN, u64::MAX, recited, &[]);
        let bytes = crate::find::<Vec<u8>>(answer.id).map(|data| String::from_utf8_lossy(&data).into_owned()).unwrap_or_default();
        crate::free(answer.id);
        bytes
    };
    let place = format!("\u{e000}{}.{instance}\u{e001}", u64::from(7_u32) << 32 | 9);
    let listed = read(true, &[7, 9, instance]);
    assert!(listed.contains("Pin") && listed.contains(&place) && listed.matches('\u{e000}').count() == 1);
    assert!(!read(false, &[7, 9, instance]).contains('\u{e000}'));
    assert!(!read(true, &[]).contains('\u{e000}'));
    assert!(read(true, &[7]).is_empty());
    assert!(crate::free(id));
}

#[test]
fn a_typed_secret_never_leaves_in_a_reading_and_only_the_recited_tree_marks_it() {
    let typed = "zq7-typed-zq7";
    let id = hosted_document(&source(r#"VStack { TextField("Password").secretField("pin") Button { Text("Pin") Text("").secretText("pin").id("shown") } Text("").secretText("pin") }"#), 1);
    let written = super::queries::query(id, &[Input::Text("secretField"), Input::Text("pin"), Input::Text(typed)]);
    assert_eq!(written, Some(vec![1]));
    let instance = find::<PageHandle>(id).unwrap().lock().unwrap().as_ref().unwrap().page.named_instance("shown").unwrap();
    let listed: Vec<u32> = [7, 9].into_iter().chain(0..instance + 8).collect();
    let bounds = ControlRect { width: 320., height: 480., ..Default::default() };
    let surface = || SpokenSurface { bounds, slide: u32::MAX, shown: 0. };
    let area = Frame { x: 0., y: 0., width: 320., height: 480. };
    for sensitive in [false, true] {
        let answers = [
            (true, recited_tree(id, sensitive, surface(), f64::NAN, f64::NAN, u64::MAX, &listed, &[])),
            (false, spoken_tree(id, sensitive, surface(), f64::NAN, f64::NAN, u64::MAX)),
            (false, told_tree(id, sensitive, area)),
            (false, accessibility_in(id, sensitive, area, &[])),
            (true, accessibility_in(id, sensitive, area, &listed)),
        ];
        for (is_recited, answer) in answers {
            assert_eq!(answer.state, crate::DONE, "{sensitive} {is_recited}");
            let bytes = crate::find::<Vec<u8>>(answer.id).unwrap();
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains(typed), "{sensitive} {is_recited}");
            assert_eq!(text.contains('\u{e000}'), is_recited && sensitive, "{sensitive} {is_recited}");
            assert!(crate::free(answer.id));
        }
    }
    assert!(crate::free(id));
}

#[test]
fn a_row_named_by_its_switch_does_not_repeat_the_title_beside_it() {
    let view = r#"HStack { Rect().frame(width: 40, height: 20).accessibility("Loop Stickers", role: "switch", value: on) Text("Loop Stickers") Text("Slow") }.frame(width: 300, height: 40).onTap { on = !on }"#;
    let mut screen = Pointer::load(source(&format!("VStack {{ {view} }}")), Trust::App, 320., 480.);
    let nodes = screen.page.spoken_nodes(&Reading(false)).unwrap();
    let read: Vec<_> = nodes.into_iter().map(|node| (node.label, node.value, node.on)).collect();
    assert_eq!(read, [("Loop Stickers".to_owned(), Some("Slow".to_owned()), Some(true))]);
}
