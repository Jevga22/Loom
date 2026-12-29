use super::{ask, commands, host, int, list, motion_tests, open_hosted, text};
use crate::page::{queries, with_page_snapshot};
use loom_runtime::session::Input;

fn record(fields: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = vec![7];
    bytes.extend((fields.len() as u32).to_le_bytes());
    for (name, value) in fields {
        bytes.extend(&text(name)[1..]);
        bytes.extend(value);
    }
    bytes
}

fn page(source: &str, initial: &[Vec<u8>]) -> u64 {
    extern "C" fn noop(_: u64, _: u32, _: u64, _: usize) {}
    let doc = motion_tests::test_document(source);
    let config = commands(&[list(initial), record(&[]), vec![0], vec![2], text("rawInputs")]);
    let opened = open_hosted(Some(&doc), 2, Some(&config), host::Asker::new(0, noop));
    assert_eq!(opened.state, crate::DONE);
    opened.id
}

fn edit(page: u64, ops: &[Vec<u8>]) -> bool {
    let event = list(&[int(7), int(0), vec![0], vec![0], list(ops)]);
    let reply = ask(page, &[text("send"), int(1), event]).unwrap();
    let count = u32::from_le_bytes(reply[12..16].try_into().unwrap());
    assert!(count <= 1);
    if count == 1 {
        assert_eq!(reply[16..20], 0u32.to_le_bytes());
    }
    count == 1
}

fn patch(key: Vec<u8>, field: &str, value: Vec<u8>, at: Option<usize>) -> Vec<u8> {
    list(&[int(2), key, record(&[(field, value)]), at.map(int).unwrap_or(vec![0])])
}

fn flush(page: u64, since: Input<'_>) -> Input<'static> {
    let tree = queries::query(page, &[Input::Text("elements"), since]).unwrap();
    Input::Int(i64::from_le_bytes(tree[16..24].try_into().unwrap()))
}

fn labels(page: u64, since: Input<'_>, structural: bool, changed: &[&str]) -> Vec<String> {
    let tree = queries::query(page, &[Input::Text("elements"), since]).unwrap();
    if structural {
        assert_eq!(tree[24], 1, "the host must rebuild the child order");
    }
    let mut rest = tree.as_slice();
    for label in changed {
        let mut property = vec![loom_runtime::layout::tree::Kind::Text as u8];
        property.extend(1u32.to_le_bytes());
        property.extend(0u16.to_le_bytes());
        property.extend(text(label));
        let at = rest.windows(property.len()).position(|w| w == property).expect(label);
        rest = &rest[at + property.len()..];
    }
    with_page_snapshot(page, |s| {
        s.session
            .instances()
            .iter()
            .filter(|i| i.kind == loom_runtime::layout::tree::Kind::Text as u8)
            .map(|i| {
                let props = i.properties.slice(s.session.properties()).unwrap();
                let label = props.iter().find(|p| p.key == 0).unwrap();
                s.session.values().text(label.value).unwrap()
            })
            .collect()
    })
    .unwrap()
}

#[test]
fn nested_keys_across_blocks_and_rekeys() {
    let source = "state rows = []\nScrollView { List { for row in rows key row.meta.id { Text(row.title) } } }";
    let key = |i: usize| text(&format!("item-{i}-long-key"));
    let row = |i, title: &str| record(&[("meta", record(&[("id", key(i))])), ("title", text(title))]);
    for count in [1, 127, 128, 129, 383, 384, 385] {
        let mut expected: Vec<_> = (0..count).map(|i| row(i, "initial")).collect();
        let page = page(source, &[list(&[int(0), list(&expected)])]);
        flush(page, Input::Null);
        let last = count - 1;
        assert!(edit(page, &[patch(key(last), "title", text("edited"), None)]));
        expected[last] = row(last, "edited");
        flush(page, Input::Null);
        assert_eq!(ask(page, &[text("read"), int(0)]).unwrap(), list(&expected));
        let ops = [
            list(&[int(0), int(0), row(count, "initial")]),
            list(&[int(1), key(last), row(count + 1, "initial"), int(last)]),
            patch(key(count + 1), "title", text("renamed"), None),
            list(&[int(4), key(count + 1), int(0), vec![0]]),
            list(&[int(3), key(count), vec![0]]),
        ];
        assert!(edit(page, &ops));
        expected.remove(last);
        expected.insert(0, row(count + 1, "renamed"));
        flush(page, Input::Null);
        assert_eq!(ask(page, &[text("read"), int(0)]).unwrap(), list(&expected));
        assert!(!edit(page, &[list(&[int(3), key(last), vec![0]])]));
        assert!(crate::free(page));
    }
}

#[test]
fn host_edits_after_removing_a_temporary_duplicate() {
    let source = "state rows = []\nScrollView { List { for row in rows key row.id { Text(row.revision) } } }";
    let row = |i, revision| record(&[("id", int(i)), ("revision", int(revision))]);
    let mut rows: Vec<_> = (0..800).map(|i| row(i, 0)).collect();
    rows.insert(40, row(40, 0));
    let page = page(source, &[list(&[int(0), list(&rows)])]);
    let revise = |id, n| patch(int(id), "revision", int(n), None);
    assert!(edit(page, &[revise(799, 1)]));
    flush(page, Input::Null);
    assert!(edit(page, &[list(&[int(3), int(40), int(40)])]));
    assert!(edit(page, &[revise(40, 2)]));
    assert!(edit(page, &[revise(799, 3)]));
    flush(page, Input::Null);
    let expected: Vec<_> = (0..800)
        .map(|i| {
            row(
                i,
                match i {
                    40 => 2,
                    799 => 3,
                    _ => 0,
                },
            )
        })
        .collect();
    assert_eq!(ask(page, &[text("read"), int(0)]).unwrap(), list(&expected));
    assert!(crate::free(page));
}

#[test]
fn separate_host_updates_and_structural_edits_before_one_flush() {
    let page = page(
        r#"state rows = [["id": 1, "title": "one"], ["id": 2, "title": "two"], ["id": 3, "title": "three"]]
VStack { for row in rows key row.id { Text(row.title) } }"#,
        &[],
    );
    let revision = flush(page, Input::Null);
    for i in 0..384 {
        assert!(edit(
            page,
            &[patch(int(1), "title", text(&format!("one {i}")), Some(0))]
        ));
    }
    assert!(edit(page, &[list(&[int(4), int(1), int(2), int(0)])]));
    assert!(edit(page, &[list(&[int(3), int(2), int(0)])]));
    let fourth = record(&[("id", int(4)), ("title", text("four"))]);
    assert!(edit(page, &[list(&[int(0), int(0), fourth])]));
    assert!(edit(page, &[patch(int(1), "title", text("finished"), Some(2))]));
    assert_eq!(
        labels(page, revision, true, &["four", "finished"]),
        ["four", "three", "finished"]
    );
    assert!(crate::free(page));
}

#[test]
fn two_patches_follow_the_row_across_an_optional_move() {
    for container in ["VStack", "List"] {
        let source = format!(
            r#"state rows = [["id": 1, "a": "x", "b": "y"], ["id": 2, "a": "c", "b": "d"]]
{container} {{ for row in rows key row.id {{ Text(row.a) Text(row.b) }} }}"#
        );
        for moving in [false, true] {
            let page = page(&source, &[]);
            let mut revision = flush(page, Input::Null);
            let lazy = with_page_snapshot(page, |s| {
                s.session.instances().iter().find_map(|item| {
                    s.session
                        .lazy_rows(item.identity)
                        .map(|_| (item.node.0, item.identity.0))
                })
            })
            .unwrap();
            assert_eq!(lazy.is_some(), container == "List");
            if let Some((node, id)) = lazy {
                for end in 1..=2 {
                    let indices = list(&(0..end).map(int).collect::<Vec<_>>());
                    let window = list(&[int(node as usize), indices]);
                    ask(page, &[text("projectChanges"), list(&[window]), int(id as usize)]).unwrap();
                    revision = flush(page, revision);
                }
            }
            let mut ops = vec![patch(int(1), "a", text("first"), None)];
            if moving {
                ops.push(list(&[int(4), int(1), int(1), vec![0]]));
            }
            ops.push(patch(int(1), "b", text("second"), None));
            assert!(edit(page, &ops));
            assert_eq!(
                labels(page, revision, moving, &["first", "second"]),
                if moving {
                    ["c", "d", "first", "second"]
                } else {
                    ["first", "second", "c", "d"]
                },
                "{container}"
            );
            assert!(crate::free(page));
        }
    }
}

mod projection_shift;
