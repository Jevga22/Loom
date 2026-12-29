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
    model::{Frame, SlotId, Trust, Value},
    page::{HostPlacement, Page, Surface},
    session::{EvaluatedProperty, Event, Input},
    values::Values,
};

struct Words;
impl AccessHost for Words {}
impl TextHost for Words {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
        self.measure(item.text, width, 13.)
    }

    fn styled_text(
        &mut self,
        item: TextItem<'_>,
        width: f64,
        values: Values<'_>,
        props: &[EvaluatedProperty],
    ) -> TextAnswer {
        let size = props.iter().rev().find(|p| p.key == 25).and_then(|p| values.double(p.value)).unwrap_or(13.);
        self.measure(item.text, width, size)
    }

    fn image(&mut self, _: &str) -> Size {
        Size { width: 20., height: 20. }
    }
}

impl Words {
    fn measure(&self, text: &str, width: f64, size: f64) -> TextAnswer {
        let advance = size / 2.;
        let (mut lines, mut line, mut widest) = (1., 0_f64, 0_f64);
        for word in text.split(' ').filter(|w| !w.is_empty()) {
            let w = word.chars().count() as f64 * advance;
            if line == 0. {
                line = w;
            } else if line + advance + w <= width {
                line += advance + w;
            } else {
                widest = widest.max(line);
                lines += 1.;
                line = w;
            }
        }
        TextAnswer {
            size: Size { width: widest.max(line).min(width).ceil(), height: lines * (size + 4.) },
            reusable: true,
        }
    }
}

fn compile(source: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap()
}

struct Layout(Box<Page<'static>>);
impl Layout {
    fn open(bytes: &[u8], initial: &[(SlotId, Input<'_>)]) -> Self {
        Self(
            Page::prepare_hosted(
                bytes,
                Trust::Untrusted,
                initial,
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
                &mut Words,
            )
            .unwrap(),
        )
    }

    fn set(&mut self, value: Input<'_>) {
        self.set_slot(0, value);
    }

    fn set_slot(&mut self, slot: u32, value: Input<'_>) {
        self.0.with_session(|s| s.step(&[Event::Set(SlotId(slot), value)])).unwrap();
    }

    fn count(&self) -> usize {
        self.0.snapshot().unwrap().layout.layout.measure_count
    }

    fn place(&mut self, width: f64, height: f64) {
        let surface = Surface {
            viewport: Size { width, height },
            grid: Grid { factor: 1., backing: 2. },
            ..Default::default()
        };
        let options = HostPlacement {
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
        self.0.place_host_frames(&mut Words, surface, options, &[], vec![], (false, 0, None)).unwrap();
    }

    fn frames(&self) -> Vec<Frame> {
        let layout = self.0.snapshot().unwrap().layout;
        let tree = &layout.layout.tree;
        let mut stack = vec![layout.root()];
        let mut frames = vec![];
        while let Some(e) = stack.pop() {
            let f = tree.n(e).frame;
            frames.push(f);
            stack.extend(tree.children(e).iter().rev());
        }
        frames
    }
}

fn fresh(bytes: &[u8], initial: &[(SlotId, Input<'_>)], width: f64, height: f64) -> Vec<Frame> {
    let mut page = Layout::open(bytes, initial);
    page.place(width, height);
    page.frames()
}

#[test]
fn panel_morph_measures_only_panel_and_parent_after_warmup() {
    let bytes = compile(
        r#"
state open = false
VStack(align: .leading) {
    VStack(spacing: 4) {
        for i in range(0, 12) {
            Text("Item \(i) with a few words").frame(maxWidth: .infinity)
        }
    }
    .padding(12)
    .frame(width: open ? 360 : 120, height: open ? 600 : 200)
}
"#,
    );
    let mut page = Layout::open(&bytes, &[]);
    page.place(400., 800.);
    let mut warm = 0;
    for step in 0..8 {
        let open = Input::Bool(step % 2 == 0);
        page.set(open);
        if step == 1 {
            warm = page.count();
        }
        page.place(400., 800.);
        assert_eq!(page.frames(), fresh(&bytes, &[(SlotId(0), open)], 400., 800.), "step {step}");
    }
    assert_eq!(page.count() - warm, 2 * 7);
}

const WIDTH_PAGE: &str = r#"
state tick = 0
state wide = false
state big = false
state count = 3
state label = "alpha"
VStack(spacing: 4) {
    HStack {
        Text("\(label) \(tick)")
        Text("beta gamma delta").font(size: big ? 18 : 13)
        Spacer()
        Text("x")
    }
    HStack {
        Text("a long sentence that will need to wrap in narrow widths \(tick % 7)")
        Text("tail words here").priority(1)
    }.padding(6)
    ViewThatFits {
        HStack { Text("first option is wide"); Text("really wide indeed") }
        VStack { Text("first option"); Text("stacked") }
    }
    HStack {
        ZStack {
            Circle().frame(width: 20, height: 20)
            Text("\(tick % 100)").padding(h: 2)
        }
        VStack(align: .leading) {
            Text("name \(label)").font(size: big ? 15 : 13)
            Text("status line that can wrap \(wide ? "with more words" : "")")
        }
        Spacer()
    }
    for i in range(count) {
        HStack {
            VStack(align: .leading) {
                Text("row \(i) title")
                Text("subtitle \(wide ? "wider text" : "s")")
            }
            Spacer()
            Text("\(i * tick % 13)")
        }
    }
    Text("fixed width").frame(width: wide ? 80 : 60)
    HStack {
        Text("one two three")
        Text("four five six seven")
    }.frame(maxWidth: wide ? 300 : 150)
    Text("centered words that wrap").frame(maxWidth: .infinity).padding(h: big ? 20 : 8)
    VStack(spacing: 2) {
        Text("tinted \(label)").foreground(tick % 2 == 0 ? .red : .blue)
        HStack { Text(tick % 3 == 0 ? "a bb ccc dddd eeeee" : "a b") }.frame(maxWidth: .infinity)
        VStack {
            Text("nested \(tick % 4 == 0 ? "row with several words" : "row")").opacity(wide ? 0.5 : 1)
            Text("steady words here")
        }.background(big ? .red : .blue)
    }.padding(3)
}
"#;

#[test]
fn alternating_widths_are_mostly_answered_from_the_cache() {
    let bytes = compile(WIDTH_PAGE);
    let mut page = Layout::open(&bytes, &[]);
    let widths = [400., 180.];
    page.place(widths[0], 900.);
    let cold = page.count();
    page.place(widths[1], 900.);
    let warm = page.count();
    for round in 0..6 {
        let width = widths[round % 2];
        page.place(width, 900.);
        assert_eq!(page.frames(), fresh(&bytes, &[], width, 900.), "width {width}");
    }
    assert!((page.count() - warm) * 10 < cold * 6);
}

#[test]
fn random_widths_and_changes_match_a_fresh_layout() {
    let bytes = compile(WIDTH_PAGE);
    let seeds = std::env::var("MEASURE_FUZZ_SEEDS").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(12);
    for seed in 0..seeds {
        let mut state = 0x5eed_cafe_f00d_1234u64.wrapping_add(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut next = |bound: usize| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((state >> 33) % bound as u64) as usize
        };
        let mut page = Layout::open(&bytes, &[]);
        let mut width = 260.;
        page.place(width, 1200.);
        let mut hits = 0;
        for step in 0..600 {
            match next(7) {
                0 | 1 => width = [120., 175.5, 260., 400.][next(4)],
                choice @ (2 | 3) => {
                    let slot = choice - 1;
                    let Value::Bool(flag) = page.0.session().state()[slot] else { panic!("expected a flag") };
                    page.set_slot(slot as u32, Input::Bool(!flag));
                }
                4 => page.set_slot(3, Input::Int(next(5) as i64)),
                5 => page.set_slot(4, Input::Text(["alpha", "be", "gamma delta epsilon"][next(3)])),
                _ => page.set(Input::Int(next(1000) as i64)),
            }
            let before = page.count();
            page.place(width, 1200.);
            if page.count() == before {
                hits += 1;
            }
            let session = page.0.session();
            let initial = session
                .state()
                .iter()
                .enumerate()
                .map(|(i, &value)| {
                    let input = match value {
                        Value::Bool(b) => Input::Bool(b),
                        Value::Int(n) => Input::Int(n),
                        Value::String(id) => Input::Text(session.values().string(id).unwrap()),
                        other => panic!("unexpected state {other:?}"),
                    };
                    (SlotId(i as u32), input)
                })
                .collect::<Vec<_>>();
            assert_eq!(page.frames(), fresh(&bytes, &initial, width, 1200.), "seed {seed} step {step}");
        }
        assert!(hits > 0, "seed {seed}");
    }
}

#[test]
fn sibling_paint_change_does_not_keep_stale_ancestor_widths() {
    let bytes = compile(
        r#"
state step = 0
VStack {
    VStack {
        Text("paint").foreground(step > 0 ? .red : .blue)
        HStack { Text(step > 0 ? "a bb ccc dddd eeeee ffffff" : "a") }.frame(maxWidth: .infinity)
        Text("below")
    }.padding(4)
}
"#,
    );
    let mut page = Layout::open(&bytes, &[]);
    for width in [60., 400., 60., 400.] {
        page.place(width, 800.);
    }
    page.set(Input::Int(1));
    for width in [400., 60., 400.] {
        page.place(width, 800.);
        assert_eq!(page.frames(), fresh(&bytes, &[(SlotId(0), Input::Int(1))], width, 800.), "width {width}");
    }
}
