use super::{motion_tests::test_document, pointer_tests::{Pointer, at}};
use loom_compiler::{CompileError, Compiled, Options, compile, libraries::Libraries};
use loom_runtime::model::Trust;

fn compiled(source: &str, trust: loom_compiler::Trust) -> Result<Compiled, CompileError> {
    let libraries = Libraries::standard();
    compile(source, &Options { trust, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false })
}

fn sized(source: &str, width: f64, height: f64) -> Pointer {
    Pointer::load(test_document(source), Trust::App, width, height)
}

fn near(value: f64, expected: f64) {
    assert!((value - expected).abs() <= 0.5, "{value} is not {expected}");
}

impl Pointer {
    fn made(&self, prefix: &str) -> usize {
        let shown = self.page.snapshot().unwrap();
        (0..shown.session.instances().len()).filter(|&at| {
            shown.layout.id(shown.session, shown.layout.element(at).unwrap()).starts_with(prefix)
        }).count()
    }

    fn tap(&mut self, name: &str) {
        let frame = self.drawn(name);
        self.click(at(frame.x + frame.width / 2., frame.y + frame.height / 2.));
    }
}

fn grid(inside: bool) -> String {
    let choices = [(5, 800), (4, 500), (3, 0)].map(|(columns, least)| {
        let mut view = format!(
            r#"LazyGrid(columns: {columns}, spacing: 2, rowSpacing: 2) {{ for it in items key it.id {{ Rect().fill(.accent).frame(width: "100%").aspect(1).id("tile-{columns}-\(it.id)") }} }}.fillWidth()"#
        );
        if inside {
            view = format!("ScrollView {{ {view} }}.grow()");
        }
        if least > 0 {
            view += &format!(r#".frame(minWidth: {least}, maxWidth: "infinity")"#);
        }
        view
    }).join("; ");
    let fits = format!("ViewThatFits {{ {choices} }}");
    let content = if inside { fits } else { format!("ScrollView {{ {fits}.fillWidth() }}.grow()") };
    format!(r#"
        state items = map(range(300), i => ["id": i + 1])
        VStack(spacing: 0) {{
            {content}
            Rect().frame(height: 44).fillWidth().id("bar")
        }}
    "#)
}

#[test]
fn a_wide_page_takes_the_first_view_that_fits() {
    let source = r#"
        state picked = ""
        ViewThatFits {
            HStack(spacing: 0) {
                Button("Wide") { picked = "wide" }.frame(width: 300, height: 40).id("tile")
                Rect().frame(width: 300, height: 40).id("only-wide")
            }
            VStack(spacing: 0) {
                Button("Narrow") { picked = "narrow" }.frame(width: 200, height: 40).id("tile")
            }
        }
    "#;
    for (page, wide, width, picked) in [(700., true, 300., "wide"), (400., false, 200., "narrow")] {
        let mut view = sized(source, page, 300.);
        assert_eq!(view.page.named_instance("only-wide").is_some(), wide);
        let tile = view.drawn("tile");
        assert_eq!((tile.width, tile.height), (width, 40.));
        view.tap("tile");
        assert_eq!(view.state(), [picked]);
    }
}

#[test]
fn a_scroll_view_inside_a_choice_stays_lazy_and_leaves_room_below() {
    let mut view = sized(&grid(true), 400., 700.);
    let made = ["tile-3-", "tile-4-", "tile-5-"].map(|prefix| view.made(prefix));
    assert!(matches!(made, [1..100, 0, 0]), "{made:?}");
    let bar = view.drawn("bar");
    near(bar.y + bar.height, 700.);
}

#[test]
fn lazy_grids_that_are_not_chosen_make_no_cells() {
    let mut view = sized(&grid(false), 900., 700.);
    let made = ["tile-5-", "tile-4-", "tile-3-"].map(|prefix| view.made(prefix));
    assert!(matches!(made, [1..150, 0, 0]), "{made:?}");
    let first = view.drawn("tile-5-1");
    near(first.width, first.height);
    near(first.width, (900. - 8.) / 5.);
}

#[test]
fn grow_on_view_that_fits_bounds_a_choice_that_overflows() {
    let mut view = sized(r#"
        state items = map(range(200), i => ["id": i + 1])
        VStack(spacing: 0) {
            ViewThatFits {
                ScrollView { List { for it in items key it.id { Text("Row \(it.id)").frame(height: 30).id("r-\(it.id)") } } }.frame(minWidth: 900)
                ScrollView { List { for it in items key it.id { Text("Row \(it.id)").frame(height: 30).id("n-\(it.id)") } } }.id("narrow")
            }.grow()
            Rect().frame(height: 44).fillWidth().id("bar")
        }
    "#, 400., 600.);
    near(view.drawn("narrow").height, 556.);
    assert_eq!((view.made("n-1") > 0, view.made("n-200")), (true, 0));
    near(view.drawn("bar").y, 556.);
}

#[test]
fn fixed_content_keeps_its_height_in_a_finite_container() {
    let mut view = sized(r#"
        VStack(spacing: 0) {
            ViewThatFits {
                HStack(spacing: 16) { Rect().frame(width: 500, height: 30).id("wide") }
                VStack(spacing: 12) { Rect().frame(width: 200, height: 30); Rect().frame(width: 200, height: 30).id("narrow") }.id("column")
            }.frame(height: 300)
            Spacer()
        }
    "#, 400., 600.);
    assert_eq!(view.page.named_instance("wide"), None);
    near(view.drawn("column").height, 72.);
}

#[test]
fn a_field_or_a_list_item_in_a_binding_names_the_alternatives_at_the_argument() {
    let rule = "takes $slot, a whole state slot, or a component parameter that was given one; a field or a list item cannot be bound; ";
    let toggle = "pass the value and change it in an action: Toggle(value: item.on).onTap { … }";
    let slider = "pass the value and change it in an action: Slider(item.level).onChange { … newValue … }";
    let field = "keep the text in a slot of its own and copy it into the item in .onChange { … newValue … }";
    for (source, place, start, end) in [
        ("state packs = [[\"id\": 1, \"archived\": false]]\nVStack {\n    for p in packs key p.id {\n        Toggle(isOn: $p.archived)\n    }\n}", (4, 22), "expected a $binding: isOn: ", toggle),
        ("state packs = [[\"id\": 1, \"archived\": false]]\nToggle(isOn: $packs[0].archived)", (2, 14), "expected a $binding: isOn: ", toggle),
        ("state level = 1\nstate rows = [[\"v\": 1]]\nSlider(value: rows[0].v)", (3, 15), "expected a $binding: value: ", slider),
        ("state rows = [[\"t\": \"a\"]]\nTextField(\"Name\", text: rows[0].t)", (2, 25), "expected a $binding: text: ", field),
        ("VStack {\n    for p in [1] { Toggle(isOn: $p) }\n}", (2, 33), "unknown state p: isOn: ", toggle),
        ("state flag = false\nVStack {\n    for flag in [true] { Toggle(isOn: $flag) }\n}", (3, 39), "unknown state flag: isOn: ", toggle),
    ] {
        let error = compiled(source, loom_compiler::Trust::App).err().unwrap();
        assert_eq!((error.line, error.column, error.message), (place.0, place.1, [start, rule, end].concat()), "{source}");
    }
    for bound in ["bound", "$bound"] {
        let source = format!("state on = false\ncomponent Row(bound) {{ Toggle(isOn: {bound}) }}\nRow(bound: $on)");
        assert!(compiled(&source, loom_compiler::Trust::App).is_ok(), "{source}");
    }
}

#[test]
fn a_dollar_binding_of_a_parameter_writes_the_slot_it_was_given() {
    let mut view = Pointer::open(r#"
        state draft = false
        state flag = false
        component Row(flag) { Toggle(isOn: $flag).id("row") }
        component Outer(flag) { Row(flag: $flag) }
        Outer(flag: $draft)
    "#);
    view.tap("row");
    assert_eq!(view.state(), ["true", "false"]);
}

#[test]
fn a_plain_value_toggle_runs_on_change_with_the_new_value_at_every_trust() {
    let source = r#"
        state packs = [["id": 1, "archived": false], ["id": 2, "archived": true]]
        state taps = 0
        state changes = []
        func setArchived(id, v) { packs[findIndex(packs, p => p.id == id)].archived = v }
        VStack {
            for p in packs key p.id {
                Toggle(value: p.archived).onChange { setArchived(p.id, newValue); changes.append(newValue) }.id("a-\(p.id)")
            }
            Toggle(value: false).onTap { taps += 1 }.id("tap")
            Toggle(value: false).onChange { changes.append("both") }.onTap { taps += 100 }.id("both")
        }
    "#;
    for (rights, trust) in [
        (loom_compiler::Trust::App, Trust::App),
        (loom_compiler::Trust::User, Trust::User),
        (loom_compiler::Trust::Untrusted, Trust::Untrusted),
    ] {
        let open = || Pointer::load(compiled(source, rights).unwrap().document.encoded().unwrap(), trust, 300., 400.);
        let mut view = open();
        for (name, [one, two], changes) in [
            ("a-1", [true, true], "[true]"),
            ("a-2", [true, false], "[true, false]"),
            ("a-1", [false, false], "[true, false, false]"),
        ] {
            view.tap(name);
            let packs = format!("[{{archived: {one}, id: 1}}, {{archived: {two}, id: 2}}]");
            assert_eq!(view.state(), [packs.as_str(), "0", changes], "{trust:?} {name}");
        }
        for (name, expected) in [("tap", ["1", "[]"]), ("both", ["0", "[both]"])] {
            let mut view = open();
            view.tap(name);
            assert_eq!(view.state()[1..], expected, "{trust:?} {name}");
        }
    }
}
