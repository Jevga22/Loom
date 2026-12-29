#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    display::{Grid, HostWallpaper},
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
        tree::Tree,
    },
    model::{Frame, SlotId, Trust},
    page::{HostPlacement, Page, Surface},
    session::{EvaluatedProperty, Event, Input, Session},
    values::Values,
};

struct Fixed;
impl AccessHost for Fixed {}
impl TextHost for Fixed {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
        let w = item.text.chars().count() as f64 * 7.;
        let size = if width.is_finite() && w > width && width > 0. {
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

struct Layout(Box<Page<'static>>);

impl Layout {
    fn new(source: &str, width: f64, height: f64) -> Self {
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
            Trust::Untrusted,
            &[],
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
            &mut Fixed,
        )
        .unwrap();
        let mut layout = Self(page);
        layout.place(width, height, None);
        layout
    }

    fn place(&mut self, width: f64, height: f64, elastic: Option<(u32, f64)>) {
        self.place_with(&mut Fixed, width, height, elastic);
    }

    fn place_with(&mut self, host: &mut impl TextHost, width: f64, height: f64, elastic: Option<(u32, f64)>) {
        let surface = Surface {
            viewport: Size { width, height },
            grid: Grid { factor: 1., backing: 2. },
            ..Default::default()
        };
        let previous = elastic.map(|(scroll, y)| {
            let layout = self.0.snapshot().unwrap().layout;
            let item = &self.0.session().instances()[layout.instance(scroll).unwrap() as usize];
            (item.node.0, Some(item.identity.0), [0., y, -1., -1., 0., f64::NAN], true, false)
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
        self.0.place_host_frames(host, surface, options, previous.as_slice(), vec![], (false, 0, None)).unwrap();
    }

    fn tree(&self) -> &Tree {
        &self.0.snapshot().unwrap().layout.layout.tree
    }

    fn find(&self, id: &str) -> u32 {
        let layout = self.0.snapshot().unwrap().layout;
        let session = self.0.session();
        let at = (0..session.instances().len())
            .find(|&i| layout.instance_has_id(session, i as u32, id).unwrap())
            .unwrap();
        layout.element(at).unwrap()
    }

    fn frame(&self, id: &str) -> Frame {
        self.tree().n(self.find(id)).frame
    }

    fn root(&self) -> u32 {
        self.0.snapshot().unwrap().layout.root()
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Frame {
    Frame { x, y, width, height }
}

#[test]
fn circle_uses_its_height_in_a_horizontal_scroll_view() {
    let root = Layout::new(
        r#"
ScrollView(.horizontal) {
    Circle().frame(height: 24).id("dot")
    Circle().frame(width: 16, height: 28).id("next")
}.frame(width: 30, height: 28)
"#,
        30.,
        28.,
    );
    let dot = root.frame("dot");
    assert_eq!((dot.width, dot.height), (24., 24.));
    assert_eq!(root.frame("next"), rect(24., 0., 16., 28.));
    assert_eq!(root.tree().content(root.root()).width, 40.);
}

#[test]
fn taller_scroll_view_that_once_rubber_banded_stays_within_its_content() {
    let mut root = Layout::new(
        r#"
ScrollView {
    Rect().frame(height: 500)
}.id("scroll")
"#,
        100.,
        200.,
    );
    let scroll = root.find("scroll");
    root.place(100., 300., Some((scroll, 300.)));
    assert_eq!(root.tree().offset(scroll).y, 200.);
    root.place(100., 350., Some((scroll, 220.)));
    assert_eq!(root.tree().offset(scroll).y, 170.);
}

#[test]
fn natural_scroll_height_includes_both_content_insets() {
    let root = Layout::new(
        r#"
VStack(spacing: 0) {
    ScrollView {
        Rect().frame(height: 30).id("row")
    }.contentInsets(top: 4, bottom: 6).padding(v: 5).id("scroll")
    Rect().frame(height: 10).id("footer")
}
"#,
        200.,
        f64::INFINITY,
    );
    let scroll = root.find("scroll");
    assert_eq!(root.frame("row").y, 9.);
    assert_eq!(root.tree().n(scroll).frame.height, 50.);
    assert_eq!(root.tree().content(scroll).height, 50.);
    assert_eq!(root.tree().max_offset(scroll), 0.);
    assert_eq!(root.frame("footer").y, 50.);
}

#[test]
fn grid_cells_with_a_frame_keep_their_size() {
    let root = Layout::new(
        r#"
Grid(columns: 2, spacing: 10) {
    Circle().frame(width: 28, height: 28).id("dot")
    Text("Short").frame(height: 20).id("short")
    Rect().frame(width: "50%", height: 40).id("half")
    Rect().frame(height: 60).margin(h: 5).id("tall")
    Text("Free").id("free")
    Rect().frame(width: 150, height: 30).id("wide")
    Rect().frame(width: "100%", height: "infinity").id("filling")
    Rect().frame(width: 20, height: 24).id("small")
}.frame(width: 210)
"#,
        210.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("dot"), rect(0., 0., 28., 28.));
    assert_eq!(root.frame("short"), rect(110., 0., 100., 20.));
    assert_eq!(root.frame("half"), rect(0., 38., 50., 40.));
    assert_eq!(root.frame("tall"), rect(115., 38., 90., 60.));
    assert_eq!(root.frame("free"), rect(0., 108., 100., 30.));
    assert_eq!(root.frame("wide"), rect(110., 108., 100., 30.));
    assert_eq!(root.frame("filling"), rect(0., 148., 100., 24.));
    assert_eq!(root.frame("small"), rect(110., 148., 20., 24.));
    assert_eq!(root.tree().n(root.root()).frame.height, 172.);
}

#[test]
fn wrap_remeasures_fill_child_when_margins_force_a_new_row() {
    let root = Layout::new(
        r#"
Wrap(spacing: 4) {
    Rect().frame(width: 120, height: 20)
    Rect().frame(height: 30).frame(minWidth: 70).fillWidth().margin(h: 8).id("field")
}.frame(width: 200)
"#,
        200.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("field"), rect(8., 24., 184., 30.));
}

#[test]
fn wrap_fill_child_takes_the_rest_of_its_row() {
    let root = Layout::new(
        r#"
Wrap(spacing: 4) {
    Rect().frame(width: 60, height: 20).id("a")
    Rect().frame(width: 60, height: 20).id("b")
    Rect().frame(height: 30).frame(minWidth: 50).fillWidth().id("field")
}.frame(width: 200)
"#,
        200.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("field"), rect(128., 0., 72., 30.));
    let wrapped = Layout::new(
        r#"
Wrap(spacing: 4) {
    Rect().frame(width: 60, height: 20).id("a")
    Rect().frame(width: 60, height: 20).id("b")
    Rect().frame(height: 30).frame(minWidth: 80).fillWidth().id("field")
}.frame(width: 200)
"#,
        200.,
        f64::INFINITY,
    );
    assert_eq!(wrapped.frame("field"), rect(0., 24., 200., 30.));
    let plain = Layout::new(
        r#"
Wrap(spacing: 4) {
    Rect().frame(width: 60, height: 20).id("a")
    Rect().frame(height: 30).fillWidth().id("field")
}.frame(width: 200)
"#,
        200.,
        f64::INFINITY,
    );
    assert_eq!(plain.frame("field"), rect(0., 24., 200., 30.));
}

#[test]
fn wrap_keeps_its_row_with_a_fractional_spacing() {
    let root = Layout::new(
        r#"
VStack(spacing: 0, alignment: .leading) {
    Wrap(spacing: 4.4) {
        Rect().frame(width: 40, height: 20)
        Rect().frame(width: 40, height: 20).id("last")
    }
    Rect().frame(width: 10, height: 10).id("next")
}.fillWidth()
"#,
        300.,
        f64::INFINITY,
    );
    assert!((root.frame("last").x - 44.4).abs() <= 0.001);
    assert_eq!(root.frame("last").y, 0.);
    assert_eq!(root.frame("next").y, 20.);
}

#[test]
fn eager_grid_honors_row_spacing_cell_height_and_min_cell_width() {
    let spaced = Layout::new(
        r#"
Grid(columns: 2, spacing: 10, rowSpacing: 24, cellHeight: 30) {
    Rect().id("a")
    Rect().id("b")
    Rect().id("c")
}.id("grid")
"#,
        110.,
        f64::INFINITY,
    );
    assert_eq!(spaced.frame("a"), rect(0., 0., 50., 30.));
    assert_eq!(spaced.frame("b"), rect(60., 0., 50., 30.));
    assert_eq!(spaced.frame("c"), rect(0., 54., 50., 30.));
    assert_eq!(spaced.frame("grid").height, 84.);
    let adaptive = Layout::new(
        r#"
Grid(minCellWidth: 80, spacing: 10) {
    Rect().frame(height: 20).id("first")
    Rect().frame(height: 20).id("second")
    Rect().frame(height: 20).id("third")
}
"#,
        260.,
        f64::INFINITY,
    );
    assert_eq!(adaptive.frame("first").y, 0.);
    assert_eq!(adaptive.frame("second").y, 0.);
    assert_eq!(adaptive.frame("third").y, 0.);
    assert!((adaptive.frame("third").width - 80.).abs() <= 0.01);
}

fn unplaced(source: &str) -> Layout {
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
        Trust::Untrusted,
        &[],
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
        &mut Fixed,
    )
    .unwrap();
    Layout(page)
}

#[test]
fn leading_child_tracks_mirrored_parent_resize() {
    let mut root = unplaced(
        r#"VStack(alignment: .leading) {
    Rect().frame(width: 100, height: 20).id("tile")
}"#,
    );
    for width in [100., 240., 100.] {
        let surface = Surface {
            viewport: Size { width, height: 20. },
            grid: Grid { factor: 1., backing: 2. },
            right_to_left: true,
            ..Default::default()
        };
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
        root.0.place_host_frames(&mut Fixed, surface, options, &[], vec![], (false, 0, None)).unwrap();
        let tile = root.frame("tile");
        assert_eq!(tile.x + tile.width, width);
    }
}

#[test]
fn margin_is_outside_the_frame() {
    let root = Layout::new(
        r#"VStack(spacing: 0, alignment: .leading) {
    Rect().frame(width: 50, height: 20).margin(top: 6, leading: 10, bottom: 4).id("a")
    Rect().frame(width: 50, height: 20).id("b")
}"#,
        200.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("a"), rect(10., 6., 50., 20.));
    assert_eq!(root.frame("b").y, 30.);
    assert_eq!(root.tree().n(root.root()).frame.height, 50.);
}

#[test]
fn margin_forms_and_fill_width() {
    let root = Layout::new(
        r#"VStack(spacing: 0) {
    Rect().frame(height: 10).fillWidth().margin(h: 12, v: 3).id("a")
    Rect().frame(height: 10).fillWidth().margin(5).id("b")
}"#,
        200.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("a"), rect(12., 3., 176., 10.));
    assert_eq!(root.frame("b"), rect(5., 21., 190., 10.));
}

#[test]
fn margin_in_horizontal_and_layered_stacks() {
    let root = Layout::new(
        r#"VStack(spacing: 0) {
    HStack(spacing: 0) { Rect().frame(width: 20, height: 20).margin(trailing: 8).id("a"); Rect().frame(width: 20, height: 20).id("b") }
    ZStack(alignment: .topLeading) { Rect().frame(width: 100, height: 40); Rect().frame(width: 10, height: 10).margin(top: 5, leading: 7).id("z") }
}"#,
        200.,
        f64::INFINITY,
    );
    let a = root.frame("a");
    assert_eq!(root.frame("b").x - (a.x + a.width), 8.);
    let z = root.frame("z");
    assert_eq!((z.x, z.y), (7., 5.));
}

#[test]
fn hidden_groups_and_conditions_leave_no_gap() {
    use loom_runtime::{
        model::SlotId,
        session::{Event, Input},
    };

    let mut root = unplaced(
        r#"state open = false
component Label(open) { if open { Text("Open") } else { Text("Closed") } }
component Rows() { for row in [1, 2] key row { Text("Row") } }
VStack(spacing: 4) {
    Group { Text("One"); Text("Two") }.hidden(!open)
    Label(open: open).hidden(!open)
    Rows().hidden(!open)
    Text("Last").id("last")
}"#,
    );
    for open in [false, true, false] {
        root.0.with_session(|s| s.step(&[Event::Set(SlotId(0), Input::Bool(open))])).unwrap();
        root.place(200., f64::INFINITY, None);
        assert_eq!(root.frame("last").y, if open { 100. } else { 0. });
    }
}

#[test]
fn percent_sizes() {
    let root = Layout::new(
        r#"VStack(spacing: 0, alignment: .leading) {
    Rect().frame(width: 50%, height: 10).id("a")
    HStack(spacing: 0) { Rect().frame(width: 25%, height: 10).id("b"); Text("abc").id("t") }.fillWidth()
}"#,
        300.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("a").width, 150.);
    assert_eq!(root.frame("b").width, 75.);
}

#[test]
fn nested_containers_apply_percentages_once() {
    let root = Layout::new(
        r#"VStack(spacing: 0, alignment: .leading) {
    VStack(spacing: 0, alignment: .leading) {
        VStack(spacing: 0, alignment: .leading) { Rect().frame(width: "50%", height: 10).id("column") }
    }
    ZStack(alignment: .topLeading) { Rect().frame(width: "25%", height: 10).id("layer") }
    Wrap(spacing: 10) {
        Rect().frame(width: "40%", height: 10).id("first")
        Rect().frame(width: "40%", height: 10).id("second")
    }
    ZStack(alignment: .topLeading) {
        HStack(spacing: 0, alignment: .top) { Rect().frame(width: 10, height: "50%").id("row") }
    }.frame(height: 80)
}"#,
        400.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("column").width, 200.);
    assert_eq!(root.frame("layer").width, 100.);
    assert_eq!(root.frame("first").width, 160.);
    let second = root.frame("second");
    assert_eq!((second.x, second.y), (170., 0.));
    assert_eq!(root.frame("row").height, 40.);
}

#[test]
fn percent_from_an_expression() {
    let root = Layout::new(
        r#"state p = 40
VStack(alignment: .leading) { Rect().frame(width: "\(p)%", height: 10).id("a") }"#,
        200.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("a").width, 80.);
}

#[test]
fn align_self_overrides_the_stack() {
    let root = Layout::new(
        r#"VStack(alignment: .leading) {
    VStack(spacing: 0, alignment: .leading) {
        Text("hello world").id("msg")
        Text("12:00").alignSelf(.trailing).id("time")
    }.id("bubble")
}"#,
        300.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("bubble").width, 77.);
    let time = root.frame("time");
    assert_eq!(time.x + time.width, 77.);
    assert_eq!(root.frame("msg").x, 0.);
}

struct Baseline;

impl TextHost for Baseline {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        Self::measure(item.text, 10.)
    }

    fn styled_text(
        &mut self,
        item: TextItem<'_>,
        _: f64,
        values: Values<'_>,
        props: &[EvaluatedProperty],
    ) -> TextAnswer {
        Self::measure(item.text, Self::font(values, props))
    }

    fn text_baseline(&mut self, session: &Session<'_>, instance: u32) -> Option<f64> {
        let props = session.instances()[instance as usize].properties.slice(session.properties()).unwrap();
        Some(Self::font(session.values(), props))
    }

    fn image(&mut self, _: &str) -> Size {
        Size { width: 20., height: 20. }
    }
}

impl Baseline {
    fn measure(text: &str, font: f64) -> TextAnswer {
        let size = Size { width: text.chars().count() as f64 * font / 2., height: font * 1.25 };
        TextAnswer { size, reusable: true }
    }

    fn font(values: Values<'_>, props: &[EvaluatedProperty]) -> f64 {
        props.iter().rev().find(|p| p.key == 25).and_then(|p| values.double(p.value)).unwrap_or(10.)
    }
}

fn baseline(source: &str, width: f64, height: f64) -> Layout {
    let mut root = unplaced(source);
    root.place_with(&mut Baseline, width, height, None);
    root
}

fn bottom(frame: Frame) -> f64 {
    frame.y + frame.height
}

#[test]
fn first_baseline_alignment() {
    let root = baseline(
        r#"HStack(spacing: 4, alignment: .firstBaseline) {
    Text("12").font(size: 24).id("big")
    Text("/ mo").font(size: 12).id("small")
    Rect().frame(width: 8, height: 8).id("box")
}.id("row")"#,
        300.,
        100.,
    );
    let big = root.frame("big");
    let small = root.frame("small");
    assert_eq!(big.y + 24., small.y + 12.);
    assert_eq!(bottom(root.frame("box")), big.y + 24.);
    let tree = root.tree();
    let top = tree.children(root.find("row")).iter().map(|&child| tree.n(child).frame.y).reduce(f64::min);
    assert_eq!(top, Some(0.));
}

#[test]
fn baseline_ignores_a_child_with_its_own_alignment() {
    let root = baseline(
        r#"HStack(alignment: .firstBaseline) {
    HStack(alignment: .firstBaseline) {
        Rect().frame(width: 40, height: 40).alignSelf(.top)
        Text("Ann").font(size: 14).id("name")
    }.id("row")
    Text("12:00").font(size: 10).id("time")
}"#,
        320.,
        100.,
    );
    assert_eq!(root.frame("row").y, 0.);
    assert_eq!(root.frame("name").y, 0.);
    assert_eq!(root.frame("time").y, 4.);
}

#[test]
fn nested_baseline_uses_the_width_allocated_to_a_growing_row() {
    let mut root = unplaced(
        r#"state width = 200
HStack(spacing: 0, alignment: .firstBaseline) {
    HStack(spacing: 0, alignment: .firstBaseline) {
        HStack(spacing: 0, alignment: .firstBaseline) {
            Text("A").font(size: 12).id("inner")
            Rect().frame(width: "50%").aspect(1).id("marker")
        }.frame(width: 40).grow(1).id("growing")
    }.frame(width: width).id("middle")
    Text("B").font(size: 12).id("outer")
}"#,
    );
    for width in [200, 80, 120, 40, 250, 200] {
        root.0.with_session(|s| s.step(&[Event::Set(SlotId(0), Input::Int(width))])).unwrap();
        root.place_with(&mut Baseline, 320., 160., None);
        let row = root.frame("growing");
        let top = root.frame("middle").y + row.y;
        assert_eq!(row.width, width as f64);
        assert_eq!(root.frame("marker").height, width as f64 / 2.);
        assert_eq!(top + root.frame("inner").y, root.frame("outer").y);
    }
}

#[test]
fn doubling_nested_flexible_rows_keeps_baseline_work_bounded() {
    fn measurements(depth: usize) -> usize {
        let mut row = r#"Text("A").font(size: 12)"#.to_owned();
        for _ in 0..depth {
            row = format!(
                r#"HStack(spacing: 0, alignment: .firstBaseline) {{
    {row}
    Rect().frame(width: "50%").aspect(1)
}}.frame(width: 40).grow(1)"#
            );
        }
        let mut root = unplaced(&format!(
            r#"HStack(spacing: 0, alignment: .firstBaseline) {{
    {row}
    Text("B").font(size: 12)
}}"#
        ));
        for width in [320., 180., 320.] {
            root.place_with(&mut Baseline, width, 160., None);
        }
        root.0.snapshot().unwrap().layout.layout.measure_count
    }
    let shallow = measurements(6);
    assert!(measurements(12) <= 4 * shallow);
}

#[test]
fn nested_baseline_keeps_the_height_fallback_for_missing_baselines() {
    let root = baseline(
        r#"HStack(alignment: .firstBaseline) {
    HStack(alignment: .firstBaseline) {
        Rect().frame(width: 8, height: 8)
        Text("42").font(size: 24)
    }.id("amount")
    HStack(alignment: .firstBaseline) {
        Text("USD").font(size: 12)
        Rect().frame(width: 8, height: 32).id("marker")
    }.id("status")
    Text("per seat").font(size: 14).id("period")
}"#,
        320.,
        100.,
    );
    let baseline = root.frame("period").y + 14.;
    assert_eq!(bottom(root.frame("amount")), baseline);
    assert_eq!(root.frame("status").y + bottom(root.frame("marker")), baseline);
}

#[test]
fn baseline_through_a_vertical_stack() {
    let root = baseline(
        r#"HStack(spacing: 0, alignment: .firstBaseline) {
    VStack(spacing: 0) { Text("A").font(size: 20).id("a"); Text("sub").font(size: 10) }.padding(top: 4)
    Text("b").font(size: 10).id("b")
}"#,
        300.,
        100.,
    );
    assert_eq!(root.frame("a").y + 20., root.frame("b").y + 10.);
}

#[test]
fn nested_baseline_follows_the_first_childs_alignment() {
    for container in ["HStack", "ZStack"] {
        let root = baseline(
            &format!(
                r#"HStack(spacing: 0, alignment: .firstBaseline) {{
    {container}(spacing: 0) {{
        Text("A").font(size: 20).alignSelf(.top).id("a")
        Rect().frame(width: 10, height: 60)
    }}.id("inner")
    Text("b").font(size: 10).id("b")
}}"#
            ),
            300.,
            100.,
        );
        assert_eq!(root.frame("a").y, 0., "{container}");
        assert_eq!(root.frame("inner").y + 20., root.frame("b").y + 10., "{container}");
    }
}

#[test]
fn vertical_stack_baseline_follows_justification() {
    for justify in ["center", "end", "start"] {
        let root = baseline(
            &format!(
                r#"HStack(spacing: 0, alignment: .firstBaseline) {{
    VStack(spacing: 0) {{ Text("A").font(size: 20).id("a") }}.justify(.{justify}).frame(height: 60).id("column")
    Text("b").font(size: 10).id("b")
}}"#
            ),
            300.,
            100.,
        );
        assert_eq!(root.frame("column").y + root.frame("a").y + 20., root.frame("b").y + 10., "{justify}");
    }
}

#[test]
fn spanning_views_do_not_move_baseline_text() {
    let row = r#"Text("12").font(size: 20).id("number")
Divider().id("divider")
Text("members").font(size: 10).id("label")
Rect().frame(width: 3).fillHeight().id("bar")
Rect().frame(width: 3).id("line")"#;
    let nested = format!(
        r#"HStack(alignment: .firstBaseline) {{
    HStack(alignment: .firstBaseline) {{ Rect().frame(width: 3).fillHeight(); {row} }}.id("row")
    Text("online").font(size: 20).id("outer")
}}"#
    );
    let single = format!(r#"HStack(alignment: .firstBaseline) {{ {row} }}.id("row")"#);
    for rows in [&single, &nested] {
        let root = baseline(&format!("VStack(alignment: .leading) {{ {rows} }}"), 400., 100.);
        assert_eq!(root.frame("row").height, 25., "{rows}");
        assert_eq!(root.frame("number").y, 0., "{rows}");
        assert_eq!(root.frame("label").y, 10., "{rows}");
        for id in ["divider", "bar", "line"] {
            assert_eq!(root.frame(id).y, 0., "{id} {rows}");
            assert_eq!(root.frame(id).height, 25., "{id} {rows}");
        }
    }
    let root = baseline(&format!("VStack {{ {nested} }}"), 400., 100.);
    assert_eq!(root.frame("row").y, 0.);
    assert_eq!(root.frame("outer").y, 0.);
}

fn dimensions(frame: Frame) -> (f64, f64) {
    (frame.width, frame.height)
}

#[test]
fn aspect_height_follows_limited_width() {
    let root = Layout::new(
        r#"VStack(spacing: 0) {
    Rect().frame(width: "100%", maxWidth: 200).aspect(2).id("capped")
    Rect().frame(width: 40, minWidth: 100).aspect(2).id("raised")
}"#,
        400.,
        f64::INFINITY,
    );
    assert_eq!(dimensions(root.frame("capped")), (200., 100.));
    assert_eq!(dimensions(root.frame("raised")), (100., 50.));
}

#[test]
fn aspect_width_follows_limited_height() {
    let root = Layout::new(
        r#"HStack(spacing: 0) {
    Rect().frame(height: "100%", maxHeight: 50).aspect(2).id("capped")
    Rect().frame(height: 40, minHeight: 60).aspect(2).id("raised")
}"#,
        400.,
        200.,
    );
    assert_eq!(dimensions(root.frame("capped")), (100., 50.));
    assert_eq!(dimensions(root.frame("raised")), (120., 60.));
}

const LABEL: &str = r#"Text("aaaaaaaaaaaaaaaa").frame(minWidth: 140).id("label")"#;

#[test]
fn minimum_width_wraps_content_at_that_width() {
    for parent in ["VStack(spacing: 0, alignment: .leading)", "ZStack", "ScrollView", "Wrap"] {
        let root = Layout::new(&format!("{parent} {{ {LABEL} }}"), 70., 100.);
        assert_eq!(dimensions(root.frame("label")), (140., 16.), "{parent}");
    }
    let value = r#"Text("bbbbbbbbbbbbbbbbbbbb")"#;
    let pair = format!("{value}; {value}");
    for siblings in ["Rect().frame(width: 100, height: 10)", value, &pair] {
        let root = Layout::new(
            &format!("HStack(spacing: 0, alignment: .top) {{ {LABEL}; {siblings} }}"),
            200.,
            f64::INFINITY,
        );
        assert_eq!(dimensions(root.frame("label")), (140., 16.), "{siblings}");
    }
}

#[test]
fn text_placed_below_its_minimum_width_keeps_all_lines() {
    for source in [
        format!("List {{ {LABEL} }}"),
        format!("Grid(columns: 1) {{ {LABEL} }}"),
        format!("ViewThatFits {{ {LABEL} }}"),
        format!("VStack(alignment: .stretch) {{ {LABEL} }}"),
        format!("VStack {{ {LABEL}.fillWidth() }}"),
        format!("ZStack {{ {LABEL}.fillWidth() }}"),
    ] {
        let root = Layout::new(&source, 70., f64::INFINITY);
        assert_eq!(dimensions(root.frame("label")), (70., 32.), "{source}");
    }
}

#[test]
fn shape_aspect_does_not_depend_on_offered_height() {
    let root = Layout::new(
        r#"VStack(spacing: 0) {
    ZStack(alignment: .top) {
        Rect().fillWidth().aspect(2).id("cover")
        Rect().aspect(4).id("banner")
    }.frame(height: 300)
    HStack(spacing: 0) {
        Rect().grow().aspect(2).id("preview")
        Rect().frame(height: 150).grow()
    }
    VStack(spacing: 0) { Rect().grow().aspect(2).id("rest") }.frame(height: 40)
    ZStack { Rect().fillWidth().fillHeight().aspect(2).id("filled") }.frame(height: 30)
    LazyGrid(columns: 4, spacing: 0, cellHeight: 50) { Rect().aspect(1).id("cell") }
}"#,
        400.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("cover"), rect(0., 0., 400., 200.));
    assert_eq!(root.frame("banner"), rect(0., 0., 400., 100.));
    assert_eq!(root.frame("preview"), rect(0., 25., 200., 100.));
    assert_eq!(dimensions(root.frame("rest")), (400., 40.));
    assert_eq!(dimensions(root.frame("filled")), (400., 30.));
    assert_eq!(dimensions(root.frame("cell")), (100., 50.));
}

#[test]
fn fill_height_computes_width_from_aspect_ratio() {
    let root = Layout::new(
        r#"HStack(spacing: 0) {
    Rect().fillHeight().aspect(2).id("wide")
}.frame(width: 200, height: 60)"#,
        200.,
        60.,
    );
    assert_eq!(root.frame("wide"), rect(40., 0., 120., 60.));
}
