use super::{
    Record, Screen, ask, commands, host, int, list, num, open_hosted, record, test_document, text, with_page_snapshot,
};
use loom_compiler::PropKey;
use loom_runtime::{model::Value, session::Input};

const ROWS: &str = r#"state data = ["rows": [], "separator": "separator", "width": 380]
state other = 0

func ink(kind) = kind + "." + data.separator

VStack(spacing: 0) {
    for r in data.rows key r.id {
        ZStack(alignment: .topLeading) {
            Text(r.value).frame(width: 300, height: r.height).id("text:" + r.id)
            Rect().background(data.separator).frame(width: max(0, data.width - 28), height: 1).id("line:" + r.id)
            Text(ink(r.id)).id("ink:" + r.id)
        }.frame(height: r.height).fillWidth()
    }
    Text("\(other)").id("other")
}.fillWidth()"#;

const LET: &str = r#"state model = ["title": "a", "subtitle": "b", "count": 1]

func caption(v) = "n=" + v

VStack {
    let title = model.title
    let caption = caption(model.subtitle)
    let both = model.title + "/" + model.subtitle
    Text(title).id("title")
    Text(caption).id("caption")
    Text(both).id("both")
    Text("\(model.count)").id("count")
}"#;

const TEMPLATES: &str = r#"state expanded = false
state unit = "kg"
state alternate = "lb"
VStack {
    for i in range(80) {
        if expanded { Text(unit) }
    }
    for i in range(80) {
        if expanded {
            if i == 37 { Text(alternate).id("middle") } else { Text(unit) }
        }
    }
}"#;

fn data(count: usize, width: f64, separator: &str, changed: Option<usize>) -> Vec<u8> {
    let rows: Vec<_> = (0..count)
        .map(|i| {
            let edited = changed == Some(i);
            record(&Record::from([
                ("height", num(if edited { 70. } else { 50. })),
                ("id", text(&format!("r{i}"))),
                ("value", if edited { text("changed") } else { text(&format!("row {i}")) }),
            ]))
        })
        .collect();
    record(&Record::from([("rows", list(&rows)), ("separator", text(separator)), ("width", num(width))]))
}

fn model(title: &str, subtitle: &str, count: usize) -> Vec<u8> {
    record(&Record::from([("title", text(title)), ("subtitle", text(subtitle)), ("count", int(count))]))
}

fn open(source: &str, initial: &[Vec<u8>]) -> Screen {
    extern "C" fn noop(_: u64, _: u32, _: u64, _: usize) {}
    let doc = test_document(source);
    let config = commands(&[list(initial), record(&Record::new()), vec![0], vec![2], text("rawInputs")]);
    let opened = open_hosted(Some(&doc), 0, Some(&config), host::Asker::new(0, noop));
    assert_eq!(opened.state, crate::DONE);
    let mut screen = Screen { page: opened.id, since: Input::Null, evaluations: 0, ids: vec![], tree: vec![] };
    screen.flush();
    screen
}

fn rows(count: usize) -> Screen {
    open(ROWS, &[list(&[int(0), data(count, 380., "separator", None)])])
}

impl Screen {
    fn set_field_state(&self, name: &str, value: Vec<u8>) -> bool {
        let slot = with_page_snapshot(self.page, |s| {
            let doc = s.session.document();
            doc.slots.iter().position(|slot| doc.constants.string(slot.name) == Some(name)).unwrap()
        })
        .unwrap();
        let reply = ask(self.page, &[text("send"), int(1), list(&[int(0), int(slot), value])]).unwrap();
        let count = u32::from_le_bytes(reply[12..16].try_into().unwrap()) as usize;
        reply[16..16 + 4 * count].chunks_exact(4).any(|id| id == (slot as u32).to_le_bytes())
    }

    fn property<T>(
        &self,
        id: &str,
        key: PropKey,
        read: impl FnOnce(loom_runtime::values::Values<'_>, Value) -> T,
    ) -> Option<T> {
        with_page_snapshot(self.page, |s| {
            let session = s.session;
            let (i, item) = session.instances().iter().enumerate().find(|(_, item)| {
                let props = item.properties.slice(session.properties()).unwrap();
                props.iter().any(|p| p.key == PropKey::Id as u16 && session.values().text(p.value).unwrap() == id)
            })?;
            let mut sent = vec![];
            host::append_inspected(session, i as u32, &mut sent).unwrap();
            assert!(self.tree[i].1.ends_with(&sent), "host has stale properties for {id}");
            let props = item.properties.slice(session.properties()).unwrap();
            let property = props.iter().find(|p| p.key == key as u16).unwrap();
            Some(read(session.values(), property.value))
        })
        .unwrap()
    }

    fn label(&self, id: &str) -> String {
        self.property(id, PropKey::Text, |values, value| {
            let Value::String(name) = value else { panic!("expected text for {id}") };
            values.string(name).unwrap().to_owned()
        })
        .unwrap()
    }

    fn width(&self, id: &str) -> Option<f64> {
        self.property(id, PropKey::Width, |values, value| values.double(value).unwrap())
    }
}

#[test]
fn unchanged_fields_skip_their_readers() {
    let mut screen = rows(40);
    let before = screen.evaluations;
    screen.set_field_state("data", data(40, 300., "separator", None));
    screen.flush();
    assert_eq!(screen.evaluations - before, 40);
    assert_eq!(screen.width("line:r7"), Some(272.));
    assert_eq!(screen.label("ink:r7"), "r7.separator");
}

#[test]
fn fields_read_through_functions_update() {
    let mut screen = rows(4);
    screen.set_field_state("data", data(4, 380., "border", None));
    screen.flush();
    assert_eq!(screen.label("ink:r2"), "r2.border");
    assert_eq!(screen.width("line:r2"), Some(352.));
}

#[test]
fn fields_merge_across_sets_before_a_flush() {
    let mut screen = rows(4);
    screen.set_field_state("data", data(4, 200., "separator", None));
    screen.set_field_state("data", data(4, 200., "border", Some(1)));
    screen.flush();
    assert_eq!(screen.width("line:r0"), Some(172.));
    assert_eq!(screen.label("ink:r0"), "r0.border");
    assert_eq!(screen.label("text:r1"), "changed");
}

#[test]
fn whole_slot_replacement_still_updates() {
    let mut screen = rows(4);
    screen.set_field_state("data", record(&Record::from([("rows", list(&[])), ("width", num(100.))])));
    screen.flush();
    assert_eq!(screen.width("line:r0"), None);
    assert!(screen.set_field_state("data", data(2, 380., "x", None)));
    screen.flush();
    assert_eq!(screen.label("ink:r1"), "r1.x");
    assert!(!screen.set_field_state("data", data(2, 380., "x", None)));
}

#[test]
fn other_slots_are_unaffected() {
    let mut screen = rows(40);
    let before = screen.evaluations;
    screen.set_field_state("other", int(5));
    screen.flush();
    assert_eq!(screen.evaluations - before, 1);
    assert_eq!(screen.label("other"), "5");
}

#[test]
fn let_bindings_skip_unchanged_fields() {
    let mut screen = open(LET, &[]);
    let before = screen.evaluations;
    screen.set_field_state("model", model("a", "b", 2));
    screen.flush();
    assert_eq!(screen.evaluations - before, 1);
    assert_eq!(screen.label("count"), "2");
    screen.set_field_state("model", model("A", "b", 2));
    screen.flush();
    assert_eq!(screen.label("title"), "A");
    assert_eq!(screen.label("both"), "A/b");
    assert_eq!(screen.label("caption"), "n=b");
    screen.set_field_state("model", model("A", "c", 2));
    screen.flush();
    assert_eq!(screen.label("caption"), "n=c");
    assert_eq!(screen.label("both"), "A/c");
    assert_eq!(screen.label("title"), "A");
}

#[test]
fn let_bindings_follow_fields_merged_before_a_flush() {
    let mut screen = open(LET, &[]);
    screen.set_field_state("model", model("x", "b", 1));
    screen.set_field_state("model", model("x", "y", 1));
    screen.flush();
    assert_eq!(screen.label("title"), "x");
    assert_eq!(screen.label("caption"), "n=y");
    screen.set_field_state("model", record(&Record::from([("title", text("z"))])));
    screen.flush();
    assert_eq!(screen.label("title"), "z");
    assert_eq!(screen.label("both"), "z/");
}

#[test]
fn switching_row_templates_keeps_a_state_read_unique_to_one_row() {
    let mut screen = open(TEMPLATES, &[]);
    screen.set_field_state("expanded", vec![2]);
    screen.flush();
    assert_eq!(screen.label("middle"), "lb");
    screen.set_field_state("alternate", text("oz"));
    screen.flush();
    assert_eq!(screen.label("middle"), "oz");
}
