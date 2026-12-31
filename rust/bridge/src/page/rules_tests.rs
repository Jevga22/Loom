use super::motion_tests::test_document;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use crate::{LoomPageOpening, find, free};

fn list(items: &[Vec<u8>]) -> Vec<u8> {
    [vec![6], (items.len() as u32).to_le_bytes().to_vec(), items.concat()].concat()
}

fn int(value: i64) -> Vec<u8> {
    [vec![3], value.to_le_bytes().to_vec()].concat()
}

fn text(value: &str) -> Vec<u8> {
    [vec![5], (value.len() as u32).to_le_bytes().to_vec(), value.as_bytes().to_vec()].concat()
}

extern "C" fn silent(_: u64, _: u32, _: u64, _: usize) {}

fn open(source: &str, trust: u32, set: Option<&str>) -> LoomPageOpening {
    open_document(&test_document(source), trust, set)
}

fn open_document(document: &[u8], trust: u32, set: Option<&str>) -> LoomPageOpening {
    let surface = list(&[100, 80, 0, 1, 1, 0, 0, 0].map(int));
    let mut fields = vec![surface, list(&[]), list(&[]), vec![7, 0, 0, 0, 0], vec![0], vec![2]];
    if let Some(set) = set {
        fields.extend([text("rules"), text(set)]);
    }
    let config = [b"LPI1".to_vec(), list(&fields)].concat();
    crate::loom_page_open_hosted(document.as_ptr(), document.len(), trust, config.as_ptr(), config.len(), 1, Some(silent))
}

fn refusal(opening: LoomPageOpening) -> String {
    assert_eq!(opening.answer.state, crate::REFUSED);
    assert_eq!(opening.answer.id, 0);
    let reason = find::<Vec<u8>>(opening.refusal.id).unwrap();
    assert!(free(opening.refusal.id));
    String::from_utf8(reason.to_vec()).unwrap()
}

fn opens(opening: LoomPageOpening) {
    assert_eq!(opening.answer.state, crate::DONE);
    assert_eq!(opening.refusal.id, 0);
    assert!(free(opening.answer.id));
}

#[test]
fn a_page_that_keeps_the_rules_of_its_set_opens() {
    opens(open("Text(\"a\")", 0, Some("widget")));
}

#[test]
fn a_page_that_breaks_a_rule_does_not_open_and_the_answer_names_it() {
    let source = "import events\non go() { events.send(\"x\", 1) }\nText(\"a\")";
    opens(open(source, 1, None));
    for trust in [0, 1, 2] {
        assert_eq!(refusal(open(source, trust, Some("widget"))), "unknown function events.send");
    }
}

#[test]
fn an_unknown_set_is_refused() {
    assert_eq!(refusal(open("Text(\"a\")", 0, Some("nope"))), "unknown rule set nope");
}

fn check(source: &str, set: &str) -> (u32, String) {
    let surface = list(&[100, 80, 0, 1, 1, 0, 0, 0].map(int));
    let fields = vec![surface, list(&[]), list(&[]), vec![7, 0, 0, 0, 0], vec![0], text("check"), text(set)];
    let config = [b"LPI1".to_vec(), list(&fields)].concat();
    let document = test_document(source);
    let opening = crate::loom_page_open_hosted(document.as_ptr(), document.len(), 0, config.as_ptr(), config.len(), 0, Some(silent));
    assert_eq!((opening.answer.state, opening.answer.id), (crate::REFUSED, 0));
    let text = find::<Vec<u8>>(opening.refusal.id).map(|text| String::from_utf8(text.to_vec()).unwrap());
    if text.is_some() {
        assert!(free(opening.refusal.id));
    }
    (opening.answer.reason, text.unwrap_or_default())
}

#[test]
fn a_check_answers_without_opening_the_page() {
    assert_eq!(check("Text(\"a\")", "widget"), (16, String::new()));
    let source = "import events\non go() { events.send(\"x\", 1) }\nText(\"a\")";
    assert_eq!(check(source, "widget"), (17, "unknown function events.send".into()));
    assert_eq!(check("Text(\"a\")", "nope"), (17, "unknown rule set nope".into()));
    let shaded = "VStack { Rect().shader(\"plasma\") Rect().shader(\"plasma\") Rect().shader(\"plasma\") }";
    assert_eq!(check(shaded, "overlay"), (18, "Overlays use at most 2 views with .shader".into()));
}

/// Runs on open: a call of the host, a source, a timer and calls of libraries.
const BUSY: &str = r#"import text
import time
import events
state n = 0
state now = 0 from time.now(10)
VStack {
    Rect().height(text.measure("a", 13)[1])
    Text("\(now)").onAppear { events.send("seen", 1); every(1) { n = n + 1 } }
}
"#;

#[test]
fn a_check_runs_nothing_of_the_page() {
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    extern "C" fn counted(_: u64, _: u32, _: u64, _: usize) {
        ASKED.fetch_add(1, Relaxed);
    }
    let document = test_document(BUSY);
    let open = |end: &[Vec<u8>]| {
        let surface = list(&[100, 80, 0, 1, 1, 0, 0, 0].map(int));
        let fields = [vec![surface, list(&[]), list(&[]), vec![7, 0, 0, 0, 0], vec![0]], end.to_vec()].concat();
        let config = [b"LPI1".to_vec(), list(&fields)].concat();
        let opening = crate::loom_page_open_hosted(document.as_ptr(), document.len(), 2, config.as_ptr(), config.len(), 0, Some(counted));
        if opening.answer.id != 0 {
            assert!(free(opening.answer.id));
        }
        if opening.refusal.id != 0 {
            assert!(free(opening.refusal.id));
        }
        opening.answer
    };
    for set in ["widget", "plugin", "pluginBackground", "overlay"] {
        let answer = open(&[text("check"), text(set)]);
        assert!((16..=18).contains(&answer.reason), "{set}: {}", answer.reason);
        assert_eq!(answer.id, 0, "{set}");
    }
    assert_eq!(ASKED.load(Relaxed), 0);
    open(&[]);
    assert!(ASKED.load(Relaxed) > 0, "opening the same page does ask the host");
}

#[test]
fn an_overlay_does_not_paint_its_root() {
    use loom_compiler::{NodeKind, PropKey};
    let source = r##"state on = true
VStack { if on { VStack { Text("a").background("#ff0000") }.background("#00ff00").border("#0000ff", 2).opacity(0.5) } }.background("#ffffff")"##;
    let whole = super::motion_tests::compiled(source);
    let mut inner = whole.clone();
    let at = whole.nodes.iter().position(|node| node.kind == NodeKind::Conditional).unwrap();
    let shown = whole.nodes[at].children[0] as usize;
    inner.root = at as i32;
    inner.nodes[at].children = whole.nodes[shown].children.clone();
    let painted = |document: &loom_compiler::Document, set| {
        let opening = open_document(&document.encoded().unwrap(), 0, set);
        let handle = find::<super::PageHandle>(opening.answer.id).unwrap();
        let keys: Vec<_> = {
            let live = handle.lock().unwrap();
            let document = live.as_ref().unwrap().page.session().document();
            let nodes = document.tree.nodes.iter();
            nodes.flat_map(|node| node.properties.slice(&document.tree.properties).unwrap()).map(|property| property.key).collect()
        };
        opens(opening);
        [PropKey::Background, PropKey::BorderColor, PropKey::BorderWidth, PropKey::Text, PropKey::Opacity]
            .map(|key| keys.iter().filter(|&&found| found == key as u16).count())
    };
    for document in [&whole, &inner] {
        assert_eq!(painted(document, None), [3, 1, 1, 1, 1]);
    }
    assert_eq!(painted(&whole, Some("overlay")), [2, 1, 1, 1, 1]);
    assert_eq!(painted(&inner, Some("overlay")), [2, 0, 0, 1, 1]);
}
