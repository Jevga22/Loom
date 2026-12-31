use super::{
    frame::Writer,
    library,
    motion_tests::test_document,
    sticky_neighbour::{Headers, Screen},
};
use loom_runtime::{
    identity::InstanceId,
    model::{SlotId, Trust},
    session::{Input, ListOp},
};

const ROWS: SlotId = SlotId(0);

type Row<'a> = Vec<(&'static str, Input<'a>)>;

fn records<'a>(rows: &'a [Row<'a>]) -> Vec<Input<'a>> {
    rows.iter().map(|row| Input::Record(row)).collect()
}

fn list(source: &str, rows: &[Input<'_>]) -> Screen {
    let mut view = Screen::host(&test_document(source), Trust::App, &[(ROWS, Input::List(rows))]);
    view.layout();
    view
}

impl Screen {
    fn edit(&mut self, ops: &[ListOp<'_>]) {
        assert!(self.0.page.with_session(|session| session.apply_list_ops(ROWS, None, ops)).unwrap());
    }

    fn drag(&mut self, from: i64, to: i64) {
        let list = Input::Int(self.list().0 as i64);
        let query = [Input::Text("moveDisplayRow"), list, Input::Int(from), Input::Int(to), Input::Bool(false)];
        assert_eq!(self.ask(&query)[0], 1);
    }

    fn heights(&mut self) -> Vec<f64> {
        let list = self.list();
        self.0.page.host_row_facts(list).unwrap().heights.clone()
    }

    fn row(&self, index: u32) -> InstanceId {
        let (list, session) = (self.list(), self.0.page.session());
        let parent = session.instances().iter().position(|item| item.identity == list).map(|at| at as u32);
        session.instances().iter().find(|item| item.parent == parent && item.row_index == Some(index)).unwrap().identity
    }

    fn words(&self, name: &str) -> String {
        let session = self.0.page.session();
        let item = &session.instances()[self.0.page.named_instance(name).unwrap() as usize];
        let text = item.properties.slice(session.properties()).unwrap().iter().find(|prop| prop.key == 0).unwrap();
        session.values().text(text.value).unwrap()
    }

    fn holds(&self, rows: &[Input<'_>]) {
        let session = self.0.page.session();
        let [mut held, mut expected] = [(); 2].map(|()| Writer(Vec::new()));
        held.value(session.values(), session.state()[0], 0).unwrap();
        library::input(&mut expected, Input::List(rows)).unwrap();
        assert_eq!(held.0, expected.0);
    }

    #[track_caller]
    fn check(&mut self, sticky: &[usize], sections: &[usize], fixed: bool) {
        assert_eq!(self.current(), Headers { sticky: sticky.to_vec(), sections: sections.to_vec(), fixed });
    }
}

fn every(step: usize, count: usize) -> Vec<usize> {
    (0..count).step_by(step).collect()
}

#[test]
fn a_transparent_group_uses_the_header_condition_of_its_child() {
    let document = test_document(r#"
        state rows = [["id": 0, "header": false, "h": 40], ["id": 1, "header": true, "h": 40]]
        List {
            for r in rows key r.id {
                Group { Text(str(r.id)).sticky(r.header) }.sticky(r.h)
            }.rowHeight(r.h)
        }
    "#);
    let mut view = Screen::host(&document, Trust::App, &[]);
    assert_eq!(view.current().sticky, [1]);
}

#[test]
fn reordering_keeps_the_row_and_the_headers_and_heights_offscreen() {
    let ids: Vec<_> = (0..4096).map(|i| format!("item{i}")).collect();
    let rows: Vec<Row> = (0..4096).map(|i| {
        let header = if i == 3000 { Input::Text("fixed") } else { Input::Bool(i == 0 || i == 4000) };
        vec![("id", Input::Text(&ids[i])), ("h", Input::Int(40 + i as i64 % 3)), ("header", header)]
    }).collect();
    let mut view = list(r#"
        state rows = []
        ScrollView {
            List(spacing: 0) {
                for r, i in rows key r.id {
                    Text(str(i)).fillWidth().frame(height: r.h).id(r.id).sticky(r.header)
                }.rowHeight(r.h).onMove { emit("reorder", from, to) }
            }
        }.fillHeight()
    "#, &records(&rows));
    let row = view.row(2);
    let before = view.work();
    view.drag(2, 5);
    assert!(view.work() - before < 4096);
    view.layout();
    assert_eq!((view.row(5), view.words("item2").as_str()), (row, "5"));
    view.check(&[0, 3000, 4000], &[0, 3000, 4000], true);
    assert_eq!(view.heights()[3001], 41.);
    for (from, to, headers, heights) in [(3000, 4001, [0, 3999, 4001], [41., 40.]), (4001, 3000, [0, 3000, 4000], [40., 42.])] {
        view.drag(from, to);
        view.layout();
        view.check(&headers, &headers, true);
        assert_eq!([3000, 4001].map(|row| view.heights()[row]), heights);
    }
}

#[test]
fn header_and_height_reads_are_metered_for_restricted_and_profiled_pages() {
    let document = test_document(r#"
        state rows = []
        ScrollView {
            LazyGrid(columns: 3) {
                for r in rows key r.id {
                    Text(str(r.id)).section(r.header)
                }.rowHeight(r.h)
            }
        }
    "#);
    let rows: Vec<Row> = (0..80).map(|i| vec![("id", Input::Int(i)), ("h", Input::Int(32)), ("header", Input::Bool(i % 20 == 0))]).collect();
    for trust in [Trust::Untrusted, Trust::User, Trust::App] {
        for profile in [false, cfg!(feature = "language-server")] {
            let mut view = Screen::host(&document, trust, &[(ROWS, Input::List(&records(&rows)))]);
            let before = view.work();
            #[cfg(feature = "language-server")]
            let probe = profile.then(loom_runtime::probe::Probe::start);
            view.drag(20, 23);
            #[cfg(feature = "language-server")]
            drop(probe);
            let work = view.work() - before;
            if trust == Trust::App && !profile {
                assert!(work < 80, "{work}");
            } else {
                assert!(work >= 160, "{trust:?} {profile} {work}");
            }
            view.check(&[], &[0, 23, 40, 60], false);
            assert_eq!(view.heights(), [32.; 80]);
        }
    }
}

#[test]
fn header_positions_follow_a_page_of_inserts_moves_and_removes() {
    let row = |id: i64| -> Row {
        vec![("fixed", Input::Bool(id == 100)), ("header", Input::Bool(id % 4 == 0)), ("id", Input::Int(id)), ("section", Input::Bool(id % 4 == 1))]
    };
    let initial: Vec<_> = (0..80).map(row).collect();
    let mut view = list(r#"
        state rows = []
        ScrollView {
            List {
                for row in rows key row.id {
                    if row.header {
                        Text(str(row.id)).frame(height: 40).sticky(row.fixed ? "fixed" : true)
                    } else if row.section {
                        Text(str(row.id)).frame(height: 40).section()
                    } else {
                        Text(str(row.id)).frame(height: 40)
                    }
                }
            }
        }.fillHeight()
    "#, &records(&initial));
    let added: Vec<_> = (100..107).map(row).collect();
    let mut ops: Vec<_> = [2, 2, 2, 2, 6, 7, 8].into_iter().zip(&added).map(|(at, row)| ListOp::Insert { at, record: Input::Record(row) }).collect();
    ops.push(ListOp::Move { key: Input::Int(104), to: 0, from: Some(6) });
    ops.push(ListOp::Patch { key: Input::Int(102), fields: &[("header", Input::Bool(true))], at: Some(4) });
    view.edit(&ops);
    view.layout();
    let ids: Vec<_> = [104, 0, 1, 103, 102, 101, 100, 105, 106].into_iter().chain(2..80).collect();
    let places = |accepts: fn(i64) -> bool| -> Vec<_> { (0..ids.len()).filter(|&at| accepts(ids[at])).collect() };
    view.check(&places(|id| id % 4 == 0 || id == 102), &places(|id| id % 4 <= 1 || id == 102), true);
    view.edit(&[(100, 6), (101, 5), (105, 5), (102, 4), (103, 3), (106, 3), (104, 0)].map(|(id, at)| ListOp::Remove { key: Input::Int(id), at: Some(at) }));
    view.layout();
    view.holds(&records(&initial));
    view.check(&every(4, 80), &(0..80).filter(|id| id % 4 <= 1).collect::<Vec<_>>(), false);
}

#[test]
fn replacing_the_whole_list_updates_headers_outside_the_edited_span() {
    let names: Vec<_> = (0..5_000).map(|i| i.to_string()).collect();
    let row = |id: usize, header| -> Row {
        vec![("id", Input::Int(id as i64)), ("header", Input::Bool(header)), ("title", Input::Text(&names[id]))]
    };
    let mut rows: Vec<_> = (0..5_000).map(|i| row(i, i % 12 == 0)).collect();
    let mut view = list(r#"
        state rows = []
        ScrollView {
            List {
                for row in rows key row.id {
                    if row.header {
                        Text(row.title).frame(height: 40).sticky("fixed")
                    } else {
                        Text(row.title).frame(height: 40).fillWidth()
                    }
                }
            }
        }.fillHeight()
    "#, &records(&rows));
    assert_eq!(view.current().sticky, every(12, 5_000));
    rows[3][2].1 = Input::Text("changed");
    rows[40] = row(40, true);
    rows[4_800] = row(4_800, false);
    rows.remove(2_000);
    view.set(ROWS, Input::List(&records(&rows)));
    view.layout();
    let mut expected: Vec<_> = every(12, 5_000).into_iter().filter(|&at| at != 4_800).map(|at| at - usize::from(at > 2_000)).chain([40]).collect();
    expected.sort_unstable();
    view.check(&expected, &expected, true);
    let rows: Vec<_> = (0..4_999).map(|i| row(i, i % 12 == 0)).collect();
    view.set(ROWS, Input::List(&records(&rows)));
    view.layout();
    assert_eq!(view.current().sticky, every(12, 4_999));
}

#[test]
fn a_header_condition_on_the_index_uses_the_new_positions() {
    let rows: Vec<_> = (0..40).map(Input::Int).collect();
    let mut view = list(r#"
        state rows = []
        ScrollView {
            List {
                for row, index in rows key row {
                    Text(str(row)).frame(height: 40).sticky(index % 3 == 0 && row % 2 == 0)
                }
            }
        }.fillHeight()
    "#, &rows);
    assert_eq!(view.current().sticky, [0, 6, 12, 18, 24, 30, 36]);
    for (added, sticky) in [(&[41][..], [3, 9, 15, 21, 27, 33, 39]), (&[43, 44, 45], [6, 12, 18, 24, 30, 36, 42])] {
        view.edit(&added.iter().zip(0..).map(|(&id, at)| ListOp::Insert { at, record: Input::Int(id) }).collect::<Vec<_>>());
        view.layout();
        assert_eq!(view.current().sticky, sticky);
    }
}
