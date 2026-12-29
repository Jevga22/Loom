#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    display::{Grid, HostWallpaper},
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust},
    page::{HostPlacement, LoopPause, Page, Surface},
    session::{Event, Input, ListOp},
};

const ROWS: SlotId = SlotId(0);
const ON_TAP: u16 = 35;
const TAGS: Input<'static> = Input::List(&[Input::Text("one"), Input::Text("two")]);

#[derive(Default)]
struct Host {
    revision: Option<u64>,
    labels: Vec<String>,
}

impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
        let w = item.text.chars().count() as f64 * 7.;
        let size = if width > 0. && w > width {
            Size { width, height: 16. * (w / width).ceil() }
        } else {
            Size { width: w, height: 16. }
        };
        TextAnswer { size, reusable: true }
    }
    fn image(&mut self, _: &str) -> Size {
        Size { width: 20., height: 20. }
    }
}

fn document(state: &str, rows: &str, lazy: bool) -> Vec<u8> {
    let view = if lazy { format!("ScrollView {{ List {{ {rows} }} }}") } else { format!("VStack {{ {rows} }}") };
    let options = Options {
        trust: loom_compiler::Trust::App,
        libraries: &Libraries::standard(),
        prelude: None,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(&format!("{state}\n{view}"), &options).unwrap().document.encoded().unwrap()
}

impl Host {
    fn flush(&mut self, page: &Page<'_>) {
        let snapshot = page.snapshot().unwrap();
        let s = snapshot.session;
        if self.revision == Some(s.revision()) {
            return;
        }
        let changes = s.host_changes(self.revision);
        self.labels.resize_with(s.instances().len(), String::new);
        for (i, previous) in self.labels.iter_mut().enumerate() {
            let text = snapshot.layout.content(s, i as u32).unwrap().0;
            if let Some((indices, _)) = changes {
                assert!(*previous == text || indices.contains(&(i as u32)), "missing text update at {i}");
            }
            *previous = text;
        }
        self.revision = Some(s.revision());
    }

    fn open(&mut self, doc: &[u8], trust: Trust, rows: &[Input<'_>]) -> Box<Page<'static>> {
        Page::prepare_hosted(
            doc,
            trust,
            &[(ROWS, Input::List(rows))],
            None,
            &[],
            Default::default(),
            Surface::default(),
            None,
            vec![],
            (HostWallpaper::Plain, 0),
            true,
            false,
            false,
            LoopPause::FollowWindow,
            self,
        )
        .unwrap()
    }

    fn layout(&mut self, page: &mut Page<'_>) {
        let surface = Surface {
            viewport: Size { width: 500., height: 1000. },
            grid: Grid { factor: 1., backing: 2. },
            ..Default::default()
        };
        let placement = HostPlacement {
            curve: None,
            heights: vec![],
            holds_hidden_pages: false,
            resize: false,
            reflow: false,
            margin: 250.,
            least_pass_limit: 16384,
            measures_per_view: 64,
            fractional: false,
        };
        page.place_host_frames(self, surface, placement, &[], vec![], (false, 0, None)).unwrap();
        self.flush(page);
    }
}

fn apply(page: &mut Page<'_>, ops: &[ListOp<'_>]) {
    assert!(page.with_session(|s| s.apply_list_ops(ROWS, None, ops)).unwrap());
}

fn tap_all(host: &mut Host, page: &mut Page<'_>, secret: &str, suffixes: &[&str]) {
    let snapshot = page.snapshot().unwrap();
    let s = snapshot.session;
    let targets: Vec<_> = (0..s.instances().len())
        .filter(|&i| snapshot.layout.id(s, snapshot.layout.element(i).unwrap()).starts_with("tap"))
        .collect();
    assert_eq!(targets.len(), suffixes.len());
    for (target, suffix) in targets.into_iter().zip(suffixes) {
        page.with_session(|s| s.step(&[Event::Activate { instance: target as u32, property: ON_TAP }])).unwrap();
        host.flush(page);
        let s = page.snapshot().unwrap().session;
        let got = s.values().text(s.state()[4]).unwrap();
        assert_eq!(got, format!("{secret}{suffix}"));
    }
}

#[test]
fn actions_in_nested_rows_see_a_field_no_text_reads() {
    let state = r#"state rows = []
state tags = ["one", "two"]
state suffix = "!"
state on = true
state got = """#;
    let bodies = [
        r#"for tag in row.tags { Text(tag).id("tap-" + tag).onTap { got = row.secret + tag } }"#,
        r#"for tag in tags { Text(tag).id("tap-" + tag).onTap { got = row.secret + tag } }"#,
        r#"VStack { let shown = suffix
 Text(shown).id("tap").onTap { got = row.secret + shown } }"#,
        r#"VStack { let shown = suffix
 for tag in tags { Text(tag + shown).id("tap-" + tag).onTap { got = row.secret + tag } } }"#,
        r#"if on { Text("x").id("tap").onTap { got = row.secret } }"#,
    ];
    let row = |secret| {
        [("id", Input::Int(1)), ("title", Input::Text("Alpha")), ("secret", Input::Text(secret)), ("tags", TAGS)]
    };
    let tags: &[&str] = &["one", "two"];
    for (body, suffixes) in bodies.into_iter().zip([tags, tags, &["!"], tags, &[""]]) {
        let rows = format!("for row in rows key row.id {{ VStack {{ Text(row.title)\n {body} }} }}");
        for lazy in [false, true] {
            let doc = document(state, &rows, lazy);
            for trust in [Trust::App, Trust::Untrusted] {
                for whole in [false, true] {
                    let mut host = Host::default();
                    let mut page = host.open(&doc, trust, &[Input::Record(&row("old"))]);
                    host.layout(&mut page);
                    tap_all(&mut host, &mut page, "old", suffixes);
                    if whole {
                        page.with_session(|s| s.step(&[Event::Set(ROWS, Input::List(&[Input::Record(&row("new"))]))]))
                            .unwrap();
                    } else {
                        apply(
                            &mut page,
                            &[ListOp::Patch {
                                key: Input::Int(1),
                                fields: &[("secret", Input::Text("new"))],
                                at: Some(0),
                            }],
                        );
                    }
                    host.layout(&mut page);
                    tap_all(&mut host, &mut page, "new", suffixes);
                }
            }
        }
    }
}

fn row(id: &'static str, title: &'static str, progress: i64, playing: bool) -> [(&'static str, Input<'static>); 5] {
    [
        ("id", Input::Text(id)),
        ("title", Input::Text(title)),
        ("progress", Input::Int(progress)),
        ("playing", Input::Bool(playing)),
        ("tags", TAGS),
    ]
}

fn check(page: &Page<'_>, id: &str, title: &str, progress: i64, playing: bool, suffix: &str) {
    let snapshot = page.snapshot().unwrap();
    let s = snapshot.session;
    let text = |name: &str| {
        let [first, second] = snapshot.layout.unique_instance(s, &format!("{name}-{id}"), None).unwrap();
        assert!(second.is_none());
        first.map(|i| snapshot.layout.content(s, i).unwrap().0)
    };
    assert_eq!(text("title").unwrap(), format!("{title}{suffix}"));
    assert_eq!(text("amount").unwrap(), (progress * 2).to_string());
    assert_eq!(text("nested").unwrap(), format!("{progress},{}", progress + 1));
    assert_eq!(text("playing").is_some(), playing);
    assert!(text("whole").unwrap().contains(title));
}

#[test]
fn repeated_signatures_with_nested_bindings_and_whole_rows() {
    let body = r#"for row in rows key row.id {
    VStack {
        let detail = ["label": row.title + suffix, "amount": row.progress * 2]
        Text(detail.label).id("title-" + row.id)
        Text(str(detail.amount)).id("amount-" + row.id)
        Text(str(row)).id("whole-" + row.id)
        Text(join(map(range(2), i => str(row.progress + i)), ",")).id("nested-" + row.id)
        for tag in row.tags {
            Text(row.title + ":" + tag)
        }
        if row.playing { Text("playing").id("playing-" + row.id) }
    }
}"#;
    let a = Input::Text("a");
    let b = Input::Text("b");
    for lazy in [false, true] {
        let doc = document("state rows = []\nstate suffix = \"!\"", body, lazy);
        for trust in [Trust::App, Trust::Untrusted] {
            let mut host = Host::default();
            let mut page = host.open(
                &doc,
                trust,
                &[Input::Record(&row("a", "Alpha", 0, false)), Input::Record(&row("b", "Beta", 0, false))],
            );
            host.layout(&mut page);
            check(&page, "a", "Alpha", 0, false, "!");
            check(&page, "b", "Beta", 0, false, "!");

            apply(
                &mut page,
                &[
                    ListOp::Patch { key: a, fields: &[("progress", Input::Int(3))], at: Some(0) },
                    ListOp::Patch { key: b, fields: &[("progress", Input::Int(8))], at: Some(1) },
                ],
            );
            host.layout(&mut page);
            check(&page, "a", "Alpha", 3, false, "!");
            check(&page, "b", "Beta", 8, false, "!");

            apply(
                &mut page,
                &[
                    ListOp::Patch { key: a, fields: &[("title", Input::Text("New A"))], at: Some(0) },
                    ListOp::Patch { key: b, fields: &[("playing", Input::Bool(true))], at: Some(1) },
                ],
            );
            host.layout(&mut page);
            check(&page, "a", "New A", 3, false, "!");
            check(&page, "b", "Beta", 8, true, "!");

            apply(
                &mut page,
                &[
                    ListOp::Patch {
                        key: a,
                        fields: &[("progress", Input::Int(5)), ("playing", Input::Bool(true))],
                        at: Some(0),
                    },
                    ListOp::Patch {
                        key: b,
                        fields: &[("title", Input::Text("New B")), ("progress", Input::Int(9))],
                        at: Some(1),
                    },
                ],
            );
            host.layout(&mut page);
            check(&page, "a", "New A", 5, true, "!");
            check(&page, "b", "New B", 9, true, "!");

            page.with_session(|s| s.step(&[Event::Set(SlotId(1), Input::Text("?"))])).unwrap();
            host.layout(&mut page);
            check(&page, "a", "New A", 5, true, "?");
            check(&page, "b", "New B", 9, true, "?");

            apply(
                &mut page,
                &[ListOp::Update { key: a, record: Input::Record(&row("a", "Full", 10, false)), at: Some(0) }],
            );
            host.layout(&mut page);
            check(&page, "a", "Full", 10, false, "?");
            check(&page, "b", "New B", 9, true, "?");
        }
    }
}
