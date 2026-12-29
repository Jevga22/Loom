#![forbid(unsafe_code)]

mod lazy_margin;

use loom_compiler::{Options, Value as Meta, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    display::HostWallpaper,
    identity::InstanceId,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
        tree::{Kind, NIL, Point, Tree},
    },
    model::{Frame, SlotId, Trust, Value},
    page::{HostPlacement, Page, Surface},
    session::{Event, Input, Session},
};

const SIZE: Size = Size { width: 400., height: 400. };
const UNEVEN: [&str; 3] =
    ["30 + (i * 37) % 90", "i == 0 ? 300 : 30 + (i * 37) % 30", "i == 0 ? 20 : 20 + (i * 53) % 400"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Top,
    Bottom,
    Headers,
    Strip,
    Grid,
}

use Shape::*;
const ALL: [Shape; 5] = [Top, Bottom, Headers, Strip, Grid];

impl Shape {
    fn source(self, length: &str) -> String {
        let row = format!("Rect().frame(height: {length}).fillWidth()");
        let content = match self {
            Top => format!("ScrollView {{ List(spacing: 0) {{ for i in items key i {{ {row} }} }} }}"),
            Bottom => format!("ScrollView(anchor: .bottom) {{ List(spacing: 0) {{ for i in items key i {{ {row} }} }} }}"),
            Headers => format!("ScrollView(anchor: .bottom) {{ List(spacing: 0) {{ for i in items key i {{ if i % 7 == 0 {{ Text(\"Day\").sticky() }}\n{row} }} }} }}"),
            Strip => format!("ScrollView(.horizontal) {{ List(.horizontal, spacing: 0) {{ for i in items key i {{ Rect().frame(width: {length}, height: 40) }} }} }}"),
            Grid => "ScrollView { LazyGrid(columns: 4, spacing: 0, rowSpacing: 0, cellHeight: 40) { for i in items key i { Rect().fillWidth() } } }".into(),
        };
        format!("{content}.fillWidth().fillHeight()")
    }
}

struct Fixed;
impl AccessHost for Fixed {}
impl TextHost for Fixed {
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

struct Stage {
    page: Box<Page<'static>>,
    later: bool,
    margin: Option<f64>,
}

fn compile(source: &str, meta: Option<(&str, Meta)>) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let mut doc = loom_compiler::compile(source, &options).unwrap().document;
    if let Some((name, value)) = meta {
        doc.meta.set(name, value);
    }
    doc.encoded().unwrap()
}

impl Stage {
    fn surface() -> Surface {
        Surface {
            viewport: SIZE,
            grid: loom_runtime::display::Grid { factor: 1., backing: 2. },
            ..Default::default()
        }
    }

    fn opening(content: &str, later: bool, count: i64, open: bool) -> Self {
        let items: Vec<_> = (0..count).map(Input::Int).collect();
        let source = format!("state items = []\nstate open = {open}\nstate seen = 0\nif open {{ {content} }}");
        let bytes = compile(&source, None);
        let initial = [(SlotId(0), Input::List(&items))];
        let page = Page::prepare_hosted(
            &bytes,
            Trust::Untrusted,
            &initial,
            None,
            &[],
            Default::default(),
            Self::surface(),
            None,
            vec![],
            (HostWallpaper::Plain, 0),
            true,
            true,
            true,
            Default::default(),
            &mut Fixed,
        )
        .unwrap();
        let Value::List(range) = page.session().state()[0] else { panic!("missing items") };
        let initial_items = page.session().values().list(range).unwrap();
        assert!(initial_items.iter().copied().eq((0..count).map(Value::Int)));
        Self { page, later, margin: None }
    }

    fn layout(&self) -> &PageLayout {
        self.page.snapshot().unwrap().layout
    }

    fn tree(&self) -> &Tree {
        &self.layout().layout.tree
    }

    fn rows(&self) -> Option<u32> {
        let session = self.page.session();
        let i = session.instances().iter().position(|i| session.lazy_rows(i.identity).is_some())?;
        self.layout().element(i)
    }

    fn scroll(&self) -> u32 {
        let mut e = self.rows().unwrap();
        while !matches!(self.tree().n(e).kind, Kind::Scroll | Kind::HScroll) {
            e = self.tree().host(e).unwrap();
        }
        e
    }

    fn built(&self) -> usize {
        self.rows().map_or(0, |r| self.tree().children(r).len())
    }

    fn pending(&self) -> bool {
        self.layout().awaits_rows()
    }

    fn place(&mut self, step: u8, offset: Option<f64>) {
        let prior = offset.map(|v| {
            let e = self.scroll();
            let tree = self.tree();
            let item = &self.page.session().instances()[self.layout().instance(e).unwrap() as usize];
            let horizontal = tree.n(e).kind == Kind::HScroll;
            let (x, y) = if horizontal { (v, 0.) } else { (0., v) };
            (
                item.node.0,
                Some(item.identity.0),
                [x, y, -1., -1., 0., f64::NAN],
                false,
                !horizontal && y >= tree.max_offset(e) - 0.5,
            )
        });
        let options = HostPlacement {
            heights: vec![],
            curve: None,
            holds_hidden_pages: false,
            resize: false,
            reflow: false,
            fractional: false,
            margin: 250.,
            least_pass_limit: 16_384,
            measures_per_view: 64,
        };
        self.page
            .place_host_frames(
                &mut Fixed,
                Self::surface(),
                options,
                prior.as_slice(),
                vec![],
                (self.later, step, self.margin),
            )
            .unwrap();
    }

    fn frame(&mut self) {
        self.place(self.pending() as u8, None);
    }

    fn settle(&mut self) -> usize {
        let mut frames = 0;
        while self.pending() && frames < 100 {
            self.frame();
            frames += 1;
        }
        frames
    }

    fn id(&self, e: u32) -> InstanceId {
        self.page.session().instances()[self.layout().instance(e).unwrap() as usize].identity
    }

    fn index(&self, row: u32) -> usize {
        let at = self.layout().instance(row).unwrap();
        let Some(Value::Int(index)) = self.page.session().instance_locals(at).unwrap().last() else {
            panic!("missing row index")
        };
        *index as usize
    }

    fn children(&self) -> &[u32] {
        self.tree().children(self.rows().unwrap())
    }

    fn indices(&self) -> Vec<usize> {
        self.children().iter().map(|&e| self.index(e)).collect()
    }

    fn identities(&self) -> Vec<InstanceId> {
        self.children().iter().map(|&e| self.id(e)).collect()
    }

    fn end(&self) -> (&[f64], Point, Size) {
        let tree = self.tree();
        let scroll = self.scroll();
        (&tree.rows(self.rows().unwrap()).offsets, tree.offset(scroll), tree.content(scroll))
    }

    fn covers_margin(&self) -> bool {
        let tree = self.tree();
        let rows = tree.rows(self.rows().unwrap());
        let scroll = self.scroll();
        let frame = tree.n(scroll).frame;
        let at = tree.offset(scroll);
        let (offset, length) =
            if tree.n(scroll).kind == Kind::HScroll { (at.x, frame.width) } else { (at.y, frame.height) };
        let ahead = length * 0.5;
        rows.elements.iter().enumerate().all(|(i, &e)| {
            let end = rows.offsets.get(i + 1).copied().unwrap_or(rows.total);
            e != NIL || end <= offset - ahead + 0.5 || rows.offsets[i] >= offset + length + ahead - 0.5
        })
    }

    fn absolute(&self, e: u32) -> Frame {
        let tree = self.tree();
        let mut f = tree.n(e).frame;
        let mut parent = tree.host(e);
        while let Some(p) = parent {
            let frame = tree.n(p).frame;
            let offset = tree.offset(p);
            f.x += frame.x - offset.x;
            f.y += frame.y - offset.y;
            parent = tree.host(p);
        }
        f
    }

    fn picture(&self) -> Vec<(usize, Kind, [f64; 4])> {
        let clip = self.absolute(self.scroll());
        let mut out = Vec::new();
        for &row in self.children() {
            let mut stack = vec![row];
            while let Some(child) = stack.pop() {
                let kind = self.tree().n(child).kind;
                if kind.transparent() {
                    stack.extend(self.tree().children(child).iter().rev());
                    continue;
                }
                let f = self.absolute(child);
                if f.x < clip.x + clip.width
                    && f.y < clip.y + clip.height
                    && f.x + f.width > clip.x
                    && f.y + f.height > clip.y
                {
                    out.push((
                        self.index(row),
                        kind,
                        [f.x, f.y, f.width, f.height].map(|x| (x * 1000.).round() / 1000.),
                    ));
                }
            }
        }
        out
    }

    fn scroll_by(&mut self, distance: f64) {
        let tree = self.tree();
        let e = self.scroll();
        let offset = tree.offset(e);
        let next = if tree.n(e).kind == Kind::HScroll {
            (offset.x + distance).max(0.).min((tree.content(e).width - tree.n(e).frame.width).max(0.))
        } else {
            (offset.y + distance).max(0.).min(tree.max_offset(e))
        };
        self.place(self.pending() as u8, Some(next));
    }

    fn set(&mut self, slot: u32, input: Input<'_>) {
        self.page.with_session(|s| s.step(&[Event::Set(SlotId(slot), input)])).unwrap();
        self.frame();
    }

    fn replace(&mut self, range: std::ops::Range<i64>) {
        let items: Vec<_> = range.map(Input::Int).collect();
        self.set(0, Input::List(&items));
    }
}

fn pair(source: &str) -> (Stage, Stage) {
    let make = |later| {
        let mut s = Stage::opening(source, later, 400, true);
        s.frame();
        s
    };
    (make(false), make(true))
}

#[track_caller]
fn compare(now: &Stage, later: &Stage) {
    let picture = now.picture();
    assert!(!picture.is_empty());
    assert_eq!(picture, later.picture());
}

#[test]
fn short_lists_need_no_extra_frame() {
    for shape in ALL {
        let mut stage = Stage::opening(&shape.source("40"), true, 3, true);
        stage.frame();
        assert_eq!(stage.built(), 3, "{shape:?}");
        assert!(!stage.pending());
    }
}

#[test]
fn equal_rows_follow_in_one_frame() {
    for shape in [Top, Bottom, Strip, Grid] {
        let (now, mut later) = pair(&shape.source("40"));
        let first = later.built();
        compare(&now, &later);
        assert!(first < now.built(), "{shape:?}");
        assert!(!now.pending());
        let mut frames = 0;
        while later.pending() && frames < 10 {
            let before = later.built();
            later.frame();
            compare(&now, &later);
            assert!(later.built() <= before + first);
            frames += 1;
        }
        assert_eq!(frames, 1);
        assert_eq!(later.indices(), now.indices());
        assert_eq!(later.end(), now.end());
        assert_eq!(later.tree().max_offset(later.scroll()), now.tree().max_offset(now.scroll()));
    }
}

#[test]
fn uneven_rows_stay_in_place() {
    for shape in [Top, Bottom, Headers, Strip] {
        for length in UNEVEN.into_iter().chain(["40"]) {
            let (mut now, mut later) = pair(&shape.source(length));
            compare(&now, &later);
            for _ in 0..10 {
                if !later.pending() {
                    break;
                }
                later.frame();
                compare(&now, &later);
            }
            assert!(!later.pending(), "{shape:?} {length}");
            assert!(now.covers_margin());
            assert!(later.covers_margin());
            for _ in 0..2 {
                assert_eq!(later.end(), now.end(), "{shape:?} {length}");
                now.frame();
                later.frame();
            }
            assert_eq!(later.indices(), now.indices());
        }
    }
}

#[test]
fn rows_beyond_the_margin_follow_too() {
    let (now, mut later) = pair(&Bottom.source("i == 386 ? 20 : 60"));
    assert!(later.covers_margin());
    assert!(later.built() < now.built());
    assert!(later.pending());
    assert_eq!(later.settle(), 1);
    assert_eq!(later.end(), now.end());
    assert_eq!(later.indices(), now.indices());
}

#[test]
fn wide_margin_fills_in_two_bounded_steps() {
    for shape in [Top, Bottom, Strip, Grid] {
        let mut stage = Stage::opening(&shape.source("40"), true, 400, true);
        stage.margin = Some(2.);
        stage.frame();
        let first = stage.built();
        let mut frames = 0;
        while stage.pending() && frames < 10 {
            let before = stage.built();
            stage.frame();
            assert!(stage.built() <= before + first);
            frames += 1;
        }
        assert_eq!(frames, 2, "{shape:?}");
    }
}

#[test]
fn short_rows_after_a_long_one_follow_later() {
    let (now, mut later) = pair(&Top.source("i == 0 ? 100 : 20"));
    compare(&now, &later);
    assert!(later.built() < now.built());
    assert!(later.pending());
    assert!(later.settle() > 0);
    compare(&now, &later);
    assert!(later.covers_margin());
}

#[test]
fn fling_after_opening_matches_immediate_layout() {
    for shape in ALL {
        for length in ["40", UNEVEN[0]] {
            for distance in [9., 70., 190., 400.] {
                let (mut now, mut later) = pair(&shape.source(length));
                let by = if matches!(shape, Bottom | Headers) { -distance } else { distance };
                if later.pending() {
                    later.place(2, None);
                }
                assert!(!later.pending());
                for _ in 0..12 {
                    now.scroll_by(by);
                    later.scroll_by(by);
                    compare(&now, &later);
                    assert_eq!(later.end(), now.end(), "{shape:?} {length} {by}");
                }
            }
        }
    }
}

#[test]
fn replacing_rows_away_from_the_start_builds_at_once() {
    for shape in [Top, Bottom] {
        for length in ["40", UNEVEN[0]] {
            let (mut now, mut later) = pair(&shape.source(length));
            later.settle();
            for stage in [&mut now, &mut later] {
                stage.scroll_by(if shape == Top { 3000. } else { -3000. });
                stage.replace(1000..1400);
            }
            assert!(!later.pending());
            assert!(later.covers_margin());
            if length == "40" {
                compare(&now, &later);
            }
        }
    }
}

#[test]
fn replacing_rows_at_the_end_starts_with_the_window() {
    let (mut now, mut later) = pair(&Bottom.source("40"));
    later.settle();
    now.replace(1000..1400);
    later.replace(1000..1400);
    compare(&now, &later);
    assert!(later.built() < now.built());
    assert!(later.pending());
}

#[test]
fn load_more_and_appearance_handlers_build_at_once() {
    for content in [
        Top.source("40").replace(
            ".fillWidth().fillHeight()",
            r#".loadMore(id: "items", hasMore: true, loading: false, token: 1).fillWidth().fillHeight()"#,
        ),
        Top.source("40").replace("height: 40).fillWidth()", "height: 40).fillWidth().onAppear { seen = i }"),
    ] {
        let (now, later) = pair(&content);
        compare(&now, &later);
        assert_eq!(later.built(), now.built());
        assert!(!later.pending());
    }
}

#[test]
fn empty_and_hidden_lists_need_no_frame() {
    for (count, open) in [(0, true), (400, false)] {
        let mut s = Stage::opening(&Top.source("40"), true, count, open);
        s.frame();
        assert!(!s.pending());
    }
}

#[test]
fn reopening_starts_with_the_same_window() {
    let mut s = Stage::opening(&Bottom.source("40"), true, 400, true);
    s.frame();
    let first = s.built();
    assert_eq!(s.settle(), 1);
    for open in [false, true] {
        s.set(1, Input::Bool(open));
    }
    assert_eq!(s.built(), first);
    assert_eq!(s.settle(), 1);
}

#[test]
fn only_the_appended_row_is_an_insertion() {
    let mut s = Stage::opening(&Bottom.source("40"), true, 400, true);
    s.frame();
    let first = s.identities();
    s.replace(0..401);
    let new: Vec<_> = s.children().iter().copied().filter(|&r| !first.contains(&s.id(r))).collect();
    assert!(new.len() > 1);
    let list = s.id(s.rows().unwrap());
    let inserted: Vec<_> =
        new.into_iter().map(|r| s.index(r)).filter(|&i| s.layout().gained_row(list, i as u32)).collect();
    assert_eq!(inserted, [400]);
}

#[test]
fn an_append_during_prefetch_is_shown_immediately() {
    for shape in [Top, Bottom] {
        for length in ["40", UNEVEN[0]] {
            let (mut now, mut later) = pair(&shape.source(length));
            now.replace(0..401);
            later.replace(0..401);
            compare(&now, &later);
            later.settle();
            compare(&now, &later);
        }
    }
}
