#![forbid(unsafe_code)]
use loom_compiler::{Options, Trust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
    },
    model::{SlotId, Value},
    session::{Event, Input, Session},
};

struct FixedMeasurer;

impl TextHost for FixedMeasurer {
    fn text(&mut self, item: TextItem<'_>, max_width: f64) -> TextAnswer {
        let width = item.text.chars().count() as f64 * 7.;
        let size = if max_width.is_finite() && width > max_width && max_width > 0. {
            Size {
                width: max_width,
                height: 16. * (width / max_width).ceil(),
            }
        } else {
            Size { width, height: 16. }
        };
        TextAnswer {
            size,
            reusable: true,
        }
    }
    fn image(&mut self, _: &str) -> Size {
        Size {
            width: 20.,
            height: 20.,
        }
    }
}

#[test]
fn layerless_effects() {
    let source = r#"state on = true
state shown = true
state log = []
component Badge() { if on { Text("on") } else { Text("off") } }
component Dots() { for i in [1, 2] key i { Circle() } }
component Pair() { Group { Text("a"); Text("b") } }
VStack {
    if shown {
        Badge().onAppear { log.append("badge in") }.onDisappear { log.append("badge out") }.onChange(of: on) { log.append("badge") }
        Dots().onAppear { log.append("dots in") }.onDisappear { log.append("dots out") }.onChange(of: on) { log.append("dots") }
        Pair().onAppear { log.append("pair in") }.onDisappear { log.append("pair out") }.onChange(of: on) { log.append("pair") }
    }
}"#;
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let compiled = compile(source, &options).unwrap();
    assert!(
        !compiled
            .warnings
            .iter()
            .any(|w| w.message.contains("dropped")),
        "{:?}",
        compiled.warnings
    );
    let compiled = compile(
        source,
        &Options {
            lints: false,
            ..options
        },
    )
    .unwrap();
    let bytes = compiled.document.encoded().unwrap();
    let open = || {
        Session::open(
            decode(&bytes, DecodeProfile::Bundled).unwrap(),
            loom_runtime::model::Trust::App,
        )
        .unwrap()
    };
    let mut session = open();
    let slot = |name: &str| {
        let index = session
            .document()
            .slots
            .iter()
            .position(|slot| session.values().string(slot.name).unwrap() == name)
            .unwrap();
        SlotId(index as u32)
    };
    let (on, shown, log) = (slot("on"), slot("shown"), slot("log"));
    let reset = [Event::Set(log, Input::List(&[]))];
    let mut page = PageLayout::default();
    let mut run = |slot: Option<SlotId>| {
        if let Some(id) = slot {
            session.project_changes(&[]).unwrap();
            session.step(&[Event::Set(id, Input::Bool(false))]).unwrap();
        }
        session.step(&reset).unwrap();
        if slot.is_some() {
            session.finish_project_changes().unwrap();
        }
        layout(&mut session, &mut page);
        entries(&session, log)
    };
    assert_eq!(run(None), ["badge in", "dots in", "pair in"]);
    assert_eq!(run(Some(on)), ["badge", "dots", "pair"]);
    assert_eq!(run(Some(shown)), ["badge out", "dots out", "pair out"]);

    let mut session = open();
    let mut page = PageLayout::default();
    session.step(&reset).unwrap();
    layout(&mut session, &mut page);
    assert_eq!(entries(&session, log), ["badge in", "dots in", "pair in"]);

    session.step(&[Event::Set(on, Input::Bool(false))]).unwrap();
    assert_eq!(
        entries(&session, log),
        ["badge", "badge in", "dots", "dots in", "pair", "pair in"]
    );
    session.step(&reset).unwrap();
    assert!(entries(&session, log).is_empty());
    layout(&mut session, &mut page);
    assert!(entries(&session, log).is_empty());

    session
        .step(&[Event::Set(shown, Input::Bool(false))])
        .unwrap();
    session.step(&reset).unwrap();
    layout(&mut session, &mut page);
    assert_eq!(
        entries(&session, log),
        ["badge out", "dots out", "pair out"]
    );
}

fn layout(session: &mut Session<'_>, page: &mut PageLayout) {
    page.layout(
        session,
        &mut FixedMeasurer,
        Size {
            width: 100.,
            height: 100.,
        },
    )
    .unwrap();
    session.run_appearance_handlers(page).unwrap();
}

fn entries(session: &Session<'_>, log: SlotId) -> Vec<String> {
    let Value::List(log) = session.state()[log.0 as usize] else {
        panic!("expected log list")
    };
    let values = session.values();
    let mut entries: Vec<_> = values
        .list(log)
        .unwrap()
        .iter()
        .map(|&v| values.text(v).unwrap())
        .collect();
    entries.sort();
    entries
}
