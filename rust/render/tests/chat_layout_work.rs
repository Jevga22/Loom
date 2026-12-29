#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    display::{Grid, HostWallpaper},
    identity::InstanceId,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
        tree::Kind,
    },
    model::{SlotId, Trust, Value},
    page::{HostPlacement, Page, Surface},
    session::{EvaluatedProperty, Event, HostRows, Input, Session},
};
use std::collections::HashMap;

const HEIGHT: f64 = 800.;

fn font_size(s: &Session<'_>, props: &[EvaluatedProperty]) -> f64 {
    props.iter().rev().find(|p| p.key == 25).and_then(|p| s.values().double(p.value)).unwrap_or(13.)
}

#[derive(Default)]
struct Words {
    calls: usize,
    breaks: HashMap<InstanceId, bool>,
}
impl AccessHost for Words {}
impl TextHost for Words {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        unreachable!()
    }

    fn image(&mut self, _: &str) -> Size {
        Size { width: 20., height: 20. }
    }

    fn page_text(
        &mut self,
        item: TextItem<'_>,
        width: f64,
        s: &Session<'_>,
        props: &[EvaluatedProperty],
        _: Value,
        _: Option<bool>,
    ) -> TextAnswer {
        self.calls += 1;
        let font = font_size(s, props);
        let advance = (font / 2.).ceil();
        let measure = |limit: f64| {
            let (mut lines, mut line, mut widest) = (1, 0_f64, 0_f64);
            for word in item.text.split(' ').filter(|w| !w.is_empty()) {
                let w = word.chars().count() as f64 * advance;
                if line == 0. {
                    line = w;
                } else if line + advance + w <= limit {
                    line += advance + w;
                } else {
                    widest = widest.max(line);
                    if item.line_limit > 0 && lines >= item.line_limit {
                        line = 0.;
                        break;
                    }
                    lines += 1;
                    line = w;
                }
            }
            Size { width: widest.max(line).min(limit).ceil(), height: lines as f64 * (font + 4.) }
        };
        self.breaks.insert(s.instances()[item.instance as usize].identity, measure(f64::INFINITY).width > width);
        TextAnswer { size: measure(width), reusable: true }
    }

    fn text_broke(&mut self, id: InstanceId) -> Option<bool> {
        self.breaks.get(&id).copied()
    }

    fn text_baseline(&mut self, s: &Session<'_>, index: u32) -> Option<f64> {
        let item = &s.instances()[index as usize];
        if item.kind != Kind::Text as u8 {
            return None;
        }
        Some(font_size(s, item.properties.slice(s.properties())?) + 1.)
    }
}

#[derive(Debug, PartialEq)]
struct Work {
    measured: usize,
    texts: usize,
    placed: usize,
    arranged: usize,
    realized: usize,
}

struct Run {
    page: Box<Page<'static>>,
    host: Words,
    realized: usize,
    width: f64,
    live: bool,
}

impl Run {
    fn open(source: &str, state: &[(SlotId, Input<'_>)]) -> Self {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let bytes = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
        let mut host = Words::default();
        let page = Page::prepare_hosted(
            &bytes,
            Trust::App,
            state,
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
            Default::default(),
            &mut host,
        )
        .unwrap();
        let mut run = Self { page, host, realized: 0, width: 400., live: false };
        run.layout();
        run
    }

    fn place(&mut self) {
        let surface = Surface {
            viewport: Size { width: self.width, height: HEIGHT },
            grid: Grid { factor: 1., backing: 2. },
            ..Default::default()
        };
        let options = HostPlacement {
            curve: None,
            heights: vec![],
            holds_hidden_pages: false,
            resize: self.live,
            reflow: false,
            margin: 250.,
            least_pass_limit: 16384,
            measures_per_view: 64,
            fractional: false,
        };
        let s = self.page.session();
        let rows = s
            .instances()
            .iter()
            .filter_map(|i| {
                let (_, range) = s.lazy_rows(i.identity)?;
                Some(HostRows {
                    node: i.node.0,
                    range,
                    retained: s.retained_rows(i.identity).unwrap_or_default().to_vec(),
                })
            })
            .collect();
        self.page.set_host_rows(rows);
        self.page.place_host_frames(&mut self.host, surface, options, &[], vec![], (false, 0, None)).unwrap();
    }

    fn realize_window(&mut self) -> bool {
        let s = self.page.session();
        let Some((at, list)) = s.instances().iter().enumerate().find(|(_, i)| s.lazy_rows(i.identity).is_some())
        else {
            return false;
        };
        let id = list.identity;
        let node = list.node.0;
        let (count, range) = s.lazy_rows(id).unwrap();
        let mut built: Vec<_> = range.chain(s.retained_rows(id).unwrap_or_default().iter().copied()).collect();
        let layout = self.page.snapshot().unwrap().layout;
        let rows = layout.layout.tree.rows(layout.element(at).unwrap());
        if count == 0 || rows.offsets.len() != count as usize {
            return false;
        }
        let end = if built.is_empty() { 1 } else { rows.offsets.partition_point(|&y| y <= 2. * HEIGHT) as u32 };
        let before = built.len();
        for i in 0..end {
            if !built.contains(&i) {
                built.push(i);
                self.page.project_changes(vec![HostRows::sparse(node, built.clone()).unwrap()], Some(id)).unwrap();
                let instances = self.page.session().instances();
                assert!(instances.iter().any(|item| item.row_index == Some(i)
                    && item.parent.is_some_and(|parent| instances[parent as usize].identity == id)));
                self.realized += 1;
            }
        }
        built.len() != before
    }

    fn layout(&mut self) {
        self.place();
        for _ in 0..16 {
            if !self.realize_window() {
                break;
            }
            self.place();
        }
    }

    fn counts(&self) -> Work {
        let engine = &self.page.snapshot().unwrap().layout.layout;
        Work {
            measured: engine.measure_count,
            texts: self.host.calls,
            placed: engine.place_count,
            arranged: engine.arrange_count,
            realized: self.realized,
        }
    }

    fn work(&mut self, events: impl IntoIterator<Item = impl FnOnce(&mut Self)>) -> Work {
        let before = self.counts();
        for event in events {
            event(self);
            self.layout();
        }
        let after = self.counts();
        Work {
            measured: after.measured - before.measured,
            texts: after.texts - before.texts,
            placed: after.placed - before.placed,
            arranged: after.arranged - before.arranged,
            realized: after.realized - before.realized,
        }
    }

    fn resizes(&mut self) -> Work {
        self.work((0..40).map(|i| move |p: &mut Self| p.width = (300 + i * 37 % 390) as f64))
    }
}

fn chats(count: usize, listed: bool) -> Run {
    let row = r#"HStack(spacing: 10) {
    ZStack {
        Circle().frame(width: 54, height: 54)
        Text(c.initials).fontSize(20)
    }
    VStack(spacing: 2, align: .leading) {
        HStack {
            Text(c.name).lineLimit(1)
            Spacer()
            Text(c.time)
        }
        HStack {
            Text(c.text).lineLimit(2)
            Spacer()
            if c.unread > 0 { Text(str(c.unread)).fontSize(12).padding(horizontal: 6, vertical: 2) }
        }
    }
}
.padding(horizontal: 10, vertical: 6)"#;
    let source = if listed {
        format!("state chats = []\nList {{\n    for c in chats key c.id {{\n{row}\n    }}\n}}")
    } else {
        format!(
            "state chats = []\nScrollView {{\n    VStack {{\n        for c in chats key c.id {{\n{row}\n        }}\n    }}\n}}"
        )
    };
    let strings: Vec<_> = (0..count)
        .map(|i| {
            if i % 5 == 0 {
                ("now".to_string(), "Photo".to_string())
            } else {
                (
                    format!("12:{}", 10 + i % 50),
                    format!(
                        "See you at {} tomorrow, and bring the {} please",
                        i % 12 + 1,
                        if i % 4 == 0 { "slides" } else { "notes" }
                    ),
                )
            }
        })
        .collect();
    let records: Vec<_> = strings
        .iter()
        .enumerate()
        .map(|(i, (time, text))| {
            [
                ("id", Input::Int(i as i64)),
                ("initials", Input::Text(if i % 2 == 0 { "AB" } else { "C" })),
                ("name", Input::Text(["Anna Ivanova", "Boris Lopez", "Carla Chen", "Dmitri Ivanova"][i % 4])),
                ("time", Input::Text(time)),
                ("text", Input::Text(text)),
                ("unread", Input::Int(if i % 9 == 0 { 0 } else { (i % 4 * 3) as i64 })),
            ]
        })
        .collect();
    let rows: Vec<_> = records.iter().map(|record| Input::Record(record)).collect();
    Run::open(&source, &[(SlotId(0), Input::List(&rows))])
}

#[test]
fn built_stack_resize_work() {
    assert_eq!(
        chats(300, false).resizes(),
        Work { measured: 36448, texts: 8258, placed: 44761, arranged: 29979, realized: 0 }
    );
}

#[test]
fn built_stack_live_resize_work() {
    let mut page = chats(300, false);
    page.live = true;
    let drag = page.resizes();
    page.live = false;
    let end = page.work([|p: &mut Run| {
        assert!(p.page.finish_host_resize());
    }]);
    assert_eq!(drag, Work { measured: 1872, texts: 404, placed: 2286, arranged: 1556, realized: 0 });
    assert_eq!(end, Work { measured: 5302, texts: 1400, placed: 3802, arranged: 2402, realized: 0 });
}

#[test]
fn list_resize_work() {
    assert_eq!(
        chats(1000, true).resizes(),
        Work { measured: 3060, texts: 685, placed: 5473, arranged: 3110, realized: 0 }
    );
}

#[test]
fn list_reorder_work() {
    let mut page = Run::open(
        r#"state rows = range(0, 300)
state round = 0
on shuffle() {
    round += 1
    rows = sortBy(rows, r => (r * 7919 + round * 104729) % 1000)
}
List {
    for r in rows key r {
        HStack {
            Text("Row \(r)")
            Spacer()
            Text(str(r % 60))
        }
        .padding(horizontal: 10, vertical: 6)
    }
}"#,
        &[],
    );
    let events = (0..10).map(|_| {
        |p: &mut Run| {
            p.page.with_session(|s| s.step(&[Event::Handler("shuffle", &[])])).unwrap();
        }
    });
    assert_eq!(page.work(events), Work { measured: 989, texts: 486, placed: 3155, arranged: 503, realized: 243 });
}

#[test]
fn typing_work() {
    let mut page = Run::open(
        r#"state query = ""
state people = map(range(300), i => [id: i, name: ["Anna", "Boris", "Carla", "Dmitri", "Elena", "Farid", "Gita"][i % 7] + " " + ["Ivanova", "Lopez", "Chen"][i % 3] + " \(i)", online: i % 2 == 1])
VStack {
    let found = filter(people, p => query == "" || contains(lower(p.name), lower(query)))
    Text("\(count(found)) found")
    for p in found key p.id {
        HStack {
            Text(p.name)
            if p.online { Text("online") }
        }
    }
}"#,
        &[],
    );
    let queries = ["c", "ch", "che", "chen", "chen 1", "chen 12", "chen 1", "chen", "e", "el", "ele", ""];
    let events = queries.into_iter().map(|q| {
        move |p: &mut Run| {
            p.page.with_session(|s| s.step(&[Event::Set(SlotId(0), Input::Text(q))])).unwrap();
        }
    });
    assert_eq!(page.work(events), Work { measured: 1189, texts: 712, placed: 1681, arranged: 477, realized: 0 });
}
