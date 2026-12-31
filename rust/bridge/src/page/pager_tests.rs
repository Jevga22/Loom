use super::{queries::query, stage::{Stage, near, within}};
use loom_runtime::{layout::tree::Kind, session::Input};

/// The pages one wheel packet turns: the pager that owns the swipe and each pager's new offset.
type Turn = Option<(u64, Vec<(u64, f64)>)>;

/// Asks what `Screen.scroll` asks for a precise sideways packet.
fn turn(stage: &Stage, [x, y]: [f64; 2], dx: f64) -> Turn {
    let [x, y, dx, dy] = [x, y, dx, 0.].map(Input::Double);
    let reply = query(stage.id, &[Input::Text("wheelTargets"), x, y, dx, dy, Input::Null, Input::Bool(false), Input::Bool(true)]).unwrap();
    let word = |bytes: &[u8]| u64::from_le_bytes(bytes.try_into().unwrap());
    // Three targets and the tokens byte stand before the pager's part.
    let pager = &reply[25..];
    (!pager.is_empty()).then(|| {
        let steps = pager[9..].chunks_exact(16).map(|step| (word(&step[..8]), f64::from_bits(word(&step[8..])))).collect();
        (word(&pager[1..9]), steps)
    })
}

#[test]
fn a_swipe_over_a_strip_that_blocks_paging_keeps_the_page() {
    let strip = r#"HStack { Text("Emoji") }.frame(width: 200, height: 40).background(.card)"#;
    let blocking = format!("{strip}.blocksPaging()");
    for (overlay, y, turns) in [
        (strip.to_owned(), 20., true),
        (blocking.clone(), 20., false),
        (format!("{strip}.blocksPaging(false)"), 20., true),
        (blocking.clone(), 100., true),
        (format!("{blocking}\nRect().frame(width: 200, height: 40)"), 20., true),
    ] {
        let stage = Stage::ready(&format!(r#"
            state page = 0
            ZStack(alignment: .topLeading) {{
                Pager(selection: $page) {{ Rect(); Rect() }}.frame(width: 200, height: 200).onChange {{ emit("page", newValue) }}.id("pager")
                {overlay}
            }}
        "#));
        let pager = stage.identity("pager");
        let wanted = turns.then(|| (pager, vec![(pager, 120.)]));
        assert_eq!(turn(&stage, [100., y], -120.), wanted, "{overlay} at {y}");
    }
}

#[test]
fn a_page_that_was_left_is_not_drawn() {
    let mut stage = Stage::open(r#"
        state page = 0
        Pager(selection: $page) {
            VStack { Image("first").frame(width: 40, height: 40).offset(x: 100) }.fillWidth().fillHeight()
            VStack { Image("second").frame(width: 40, height: 40) }.fillWidth().fillHeight()
        }.fillWidth().fillHeight().id("pager")
    "#);
    let shown = |stage: &mut Stage, time| {
        for _ in 0..2 {
            stage.draw(time, &[]);
        }
        stage.art().into_iter().map(|picture| picture.name).collect::<Vec<_>>()
    };
    assert_eq!(shown(&mut stage, 0.), ["first"]);
    let pager = stage.identity("pager");
    assert_eq!(turn(&stage, [100., 100.], -90.), Some((pager, vec![(pager, 90.)])));
    stage.scroll("pager", 90.);
    assert_eq!(shown(&mut stage, 0.1), ["first", "second"]);
    // The finger lifts before half a page, so the host puts the pager back.
    stage.scroll("pager", 0.);
    shown(&mut stage, 4.);
    assert_eq!(shown(&mut stage, 5.), ["first"]);
    stage.set("page", Input::Int(1));
    shown(&mut stage, 5.5);
    assert_eq!(shown(&mut stage, 6.), ["second"]);
}

const PAGES: &str = r#"
    state page = 0
    Pager(selection: $page) { for i in range(4) { Media("\(i)").fillWidth().fillHeight() } }.fillWidth().fillHeight().opacity(env.reduceMotion ? 1 : 0.5).id("pager")
"#;

#[test]
fn a_swipe_catches_a_moving_page() {
    let mut stage = Stage::ready(PAGES);
    let pager = stage.identity("pager");
    stage.set("page", Input::Int(1));
    stage.draw(0., &[]);
    stage.draw(0.1, &[]);
    let caught = stage.pictures()["1"].x;
    assert!(caught > 1. && caught < 199., "{caught}");
    let Some((owner, steps)) = turn(&stage, [100., 100.], 10.) else { panic!("no turn") };
    assert_eq!((owner, steps.len(), steps[0].0), (pager, 1, pager));
    within(steps[0].1, 200. - caught - 10., 0.01);
    // The host sends the pager's new offset as a distance from the page it is going to, one width in.
    let scroll = [Input::Int(stage.instance("pager").into()), Input::Double(steps[0].1 - 200.)];
    stage.ask(&[Input::Text("render"), Input::List(&stage.surface()), Input::List(&[Input::List(&scroll)])]);
    within(stage.pictures()["1"].x, caught + 10., 0.01);
    stage.draw(0.2, &[]);
    within(stage.pictures()["1"].x, caught + 10., 0.01);
}

const FEED: &str = r#"
    state page = 0
    state loaded = 0
    state height = 50
    Pager(selection: $page) {
        Rect()
        ScrollView { List(spacing: 0) {
            for i in range(100) key i { Media("\(i)").fillWidth().frame(height: height).onAppear { loaded += 1 } }
        } }.fillWidth().fillHeight()
    }.fillWidth().fillHeight().id("pager")
"#;

#[test]
fn rows_of_a_page_are_built_when_the_page_shows() {
    let built = |stage: &Stage| {
        stage.page(|live| live.page.session().instances().iter().filter(|item| item.kind == Kind::Media as u8).count())
    };
    for swipes in [false, true] {
        let mut stage = Stage::ready(FEED);
        stage.draw(1., &[]);
        assert_eq!((built(&stage), stage.value("loaded")), (0, "0".to_owned()), "{swipes}");
        if swipes {
            let pager = stage.identity("pager");
            assert_eq!(turn(&stage, [100., 100.], -60.), Some((pager, vec![(pager, 60.)])));
            stage.scroll("pager", 60.);
            stage.draw(1., &[]);
            let shown = stage.pictures();
            for row in 0..4 {
                near(shown[&row.to_string()].x, 140.);
            }
        } else {
            stage.set("page", Input::Int(1));
            stage.draw(1., &[]);
        }
        assert_eq!((built(&stage), stage.value("loaded")), (7, "7".to_owned()), "{swipes}");
    }
}
