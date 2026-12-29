use crate::page::{Data, Edit, NodeKind, Random, Rows, compiled};
use loom_runtime::{
    environment::Environment,
    session::{Event, HostRows},
};
use std::sync::{Arc, Mutex};

fn record(id: i64, name: &str, on: bool, tags: &[&str]) -> Data {
    let tags = tags.iter().map(|&tag| tag.into()).collect::<Vec<Data>>();
    Data::record([("id", id.into()), ("name", name.into()), ("on", on.into()), ("tags", tags.into())])
}

fn named(id: i64, name: &str) -> Data {
    record(id, name, true, &[])
}

fn ints<const N: usize>(items: [i64; N]) -> Vec<Data> {
    items.map(Data::Int).into()
}

fn shape(rows: &Rows) -> Vec<String> {
    let line = |at| format!("{} {:?} {} {:?}", rows.kind(at).name(), rows.text(at), rows.is_hidden(at), rows.locals(at));
    rows.within(0).into_iter().map(line).collect()
}

fn assert_fresh(rows: &Rows, document: &'static [u8], state: &[(&str, Data)], step: usize) {
    let fresh = Rows::untrusted(document, state);
    assert_eq!(rows.texts(0), fresh.texts(0), "step {step}");
    assert_eq!(shape(rows), shape(&fresh), "step {step}");
}

fn assert_shared(rows: &Rows, row: usize, step: usize) {
    let locals = rows.locals(row);
    for inside in rows.within(row) {
        assert_eq!(rows.locals(inside).get(..locals.len()), Some(&locals[..]), "step {step}: {:?}", rows.kind(inside));
    }
}

#[test]
fn an_eager_insertion_with_shared_state_only_refreshes_existing_rows() {
    let mut rows = Rows::new(
        r#"
        state items = []
        state suffix = ""
        VStack { for item in items key item.id { Text(item.name + suffix) } }
        "#,
    );
    rows.change([("items", vec![named(1, "First")].into())]);
    let before = rows.session.row_updates();
    rows.set("suffix", "!");
    assert!(rows.edit("items", &[Edit::Insert(1, named(2, "Second"))]));
    rows.flush();
    assert_eq!(rows.texts(0), ["First!", "Second!"]);
    assert_eq!(rows.session.row_updates() - before, 1);
}

#[test]
fn an_eager_row_is_inserted_and_patched_in_one_batch() {
    let mut rows = Rows::new("state items = []\nVStack { for item in items key item.id { Text(item.name) } }");
    rows.change([("items", vec![named(1, "First")].into())]);
    let patch = Edit::Patch(2.into(), Data::record([("name", "Final".into())]));
    assert!(rows.edit_at("items", &[(Edit::Insert(1, named(2, "Draft")), None), (patch, Some(1))]));
    rows.flush();
    assert_eq!(rows.texts(0), ["First", "Final"]);
}

fn unbuilt_locals(rows: &mut Rows, range: std::ops::Range<u32>) -> Vec<Vec<Data>> {
    let count = rows.count(rows.list());
    let mut found = Vec::new();
    for index in range.start.min(count)..range.end.min(count) {
        if rows.built(rows.list()).contains(&index) {
            continue;
        }
        rows.build(rows.list(), index);
        found.push(rows.locals(rows.row(rows.list(), index)));
        rows.release(rows.list(), index);
    }
    found
}

#[test]
fn unbuilt_rows_use_display_positions() {
    let document = compiled("state items = []\nScrollView { List { for item, i in items key item { Text(str(item)) } } }");
    for items in [Data::Int(5), ints([0, 1, 2, 3, 4]).into()] {
        let mut rows = Rows::untrusted(document, &[("items", items.clone())]);
        rows.move_row(rows.list(), 1, 3, false);
        rows.build(rows.list(), 2);
        let around = [ints([2, 1]), ints([1, 3])];
        assert_eq!(unbuilt_locals(&mut rows, 1..4), around);
        assert_eq!(rows.read("items"), items);
        assert_eq!(unbuilt_locals(&mut rows, 4..9), [ints([4, 4])]);
        assert_eq!(unbuilt_locals(&mut rows, 1..4), around);
        rows.move_row(rows.list(), 3, 1, false);
        assert_eq!(unbuilt_locals(&mut rows, 0..2), [ints([0, 0]), ints([1, 1])]);
        assert!(!rows.is_ordered(rows.list()));
    }
}

#[test]
fn a_lazy_move_still_evaluates_keys_that_read_the_environment() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let heard = calls.clone();
    let environment = Environment::default().with_translation_lookup(move |key| {
        heard.lock().unwrap().push(key.to_string());
        Some(key.to_string())
    });
    let document = compiled(
        r#"
        state items = ["a", "b", "c", "d"]
        ScrollView { List { for item in items key l10n(item) { Text(item) } } }
        "#,
    );
    let mut rows = Rows::restricted(document, &[], environment).unwrap();
    rows.build(rows.list(), 0);
    calls.lock().unwrap().clear();
    rows.move_row(rows.list(), 0, 1, false);
    assert_eq!(*calls.lock().unwrap(), ["b", "a", "c", "d"]);
}

#[test]
fn ordered_rows_keep_their_prefix_and_observe_simultaneous_state_changes() {
    let document = compiled(
        r#"
        state items = []
        state suffix = "!"
        VStack { for it in items key it.id { Text(it.name + suffix) } }
        "#,
    );
    let mut rows = Rows::untrusted(document, &[("items", vec![named(1, "a"), named(2, "b"), named(3, "c")].into())]);
    let old = rows.names(rows.list());
    rows.change([("items", vec![named(1, "a"), named(2, "b"), named(4, "d"), named(3, "c")].into())]);
    assert_eq!(rows.texts(rows.list()), ["a!", "b!", "d!", "c!"]);
    let now = rows.names(rows.list());
    assert_eq!([now[0], now[1], now[3]], old[..]);
    rows.change([("items", vec![named(1, "a"), named(2, "B")].into()), ("suffix", "?".into())]);
    assert_eq!(rows.texts(rows.list()), ["a?", "B?"]);
    assert_eq!(rows.names(rows.list()), old[..2]);
}

#[test]
fn a_changed_row_item_reaches_every_descendant() {
    let document = compiled(
        r#"
        state items = []
        state suffix = "!"
        VStack {
            for it in items key it.id {
                VStack {
                    HStack {
                        Text(it.name)
                        if it.on { Text("on \(it.name)") } else { Text("off \(it.name)") }
                    }
                    let label = it.name + suffix
                    Text(label)
                    Group { Text("\(it.id): \(label)") }
                }
            }
        }
        "#,
    );
    let mut rows = Rows::untrusted(document, &[("items", vec![named(1, "a"), named(2, "b")].into())]);
    let before = rows.names(rows.list());
    let changes = [
        [record(1, "a2", false, &[]), named(2, "b")],
        [record(1, "a2", false, &[]), named(2, "b3")],
        [named(1, "a4"), record(2, "b5", false, &[])],
    ];
    for (step, items) in changes.into_iter().enumerate() {
        rows.change([("items", items.to_vec().into())]);
        assert_eq!(rows.names(rows.list()), before, "step {step}");
        for (i, row) in rows.children(rows.list()).into_iter().enumerate() {
            let locals = rows.locals(row);
            assert_eq!(locals[locals.len() - 2..], [items[i].clone(), Data::Int(i as i64)], "step {step}");
            assert_shared(&rows, row, step);
        }
        assert_fresh(&rows, document, &[("items", items.to_vec().into())], step);
    }
}

#[test]
fn a_button_and_a_lambda_keep_their_own_row_after_a_reorder() {
    let document = compiled(
        r#"
        state items = []
        state picked = -1
        state seen = ""
        VStack {
            for it in items key it.id {
                HStack {
                    Text(join(map(it.tags, t => "\(it.name):\(t)"), ","))
                    Button(it.name) { picked = it.id; seen = join(map(it.tags, t => it.name + t), ",") }
                }
            }
        }
        "#,
    );
    let seen = ["ax,ay", "bz", ""];
    let mut items = vec![record(1, "a", true, &["x", "y"]), record(2, "b", true, &["z"]), record(3, "c", true, &[])];
    let mut rows = Rows::untrusted(document, &[("items", items.clone().into())]);
    let button = |rows: &Rows, id: i64| {
        let mut children = rows.children(rows.list()).into_iter();
        let row = children.find(|&row| rows.locals(row).iter().rev().nth(1).unwrap().id() == id).unwrap();
        rows.within(row).into_iter().rfind(|&at| rows.has_tap(at)).unwrap()
    };
    let before = [1, 2, 3].map(|id| rows.name(button(&rows, id)));
    for (step, order) in [[2, 0, 1], [1, 2, 0], [0, 1, 2], [2, 1, 0]].into_iter().enumerate() {
        items = order.map(|at: usize| items[at].clone()).into();
        rows.change([("items", items.clone().into())]);
        for id in 1..=3 {
            let at = button(&rows, id);
            assert_eq!(rows.name(at), before[id as usize - 1], "step {step}");
            rows.tap(at);
            rows.flush();
            assert_eq!(rows.read("picked"), Data::Int(id), "step {step}");
            assert_eq!(rows.read("seen"), seen[id as usize - 1].into(), "step {step}");
        }
        assert_eq!(rows.texts(0), Rows::untrusted(document, &[("items", items.clone().into())]).texts(0), "step {step}");
    }
}

#[test]
fn views_after_a_loop_follow_their_let_when_rows_have_one_too() {
    let mut rows = Rows::new(
        r#"
        state tasks = [["id": 1, "title": "Milk", "done": false], ["id": 2, "title": "Bread", "done": false]]
        VStack {
            let open = filter(tasks, t => !t.done)
            for task in open key task.id {
                let total = count(tasks)
                Text("\(task.title) of \(total)")
            }
            Text("\(count(open)) open")
        }
        "#,
    );
    let task = |id: i64, title: &str, done: bool| Data::record([("id", id.into()), ("title", title.into()), ("done", done.into())]);
    assert_eq!(rows.texts(0), ["Milk of 2", "Bread of 2", "2 open"]);
    rows.change([("tasks", vec![task(1, "Milk", false), task(2, "Bread", false), task(3, "Eggs", false)].into())]);
    assert_eq!(rows.texts(0), ["Milk of 3", "Bread of 3", "Eggs of 3", "3 open"]);
    rows.change([("tasks", vec![task(1, "Milk", false), task(2, "Bread", true), task(3, "Eggs", false)].into())]);
    assert_eq!(rows.texts(0), ["Milk of 3", "Eggs of 3", "2 open"]);
}

#[test]
fn a_nested_loop_sees_its_outer_row() {
    let document = compiled(
        r#"
        state groups = []
        state mark = "*"
        VStack {
            for g in groups key g.id {
                VStack {
                    Text("group \(g.name)")
                    for t, j in g.tags {
                        let full = g.name + "/" + t + mark
                        HStack {
                            Text(full)
                            Text("\(g.id).\(j)")
                        }
                    }
                }
            }
        }
        "#,
    );
    let group = |id, name, tags: &[&str]| record(id, name, true, tags);
    let states = [
        (vec![group(1, "a", &["x", "y"]), group(2, "b", &["z"])], "*"),
        (vec![group(1, "A", &["x", "y"]), group(2, "b", &["z"])], "*"),
        (vec![group(1, "A", &["x", "y"]), group(2, "b", &["z"])], "#"),
        (vec![group(2, "b", &["z", "w"]), group(1, "A", &["y"])], "#"),
        (vec![group(2, "bb", &["q", "w"]), group(1, "A", &["y"]), group(3, "c", &["k"])], "!"),
        (vec![group(3, "c", &[])], "!"),
    ];
    let state = |at: usize| [("groups", states[at].0.clone().into()), ("mark", states[at].1.into())];
    let mut rows = Rows::untrusted(document, &state(0));
    for step in 0..states.len() {
        rows.change(state(step));
        assert_fresh(&rows, document, &state(step), step);
        for row in rows.children(rows.list()) {
            assert_shared(&rows, row, step);
        }
    }
}

#[test]
fn lazy_rows_released_and_built_again_see_their_items() {
    let document = compiled(
        r#"
        state items = []
        state tick = 0
        ScrollView {
            List {
                for it in items key it.id {
                    VStack {
                        Text(it.name)
                        let x = "\(it.id)-\(tick)"
                        Text(x)
                    }
                }
            }
        }
        "#,
    );
    let mut items: Vec<_> = (0..30).map(|i| (i, format!("n{i}"))).collect();
    let data = |items: &[(i64, String)]| Data::List(items.iter().map(|(id, name)| named(*id, name)).collect());
    let check = |rows: &Rows, items: &[(i64, String)], step: usize| {
        let built = rows.built(rows.list());
        assert!(!built.is_empty());
        for index in built {
            let (id, name) = &items[index as usize];
            let row = rows.row(rows.list(), index);
            assert_eq!(rows.texts(row), [name.clone(), format!("{id}-{step}")], "step {step} row {index}");
            assert_eq!(rows.locals(row).last(), Some(&Data::Int(index.into())), "step {step} row {index}");
            assert_shared(rows, row, step);
        }
    };
    let mut rows = Rows::untrusted(document, &[("items", data(&items))]);
    rows.show(rows.list(), 0..8);
    for step in 1..=8 {
        rows.release(rows.list(), step as u32 % 8);
        match step % 4 {
            0 => items.swap(step % 8, (step + 3) % 8),
            1 => items[step % 8] = (100 + step as i64, format!("new{step}")),
            2 => items.insert(2, (200 + step as i64, format!("ins{step}"))),
            _ => items[(step + 1) % 8].1 = format!("renamed{step}"),
        }
        rows.set("items", data(&items));
        rows.set("tick", step as i64);
        rows.build(rows.list(), step as u32 % 8);
        rows.flush();
        check(&rows, &items, step);
        for index in 0..8 {
            rows.build(rows.list(), index);
        }
        check(&rows, &items, step);
    }
}

#[test]
fn random_row_local_updates_match_a_fresh_page() {
    let document = compiled(
        r##"
        state groups = []
        state mark = "*"
        state show = true
        VStack {
            for g in groups key g.id {
                VStack {
                    let head = g.name + mark
                    Text(head)
                    if g.on && show { Text("on \(g.id)") }
                    for t, j in g.tags {
                        HStack {
                            Text("\(head) \(t) \(j)")
                            let deep = t + g.name
                            Text(join(map(g.tags, u => deep + u), ","))
                        }
                    }
                    Button(g.name) { mark = g.name }
                }
            }
            for g in groups {
                Text("\(g.name)\(mark)")
            }
        }
        "##,
    );
    let mut random = Random::new(0x5eed);
    let group = |random: &mut Random, id: i64| {
        let name = ["a", "b", "c", "d", "e"][random.below(5)];
        let on = random.below(2) == 0;
        let tags: Vec<_> = (0..random.below(3)).map(|_| ["x", "y", "z"][random.below(3)]).collect();
        record(id, name, on, &tags)
    };
    let mut groups: Vec<_> = (0..4).map(|id| group(&mut random, id)).collect();
    let (mut mark, mut show) = (Data::from("*"), true);
    let mut rows = Rows::untrusted(document, &[("groups", groups.clone().into())]);
    for step in 0..300 {
        match random.below(7) {
            0 => groups = random.shuffled(&groups),
            1 if !groups.is_empty() => {
                groups.remove(random.below(groups.len()));
            }
            2 => {
                let id = random.below(9) as i64;
                let new = group(&mut random, id);
                let at = if groups.is_empty() { 0 } else { random.below(groups.len() + 1) };
                groups.insert(at, new);
            }
            3 if !groups.is_empty() => {
                let at = random.below(groups.len());
                groups[at] = group(&mut random, groups[at].id());
            }
            4 => mark = ["*", "#", "!"][random.below(3)].into(),
            5 => show = !show,
            6 => {
                let buttons: Vec<_> = rows.within(0).into_iter().filter(|&at| rows.has_tap(at)).collect();
                if !buttons.is_empty() {
                    rows.tap(buttons[random.below(buttons.len())]);
                    mark = rows.read("mark");
                }
            }
            _ => {}
        }
        let state = [("groups", groups.clone().into()), ("mark", mark.clone()), ("show", show.into())];
        rows.change(state.clone());
        assert_fresh(&rows, document, &state, step);
    }
}

#[test]
fn row_locals_reach_descendants_and_bindings() {
    let document = compiled(
        r#"
        state items = [1, 2]
        VStack {
            for x in items {
                HStack {
                    Text("\(x)")
                    let y = x * 2
                    Text("\(y)")
                }
            }
        }
        "#,
    );
    let rows = Rows::untrusted(document, &[]);
    let children = rows.children(rows.list());
    assert_eq!(children.len(), 2);
    for (index, row) in children.into_iter().enumerate() {
        let twice = (index as i64 + 1) * 2;
        let locals = rows.locals(row);
        let stack = rows.children(row)[0];
        assert_eq!(rows.locals(stack), locals);
        let [text, bind] = rows.children(stack)[..] else { panic!() };
        assert_eq!(rows.locals(text), locals);
        assert_eq!(rows.kind(bind), NodeKind::Bind);
        let text = rows.children(bind)[0];
        assert_eq!(rows.locals(text), [locals, vec![Data::Int(twice)]].concat());
        assert_eq!(rows.text(text), twice.to_string());
    }
}

const FULL: &str = r#"
    state on = false
    state items = [["id": 1, "n": 0], ["id": 2, "n": 0], ["id": 3, "n": 0]]
    VStack {
        if on { VStack { for i in range(20) { Text("on\(i)") } } } else { VStack { for i in range(20) { Text("off\(i)") } } }
        for item in items key item.id { VStack { for i in range(20) { Text("\(item.n):\(i)") } } }
    }
"#;

#[test]
fn a_full_page_can_replace_a_branch_and_a_row() {
    let size = Rows::untrusted(compiled(FULL), &[]).session.instances().len();
    assert!(Rows::limited(FULL, size - 1).is_none());
    let mut rows = Rows::limited(FULL, size).unwrap();
    for step in 0..4 {
        let on = step % 2 == 0;
        rows.change([("on", on.into())]);
        assert_eq!(rows.texts(0)[0], if on { "on0" } else { "off0" });
        for id in 1..=3 {
            assert!(rows.edit("items", &[Edit::Patch(id.into(), Data::record([("n", (step + id).into())]))]));
            rows.flush();
            assert_eq!(rows.texts(0)[id as usize * 20], format!("{}:0", step + id));
        }
        assert_eq!(rows.session.instances().len(), size);
    }
}

#[test]
fn a_full_page_can_scroll_to_other_rows() {
    let source = r#"
        state items = range(30)
        ScrollView { List { for item in items key item { VStack { Text(str(item)); Text("row") } } } }
    "#;
    let mut free = Rows::untrusted(compiled(source), &[]);
    let list = free.list();
    free.show(list, 0..5);
    let size = free.session.instances().len();
    let mut full = Rows::limited(source, size).unwrap();
    for start in [0, 5, 3, 20, 0] {
        full.show(list, start..start + 5);
        assert_eq!(full.built(list), (start..start + 5).collect::<Vec<_>>());
        assert_eq!(full.session.instances().len(), size);
    }
    let node = full.session.instances()[list].node.0;
    let rows = HostRows::sparse(node, (0..6).collect()).unwrap();
    let id = full.id(list);
    assert!(full.session.step(&[Event::RowsWith(id, rows.range, &rows.retained)]).is_err());
    assert_eq!(full.built(list), [0, 1, 2, 3, 4]);
}
