use super::{super::{access::{self, LoomAccessNode, text}, field, window}, Input, Page, running};
use loom_bridge::{Allowed, Frame, SpokenItem, act_on_spoken, field_speech::FieldSpeech, spoken_items, spoken_word, with_page};

const PAGE: u64 = 1 << 61;
const MENU: u64 = 1 << 62;
const VOICE: u64 = 1 << 63;
const LEVEL: u32 = 56;
const LEVELS: u64 = 31;
const TEXT_ROLE: u32 = 4;
const MENU_ITEM: u32 = 16;

const PRESS: u32 = 0;
const FOCUS: u32 = 4;
const EDIT: u32 = 5;
const NAMED: u32 = 7;
const SELECT: u32 = 8;

const JOINS_PREVIOUS: u32 = 1;
const BACKWARDS: u32 = 2;
const MEASURED: u32 = 4;

struct Offer {
    identity: u64,
    part: u32,
    allowed: Allowed,
    has_range: bool,
    actions: Vec<(String, Option<String>)>,
}

#[derive(Default)]
pub(super) struct Described {
    revision: u64,
    reads_sensitive: bool,
    offers: Vec<Offer>,
}

fn flags(item: &SpokenItem) -> u32 {
    let told = &item.told;
    let state = |is_on: Option<bool>, known: u32, on: u32| is_on.map_or(0, |is_on| known | if is_on { on } else { 0 });
    let given = [
        (!told.is_enabled, access::DISABLED),
        (told.range.is_some(), access::RANGE),
        (told.is_focused, access::FOCUSED),
        (item.text.is_some(), access::SELECT),
        (told.secret, access::SECRET),
        (told.scroll.is_some_and(|(_, is_horizontal)| is_horizontal), access::HORIZONTAL),
    ];
    let given = given.iter().filter(|(is_given, _)| *is_given).fold(told.allowed.0, |flags, (_, flag)| flags | flag);
    given | state(told.on, access::CHECKABLE, access::CHECKED) | state(told.is_selected, access::SELECTABLE, access::SELECTED)
}

fn send(id: u64, part: u32, role: u32, flags: u32, frame: Frame, [value, low, high, jump]: [f64; 4], texts: [&str; 3]) {
    let [x, y, w, h] = [frame.x, frame.y, frame.width, frame.height].map(|side| side as f32);
    let [Some(label), Some(said), Some(help)] = texts.map(field::sanitized_c_box) else { return };
    let node = LoomAccessNode { x, y, w, h, role, flags, value, low, high, jump };
    access::loom_access_node(id, part, node, label.as_ref(), said.as_ref(), help.as_ref());
}

fn send_text(speech: &FieldSpeech) {
    for (at, run) in speech.runs.runs().enumerate() {
        let line = speech.lines.get(at).and_then(Option::as_ref);
        let [x, y, w, h] = line.map_or([0.; 4], |line| [line.frame.x, line.frame.y, line.frame.width, line.frame.height].map(|side| side as f32));
        let told = [(run.joins_previous, JOINS_PREVIOUS), (run.is_backwards, BACKWARDS), (line.is_some(), MEASURED)];
        let flags = told.iter().filter(|(is_told, _)| *is_told).fold(0, |flags, (_, flag)| flags | flag);
        text::loom_access_run(text::LoomAccessRun { x, y, w, h, flags });
        for (at, &bytes) in run.characters.iter().enumerate() {
            let [x, width] = line.and_then(|line| line.characters.get(at)).map_or([0.; 2], |place| [place.x as f32, place.width as f32]);
            text::loom_access_character(bytes, run.words.iter().any(|&word| usize::from(word) == at), x, width);
        }
    }
    if let Some(selection) = &speech.selection {
        let [anchor, caret] = [&selection.anchor, &selection.caret].map(|place| [place.run as u32, place.character as u32]);
        text::loom_access_selection(anchor[0], anchor[1], caret[0], caret[1]);
    }
}

impl Page {
    pub(super) fn describe(&self) -> f64 {
        if !access::loom_access_active() {
            return f64::INFINITY;
        }
        let view = self.0.view.get();
        if self.has_popup() {
            for (level, (page, corner)) in (1..=LEVELS).zip(self.levels()) {
                page.describe_page(PAGE | level << LEVEL, corner);
            }
        } else if self.shows_menu() {
            self.describe_menu();
        } else {
            self.describe_page(PAGE, [0.; 2]);
        }
        let speech = with_page(self.0.id, |page| page.speech(access::loom_access_frame(), view.now, false).ok()).flatten().unwrap_or_default();
        for (part, said) in &speech.lines {
            send(VOICE, *part, TEXT_ROLE, access::LIVE, Frame::default(), [0.; 4], [said, "", ""]);
        }
        speech.next.unwrap_or(f64::INFINITY)
    }

    fn describe_page(&self, tag: u64, [left, top]: [f64; 2]) {
        let [width, height] = self.0.view.get().size;
        let reads_sensitive = access::loom_access_screen_reader();
        let area = Frame { x: 0., y: 0., width, height };
        let (revision, items) = spoken_items(self.0.id, reads_sensitive, area).unwrap_or_default();
        let selected = self.read(|page| spoken_word(page.session, "Selected")).as_deref().and_then(field::sanitized_c_box);
        for item in &items {
            let told = &item.told;
            let [value, low, high] = told.range.unwrap_or_default();
            let jump = told.scroll.map_or(0., |(jump, _)| jump);
            let frame = Frame { x: told.frame.x + left, y: told.frame.y + top, ..told.frame };
            send(tag | item.identity, told.part, told.role as u32, flags(item), frame, [value, low, high, jump], [&told.label, &told.value, &told.help]);
            if told.is_selected == Some(true) && let Some(selected) = &selected {
                access::loom_access_selected_word(selected.as_ref());
            }
            for name in told.actions.iter().filter_map(|(name, _)| field::sanitized_c_box(name)) {
                access::loom_access_action(name.as_ref());
            }
            if let Some(text) = &item.text {
                send_text(text);
            }
        }
        let offers = items.into_iter().map(|SpokenItem { identity, told, .. }| Offer {
            identity,
            part: told.part,
            allowed: told.allowed,
            has_range: told.range.is_some(),
            actions: told.actions,
        });
        self.0.described.replace(Described { revision, reads_sensitive, offers: offers.collect() });
    }

    fn describe_menu(&self) {
        let rows = with_page(self.0.id, |page| {
            let menu = page.edit_menus().open()?;
            Some(menu.rows.iter().enumerate().map(|(at, row)| (row.title.clone(), row.frame, row.enabled, menu.selected == Some(at))).collect::<Vec<_>>())
        });
        for (part, (title, frame, is_enabled, is_selected)) in (0..).zip(rows.flatten().unwrap_or_default()) {
            let flags = Allowed::PRESS.0 | if is_enabled { 0 } else { access::DISABLED } | if is_selected { access::FOCUSED } else { 0 };
            send(MENU, part, MENU_ITEM, flags, frame, [0.; 4], [&title, "", ""]);
        }
    }

    fn perform(&self, id: u64, part: u32, action: u32, value: f64, text: &str) {
        if id == MENU && action == PRESS {
            return self.choose_row(part as usize);
        }
        let level = if id & (MENU | VOICE) == 0 { id >> LEVEL & LEVELS } else { 0 };
        if self.has_popup() || level > 0 {
            if let Some((page, _)) = level.checked_sub(1).and_then(|level| self.levels().into_iter().nth(level as usize)) {
                page.perform(id & !(LEVELS << LEVEL), part, action, value, text);
            }
            return;
        }
        let described = self.0.described.borrow();
        let Some(offer) = described.offers.iter().find(|offer| PAGE | offer.identity == id && offer.part == part) else { return };
        let takes_keys = matches!(action, FOCUS | SELECT) || action == EDIT && !offer.has_range;
        if self.shows_menu() || takes_keys && !self.0.view.get().is_key {
            return;
        }
        let names = offer.actions.iter().map(|(name, id)| id.as_ref().map(|id| [Input::Text(id), Input::Text(name)])).collect::<Vec<_>>();
        let names = names.iter().zip(&offer.actions).map(|(pair, (name, _))| pair.as_ref().map_or(Input::Text(name), |pair| Input::List(pair)));
        let names = names.collect::<Vec<_>>();
        let number = (value.is_finite() && action == EDIT && offer.allowed.has(Allowed::FOCUS)).then(|| value.to_string());
        let given = if action == NAMED { Input::List(&names) } else { Input::Text(number.as_deref().unwrap_or(text)) };
        let view = self.0.view.get();
        let [width, height] = view.size.map(Input::Double);
        let start = Input::Double(0.);
        act_on_spoken(self.0.id, described.revision, part, &[
            Input::Int(offer.identity as i64),
            Input::Bool(described.reads_sensitive),
            Input::Int(action.into()),
            if value.is_finite() { Input::Double(value) } else { Input::Null },
            given,
            start,
            start,
            width,
            height,
            Input::Double(view.now),
        ]);
        drop(described);
        self.collect();
        self.open_link();
        self.publish();
        self.changed();
    }
}

fn perform(id: u64, part: u32, action: u32, value: f64, text: &str) {
    if let Some(page) = running() {
        page.perform(id, part, action, value, text);
    }
}

pub(super) fn listen() {
    access::perform_with(perform);
}

#[cfg(all(test, feature = "capture"))]
mod tests {
    use super::{super::tests::film, *};

    #[test]
    fn a_screen_reader_sees_the_page_and_acts_on_it() {
        let source = r#"
            state level = 40
            VStack(spacing: 0) {
                Rect().frame(width: 60, height: 20).accessibility("Load", role: "button").onTap { emit("loaded") }
                Slider(level, min: 0, max: 100).frame(width: 60, height: 20).accessibility("Volume", role: "slider").onChange { emit("level", newValue) }
            }
        "#;
        let (heard, _) = film(source, [60., 40.], |index, page| {
            if index == 0 {
                return true;
            }
            access::set_active_for_test(true);
            page.describe();
            let offers = page.0.described.borrow().offers.iter().map(|offer| (offer.identity, offer.part, offer.has_range)).collect::<Vec<_>>();
            let &[button, slider] = &offers[..] else { panic!("{offers:?}") };
            assert_eq!([button.2, slider.2], [false, true]);
            page.perform(PAGE | button.0, button.1, PRESS, f64::NAN, "");
            page.perform(PAGE | slider.0, slider.1, EDIT, 70., "");
            page.perform(PAGE | 1, 99, PRESS, f64::NAN, "");
            access::set_active_for_test(false);
            false
        });
        assert_eq!(heard, ["loaded", "level Double(70.0)"]);
    }
}
