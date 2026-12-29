use super::super::num;
use super::{edit, flush, int, list, page, queries, record, text, with_page_snapshot};
use loom_runtime::layout::tree::Kind;
use loom_runtime::session::Input;

fn open(expression: &str, records: &[Vec<u8>]) -> u64 {
    let source = format!(
        "state rows = []\nScrollView {{ List {{ for row in {expression} key row.id {{ Text(row.id) }} }} }}"
    );
    page(&source, &[list(&[int(0), list(records)])])
}

fn element<'a>(tree: &mut &'a [u8], kind: Kind) -> &'a [u8] {
    let (parent_and_node, rest) = tree.split_at(8);
    assert_eq!(&parent_and_node[..4], &0u32.to_le_bytes());
    let (frame, rest) = rest.split_at(1 + 1 + 4 + 4 * 8);
    assert_eq!(frame[0], kind as u8);
    let (length, rest) = rest.split_at(4);
    let (body, next) = rest.split_at(u32::from_le_bytes(length.try_into().unwrap()) as usize);
    *tree = next;
    body
}

fn check(page: u64, expected: &[(usize, Vec<u8>)]) {
    let node = with_page_snapshot(page, |s| {
        s.session.instances().iter().find_map(|item| {
            let (count, range) = s.session.lazy_rows(item.identity)?;
            assert_eq!(count as usize, expected.len());
            assert!(range.is_empty());
            assert!(s.session.retained_rows(item.identity).is_none_or(|r| r.is_empty()));
            Some(item.node.0)
        })
    })
    .unwrap()
    .unwrap();
    for (i, (key, row)) in expected.iter().enumerate() {
        let bytes = queries::query(
            page,
            &[
                Input::Text("findRowTree"),
                Input::Int(node.into()),
                Input::Int(i as i64),
                Input::Null,
                Input::Int(2048),
            ],
        )
        .unwrap();
        let mut tree = bytes
            .strip_prefix(int(*key).as_slice())
            .unwrap_or_else(|| panic!("expected key {key} at row {i}"));
        let count = 2u32.to_le_bytes();
        let index = int(i);
        let group = [&count[..], row, &index, &[Kind::Group as u8], &0u32.to_le_bytes()].concat();
        assert_eq!(element(&mut tree, Kind::Group), group, "row {i}, key {key}");
        let shared_row = [255, 0, 0, 0, 0];
        let label = [
            &count[..],
            &shared_row,
            &index,
            &[Kind::Text as u8],
            &1u32.to_le_bytes(),
            &0u16.to_le_bytes(),
            &int(*key),
        ]
        .concat();
        assert_eq!(element(&mut tree, Kind::Text), label, "label at row {i}");
        assert!(tree.is_empty());
    }
}

#[test]
fn sorted_updates_preserve_ties_and_last_writes_across_flushes() {
    let large = 1i64 << 53;
    let integer = |n: i64| [&[3][..], &n.to_le_bytes()].concat();
    let cases = [
        (
            [integer(large + 1), num(large as f64), integer(large), integer(i64::MAX), num(-0.5)],
            [2, 1, 1, 3, 0],
        ),
        ([text("é"), text("b"), text("e\u{301}"), text("a"), text("z")], [3, 1, 3, 0, 2]),
    ];
    for (ranks, positions) in cases {
        let mut keys: Vec<_> = (0..180).map(|i| i % ranks.len()).collect();
        let mut records: Vec<_> = keys
            .iter()
            .enumerate()
            .map(|(i, &rank)| record(&[("id", int(i)), ("rank", ranks[rank].clone())]))
            .collect();
        let page = open("sortBy(rows, r => r.rank)", &records);
        let mut revision = flush(page, Input::Null);
        for count in [1, 96, 96, 1] {
            for pass in 1..=2 {
                let ops: Vec<_> = (0..count)
                    .map(|i| {
                        let at = i * 7 % records.len();
                        keys[at] = (at + pass + count) % ranks.len();
                        records[at] = record(&[
                            ("id", int(at)),
                            ("rank", ranks[keys[at]].clone()),
                            ("revision", int(pass)),
                        ]);
                        list(&[int(1), int(at), records[at].clone(), int(at)])
                    })
                    .collect();
                assert!(edit(page, &ops));
            }
            revision = flush(page, revision);
            let mut expected: Vec<_> = records.iter().cloned().enumerate().collect();
            expected.sort_by_key(|(i, _)| positions[keys[*i]]);
            check(page, &expected);
        }
        assert!(crate::free(page));
    }
}

#[test]
fn mixed_host_edits_keep_projected_records_in_order() {
    let row = |id| {
        record(&[("id", int(id)), ("rank", int(id % 11)), ("visible", vec![if id % 3 != 0 { 2 } else { 1 }])])
    };
    for (filtered, expression) in
        [(true, "filter(rows, r => r.visible)"), (false, "sortBy(rows, r => r.rank)")]
    {
        let mut ids: Vec<_> = (0..800).collect();
        let page = open(expression, &ids.iter().copied().map(row).collect::<Vec<_>>());
        let mut revision = flush(page, Input::Null);
        let mut verify = |ids: &[usize]| {
            revision = flush(page, revision);
            let mut expected = ids.to_vec();
            if filtered {
                expected.retain(|id| id % 3 != 0);
            } else {
                expected.sort_by_key(|id| id % 11);
            }
            check(page, &expected.into_iter().map(|id| (id, row(id))).collect::<Vec<_>>());
        };
        assert!(edit(page, &[list(&[int(0), int(800), row(801)])]));
        ids.push(801);
        verify(&ids);
        for reversed in [false, true] {
            let index = |i| if reversed { 20 - i } else { i };
            let inserts: Vec<_> = (0..21)
                .map(|i| list(&[int(0), int(if reversed { 20 } else { 20 + i }), row(900 + index(i))]))
                .collect();
            assert!(edit(page, &inserts));
            ids.splice(20..20, 900..921);
            verify(&ids);
            let removals: Vec<_> = (0..21)
                .map(|i| list(&[int(3), int(900 + index(i)), int(if reversed { 20 + index(i) } else { 20 })]))
                .collect();
            assert!(edit(page, &removals));
            ids.drain(20..41);
            verify(&ids);
        }
        assert!(edit(
            page,
            &[
                list(&[int(3), int(801), int(800)]),
                list(&[int(0), int(786), row(802)]),
                list(&[int(4), int(0), int(600), int(0)]),
                list(&[int(4), int(799), int(2), vec![0]]),
            ]
        ));
        ids.pop();
        ids.insert(786, 802);
        let first = ids.remove(0);
        ids.insert(600, first);
        let last = ids.pop().unwrap();
        ids.insert(2, last);
        verify(&ids);
        assert!(crate::free(page));
    }
}
