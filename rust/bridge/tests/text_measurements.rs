#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::access::AccessHost;
use loom_runtime::display::{Grid, HostWallpaper};
use loom_runtime::identity::InstanceId;
use loom_runtime::layout::box_model::Size;
use loom_runtime::layout::engine::TextAnswer;
use loom_runtime::layout::page::{TextHost, TextItem};
use loom_runtime::letters::characters;
use loom_runtime::model::{Frame, SlotId, Trust};
use loom_runtime::page::{HostPlacement, Page, Surface};
use loom_runtime::session::{Event, Input, Session};

enum Measure {
    Words,
    Wrapping,
    Widening(f64),
    Fixed,
}

struct Host {
    measure: Measure,
    calls: usize,
    widths: Vec<f64>,
    breaks: Option<(InstanceId, bool)>,
}

fn words(text: &str, width: f64) -> Size {
    let (mut widest, mut line, mut lines) = (0_f64, 0., 1.);
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        let w = characters(word).count() as f64 * 7.;
        if line == 0. {
            line = w;
        } else if line + 7. + w <= width {
            line += 7. + w;
        } else {
            widest = widest.max(line);
            lines += 1.;
            line = w;
        }
    }
    Size {
        width: widest.max(line).min(width).ceil(),
        height: lines * 17.,
    }
}

impl AccessHost for Host {}

impl TextHost for Host {
    fn projected_leaf(
        &mut self,
        session: &Session<'_>,
        at: u32,
        _: Frame,
        text: Option<(f64, bool)>,
        _: bool,
    ) -> Option<Size> {
        self.breaks = match text {
            Some((_, true)) if matches!(self.measure, Measure::Words) => {
                Some((session.instances()[at as usize].identity, false))
            }
            _ => None,
        };
        None
    }

    fn text(&mut self, item: TextItem<'_>, limit: f64) -> TextAnswer {
        self.calls += 1;
        if matches!(self.measure, Measure::Wrapping | Measure::Widening(_)) {
            self.widths.push(limit);
        }
        let count = characters(item.text).count();
        let width = count as f64 * 7.;
        let size = match self.measure {
            Measure::Words => {
                if let Some((_, broke)) = &mut self.breaks {
                    *broke = words(item.text, f64::INFINITY).width > limit;
                }
                words(item.text, limit)
            }
            Measure::Wrapping if width > limit => Size {
                width: limit - 1.,
                height: 16. * (width / limit).ceil(),
            },
            Measure::Wrapping => Size { width, height: 16. },
            Measure::Widening(step) => Size {
                width: step.min(limit),
                height: count.div_ceil(40).max(1) as f64 * 16.,
            },
            Measure::Fixed => Size {
                width: width.max(8.).min(limit),
                height: (width.max(8.) / limit.max(1.)).ceil().max(1.) * 18.,
            },
        };
        TextAnswer {
            size,
            reusable: true,
        }
    }

    fn text_broke(&mut self, id: InstanceId) -> Option<bool> {
        self.breaks
            .filter(|&(known, _)| known == id)
            .map(|(_, broke)| broke)
    }

    fn first_baseline(&mut self, _: InstanceId) -> Option<f64> {
        matches!(self.measure, Measure::Words | Measure::Fixed).then_some(14.)
    }

    fn image(&mut self, _: &str) -> Size {
        unreachable!()
    }
}

fn compile(source: &str) -> Vec<u8> {
    loom_compiler::compile(
        source,
        &Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        },
    )
    .unwrap()
    .document
    .encoded()
    .unwrap()
}

struct Layout {
    page: Box<Page<'static>>,
    host: Host,
    least_pass_limit: usize,
    measures_per_view: usize,
}

impl Layout {
    fn open(bytes: &[u8], trust: Trust, measure: Measure, initial: Option<Input<'_>>) -> Self {
        let mut host = Host {
            measure,
            calls: 0,
            widths: Vec::new(),
            breaks: None,
        };
        let initial = initial.map(|value| (SlotId(0), value));
        let mut page = Page::prepare_hosted(
            bytes,
            trust,
            initial.as_slice(),
            None,
            &[],
            Default::default(),
            Surface::default(),
            None,
            Vec::new(),
            (HostWallpaper::Plain, 0),
            true,
            false,
            false,
            Default::default(),
            &mut host,
        )
        .unwrap();
        page.with_session(|s| s.step_at(0., Vec::new(), false, false, false))
            .unwrap();
        Self {
            page,
            host,
            least_pass_limit: 16_384,
            measures_per_view: 64,
        }
    }

    fn set(&mut self, value: Input<'_>) {
        self.page
            .with_session(|s| s.step(&[Event::Set(SlotId(0), value)]))
            .unwrap();
    }

    fn place(&mut self, width: f64, height: f64) {
        let surface = Surface {
            viewport: Size { width, height },
            grid: Grid {
                factor: 1.,
                backing: 2.,
            },
            ..Surface::default()
        };
        let options = HostPlacement {
            heights: Vec::new(),
            curve: None,
            holds_hidden_pages: false,
            resize: false,
            reflow: false,
            fractional: false,
            margin: 250.,
            least_pass_limit: self.least_pass_limit,
            measures_per_view: self.measures_per_view,
        };
        self.page
            .place_host_frames(
                &mut self.host,
                surface,
                options,
                &[],
                Vec::new(),
                (false, 0, None),
            )
            .unwrap();
    }

    fn measured(&self) -> usize {
        self.page.snapshot().unwrap().layout.layout.measure_count
    }

    fn named_frame(&self, name: &str) -> Frame {
        let at = self.page.named_instance(name).unwrap();
        let layout = self.page.snapshot().unwrap().layout;
        layout
            .layout
            .tree
            .n(layout.element(at as usize).unwrap())
            .frame
    }

    fn frames(&self) -> Vec<Frame> {
        let snapshot = self.page.snapshot().unwrap();
        let layout = snapshot.layout;
        (0..snapshot.session.instances().len())
            .map(|i| layout.layout.tree.n(layout.element(i).unwrap()).frame)
            .collect()
    }
}

#[test]
fn deeply_nested_views_take_a_bounded_number_of_measurements() {
    for levels in [12, 48] {
        let mut view =
            r#"Text("some words that need several lines in a narrow column")"#.to_owned();
        for level in (0..levels).rev() {
            view = if level % 2 == 0 {
                format!("HStack(align: .firstBaseline) {{\n{view}\nText(\"b\")\n}}.margin(2)")
            } else {
                format!("HStack {{\n{view}\nText(\"some more words\")\n}}.frame(maxWidth: 300)")
            };
        }
        let mut layout = Layout::open(&compile(&view), Trust::Untrusted, Measure::Words, None);
        layout.place(390., 800.);
        let views = layout.page.snapshot().unwrap().session.instances().len();
        let measured = layout.measured();
        assert!(
            measured <= 16_384.max(64 * views) + 2 * views,
            "{levels} levels took {measured} measurements"
        );
        layout.place(390., 800.);
        assert_eq!(layout.measured(), measured);
    }
}

#[test]
fn alternating_sizes_never_use_up_the_pass_limit() {
    let bytes = compile(
        r#"HStack {
    Text("a few words that need several lines")
    VStack { Text("some more words that need several lines").grow(1) Text("b") }.grow(1)
    Text("and the last words")
}"#,
    );
    let mut layout = Layout::open(&bytes, Trust::Untrusted, Measure::Words, None);
    layout.least_pass_limit = 60;
    layout.measures_per_view = 0;
    for round in 0..150 {
        let width = [120., 200., 280.][round % 3];
        layout.place(width, 400.);
        let mut fresh = Layout::open(&bytes, Trust::Untrusted, Measure::Words, None);
        fresh.place(width, 400.);
        assert_eq!(layout.frames(), fresh.frames(), "round {round}");
    }
    assert!(layout.measured() > 60);
}

#[test]
fn growing_text_is_shaped_at_its_widest_size_first() {
    let bytes = compile(
        r#"state answer = ""
VStack(alignment: .leading, spacing: 0) {
    Text(answer)
    Rect().frame(height: 10)
}"#,
    );
    let mut layout = Layout::open(&bytes, Trust::App, Measure::Wrapping, None);
    for words in [31, 32, 40] {
        layout.host.widths.clear();
        layout.set(Input::Text(&"word ".repeat(words)));
        layout.place(200., 1000.);
        if words > 31 {
            let widths = &layout.host.widths;
            assert_eq!(widths.first(), Some(&200.), "{words} words: {widths:?}");
            assert!(widths.contains(&199.), "{words} words: {widths:?}");
        }
    }
}

#[test]
fn growing_text_inside_a_max_width_container_skips_stale_narrow_width() {
    let bytes = compile(
        r#"state answer = ""
HStack(spacing: 8, alignment: .bottom) {
    Rect().frame(width: 34, height: 34)
    VStack(spacing: 6, alignment: .leading) {
        Text(answer)
        Rect().frame(width: 21, height: 5)
    }.padding(h: 12, v: 8).frame(maxWidth: 380)
    Spacer()
}.padding(h: 12, v: 4)"#,
    );
    let mut layout = Layout::open(&bytes, Trust::App, Measure::Widening(340.), None);
    let mut previous = None;
    for (count, width) in [(120, 340.), (160, 348.), (200, 354.), (240, 356.)] {
        let text = "a".repeat(count);
        layout.host.widths.clear();
        layout.host.measure = Measure::Widening(width);
        layout.set(Input::Text(&text));
        layout.place(520., 1000.);
        let mut fresh = Layout::open(
            &bytes,
            Trust::App,
            Measure::Widening(width),
            Some(Input::Text(&text)),
        );
        fresh.place(520., 1000.);
        assert_eq!(layout.frames(), fresh.frames());
        if let Some(stale) = previous {
            let widths = &layout.host.widths;
            assert_eq!(widths.first(), Some(&356.), "{count}: {widths:?}");
            assert!(
                !widths.contains(&stale),
                "{count}, stale {stale}: {widths:?}"
            );
        }
        previous = Some(width);
    }
}

#[test]
fn max_width_clamping_reuses_measurement_in_an_hstack() {
    let bytes = compile(
        r#"state wide = true
ScrollView {
    HStack(spacing: 8) {
        Rect().frame(width: 34, height: 34)
        VStack(spacing: 4, alignment: .leading) {
            Text(wide ? "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen" : "short")
            Rect().frame(height: 10)
        }.padding(h: 12, v: 8).frame(maxWidth: 380).id("bubble")
        Spacer()
    }
}"#,
    );
    let mut layout = Layout::open(&bytes, Trust::App, Measure::Words, None);
    layout.place(520., 600.);
    let bubble = layout.page.named_instance("bubble").unwrap() as usize;
    let frame = layout.named_frame("bubble");
    assert_eq!(frame.width, 380.);
    let measured = layout.measured();
    let calls = layout.host.calls;
    let identity = layout.page.snapshot().unwrap().session.instances()[bubble].identity;
    for width in [380., 450.] {
        let proposal = Size {
            width,
            height: f64::INFINITY,
        };
        let (actual, ..) = layout
            .page
            .host_element(&mut layout.host, Some(identity), proposal, None, false)
            .unwrap();
        assert_eq!(
            actual,
            Size {
                width: frame.width,
                height: frame.height
            }
        );
    }
    assert_eq!(layout.measured(), measured);
    assert_eq!(layout.host.calls, calls);
    for wide in [false, true] {
        layout.set(Input::Bool(wide));
        layout.place(520., 600.);
        let mut fresh = Layout::open(&bytes, Trust::App, Measure::Words, Some(Input::Bool(wide)));
        fresh.place(520., 600.);
        assert_eq!(layout.named_frame("bubble"), fresh.named_frame("bubble"));
    }
}

#[test]
fn shrink_order_and_baseline_alignment_agree_across_repeated_layouts() {
    let bytes = compile(
        r#"state step = 0
VStack(spacing: 4) {
    HStack(spacing: 4, align: "firstBaseline") {
        Text("Alpha beta gamma delta").priority(step % 2 == 0 ? 1 : 0)
        Text("Epsilon zeta eta theta").priority(0)
        Text("Iota kappa lambda mu").priority(step % 2 == 0 ? 0 : 2)
        Text("Nu xi omicron pi").priority(1)
    }
    HStack(spacing: 4, align: "firstBaseline") {
        Text("Short")
        Text("Medium text line")
        Text("Another wide text item")
    }
}"#,
    );
    let mut layout = Layout::open(&bytes, Trust::Untrusted, Measure::Fixed, None);
    let mut frames = Vec::new();
    for step in 0..6 {
        if step > 0 {
            layout.set(Input::Int(step));
        }
        layout.place(220., 200.);
        frames.push(layout.frames().into_iter().skip(1).collect::<Vec<_>>());
    }
    assert_eq!(frames[0], frames[2]);
    assert_eq!(frames[2], frames[4]);
    assert_eq!(frames[1], frames[3]);
    assert_eq!(frames[3], frames[5]);
}
