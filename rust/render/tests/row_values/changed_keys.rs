use crate::page::{Data, Edit, NodeKind, Rows, compiled};
use loom_runtime::{
    display::{Grid, Scene, Stage},
    layout::{box_model::Size, tree::NIL},
};

fn page(source: &str) -> (Rows, usize) {
    let rows = Rows::new(source);
    let list = rows.list();
    (rows, list)
}

fn wave(rows: &str) -> (Rows, usize) {
    page(&format!("state wave = 0\nVStack {{ {rows} }}"))
}

fn texts(items: &[&str]) -> Vec<Data> {
    items.iter().map(|&item| item.into()).collect()
}

fn are_new(before: &[u64], after: &[u64]) -> bool {
    !after.is_empty() && after.iter().all(|row| !before.contains(row))
}

fn tabs(ids: &[impl AsRef<str>]) -> Data {
    Data::List(ids.iter().map(|id| Data::record([("id", id.as_ref().into())])).collect())
}

fn contained(rows: &str, lazy: bool) -> String {
    if lazy { format!("ScrollView {{ List {{ {rows} }} }}") } else { format!("VStack {{ {rows} }}") }
}

fn shown(rows: &mut Rows) -> Vec<String> {
    rows.build_all();
    rows.texts(rows.list())
}

#[test]
fn a_state_in_the_key_replaces_the_rows_of_an_unchanged_list() {
    let (mut rows, list) = wave(r#"for i in range(3) key "\(wave)_\(i)" { Text("\(wave):\(i)") }"#);
    let before = rows.names(list);
    rows.change([("wave", 1.into())]);
    assert_eq!(rows.keys(list), texts(&["1_0", "1_1", "1_2"]));
    assert_eq!(rows.texts(list), ["1:0", "1:1", "1:2"]);
    assert!(are_new(&before, &rows.names(list)));
}

#[test]
fn a_state_only_the_key_reads_replaces_the_rows() {
    let (mut rows, list) = wave(r#"for i in range(3) key "\(wave)_\(i)" { Text("\(i)") }"#);
    let before = rows.names(list);
    rows.change([("wave", 1.into())]);
    assert_eq!(rows.keys(list), texts(&["1_0", "1_1", "1_2"]));
    assert!(are_new(&before, &rows.names(list)));
}

#[test]
fn an_outer_let_in_the_key_replaces_the_rows() {
    let (mut rows, _) = page(
        r#"
        state wave = 0
        VStack {
            let prefix = "w" + str(wave)
            for i in range(2) key "\(prefix)_\(i)" { Text("\(i)") }
        }
        "#,
    );
    let before = rows.names(rows.list());
    rows.change([("wave", 1.into())]);
    assert_eq!(rows.keys(rows.list()), texts(&["w1_0", "w1_1"]));
    assert!(are_new(&before, &rows.names(rows.list())));
}

#[test]
fn rows_over_positions_follow_the_record_their_key_names() {
    let (mut rows, list) = page(
        r#"
        state tabs = [["id": "a"], ["id": "b"], ["id": "c"]]
        HStack { for i in range(count(tabs)) key tabs[i].id { Text(tabs[i].id) } }
        "#,
    );
    let before = rows.names(list);
    rows.change([("tabs", tabs(&["c", "a", "b"]))]);
    assert_eq!(rows.texts(rows.list()), ["c", "a", "b"]);
    assert_eq!(rows.names(rows.list()), [before[2], before[0], before[1]]);
}

#[test]
fn lazy_rows_are_replaced_with_their_keys() {
    let (mut rows, list) = page(
        r#"
        state wave = 0
        ScrollView { List { for i in range(40) key "\(wave)_\(i)" { Text("\(wave):\(i)") } } }
        "#,
    );
    rows.show(list, 0..3);
    let before = rows.names(rows.list());
    assert_eq!(before.len(), 3);
    rows.change([("wave", 1.into())]);
    rows.show(rows.list(), 0..3);
    assert_eq!(rows.keys(rows.list()), texts(&["1_0", "1_1", "1_2"]));
    assert!(are_new(&before, &rows.names(rows.list())));
}

#[test]
fn a_moved_row_stays_where_it_was_dropped_when_the_loop_runs_over_positions() {
    for lazy in [false, true] {
        let loops = r#"for i in range(count(folders)) key folders[i].id { Text(folders[i].id) }
            .onMove { folders = [folders[1], folders[2], folders[0], folders[3]] }"#;
        let (mut rows, _) = page(&format!(
            "state folders = [[\"id\": \"a\"], [\"id\": \"b\"], [\"id\": \"c\"], [\"id\": \"d\"]]\n{}",
            contained(loops, lazy)
        ));
        assert_eq!(shown(&mut rows), ["a", "b", "c", "d"]);
        rows.move_row(rows.list(), 0, 2, false);
        rows.drop_row(rows.list(), 0, 2);
        rows.flush();
        assert_eq!(shown(&mut rows), ["b", "c", "a", "d"], "lazy {lazy}");
        assert!(!rows.is_ordered(rows.list()));
    }
}

#[test]
fn a_key_that_keeps_its_value_keeps_the_rows() {
    let (mut rows, list) = wave(r#"for i in range(3) key "\(wave > 5)_\(i)" { Text("\(i)") }"#);
    let before = rows.names(list);
    rows.change([("wave", 1.into())]);
    assert_eq!(rows.names(list), before);
}

#[test]
fn repeated_keys_are_all_replaced() {
    let (mut rows, list) = wave(r#"for i in range(4) key "\(wave)_\(i % 2)" { Text("\(wave):\(i)") }"#);
    let before = rows.names(list);
    rows.change([("wave", 1.into())]);
    assert_eq!(rows.keys(list), texts(&["1_0", "1_1", "1_0", "1_1"]));
    assert_eq!(rows.texts(list), ["1:0", "1:1", "1:2", "1:3"]);
    assert!(are_new(&before, &rows.names(list)));
}

#[test]
fn an_empty_list_takes_the_new_key_for_its_first_rows() {
    let (mut rows, list) = page("state wave = 0\nstate n = 0\nVStack { for i in range(n) key \"\\(wave)_\\(i)\" { Text(\"\\(i)\") } }");
    rows.change([("wave", 1.into())]);
    assert!(rows.children(list).is_empty());
    rows.change([("n", 2.into())]);
    assert_eq!(rows.keys(list), texts(&["1_0", "1_1"]));
    rows.change([("wave", 2.into()), ("n", 0.into())]);
    assert!(rows.children(list).is_empty());
}

fn inner(rows: &Rows) -> Vec<usize> {
    rows.all(NodeKind::ForEach)[1..].to_vec()
}

#[test]
fn a_loop_inside_a_row_is_replaced_and_the_row_stays() {
    let (mut rows, list) = wave(r#"for g in range(2) key g { VStack { for i in range(2) key "\(wave)_\(i)" { Text("\(g)\(i)") } } }"#);
    let outer = rows.names(list);
    let before: Vec<_> = inner(&rows).into_iter().map(|list| rows.names(list)).collect();
    assert_eq!(before.len(), 2);
    rows.change([("wave", 1.into())]);
    assert_eq!(rows.names(rows.list()), outer);
    for (list, old) in inner(&rows).into_iter().zip(before) {
        assert_eq!(rows.keys(list), texts(&["1_0", "1_1"]));
        assert!(are_new(&old, &rows.names(list)));
    }
}

#[test]
fn a_key_that_reads_the_outer_row_follows_only_that_row() {
    let (mut rows, list) = page(
        r#"
        state groups = [["id": 1, "tag": "a", "name": "x"], ["id": 2, "tag": "b", "name": "y"]]
        VStack { for g in groups key g.id { VStack { for i in range(2) key "\(g.tag)_\(i)" { Text(g.name) } } } }
        "#,
    );
    let named = |rows: &Rows| inner(rows).into_iter().map(|list| rows.names(list)).collect::<Vec<_>>();
    let before = named(&rows);
    assert!(rows.edit("groups", &[Edit::Patch(1.into(), Data::record([("name", "z".into())]))]));
    rows.flush();
    assert_eq!(rows.texts(list), ["z", "z", "y", "y"]);
    assert_eq!(named(&rows)[0], before[0]);
    assert!(rows.edit("groups", &[Edit::Patch(1.into(), Data::record([("tag", "c".into())]))]));
    rows.flush();
    assert_eq!(rows.keys(inner(&rows)[0]), texts(&["c_0", "c_1"]));
    assert!(are_new(&before[0], &named(&rows)[0]));
    assert_eq!(named(&rows)[1], before[1]);
}

#[test]
fn a_condition_inside_a_replaced_row_starts_again() {
    let (mut rows, _) = wave(r#"for i in range(2) key "\(wave)_\(i)" { if i == wave { Text("on") } else { Text("off") } }"#);
    assert_eq!(rows.texts(rows.list()), ["on", "off"]);
    rows.change([("wave", 1.into())]);
    assert_eq!(rows.texts(rows.list()), ["off", "on"]);
    assert_eq!(rows.keys(rows.list()), texts(&["1_0", "1_1"]));
}

#[test]
fn a_comparison_as_the_key_moves_the_rows() {
    let (mut rows, list) = wave(r#"for i in range(2) key wave == i { Text("\(i)") }"#);
    let before = rows.names(list);
    rows.change([("wave", 1.into())]);
    assert_eq!(rows.keys(rows.list()), [Data::Bool(false), Data::Bool(true)]);
    assert_eq!(rows.names(rows.list()), [before[1], before[0]]);
    assert_eq!(rows.texts(rows.list()), ["0", "1"]);
}

#[test]
fn only_the_last_value_of_one_update_counts() {
    let (mut rows, list) = wave(r#"for i in range(2) key "\(wave)_\(i)" { Text("\(i)") }"#);
    let before = rows.names(list);
    rows.change([("wave", 1.into()), ("wave", 0.into())]);
    assert_eq!(rows.names(rows.list()), before);
    rows.change([("wave", 1.into()), ("wave", 2.into())]);
    assert_eq!(rows.keys(rows.list()), texts(&["2_0", "2_1"]));
}

#[test]
fn a_key_and_its_list_change_in_one_update() {
    let (mut rows, list) = page(
        r#"
        state wave = 0
        state rows = [["id": 1], ["id": 2]]
        VStack { for r in rows key "\(wave)_\(r.id)" { Text("\(r.id)") } }
        "#,
    );
    let before = rows.names(list);
    rows.set("wave", 1);
    assert!(rows.edit("rows", &[Edit::Insert(0, Data::record([("id", 3.into())]))]));
    rows.flush();
    assert_eq!(rows.keys(rows.list()), texts(&["1_3", "1_1", "1_2"]));
    assert!(are_new(&before, &rows.names(rows.list())));
}

#[test]
fn rows_over_positions_follow_host_edits() {
    let (mut rows, list) = page(
        r#"
        state tabs = [["id": "a", "n": 0], ["id": "b", "n": 0], ["id": "c", "n": 0]]
        VStack {
            for i in range(count(tabs)) key tabs[i].id { Text("\(tabs[i].id)\(tabs[i].n)") }
            Group { for t in tabs key t.id { Rect() } }
        }
        "#,
    );
    let before = rows.names(list);
    assert!(rows.edit("tabs", &[Edit::Patch("b".into(), Data::record([("n", 5.into())]))]));
    rows.flush();
    assert_eq!(rows.texts(rows.list()), ["a0", "b5", "c0"]);
    assert_eq!(rows.names(rows.list()), before);
    assert!(rows.edit("tabs", &[Edit::Move("c".into(), 0)]));
    rows.flush();
    assert_eq!(rows.texts(rows.list()), ["c0", "a0", "b5"]);
    assert_eq!(rows.names(rows.list()), [before[2], before[0], before[1]]);
}

#[test]
fn a_held_row_order_ends_with_the_keys_it_was_made_for() {
    for (lazy, held) in [(false, false), (true, false), (false, true), (true, true)] {
        let loops = r#"for i in range(3) key "\(wave / 2)_\(i)" { Text("\(wave):\(i)") }.onMove { wave = wave }"#;
        let (mut rows, _) = page(&format!("state wave = 0\n{}", contained(loops, lazy)));
        shown(&mut rows);
        rows.move_row(rows.list(), 0, 2, held);
        assert_eq!(shown(&mut rows), ["0:1", "0:2", "0:0"], "lazy {lazy}, held {held}");
        assert!(rows.is_ordered(rows.list()));
        rows.change([("wave", 2.into())]);
        assert!(!rows.is_ordered(rows.list()), "lazy {lazy}, held {held}");
        assert_eq!(shown(&mut rows), ["2:0", "2:1", "2:2"], "lazy {lazy}, held {held}");
    }
}

#[test]
fn a_full_refresh_compares_keys_that_read_state() {
    let (mut rows, list) = wave(r#"for i in range(2) key "\(wave)_\(i)" { Text("\(i)") }"#);
    let before = rows.names(list);
    rows.refresh();
    assert_eq!(rows.names(rows.list()), before);
}

#[test]
fn unbuilt_lazy_rows_answer_with_the_new_keys() {
    let mut rows = Rows::new("state tabs = []\nScrollView { List { for i in range(count(tabs)) key tabs[i].id { Text(tabs[i].id) } } }");
    let ids: Vec<_> = (0..60).map(|i| format!("t{i}")).collect();
    rows.change([("tabs", tabs(&ids))]);
    rows.show(rows.list(), 0..4);
    let before = rows.names(rows.list());
    let next: Vec<_> = ids[59..].iter().chain(&ids[..59]).cloned().collect();
    rows.change([("tabs", tabs(&next))]);
    let keys = rows.all_keys(rows.list());
    assert_eq!(keys, next.iter().map(|id| id.as_str().into()).collect::<Vec<_>>());
    for row in 0..5 {
        rows.build(rows.list(), row);
    }
    for (row, name) in before.into_iter().enumerate() {
        assert_eq!(rows.name(rows.row(rows.list(), row as u32 + 1)), name);
    }
    assert_eq!(rows.texts(rows.row(rows.list(), 0)), ["t59"]);
}

#[test]
fn a_key_of_its_own_row_is_not_compared_when_other_state_changes() {
    let update = |key: &str| {
        let (mut rows, _) = page(&format!(
            r#"
            state picked = 0
            state rows = [["id": 1], ["id": 2], ["id": 3]]
            VStack {{ let shown = picked + 1; for r in rows{key} {{ Text("\(shown)") }} }}
            "#
        ));
        let (before, evaluations) = (rows.names(rows.list()), rows.session.evaluations());
        rows.change([("picked", 1.into())]);
        assert_eq!(rows.texts(rows.list()), ["2", "2", "2"]);
        assert_eq!(before.len(), 3);
        assert_eq!(rows.names(rows.list()), before);
        (rows.keys(rows.list()), rows.session.evaluations() - evaluations)
    };
    let (keys, evaluations) = update(r#" key "row_\(r.id)_\(r.id)""#);
    assert_eq!(keys, texts(&["row_1_1", "row_2_2", "row_3_3"]));
    assert!(evaluations > 0);
    assert_eq!(evaluations, update("").1);
}

#[test]
fn a_full_refresh_does_not_compare_keys_of_their_own_row() {
    let evaluations = |key: &str| {
        let (mut rows, _) = page(&format!(
            r#"
            state rows = [["id": 1], ["id": 2], ["id": 3]]
            VStack {{ for r in rows{key} {{ Text("\(r.id)") }} }}
            "#
        ));
        let (before, count) = (rows.names(rows.list()), rows.session.evaluations());
        rows.refresh();
        assert_eq!(rows.names(rows.list()), before);
        rows.session.evaluations() - count
    };
    assert_eq!(evaluations(r#" key "row_\(r.id)_\(r.id)""#), evaluations(" key r.id"));
}

#[test]
fn a_replaced_row_leaves_with_its_transition_and_an_equal_key_does_not() {
    let (mut rows, _) = page(
        r#"
        state wave = 0
        VStack { for i in range(2) key i == 0 ? "first" : "\(wave)" { Text("\(i)").transition(.pop) } }
        on next() { withAnimation(0.3) { wave = 1 } }
        "#,
    );
    let mut scene = Scene::default();
    let mut draw = |rows: &mut Rows, time: f64| -> Vec<u64> {
        rows.lay_out(200., 200.);
        rows.layout.scene_at(Stage::at(time), Size { width: 200., height: 200. }, Grid::default(), &mut scene);
        scene.exits.samples.iter().map(|sample| sample.id).collect()
    };
    assert!(draw(&mut rows, 1.).is_empty());
    assert!(draw(&mut rows, 2.).is_empty());
    let before = rows.all(NodeKind::Text).into_iter().map(|at| rows.id(at)).collect::<Vec<_>>();
    rows.call("next");
    draw(&mut rows, 2.1);
    assert_eq!(draw(&mut rows, 2.15), [before[1].0]);
    let after = rows.all(NodeKind::Text).into_iter().map(|at| rows.id(at)).collect::<Vec<_>>();
    assert_eq!(after[0], before[0]);
    assert_ne!(after[1], before[1]);
}

#[test]
fn a_scroll_position_inside_a_row_goes_with_its_key() {
    let (mut rows, _) = wave(r#"for i in range(2) key "\(wave / 2)_\(i)" { ScrollView { Text("\(wave)").frame(height: 90) }.frame(height: 20) }"#);
    rows.lay_out(200., 300.);
    let scroll = |rows: &Rows| rows.layout.element(rows.first(NodeKind::Scroll)).unwrap();
    let offset = |rows: &Rows| rows.layout.layout.tree.offset(scroll(rows)).y;
    let element = scroll(&rows);
    assert!(rows.layout.scroll_by(element, 12.));
    rows.change([("wave", 0.into())]);
    rows.lay_out(200., 300.);
    assert_eq!(offset(&rows), 12.);
    rows.change([("wave", 2.into())]);
    rows.lay_out(200., 300.);
    assert_eq!(offset(&rows), 0.);
}

#[test]
fn the_row_on_screen_stays_when_rows_over_positions_move() {
    let ids: Vec<_> = (0..80).map(|i| format!("t{i}")).collect();
    let source = r#"
        state tabs = []
        ScrollView { List(spacing: 0) { for i in range(count(tabs)) key tabs[i].id { Text(tabs[i].id).frame(height: 30) } } }.fillWidth().fillHeight()
    "#;
    let mut rows = Rows::open(compiled(source), &[("tabs", tabs(&ids))]);
    rows.lay_out(200., 300.);
    let scroll = rows.layout.element(rows.first(NodeKind::Scroll)).unwrap();
    assert!(rows.layout.scroll_by(scroll, 600.));
    rows.lay_out(200., 300.);
    let shown = |rows: &Rows| {
        let row = rows.all(NodeKind::Text).into_iter().find(|&at| rows.text(at) == "t22").unwrap();
        let tree = &rows.layout.layout.tree;
        let scroll = rows.layout.element(rows.first(NodeKind::Scroll)).unwrap();
        let mut element = rows.layout.element(row).unwrap();
        let mut top = -tree.offset(scroll).y;
        while element != scroll && element != NIL {
            top += tree.n(element).frame.y;
            element = tree.n(element).parent;
        }
        (rows.name(row), top, tree.offset(scroll).y)
    };
    let (row, place, offset) = shown(&rows);
    assert_eq!((place, offset), (60., 600.));
    let next: Vec<_> = ["t70".to_string()].into_iter().chain(ids.into_iter().filter(|id| id != "t70")).collect();
    rows.set("tabs", tabs(&next));
    rows.lay_out(200., 300.);
    assert_eq!(shown(&rows), (row, place, 630.));
}

#[test]
fn a_new_language_replaces_rows_keyed_by_a_translation() {
    let (mut rows, _) = wave(r#"for i in range(2) key l10n("row") + str(i) { Text("\(i)") }"#);
    rows.translate(&[("row", "en-row")]);
    let before = rows.names(rows.list());
    assert_eq!(rows.keys(rows.list()), texts(&["en-row0", "en-row1"]));
    rows.translate(&[("row", "ru-row")]);
    assert_eq!(rows.keys(rows.list()), texts(&["ru-row0", "ru-row1"]));
    assert!(are_new(&before, &rows.names(rows.list())));
}

fn heights(rows: &mut Rows) -> Vec<f64> {
    let list = rows.id(rows.list());
    rows.session.row_facts(list).unwrap().heights
}

#[test]
fn row_heights_and_later_changes_reach_the_new_rows() {
    let (mut rows, list) = page(
        r#"
        state wave = 0
        state note = "a"
        ScrollView { List { for i in range(4) key "\(wave)_\(i)" { Text("\(note)\(i)") }.rowHeight(20 + wave * 10) } }
        "#,
    );
    rows.show(list, 0..2);
    assert_eq!(heights(&mut rows), [20.; 4]);
    rows.change([("wave", 1.into())]);
    assert_eq!(heights(&mut rows), [30.; 4]);
    rows.show(rows.list(), 0..2);
    rows.change([("note", "b".into())]);
    assert_eq!(rows.texts(rows.list()), ["b0", "b1"]);
}

#[test]
fn a_move_before_the_update_is_kept_when_the_keys_change() {
    for lazy in [false, true] {
        let loops = r#"for t in tabs key "\(wave)_\(t.id)" { Text("\(t.id)\(t.n)") }.onMove { wave = wave }"#;
        let (mut rows, _) = page(&format!(
            "state wave = 0\nstate tabs = [[\"id\": \"a\", \"n\": 0], [\"id\": \"b\", \"n\": 0], [\"id\": \"c\", \"n\": 0]]\n{}",
            contained(loops, lazy)
        ));
        shown(&mut rows);
        assert!(rows.edit("tabs", &[Edit::Patch("0_b".into(), Data::record([("n", 7.into())]))]));
        rows.move_row(rows.list(), 0, 2, false);
        rows.change([("wave", 1.into())]);
        assert_eq!(shown(&mut rows), ["a0", "b7", "c0"], "lazy {lazy}");
        assert_eq!(rows.keys(rows.list()), texts(&["1_a", "1_b", "1_c"]), "lazy {lazy}");
        if lazy {
            assert_eq!(rows.all_keys(rows.list()), texts(&["1_a", "1_b", "1_c"]));
        }
    }
}

#[test]
fn a_row_that_keeps_its_key_takes_the_new_height() {
    let (mut rows, list) = page(
        r#"
        state wave = 0
        ScrollView { List { for i in range(3) key i == 0 ? "first\(wave)" : str(i) { Text("\(i)") }.rowHeight(20 + wave * 10) } }
        "#,
    );
    rows.show(list, 0..3);
    let before = rows.names(rows.list());
    rows.change([("wave", 1.into())]);
    assert_eq!(heights(&mut rows), [30.; 3]);
    rows.show(rows.list(), 0..3);
    let after = rows.names(rows.list());
    assert_ne!(after[0], before[0]);
    assert_eq!(after[1..], before[1..]);
}

#[test]
fn replaced_rows_follow_a_state_the_old_rows_did_not_read() {
    for lazy in [false, true] {
        let loops = r#"for i in range(2) key "\(wave)_\(i)" { if wave == 1 { Text(note + str(i)) } else { Rect() } }"#;
        let (mut rows, _) = page(&format!("state wave = 0\nstate note = \"a\"\n{}", contained(loops, lazy)));
        shown(&mut rows);
        rows.change([("wave", 1.into())]);
        assert_eq!(shown(&mut rows), ["a0", "a1"], "lazy {lazy}");
        rows.change([("note", "b".into())]);
        assert_eq!(rows.texts(rows.list()), ["b0", "b1"], "lazy {lazy}");
    }
}

fn folders(order: &str) -> Data {
    Data::List(order.chars().map(|id| Data::record([("id", id.to_string().as_str().into()), ("n", 0.into())])).collect())
}

fn folder_list(lazy: bool) -> Rows {
    let loops = "for i in range(count(folders)) key folders[i].id { Text(folders[i].id + str(folders[i].n)) }.onMove { log = from }";
    let source = format!("state folders = []\nstate log = 0\n{}", contained(loops, lazy));
    Rows::open(compiled(&source), &[("folders", folders("abcdefgh"))])
}

fn initials(rows: &mut Rows) -> String {
    shown(rows).iter().map(|text| &text[..1]).collect()
}

#[test]
fn a_move_of_rows_that_left_the_screen_is_not_applied_twice() {
    let mut rows = folder_list(true);
    rows.show(rows.list(), 0..8);
    rows.move_row(rows.list(), 0, 2, false);
    for row in 0..4 {
        rows.release(rows.list(), row);
    }
    assert_eq!(rows.built(rows.list()), [4, 5, 6, 7]);
    rows.change([("folders", folders("bcadefgh"))]);
    assert!(!rows.is_ordered(rows.list()));
    assert_eq!(initials(&mut rows), "bcadefgh");
    rows.move_row(rows.list(), 0, 2, false);
    for row in 0..8 {
        rows.release(rows.list(), row);
    }
    assert!(rows.built(rows.list()).is_empty());
    rows.change([("folders", folders("cabdefgh"))]);
    assert_eq!(initials(&mut rows), "cabdefgh");
}

#[test]
fn a_moved_order_stays_while_the_records_keep_their_keys() {
    for lazy in [false, true] {
        let mut rows = folder_list(lazy);
        shown(&mut rows);
        rows.move_row(rows.list(), 0, 2, false);
        shown(&mut rows);
        let before = rows.names(rows.list());
        let Data::List(mut items) = folders("abcdefgh") else { panic!() };
        items[1] = Data::record([("id", "b".into()), ("n", 5.into())]);
        rows.change([("folders", Data::List(items))]);
        assert_eq!(initials(&mut rows), "bcadefgh", "lazy {lazy}");
        assert_eq!(rows.texts(rows.list())[0], "b5", "lazy {lazy}");
        assert_eq!(rows.names(rows.list()), before, "lazy {lazy}");
    }
}

#[test]
fn a_refresh_during_a_drag_keeps_the_order_of_rows_keyed_by_their_number() {
    for held in [false, true] {
        let (mut rows, _) = page(
            r#"
            state tabs = ["a", "b", "c"]
            VStack { for t, i in tabs key i { Text(t + str(i)) }.onMove { tabs = [tabs[1], tabs[2], tabs[0]] } }
            "#,
        );
        rows.move_row(rows.list(), 0, 2, held);
        let before = rows.names(rows.list());
        let places = [0, 1, 2].map(Data::Int);
        assert_eq!(rows.keys(rows.list()), places, "held {held}");
        assert_eq!(rows.texts(rows.list()), ["b0", "c1", "a2"], "held {held}");
        rows.refresh();
        assert_eq!(rows.keys(rows.list()), places, "held {held}");
        assert_eq!(rows.texts(rows.list()), ["b0", "c1", "a2"], "held {held}");
        assert_eq!(rows.names(rows.list()), before, "held {held}");
        let list = rows.id(rows.list());
        rows.session.release_display_order(list);
        rows.drop_row(rows.list(), 0, 2);
        rows.flush();
        assert_eq!(rows.texts(rows.list()), ["b0", "c1", "a2"], "held {held}");
        assert!(!rows.is_ordered(rows.list()), "held {held}");
    }
}

#[test]
fn new_keys_of_an_untrusted_list_fit_the_element_limit() {
    for key in [r"\(wave)_\(i)", r"\(i < 30 ? 0 : wave)_\(i)", r"\(wave)_\(59 - i)"] {
        let source = format!(r#"
            state wave = 0
            VStack {{ for i in range(60) key "{key}" {{ HStack {{ Text("\(wave):\(i)") }} }} }}
        "#);
        let mut rows = Rows::limited(&source, 200).unwrap();
        assert!(Rows::limited(&source, 181).is_none());
        for wave in 1..=5 {
            rows.change([("wave", wave.into())]);
            let expected: Vec<_> = (0..60).map(|i| format!("{wave}:{i}")).collect();
            assert_eq!(rows.texts(rows.list()), expected, "{key}");
        }
        assert_eq!(rows.session.instances().len(), 182, "{key}");
    }
}

#[test]
fn rows_matched_by_key_stay_when_the_element_limit_is_near() {
    let source = r#"
        state shift = 0
        VStack { for i in range(60) key i + shift { HStack { Text("\(i)") } } }
    "#;
    let mut rows = Rows::limited(source, 200).unwrap();
    let expected: Vec<_> = (0..60).map(|i| i.to_string()).collect();
    let before = rows.names(rows.list());
    rows.change([("shift", 20.into())]);
    assert_eq!(rows.texts(rows.list()), expected);
    assert_eq!(rows.names(rows.list())[..40], before[20..]);
    rows.change([("shift", 0.into())]);
    assert_eq!(rows.texts(rows.list()), expected);
    assert_eq!(rows.names(rows.list())[20..], before[20..]);
}

#[test]
fn grid_rows_and_pinned_headers_follow_their_keys() {
    let mut rows = Rows::new(
        r#"
        state wave = 0
        ScrollView { LazyGrid(columns: 3) { for i in range(9) key "\(wave)_\(i)" { Text("\(wave):\(i)") } } }
        ScrollView { List { for i in range(6) key "\(wave)_\(i)" { if i % 3 == 0 { Text("h\(wave)").sticky() } else { Text("\(wave):\(i)") } } } }
        "#,
    );
    rows.build_all();
    let before: Vec<_> = rows.all(NodeKind::ForEach).into_iter().map(|list| rows.names(list)).collect();
    assert_eq!(before.iter().map(Vec::len).collect::<Vec<_>>(), [9, 6]);
    rows.change([("wave", 1.into())]);
    rows.build_all();
    let lists = rows.all(NodeKind::ForEach);
    assert_eq!(lists.len(), 2);
    for (list, old) in lists.into_iter().zip(before) {
        let keys: Vec<Data> = (0..rows.count(list)).map(|i| format!("1_{i}").as_str().into()).collect();
        assert_eq!(rows.keys(list), keys);
        assert!(rows.texts(list).iter().all(|text| text.contains('1')));
        assert!(are_new(&old, &rows.names(list)));
    }
}
