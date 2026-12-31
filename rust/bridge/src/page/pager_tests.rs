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

#[test]
fn probing_nested_pagers_returns_inside_out_absolute_offsets_but_keeps_both_at_rest() {
    let mut stage = Stage::ready(r#"
        state outerPage = 1
        state innerPage = 0
        state reports = 0
        Pager(selection: $outerPage) {
            Rect()
            Pager(selection: $innerPage) { Rect(); Rect() }.fillWidth().fillHeight().onPage { reports += 1 }.id("inner")
            Rect()
        }.fillWidth().fillHeight().onPage { reports += 1 }.id("outer")
    "#);
    let (inner, outer) = (stage.identity("inner"), stage.identity("outer"));
    // The inner pager can take one width; the remaining 30 points move the outer
    // pager from its selected second page. Neither number is a relative delta.
    let probe = |stage: &Stage| {
        let (owner, steps) = turn(stage, [100., 100.], -230.).unwrap();
        assert_eq!(owner, inner);
        assert_eq!(steps, [(inner, 200.), (outer, 230.)]);
        steps
    };
    // The host may still give the first packet to a child screen or refuse it.
    let reports = stage.value("reports");
    probe(&stage);
    assert_eq!((stage.wake(), stage.due()), (None, None));
    assert_eq!(stage.draw(1., &[]), None);
    assert_eq!((stage.offset("inner"), stage.offset("outer")), (0., 200.));
    assert_eq!(stage.value("reports"), reports);

    // After accepting another, identical probe, project its returned offsets.
    for ((_, x), name) in probe(&stage).into_iter().zip(["inner", "outer"]) {
        stage.scroll(name, x);
    }
    stage.draw(1., &[]);
    assert_eq!((stage.offset("inner"), stage.offset("outer")), (200., 230.));
    assert_eq!(stage.value("innerPage"), "0");
    assert_eq!(stage.value("outerPage"), "1");
}

const NESTED_TURNS: &str = r#"
    state outerPage = 1
    state innerPage = 0
    state reports = 0
    Pager(selection: $outerPage) {
        Rect()
        Pager(selection: $innerPage) { Rect(); Rect() }.fillWidth().fillHeight().onPage { reports += 1 }.id("inner")
        Rect()
    }.fillWidth().fillHeight().onPage { reports += 1 }.id("outer")
"#;

fn accept_turn(stage: &Stage, chain: &[(u64, f64)]) {
    let steps: Vec<_> = chain.iter().map(|&(id, x)| [Input::Int(id as i64), Input::Double(x)]).collect();
    let steps: Vec<_> = steps.iter().map(|step| Input::List(step)).collect();
    stage.ask(&[Input::Text("turnPagers"), Input::Double(stage.time), Input::Double(0.25), Input::List(&steps)]);
}

#[test]
fn accepted_chain_tracks_absolute_positions_and_releases_or_cancels_once() {
    for cancel in [false, true] {
        let mut stage = Stage::ready(NESTED_TURNS);
        let reports: usize = stage.value("reports").parse().unwrap();
        let (_, steps) = turn(&stage, [100.; 2], -230.).unwrap();
        accept_turn(&stage, &steps);
        assert_eq!((stage.offset("inner"), stage.offset("outer")), (200., 230.));
        assert_eq!(stage.value("reports"), (reports + 2).to_string());
        assert_eq!(stage.due(), Some(0.25));
        stage.time = 0.04;
        if cancel { stage.events([0.; 2], &[&[Input::Int(27)]]); }
        else { stage.events([0.; 2], &[&[Input::Int(22), Input::Double(0.), Input::Double(0.)]]); }
        assert_eq!(stage.value("innerPage"), if cancel { "0" } else { "1" });
        assert_eq!(stage.value("outerPage"), if cancel { "1" } else { "2" });
        assert_eq!(stage.value("reports"), (reports + 4).to_string());
        stage.draw(1., &[]);
        assert_eq!(stage.value("reports"), (reports + 4).to_string());
        assert_eq!(stage.due(), None);
    }
}

#[test]
fn accepted_chain_refreshes_only_the_pagers_that_moved() {
    let mut stage = Stage::ready(NESTED_TURNS);
    stage.reduces_motion = true;
    stage.draw(0., &[]);
    let (_, steps) = turn(&stage, [100.; 2], -230.).unwrap();
    accept_turn(&stage, &steps);
    stage.time = 0.2;
    let inner = stage.identity("inner");
    accept_turn(&stage, &[(inner, 190.)]);
    within(stage.due().unwrap(), 0.05, 1e-9);
    stage.draw(0.26, &[]);
    assert_eq!((stage.value("innerPage"), stage.value("outerPage")), ("0".into(), "1".into()));
    assert_eq!((stage.offset("inner"), stage.offset("outer")), (190., 200.));
    within(stage.due().unwrap(), 0.19, 1e-9);
    stage.draw(0.46, &[]);
    assert_eq!(stage.value("innerPage"), "1");
    assert_eq!(stage.due(), None);
}

#[test]
fn an_accepted_rtl_turn_uses_logical_travel_and_drops_detached_owners() {
    let mut stage = Stage::open(r#"
        state page = 1
        state visible = true
        state reports = 0
        VStack { if visible { Pager(selection: $page) { Rect(); Rect(); Rect() }.fillWidth().fillHeight().onPage { reports += 1 }.id("pager") } }
    "#);
    stage.right_to_left = true;
    stage.draw(0., &[]);
    let pager = stage.identity("pager");
    accept_turn(&stage, &[(pager, 190.)]);
    stage.time = 0.03;
    stage.events([0.; 2], &[&[Input::Int(22), Input::Double(0.), Input::Double(0.)]]);
    assert_eq!(stage.value("page"), "2");
    stage.draw(1., &[]);
    accept_turn(&stage, &[(pager, 30.)]);
    let reports = stage.value("reports");
    stage.draw(1.1, &[("visible", Input::Bool(false))]);
    stage.draw(2., &[]);
    assert_eq!(stage.value("reports"), reports);
    assert_eq!(stage.value("page"), "2");
    assert_eq!(stage.due(), None);
}

#[test]
fn lifting_short_of_a_second_turn_slides_back_from_the_current_offset() {
    let mut stage = Stage::ready(PAGES);
    let id = stage.identity("pager");
    let lift = |stage: &Stage| { stage.events([0.; 2], &[&[Input::Int(22), Input::Double(0.), Input::Double(0.)]]); };
    accept_turn(&stage, &[(id, 120.)]);
    stage.draw(0., &[]);
    lift(&stage);
    stage.draw(0.1, &[]);
    stage.draw(1.1, &[]);
    assert_eq!(stage.value("page"), "1");
    let (_, steps) = turn(&stage, [100.; 2], -40.).unwrap();
    assert_eq!(steps, [(id, 240.)]);
    accept_turn(&stage, &steps);
    stage.time += 0.2;
    lift(&stage);
    assert_eq!(stage.value("page"), "1");
    near(stage.offset("pager"), 240.);
    stage.draw(stage.time, &[]);
    near(stage.pictures()["1"].x, -40.);
    stage.draw(2.3, &[]);
    near(stage.pictures()["1"].x, 0.);
}
