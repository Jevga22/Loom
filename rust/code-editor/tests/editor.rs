mod common;

use common::Dice;
use loom_code_editor::{CodeBuffer, CodeEditor, EditorAnswer, Syntax};
use loom_compiler::{Record, Value};
use std::collections::HashMap;

#[derive(Default)]
struct Page {
    editor: CodeEditor,
    states: HashMap<&'static str, Value>,
    told: Vec<(&'static str, Vec<Value>)>,
    host: Vec<u16>,
    parts: usize,
}

fn record(fields: &[(&str, Value)]) -> Value {
    Value::Record(Record::from_pairs(
        fields.iter().map(|(name, value)| ((*name).into(), value.clone())).collect::<Vec<_>>(),
    ))
}

fn field<'a>(value: &'a Value, name: &str) -> &'a Value {
    value.as_record().and_then(|record| record.get(name)).unwrap_or(&Value::Null)
}

fn word(value: &str) -> Value {
    Value::string(value)
}

fn item(label: &str) -> Value {
    record(&[
        ("label", word(label)),
        ("detail", word("")),
        ("kind", word("view")),
        ("summary", word("")),
        ("doc", Value::Null),
    ])
}

fn change(at: i64, removed: i64, inserted: &str) -> Vec<Value> {
    vec![Value::Int(at), Value::Int(removed), word(inserted), Value::Bool(true)]
}

impl Page {
    fn new(text: &str, at: usize, language: &str) -> Self {
        let mut page = Self::default();
        page.send("resized", &[Value::Double(900.), Value::Double(300.), Value::Double(7.5)]);
        page.edit("focus", &[("focused", Value::Bool(true))]);
        page.open(text, at, language);
        page
    }

    fn open(&mut self, text: &str, at: usize, language: &str) {
        self.send("opened", &[word(text), Value::Bool(true), word(language)]);
        self.select(at, at);
    }

    fn send(&mut self, name: &str, values: &[Value]) {
        let mut answer = EditorAnswer::default();
        assert!(self.editor.receive(name, values, &mut answer), "{name}");
        self.states.extend(answer.states);
        self.told = answer.events;
        if name == "opened" && values[1] == Value::Bool(true) {
            self.host = self.text().encode_utf16().collect();
        }
        self.parts = 0;
        let mut told = self.told.iter().find(|(name, _)| *name == "changed").map(|(_, values)| values.clone());
        while let Some(values) = told.take() {
            let [start, removed] = [0, 1].map(|index| values[index].as_int().unwrap() as usize);
            self.host.splice(start..start + removed, values[2].as_str().unwrap().encode_utf16());
            self.parts += 1;
            if values[3] == Value::Bool(false) {
                let mut answer = EditorAnswer::default();
                assert!(self.editor.receive("rest", &[], &mut answer) && answer.states.is_empty());
                assert_eq!(answer.events.len(), 1);
                told = answer.events.pop().map(|(_, values)| values);
            }
        }
        assert!(self.told.iter().filter(|(name, _)| *name == "changed").count() <= 1);
        if self.host.len() <= 1 << 20 && self.states.contains_key("text") {
            assert_eq!(String::from_utf16(&self.host).unwrap(), self.text());
        }
    }

    fn edit(&mut self, kind: &str, fields: &[(&str, Value)]) {
        self.send("edit", &[record(&[&[("kind", word(kind))], fields].concat())]);
    }

    fn select(&mut self, start: usize, end: usize) {
        self.edit("select", &[("start", Value::Int(start as i64)), ("end", Value::Int(end as i64))]);
    }

    fn insert(&mut self, text: &str) {
        self.edit("insert", &[("text", word(text))]);
    }

    fn pointer(&mut self, kind: &str, column: f64, clicks: i64) {
        let place =
            [("x", Value::Double(6. + column * 7.5)), ("y", Value::Double(12.)), ("clicks", Value::Int(clicks))];
        self.edit(kind, &place);
    }

    fn press(&mut self, name: &str, held: &[&str]) {
        self.send("key", &[word(name), Value::list(held.iter().map(|name| word(name)).collect())]);
    }

    fn shortcut(&mut self, code: i64, held: &[&str], has_owner: bool) {
        let held = held.iter().map(|name| word(name)).collect();
        self.send("pressed", &[Value::Int(code), Value::list(held), Value::Bool(has_owner)]);
    }

    fn complete(&mut self, start: i64, length: i64, labels: &[&str]) {
        let items = Value::list(labels.iter().map(|label| item(label)).collect());
        self.send(
            "completed",
            &[Value::Int(start + length), Value::Bool(false), Value::Int(start), Value::Int(length), items],
        );
    }

    fn answer(&mut self) {
        while let Some((name, values)) =
            self.told.iter().find(|(name, _)| matches!(*name, "complete" | "sign")).cloned()
        {
            match name {
                "complete" => self.complete(values[0].as_int().unwrap(), 0, &[]),
                _ => self.send("signed", &[values[0].clone(), Value::Null, Value::Double(0.)]),
            }
        }
    }

    fn told(&self, name: &str) -> Option<&[Value]> {
        self.told.iter().find(|(told, _)| *told == name).map(|(_, values)| &values[..])
    }

    fn names(&self) -> Vec<&'static str> {
        self.told.iter().map(|(name, _)| *name).collect()
    }

    fn list(&self, name: &str) -> &[Value] {
        self.states[name].as_list().unwrap()
    }

    fn texts(&self, name: &str, part: &str) -> Vec<&str> {
        self.list(name).iter().filter_map(|value| field(value, part).as_str()).collect()
    }

    fn selection(&self) -> [i64; 2] {
        [0, 1].map(|end| self.list("selection")[end].as_int().unwrap())
    }

    fn text(&self) -> &str {
        self.states["text"].as_str().unwrap()
    }
}

#[test]
fn typing_changes_the_text_and_tells_it() {
    let mut page = Page::new("Text(\"a\")", 9, "plain");
    for (at, letter, text) in [(9, "\n", "Text(\"a\")\n"), (10, ".", "Text(\"a\")\n."), (11, "b", "Text(\"a\")\n.b")] {
        page.insert(letter);
        assert_eq!(page.told("changed"), Some(&change(at, 0, letter)[..]));
        assert_eq!(page.text(), text);
    }
    page.answer();
    assert_eq!(page.selection(), [12, 12]);
    assert_eq!(page.texts("numbers", "text"), ["1", "2"]);
}

#[test]
fn a_read_only_editor_selects_but_keeps_its_text() {
    let mut page = Page::new("one two", 0, "loom");
    page.send("allowed", &[Value::Bool(false)]);
    assert_eq!(page.states["editable"], Value::Bool(false));
    for send in [
        |page: &mut Page| page.insert("x"),
        |page: &mut Page| page.press("delete", &[]),
        |page: &mut Page| page.edit("command", &[("name", word("cut"))]),
        |page: &mut Page| page.send("imported", &[word("ui")]),
        |page: &mut Page| page.send("inserted", &[word("y"), Value::Bool(true)]),
        |page: &mut Page| page.edit("command", &[("name", word("selectAll"))]),
    ] {
        send(&mut page);
        assert_eq!(page.told("changed"), None);
    }
    assert_eq!(page.text(), "one two");
    assert_eq!(page.selection(), [0, 7]);
}

#[test]
fn command_backspace_only_removes_text_before_the_caret() {
    let mut page = Page::new("    Text()", 0, "loom");
    page.press("delete", &["cmd"]);
    assert_eq!(page.text(), "    Text()");
    assert_eq!(page.told("changed"), None);
    page.select(1, 1);
    page.press("delete", &["cmd"]);
    assert_eq!(page.text(), "   Text()");
    page.answer();
    assert_eq!(page.selection(), [0, 0]);
    page.press("home", &[]);
    assert_eq!(page.selection(), [3, 3]);
}

#[test]
fn up_and_down_keep_their_column() {
    let mut page = Page::new("abcdef\nab\nabcdef", 5, "loom");
    for (name, held, selection) in
        [("down", &[][..], [9, 9]), ("down", &[], [15, 15]), ("up", &["shift"], [9, 15]), ("home", &["ctrl"], [0, 0])]
    {
        page.press(name, held);
        assert_eq!(page.selection(), selection, "{name}");
    }
}

#[test]
fn a_click_places_the_caret_and_a_drag_extends_by_words() {
    let mut page = Page::new("one two three", 0, "loom");
    for (kind, column, clicks, selection) in
        [("click", 5., 1, [5, 5]), ("click", 5., 2, [4, 7]), ("drag", 9., 2, [4, 13])]
    {
        page.pointer(kind, column, clicks);
        assert_eq!(page.selection(), selection, "{kind} {clicks}");
    }
}

#[test]
fn shift_arrow_moves_the_dragged_end_of_a_word_selection() {
    let mut page = Page::new("one two three", 0, "loom");
    page.pointer("click", 5., 2);
    page.pointer("drag", 1., 2);
    assert_eq!(page.selection(), [0, 7]);
    page.press("right", &["shift"]);
    assert_eq!(page.selection(), [1, 7]);
    page.pointer("click", 5., 2);
    page.pointer("drag", 9., 2);
    page.press("left", &["shift"]);
    assert_eq!(page.selection(), [4, 12]);
}

#[test]
fn a_completion_is_asked_shown_moved_and_chosen_once() {
    let mut page = Page::new("VSta", 4, "loom");
    page.insert("c");
    assert_eq!(page.told, [("changed", change(4, 0, "c")), ("complete", vec![Value::Int(5), Value::Bool(false)])]);
    page.complete(0, 5, &["VStack", "VStacks"]);
    assert_eq!(page.texts("completions", "label"), ["VStack", "VStacks"]);
    page.press("down", &[]);
    page.press("down", &[]);
    assert_eq!(page.states["selected"], Value::Int(1));
    page.press("return", &[]);
    assert_eq!(page.told, [("choose", vec![Value::Int(1), Value::Int(0), Value::Int(5)])]);
    page.send("chosen", &[Value::Int(0), Value::Int(5), word("VStacks {\n    |\n}"), Value::Bool(false)]);
    assert_eq!(page.text(), "VStacks {\n    |\n}");
    assert!(page.list("completions").is_empty());
    assert_eq!(page.names(), ["changed", "sign"]);
}

#[test]
fn a_late_or_finished_completion_is_not_shown() {
    let mut page = Page::new("VSta", 4, "loom");
    page.insert("c");
    page.select(2, 2);
    page.complete(0, 5, &["VStack"]);
    assert!(page.list("completions").is_empty());
    page.select(5, 5);
    page.complete(0, 5, &["VStac"]);
    assert!(page.list("completions").is_empty());
    page.complete(0, 5, &["VStack"]);
    assert_eq!(page.texts("completions", "label"), ["VStack"]);
    page.press("escape", &[]);
    assert!(page.list("completions").is_empty());
    assert_eq!(page.text(), "VStac");
}

#[test]
fn a_short_editor_scrolls_to_the_selected_completion() {
    let mut page = Page::new("V", 1, "loom");
    page.send("resized", &[Value::Double(600.), Value::Double(128.), Value::Double(7.5)]);
    page.complete(0, 1, &["Va", "Vb", "Vc", "Vd", "Ve"]);
    assert_eq!(field(&page.states["completionFrame"], "h"), &Value::Double(128.));
    page.press("down", &[]);
    page.press("down", &[]);
    assert_eq!(page.told("scroll"), None);
    page.press("down", &[]);
    assert_eq!(page.states["selected"], Value::Int(3));
    assert_eq!(page.told("scroll"), Some(&[word("completions"), Value::Double(40.)][..]));
}

#[test]
fn a_new_list_of_completions_starts_at_its_top() {
    let mut page = Page::new("V", 1, "loom");
    let labels: Vec<_> = (0..20).map(|index| format!("V{index}")).collect();
    let labels: Vec<_> = labels.iter().map(String::as_str).collect();
    page.complete(0, 1, &labels);
    for _ in 0..9 {
        page.press("down", &[]);
    }
    assert_eq!(page.told, [("scroll", vec![word("completions"), Value::Double(120.)])]);
    page.complete(0, 1, &labels);
    assert_eq!(page.told, []);
    page.press("escape", &[]);
    page.complete(0, 1, &labels);
    assert_eq!(page.told, [("scroll", vec![word("completions"), Value::Double(0.)])]);
}

#[test]
fn undo_falls_back_to_the_owner_once_the_text_has_nothing_to_undo() {
    let mut page = Page::new("a", 1, "plain");
    page.insert("b");
    page.shortcut(6, &["cmd"], true);
    assert_eq!((page.text(), page.names()), ("a", vec!["changed"]));
    page.shortcut(6, &["cmd"], true);
    assert_eq!(page.names(), ["undo"]);
    page.shortcut(6, &["cmd", "shift"], true);
    assert_eq!((page.text(), page.names()), ("ab", vec!["changed"]));
    page.shortcut(6, &["cmd", "shift"], true);
    assert_eq!(page.names(), ["redo"]);
    page.shortcut(6, &["cmd", "shift"], false);
    assert_eq!(page.names(), [""; 0]);
}

#[test]
fn a_shortcut_the_editor_does_not_know_passes_on() {
    let mut page = Page::new("a", 0, "loom");
    page.shortcut(1, &["cmd"], false);
    assert_eq!(page.names(), ["save"]);
    page.shortcut(44, &["ctrl"], false);
    assert_eq!(page.text(), "// a");
    for (code, held) in [(1, &["cmd", "shift"][..]), (1, &["cmd", "ctrl"]), (1, &[]), (0, &["cmd"])] {
        page.shortcut(code, held, false);
        assert_eq!(page.names(), ["pass"], "{code} {held:?}");
    }
}

#[test]
fn the_padding_above_the_first_line_does_not_activate_its_diagnostic() {
    let mut page = Page::new("one\ntwo", 7, "loom");
    let problem = record(&[("line", Value::Int(1)), ("column", Value::Int(1)), ("message", word("Unknown name"))]);
    page.send("diagnosed", &[Value::list(vec![problem])]);
    page.send("gutter", &[Value::Double(7.5)]);
    assert_eq!((page.selection(), page.names()), ([7, 7], vec![]));
    page.send("gutter", &[Value::Double(8.)]);
    assert_eq!((page.selection(), page.names()), ([0, 0], vec!["focus"]));
}

#[test]
fn a_diagnostic_shows_until_the_next_edit_and_its_line_can_be_clicked() {
    let mut page = Page::new("one\ntwo", 0, "loom");
    let problem = record(&[
        ("line", Value::Int(2)),
        ("column", Value::Int(1)),
        ("message", word("Unknown name")),
        ("isError", Value::Bool(true)),
    ]);
    page.send("diagnosed", &[Value::list(vec![problem])]);
    assert_eq!(page.texts("notes", "text"), ["⊗ Unknown name"]);
    assert_eq!(page.list("waves").len(), 1);
    page.send("gutter", &[Value::Double(12.)]);
    assert_eq!((page.selection(), page.names()), ([0, 0], vec![]));
    page.send("gutter", &[Value::Double(30.)]);
    assert_eq!((page.selection(), page.told.clone()), ([4, 4], vec![("focus", vec![word("code")])]));
    page.insert("x");
    page.answer();
    assert!(page.list("notes").is_empty() && page.list("waves").is_empty());
}

#[test]
fn only_rows_near_the_viewport_are_drawn_and_a_caret_move_scrolls_first() {
    let text = (1..=2000).map(|line| format!("line{line}")).collect::<Vec<_>>().join("\n");
    let mut page = Page::new(&text, 0, "loom");
    assert!(page.list("rows").len() < 60);
    page.press("end", &["ctrl"]);
    let end = 2000. * 19. + 16. - 300.;
    assert_eq!(page.told, [("scroll", vec![word("scroll"), Value::Double(end)])]);
    assert_eq!(page.texts("numbers", "text").last(), Some(&"2000"));
    assert!(page.list("rows").len() < 60);
    page.send("scrolled", &[Value::Double(end)]);
    assert_eq!(page.names(), [""; 0]);
    page.send("scrolled", &[Value::Double(19_000.)]);
    assert!(page.texts("numbers", "text").contains(&"1000"));
    page.send("revealed", &[Value::Int(1), Value::Int(1)]);
    assert_eq!(page.told, [("scroll", vec![word("scroll"), Value::Double(0.)])]);
}

#[test]
fn the_offset_a_shorter_page_passes_does_not_close_a_popup() {
    let text = "a\n".repeat(200);
    let mut page = Page::new(&text, 400, "plain");
    page.send("scrolled", &[Value::Double(201. * 19. + 16. - 300.)]);
    page.edit("select", &[("start", Value::Int(0)), ("end", Value::Int(400))]);
    page.insert("b");
    assert_eq!(page.told[0], ("scroll", vec![word("scroll"), Value::Double(0.)]));
    let page_shows = |page: &mut Page, offset| {
        page.complete(0, 1, &["bold"]);
        page.send("scrolled", &[Value::Double(offset)]);
        page.list("completions").len()
    };
    assert_eq!(page_shows(&mut page, 0.), 1);
    assert_eq!(page_shows(&mut page, 5.), 0);
}

#[test]
fn documentation_stays_over_its_name_and_hides_on_an_edit() {
    let mut page = Page::new("VStack {}", 9, "loom");
    let hover = |column: f64| [Value::Bool(true), Value::Double(6. + column * 7.5), Value::Double(12.)];
    page.send("hover", &hover(2.4));
    assert_eq!(page.told, [("hovered", vec![Value::Int(2)])]);
    let doc = record(&[
        ("name", word("VStack")),
        ("kind", word("view")),
        ("signature", word("VStack(spacing)")),
        ("summary", word("A column")),
    ]);
    page.send("documented", &[Value::Int(0), Value::Int(6), doc.clone()]);
    assert_eq!(page.list("help").len(), 4);
    page.send("hover", &hover(5.4));
    assert_eq!((page.list("help").len(), page.names()), (4, vec![]));
    page.send("hover", &hover(7.4));
    assert_eq!(page.list("help").len(), 0);
    assert_eq!(page.told, [("hovered", vec![Value::Null]), ("hovered", vec![Value::Int(7)])]);
    page.send("documented", &[Value::Int(0), Value::Int(6), doc]);
    page.insert(" ");
    assert!(page.list("help").is_empty());
}

#[test]
fn the_help_of_a_call_is_as_wide_as_its_text_and_as_high_as_its_blocks() {
    let mut page = Page::new("Text(", 5, "loom");
    let help = record(&[
        ("name", word("Text")),
        ("signature", word("Text(text)")),
        ("parameters", Value::list(Vec::new())),
        ("active", Value::Int(0)),
        ("summary", word("A line")),
    ]);
    page.send("signed", &[Value::Int(4), help.clone(), Value::Double(300.)]);
    assert!(!page.states.contains_key("help") || page.list("help").is_empty());
    page.send("signed", &[Value::Int(5), help, Value::Double(300.)]);
    assert_eq!(page.list("help").len(), 2);
    page.send("measured", &[Value::Double(50.)]);
    assert_eq!(["w", "h"].map(|side| field(&page.states["helpFrame"], side).clone()), [336., 50.].map(Value::Double));
    page.send("signed", &[Value::Int(5), Value::Null, Value::Double(0.)]);
    assert!(page.list("help").is_empty());
}

#[test]
fn a_hint_keeps_its_width_when_the_whole_text_is_replaced() {
    let mut page = Page::new("Text(", 5, "loom");
    let help =
        record(&[("name", word("Text")), ("signature", word("Text(text)")), ("parameters", Value::list(vec![]))]);
    page.send("signed", &[Value::Int(5), help, Value::Double(306.5)]);
    page.send("measured", &[Value::Double(59.)]);
    let width = |page: &Page| field(&page.states["helpFrame"], "w").as_double();
    assert_eq!(width(&page), Some(342.5));
    page.edit("set", &[("text", word("new"))]);
    assert_eq!((page.text(), width(&page)), ("new", Some(342.5)));
}

#[test]
fn find_counts_matches_that_select_a_whole_emoji() {
    for (text, query) in [("👍🏽 👋🏽", "🏽"), ("👩‍💻 👩‍🚀", "👩")] {
        let mut page = Page::new(text, 0, "loom");
        page.shortcut(3, &["cmd"], false);
        page.send("query", &[word(query)]);
        assert_eq!((page.selection(), page.states["found"].as_str()), ([0, 1], Some("1 of 2")));
        page.send("find", &[word("next")]);
        assert_eq!((page.selection(), page.states["found"].as_str()), ([2, 3], Some("2 of 2")));
        page.send("find", &[word("previous")]);
        assert_eq!(page.states["found"].as_str(), Some("1 of 2"));
    }
}

#[test]
fn find_moves_between_matches_and_closes_on_escape() {
    let mut page = Page::new("Row row\nrow", 0, "loom");
    page.shortcut(3, &["cmd"], false);
    assert_eq!(
        (&page.states["finding"], page.told.clone()),
        (&Value::Bool(true), vec![("focus", vec![word("find.query")])])
    );
    page.send("query", &[word("row")]);
    assert_eq!((page.selection(), page.states["found"].as_str()), ([0, 3], Some("1 of 3")));
    page.send("find", &[word("next")]);
    assert_eq!(page.selection(), [4, 7]);
    page.send("findKey", &[word("return"), Value::list(vec![word("shift")])]);
    page.send("find", &[word("previous")]);
    assert_eq!((page.selection(), page.states["found"].as_str()), ([8, 11], Some("3 of 3")));
    page.send("query", &[word("none")]);
    assert_eq!(page.states["found"].as_str(), Some("No matches"));
    page.send("findKey", &[word("escape"), Value::list(Vec::new())]);
    assert_eq!(
        (&page.states["finding"], page.told.clone()),
        (&Value::Bool(false), vec![("focus", vec![word("code")])])
    );
}

#[test]
fn a_text_that_comes_in_parts_opens_with_its_last_part() {
    let mut page = Page::new("old", 3, "plain");
    for part in ["let a", " = 1\r", "\nlet é"] {
        page.send("opened", &[word(part), Value::Bool(false), word("loom")]);
        assert_eq!((page.text(), page.names()), ("old", vec![]));
    }
    page.send("opened", &[word(" = 2"), Value::Bool(true), word("loom")]);
    assert_eq!(page.text(), "let a = 1\r\nlet é = 2");
    page.open("new", 3, "plain");
    assert_eq!(page.text(), "new");
}

#[test]
fn new_text_forgets_undo_and_diagnostics() {
    let mut page = Page::new("a", 1, "loom");
    page.insert("b");
    let problem = record(&[
        ("line", Value::Int(1)),
        ("column", Value::Int(1)),
        ("message", word("Bad")),
        ("isError", Value::Bool(true)),
    ]);
    page.send("diagnosed", &[Value::list(vec![problem])]);
    page.open("c", 0, "json");
    page.shortcut(6, &["cmd"], false);
    assert_eq!((page.text(), page.names()), ("c", vec![]));
    assert!(page.list("notes").is_empty());
}

#[test]
fn an_insertion_with_its_import_can_leave_fewer_rows() {
    let mut page = Page::new("one\ntwo\nthree", 0, "loom");
    page.select(0, 13);
    page.send("imported", &[word("ui")]);
    assert_eq!(page.names(), ["changed"]);
    page.send("inserted", &[word("Text(\"|\")"), Value::Bool(true)]);
    assert_eq!(page.names(), ["changed", "sign"]);
    page.answer();
    assert_eq!(page.text(), "import ui\nText(\"|\")");
    assert_eq!(page.texts("numbers", "text"), ["1", "2"]);
}

#[test]
fn a_page_that_grows_is_tall_enough_before_it_scrolls() {
    let mut page = Page::new(&["a"; 30].join("\n"), 59, "loom");
    page.send("imported", &[word("ui")]);
    assert_eq!(page.told("scroll"), Some(&[word("scroll"), Value::Double(305.)][..]));
    assert_eq!(page.states["contentHeight"], Value::Double(605.));
}

#[test]
fn a_long_insertion_comes_and_is_told_in_parts_and_is_one_step_of_undo() {
    let mut page = Page::new("abc", 1, "plain");
    let part = format!("{}\n", "👍".repeat(40)).repeat(1 << 13);
    page.send("inserted", &[word(&part), Value::Bool(false)]);
    assert_eq!((page.text(), page.names()), ("abc", vec![]));
    page.send("inserted", &[word(&part), Value::Bool(true)]);
    let whole = format!("a{part}{part}bc");
    assert!(page.parts == 2 && String::from_utf16(&page.host).unwrap() == whole);
    page.shortcut(6, &["cmd"], false);
    assert_eq!((page.text(), page.parts), ("abc", 1));
    page.shortcut(6, &["cmd", "shift"], false);
    assert!(page.parts == 2 && String::from_utf16(&page.host).unwrap() == whole);
}

#[test]
fn an_event_of_another_page_is_not_taken() {
    let mut answer = EditorAnswer::default();
    assert!(!CodeEditor::default().receive("dismiss", &[], &mut answer));
    assert!(answer.states.is_empty() && answer.events.is_empty());
}

#[test]
fn a_place_in_characters_is_the_same_place_in_units() {
    let words = [
        "a", "e\u{301}", "\u{301}", "👍", "🏽", "\u{200D}", "🇫", "🇷", "\u{FE0F}", " ", "\n", "\r", "\r\n", "क",
        "\u{94D}", "word",
    ];
    let mut dice = Dice(11);
    for _ in 0..200 {
        let text: String = (0..dice.range(0, 30)).map(|_| *dice.pick(&words)).collect();
        let buffer = CodeBuffer::new(&text, Syntax::Plain);
        let mut offset = 0;
        for (index, letter) in loom_strings::characters(&text).enumerate() {
            assert_eq!(buffer.offset_of_character(index), offset, "{text:?} {index}");
            offset += letter.encode_utf16().count();
        }
        let count = loom_strings::characters(&text).count();
        assert_eq!([count, count + 5].map(|end| buffer.offset_of_character(end)), [offset; 2], "{text:?}");
    }
}

fn sides(values: &[f64]) -> Value {
    Value::list(values.iter().map(|&side| Value::Double(side)).collect())
}

fn panel() -> Page {
    let mut page = Page::default();
    let place = [Value::Bool(false), sides(&[100., 300., 1., 16.]), Value::Null, sides(&[0., 0., 900., 600.])];
    page.send("panelPlaced", &place);
    page
}

fn placed(page: &Page) -> Option<Vec<f64>> {
    page.told("place").map(|sides| sides.iter().filter_map(Value::as_double).collect())
}

#[test]
fn a_narrow_screen_keeps_the_completion_list_on_screen_without_the_detail_column() {
    let mut page = Page::default();
    let screen = sides(&[0., 0., 640., 900.]);
    page.send("panelPlaced", &[Value::Bool(false), sides(&[100., 300., 1., 16.]), screen.clone(), screen]);
    let top = record(&[("label", word("top")), ("kind", word("field")), ("doc", record(&[("name", word("top"))]))]);
    page.send("panelList", &[Value::list(vec![top]), word("t")]);
    assert_eq!(placed(&page), Some(vec![76., 87., 450., 210.]));
    let frame = &page.states["completionFrame"];
    assert_eq!(field(frame, "w"), field(frame, "list"));
    assert_eq!(field(frame, "list"), &Value::Double(450.));
}

#[test]
fn a_list_in_its_own_window_grows_with_a_documentation_and_goes_back_to_a_plain_one() {
    let mut page = panel();
    let top = record(&[("label", word("top")), ("kind", word("field")), ("doc", record(&[("name", word("top")), ("kind", word("field"))]))]);
    page.send("panelList", &[Value::list(vec![item("total"), top]), word("t")]);
    assert_eq!(placed(&page), Some(vec![76., 87., 811., 210.]));
    assert_eq!((page.list("completions").len(), page.list("detail").len()), (2, 0));
    page.send("panelStepped", &[Value::Int(1)]);
    assert_eq!(page.told("selected"), Some(&[Value::Int(1)][..]));
    assert!(!page.list("detail").is_empty());
    page.send("panelList", &[Value::list(vec![item("total")]), word("t")]);
    assert_eq!(placed(&page), Some(vec![76., 249., 450., 48.]));
    assert_eq!((page.told("selected"), page.list("detail").len()), (Some(&[Value::Int(0)][..]), 0));
}

#[test]
fn a_list_in_its_own_window_keeps_the_selected_row_in_view_and_gives_the_picked_one_to_the_host() {
    let mut page = panel();
    page.send("panelList", &[Value::list((0..12).map(|row| item(&format!("row{row}"))).collect()), word("")]);
    page.send("panelStepped", &[Value::Int(6)]);
    assert_eq!(page.told("scroll"), None);
    page.send("panelStepped", &[Value::Int(1)]);
    assert_eq!(page.told("scroll"), Some(&[word("completions"), Value::Double(40.)][..]));
    page.send("listed", &[Value::Double(200.)]);
    page.send("panelStepped", &[Value::Int(-7)]);
    assert_eq!(page.told("scroll"), Some(&[word("completions"), Value::Double(0.)][..]));
    page.send("pick", &[Value::Int(3)]);
    assert_eq!(page.told, [("picked", vec![Value::Int(3)])]);
}

#[test]
fn a_documentation_in_its_own_window_waits_for_its_height_and_shows_the_extras_of_the_host() {
    let mut page = panel();
    let doc = record(&[("name", word("accent")), ("kind", word("token")), ("summary", word("A colour"))]);
    let extras = record(&[("title", word(".accent")), ("detail", word("Day #007AFF")), ("color", word("#007AFF")), ("snippet", word("let a = 1")), ("hint", word("Click"))]);
    page.send("panelDocument", &[doc.clone(), extras]);
    assert_eq!(placed(&page), None);
    let kinds: Vec<_> = page.list("help").iter().map(|block| field(block, "kind").as_str().unwrap().to_string()).collect();
    assert_eq!(kinds, ["text", "badges", "preview", "text", "text", "text", "text"]);
    assert_eq!(field(&page.list("help")[2], "color"), &word("#007AFF"));
    page.send("measured", &[Value::Double(120.)]);
    assert_eq!(placed(&page), Some(vec![100., 322., 400., 120.]));
    page.send("panelDocument", &[doc, Value::Null]);
    assert_eq!((page.list("help").len(), placed(&page).is_some()), (3, true));
}

#[test]
fn the_help_of_a_call_in_its_own_window_is_as_wide_as_its_text() {
    let mut page = panel();
    let help = record(&[("name", word("Text")), ("signature", word("Text(text)")), ("summary", word("A line"))]);
    page.send("panelSigned", &[help, Value::Double(300.)]);
    page.send("measured", &[Value::Double(50.)]);
    assert_eq!(placed(&page), Some(vec![100., 320., 336., 50.]));
}

fn entry(fields: &[(&str, Value)]) -> Value {
    let plain = [("name", word("feed.load")), ("kind", word("pure")), ("signature", word("feed.load()")), ("summary", word("Loads rows"))];
    record(&[&plain[..], fields].concat())
}

fn parameter(name: &str, summary: Value) -> Value {
    record(&[("name", word(name)), ("type", word("int")), ("summary", summary)])
}

fn lines(blocks: &[Value]) -> Vec<String> {
    let line = |block: &Value| Some(field(block, "spans").as_list()?.iter().filter_map(|span| field(span, "text").as_str()).collect());
    blocks.iter().filter_map(line).collect()
}

fn shown(name: &str, values: &[Value], state: &str) -> Vec<Value> {
    let mut page = panel();
    page.send(name, values);
    page.list(state).to_vec()
}

fn documented(fields: &[(&str, Value)]) -> Vec<Value> {
    shown("panelDocument", &[entry(fields), Value::Null], "help")
}

#[test]
fn a_documentation_shows_only_the_sections_it_has() {
    let title = ["feed.load", "feed.load()"];
    let sections = |fields: &[(&str, Value)]| lines(&documented(fields)).split_off(2);
    assert_eq!(lines(&documented(&[]))[..2], title);
    assert_eq!(sections(&[("detail", word("")), ("example", word(""))]), ["Loads rows"]);
    assert_eq!(sections(&[("detail", word("Long")), ("example", word("load()"))]), ["Long", "Example", "load()"]);
    let parameters = Value::list(vec![parameter("id", word("Row id")), parameter("limit", Value::Null)]);
    assert_eq!(sections(&[("parameters", parameters)]), ["Loads rows", "Parameters", "• id: int — Row id\n• limit: int"]);
    assert_eq!(sections(&[("returns", word("Row")), ("shape", word("{ id }"))]), ["Loads rows", "Returns", "Row\n{ id }"]);
    assert_eq!(sections(&[("shape", word("{ id }"))]), ["Loads rows", "Returns", "{ id }"]);
}

#[test]
fn trust_is_coloured_by_the_permission_and_then_by_the_access() {
    let badge = |access: &str, permission: &str| {
        let blocks = documented(&[("access", word(access)), ("permission", word(permission))]);
        let badge = field(&blocks[1], "badges").as_list().unwrap()[1].clone();
        ["text", "color"].map(|name| field(&badge, name).as_str().unwrap().to_string())
    };
    assert_eq!(badge("app", "contacts"), ["contacts · app", "#007AFF"]);
    assert_eq!(badge("app", ""), ["app", "#FF3B30"]);
    assert_eq!(badge("user", ""), ["user", "#FF9500"]);
    assert_eq!(badge("public", ""), ["public", "#34C759"]);
    let blocks = documented(&[("category", word("Feed"))]);
    assert_eq!(field(&blocks[1], "badges").as_list().unwrap().len(), 1);
    assert_eq!(field(&field(&blocks[1], "category").as_list().unwrap()[0], "text"), &word("Feed"));
}

#[test]
fn the_help_of_a_call_marks_the_parameter_at_the_caret() {
    let spans = |active: i64| {
        let parameters = Value::list(vec![parameter("id", Value::Null), parameter("limit", Value::Null)]);
        let help = [("name", word("load")), ("parameters", parameters), ("active", Value::Int(active)), ("returns", word("Row"))];
        let blocks = shown("panelSigned", &[record(&help), Value::Double(0.)], "help");
        assert_eq!(lines(&blocks), ["load(id: int, limit: int) -> Row"]);
        let spans = field(&blocks[0], "spans").as_list().unwrap().iter().filter(|span| field(span, "underline") == &Value::Bool(true));
        spans.map(|span| field(span, "text").as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(spans(1), ["limit: int"]);
    assert!(spans(4).is_empty());
}

#[test]
fn the_title_of_a_row_marks_what_was_typed() {
    let row = record(&[("label", word("load")), ("kind", word("pure")), ("doc", entry(&[("returns", word("Row"))]))]);
    let rows = shown("panelList", &[Value::list(vec![row]), word("LO")], "completions");
    let title: Vec<_> = field(&rows[0], "title").as_list().unwrap().iter().map(|span| ["text", "weight"].map(|name| field(span, name).as_str().unwrap())).collect();
    assert_eq!(title, [["lo", "semibold"], ["ad", "regular"], ["() -> Row", "regular"]]);
}
