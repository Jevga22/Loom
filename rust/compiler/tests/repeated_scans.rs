#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{CompileError, ModuleSource, Options, Resolver, Trust, compile, compile_with_performance_checks};

fn list(row: &str) -> String {
    format!("ScrollView {{ List {{ for row in items key row.id {{ {row} }} }} }}")
}

fn warnings(body: &str, checks: bool, resolver: Option<Resolver<'_>>) -> Vec<CompileError> {
    let source = format!("state items = []\nstate others = []\nstate me = 1\nstate open = false\n{body}");
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let run = if checks { compile_with_performance_checks } else { compile };
    run(&source, &options)
        .unwrap_or_else(|error| panic!("{body}: {error}"))
        .warnings
        .into_iter()
        .filter(|w| w.message.contains("goes through the whole list "))
        .collect()
}

fn scans(body: &str) -> Vec<CompileError> {
    warnings(body, true, None)
}

#[test]
fn the_message_names_the_call_list_and_loop() {
    let advice = "Work it out once before that, or build a dictionary there with groupBy and look each item up in it (the troubleshooting topic, Search a list once)";
    let descriptions = |body: &str| scans(body).iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(
        descriptions(&list("Text(str(count(items, x => x.parent == row.id)))")),
        [format!("5:60: count goes through the whole list items again for every item of the loop at 5:21. {advice}")]
    );
    let body = "func own() = any(items, x => x.id == me) ? me : 0\nfunc rest() = filter(items ?? [], x => x.id != own())\nText(str(count(rest())))";
    assert_eq!(
        descriptions(body),
        [format!("6:48: own goes through the whole list items again for every item of the filter at 6:15. {advice}")]
    );
}

#[test]
fn the_message_names_the_search_not_its_surroundings() {
    let prefixes =
        |body: &str, n| scans(body).iter().map(|w| w.message.chars().take(n).collect::<String>()).collect::<Vec<_>>();
    let both = list("Text(str(sum(items, x => x.size) + count(items, x => x.on)))");
    assert_eq!(prefixes(&both, 5), ["sum g", "count"]);
    let total = "func total() = sum(items, x => x.size)\n".to_owned() + &list("Text(str(total()))");
    assert_eq!(prefixes(&total, 6), ["total "]);
}

#[test]
fn ordinary_compilation_skips_repeated_searches() {
    assert!(warnings(&list("Text(str(sum(items, x => x.size)))"), false, None).is_empty());
}

#[test]
fn warnings_follow_document_order_past_a_recursive_function() {
    let row = "for row in items key row.id { Text(str(sum(items, x => x.size))) }";
    let body = format!(
        "func up(id) = id == nil ? 0 : 1 + up(first(items, x => x.id == id).parent)\nVStack {{ {row}\nRows() }}\ncomponent Rows() {{ VStack {{ {row} }} }}"
    );
    assert_eq!(scans(&body).iter().map(|w| w.line).collect::<Vec<_>>(), [6, 8]);
}

#[test]
fn searches_in_app_documents_point_to_the_repeated_call() {
    let sender = "state account = [\"senders\": []]\nstate chosen = nil\nfunc senderId() = chosen ?? find(account.senders, p => p.current)?.id ?? 0\n";
    let positions = |body: &str| scans(body).iter().map(|w| (w.line, w.column)).collect::<Vec<_>>();
    let ordered = "VStack { let ordered = filter(account.senders, p => p.id == senderId()) + filter(account.senders, p => p.id != senderId())\nText(str(count(ordered))) }";
    let find = "VStack { let sender = find(account.senders, p => p.id == senderId())\nText(sender.name) }";
    assert_eq!(positions(&format!("{sender}{ordered}")), [(8, 61), (8, 112)]);
    assert_eq!(positions(&format!("{sender}{find}")), [(8, 58)]);
    let visible = "func visible() = filter(items ?? [], x => !x.gone)\nVStack { for link, i in visible() key link.id { Text(link.name)\nif i < count(visible()) - 1 { Divider() } } }";
    assert_eq!(positions(visible), [(7, 14)]);
    let rights = "state info = [\"mask\": []]\nfunc rights() = filter(info.mask, r => r != me)\nfunc canTransfer() = all(info.mask, r => contains(rights(), r))\nText(str(canTransfer()))";
    assert_eq!(positions(rights), [(7, 51)]);
}

#[test]
fn branching_and_recursive_calls_are_bounded_and_warnings_stop_at_one_hundred() {
    fn chain(first: &str, step: impl Fn(usize) -> String) -> String {
        let mut body = format!("func f0(a) = {first}\n");
        for i in (1..60).rev() {
            body += &format!("func f{i}(a) = {}\n", step(i - 1));
        }
        body + &list("Text(str(f59(row)))")
    }

    scans(&chain("sum(items, x => x.size + count(a))", |i| format!("f{i}(a) + f{i}([a])")));
    scans(&chain("filter(items, x => x.on)", |i| format!("filter(f{i}(a), x => count(f{i}(x)) > 0)")));
    let mutual = "func odd(a) = sum(items, x => even(x)) + even(a)\nfunc even(a) = sum(items, x => odd(x)) + odd(a)\n";
    scans(&(mutual.to_owned() + &list("Text(str(odd(row)))")));
    let mut body = String::from("VStack { ");
    for i in 0..500 {
        body += &format!("for row in items key row.id {{ Text(str(sum(items, x => x.size + {i}))) }}\n");
    }
    assert_eq!(scans(&(body + " }")).len(), 100);
}

#[test]
fn a_path_doubling_at_each_call_is_dropped() {
    let mut body = String::from("func f0(a) = a.x\n");
    for i in 1..48 {
        let previous = i - 1;
        body += &format!("func f{i}(a) = f{previous}(f{previous}(a))\n");
    }
    body += "VStack { Text(str(count(f47(items), x => x.on))) }";
    assert!(scans(&body).is_empty());
}

#[test]
fn long_names_stay_out_of_messages() {
    let long = "n".repeat(5000);
    let path = "items".to_owned() + &".next".repeat(60);
    let count = |items: &str| {
        format!(
            "ScrollView {{ List {{ for row in {items} key row.id {{ Text(str(count({items}, x => x.parent == row.id))) }} }} }}"
        )
    };
    let cases = [
        format!("state {long} = []\n{}", count(&long)),
        format!(
            "ScrollView {{ List {{ for {long} in items key {long}.id {{ Text(str(count(items, x => x.parent == {long}.id))) }} }} }}"
        ),
        format!("func {long}() = map(items, x => sum(items, y => y.size))\nVStack {{ Text(str(count({long}()))) }}"),
        count(&path),
        format!("func {long}() = sum(items, x => x.size)\n{}", list(&format!("Text(str({long}()))"))),
    ];
    let counts = cases.map(|body| {
        let warnings = scans(&body);
        assert!(warnings.iter().all(|w| w.message.len() < 700));
        warnings.len()
    });
    assert_eq!(counts, [0, 1, 1, 0, 0]);
}

#[test]
fn a_component_shown_twice_is_reported_once() {
    let body = "component Rows() { List { for row in items key row.id { Text(str(sum(items, x => x.size))) } } }\nVStack { ScrollView { Rows() }\nScrollView { Rows() } }";
    assert_eq!(scans(body).iter().map(|w| w.line).collect::<Vec<_>>(), [5]);
}

#[test]
fn imported_modules_are_not_reviewed() {
    let resolve = |path: &str, _: Option<&str>| {
        Ok(ModuleSource {
            id: path.to_owned(),
            text: "component Rows(all) { List { for row in all key row.id { Text(str(sum(all, x => x.size))) } } }\nfunc total(all) = sum(all, x => x.size)".into(),
        })
    };
    let body = "import \"./rows.loom\"\nScrollView { Rows(all: items)\nList { for row in items key row.id { Text(str(total(items))) } } }";
    assert!(warnings(body, true, Some(&resolve)).is_empty());
}
