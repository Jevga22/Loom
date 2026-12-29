use super::{PointerPage, ask, host, int, list, motion_tests, open_hosted, read, text};
use crate::page::{observe, with_page_snapshot};
use loom_runtime::layout::tree::Kind;

fn open(source: &str, trust: u32, initial: &[Vec<u8>]) -> PointerPage {
    extern "C" fn noop(_: u64, _: u32, _: u64, _: usize) {}
    let document = motion_tests::test_document(source);
    let surface = list(&[int(0), int(0), int(0), int(1), int(1), int(0), vec![0], int(0)]);
    let config = list(&[surface, list(&[]), list(initial), vec![7, 0, 0, 0, 0], vec![0], vec![2], text("rawInputs")]);
    let packet = [b"LPI1".to_vec(), config].concat();
    let page = open_hosted(Some(&document), trust, Some(&packet), host::Asker::new(0, noop));
    assert_eq!(page.state, crate::DONE);
    let page = PointerPage(page.id);
    ask(page.0, &[text("send"), int(0), list(&[int(2), int(0)])]).unwrap();
    page
}

fn elements(page: &PointerPage) -> Vec<u8> {
    let command = list(&[text("elements"), vec![0]]);
    read(observe(page.0, Some(&[b"LPI1".to_vec(), command].concat()))).unwrap()
}

fn target<'a>(elements: &'a [u8], key: &[u8], kind: Kind) -> &'a [u8] {
    let count = u32::from_le_bytes(elements[25..29].try_into().unwrap());
    let mut tree = &elements[29..];
    for _ in 0..count {
        let flags = tree[12];
        tree = &tree[13..];
        if flags & 1 != 0 {
            tree = tree.strip_prefix(key).unwrap();
        }
    }
    for _ in 0..count {
        let node = tree[8];
        let length = u32::from_le_bytes(tree[46..50].try_into().unwrap()) as usize;
        let (body, next) = tree[50..].split_at(length);
        if node == kind as u8 {
            return body;
        }
        tree = next;
    }
    panic!("missing target")
}

#[test]
fn a_row_passed_to_an_action_stays_whole() {
    let source = r#"state rows = []
state kept = null
VStack { for r in rows key r.id { Button("Keep") { kept = r } } }"#;
    let mut row = vec![7, 3, 0, 0, 0];
    for (name, value) in [("a", 1), ("b", 2), ("id", 1)] {
        row.extend_from_slice(&text(name)[1..]);
        row.extend(int(value));
    }
    let page = open(source, 0, &[list(&[int(0), list(&[row.clone()])]), list(&[int(1), vec![0]])]);
    let tree = elements(&page);
    let action = with_page_snapshot(page.0, |snapshot| {
        let s = snapshot.session;
        let button = s.instances().iter().find(|item| item.kind == Kind::Button as u8).unwrap();
        let props = button.properties.slice(s.properties()).unwrap();
        props.iter().find(|p| p.key == 35).unwrap().action.unwrap().0
    })
    .unwrap();
    let key = int(1);
    let group = target(&tree, &key, Kind::Group);
    let button = target(&tree, &key, Kind::Button);
    let count = 2u32.to_le_bytes();
    let group_locals = group.strip_prefix(&count).unwrap();
    let record = &group_locals[..row.len()];
    assert_eq!(record, row);
    let button_locals = button.strip_prefix(&count).unwrap();
    let index = button_locals.strip_prefix(&[255, 0, 0, 0, 0]).unwrap();
    assert!(index.starts_with(&int(0)));
    let locals = list(&[record.to_vec(), index[..9].to_vec()]);
    ask(page.0, &[text("send"), int(1), list(&[int(9), int(action as usize), locals, text("")])]).unwrap();
    assert_eq!(ask(page.0, &[text("read"), int(1)]).unwrap(), row);
}

#[test]
fn a_row_can_be_built_with_three_aliases_of_a_large_list() {
    let source = r#"state big = []
VStack { for r in ["one"] key r { let a = big
let b = big
let c = big
Text(r).opacity(count(a) + count(b) + count(c)) } }"#;
    let strings: Vec<_> = (0..6).map(|i| text(&i.to_string().repeat(1_000_000))).collect();
    let page = open(source, 2, &[list(&[int(0), list(&strings)])]);
    let tree = elements(&page);
    let label = text("one");
    let body = target(&tree, &label, Kind::Text);
    let shared_list = [255, 0, 0, 0, 0];
    let mut style = vec![Kind::Text as u8, 2, 0, 0, 0];
    style.extend(0u16.to_le_bytes());
    style.extend(label);
    style.extend(22u16.to_le_bytes());
    style.extend(int(18));
    let locals = body.strip_suffix(style.as_slice()).unwrap();
    assert!(locals.ends_with(&[shared_list, shared_list].concat()));
}
