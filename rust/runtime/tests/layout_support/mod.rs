use loom_runtime::{
    access::AccessHost,
    binary::DecodeProfile,
    display::Grid,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
    },
    model::{Frame, SlotId, Trust, Value},
    page::{HostPlacement, Page, Surface},
    session::{Input, Session},
};

pub struct Labels;

impl TextHost for Labels {
    fn text(&mut self, item: TextItem<'_>, limit: f64) -> TextAnswer {
        let width = item.text.len() as f64 * 7.0;
        let lines = if width <= limit { 1.0 } else { (width / limit.max(1.0)).ceil() };
        TextAnswer { size: Size { width: width.min(limit), height: lines * 17.0 }, reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size { width: 20.0, height: 20.0 }
    }

    fn text_baseline(&mut self, session: &Session<'_>, instance: u32) -> Option<f64> {
        let text = property(session, instance as usize, 0)?;
        Some(if session.values().text(text).unwrap().contains('!') { 5.0 } else { 13.0 })
    }
}

pub fn property(session: &Session<'_>, at: usize, key: u16) -> Option<Value> {
    let props = session.instances()[at].properties.slice(session.properties())?;
    props.iter().find(|p| p.key == key).map(|p| p.value)
}

pub fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
}

pub fn open<'a>(data: &'a [u8], state: &[(SlotId, Input<'_>)], trust: Trust) -> Session<'a> {
    if trust == Trust::App {
        let document = decode(data, DecodeProfile::Bundled).unwrap();
        Session::open_with_state(document, trust, state).unwrap()
    } else {
        Session::open_restricted(data, trust, state, &[]).unwrap()
    }
}

pub fn page() -> PageLayout {
    let mut page = PageLayout::default();
    page.layout.scale = 2.0;
    page
}

pub fn all(page: &PageLayout, session: &Session<'_>) -> Vec<Frame> {
    (0..session.instances().len()).map(|i| page.layout.n(page.element(i).unwrap()).frame).collect()
}

pub fn place(page: &mut PageLayout, session: &Session<'_>, width: f64, height: f64) {
    page.layout(session, &mut Labels, Size { width, height }).unwrap();
}

pub fn named(page: &PageLayout, session: &Session<'_>, id: &str) -> Frame {
    let at = (0..session.instances().len())
        .find(|&at| property(session, at, 48).is_some_and(|v| session.values().text(v).unwrap() == id))
        .unwrap_or_else(|| panic!("missing {id}"));
    page.layout.n(page.element(at).unwrap()).frame
}

pub fn frames(code: &str, width: f64, height: f64) -> impl Fn(&str) -> Frame {
    let data = bytes(code);
    let session = open(&data, &[], Trust::App);
    let mut page = page();
    place(&mut page, &session, width, height);
    let mut frames = std::collections::BTreeMap::new();
    for at in 0..session.instances().len() {
        if let Some(id) = property(&session, at, 48) {
            frames.insert(
                session.values().text(id).unwrap().to_string(),
                page.layout.n(page.element(at).unwrap()).frame,
            );
        }
    }
    move |id| frames[id]
}

impl AccessHost for Labels {}

pub fn hosted(data: &[u8], state: &[(SlotId, Input<'_>)], trust: Trust) -> Box<Page<'static>> {
    Page::prepare_hosted(
        data,
        trust,
        state,
        None,
        &[],
        Default::default(),
        Surface::default(),
        None,
        Vec::new(),
        Default::default(),
        true,
        false,
        false,
        Default::default(),
        &mut Labels,
    )
    .unwrap()
}

pub fn place_host(page: &mut Page<'_>, host: &mut impl TextHost, viewport: Size) {
    let surface = Surface { viewport, grid: Grid { factor: 1.0, backing: 2.0 }, ..Surface::default() };
    let options = HostPlacement {
        curve: None,
        heights: Vec::new(),
        holds_hidden_pages: false,
        resize: false,
        reflow: false,
        margin: 250.0,
        least_pass_limit: 16_384,
        measures_per_view: 64,
        fractional: false,
    };
    page.place_host_frames(host, surface, options, &[], Vec::new(), (false, 0, None)).unwrap();
}
