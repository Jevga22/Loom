#![forbid(unsafe_code)]

use loom_compiler::{BinaryOp, Expr, Instr, NodeKind, Options, PropKey, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    identity::InstanceId,
    model::{ExprId, SlotId, Trust, Value},
    session::{
        Event, HostRows,
        Input::{self, Double, Int, List, Record, Text},
        Session, expression,
    },
};

fn compile(source: &str) -> loom_compiler::Document {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options).unwrap().document
}

fn open<'a>(bytes: &'a [u8], trust: Trust, state: &[(SlotId, Input<'_>)]) -> Session<'a> {
    if trust != Trust::App {
        return Session::open_restricted(bytes, trust, state, &[]).unwrap();
    }
    Session::open_with_state(decode(bytes, DecodeProfile::Bundled).unwrap(), trust, state).unwrap()
}

fn set(page: &mut Session<'_>, slot: u32, value: Input<'_>) {
    page.step(&[Event::Set(SlotId(slot), value)]).unwrap();
}

fn show(page: &mut Session<'_>, range: std::ops::Range<u32>) {
    let list = page.instances().iter().find(|i| page.lazy_rows(i.identity).is_some()).unwrap();
    let (id, node) = (list.identity, list.node.0);
    let rows = HostRows::sparse(node, range.clone().collect()).unwrap();
    page.project_changes(&[rows]).unwrap();
    let instances = page.instances();
    let realized = instances
        .iter()
        .filter(|row| row.parent.is_some_and(|parent| instances[parent as usize].identity == id))
        .map(|row| row.row_index.unwrap());
    assert!(realized.eq(range.clone()), "expected realized rows {range:?}");
}

fn elements(page: &Session<'_>, kind: NodeKind) -> Vec<InstanceId> {
    page.instances().iter().filter(|i| i.kind == kind as u8).map(|i| i.identity).collect()
}

fn property(page: &Session<'_>, id: InstanceId, key: PropKey) -> Value {
    let instance = page.instances().iter().find(|i| i.identity == id).unwrap();
    instance.properties.slice(page.properties()).unwrap().iter().find(|p| p.key == key as u16).unwrap().value
}

fn hidden(page: &Session<'_>, id: InstanceId) -> bool {
    let Value::Bool(value) = property(page, id, PropKey::Hidden) else {
        panic!("expected a visibility flag")
    };
    value
}

#[test]
fn one_changed_row_does_not_reevaluate_every_field_reader() {
    let source = r#"state data = ["rows": [], "separator": "separator", "width": 380]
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
    let bytes = compile(source).encoded().unwrap();
    let costs = [4, 40, 400].map(|count| {
        let ids: Vec<_> = (0..count).map(|i| format!("r{i}")).collect();
        let labels: Vec<_> = (0..count).map(|i| format!("row {i}")).collect();
        let records: Vec<_> = (0..count)
            .map(|i| [("id", Text(&ids[i])), ("value", Text(&labels[i])), ("height", Double(50.))])
            .collect();
        let mut updated = records.clone();
        let mid = count / 2;
        updated[mid][1].1 = Text("changed");
        updated[mid][2].1 = Double(70.);
        let initial: Vec<_> = records.iter().map(|r| Record(r)).collect();
        let changed: Vec<_> = updated.iter().map(|r| Record(r)).collect();
        let data = |rows| [("rows", List(rows)), ("separator", Text("separator")), ("width", Double(380.))];
        let mut page = open(&bytes, Trust::Untrusted, &[(SlotId(0), Record(&data(&initial)))]);
        let before = page.evaluations();
        set(&mut page, 0, Record(&data(&changed)));
        let cost = page.evaluations() - before;
        let text = |name: &str| {
            let id = elements(&page, NodeKind::Text)
                .into_iter()
                .find(|&id| page.values().text(property(&page, id, PropKey::Id)).unwrap() == name)
                .unwrap();
            page.values().text(property(&page, id, PropKey::Text)).unwrap()
        };
        assert_eq!(text(&format!("text:r{mid}")), "changed");
        assert_eq!(text("text:r0"), "row 0");
        cost
    });
    assert!(costs[2] <= costs[0] + 400, "{costs:?}");
    assert!(costs[2] < costs[0] + 2 * 396, "{costs:?}");
}

#[test]
fn realized_rows_register_their_own_locals() {
    let bytes = compile(
        r#"state selected = "a"
state ink = "accent"
List {
    for name in ["a", "b", "c"] key name {
        Rect().id(name).hidden(selected == name).background(ink)
    }
}"#,
    )
    .encoded()
    .unwrap();
    let mut page = open(&bytes, Trust::Untrusted, &[]);
    show(&mut page, 0..1);
    let a = elements(&page, NodeKind::Rect)[0];
    show(&mut page, 0..2);
    let b = elements(&page, NodeKind::Rect)[1];
    assert!(hidden(&page, a));
    assert!(!hidden(&page, b));
    for rect in [a, b] {
        assert_eq!(page.values().text(property(&page, rect, PropKey::Background)).unwrap(), "accent");
    }
    set(&mut page, 0, Text("b"));
    assert!(!hidden(&page, a));
    assert!(hidden(&page, b));
    show(&mut page, 0..3);
    let c = elements(&page, NodeKind::Rect)[2];
    assert!(!hidden(&page, c));
    set(&mut page, 0, Text("c"));
    assert!(!hidden(&page, b));
    assert!(hidden(&page, c));
}

const GROUPS: &str = r#"state selected = ""
state rows = []
List {
    for row in rows key row.id {
        Rect().hidden(selected == row.group)
    }
}"#;

#[test]
fn equal_int_and_double_selectors_follow_each_other() {
    let bytes = compile(GROUPS).encoded().unwrap();
    let mut page = open(&bytes, Trust::App, &[]);
    set(
        &mut page,
        1,
        List(&[
            Record(&[("id", Int(1)), ("group", Int(1))]),
            Record(&[("id", Int(2)), ("group", Double(2.))]),
        ]),
    );
    set(&mut page, 0, Double(1.));
    show(&mut page, 0..1);
    let a = elements(&page, NodeKind::Rect)[0];
    show(&mut page, 0..2);
    let b = elements(&page, NodeKind::Rect)[1];
    assert!(hidden(&page, a));
    assert!(!hidden(&page, b));
    set(&mut page, 0, Int(2));
    assert!(!hidden(&page, a));
    assert!(hidden(&page, b));
    set(&mut page, 0, Double(1.));
    assert!(hidden(&page, a));
    assert!(!hidden(&page, b));
}

#[test]
fn every_numeric_selector_matches_the_vm() {
    let big = 1i64 << 53;
    let corpus = [
        Int(0),
        Double(0.),
        Double(-0.),
        Int(1),
        Double(1.),
        Double(1.5),
        Int(-2),
        Double(-2.),
        Int(big),
        Double(big as f64),
        Int(big + 1),
        Int(i64::MIN),
        Double(i64::MIN as f64),
        Int(i64::MAX),
        Double(i64::MAX as f64),
        Double(f64::NAN),
        Double(f64::INFINITY),
        Double(f64::NEG_INFINITY),
    ];
    let records: Vec<_> =
        corpus.iter().enumerate().map(|(i, &group)| [("id", Int(i as i64)), ("group", group)]).collect();
    let groups: Vec<_> = records.iter().map(|r| Record(r)).collect();
    let mut program = compile("Spacer()");
    program.exprs = vec![Expr::new(vec![Instr::Local(0), Instr::Local(1), Instr::Binary(BinaryOp::Eq)])];
    let code = program.encoded().unwrap();
    let vm = decode(&code, DecodeProfile::Standard).unwrap();
    for lazy in [true, false] {
        for (expr, field, negated) in [
            ("selected == item", false, false),
            ("item == selected", false, false),
            ("selected != item", false, true),
            ("item != selected", false, true),
            ("selected == row.group", true, false),
            ("row.group == selected", true, false),
            ("selected != row.group", true, true),
            ("row.group != selected", true, true),
        ] {
            let container = if lazy { "List" } else { "VStack" };
            let binding = if field { "row in rows key row.id" } else { "item, i in rows key i" };
            let source = format!(
                "state selected = 0\nstate rows = []\n{container} {{ for {binding} {{ Rect().hidden({expr}) }} }}"
            );
            let bytes = compile(&source).encoded().unwrap();
            let mut page = open(&bytes, Trust::App, &[]);
            set(&mut page, 1, List(if field { &groups } else { &corpus }));
            set(&mut page, 0, Int(0));
            let rects = if lazy {
                (0..corpus.len())
                    .map(|i| {
                        show(&mut page, 0..i as u32 + 1);
                        elements(&page, NodeKind::Rect)[i]
                    })
                    .collect()
            } else {
                elements(&page, NodeKind::Rect)
            };
            assert_eq!(rects.len(), corpus.len());
            for next in corpus {
                set(&mut page, 0, next);
                for (&id, value) in rects.iter().zip(corpus) {
                    let equal = expression::evaluate(
                        &vm,
                        ExprId(0),
                        &[],
                        &[next, value],
                        Default::default(),
                        false,
                        |values, v, _| values.truth(v).unwrap(),
                    )
                    .unwrap();
                    assert_eq!(
                        hidden(&page, id),
                        if negated { !equal } else { equal },
                        "{expr} lazy={lazy} selected={next:?} row={value:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn shared_selector_keeps_remaining_and_returning_rows() {
    let bytes = compile(GROUPS).encoded().unwrap();
    let mut page = open(&bytes, Trust::App, &[]);
    let group = Text("shared");
    set(
        &mut page,
        1,
        List(&[Record(&[("id", Int(1)), ("group", group)]), Record(&[("id", Int(2)), ("group", group)])]),
    );
    show(&mut page, 0..1);
    assert_eq!(elements(&page, NodeKind::Rect).len(), 1);
    show(&mut page, 0..2);
    let second = elements(&page, NodeKind::Rect)[1];
    show(&mut page, 1..2);
    set(&mut page, 0, group);
    assert!(hidden(&page, second));
    show(&mut page, 0..0);
    show(&mut page, 0..1);
    let first = elements(&page, NodeKind::Rect)[0];
    assert!(hidden(&page, first));
    set(&mut page, 0, Text("other"));
    assert!(!hidden(&page, first));
}

#[test]
fn two_selectors_track_the_same_slot_after_a_parent_change() {
    let bytes = compile(
        r#"state selected = 0
state rows = []
VStack {
    for row in rows key row.id { Rect().hidden(selected == row.id).disabled(selected == row.parent) }
}"#,
    )
    .encoded()
    .unwrap();
    let mut page = open(&bytes, Trust::App, &[]);
    for parent in [10, 11] {
        set(&mut page, 1, List(&[Record(&[("id", Int(1)), ("parent", Int(parent))])]));
    }
    let rect = elements(&page, NodeKind::Rect)[0];
    for (selected, hide, disable) in
        [(1, true, false), (11, false, true), (10, false, false), (1, true, false)]
    {
        set(&mut page, 0, Int(selected));
        assert_eq!(hidden(&page, rect), hide);
        assert_eq!(property(&page, rect, PropKey::Disabled), Value::Bool(disable));
    }
}

#[test]
fn ternary_selectors_bound_work_unless_a_branch_reads_the_slot() {
    let bytes = compile(
        r#"state pressed = -1
state items = []
ScrollView {
    List {
        for it in items key it.id {
            Rect().scale(pressed == it.id ? 1.3 : 1)
        }
    }
}"#,
    )
    .encoded()
    .unwrap();
    let rows: Vec<_> = (0..50).map(|i| [("id", Int(i))]).collect();
    let items: Vec<_> = rows.iter().map(|r| Record(r)).collect();
    let mut page = open(&bytes, Trust::App, &[(SlotId(1), List(&items))]);
    for end in 1..=40 {
        show(&mut page, 0..end);
    }
    let rects = elements(&page, NodeKind::Rect);
    for (pressed, limit, other) in [(12, 10, 13), (25, 12, 12)] {
        let before = page.evaluations();
        set(&mut page, 0, Int(pressed));
        let work = page.evaluations() - before;
        assert!(work < limit, "{pressed} took {work} evaluations");
        assert_eq!(property(&page, rects[pressed as usize], PropKey::Scale), Value::Double(1.3));
        assert_eq!(property(&page, rects[other], PropKey::Scale), Value::Int(1));
    }
    let bytes = compile(
        r#"state pressed = 0
state items = []
List {
    for it in items key it.id {
        Text("\(pressed == it.id ? 99 : pressed)")
    }
}"#,
    )
    .encoded()
    .unwrap();
    let items = [Record(&[("id", Int(1))]), Record(&[("id", Int(2))])];
    let mut page = open(&bytes, Trust::App, &[(SlotId(1), List(&items))]);
    show(&mut page, 0..1);
    show(&mut page, 0..2);
    set(&mut page, 0, Int(5));
    let texts = elements(&page, NodeKind::Text);
    assert_eq!(texts.len(), 2);
    for text in texts {
        assert_eq!(page.values().text(property(&page, text, PropKey::Text)).unwrap(), "5");
    }
}
