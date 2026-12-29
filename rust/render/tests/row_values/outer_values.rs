use crate::page::{Data, Edit, NodeKind, Random, Rows, compiled};
use std::time::Instant;

const COMPONENTS: &str = r#"
state y = 0
state items = []
state subs = []
state picked = ""
state draft = ""
func shifted(value, by) = value + by
component Badge(name) {
    let title = "badge " + name
    HStack {
        Text(title)
        if title != "badge b" { Text(name) }
    }
}
component Shift(name, by) {
    let sum = name + ":" + str(by)
    HStack { Text(sum) }
}
component Pick(name) {
    let title = "pick " + name
    HStack { Text(title); content }
}
"#;

const ROWS: [(&str, &str); 24] = [
    ("does not read it", r#"HStack { Text(item.name); Badge(name: item.name) }"#),
    ("reads it beside a component", r#"HStack { Text(item.name + str(t)); Badge(name: item.name) }"#),
    ("reads it below a component", r#"VStack { Badge(name: item.name); HStack { HStack { Text(str(t)) }; HStack { Badge(name: item.name) } } }"#),
    ("passes it to a component", r#"HStack { Badge(name: item.name); Shift(name: item.name, by: t) }"#),
    ("reads it through a function", r#"HStack { Badge(name: item.name); Text(str(shifted(item.id, t))) }"#),
    ("reads it inside a lambda", r#"HStack { Badge(name: item.name); Text(join(map(item.tags, tag => tag + str(t)), ",")) }"#),
    ("reads one field of a record", r#"HStack { Badge(name: item.name); Text(str(model.half)); Shift(name: "whole", by: model.whole) }"#),
    ("binds it again", r#"VStack { Badge(name: item.name); let next = t + item.id; Text(str(next)); Shift(name: item.name, by: next) }"#),
    ("binds it again unread", r#"VStack { let next = t + item.id; Badge(name: item.name); Shift(name: item.name, by: i) }"#),
    ("shows a branch by it", r#"VStack { Badge(name: item.name); if t > item.id { Badge(name: "over") } else { Shift(name: "under", by: t) } }"#),
    ("reads it in a closed branch", r#"VStack { Badge(name: item.name); if item.on { Shift(name: item.name, by: t) } }"#),
    ("loops without it", r#"VStack { Text(str(t)); for tag, k in item.tags { Badge(name: tag + str(k)) } }"#),
    ("reads it in an inner loop", r#"VStack { Badge(name: item.name); for tag in item.tags key tag { HStack { Badge(name: tag); Text(tag + str(t)) } } }"#),
    ("reads it two loops down", r#"VStack { for tag in item.tags { VStack { Badge(name: tag); for n in range(2) { Text(tag + str(n + t)); Badge(name: tag) } } } }"#),
    ("loops over a list made from it", r#"VStack { Badge(name: item.name); for n in range(t % 3) key n { Shift(name: item.name, by: n) } }"#),
    ("reads the state beside it", r#"VStack { Text(str(t)); HStack { Badge(name: item.name + str(y)); Text(str(y)) } }"#),
    ("shows a branch by the state beside it", r#"VStack { Text(str(t)); HStack { let next = y + item.id; if next > 5 { Badge(name: str(next)) } else { Text(item.name) } } }"#),
    ("loops over the state beside it", r#"VStack { Text(str(t)); HStack { for n in range(y % 4) key n { Badge(name: item.name + str(n)) } } }"#),
    ("reads it in an action", r#"HStack { Text(str(t)); Badge(name: item.name).onTap { picked = item.name + str(t) } }"#),
    ("reads it in an action of a component", r#"HStack { Text(str(t)); Pick(name: item.name) { Text("go").onTap { picked = item.name + str(t) + str(i) } } }"#),
    ("reads it in an action of an inner loop", r#"VStack { Text(str(t)); for tag in item.tags { HStack { let label = tag + item.name; Text(label).onTap { picked = label + str(t) } } } }"#),
    ("reads it only in an action", r#"VStack { Badge(name: item.name); HStack { let label = item.name; Text(label).onTap { picked = label + str(t) } } }"#),
    ("has a field and an action", r#"VStack { Text(str(t)); HStack { let label = item.name; TextField(text: $draft); Text(draft).onTap { picked = label + draft + str(t) } } }"#),
    ("tests it in an action", r#"VStack { Text(str(t)); HStack { let label = item.name; Text(label).onTap { if t > 1 { picked = label } else { picked = "low" + str(model.whole) } } } }"#),
];

const NESTED: [(&str, &str); 9] = [
    ("reads the item two loops down", r#"VStack { Text(str(t)); VStack { for s in LIST key s.id { HStack { for tag in s.tags key tag { Text(s.name + tag).onTap { picked = s.name + tag + str(t) } } } } } }"#),
    ("binds the item above a loop", r#"VStack { Text(str(t)); for s, k in LIST key s.id { HStack { let label = item.name + s.name; for tag in s.tags key tag { Text(label + tag).onTap { picked = label + tag + str(k) + str(t) } } } } }"#),
    ("passes the item to a component", r#"VStack { Badge(name: item.name + str(t)); for s, k in LIST key s.id { Pick(name: s.name) { Badge(name: s.name); Text("go").onTap { picked = item.name + s.name + str(k + i) + str(t) } } } }"#),
    ("shows the index", r#"VStack { Text(str(t)); for s, k in LIST key s.id { HStack { Text(s.name + str(k)); for tag in s.tags { Shift(name: tag, by: k) } } } }"#),
    ("reads the outer value in the inner list", r#"VStack { for s in LIST key s.id { VStack { let sum = t + s.id; Badge(name: s.name); for tag in s.tags key tag { Text(tag + s.name + str(sum)) } } } }"#),
    ("shows a branch by the item", r#"VStack { Text(str(t)); for s in LIST key s.id { VStack { if s.on { Badge(name: s.name) } else { for tag in s.tags { HStack { let label = s.name; Text(label + tag).onTap { picked = label + str(model.half) } } } } } } }"#),
    ("reads the state beside the item", r#"VStack { Text(str(t)); HStack { for s in LIST key s.id { HStack { let next = y + s.id; Text(str(next)); for tag in s.tags key tag { Text(tag + s.name + str(next)) } } } } }"#),
    ("loops lazily", r#"VStack { Text(str(t)); ScrollView { List { for s, k in LIST key s.id { HStack { Badge(name: s.name); for tag in s.tags key tag { Text(s.name + tag).onTap { picked = s.name + str(k) + str(t) } } } } } } }"#),
    ("reads the outer row two loops down", r#"VStack { Text(str(t)); for tag in item.tags key tag { HStack { let label = tag + item.name; Text(label).onTap { picked = label + str(i) + str(t) }; for s in LIST key s.id { Text(label + s.name) } } } }"#),
];

const LISTS: [&str; 4] = ["subs", "filter(subs, s => s.on)", "sortBy(subs, s => s.name)", "filter(subs, s => s.id > item.id)"];

fn document(body: &str, lazy: bool) -> &'static [u8] {
    let rows = format!("for item, i in items key item.id {{ {body} }}");
    let rows = if lazy { format!("ScrollView {{ List {{ {rows} }} }}") } else { rows };
    compiled(&format!(
        "{COMPONENTS}
        VStack {{
            let t = floor(y / 2)
            let model = [\"half\": floor(t / 2), \"whole\": t, \"fixed\": 1]
            Text(\"header \" + str(t))
            {rows}
        }}"
    ))
}

fn tags(names: &[&str]) -> Data {
    Data::List(names.iter().map(|&name| name.into()).collect())
}

fn item(id: i64, name: &str, on: bool, names: &[&str]) -> Data {
    Data::record([("id", id.into()), ("name", name.into()), ("on", on.into()), ("tags", tags(names))])
}

fn plain(id: i64, name: &str) -> Data {
    item(id, name, false, &["x", "y"])
}

fn lit(id: i64, name: &str) -> Data {
    item(id, name, true, &["x", "y"])
}

fn open(document: &'static [u8], state: &[(&str, Data)]) -> Rows {
    let mut rows = Rows::open(document, state);
    rows.build_all();
    rows
}

fn picks(rows: &mut Rows) -> Vec<Data> {
    let before = rows.read("picked");
    let count = rows.within(0).into_iter().filter(|&at| rows.has_tap(at)).count();
    let picks = (0..count).map(|nth| {
        rows.set("picked", "");
        let at = rows.within(0).into_iter().filter(|&at| rows.has_tap(at)).nth(nth).unwrap();
        rows.tap(at);
        rows.read("picked")
    });
    let picks = picks.collect();
    rows.set("picked", before);
    rows.flush();
    picks
}

fn check(rows: &mut Rows, document: &'static [u8], message: &str) {
    rows.build_all();
    let state = ["y", "items", "subs", "picked", "draft"].map(|name| (name, rows.read(name)));
    let mut fresh = open(document, &state);
    assert_eq!(rows.describe(), fresh.describe(), "{message}");
    assert_eq!(picks(rows), picks(&mut fresh), "{message}");
    rows.lay_out(400., 400.);
    fresh.lay_out(400., 400.);
    assert_eq!(rows.places(), fresh.places(), "{message}");
}

#[test]
fn rows_match_a_fresh_list_when_an_outer_value_changes() {
    for lazy in [false, true] {
        for (name, body) in ROWS {
            let document = document(body, lazy);
            let items = vec![plain(1, "a"), lit(2, "b"), plain(3, "c")];
            let mut rows = open(document, &[("items", items.into())]);
            for y in [2, 3, 4, 9, 0, 6] {
                rows.change([("y", y.into())]);
                check(&mut rows, document, &format!("{name}, lazy {lazy}, y {y}"));
            }
            let moved = vec![lit(3, "c"), item(1, "a", false, &["y"]), plain(4, "d"), plain(2, "b")];
            rows.change([("y", 8.into()), ("items", moved.into())]);
            check(&mut rows, document, &format!("{name}, lazy {lazy}, moved"));
            rows.set("y", 10);
            assert!(rows.edit(
                "items",
                &[
                    Edit::Patch(3.into(), Data::record([("on", false.into()), ("name", "C".into())])),
                    Edit::Insert(1, lit(5, "e")),
                    Edit::Remove(1.into()),
                ]
            ));
            rows.flush();
            check(&mut rows, document, &format!("{name}, lazy {lazy}, list operations"));
        }
    }
}

#[test]
fn rows_that_return_read_the_current_outer_value() {
    for (name, body) in ROWS {
        let document = document(body, true);
        let items: Vec<_> = (0..12).map(|i| item(i, ["a", "b", "c"][i as usize % 3], i % 2 == 0, &["x", "y"])).collect();
        let mut rows = Rows::open(document, &[("items", items.into())]);
        rows.show(rows.list(), 0..6);
        for step in 1..=6 {
            rows.release(rows.list(), step - 1);
            rows.change([("y", (i64::from(step) * 2).into())]);
            rows.build(rows.list(), step + 5);
            rows.change([("y", (i64::from(step) * 2 + 4).into())]);
            if step % 2 == 0 {
                check(&mut rows, document, &format!("{name}, step {step}"));
            }
        }
    }
}

fn any_item(random: &mut Random, id: i64, lit: impl Fn(&mut Random) -> bool) -> Data {
    let name = ["a", "b", "c"][random.below(3)];
    let on = lit(random);
    let names = random.shuffled(&["x", "y", "z"]);
    let count = random.below(4);
    item(id, name, on, &names[..count])
}

#[test]
fn random_changes_match_a_fresh_list() {
    let lit = |random: &mut Random| random.below(2) == 0;
    for lazy in [false, true] {
        for (index, (name, body)) in ROWS.into_iter().enumerate() {
            let document = document(body, lazy);
            let mut random = Random::new(index as u64 * 2 + u64::from(lazy));
            let mut next = 4;
            let items: Vec<_> = (0..4).map(|id| any_item(&mut random, id, lit)).collect();
            let mut rows = open(document, &[("items", items.into())]);
            for step in 0..40 {
                let items = rows.read("items").items().to_vec();
                if random.below(4) > 0 {
                    rows.set("y", random.below(14) as i64);
                }
                match random.below(7) {
                    0 => rows.set("items", random.shuffled(&items)),
                    1 => {
                        let at = random.below(items.len() + 1) as i64;
                        rows.edit("items", &[Edit::Insert(at, any_item(&mut random, next, lit))]);
                        next += 1;
                    }
                    2 if items.len() > 1 => {
                        rows.edit("items", &[Edit::Remove(items[random.below(items.len())].id().into())]);
                    }
                    3 if !items.is_empty() => {
                        let id = items[random.below(items.len())].id();
                        let name = ["a", "b", "c"][random.below(3)];
                        let fields = Data::record([("name", name.into()), ("on", lit(&mut random).into())]);
                        rows.edit("items", &[Edit::Patch(id.into(), fields)]);
                    }
                    4 if !items.is_empty() => {
                        let id = items[random.below(items.len())].id();
                        let first = any_item(&mut random, next, lit);
                        let same = any_item(&mut random, id, lit);
                        rows.edit("items", &[Edit::Insert(0, first), Edit::Update(id.into(), same)]);
                        next += 1;
                    }
                    5 if !items.is_empty() && lazy => {
                        let row = random.below(rows.count(rows.list()) as usize);
                        rows.release(rows.list(), row as u32);
                    }
                    _ => {}
                }
                rows.flush();
                check(&mut rows, document, &format!("{name}, lazy {lazy}, step {step}"));
            }
        }
    }
}

#[test]
fn only_bindings_reading_the_outer_value_change() {
    let body = r#"
        VStack {
            Text(str(t))
            HStack { HStack { Badge(name: item.name) } }
            for tag in item.tags { Badge(name: tag) }
            Shift(name: "read", by: t)
        }
    "#;
    for lazy in [false, true] {
        let mut rows = open(document(body, lazy), &[("items", vec![plain(1, "a"), plain(2, "b")].into())]);
        let binds = |rows: &Rows| -> Vec<usize> {
            let inside = rows.within(rows.list());
            inside.into_iter().filter(|&at| rows.kind(at) == NodeKind::Bind).collect()
        };
        let value = |rows: &Rows, bind: usize| rows.locals(rows.children(bind)[0]).last().cloned().unwrap();
        let before: Vec<_> = binds(&rows).into_iter().map(|bind| (rows.name(bind), value(&rows, bind))).collect();
        rows.change([("y", 6.into())]);
        let after = binds(&rows);
        assert_eq!((before.len(), after.len()), (8, 8));
        for (bind, (name, previous)) in after.into_iter().zip(before) {
            let reads = rows.texts(bind).iter().any(|text| text.starts_with("read:"));
            assert_eq!(rows.name(bind), name);
            assert_eq!(rows.locals(bind)[0], Data::Int(3));
            assert_eq!(value(&rows, bind) == previous, !reads, "{:?}, lazy {lazy}", rows.texts(bind));
        }
    }
}

#[test]
fn inner_list_operations_match_a_fresh_list() {
    let start = vec![lit(1, "a"), lit(2, "b"), lit(3, "c")];
    let renamed = Data::record([("name", "A".into()), ("tags", tags(&["x", "z"]))]);
    let turns = [
        ("insert and patch", [Edit::Insert(0, lit(9, "n")), Edit::Patch(1.into(), renamed)]),
        ("insert and update", [Edit::Insert(0, lit(9, "n")), Edit::Update(1.into(), lit(1, "A"))]),
        ("same key again", [Edit::Remove(1.into()), Edit::Insert(2, lit(1, "A"))]),
        ("move and patch", [Edit::Move(3.into(), 0), Edit::Patch(3.into(), Data::record([("name", "C".into())]))]),
    ];
    for (name, body) in NESTED {
        for lazy in [false, true] {
            let document = document(&body.replace("LIST", "subs"), lazy);
            for target in ["subs", "items"] {
                for (turn, edits) in &turns {
                    for outer in [false, true] {
                        let state = [("items", start.clone().into()), ("subs", start.clone().into())];
                        let mut rows = open(document, &state);
                        if outer {
                            rows.set("y", 4);
                        }
                        assert!(rows.edit(target, edits));
                        rows.flush();
                        check(&mut rows, document, &format!("{name}, lazy {lazy}, {turn} in {target}, outer change {outer}"));
                    }
                }
            }
        }
    }
}

#[test]
fn rows_with_an_action_that_reads_the_index_take_the_new_item_of_the_same_key() {
    let body = "VStack { for tag in item.tags key tag { Text(tag + item.name).onTap { picked = item.name + str(i) } } }";
    for lazy in [false, true] {
        let document = document(body, lazy);
        let items: Vec<_> = (0..8).map(|id| plain(id, "a")).collect();
        let mut rows = open(document, &[("items", items.into())]);
        assert!(rows.edit("items", &[Edit::Remove(0.into()), Edit::Insert(7, plain(0, "b"))]));
        rows.flush();
        check(&mut rows, document, &format!("lazy {lazy}"));
    }
}

fn any_edits(random: &mut Random, items: &Data, next: &mut i64) -> Vec<Edit> {
    let lit = |random: &mut Random| random.below(3) > 0;
    let mut ids: Vec<_> = items.items().iter().map(Data::id).collect();
    let mut edits = Vec::new();
    for _ in 0..=random.below(3) {
        let at = random.below(ids.len() + 1);
        if at == ids.len() || (ids.len() <= 7 && random.below(4) == 0) {
            edits.push(Edit::Insert(at as i64, any_item(random, *next, lit)));
            ids.insert(at, *next);
            *next += 1;
            continue;
        }
        let (id, to) = (ids[at], random.below(ids.len()));
        match random.below(5) {
            0 => {
                let name = ["a", "b", "c"][random.below(3)];
                let fields = Data::record([("name", name.into()), ("on", lit(random).into())]);
                edits.push(Edit::Patch(id.into(), fields));
            }
            1 => edits.push(Edit::Update(id.into(), any_item(random, id, lit))),
            2 => {
                edits.push(Edit::Move(id.into(), to as i64));
                ids.remove(at);
                ids.insert(to, id);
            }
            3 => {
                edits.extend([Edit::Remove(id.into()), Edit::Insert(to as i64, any_item(random, id, lit))]);
                ids.remove(at);
                ids.insert(to, id);
            }
            _ => {
                edits.push(Edit::Remove(id.into()));
                ids.remove(at);
            }
        }
    }
    edits
}

#[test]
fn random_changes_of_inner_and_outer_lists_match_a_fresh_list() {
    let lit = |random: &mut Random| random.below(3) > 0;
    for (index, (name, body)) in NESTED.into_iter().enumerate() {
        for (which, list) in LISTS.into_iter().enumerate() {
            for lazy in [false, true] {
                let document = document(&body.replace("LIST", list), lazy);
                let mut random = Random::new((index * 100 + which * 10) as u64 + u64::from(lazy));
                let mut next = 4;
                let mut some = |count| Data::List((0..count).map(|id| any_item(&mut random, id, lit)).collect());
                let state = [("items", some(3)), ("subs", some(4))];
                let mut rows = open(document, &state);
                for step in 0..10 {
                    if random.below(3) > 0 {
                        rows.set("y", random.below(14) as i64);
                    }
                    for name in ["subs", "items"] {
                        for _ in 0..random.below(3) {
                            let items = rows.read(name);
                            if random.below(10) == 0 {
                                rows.set(name, random.shuffled(items.items()));
                            } else {
                                let edits = any_edits(&mut random, &items, &mut next);
                                rows.edit(name, &edits);
                            }
                        }
                    }
                    if lazy && random.below(4) == 0 && rows.count(rows.list()) > 0 {
                        let row = random.below(rows.count(rows.list()) as usize);
                        rows.release(rows.list(), row as u32);
                    }
                    rows.flush();
                    check(&mut rows, document, &format!("{name}, {list}, lazy {lazy}, step {step}"));
                }
            }
        }
    }
}

#[test]
fn a_changed_environment_reaches_a_row_whose_list_changes_with_it() {
    let source = r#"
        VStack {
            let word = l10n("Word")
            for name, i in ["a", l10n("Other")] key i { HStack { Text(word); HStack { Text(l10n("Other") + name) } } }
        }
    "#;
    let mut rows = Rows::new(source);
    rows.translate(&[("Word", "word"), ("Other", "other")]);
    assert_eq!(rows.texts(0), ["word", "othera", "word", "otherother"]);
    rows.translate(&[("Word", "wort"), ("Other", "andere")]);
    assert_eq!(rows.texts(0), ["wort", "anderea", "wort", "andereandere"]);
}

#[test]
fn the_first_change_of_a_long_row_body_takes_linear_time() {
    let first_change = |count: usize| {
        let texts: Vec<_> = (0..count).map(|i| format!("Text(item.name + \"{i}\")")).collect();
        let body = format!("VStack {{ Text(str(t)); if item.on {{ {} }} }}", texts.join("\n"));
        let document = document(&body, false);
        let runs = (0..5).map(|_| {
            let mut rows = Rows::open(document, &[("items", vec![plain(1, "a")].into())]);
            let start = Instant::now();
            rows.set("y", 2);
            start.elapsed()
        });
        runs.min().unwrap().as_secs_f64()
    };
    let (short, long) = (first_change(1_000), first_change(8_000));
    assert!(long / short < 16., "{long} / {short}");
}
