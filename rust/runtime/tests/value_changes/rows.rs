use super::{Input, Session, SlotId, Value, fixture, log, open, set};
use loom_runtime::session::{
    HostRows,
    Input::{Bool, Int, List, Record, Text},
    ListOp,
};

fn watched(data: &[u8]) -> Session<'_> {
    let mut page = open(data);
    page.project_changes(&[]).unwrap();
    page
}

fn flush(page: &mut Session<'_>, expected: &[Input<'_>]) {
    fn check(page: &Session<'_>, value: Value, expected: Input<'_>) {
        let values = page.values();
        match (value, expected) {
            (Value::List(range), List(items)) => {
                let list = values.list(range).unwrap();
                assert_eq!(list.len(), items.len(), "{list:?} != {items:?}");
                for (&value, &item) in list.iter().zip(items) {
                    check(page, value, item);
                }
            }
            (Value::String(id), Text(text)) => assert_eq!(values.string(id).unwrap(), text),
            (Value::Bool(a), Bool(b)) => assert_eq!(a, b),
            (Value::Int(a), Int(b)) => assert_eq!(a, b),
            _ => panic!("got {value:?}, expected {expected:?}"),
        }
    }
    page.project_changes(&[]).unwrap();
    check(page, *page.state().last().unwrap(), List(expected));
}

#[test]
fn a_lazy_row_follows_its_item_after_each_row_is_realized() {
    let data = fixture(6);
    let mut page = watched(&data);
    let list = page.instances().iter().find(|i| page.lazy_rows(i.identity).is_some()).unwrap();
    let (id, node) = (list.identity, list.node.0);
    for end in 1..=2 {
        page.project_changes(&[HostRows { node, range: 0..end, retained: vec![] }]).unwrap();
        assert_eq!(page.lazy_rows(id), Some((2, 0..end)));
        let instances = page.instances();
        let row = instances
            .iter()
            .find(|row| {
                row.row_index == Some(end - 1)
                    && row.parent.is_some_and(|parent| instances[parent as usize].identity == id)
            })
            .unwrap();
        assert_eq!(row.row_key, Some(Value::Int(i64::from(end))));
    }
    flush(&mut page, &[]);
    for _ in 0..2 {
        set(
            &mut page,
            0,
            List(&[Record(&[("id", Int(1)), ("n", Int(0))]), Record(&[("id", Int(2)), ("n", Int(5))])]),
        );
        flush(&mut page, &[List(&[Int(2), Int(0), Int(5)])]);
    }
}

#[test]
fn selection_skips_a_row_removed_before_the_flush() {
    let data = fixture(7);
    let mut page = watched(&data);
    set(&mut page, 1, List(&[Record(&[("id", Int(2)), ("user", Int(2))])]));
    set(&mut page, 0, Int(2));
    flush(&mut page, &[List(&[Int(2), Bool(true)])]);
}

fn members(page: &mut Session<'_>, first: i64, second: i64) {
    set(
        page,
        1,
        List(&[
            Record(&[("id", Int(1)), ("user", Int(first))]),
            Record(&[("id", Int(2)), ("user", Int(second))]),
        ]),
    );
}

#[test]
fn changing_both_sides_before_the_flush_keeps_the_comparison_true() {
    let data = fixture(8);
    let mut page = watched(&data);
    members(&mut page, 5, 2);
    set(&mut page, 0, Int(5));
    flush(&mut page, &[]);
    set(&mut page, 0, Int(2));
    flush(&mut page, &[List(&[Int(1), Bool(false)]), List(&[Int(2), Bool(true)])]);
}

#[test]
fn a_newly_selected_view_observes_only_later_changes() {
    let data = fixture(9);
    let mut page = watched(&data);
    members(&mut page, 1, 7);
    set(&mut page, 0, Int(2));
    flush(&mut page, &[]);
    members(&mut page, 1, 8);
    flush(&mut page, &[List(&[Text("user"), Int(2)])]);
}

#[test]
fn selection_callbacks_follow_document_order_across_separate_writes() {
    let data = fixture(10);
    let mut page = watched(&data);
    set(&mut page, 1, Int(2));
    set(&mut page, 0, Int(2));
    flush(&mut page, &["a1", "b1", "c1", "a2", "b2", "c2", "d1", "e1", "d2", "e2"].map(Text));
}

#[test]
fn list_edits_only_notify_rows_that_survive_the_batch() {
    let data = fixture(11);
    let mut page = watched(&data);
    let sent = [("status", Text("sent"))];
    let mut edit = |ops: &[ListOp<'_>], expected: &str| {
        assert!(page.apply_list_ops(SlotId(0), None, ops).unwrap());
        page.project_changes(&[]).unwrap();
        assert_eq!(log(&page), expected);
    };
    edit(
        &[
            ListOp::Insert { at: 1, record: Record(&[("id", Text("b")), ("status", Text("sending"))]) },
            ListOp::Patch { key: Text("b"), fields: &sent, at: None },
        ],
        "[]",
    );
    edit(
        &[
            ListOp::Insert { at: 2, record: Record(&[("id", Text("c")), ("status", Text("sending"))]) },
            ListOp::Remove { key: Text("a"), at: None },
        ],
        "[[b, 1, 0], [b, true]]",
    );
    edit(
        &[ListOp::Patch { key: Text("c"), fields: &sent, at: None }],
        "[[b, 1, 0], [b, true], [c, sending, sent]]",
    );
}
