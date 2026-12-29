#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::access::AccessHost;
use loom_runtime::display::{Grid, HostWallpaper};
use loom_runtime::identity::InstanceId;
use loom_runtime::layout::box_model::Size;
use loom_runtime::layout::engine::TextAnswer;
use loom_runtime::layout::page::{TextHost, TextItem};
use loom_runtime::layout::rows::{Rows, is_measured};
use loom_runtime::layout::tree::{Kind, Tree};
use loom_runtime::model::{SlotId, Trust};
use loom_runtime::page::{HostPlacement, LoopPause, Page, Surface};
use loom_runtime::session::{Event, HostRows, Input};

enum Host {
    Notes,
    Header(Option<bool>),
}

impl AccessHost for Host {}

impl TextHost for Host {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
        let size = match self {
            Self::Notes => {
                let ideal = item.text.len() as f64 * 10.;
                let lines = (ideal / width.max(10.)).ceil().max(1.);
                Size { width: ideal.min(width), height: lines * 20. }
            }
            Self::Header(broke) => {
                let mut lines = 1;
                let mut line = 0.;
                let mut widest: f64 = 0.;
                for word in item.text.split_whitespace() {
                    let w = word.len() as f64 * 7.;
                    if line == 0. {
                        line = w;
                    } else if line + 7. + w <= width {
                        line += 7. + w;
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
                *broke = Some(item.text.len() as f64 * 7. > width);
                Size { width: widest.max(line).min(width).ceil(), height: lines as f64 * 17. }
            }
        };
        TextAnswer { size, reusable: true }
    }

    fn text_broke(&mut self, _: InstanceId) -> Option<bool> {
        match self {
            Self::Header(broke) => *broke,
            _ => None,
        }
    }

    fn first_baseline(&mut self, _: InstanceId) -> Option<f64> {
        matches!(self, Self::Header(_)).then_some(14.)
    }

    fn image(&mut self, _: &str) -> Size {
        match self {
            Self::Header(_) => Size { width: 20., height: 20. },
            _ => Size::default(),
        }
    }
}

fn document(source: &str) -> Vec<u8> {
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

fn open(bytes: &[u8], host: &mut Host) -> Box<Page<'static>> {
    Page::prepare_hosted(
        bytes,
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
        matches!(host, Host::Notes),
        false,
        LoopPause::FollowWindow,
        host,
    )
    .unwrap()
}

fn list(page: &Page<'_>) -> usize {
    let session = page.session();
    session.instances().iter().position(|i| session.lazy_rows(i.identity).is_some()).unwrap()
}

fn place(page: &mut Page<'_>, host: &mut Host, width: f64, height: f64, rows: Option<u32>) {
    if let Some(count) = rows {
        let node = page.session().instances()[list(page)].node.0;
        page.set_host_rows(vec![HostRows { node, range: 0..count, retained: vec![] }]);
    }
    let surface = Surface {
        viewport: Size { width, height },
        grid: Grid { factor: 1., backing: 2. },
        ..Surface::default()
    };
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
    page.place_host_frames(host, surface, options, &[], vec![], (false, 0, None)).unwrap();
}

fn placed<'a>(page: &'a Page<'_>) -> (&'a Tree, u32, &'a Rows) {
    let layout = page.snapshot().unwrap().layout;
    let element = layout.element(list(page)).unwrap();
    let tree = &layout.layout.tree;
    (tree, element, tree.rows(element))
}

#[test]
fn notes_beside_a_long_description_keep_their_wrapped_heights() {
    let bytes = document(
        r#"
        state notes = ["a long note that wraps", "short", "another long note that wraps"]
        HStack(alignment: .top) {
            List { for note, i in notes key i { Text(note) } }
            VStack { Text("a description that is as long as the notes") }
        }
    "#,
    );
    let mut page = open(&bytes, &mut Host::Notes);
    let frames = |page: &mut Page<'_>| {
        place(page, &mut Host::Notes, 300., 400., None);
        let (tree, list, rows) = placed(page);
        assert_eq!(tree.children(list), rows.elements);
        rows.elements
            .iter()
            .map(|&row| {
                let &[text] = tree.children(row) else { panic!("expected one label per row") };
                assert_eq!(tree.n(text).kind, Kind::Text);
                let frame = tree.n(text).frame;
                assert_eq!(frame.width, 146.);
                (frame.y, frame.y + frame.height)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(frames(&mut page), [(0., 40.), (40., 60.), (60., 100.)]);
    let notes = ["short", "a long note that wraps", "short"].map(Input::Text);
    page.with_session(|s| s.step(&[Event::Set(SlotId(0), Input::List(&notes))])).unwrap();
    assert_eq!(frames(&mut page), [(0., 20.), (20., 60.), (60., 80.)]);
}

#[test]
fn lazy_rows_keep_their_total_after_the_header_rewraps() {
    for (row, height, total) in [("Rect()", 0., 93.), ("Rect().frame(height: 8)", 8., 109.)] {
        let source = r#"
            state s1 = "two words"
            state c0 = 1
            VStack {
                HStack {
                    LazyVStack(spacing: 4) {
                        Text(s1)
                        for i in range(c0) {
                            ROW
                        }
                    }
                }
            }
        "#
        .replace("ROW", row);
        let bytes = document(&source);
        let mut host = Host::Header(None);
        let mut page = open(&bytes, &mut host);
        let text = Event::Set(SlotId(0), Input::Text("mixed length words that wrap at narrow widths"));
        let count = Event::Set(SlotId(1), Input::Int(2));
        place(&mut page, &mut host, 320., 800., Some(1));
        page.with_session(|s| s.step(std::slice::from_ref(&text))).unwrap();
        place(&mut page, &mut host, 320., 800., Some(1));
        place(&mut page, &mut host, 90., 800., Some(1));
        let (tree, list, rows) = placed(&page);
        let header = tree.n(tree.children(tree.host(list).unwrap())[0]);
        assert_eq!(header.kind, Kind::Text);
        assert_eq!((header.frame.width, header.frame.height), (90., 85.));
        let first_y = header.frame.y + header.frame.height + 4.;
        let first = tree.n(tree.children(rows.elements[0])[0]).frame;
        assert_eq!((first.y, first.width, first.height), (first_y, 90., height));
        assert_eq!(rows.total, first_y + first.height);

        page.with_session(|s| s.step(std::slice::from_ref(&count))).unwrap();
        place(&mut page, &mut host, 90., 800., Some(2));

        let mut fresh_host = Host::Header(None);
        let mut fresh = open(&bytes, &mut fresh_host);
        fresh.with_session(|s| s.step(&[text])).unwrap();
        fresh.with_session(|s| s.step(&[count])).unwrap();
        place(&mut fresh, &mut fresh_host, 90., 800., Some(2));
        let expected = placed(&fresh).2;
        let actual = placed(&page).2;
        assert_eq!(actual.offsets, [first_y, first_y + first.height + 4.]);
        assert_eq!(actual.offsets, expected.offsets);
        assert!(actual.heights.iter().copied().all(is_measured));
        assert_eq!(actual.heights, [height; 2]);
        assert_eq!(actual.heights, expected.heights);
        assert_eq!(actual.total, total);
        assert_eq!(actual.total, expected.total);

        page.invalidate_host_layout();
        place(&mut page, &mut host, 90., 800., Some(2));
        let rebuilt = placed(&page).2;
        assert_eq!(rebuilt.offsets, expected.offsets);
        assert_eq!(rebuilt.total, expected.total);
    }
}
