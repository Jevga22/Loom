#![forbid(unsafe_code)]

use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
        tree::Kind,
    },
    model::{Frame, SlotId, Trust, Value},
    session::{Event, Input, Session},
};

struct Labels;

impl TextHost for Labels {
    fn text(&mut self, item: TextItem<'_>, limit: f64) -> TextAnswer {
        let width = item.text.len() as f64 * 7.0;
        let lines = if width <= limit { 1.0 } else { (width / limit.max(1.0)).ceil() };
        TextAnswer {
            size: Size { width: width.min(limit), height: lines * 17.0 },
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size { width: 20.0, height: 20.0 }
    }

    fn text_baseline(&mut self, session: &Session<'_>, instance: u32) -> Option<f64> {
        let text = property(session, instance as usize, 0)?;
        Some(if session.values().text(text).unwrap().contains('!') { 5.0 } else { 13.0 })
    }
}

fn property(session: &Session<'_>, at: usize, key: u16) -> Option<Value> {
    let props = session.instances()[at].properties.slice(session.properties())?;
    props.iter().find(|p| p.key == key).map(|p| p.value)
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
}

fn open(data: &[u8]) -> Session<'_> {
    Session::open(decode(data, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap()
}

fn place(page: &mut PageLayout, session: &Session<'_>, width: f64, height: f64) {
    page.layout(session, &mut Labels, Size { width, height }).unwrap();
}

fn named(page: &PageLayout, session: &Session<'_>, id: &str) -> Frame {
    let at = (0..session.instances().len()).find(|&at| {
        property(session, at, 48).is_some_and(|v| session.values().text(v).unwrap() == id)
    }).unwrap_or_else(|| panic!("missing {id}"));
    page.layout.n(page.element(at).unwrap()).frame
}

fn frames(code: &str, width: f64, height: f64) -> impl Fn(&str) -> Frame {
    let data = bytes(code);
    let session = open(&data);
    let mut page = PageLayout::default();
    page.layout.scale = 2.0;
    place(&mut page, &session, width, height);
    let mut frames = std::collections::BTreeMap::new();
    for at in 0..session.instances().len() {
        if let Some(id) = property(&session, at, 48) {
            frames.insert(session.values().text(id).unwrap().to_string(), page.layout.n(page.element(at).unwrap()).frame);
        }
    }
    move |id| frames[id]
}

#[test]
fn maximum_lengths() {
    let frame = frames(MAXIMUM_LENGTHS_PAGE, 400.0, 230.0);
    assert_eq!(frame("capped").width, 100.0);
    for (id, x, width) in [("rest", 108.0, 292.0), ("alone", 150.0, 100.0), ("after", 30.0, 370.0)] {
        assert_eq!((frame(id).x, frame(id).width), (x, width), "{id}");
    }
    assert_eq!([frame("top").height, frame("bottom").height], [50.0, 150.0]);
}

#[test]
fn infinite_lengths() {
    for code in [WIDTH_PAGE, MAX_WIDTH_PAGE] {
        let frame = frames(code, 200.0, 300.0);
        for (id, x, y, width, height) in [
            ("row", 40.0, 0.0, 160.0, 10.0),
            ("wrapped", 40.0, 0.0, 160.0, 10.0),
            ("fitted", 0.0, 0.0, 200.0, 50.0),
            ("scrolled", 0.0, 10.0, 200.0, 40.0),
            ("anchored", 0.0, 10.0, 200.0, 40.0),
            ("column", 0.0, 170.0, 200.0, 130.0),
        ] {
            assert_eq!(frame(id), Frame { x, y, width, height }, "{id}");
        }
    }
}

#[test]
fn divider_sizes() {
    let frame = frames(DIVIDER_SIZES_PAGE, 300.0, 200.0);
    for (id, width) in [("full", 300.0), ("fixed", 40.0), ("capped", 60.0), ("half", 150.0)] {
        assert_eq!(frame(id).width, width, "{id}");
    }
    assert_eq!([frame("tall").height, frame("short").height], [44.0, 16.0]);
}

#[test]
fn upright_dividers() {
    let data = bytes(UPRIGHT_DIVIDERS_PAGE);
    let mut session = open(&data);
    let list = session.instances().iter().find(|i| session.lazy_rows(i.identity).is_some()).unwrap().identity;
    session.step(&[Event::Rows(list, 0..1)]).unwrap();
    let mut page = PageLayout::default();
    page.layout.scale = 2.0;
    place(&mut page, &session, 300.0, 200.0);
    for (id, height) in [("button", 30.0), ("strip", 40.0), ("list", 50.0)] {
        let f = named(&page, &session, id);
        assert_eq!((f.width, f.height), (1.0, height), "{id}");
    }
}

#[test]
fn minimum_lengths() {
    let frame = frames(MINIMUM_LENGTHS_PAGE, 400.0, 240.0);
    for (id, width) in [
        ("free", 100.0), ("floored", 300.0), ("first", 90.0), ("middle", 60.0),
        ("last", 150.0), ("rest", 50.0), ("wide", 350.0), ("shrunk", 50.0), ("kept", 350.0),
    ] {
        assert_eq!(frame(id).width, width, "{id}");
    }
    assert_eq!([frame("floored").x, frame("last").x], [100.0, 150.0]);
    assert_eq!([frame("top").height, frame("bottom").height], [50.0, 150.0]);
}

#[test]
fn changing_minimum() {
    let data = bytes(CHANGING_MINIMUM_PAGE);
    let mut session = open(&data);
    let mut page = PageLayout::default();
    page.layout.scale = 2.0;
    for (minimum, expected) in [(None, [50.0, 150.0]), (Some(20), [100.0, 100.0]), (Some(120), [80.0, 120.0])] {
        if let Some(n) = minimum {
            session.step(&[Event::Set(SlotId(0), Input::Int(n))]).unwrap();
        }
        place(&mut page, &session, 400.0, 200.0);
        assert_eq!(["top", "bottom"].map(|id| named(&page, &session, id).height), expected);
    }
}

#[test]
fn pixel_shares() {
    let data = bytes(PIXEL_SHARES_PAGE);
    for (scale, blob, third) in [(1.0, 169.0, 117.0), (2.0, 169.5, 117.5), (3.0, 169.0 + 1.0 / 3.0, 117.0 + 2.0 / 3.0)] {
        let session = open(&data);
        let mut page = PageLayout::default();
        page.layout.scale = scale;
        place(&mut page, &session, 345.0, 30.0);
        let frame = |id| named(&page, &session, id);
        assert!((frame("blob").x - blob).abs() <= 0.001);
        assert!((frame("lead").width - blob).abs() <= 0.001);
        assert!((frame("thirdLead").width - third).abs() <= 0.001);
        assert_eq!(frame("plainBlob").x, 169.0);
        assert_eq!(frame("blob").width, 6.0);
    }
}

#[test]
fn first_baseline() {
    let data = bytes(FIRST_BASELINE_PAGE);
    let mut session = open(&data);
    let mut page = PageLayout::default();
    page.layout.scale = 2.0;
    place(&mut page, &session, 320.0, 200.0);
    let change = (SlotId(0), Input::Text("ab!"));
    session.step(&[Event::Set(change.0, change.1)]).unwrap();
    place(&mut page, &session, 320.0, 200.0);
    let fresh = Session::open_with_state(decode(&data, DecodeProfile::Bundled).unwrap(), Trust::App, &[change]).unwrap();
    let mut cold = PageLayout::default();
    cold.layout.scale = 2.0;
    place(&mut cold, &fresh, 320.0, 200.0);
    let all = |p: &PageLayout, s: &Session<'_>| {
        (0..s.instances().len()).map(|i| p.layout.n(p.element(i).unwrap()).frame).collect::<Vec<_>>()
    };
    assert_eq!(all(&page, &session), all(&cold, &fresh));
}

#[test]
fn changing_text() {
    let data = bytes(CHANGING_TEXT_PAGE);
    let mut session = open(&data);
    let mut page = PageLayout::default();
    page.layout.scale = 2.0;
    place(&mut page, &session, 200.0, 400.0);
    let count = session.instances().len();
    let texts = |p: &PageLayout| {
        (0..count).map(|i| p.layout.n(p.element(i).unwrap()))
            .filter(|n| n.kind == Kind::Text).map(|n| n.frame).collect::<Vec<_>>()
    };
    let below = texts(&page)[2];
    for (i, value) in ["1234", "12", "1234", "12", "4321"].into_iter().enumerate() {
        session.step(&[Event::Set(SlotId(0), Input::Text(value))]).unwrap();
        place(&mut page, &session, 200.0, 400.0);
        let frames = texts(&page);
        if i == 0 || i == 4 {
            assert_eq!(frames[1].width, 28.0);
        }
        assert_eq!(frames[1].x + frames[1].width, 200.0);
        assert_eq!(frames[2], below);
    }
}

const MAXIMUM_LENGTHS_PAGE: &str = concat!(
    "4c4f4f4d0400080006636170706564047265737405616c6f6e6505616674657203746f7006626f74746f6d076c656164",
    "696e6700000000000c1100040b0003140d0003c8011000030230000501001100030b0003141000030230000502000100",
    "02010003100a0003a0060200011100040b0003140d0003c8011000030230000503000100010a0003a00601030500010d",
    "00033c001100030b000314100003023000050400010002010003000a0003a0060205061100040a0003140f0003641000",
    "030230000505001100030a000314100003023000050600000002010003000b0003900302080900000201000300020005",
    "07040204070a0b00000700",
);

const WIDTH_PAGE: &str = concat!(
    "4c4f4f4d0400090008696e66696e69747903726f77077772617070656406666974746564087363726f6c6c656408616e",
    "63686f72656406626f74746f6d06636f6c756d6e0000000000111100020a0003500b000314001100030a0005010b0003",
    "143000050200010001010003000200011100020a0003500b000314001100040a0005010b0003140c0003a00130000503",
    "00140001010003000203041100020b00050130000504001b000001060200010b00036401071100010b00031400110002",
    "0b00050130000505000c00010b00036402090a1100010b000314001100020b00050130000506000c0002550005070b00",
    "0364020c0d1100020b000501300005080000000101000300060205080b0e0f1000000700",
);

const MAX_WIDTH_PAGE: &str = concat!(
    "4c4f4f4d0400090008696e66696e69747903726f77077772617070656406666974746564087363726f6c6c656408616e",
    "63686f72656406626f74746f6d06636f6c756d6e0000000000111100020a0003500b000314001100030d0005010b0003",
    "143000050200010001010003000200011100020a0003500b000314001100040d0005010b0003140c0003a00130000503",
    "00140001010003000203041100020f00050130000504001b000001060200010b00036401071100010b00031400110002",
    "0f00050130000505000c00010b00036402090a1100010b000314001100020f00050130000506000c0002550005070b00",
    "0364020c0d1100020f000501300005080000000101000300060205080b0e0f1000000700",
);

const DIVIDER_SIZES_PAGE: &str = concat!(
    "4c4f4f4d040008000466756c6c05666978656406636170706564033530250468616c660474616c6c0573686f72740000",
    "0000000806000130000501000600020a00035030000502000600020d00037830000503000600020a0005043000050500",
    "06000130000506000600020b0003203000050700010002010003000b000358020405000002010003000a0003d8040500",
    "010203060700000700",
);

const UPRIGHT_DIVIDERS_PAGE: &str = concat!(
    "4c4f4f4d04000700016106627574746f6e0162057374726970046c697374076c656164696e670000000101020001000d",
    "0300010000050100060001300005020003000100000503000700022303000b00033c0300010203000100000501000600",
    "01300005040003000100000503001e00010b000350030405060600013000050500100002270006010300280100010821",
    "00010100030001091e00010b000364010a00000301000300020005060a0003d8040303070b0c00000700",
);

const MINIMUM_LENGTHS_PAGE: &str = concat!(
    "4c4f4f4d04000d00046672656507666c6f6f726564056669727374066d6964646c65046c61737403746f7006626f7474",
    "6f6d0472657374047769646506736872756e6b046b657074076c656164696e670000000000121100030b000314100003",
    "0230000501001100040b0003140c0003d804100003023000050200010002010003000a0003a0060200011100040b0003",
    "140c0003b4011000030230000503001100030b0003141000030230000504001100040b0003140c0003ac021000030230",
    "00050500010002010003000a0003d804030304051100030a0003141000030230000506001100040a0003140e0003ac02",
    "100003023000050700000002010003000b000390030207081100030b0003141000030230000508001100020a0003bc05",
    "0b00031400010004010003000c0003d8041000030230000509010b010002010003000a0003a006020a0c1100040b0003",
    "140d0003c801100003023000050a001100040b0003140c0003bc05100003023000050b00010002010003000a0003a006",
    "020e0f000002010003000200050c050206090d101100000700",
);

const CHANGING_MINIMUM_PAGE: &str = concat!(
    "4c4f4f4d04000400056c6561737403746f7006626f74746f6d00010103ac02000101010000031100030a000314100003",
    "0230000502001100040a0003140e0100100003023000050300000001010003000200010200000700",
);

const PIXEL_SHARES_PAGE: &str = concat!(
    "4c4f4f4d04000700046c65616404626c6f620673686172657309706c61696e4c65616409706c61696e426c6f62097468",
    "6972644c65616400000000000d1100030b000314100004000000000000e03f30000501001100030a00030c0b00031430",
    "000502001100020b000314100004000000000000e03f0001000301000300630005030a0003b205030001021100030b00",
    "0314100004000000000000e03f30000504001100030a00030c0b00031430000505001100020b00031410000400000000",
    "0000e03f00010002010003000a0003b205030405061100030b0003141000048a1f63ee5a42d63f30000506001100020a",
    "00030c0b000314001100020b0003141000043b70ce88d2dee43f0001000301000300630005030a0003b2050308090a00",
    "0002010003000a0003b2050303070b0c00000700",
);

const FIRST_BASELINE_PAGE: &str = concat!(
    "4c4f4f4d04000600017403616263067365636f6e64056c6162656c0d6669727374426173656c696e6500010105020001",
    "010100000503000100010000030001000005030000000101000302020001030001000005040001000201000308020005",
    "050202030400000700",
);

const CHANGING_TEXT_PAGE: &str = concat!(
    "4c4f4f4d040005000174013103526f770562656c6f770001010502000101010000060300010000050300050000000300",
    "010001000001000101000310030001020300010000050400000001010003040203040500000700",
);
