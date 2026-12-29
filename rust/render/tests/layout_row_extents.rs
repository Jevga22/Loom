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
        rows::Rows,
    },
    model::{SlotId, Trust},
    page::{HostPlacement, Page, Surface},
    session::{Event, HostRows, Input},
};

struct Rects;
impl AccessHost for Rects {}
impl TextHost for Rects {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        unreachable!()
    }

    fn image(&mut self, _: &str) -> Size {
        unreachable!()
    }
}

fn surface() -> Surface {
    Surface {
        viewport: Size { width: 320., height: 480. },
        grid: Grid { factor: 1., backing: 2. },
        ..Default::default()
    }
}

struct List {
    page: Box<Page<'static>>,
    node: u32,
    id: InstanceId,
    indices: Vec<u32>,
}

impl List {
    fn open(source: &str) -> Self {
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
        let page = Page::prepare_hosted(
            &bytes,
            Trust::App,
            &[],
            None,
            &[],
            Default::default(),
            surface(),
            None,
            vec![],
            (HostWallpaper::Plain, 0),
            true,
            false,
            false,
            Default::default(),
            &mut Rects,
        )
        .unwrap();
        let session = page.session();
        let list = session.instances().iter().find(|i| session.lazy_rows(i.identity).is_some()).unwrap();
        Self { node: list.node.0, id: list.identity, page, indices: vec![] }
    }

    fn window(&self) -> HostRows {
        HostRows::sparse(self.node, self.indices.clone()).unwrap()
    }

    fn realize(&mut self, indices: impl IntoIterator<Item = u32>) {
        for index in indices {
            self.indices.push(index);
            self.page.project_changes(vec![self.window()], Some(self.id)).unwrap();
            assert!(self.page.session().instances().iter().any(|i| i.row_index == Some(index)));
        }
    }

    fn set(&mut self, value: Input<'_>) {
        self.page.with_session(|s| s.step(&[Event::Set(SlotId(0), value)])).unwrap();
    }

    fn place(&mut self) {
        self.page.set_host_rows(vec![self.window()]);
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
        self.page.place_host_frames(&mut Rects, surface(), options, &[], vec![], (false, 0, None)).unwrap();
    }

    fn element(&self, id: InstanceId) -> u32 {
        let layout = self.page.snapshot().unwrap().layout;
        let index = self.page.session().instances().iter().position(|i| i.identity == id).unwrap();
        layout.element(index).unwrap()
    }

    fn rows(&self) -> &Rows {
        self.page.snapshot().unwrap().layout.layout.tree.rows(self.element(self.id))
    }

    fn last_child(&self) -> InstanceId {
        let instances = self.page.session().instances();
        let row = instances.iter().position(|i| i.row_index == Some(99)).unwrap();
        instances.iter().find(|i| i.parent == Some(row as u32)).unwrap().identity
    }

    fn position(&self, child: InstanceId, horizontal: bool) -> f64 {
        let layout = self.page.snapshot().unwrap().layout;
        let frame = layout.layout.tree.n(self.element(child)).frame;
        if horizontal { frame.x } else { frame.y }
    }
}

#[test]
fn subpixel_row_resizes_update_offsets_frames_and_content_length() {
    for (container, horizontal, columns) in [
        ("List(spacing: 0.5)", false, 1),
        ("List(.horizontal, spacing: 0.5)", true, 1),
        ("LazyGrid(columns: 2, spacing: 0, rowSpacing: 0.5)", false, 2),
    ] {
        let axis = if horizontal { ".horizontal" } else { "" };
        let mut list = List::open(&format!(
            "state extent = 24
            state rows = range(100)
            ScrollView({axis}) {{
                {container} {{
                    for row in rows key row {{ Rect().frame(width: extent, height: extent) }}
                }}
            }}"
        ));
        list.realize(0..100);
        let last = list.last_child();
        for extent in [24., 24.25, 24.375, 23.875, 24.] {
            list.set(Input::Double(extent));
            list.place();
            let end = (99 / columns) as f64 * (extent + 0.5);
            assert_eq!(list.rows().offsets[99], end, "{container}");
            assert_eq!(list.position(last, horizontal), end, "{container}");
            assert_eq!(list.rows().total, end + extent, "{container}");
        }
    }
}

#[test]
fn fractional_first_row_replaces_the_lazy_list_estimate() {
    for extent in [44.25, 0.125] {
        let mut list = List::open(&format!(
            "state rows = range(100)
            ScrollView {{ List(spacing: 0) {{ for row in rows key row {{ Rect().frame(height: {extent}) }} }} }}"
        ));
        list.place();
        list.realize([0, 1, 50, 99]);
        list.place();
        assert_eq!(list.rows().offsets[50], 50. * extent);
        assert_eq!(list.rows().offsets[99], 99. * extent);
        assert_eq!(list.rows().total, 100. * extent);
    }
}

#[test]
fn lazy_list_spacing_reflows_unrealized_rows_and_places_existing_children() {
    for horizontal in [false, true] {
        for section in [false, true] {
            let axis = if horizontal { ".horizontal" } else { "" };
            let direction = if horizontal { ".horizontal, " } else { "" };
            let header = if section { "Rect().frame(width: 15, height: 15)" } else { "" };
            let mut list = List::open(&format!(
                "state gap = 0
                state rows = range(100)
                ScrollView({axis}) {{
                    List({direction}spacing: gap) {{
                        {header}
                        for row in rows key row {{
                            Rect().frame(width: 24, height: 24)
                        }}
                    }}
                }}"
            ));
            list.realize([0, 99]);
            let child = list.last_child();
            for gap in [0, 6, 2, 0] {
                list.set(Input::Int(gap));
                list.place();
                let start = if section { 15 + gap } else { 0 };
                let end = (start + 99 * (24 + gap)) as f64;
                assert_eq!(list.rows().offsets[55], (start + 55 * (24 + gap)) as f64);
                assert_eq!(list.rows().total, end + 24.);
                assert_eq!(list.position(child, horizontal), end);
                let tree = &list.page.snapshot().unwrap().layout.layout.tree;
                assert_eq!(tree.children(list.element(list.id)).len(), 2);
            }
        }
    }
}
