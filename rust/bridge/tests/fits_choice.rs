#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::access::AccessHost;
use loom_runtime::display::{Grid, HostWallpaper};
use loom_runtime::identity::InstanceId;
use loom_runtime::layout::box_model::Size;
use loom_runtime::layout::engine::TextAnswer;
use loom_runtime::layout::page::{TextHost, TextItem};
use loom_runtime::layout::style::flag;
use loom_runtime::layout::tree::{Kind, NIL, Tree, bit};
use loom_runtime::model::{Frame, SlotId, Trust};
use loom_runtime::page::{HostPlacement, Page, Surface};
use loom_runtime::session::{Event, Input};

#[derive(Clone, Copy)]
enum Metrics {
    Reset,
    Alternatives,
}

impl AccessHost for Metrics {}

impl TextHost for Metrics {
    fn text(&mut self, item: TextItem<'_>, limit: f64) -> TextAnswer {
        let size = match self {
            Self::Reset => Size { width: (item.text.chars().count() as f64 * 6.5).min(limit), height: 17. },
            Self::Alternatives => {
                let natural = item.text.len() as f64 * 7.25;
                let lines = if natural <= limit { 1. } else { (natural / limit.max(1.)).ceil() };
                Size { width: natural.min(limit), height: 13.5 * lines }
            }
        };
        TextAnswer { size, reusable: true }
    }

    fn text_broke(&mut self, _: InstanceId) -> Option<bool> {
        matches!(self, Self::Reset).then_some(false)
    }

    fn first_baseline(&mut self, _: InstanceId) -> Option<f64> {
        matches!(self, Self::Alternatives).then_some(9.25)
    }

    fn image(&mut self, _: &str) -> Size {
        match self {
            Self::Reset => Size { width: 20., height: 20. },
            Self::Alternatives => Size { width: 19.5, height: 16.25 },
        }
    }
}

struct Screen {
    page: Box<Page<'static>>,
    surface: Surface,
    host: Metrics,
}

impl Screen {
    fn open(source: &str, mut host: Metrics, width: f64, height: f64) -> Self {
        let bytes = loom_compiler::compile(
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
        .unwrap();
        let surface = Surface {
            viewport: Size { width, height },
            grid: Grid { factor: 1., backing: 2. },
            ..Surface::default()
        };
        let page = Page::prepare_hosted(
            &bytes,
            Trust::Untrusted,
            &[],
            None,
            &[],
            Default::default(),
            surface,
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
        let mut screen = Self { page, surface, host };
        screen.place();
        screen
    }

    fn place(&mut self) {
        let options = HostPlacement {
            curve: None,
            heights: vec![],
            holds_hidden_pages: false,
            resize: false,
            reflow: false,
            margin: 250.,
            least_pass_limit: 16_384,
            measures_per_view: 64,
            fractional: false,
        };
        self.page
            .place_host_frames(&mut self.host, self.surface, options, &[], vec![], (false, 0, None))
            .unwrap();
        self.page.session().host_changes(None);
    }

    fn update(&mut self, slot: u32, value: Input<'_>) {
        let revision = self.page.session().revision();
        self.page.with_session(|s| s.step(&[Event::Set(SlotId(slot), value)])).unwrap();
        let session = self.page.session();
        assert_ne!(session.revision(), revision);
        if let Some((changed, paint_only)) = session.host_changes(Some(revision)) {
            assert!(!paint_only && !changed.is_empty());
        }
        self.place();
    }

    fn tree(&self) -> &Tree {
        &self.page.snapshot().unwrap().layout.layout.tree
    }

    fn root(&self) -> u32 {
        self.page.snapshot().unwrap().layout.element(0).unwrap()
    }
}

#[test]
fn emptying_the_loop_resets_the_choice() {
    let mut screen = Screen::open(
        r#"
        state c0 = 2
        VStack {
            ViewThatFits {
                for i in range(c0) {
                    VStack { Text("two words") }.frame(width: 60)
                    Circle()
                }
            }.frame(width: "50%")
        }
    "#,
        Metrics::Reset,
        90.,
        800.,
    );
    let fits = screen.tree().children(screen.root())[0];
    assert_eq!(screen.tree().n(fits).kind, Kind::Fits);
    assert_eq!(screen.tree().n(fits).choice, 1);
    screen.update(0, Input::Int(0));
    let tree = screen.tree();
    assert_eq!(tree.children(screen.root())[0], fits);
    assert!(tree.n(fits).has(bit::LAID));
    assert_eq!(tree.n(fits).laid.len(), 0);
    assert_eq!(tree.chosen(fits), NIL);
    assert_eq!(tree.n(fits).choice, 0);
}

#[test]
fn any_flexible_alternative_redistributes_the_height() {
    let fixed = "Rect().frame(width: 30, height: 10)";
    for (children, grows) in [
        (format!("{fixed}.grow(flexible ? 1 : 0)"), true),
        (format!("{fixed}.frame(maxHeight: flexible ? .infinity : nil)"), true),
        (format!("{fixed}\nRect().grow(1).hidden(!flexible)"), false),
        (format!("{fixed}\nif flexible {{ Rect().grow(1) }}"), false),
        (format!("{fixed}\nSpacer().frame(height: flexible ? nil : 5)"), false),
        (format!("{fixed}\nViewThatFits {{ Rect().grow(flexible ? 1 : 0) }}"), false),
    ] {
        let source = format!(
            "state flexible = false\nVStack(spacing: 0) {{ ViewThatFits {{ {children} }}\nSpacer() }}"
        );
        let mut screen = Screen::open(&source, Metrics::Alternatives, 200., 100.);
        let &[fits, spacer] = screen.tree().children(screen.root()) else { panic!("{source}") };
        for flexible in [true, false, true] {
            screen.update(0, Input::Bool(flexible));
            let tree = screen.tree();
            assert_eq!(tree.children(screen.root()), [fits, spacer], "{source}");
            let height = if flexible { 50. } else { 10. };
            assert_eq!(tree.n(fits).frame.height, height, "{source}");
            assert!(tree.n(fits).has(bit::LAID));
            let first = tree.id(tree.n(fits).laid, 0);
            assert_eq!(tree.n(first).frame.height, if grows { height } else { 10. }, "{source}");
            let frame = tree.n(spacer).frame;
            assert_eq!([frame.y, frame.y + frame.height], [height, 100.], "{source}");
        }
    }
}

#[test]
fn a_hidden_alternative_keeps_its_frame_while_an_unchosen_one_is_cleared() {
    let mut screen = Screen::open(
        r#"
        state wide = false
        state hide = false
        ViewThatFits {
            Text("a").frame(minWidth: wide ? 60 : 24).padding(h: 2)
            Text("bb").frame(minWidth: 16).hidden(hide)
        }
    "#,
        Metrics::Alternatives,
        40.,
        20.,
    );
    let fits = screen.root();
    let &[first, second] = screen.tree().children(fits) else { panic!("expected two alternatives") };
    let bits = |f: Frame| [f.x, f.y, f.width, f.height].map(f64::to_bits);
    let check = |tree: &Tree, choice, a, b| {
        assert_eq!(tree.children(fits), [first, second]);
        assert_eq!(tree.n(fits).choice, choice);
        assert_eq!(bits(tree.n(first).frame), bits(a));
        assert_eq!(bits(tree.n(second).frame), bits(b));
    };
    let frame = |width| Frame { x: 0., y: 0., width, height: 13.5 };
    check(screen.tree(), 0, frame(24.), Frame::default());
    screen.update(0, Input::Bool(true));
    check(screen.tree(), 1, Frame::default(), frame(16.));
    screen.update(1, Input::Bool(true));
    assert!(screen.tree().style(second).has(flag::HIDDEN));
    check(screen.tree(), 0, frame(40.), frame(16.));
}
