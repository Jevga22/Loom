use super::super::{DesktopMeasurer, NativePage, desktop_text};
use super::*;
use crate::desktop::{
    media,
    text::tests::{self as engine, SetLine},
};
use loom_compiler::{Options, libraries::Libraries};
use loom_render::{
    Kind,
    bindings::PageResources,
    list::Trust,
    runtime::{Op, Page, PageSurface, Size, Snapshot},
    text::{FirstLineIndent, LineGrid},
};
use loom_runtime::{environment::Environment, host::PureHost, session::Input};
use std::sync::Mutex;

const FUNCTIONS: &str = "import text\nfunc show(v) = join(map(v, n => str(n)), \"|\")\n";
const VIEW: [f64; 2] = [400.; 2];

type Read = (&'static str, f32, f32, u32, f32);

#[derive(Default)]
struct Host {
    grid: Option<Grid>,
    asked: Mutex<Vec<(f64, i64)>>,
    read: Mutex<Vec<Read>>,
}

impl Host {
    fn of(grid: Grid) -> Self {
        Self {
            grid: Some(grid),
            ..Self::default()
        }
    }

    fn reads(query: &TextQuery<'_>) -> Result<Vec<Read>, Error> {
        let look = Look::new(query.values, query.font)?;
        let looks = match query.text {
            Value::List(items) => {
                let items = query.values.list(items).map_err(|_| Error::Index)?;
                items
                    .iter()
                    .map(|&item| look.of_run(query.values, item))
                    .collect::<Result<Vec<_>, _>>()?
            }
            _ => vec![look],
        };
        looks
            .iter()
            .map(|look| {
                look.face(query.values)
                    .map(|(face, kern)| (face.family, face.size, face.weight, face.flags, kern))
            })
            .collect()
    }
}

impl PureHost for Host {
    fn text_facts(&self, query: &TextQuery<'_>) -> Option<TextFacts> {
        self.asked
            .lock()
            .unwrap()
            .push((query.max_width, query.line_limit));
        *self.read.lock().unwrap() = Self::reads(query).unwrap();
        match &self.grid {
            Some(grid) => grid.facts(query).ok(),
            None => answer(query),
        }
    }

    fn reply(
        &self,
        _: &str,
        _: Values<'_>,
        _: &[Value],
    ) -> loom_runtime::values::Result<Option<Input<'_>>> {
        Ok(None)
    }
}

#[derive(Default)]
struct Grid {
    lines: &'static [&'static [&'static str]],
    trailing: usize,
    joined_glyphs: usize,
    is_truncated: bool,
    is_backwards: bool,
}

impl Grid {
    fn facts(&self, query: &TextQuery<'_>) -> Result<TextFacts, Error> {
        let text = query.values.text(query.text).map_err(|_| Error::Index)?;
        let bytes = |start: usize, end: usize| TableRange {
            start: start as u32,
            count: (end - start) as u32,
        };
        let face = resources::Face {
            family: "Grid",
            size: 13.,
            weight: 400.,
            flags: 0,
            color: 0,
        };
        engine::set_metrics(face.family, face.size, face.weight, [12.5, 3.5]);
        let span = resources::Span {
            bytes: bytes(0, text.len()),
            face,
            gap: 0.,
            kern: 0.,
            attachment: None,
        };
        let mut cache = resources::Paragraphs::default();
        let mut laid = desktop_rows::faces(
            &mut cache,
            &text,
            vec![span],
            face,
            f64::INFINITY,
            FirstLineIndent::new(0., f64::INFINITY, false),
            Default::default(),
            usize::MAX,
            Cut::End,
            Flow::Shaped,
        )?;
        laid.grid = LineGrid::field_line(18., 13.);
        laid.rows.clear();
        let (mut lines, mut end) = (Vec::new(), 0);
        for (i, letters) in self.lines.iter().enumerate() {
            let start = end;
            let mut glyphs = Vec::new();
            end += letters.iter().map(|letter| letter.len()).sum::<usize>();
            let mut byte = start;
            for letter in *letters {
                let next = byte + letter.len();
                let x = if self.is_backwards {
                    end - next
                } else {
                    byte - start
                };
                let count = if letter.chars().count() > 1 {
                    self.joined_glyphs.max(1)
                } else {
                    1
                };
                glyphs.extend(vec![(byte - start, x as f32 * 10.); count]);
                byte = next;
            }
            if self.is_backwards {
                glyphs.reverse();
            }
            let is_last = i + 1 == self.lines.len();
            let is_cut = is_last && self.is_truncated;
            let advance = (end - start) as f32 * 10.;
            let width = match (is_cut, is_last) {
                (true, _) => advance + 6.,
                (_, true) => advance,
                _ => advance - self.trailing as f32 * 10.,
            };
            laid.rows.push(resources::Row {
                bytes: bytes(start, end),
                cut: is_cut.then(|| bytes(end, end)),
            });
            lines.push(SetLine {
                bytes: start..end,
                glyphs,
                advance,
                width,
                is_backwards: self.is_backwards,
                ends_in_ellipsis: is_cut,
            });
        }
        engine::set_lines(laid.block.handle(), lines);
        Reader {
            laid: &laid,
            text: &text,
            request: None,
            is_one_line: false,
            flow: Flow::Shaped,
        }
        .facts(query)
    }
}

fn opened<T>(
    host: &Host,
    source: &str,
    [width, height]: [f64; 2],
    scale: f64,
    look: impl FnOnce(&Snapshot<'_, '_>) -> T,
) -> T {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let bytes = loom_compiler::compile(source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap();
    let mut measurer = DesktopMeasurer::new(scale);
    let mut surface = PageSurface {
        viewport: Size { width, height },
        ..Default::default()
    };
    surface.grid.backing = scale;
    let environment = Environment::default().with_pure_host(host);
    let page = Page::open_owned_with_environment(
        &bytes,
        Trust::App,
        &[],
        &[],
        environment,
        surface,
        &mut measurer,
    )
    .unwrap();
    look(&page.snapshot().unwrap())
}

struct Drawn {
    text: String,
    face: (&'static str, f64),
    size: [f64; 2],
    baseline: f64,
    lines: Vec<(u32, u32)>,
}

impl Drawn {
    fn widths(&self) -> Vec<f64> {
        self.lines
            .iter()
            .map(|&(block, line)| f64::from(text::loom_text_line_width(block, line)))
            .collect()
    }
}

fn drawn<T>(source: &str, size: [f64; 2], scale: f64, look: impl FnOnce(&Drawn) -> T) -> T {
    opened(&Host::default(), source, size, scale, |snapshot| {
        let mut asked = Vec::new();
        PageResources::default()
            .text
            .prepare(snapshot, |request, _| {
                let face = face(&request)?;
                asked.push((request.text, (face.family, decimal(face.size))));
                Ok(())
            })
            .unwrap();
        let mut native = NativePage::default();
        let scene = native.proof_scene(snapshot).unwrap();
        let mut shown = Vec::new();
        for (i, layer) in snapshot.display.layers.iter().enumerate() {
            for &op in snapshot.display.ops(i) {
                let Op::Text {
                    frame,
                    color,
                    align,
                } = op
                else {
                    continue;
                };
                shown.push((
                    frame,
                    scene
                        .frame()
                        .resources
                        .text(layer, frame, color, align)
                        .unwrap(),
                ));
            }
        }
        let ([(text, face)], [(frame, lines)]) = (&asked[..], &shown[..]) else {
            panic!("{source}")
        };
        look(&Drawn {
            text: text.clone(),
            face: *face,
            size: [frame.width, frame.height],
            baseline: f64::from(lines[0].baseline) - frame.y,
            lines: lines.iter().map(|line| (line.block, line.line)).collect(),
        })
    })
}

fn texts(snapshot: &Snapshot<'_, '_>) -> Vec<String> {
    let (session, values) = (snapshot.session, snapshot.session.values());
    let texts = session
        .instances()
        .iter()
        .filter(|item| item.kind == Kind::Text as u8);
    let shown = |properties: &[EvaluatedProperty]| {
        properties.iter().find_map(|p| match p.value {
            Value::String(id) => values.string(id).ok().map(str::to_owned),
            _ => None,
        })
    };
    texts
        .map(|item| shown(item.properties.slice(session.properties()).unwrap()).unwrap())
        .collect()
}

fn asked<const N: usize>(host: &Host, head: &str, lists: [&str; N]) -> [String; N] {
    let (lets, tops): (Vec<_>, Vec<_>) = head.lines().partition(|line| line.starts_with("let "));
    let shown: String = lists
        .iter()
        .map(|list| format!("Text(\"=\" + show({list}))\n"))
        .collect();
    let source = format!(
        "{FUNCTIONS}{}\nVStack {{\n{}\n{shown}}}",
        tops.join("\n"),
        lets.join("\n")
    );
    let shown = opened(host, &source, VIEW, 1., texts);
    let shown: Vec<_> = shown
        .iter()
        .map(|text| text.strip_prefix('=').unwrap().to_owned())
        .collect();
    shown.try_into().unwrap()
}

fn columns<const N: usize>(host: &Host, call: &str, names: [&str; N]) -> [String; N] {
    let lists = names.map(|name| format!("map({call}, c => c.{name})"));
    asked(host, "", lists.each_ref().map(String::as_str))
}

fn real<const N: usize>(head: &str, lists: [&str; N]) -> [String; N] {
    let _guard = installed();
    asked(&Host::default(), head, lists)
}

fn installed() -> std::sync::MutexGuard<'static, ()> {
    let guard = media::tests::exclusive();
    engine::install_with_system_fonts();
    guard
}

fn numbers(list: &str) -> Vec<f64> {
    if list.is_empty() {
        Vec::new()
    } else {
        list.split('|')
            .map(|n| n.parse().unwrap_or_else(|_| panic!("{list}")))
            .collect()
    }
}

#[track_caller]
fn near(shown: &[f64], expected: &[f64], within: f64) {
    let is_near = shown.len() == expected.len()
        && shown
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() <= within);
    assert!(is_near, "{shown:?} {expected:?}");
}

#[test]
fn clusters_follow_the_lines() {
    let _guard = installed();
    let grid = Host::of(Grid {
        lines: &[&["a", "b", " "], &["c", "é"]],
        trailing: 1,
        ..Grid::default()
    });
    let names = [
        "text",
        "index",
        "line",
        "caret",
        "caretEnd",
        "width",
        "top",
        "baseline",
        "glyphIndex",
    ];
    assert_eq!(
        columns(&grid, "text.clusters(\"ab cé\", 13)", names),
        [
            "a|b| |c|é",
            "0|1|2|3|4",
            "0|0|0|1|1",
            "0|10|20|0|10",
            "10|20|30|10|30",
            "10|10|10|10|20",
            "0|0|0|18|18",
            "13|13|13|31|31",
            "0|1|2|0|1",
        ]
    );
    let space = Host::of(Grid {
        lines: &[&[" "]],
        ..Grid::default()
    });
    assert_eq!(
        columns(&space, "text.clusters(\" \", 13)", ["width"]),
        ["10"]
    );
    assert_eq!(
        asked(&Host::default(), "", ["[text.clusters(\"\", 13) == []]"]),
        ["true"]
    );
}

#[test]
fn a_truncated_line_ends_with_the_ellipsis() {
    let _guard = installed();
    let grid = Host::of(Grid {
        lines: &[&["a", "b", "c"]],
        is_truncated: true,
        ..Grid::default()
    });
    let shown = columns(
        &grid,
        "text.clusters(\"abcdef\", 13, 36, 1)",
        ["text", "truncation", "index", "caretEnd", "x"],
    );
    assert_eq!(
        shown,
        [
            "a|b|c|…",
            "false|false|false|true",
            "0|1|2|-1",
            "10|20|30|36",
            "0|10|20|30"
        ]
    );
    assert_eq!(grid.asked.lock().unwrap().last(), Some(&(36., 1)));
}

#[test]
fn characters_of_one_glyph_are_one_cluster() {
    let _guard = installed();
    let grid = Host::of(Grid {
        lines: &[&["a", "fi", "b", " "]],
        ..Grid::default()
    });
    let shown = columns(
        &grid,
        "text.clusters(\"afib \", 13)",
        ["text", "index", "length", "x", "width", "glyphIndex"],
    );
    assert_eq!(
        shown,
        [
            "a|fi|b| ",
            "0|1|3|4",
            "1|2|1|1",
            "0|10|30|40",
            "10|20|10|10",
            "0|1|2|3"
        ]
    );
}

#[test]
fn a_glyph_group_counts_every_mark_once() {
    let _guard = installed();
    let grid = Host::of(Grid {
        lines: &[&["a", "fi", "b", " "]],
        joined_glyphs: 2,
        ..Grid::default()
    });
    assert_eq!(
        columns(
            &grid,
            "text.clusters(\"afib \", 13)",
            ["glyphs", "glyphIndex"]
        ),
        ["1|2|1|1", "0|1|3|4"]
    );
    let marked = Host::of(Grid {
        lines: &[&["a", "x\u{301}", "b"]],
        joined_glyphs: 2,
        ..Grid::default()
    });
    assert_eq!(
        columns(
            &marked,
            "text.clusters(\"ax\u{301}b\", 13)",
            ["glyphs", "glyphIndex"]
        ),
        ["1|2|1", "0|1|3"]
    );
}

#[test]
fn right_to_left_clusters_come_in_visual_order() {
    let _guard = installed();
    let grid = || {
        Host::of(Grid {
            lines: &[&["ש", "ל", "ו"]],
            is_backwards: true,
            ..Grid::default()
        })
    };
    let shown = columns(
        &grid(),
        "text.clusters(\"שלו\", 13)",
        ["text", "x", "caret", "caretEnd"],
    );
    assert_eq!(shown, ["ו|ל|ש", "0|20|40", "20|40|60", "0|20|40"]);
    assert_eq!(
        columns(&grid(), "text.frames(\"שלו\", 13)", ["rtl"]),
        ["true"]
    );
    let latin = Host::of(Grid {
        lines: &[&["a", "b", "c"]],
        ..Grid::default()
    });
    assert_eq!(
        columns(&latin, "text.frames(\"abc\", 13)", ["rtl"]),
        ["false"]
    );
}

#[test]
fn lines_and_frames_describe_each_line() {
    let _guard = installed();
    let grid = Host::of(Grid {
        lines: &[&["a", "b", " "], &["c", "d", "e"]],
        trailing: 1,
        ..Grid::default()
    });
    let lines = columns(
        &grid,
        "text.lines(\"ab cde\", 13, 30)",
        ["text", "index", "length", "width", "baseline"],
    );
    assert_eq!(lines, ["ab |cde", "0|3", "3|3", "20|30", "13|13"]);
    assert_eq!(
        columns(&grid, "text.frames(\"ab cde\", 13, 30, 2)", ["y", "height"]),
        ["13|31", "16|16"]
    );
    assert_eq!(
        asked(&grid, "", ["text.containerSize(\"ab cde\", 13, 40)"]),
        ["40|32"]
    );
    assert_eq!(grid.asked.lock().unwrap().last(), Some(&(30., 0)));
    for (words, size) in [("text.containerSize(\"ab cde\", 13)", "40|32"), ("text.containerSize(\"ab cde\", 13, nil)", "40|32")] {
        assert_eq!(asked(&grid, "", [words]), [size]);
        assert_eq!(grid.asked.lock().unwrap().last(), Some(&(f64::INFINITY, 0)));
    }
}

#[test]
fn a_prefix_or_middle_cut_keeps_the_suffix_and_its_original_indices() {
    let source = "a🙂bcdefghijklmnopqrstuvxyz";
    for mode in ["start", "middle"] {
        let head = format!(
            "let c = text.clusters(\"{source}\", [\"size\": 16, \"truncation\": \"{mode}\"], 91, 1)"
        );
        let shown = real(
            &head,
            [
                "map(c, c => c.text)",
                "map(c, c => c.index)",
                "map(c, c => c.truncation)",
            ],
        );
        let [letters, index, cut] = shown
            .each_ref()
            .map(|list| list.split('|').collect::<Vec<_>>());
        assert_eq!(letters.iter().filter(|letter| **letter == "…").count(), 1);
        assert_eq!(letters[0], if mode == "start" { "…" } else { "a" });
        assert_eq!(letters.last(), Some(&"z"));
        assert_eq!(
            index.last().unwrap().parse(),
            Ok(source.encode_utf16().count() - 1)
        );
        assert_eq!(cut.last(), Some(&"false"));
    }
}

#[test]
fn a_color_emoji_names_its_font_and_letters_keep_theirs() {
    let _guard = installed();
    let [letters, fonts] = columns(
        &Host::default(),
        "text.clusters(\"a🐱🐶b\", 50)",
        ["text", "font"],
    );
    assert_eq!(letters, "a|🐱|🐶|b");
    let fonts: Vec<_> = fonts.split('|').collect();
    assert_eq!(
        fonts
            .iter()
            .map(|font| font.contains("ColorEmoji"))
            .collect::<Vec<_>>(),
        [false, true, true, false],
        "{fonts:?}"
    );
    assert_eq!(fonts.first(), fonts.last());
}

#[test]
fn the_ellipsis_on_a_hebrew_line_comes_first_visually() {
    let head = "let c = text.clusters(\"שלום לכולם וברוכים הבאים\", 16, 74, 1)";
    let [x, cut, glyph] = real(
        head,
        [
            "map(c, c => c.x)",
            "map(c, c => c.truncation)",
            "map(c, c => c.glyphIndex)",
        ],
    );
    let x = numbers(&x);
    assert!(x.len() > 1 && x.is_sorted(), "{x:?}");
    assert!(
        cut.starts_with("true|") && glyph.starts_with("0|"),
        "{cut} {glyph}"
    );
}

#[test]
fn the_scaled_mask_ignores_kerning() {
    let head = "let font = [\"size\": 16, \"kern\": 3]\nlet spans = [[\"text\": \"abc\", \"size\": 16]]\nlet kerned = [[\"text\": \"abc\", \"font\": font]]";
    let [kerned, plain, mask, plain_mask, spans, kerned_spans] = real(
        head,
        [
            "text.ink(\"abc\", font)",
            "text.ink(\"abc\", 16)",
            "text.ink(\"abc\", font, 2)",
            "text.ink(\"abc\", 16, 2)",
            "map(text.clusters(spans, 13), c => c.x)",
            "map(text.clusters(kerned, 13), c => c.x)",
        ],
    );
    assert_eq!(
        [&kerned, &plain, &mask].map(|ink| numbers(ink).len()),
        [4; 3]
    );
    assert_ne!(kerned, plain);
    assert_eq!(mask, plain_mask);
    near(
        &numbers(&kerned_spans),
        &numbers(&spans)
            .iter()
            .zip([0., 3., 6.])
            .map(|(x, more)| x + more)
            .collect::<Vec<_>>(),
        1e-4,
    );
}

#[test]
fn a_frame_has_the_direction_of_its_first_run_and_the_last_allowed_line_of_any_run() {
    let arabic = "\u{645}\u{631}\u{62D}\u{628}\u{627}";
    let mixed = format!("Hello {arabic}");
    let cases = [
        (mixed.clone(), "400", "nil", "false"),
        (mixed.clone(), "400", "2", "false"),
        (mixed.clone(), "400", "1", "true"),
        (format!("{mixed}\\n{mixed}"), "400", "3", "false|false"),
        (format!("{mixed}\\n{mixed}"), "400", "2", "false|true"),
        (
            format!("{arabic}\\nHello\\n12 {arabic}"),
            "400",
            "nil",
            "true|false|true",
        ),
        (
            format!("Hello wonderful world {arabic} {arabic}"),
            "60",
            "1",
            "false",
        ),
        (format!("{arabic} {arabic} {arabic}"), "60", "1", "true"),
    ];
    for (words, width, limit, expected) in cases {
        let read = real(
            "",
            [&format!(
                "map(text.frames(\"{words}\", 13, {width}, {limit}), f => f.rtl)"
            )],
        );
        assert_eq!(read, [expected], "{words} {width} {limit}");
    }
}

#[test]
fn lines_keep_hard_breaks_with_a_middle_truncation_font() {
    let head = "let l = text.lines(\"first\\nsecond\", [\"size\": 13, \"truncation\": \"middle\"], 400)\nlet last = text.lines(\"first\\n\", 13, 400)";
    let lists = [
        "map(l, l => l.text)",
        "map(l, l => l.index)",
        "map(last, l => l.text)",
        "map(last, l => l.length)",
    ];
    assert_eq!(real(head, lists), ["first\n|second", "0|6", "first\n", "6"]);
}

#[test]
fn empty_text_has_no_size() {
    let head = "let font = [\"name\": \"Menlo\", \"size\": 12]";
    let shown = real(
        head,
        [
            "text.measure(\"\", font)",
            "text.drawingSize(\"\", font)",
            "text.measure(\"\", 13)",
        ],
    );
    assert_eq!(shown, ["0|0|0", "0|0", "0|0|0"]);
}

#[test]
fn a_text_with_too_many_spans_is_not_laid_out() {
    let _guard = installed();
    let lists = ["text.clusters", "text.lines", "text.frames"]
        .map(|name| format!("[{name}(spans, 12) == nil]"));
    for (count, is_refused) in [(513, "true"), (512, "false")] {
        let host = Host::default();
        let head = format!("let spans = map(range({count}), i => [\"text\": \"a\"])");
        assert_eq!(
            asked(&host, &head, lists.each_ref().map(String::as_str)),
            [is_refused; 3]
        );
        assert_eq!(host.asked.lock().unwrap().is_empty(), is_refused == "true");
    }
}

#[test]
fn font_and_ink_scale_with_the_size() {
    let head = "let font = text.font(20)\nfunc ink(t, size) = text.ink(t, size)";
    let shown = real(
        head,
        [
            "[font.capHeight, font.xHeight]",
            "ink(\"H\", 20)",
            "ink(\"x\", 20)",
            "ink(\"Й\", 20)",
            "ink(\"И\", 20)",
            "ink(\"Д\", 20)",
            "ink(\"5\", 20)",
            "ink(\"5\", 40)",
            "ink(\"😀\", 20)",
            "text.lines(\"Й\", 20)[0].ink",
            "[text.ink(\" \", 20) == nil, text.ink(\"😀\", 20) == nil]",
            "[text.font(20.5).capHeight * 2, text.font(41).capHeight]",
        ],
    );
    assert_eq!(shown[10], "true|false");
    let halves = numbers(&shown[11]);
    near(&halves[..1], &halves[1..], 1e-3);
    let [font, h, x, short, plain, tail, small, large, emoji, row] =
        std::array::from_fn(|i| numbers(&shown[i]));
    assert!(font[0] > font[1] && font[1] > 0.);
    near(&[h[3], x[3]], &font, 1.);
    assert!(short[3] > plain[3] && tail[1] + tail[3] > 0.);
    assert_eq!([small.len(), large.len(), emoji.len()], [4; 3]);
    near(
        &small.iter().map(|side| side * 2.).collect::<Vec<_>>(),
        &large,
        0.1,
    );
    assert_eq!(row, short);
}

#[test]
fn font_records_are_read_like_on_the_mac() {
    let _guard = installed();
    let read = |words: &str, font: &str| {
        let host = Host::default();
        let shown = columns(&host, &format!("text.clusters({words}, {font})"), ["text"]);
        (shown, host.read.into_inner().unwrap())
    };
    let plain = |size| (".SystemUIFont", size, 400., 0, 0.);
    let mono = |size| {
        (
            desktop_text::family(Some("monospaced"), 400.),
            size,
            400.,
            0,
            0.,
        )
    };
    let bold = |size| (".SystemUIFont", size, 700., 0, 0.);
    let one = |look| (["a".to_owned()], vec![look]);
    assert_eq!(read("\"a\"", "nil"), one(plain(13.)));
    assert_eq!(read("\"a\"", "12"), one(plain(12.)));
    assert_eq!(
        read("\"a\"", "[\"name\": \"Menlo-Bold\", \"size\": 12]"),
        one(mono(12.))
    );
    assert_eq!(
        read("\"a\"", "[\"name\": \"Menlo\", \"design\": \"serif\"]"),
        one(mono(13.))
    );
    let spans = "[[\"text\": \"a\", \"font\": 20], [\"text\": \"b\", \"size\": 9, \"font\": [\"size\": 11, \"weight\": \"bold\"]], [\"text\": \"c\", \"name\": \"Menlo\"], \"d\", [\"text\": \"e\", \"color\": \"accent\"]]";
    let looks = vec![plain(20.), bold(11.), mono(12.), plain(12.), plain(12.)];
    assert_eq!(
        read(spans, "[\"size\": 12, \"name\": \"Helvetica\"]"),
        (["a|b|c|d|e".to_owned()], looks)
    );
    let looks = vec![mono(12.), plain(12.)];
    assert_eq!(
        read(
            "[\"a\", [\"text\": \"b\", \"name\": \"Helvetica\"]]",
            "[\"size\": 12, \"name\": \"Menlo\"]"
        ),
        (["a|b".to_owned()], looks)
    );
}

#[test]
fn text_size_keeps_the_fractional_width_that_text_measure_rounds_up() {
    let _guard = installed();
    let width = |text: &str| {
        drawn(
            &format!("VStack {{ Text(\"{text}\").font(size: 13) }}"),
            VIEW,
            1.,
            |shown| shown.widths()[0],
        )
    };
    let source = "import text
        VStack {
            Text(str(text.size(\"End-to-end Encrypted\", 13)[0]))
            Text(str(text.measure(\"End-to-end Encrypted\", 13)[0]))
            Text(str(text.size([[\"text\": \"Two lines of \"], [\"text\": \"words\", \"weight\": \"bold\"]], 13, 60)[0]))
            Text(str(text.size(\"Hi\\nwonderful\\nok\", 13)[0]))
        }";
    let shown = opened(&Host::default(), source, [300., 100.], 1., texts);
    let shown: Vec<f64> = shown.iter().map(|text| text.parse().unwrap()).collect();
    let [size, measure, wrapped, middle] = shown[..] else {
        panic!("{shown:?}")
    };
    let whole = width("End-to-end Encrypted");
    assert_ne!(whole, whole.ceil());
    near(&[size, middle], &[whole, width("wonderful")], 1e-4);
    assert_eq!(measure, whole.ceil());
    assert!(wrapped <= 60. && wrapped != wrapped.round(), "{wrapped}");
}

#[test]
fn the_first_span_sets_the_line_height_of_measured_spans() {
    let _guard = installed();
    let head = "let mixed = [[\"text\": \"\", \"size\": 40], [\"text\": \"ab \", \"size\": 24, \"weight\": \"medium\"], [\"text\": \"cd\", \"size\": 14]]";
    let shown = asked(
        &Host::default(),
        head,
        [
            "text.measure(mixed, 13, 40)",
            "text.size(mixed, 13, 40)",
            "text.measure(mixed, [\"name\": \"Menlo\", \"size\": 13], 40)",
            "text.measure(mixed, 13, 40, 1)",
            "text.measure(mixed, [\"size\": 13, \"rendered\": true], 40)",
            "text.measure([\"ab\", [\"text\": \"cd\", \"size\": 30]], 13)",
            "text.measure([[\"text\": \"ab\", \"font\": [\"size\": 24]]], 13)",
            "text.measure([[\"text\": \"ab\", \"size\": 24]], [\"weight\": \"medium\"])",
            "map(text.clusters(mixed, 13, 40), c => c.top)",
            "map(text.clusters(mixed, 13, 40), c => c.baseline)",
            "map(text.clusters(mixed, 13, 40, 1), c => c.size)",
            "map(text.lines(mixed, 13, 40), l => l.baseline)",
            "map(text.frames(mixed, 13, 40), f => f.y)",
        ],
    );
    let [
        measure,
        size,
        named,
        limited,
        rendered,
        plain_first,
        record,
        weight,
        tops,
        baselines,
        sizes,
        lines,
        frames,
    ] = shown.each_ref().map(|list| numbers(list));
    let line = |font: &str| {
        let source = format!("VStack {{ Text(\"ab\").{font} }}");
        drawn(&source, VIEW, 1., |shown| {
            (shown.widths()[0].ceil(), shown.size[1], shown.baseline)
        })
    };
    let (small, thin) = (line("font(size: 13)"), line("font(size: 24)"));
    let (large, mono) = (
        line("font(size: 24, weight: \"medium\")"),
        line("font(size: 24, weight: \"medium\").monospaced()"),
    );
    let (height, first) = (large.1, large.2);
    assert!(height > small.1 + 10.);
    assert_eq!(measure[1..], [height * 2., 2.]);
    assert_eq!(size[1..], [height * 2., 2.]);
    assert_eq!(named[1..], [mono.1 * 2., 2.]);
    assert_eq!(limited[1..], [height, 1.]);
    assert_eq!(rendered[1..], [small.1 * 2., 2.]);
    assert_eq!(plain_first[1..], [small.1, 1.]);
    assert_eq!(record, [thin.0, thin.1, 1.]);
    assert_eq!(weight, [large.0, height, 1.]);
    assert_eq!(tops, [0., 0., 0., height, height]);
    assert_eq!(sizes.last(), Some(&24.));
    near(
        &baselines,
        &[first, first, first, first + height, first + height],
        1e-4,
    );
    near(&lines, &[first; 2], 1e-4);
    near(&frames, &[first, first + height], 1e-4);
}

#[test]
fn the_drawing_size_includes_trailing_spaces() {
    let head = "func edge(value, font) = max(map(text.clusters(value, font), c => c.x + c.width))
        func sizes(value, font) = [text.drawingSize(value, font)[0], edge(value, font), text.size(value, font)[0], text.drawingSize(value, font)[1], text.size(value, font)[1]]";
    let texts = ["title", "title  ", "  ", "title  \\nab", "ab\\ntitle  "];
    let fonts = ["13", "[\"name\": \"Menlo\", \"size\": 12]"];
    let lists: [String; 10] =
        std::array::from_fn(|i| format!("sizes(\"{}\", {})", texts[i % 5], fonts[i / 5]));
    let shown = real(head, lists.each_ref().map(String::as_str));
    for shown in shown.chunks(5) {
        let shown: Vec<_> = shown.iter().map(|list| numbers(list)).collect();
        for (i, values) in shown.iter().enumerate() {
            let &[drawn, edge, size, drawn_height, height] = &values[..] else {
                panic!("{values:?}")
            };
            near(
                &[drawn, size],
                &[edge, if i == 2 { 0. } else { shown[0][0] }],
                0.01,
            );
            assert_eq!(drawn_height, height, "{i}");
            assert!(i == 0 || drawn > size + 4., "{i} {values:?}");
        }
    }
}

#[test]
fn only_the_font_of_a_span_counts_when_it_is_measured() {
    let kinds = [
        "",
        ", \"quote\": [\"id\": \"q\", \"code\": true, \"header\": \"Swift\"]",
        ", \"code\": true",
        ", \"italic\": true",
        ", \"image\": \"star\"",
        ", \"emoji\": \"1\"",
        ", \"background\": \"accent\", \"backgroundPadding\": 12",
        ", \"background\": \"accent\", \"pill\": true",
        ", \"font\": [\"quote\": [\"id\": \"q\"], \"code\": true]",
    ];
    let [plain, others @ ..] = kinds.map(|field| {
        let head = format!("let spans = [[\"text\": \"before \"], [\"text\": \"a sample of text that wraps\"{field}], [\"text\": \" after\"]]");
        real(&head, [
            "text.measure(spans, 13, 120)",
            "text.measure(spans, [\"name\": \"Menlo\", \"size\": 13], 120)",
            "text.size(spans, [\"size\": 13, \"rendered\": true], 120)",
            "map(text.clusters(spans, 13, 120), c => c.x)",
            "map(text.lines(spans, 13, 120), l => l.width)",
            "map(text.frames(spans, 13, 120), f => f.y)",
        ])
    });
    assert!(
        plain.iter().all(|answer| numbers(answer).len() > 1),
        "{plain:?}"
    );
    for (field, shown) in kinds[1..].iter().zip(&others) {
        assert_eq!(shown, &plain, "{field}");
    }
}

#[test]
fn the_design_of_a_measured_span_is_its_own() {
    let _guard = installed();
    let look = |font: &str| {
        drawn(
            &format!("VStack {{ Text(\"ab\").font({font}) }}"),
            VIEW,
            1.,
            |shown| shown.face,
        )
    };
    let plain = look("size: 13");
    let mut families = Vec::new();
    for design in ["rounded", "serif", "monospaced"] {
        let own = look(&format!("size: 17, design: \"{design}\""));
        let metrics = resources::Face {
            family: own.0,
            size: 17.,
            weight: 400.,
            flags: 0,
            color: 0,
        }
        .metrics()
        .unwrap();
        for span in [
            format!("[\"text\": \"ab\", \"size\": 17, \"design\": \"{design}\"]"),
            format!("[\"text\": \"ab\", \"font\": [\"size\": 17, \"design\": \"{design}\"]]"),
        ] {
            let names = ["text", "font", "size", "lineAscent", "lineDescent"];
            let [text, fonts, sizes, ascent, descent] = columns(
                &Host::default(),
                &format!("text.clusters([{span}, \" c\"], 13)"),
                names,
            );
            assert_eq!(text, "a|b| |c");
            assert_eq!(fonts, [own.0, own.0, plain.0, plain.0].join("|"), "{span}");
            assert_eq!(numbers(&sizes), [own.1, own.1, plain.1, plain.1], "{span}");
            assert_eq!(
                (numbers(&ascent), numbers(&descent)),
                (
                    vec![metrics.ascent.into(); 4],
                    vec![metrics.descent.into(); 4]
                ),
                "{span}"
            );
        }
        families.push(own.0);
    }
    assert!(
        families[1] != plain.0 && families[2] != plain.0 && families[1] != families[2],
        "{families:?}"
    );
}

#[test]
fn markdown_of_the_font_leaves_measured_spans_as_they_are() {
    let head = "let font = [\"size\": 13, \"markdown\": \"bold\"]";
    let [spans, text] = real(
        head,
        [
            "map(text.clusters([\"**a** b\"], font), c => c.text)",
            "map(text.clusters(\"**a** b\", font), c => c.text)",
        ],
    );
    assert_eq!((spans, text), ("*|*|a|*|*| |b".into(), "a| |b".into()));
}

#[test]
fn the_results_match_the_text_that_is_drawn() {
    let _guard = installed();
    let words = "Hello wonderful wörld of letters";
    let spans = "[[\"text\": \"Hello wonder\"], [\"text\": \"ful wörld\", \"size\": 17, \"weight\": \"bold\"], [\"text\": \" of letters\"]]";
    for (source, shown) in [
        (format!("\"{words}\""), format!("Text(\"{words}\")")),
        (spans.into(), format!("Text(spans: {spans})")),
    ] {
        for limit in [0, 2] {
            let most = if limit == 0 {
                "nil".into()
            } else {
                limit.to_string()
            };
            let host = Host::default();
            let [rows] = columns(&host, &format!("text.lines({source}, 13, 90)"), ["text"]);
            assert_eq!(rows.replace('|', ""), words);
            let names = ["text", "truncation", "line", "x", "width", "index"];
            let clusters = columns(
                &host,
                &format!("text.clusters({source}, 13, 90, {most})"),
                names,
            );
            let [letters, cut, places @ ..] = clusters
                .each_ref()
                .map(|list| list.split('|').collect::<Vec<_>>());
            let [line, x, width, index] = places.map(|list| {
                list.iter()
                    .map(|n| n.parse::<f64>().unwrap())
                    .collect::<Vec<_>>()
            });
            let page =
                format!("VStack {{ {shown}.font(size: 13).lineLimit({limit}).frame(width: 90) }}");
            drawn(&page, [200.; 2], 1., |block| {
                let &(id, last) = block.lines.last().unwrap();
                assert_eq!(engine::is_cut(id, last), limit == 2);
                assert!(block.lines.len() > 1);
                let (mut right, mut found) = (vec![0.; block.lines.len()], String::new());
                for i in 0..letters.len() {
                    let line = line[i] as usize;
                    if letters[i] != " " {
                        right[line] = x[i] + width[i];
                    }
                    if cut[i] == "true" {
                        continue;
                    }
                    let (id, row) = block.lines[line];
                    near(
                        &[x[i]],
                        &[text::loom_text_x(id, row, found.len() as u32).into()],
                        0.01,
                    );
                    assert_eq!(index[i], found.encode_utf16().count() as f64);
                    found += letters[i];
                }
                assert!(
                    words.starts_with(&found) && (found == words) == (limit == 0),
                    "{found}"
                );
                assert_eq!(cut.last(), Some(&if limit == 2 { "true" } else { "false" }));
                near(&right, &block.widths(), 0.01);
            });
        }
    }
}

#[test]
fn the_last_cluster_fits_an_address_and_its_trailing_space() {
    let _guard = installed();
    let source = "import text
        state address = \"· EQAB 0123 4567 89AB CDEF 0123 4567 89AB CDEF 0123 4567 89XY \"
        VStack {
            let font = [\"size\": 12.85, \"weight\": \"semibold\", \"monospaced\": true]
            let pieces = text.clusters(address, font)
            let width = count(pieces) == 0 ? 0 : max(map(pieces, c => c.x + c.width))
            Text(address).font(size: font.size, weight: font.weight).monospaced().lineLimit(1).frame(width: max(332, ceil(width) + 2))
        }";
    drawn(source, [660., 80.], 2., |label| {
        assert!(label.size[0] > 332., "{:?}", label.size);
        let [(block, line)] = label.lines[..] else {
            panic!("{:?}", label.lines)
        };
        assert!(!engine::is_cut(block, line));
        assert_eq!(text::line_bytes(block, line), 0..label.text.len());
        assert!(label.text.ends_with("89XY "));
    });
}

#[test]
fn documents_reach_the_queries() {
    let _guard = installed();
    let source = "import text\nstate size = 20\nVStack { Rect().frame(width: text.font([\"size\": size]).capHeight, height: 10) }";
    let width = opened(&Host::default(), source, [100.; 2], 1., |snapshot| {
        let layout = snapshot.layout;
        let nodes = (0..snapshot.session.instances().len())
            .filter_map(|i| Some(layout.layout.tree.n(layout.element(i)?)));
        nodes
            .filter(|node| node.kind == Kind::Rect)
            .map(|node| node.frame.width)
            .last()
            .unwrap()
    });
    let font = resources::Face {
        family: ".SystemUIFont",
        size: 20.,
        weight: 400.,
        flags: 0,
        color: 0,
    }
    .metrics()
    .unwrap();
    assert!(font.cap_height > 5.);
    near(&[width], &[font.cap_height.into()], 0.5);
}

#[test]
fn a_text_too_narrow_for_the_ellipsis_shows_only_the_ellipsis() {
    let clusters = "text.clusters(\"abcdef\", 13, 4, 1)";
    assert_eq!(
        real(
            "",
            [
                &format!("map({clusters}, c => c.text)"),
                &format!("map({clusters}, c => c.truncation)")
            ]
        ),
        ["…", "true"]
    );
}
