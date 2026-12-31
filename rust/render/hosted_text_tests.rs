use super::{letters::fonts, *};
use crate::desktop::text::tests as engine;
use std::{mem, sync::Mutex};

const PAGE: [f64; 2] = [400., 900.];
const TEXTS: [u32; 6] = [0, 8, 10, 14, 22, 23];

static ASKED: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static LETTERS: Mutex<Vec<u8>> = Mutex::new(Vec::new());

extern "C" fn changed() {}

extern "C" fn app(page: u64, kind: u32, request: u64, length: usize) {
    ASKED.lock().unwrap().push(kind);
    if kind == 13 {
        let mut name = vec![0; length];
        assert!(loom_bridge::loom_bridge_read(request, name.as_mut_ptr(), length));
        if name.get(4..) == Some(b"photo") {
            let packet = [b"LPI1".to_vec(), list(&[num(37.), num(18.)])].concat();
            assert!(loom_bridge::loom_page_answer(request, packet.as_ptr(), packet.len()));
        }
        return;
    }
    let letters = LETTERS.lock().unwrap().clone();
    if kind == 10 && !letters.is_empty() {
        let packet = [&b"LPI1"[..], &letters].concat();
        assert!(loom_bridge::loom_page_answer(request, packet.as_ptr(), packet.len()));
        return;
    }
    answer(page, kind, request, length);
}

fn opened(source: &str, fonts: Vec<u8>) -> Page {
    crate::desktop::fonts::loom_host_on_fonts(changed);
    ASKED.lock().unwrap().clear();
    LETTERS.lock().unwrap().clear();
    placed(Page::shown(PAGE, test_page::open_with(source, &[], fonts, app, &["drawsTexts"])))
}

fn placed(mut page: Page) -> Page {
    let options = [flag(true), flag(true), flag(true), int(250), int(16384), int(64), flag(true), list(&[])];
    page.request(&[text("place"), page.surface(), list(&options), list(&[]), list(&[]), flag(false), int(0), vec![0]]);
    page.frame(0.5);
    page
}

fn asked_texts() -> usize {
    let asked = mem::take(&mut *ASKED.lock().unwrap());
    asked.iter().filter(|kind| TEXTS.contains(kind)).count()
}

fn places(page: &Page) -> Vec<[f64; 4]> {
    loom_bridge::with_page_snapshot(page.id, |shown| {
        let items = shown.session.instances().iter().enumerate();
        items
            .filter(|(_, item)| item.kind == loom_render::Kind::Text as u8)
            .map(|(index, _)| {
                let frame = shown.layout.shifted_frame(shown.layout.element(index).unwrap());
                [frame.x, frame.y, frame.width, frame.height]
            })
            .collect()
    })
    .unwrap()
}

#[cfg(target_os = "linux")]
#[test]
fn a_page_places_its_texts_where_the_app_measured_them() {
    const RECORDED: &str = include_str!("recorded_texts.txt");
    let _guard = exclusive();
    engine::install_bundled();
    let page = opened(include_str!("recorded_texts.loom"), vec![0]);
    let found = places(&page);
    let rows = found.chunks(2).map(|row| {
        let [[_, top, ..], [_, y, w, h]] = [row[0], row[1]].map(|frame| frame.map(f64::trunc));
        format!("{w} {h} {}", y - top)
    });
    let rows = rows.collect::<Vec<_>>();
    let known = RECORDED.lines().flat_map(|line| line.split(", ")).collect::<Vec<_>>();
    assert_eq!(rows.len(), 360);
    assert_eq!(known.len(), rows.len());
    for (index, (row, known)) in rows.iter().zip(known).enumerate() {
        assert_eq!(row, known, "row {index}");
    }
    assert_eq!(asked_texts(), 0);
}

#[test]
fn a_page_asks_its_app_only_for_the_texts_that_rust_does_not_lay_out() {
    let _guard = exclusive();
    let open = |content: &str| {
        let page = opened(&format!("VStack {{ {content} }}"), vec![0]);
        assert!(!places(&page).is_empty());
        asked_texts()
    };
    for content in [
        r#"Text(spans: [["text": "x", "image": "photo"], ["text": " and words"]])"#,
        r#"Text { Span("🙂").emoji("photo") }"#,
        r#"Text("").secretText("word")"#,
        r#"Text("Plain words").font(.title)"#,
        r#"Text("**Bold** and `code`").markdown()"#,
        r#"Text(spans: [["text": "a link", "link": "x"], ["text": "quoted", "quote": ["id": "q"]], ["text": "hidden", "spoiler": true]])"#,
        r#"HStack(alignment: .firstBaseline) { Text("Small") Text("Large").font(size: 30) }"#,
        r#"for i in range(80) key i { Text("Row \(i)") }"#,
    ] {
        assert_eq!(open(content), 0, "{content}");
    }
    for content in [
        r#"Text(spans: [["text": "x", "host": "caption", "gen": 1]])"#,
    ] {
        assert!(open(content) > 0, "{content}");
    }
}

const CANARY: &str = "qz7-Σαβ-\u{5d0}🏔";

#[cfg(target_os = "linux")]
#[test]
fn private_labels_leave_no_text_in_output_diagnostics_or_disk_caches() {
    use std::{env, fs, process::Command};
    let folder = crate::desktop::test_folder::TestFolder::new();
    let home = folder.path("");
    fs::create_dir(&home).unwrap();
    let case = format!("{}::a_private_label_never_becomes_a_shared_text_or_a_host_diagnostic", module_path!().split_once("::").unwrap().1);
    let result = Command::new(env::current_exe().unwrap())
        .args([&case, "--exact", "--nocapture"])
        .current_dir(&home)
        .env("HOME", &home)
        .env("XDG_CACHE_HOME", &home)
        .env("TMPDIR", &home)
        .env("RUST_BACKTRACE", "1")
        .output().unwrap();
    let clean = |bytes: &[u8]| !bytes.windows(CANARY.len()).any(|part| part == CANARY.as_bytes());
    assert!(clean(&result.stdout) && clean(&result.stderr));
    assert!(result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"));
    let mut folders = vec![std::path::PathBuf::from(home)];
    while let Some(dir) = folders.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let file = entry.unwrap();
            let kind = file.file_type().unwrap();
            if kind.is_dir() {
                folders.push(file.path());
            } else if kind.is_file() {
                assert!(clean(&fs::read(file.path()).unwrap()));
            }
        }
    }
}

#[test]
fn a_private_label_never_becomes_a_shared_text_or_a_host_diagnostic() {
    use crate::desktop::text::private::*;
    thread_local! {
        static OWNER: Cell<u64> = const { Cell::new(0) };
        static LEAKED: Cell<bool> = const { Cell::new(false) };
    }
    extern "C" fn private(page: u64, kind: u32, request: u64, length: usize) {
        let mut bytes = vec![0; length];
        if !loom_bridge::loom_bridge_read(request, bytes.as_mut_ptr(), length)
            || bytes.windows(CANARY.len()).any(|part| part == CANARY.as_bytes())
        {
            LEAKED.set(true);
        }
        if kind == 29 && OWNER.get() != 0 {
            let mut value = CANARY.as_bytes().to_vec();
            value.push(1);
            value.extend(OWNER.get().to_le_bytes());
            loom_bridge::loom_page_answer(request, value.as_ptr(), value.len());
        } else {
            app(page, kind, request, length);
        }
    }
    let _guard = exclusive();
    engine::install_bundled();
    crate::desktop::fonts::loom_host_on_fonts(changed);
    ASKED.lock().unwrap().clear();
    let open = |supplied| {
        let args = test_page::open_with(r#"VStack(alignment: .leading) {
            Text("").secretText("pin", format: "[%@] %@")
            HStack(alignment: .firstBaseline) { Text("").secretText("pin").lineLimit(1).lineBreak(.middle).frame(width: 32) Text("R") }
        }"#, &[], vec![0], private, &["drawsTexts"]);
        OWNER.set(if supplied { args.0 } else { 0 });
        let page = placed(Page::shown(PAGE, args));
        loom_text_private_end_frame(page.id, 0., false, false);
        page
    };
    let a = open(true);
    let b = open(false);
    assert!(places(&a)[0][2] > places(&b)[0][2]);
    let first = loom_text_private_block(a.id, 0);
    assert_ne!(first, 0);
    let second = loom_text_private_block(a.id, 1);
    assert_ne!(second, 0);
    let width = crate::desktop::text::loom_text_line_width(second, 0);
    assert!(width > 0. && width <= 32., "{width}");
    assert_eq!(loom_text_private_block(b.id, 0), 0);
    engine::assert_private(CANARY);
    let c = open(true);
    assert_ne!(loom_text_private_block(c.id, 0), first);
    assert_eq!(places(&a), places(&c));
    assert_eq!(asked_texts(), 0);
    assert!(!LEAKED.get());
    loom_text_private_forget(a.id);
    assert_eq!(crate::desktop::text::loom_text_ascent(first), 0.);
    assert_ne!(loom_text_private_block(c.id, 0), 0);
    loom_text_private_forget(c.id);
    engine::assert_private(CANARY);
}

#[test]
fn pictures_use_their_width_but_emoji_and_missing_images_keep_the_placeholder() {
    let _guard = exclusive();
    let page = opened(r#"VStack(alignment: .leading) {
        Text { Span("x").image("photo") }
        Text { Span("x").image("missing") }
        Text { Span("x").emoji("photo") }
        Text("x")
    }"#, vec![0]);
    let labels = places(&page);
    assert_eq!(labels[0][2], 37.);
    assert!(labels[3][2] > 0. && labels[3][2] < 37.);
    assert_eq!(labels[1][2..], labels[3][2..]);
    assert_eq!(labels[2][2..], labels[3][2..]);
    assert_eq!(ASKED.lock().unwrap().iter().filter(|&&kind| kind == 13).count(), 4);
    assert_eq!(asked_texts(), 0);
    let emoji = opened(r#"VStack { Text { Span("x").emoji("photo") } }"#, vec![0]);
    assert_eq!(places(&emoji)[0][2..], labels[3][2..]);
    assert!(!ASKED.lock().unwrap().contains(&13));
    assert_eq!(asked_texts(), 0);
}

#[test]
fn a_page_whose_app_measures_its_texts_still_asks_it_after_another_page_drew_its_own() {
    let _guard = exclusive();
    let source = r#"VStack { Text("Plain words") Segments(titles: ["One"], selected: 0) }"#;
    drop(opened(source, vec![0]));
    assert_eq!(asked_texts(), 0);
    placed(Page::hosted(source, PAGE, &[], vec![0], app));
    assert!(asked_texts() > 0);
}

#[test]
fn the_titles_of_segments_are_measured_where_they_are_drawn() {
    let _guard = exclusive();
    let page = opened(r#"VStack { Segments(titles: ["One", "Two hundred"], selected: 0) Text("Below") }"#, vec![0]);
    assert!(!places(&page).is_empty());
    assert_eq!(asked_texts(), 0);
}

#[test]
fn a_double_click_takes_one_word_where_words_have_no_spaces_between_them() {
    let _guard = exclusive();
    for (shown, words) in [
        ("我们明天去北京大学图书馆看书", &["我们", "明天", "去", "北京", "大学", "图书", "馆", "看书"][..]),
        ("新しい写真を送ってください", &["新しい", "写真", "を", "送", "って", "くだ", "さい"]),
        ("ภาษาไทยง่าย", &["ภาษา", "ไทย", "ง่าย"]),
        ("ordinary words", &["ordinary", " ", "words"]),
    ] {
        let mut page = opened(&format!(r#"VStack(alignment: .leading) {{ Text("{shown}").selectable() }}"#), vec![0]);
        let [x, y, width, height] = places(&page)[0];
        let letter = width / shown.chars().count() as f64;
        let parts = shown.char_indices().enumerate().map(|(index, (at, c))| {
            let left = letter * index as f64;
            list(&[int(at as i64), int((at + c.len_utf8()) as i64), num(left), num(left + letter), flag(false)])
        });
        let parts = list(&parts.collect::<Vec<_>>());
        let line = [int(0), int(shown.len() as i64), num(0.), num(width), num(height / 2.), num(height * 0.8), num(height * 0.2), num(width), parts];
        *LETTERS.lock().unwrap() = list(&[num(height), num(height), list(&[list(&line)])]);
        let mut found = Vec::new();
        for index in 0..shown.chars().count() {
            let at = [x + letter * (index as f64 + 0.5), y + height / 2.];
            let place = [num(at[0]), num(at[1]), int(0), flag(true)];
            let reply = page.reply(&place, &[list(&[int(0), num(at[0]), num(at[1]), int(2)])]);
            let start = reply.windows(4).position(|mark| mark == b"LPT1").unwrap() + 4;
            let mut state = Reader(&reply[start..]);
            state.text();
            state.take(12);
            found.push(state.text());
            page.up(at);
        }
        let wanted = words.iter().flat_map(|word| word.chars().map(move |_| *word)).collect::<Vec<_>>();
        assert_eq!(found, wanted);
    }
}

fn lines_at_width_30(words: &str) -> (f64, f64) {
    let page = opened(&format!(r#"VStack {{ Text("a") VStack {{ Text("{words}") }}.frame(width: 30) }}"#), vec![0]);
    let found = places(&page);
    let [[_, _, one_width, line], [_, _, width, height]] = [found[0], found[1]];
    assert!(line > 0. && one_width > 0.);
    assert_eq!(asked_texts(), 0);
    (width, height / line)
}

#[test]
fn an_arabic_word_wider_than_its_room_is_broken_inside() {
    let _guard = exclusive();
    let (width, lines) = lines_at_width_30("فسيكفيكهموالمستضعفينوالاستقلالية");
    assert!(width <= 30. && lines >= 3., "{width} {lines}");
}

#[test]
fn a_line_break_among_joined_emoji_keeps_each_of_them_whole() {
    let _guard = exclusive();
    let family = "👨\u{200d}👩\u{200d}👧\u{200d}👦";
    let (_, one) = lines_at_width_30(family);
    let (width, lines) = lines_at_width_30(&family.repeat(6));
    assert!(one < 2., "{one}");
    assert!(width <= 30. && lines > 2. && lines < 7., "{width} {lines}");
}

#[test]
fn mixed_directions_take_the_size_of_their_lines() {
    let _guard = exclusive();
    let (width, lines) = lines_at_width_30("שלום hello עולם world مرحبا 2026");
    assert!(width <= 30. && lines >= 5., "{width} {lines}");
}

#[test]
fn texts_are_measured_again_when_the_fonts_or_the_scale_of_their_page_change() {
    let _guard = exclusive();
    let source = r#"VStack(alignment: .leading) {
        Text("A title of the page").font(.label)
        Text("A title of the page").font(size: 21, weight: .bold)
        Text("A title of the page").font(size: 40, weight: .bold)
    }"#;
    let mut page = opened(source, fonts(21., "Own"));
    let sizes = |page: &Page| places(page).iter().map(|[_, _, width, height]| [*width, *height]).collect::<Vec<_>>();
    let first = sizes(&page);
    assert_eq!(first[0], first[1]);
    assert_ne!(first[1], first[2]);
    for (now, size, same) in [(1., 40., 2), (1.5, 21., 1)] {
        letters::wear(&mut page, fonts(size, "Own"));
        page.frame(now);
        let found = sizes(&page);
        assert_eq!(found[1..], first[1..]);
        assert_eq!(found[0], found[same], "{size}");
    }
    page.scale = 2.;
    page.frame(2.);
    letters::wear(&mut page, fonts(40., "Own"));
    page.frame(2.5);
    let found = sizes(&page);
    assert_eq!(found[0], found[2]);
    assert_eq!(asked_texts(), 0);
}

#[cfg(target_os = "linux")]
#[test]
fn a_new_font_replaces_only_the_measurements_using_its_letters() {
    let _guard = exclusive();
    engine::install_bundled();
    let source = r#"VStack(alignment: .leading) { Text("ԱԱԱԱ") Text("ԲԲԲԲ") }"#;
    let mut page = opened(source, vec![0]);
    let first = places(&page);
    engine::install_with_system_fonts();
    let expected = places(&opened(source, vec![0]));
    assert_ne!(first[0][2], expected[0][2]);
    assert_ne!(first[1][2], expected[1][2]);
    for (i, letter) in ["Ա", "Բ"].into_iter().enumerate() {
        crate::desktop::fonts::tell(&[letter.to_owned()]);
        page.observe(&[text("staleText"), list(&[])]);
        page.frame(1. + i as f64);
        let found = places(&page);
        assert_eq!(found[0][2], expected[0][2]);
        assert_eq!(found[1][2], if i == 0 { first[1][2] } else { expected[1][2] });
    }
    assert_eq!(asked_texts(), 0);
}

#[cfg(target_os = "linux")]
struct Random(u64);

#[cfg(target_os = "linux")]
impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ value >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ value >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ value >> 31
    }

    fn below(&mut self, bound: usize) -> usize {
        (u128::from(self.next()) * bound as u128 >> 64) as usize
    }
}

#[cfg(target_os = "linux")]
fn streamed(source: &str, steps: &[[(&str, Vec<u8>); 3]]) {
    let _guard = exclusive();
    let show = |page: &mut Page, step: usize| {
        for (name, value) in &steps[step] {
            page.send(&[int(0), int(page.slot(name)), value.clone()]);
        }
        page.frame(1. + step as f64);
        places(page)
    };
    let fresh = (0..steps.len()).map(|step| {
        engine::install_bundled();
        show(&mut opened(source, vec![0]), step)
    });
    let fresh = fresh.collect::<Vec<_>>();
    engine::install_bundled();
    let mut page = opened(source, vec![0]);
    for (step, fresh) in fresh.iter().enumerate() {
        assert!(fresh[0][3] > 0.);
        assert_eq!(&show(&mut page, step), fresh, "step {step}");
    }
    assert_eq!(asked_texts(), 0);
}

#[cfg(target_os = "linux")]
#[test]
fn a_streamed_text_is_placed_like_a_new_one_at_every_step() {
    let letters = [
        "a", "word ", " ", "1", "-", "\u{301}", "\r", "\n", "\u{1f468}", "\u{200d}", "\u{1f469}", "\u{1f1fa}", "\u{1f1e6}", "\u{1100}", "\u{1161}",
        "\u{5e9}\u{5dc}", "\u{644}", "\u{663}", "\u{65e5}", "ffi", "AV",
    ];
    let (mut random, mut spans) = (Random(11), Vec::<(String, bool, bool, f64)>::new());
    let steps = (0..400).map(|step| {
        if spans.is_empty() || random.below(6) == 0 {
            let is_bold = random.next() >> 17 & 1 != 0;
            spans.push((String::new(), is_bold, random.next() as u32 >> 31 != 0, if step % 7 == 0 { 0.5 } else { 0. }));
        }
        spans.last_mut().unwrap().0 += letters[random.below(letters.len())];
        if step % 90 == 89 {
            spans.drain(..spans.len() / 2);
        }
        let runs = spans.iter().map(|(words, bold, italic, kern)| list(&[text(words), flag(*bold), flag(*italic), num(*kern)]));
        [
            ("runs", list(&runs.collect::<Vec<_>>())),
            ("room", int(if step % 50 == 0 { 90 } else { 160 })),
            ("limit", int(if step % 11 == 0 { 2 } else { 100 })),
        ]
    });
    streamed(
        r#"state runs = []
        state room = 160
        state limit = 100
        HStack {
            Text(spans: map(runs, r => ["text": r[0], "weight": r[1] ? "bold" : "regular", "italic": r[2], "kern": r[3]])).font(size: 14).lineLimit(limit)
        }.frame(width: room)"#,
        &steps.collect::<Vec<_>>(),
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_streamed_text_of_many_scripts_and_styles_is_placed_like_a_new_one() {
    let chunks = [
        "Alpha beta gamma delta ", "привет мир длинный текст ", "مرحبا بالعالم عندما نلتقي ", "日本語のテキスト確認 ",
        "🎉👍🏽 streaming token ", "code_identifier_value ", "highlighted phrase words ",
    ];
    let steps = (1..=36).map(|count| {
        let runs = (0..count).map(|step| list(&[text(chunks[step % 7]), int(step as i64 % 7)]));
        [("runs", list(&runs.collect::<Vec<_>>())), ("room", int(356)), ("limit", int(100))]
    });
    streamed(
        r#"let styles = [["weight": "regular"], ["weight": "semibold"], ["italic": true], ["code": true], ["link": "https://example.com"], ["strike": true], ["background": "accent@0.15"]]
        state runs = []
        state room = 356
        state limit = 100
        HStack {
            Text(spans: map(runs, r => [...styles[r[1]], "text": r[0]])).font(size: 14).lineLimit(limit).markdown(.rich)
        }.frame(width: room)"#,
        &steps.collect::<Vec<_>>(),
    );
}
