use super::{
    events::{Choice, Event, LoomWebkitArea, LoomWebkitEventKind as Kind, LoomWebkitField, event, tell},
    lock,
    visits::{self, Visits},
};
use crate::desktop::{
    media::{loom_image_close, loom_image_create, show_page},
    page_json::{Json, Parts, quoted},
    page_keys::{self, PageKeys},
    panes,
    web_page::loads,
    window,
};
use futures::{
    StreamExt,
    channel::mpsc::{UnboundedSender, unbounded},
};
use gpui::App;
use safer_ffi::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, VecDeque},
    fmt::Write,
    sync::{Mutex, mpsc::Sender},
};

const STEP: f64 = 40.;
const BUTTONS: [u32; 4] = [1, 3, 2, 8];
const DOWN: u32 = 16;
const COMMAND: u32 = 16;

#[derive_ReprC]
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LoomWebkitInputKind {
    Move,
    Press,
    Release,
    Wheel,
    Show,
    Hide,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoomWebkitInput {
    pub kind: LoomWebkitInputKind,
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub button: u32,
    pub clicks: u32,
    pub modifiers: u32,
}

pub enum Arrived {
    Text(u64, String),
    Failed(u32, u64),
    Refused(u32),
    Ended(u64),
}

#[derive(Default)]
pub struct Queue {
    items: VecDeque<Arrived>,
    waiting: bool,
}

#[derive(Default)]
pub struct Sheet {
    pub size: (u32, u32),
    pub bgra: Vec<u8>,
    pub fresh: bool,
}

pub struct Run {
    pub number: u64,
    pub commands: Sender<String>,
    pub sheets: HashMap<u32, Sheet>,
}

enum Menu {
    Options(usize),
    Paste(i64),
}

#[derive(Clone, Copy, PartialEq)]
struct Place {
    width: i64,
    height: i64,
    scale: f64,
    dark: bool,
}

pub struct Page {
    run: u64,
    ended: bool,
    awaiting: bool,
    attempt: u64,
    menu: Option<(u32, Menu)>,
    questions: HashMap<u32, i64>,
    held: Option<u32>,
    picture: u32,
    scrolls: bool,
    place: Option<Place>,
    scale: f64,
    fills_screen: bool,
    field: Option<(LoomWebkitArea, LoomWebkitField)>,
    composed: String,
    keys: PageKeys,
    pub visits: Visits,
}

pub static RUN: Mutex<Option<Run>> = Mutex::new(None);
pub static QUEUE: Mutex<Queue> = Mutex::new(Queue { items: VecDeque::new(), waiting: false });
static FRAMES: Mutex<Option<UnboundedSender<()>>> = Mutex::new(None);

thread_local! {
    static PAGES: RefCell<BTreeMap<u32, Page>> = const { RefCell::new(BTreeMap::new()) };
    static LAST: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
    static FOCUS: Cell<Option<(u32, u32)>> = const { Cell::new(None) };
    static HELD: Cell<Option<u32>> = const { Cell::new(None) };
}

fn wait(queue: &mut Queue) -> bool {
    !std::mem::replace(&mut queue.waiting, true)
}

pub fn arrive(item: Arrived) {
    let asks = {
        let mut queue = lock(&QUEUE);
        if let Arrived::Ended(run) = item {
            queue.items.retain(|item| !matches!(item, Arrived::Text(of, _) if *of == run));
        }
        queue.items.push_back(item);
        wait(&mut queue)
    };
    if asks {
        tell(Event::default());
    }
}

pub fn drawn() {
    if lock(&FRAMES).as_ref().is_some_and(|frames| frames.unbounded_send(()).is_ok()) {
        return;
    }
    let asks = wait(&mut lock(&QUEUE));
    if asks {
        tell(Event::default());
    }
}

pub fn watch(cx: &mut App) {
    let (send, mut frames) = unbounded();
    *lock(&FRAMES) = Some(send);
    cx.spawn(async move |cx| {
        while frames.next().await.is_some() {
            while frames.try_recv().is_ok() {}
            panes::enter_front();
            if !draw() {
                continue;
            }
            panes::share_requests();
            cx.update(|cx| {
                for handle in panes::windows() {
                    let _ = handle.update(cx, |_, window, cx| {
                        panes::enter(window);
                        window::settle(window, cx);
                    });
                }
            });
        }
    })
    .detach();
}

fn live(page: &Page) -> bool {
    lock(&RUN).as_ref().is_some_and(|run| run.number == page.run)
}

fn push(page: Option<u32>, action: &str, rest: &str) -> bool {
    let run = lock(&RUN);
    let Some(run) = run.as_ref() else { return false };
    let mut command = format!("{{\"do\":\"{action}\",\"page\":{}", page.unwrap_or(0));
    if !rest.is_empty() {
        let _ = write!(command, ",{rest}");
    }
    command.push('}');
    super::command_length(command.len()).is_some() && run.commands.send(command).is_ok()
}

fn members(values: &str) -> Option<&str> {
    let inside = values.trim().strip_prefix('{')?.strip_suffix('}')?;
    Some(inside.trim())
}

fn joined(first: String, rest: &str) -> String {
    if rest.is_empty() { first } else { format!("{first},{rest}") }
}

fn ticket() -> u32 {
    let (page, ticket) = LAST.get();
    let next = ticket.checked_add(1).unwrap_or(1);
    LAST.set((page, next));
    next
}

fn hold(page: u32, on: bool) {
    if on {
        HELD.set(Some(page));
    } else if HELD.get() == Some(page) {
        HELD.set(None);
    }
}

fn unfocus(page: u32) {
    if FOCUS.get().is_some_and(|(_, focused)| focused == page) {
        FOCUS.set(None);
    }
}

impl Page {
    fn push(&self, id: u32, action: &str, rest: &str) -> bool {
        live(self) && push(Some(id), action, rest)
    }

    fn dismiss(&mut self, id: u32) {
        if let Some((_, Menu::Paste(question))) = self.menu.take() {
            self.push(id, "answer", &format!("\"question\":{question},\"value\":false"));
        }
        hold(id, false);
    }

    fn typing(&self, id: u32) -> Event {
        let (area, field) = self.field.unwrap_or_default();
        Event { flag: self.field.is_some(), area, field, text: Some(self.composed.clone()), ..Event::new(Kind::Field, id) }
    }

    fn compose(&mut self, id: u32, text: String) -> Option<Event> {
        (text != self.composed).then(|| {
            self.composed = text;
            self.typing(id)
        })
    }

    fn leave_field(&mut self, id: u32) -> Option<Event> {
        let was_typing = self.field.take().is_some() | !std::mem::take(&mut self.composed).is_empty();
        was_typing.then(|| self.typing(id))
    }

    fn show(&mut self, id: u32, width: f64, height: f64, across: f64, dark: bool) -> bool {
        let next = Place { width: width.round() as i64, height: height.round() as i64, scale: width / across, dark };
        if across <= 0. || self.place == Some(next) || next.width <= 0 || next.height <= 0 {
            return false;
        }
        let Place { width, height, scale, dark } = next;
        let sent = self.push(id, "size", &format!("\"width\":{width},\"height\":{height},\"scale\":{scale},\"dark\":{dark}"));
        if sent {
            (self.place, self.scale) = (Some(next), scale);
        }
        sent
    }

    fn hide(&mut self, id: u32) -> bool {
        self.held = None;
        self.place.take().is_some() && self.push(id, "hide", "")
    }

    fn end(&mut self, id: u32) {
        self.ended = true;
        (self.field, self.fills_screen) = (None, false);
        self.composed.clear();
        self.dismiss(id);
        self.held = None;
        unfocus(id);
    }

    fn offer(&mut self, id: u32, menu: Menu) -> u32 {
        self.dismiss(id);
        let ticket = ticket();
        self.menu = Some((ticket, menu));
        hold(id, true);
        ticket
    }

    fn hear(&mut self, id: u32, name: &str, values: &Parts) -> Option<Event> {
        if name == "started" {
            (self.ended, self.awaiting) = (false, false);
        }
        if self.ended || self.awaiting && name == "progress" {
            return None;
        }
        let question = values.get("question").and_then(Json::whole);
        let mut event = event(name, id, values)?;
        match event.kind {
            Kind::Ended => self.end(id),
            Kind::Options if event.options.is_empty() => self.dismiss(id),
            Kind::Options => {
                let LoomWebkitArea { x, y, width, height } = event.area;
                event.area = LoomWebkitArea { x: x / self.scale, y: y / self.scale, width: width / self.scale, height: height / self.scale };
                event.ticket = self.offer(id, Menu::Options(event.options.len()));
            }
            Kind::Paste => {
                event.options = vec![Choice { command: Some("paste".into()), enabled: true, ..Choice::default() }];
                event.ticket = self.offer(id, Menu::Paste(question.unwrap_or_default()));
            }
            Kind::Field => {
                self.field = event.flag.then_some((event.area, event.field));
                if self.field.is_none() {
                    self.composed.clear();
                }
                event.text = Some(self.composed.clone());
            }
            Kind::FullScreen => {
                self.fills_screen = event.flag;
                return None;
            }
            _ => {
                if let Some(question) = question {
                    event.ticket = ticket();
                    self.questions.insert(event.ticket, question);
                }
            }
        }
        Some(event)
    }

    fn answer(&mut self, id: u32, ticket: u32, values: &str) -> bool {
        if let Some((_, menu)) = self.menu.take_if(|(open, _)| *open == ticket) {
            hold(id, false);
            let chosen = Parts::read(values);
            let index = chosen.as_ref().and_then(|chosen| chosen.get("index")?.whole()).and_then(|index| usize::try_from(index).ok());
            let text = chosen.as_ref().and_then(|chosen| chosen.get("text")).map_or_else(|| "\"\"".to_owned(), Json::source);
            return match (menu, index) {
                (Menu::Options(count), Some(index)) if index < count => self.push(id, "choose", &format!("\"index\":{index},\"text\":{text}")),
                (Menu::Options(_), _) => self.push(id, "choose", ""),
                (Menu::Paste(question), Some(0)) => self.push(id, "answer", &format!("\"question\":{question},\"value\":{text}")),
                (Menu::Paste(question), _) => self.push(id, "answer", &format!("\"question\":{question},\"value\":false")),
            };
        }
        let Some(question) = self.questions.remove(&ticket) else { return false };
        members(values).is_some_and(|rest| self.push(id, "answer", &joined(format!("\"question\":{question}"), rest)))
    }

    fn send(&mut self, id: u32, action: &str, ticket: u32, values: &str) -> bool {
        let Some(rest) = members(values) else { return false };
        match action {
            "answer" => self.answer(id, ticket, values),
            "load" | "reload" | "go" => {
                self.awaiting = true;
                self.dismiss(id);
                self.attempt += u64::from(action == "load");
                let sent = self.push(id, action, rest);
                self.ended &= !sent;
                sent
            }
            "run" | "call" | "find" => !self.ended && self.push(id, action, &joined(format!("\"call\":{ticket}"), rest)),
            "commit" | "insert" => Parts::read(values).and_then(|values| values.text("text")).is_some_and(|text| !text.is_empty()) && self.push(id, action, rest),
            _ => self.push(id, action, rest),
        }
    }

    fn input(&mut self, id: u32, input: LoomWebkitInput) -> bool {
        let LoomWebkitInput { kind, x, y, dx, dy, button, clicks, modifiers } = input;
        if ![x, y, dx, dy].iter().all(|part| part.is_finite()) {
            return false;
        }
        match kind {
            LoomWebkitInputKind::Show => return self.show(id, x, y, dx, modifiers != 0),
            LoomWebkitInputKind::Hide => return self.hide(id),
            _ => {}
        }
        let modifiers = modifiers & 15;
        let [x, y, dx, dy] = [x, y, dx, dy].map(|part| part * self.scale);
        if kind == LoomWebkitInputKind::Wheel {
            if !self.scrolls && dx == 0. {
                return false;
            }
            let (dx, dy) = (-dx / STEP, -dy / STEP);
            return self.push(id, "wheel", &format!("\"x\":{x},\"y\":{y},\"dx\":{dx},\"dy\":{dy},\"modifiers\":{modifiers}"));
        }
        if kind == LoomWebkitInputKind::Press {
            self.held = Some(BUTTONS.get(button as usize).copied().unwrap_or(1));
        }
        let (button, held) = (self.held.unwrap_or(1), self.held.is_some());
        if kind == LoomWebkitInputKind::Release {
            self.held = None;
        }
        let kind = kind as u32;
        self.push(id, "pointer", &format!("\"kind\":{kind},\"x\":{x},\"y\":{y},\"clicks\":{clicks},\"modifiers\":{modifiers},\"button\":{button},\"held\":{held}"))
    }
}

pub fn with<T>(id: u32, change: impl FnOnce(&mut Page) -> T) -> Option<T> {
    PAGES.with_borrow_mut(|pages| pages.get_mut(&id).map(change))
}

pub fn focused() -> Option<u32> {
    FOCUS.get().filter(|(window, page)| *window == panes::current() && HELD.get() != Some(*page)).map(|(_, page)| page)
}

pub fn hears_keys(page: u32) -> bool {
    with(page, |page| !page.ended) == Some(true)
}

pub fn key(id: u32, name: &str, text: &str, flags: u32) -> bool {
    let is_down = flags & DOWN != 0;
    let modifiers = flags & !DOWN | if flags & 2 != 0 { COMMAND } else { 0 };
    let Some(asks) = with(id, |page| is_down && !page.fills_screen && page.composed.is_empty() && page.keys.asks_first(name, modifiers)) else { return false };
    if asks && offers(id, name.to_owned(), modifiers) {
        return true;
    }
    if is_down && text.is_empty() && name.chars().count() == 1 && flags & 14 == 0 {
        return false;
    }
    if is_down && !text.is_empty() {
        compose(id, String::new());
    }
    let (text, held) = (quoted(text), flags & 15);
    with(id, |page| match name {
        "c" | "v" | "x" if held == 2 => match (is_down, name) {
            (false, _) => false,
            (_, "v") => text != "\"\"" && page.push(id, "insert", &format!("\"text\":{text}")),
            _ => page.push(id, "copy", &format!("\"cuts\":{}", name == "x")),
        },
        _ => page.push(id, "key", &format!("\"key\":{},\"text\":{text},\"modifiers\":{held},\"down\":{is_down}", quoted(name))),
    })
    .unwrap_or(false)
}

fn offers(id: u32, name: String, modifiers: u32) -> bool {
    tell(Event { detail: Some(name), code: modifiers, ..Event::new(Kind::Key, id) })
}

fn show_typing(changed: Option<Event>) {
    if let Some(event) = changed {
        tell(event);
        window::redraw_from_host(31);
    }
}

fn compose(id: u32, text: String) {
    show_typing(with(id, |page| page.compose(id, text)).flatten());
}

pub fn draw() -> bool {
    let fresh: Vec<_> = lock(&RUN).as_mut().map_or_else(Vec::new, |run| {
        let sheets = run.sheets.iter_mut();
        sheets.filter_map(|(id, sheet)| std::mem::take(&mut sheet.fresh).then(|| (*id, sheet.size, sheet.bgra.clone()))).collect()
    });
    let mut changed = false;
    for (id, size, bgra) in fresh {
        let Some((picture, is_new)) = with(id, |page| {
            let is_new = page.picture == 0;
            if is_new {
                page.picture = loom_image_create();
            }
            (page.picture, is_new)
        }) else {
            continue;
        };
        if is_new {
            tell(Event { code: picture, ..Event::new(Kind::Picture, id) });
        }
        if show_page(picture, size, bgra) {
            window::redraw_from_host(31);
            changed = true;
        }
        with(id, |page| page.push(id, "shown", ""));
    }
    changed
}

fn end_run(run: u64) {
    let ended: Vec<_> = PAGES.with_borrow_mut(|pages| {
        let open = pages.iter_mut().filter(|(_, page)| page.run == run && !page.ended);
        open.map(|(id, page)| {
            page.end(*id);
            *id
        })
        .collect()
    });
    for id in ended {
        crash(id);
    }
}

fn crash(id: u32) {
    if with(id, |_| ()).is_some() {
        tell(Event::new(Kind::Ended, id));
        visits::crash(id);
    }
}

fn abandon(id: u32, attempt: u64) {
    let Some(was_ended) = with(id, |page| {
        (page.attempt == attempt).then(|| {
            let was_ended = page.ended;
            if !was_ended {
                page.end(id);
            }
            was_ended
        })
    })
    .flatten() else {
        return;
    };
    if !was_ended {
        crash(id);
    }
    if with(id, |page| page.attempt == attempt) == Some(true) {
        tell(Event::new(Kind::Abandoned, id));
    }
}

fn hear(run: u64, text: &str) {
    let Some(values) = Parts::read(text) else { return };
    let Some(name) = values.text("event") else { return };
    let Some(id) = values.get("page").and_then(Json::whole).and_then(|page| page.try_into().ok()) else { return };
    let Some(event) = with(id, |page| if page.run == run { page.hear(id, &name, &values) } else { None }).flatten() else { return };
    if event.kind == Kind::Field {
        return show_typing(Some(event));
    }
    if event.kind == Kind::Ended {
        return crash(id);
    }
    let left = values.text("body").filter(|_| event.kind == Kind::Message).and_then(|body| with(id, |page| page.keys.left(&body))?);
    match left {
        Some(Some((name, modifiers))) => {
            offers(id, name, modifiers);
        }
        Some(None) => {}
        None => visits::receive(event),
    }
}

#[ffi_export]
pub fn loom_webkit_receive() {
    lock(&QUEUE).waiting = false;
    draw();
    loop {
        let item = lock(&QUEUE).items.pop_front();
        match item {
            Some(Arrived::Text(run, text)) => hear(run, &text),
            Some(Arrived::Failed(page, attempt)) => abandon(page, attempt),
            Some(Arrived::Refused(page)) => visits::refused(page),
            Some(Arrived::Ended(run)) => end_run(run),
            None => return,
        }
    }
}

fn with_keys(options: &Parts) -> String {
    let Some(message) = options.get("message") else { return options.without(&["scrolls"]) };
    let script = quoted(&page_keys::script(&format!("window.webkit.messageHandlers[{}]", message.source())));
    let first = format!("{{\"source\":{script},\"end\":false,\"main\":false}}");
    let scripts = [vec![first], options.list("scripts").iter().map(Json::source).collect()].concat().join(",");
    format!("{},\"scripts\":[{scripts}]", options.without(&["scrolls", "scripts"]))
}

#[ffi_export]
pub fn loom_webkit_open(options: char_p::Ref<'_>) -> u32 {
    let Some(options) = Parts::read(options.to_str()) else { return 0 };
    let rest = with_keys(&options);
    let (last, ticket) = LAST.get();
    let id = last + 1;
    LAST.set((id, ticket));
    let run = lock(&RUN).as_mut().map(|run| {
        run.sheets.insert(id, Sheet::default());
        run.number
    });
    let Some(run) = run else { return 0 };
    let page = Page {
        run,
        ended: false,
        awaiting: false,
        attempt: 0,
        menu: None,
        questions: HashMap::new(),
        held: None,
        picture: 0,
        scrolls: options.flag("scrolls").unwrap_or(true),
        place: None,
        scale: 1.,
        fills_screen: false,
        field: None,
        composed: String::new(),
        keys: PageKeys::default(),
        visits: Visits::default(),
    };
    if !page.push(id, "open", &rest) {
        if let Some(run) = lock(&RUN).as_mut() {
            run.sheets.remove(&id);
        }
        return 0;
    }
    PAGES.with_borrow_mut(|pages| pages.insert(id, page));
    id
}

#[ffi_export]
pub fn loom_webkit_send(page: u32, action: char_p::Ref<'_>, ticket: u32, values: char_p::Ref<'_>) -> bool {
    let (action, values) = (action.to_str(), values.to_str());
    if page == 0 {
        return match action {
            "loads" => Parts::read(values).and_then(|values| values.text("scheme")).is_some_and(|scheme| loads(&scheme)),
            _ => members(values).is_some_and(|rest| push(None, action, rest)),
        };
    }
    if let ("key" | "compose", Some(values)) = (action, Parts::read(values)) {
        let text = values.text("text").unwrap_or_default();
        if action == "key" {
            return key(page, &values.text("key").unwrap_or_default(), &text, values.number("flags") as u32);
        }
        compose(page, text);
        return true;
    }
    match action {
        "load" => visits::load(page, ticket, values),
        "stop" => visits::stop(page),
        "answer" => visits::answer(page, ticket, values).unwrap_or_else(|| pass(page, action, ticket, values)),
        "reload" | "go" => {
            visits::leave(page);
            pass(page, action, ticket, values)
        }
        _ => pass(page, action, ticket, values),
    }
}

pub fn pass(page: u32, action: &str, ticket: u32, values: &str) -> bool {
    match action {
        "load" | "reload" | "go" => {
            show_typing(with(page, |state| state.leave_field(page)).flatten());
            if with(page, |state| state.menu.is_some()) == Some(true) {
                tell(Event::new(Kind::Options, page));
            }
        }
        "commit" | "insert" => compose(page, String::new()),
        _ => {}
    }
    let failed = with(page, |state| {
        let sent = state.send(page, action, ticket, values);
        (sent, (!sent && action == "load").then_some(state.attempt))
    });
    let Some((sent, failed)) = failed else { return false };
    if let Some(attempt) = failed {
        arrive(Arrived::Failed(page, attempt));
    }
    sent
}

#[ffi_export]
pub fn loom_webkit_input(page: u32, input: LoomWebkitInput) -> bool {
    with(page, |state| state.input(page, input)).unwrap_or(false)
}

#[ffi_export]
pub fn loom_webkit_focus(page: u32, focused: bool, step: i32) {
    if focused {
        FOCUS.set(Some((panes::current(), page)));
    } else {
        unfocus(page);
        compose(page, String::new());
    }
    with(page, |state| {
        if !focused {
            state.held = None;
        }
        state.push(page, "focus", &format!("\"value\":{focused}"));
        if step != 0 {
            let modifiers = u32::from(step < 0);
            for down in [true, false] {
                state.push(page, "key", &format!("\"key\":\"tab\",\"text\":\"\",\"modifiers\":{modifiers},\"down\":{down}"));
            }
        }
    });
}

#[ffi_export]
pub fn loom_webkit_close(page: u32) {
    visits::refuse(page);
    let Some(mut closed) = PAGES.with_borrow_mut(|pages| pages.remove(&page)) else { return };
    closed.dismiss(page);
    closed.push(page, "close", "");
    unfocus(page);
    if let Some(run) = lock(&RUN).as_mut() {
        run.sheets.remove(&page);
    }
    if closed.picture != 0 {
        loom_image_close(closed.picture);
    }
}

#[cfg(test)]
pub mod tests {
    use super::{super::*, *};
    use crate::desktop::media::{loom_image_height, loom_image_width};
    use std::{
        io::Write as _,
        sync::{atomic::AtomicBool, mpsc::Receiver},
    };

    pub static ALONE: Mutex<()> = Mutex::new(());
    static TAKES: AtomicBool = AtomicBool::new(false);
    const SOON: Duration = Duration::from_secs(5);

    pub struct Helper {
        stream: UnixStream,
        events: Receiver<Event>,
        _alone: Option<MutexGuard<'static, ()>>,
    }

    impl Drop for Helper {
        fn drop(&mut self) {
            self.quit();
        }
    }

    fn connect() -> (UnixStream, Receiver<Event>) {
        let (send, events) = channel();
        listen(Arc::new(move |event| send.send(event).is_ok() && TAKES.load(Ordering::Relaxed)));
        let (stream, ours) = UnixStream::pair().unwrap();
        ours.set_read_timeout(Some(SOON)).unwrap();
        begin(stream, (), |_| {}).unwrap();
        (ours, events)
    }

    fn until(mut holds: impl FnMut() -> bool) {
        let end = std::time::Instant::now() + SOON;
        while !holds() {
            assert!(std::time::Instant::now() < end);
            thread::yield_now();
        }
    }

    fn has_arrived() -> bool {
        lock(&QUEUE).items.iter().any(|item| matches!(item, Arrived::Text(..))) || lock(&RUN).as_ref().is_some_and(|run| run.sheets.values().any(|sheet| sheet.fresh))
    }

    impl Helper {
        pub fn new() -> Self {
            let alone = lock(&ALONE);
            *lock(&QUEUE) = Queue::default();
            TAKES.store(false, Ordering::Relaxed);
            let (stream, events) = connect();
            Self { stream, events, _alone: Some(alone) }
        }

        pub fn quit(&mut self) {
            let Some(run) = lock(&RUN).as_ref().map(|run| run.number) else { return };
            let _ = self.stream.shutdown(std::net::Shutdown::Both);
            until(|| lock(&QUEUE).items.iter().any(|item| matches!(item, Arrived::Ended(ended) if *ended == run)));
        }

        fn restart(&mut self) {
            self.quit();
            (self.stream, self.events) = connect();
        }

        pub fn command(&mut self) -> String {
            let mut length = [0; 4];
            self.stream.read_exact(&mut length).unwrap();
            let mut text = vec![0; u32::from_le_bytes(length) as usize];
            self.stream.read_exact(&mut text).unwrap();
            String::from_utf8(text).unwrap()
        }

        fn commands<const N: usize>(&mut self) -> [String; N] {
            std::array::from_fn(|_| self.command())
        }

        fn write(&mut self, kind: u8, body: &[u8]) {
            let head = (body.len() as u32).to_le_bytes();
            self.stream.write_all(&[&head, [kind].as_slice(), body].concat()).unwrap();
        }

        pub fn take(&self) -> Vec<Event> {
            loom_webkit_receive();
            self.events.try_iter().filter(|event| event.kind != Kind::Waiting).collect()
        }

        pub fn hear(&mut self, page: u32, name: &str, rest: &str) -> Vec<Event> {
            self.write(TEXT, format!("{{\"event\":\"{name}\",\"page\":{page}{rest}}}").as_bytes());
            until(has_arrived);
            self.take()
        }

        fn paint(&mut self, page: u32, shade: u8) {
            let head: Vec<u8> = [page, 2, 1, 0, 0, 2, 1].iter().flat_map(|part: &u32| part.to_le_bytes()).collect();
            self.write(PIXELS, &[head.as_slice(), &[shade; 8]].concat());
        }

        fn open_after(&mut self, command: String) -> u32 {
            assert_eq!(self.command(), command);
            self.open()
        }

        pub fn open(&mut self) -> u32 {
            let page = loom_webkit_open(c"{\"store\":\"private\"}".into());
            assert_eq!(self.command(), format!("{{\"do\":\"open\",\"page\":{page},\"store\":\"private\"}}"));
            page
        }
    }

    pub fn send(page: u32, action: &str, ticket: u32, values: &str) -> bool {
        let [action, values] = [action, values].map(|text| char_p::Box::try_from(text.to_owned()).unwrap());
        loom_webkit_send(page, action.as_ref(), ticket, values.as_ref())
    }

    pub fn asks(page: u32, action: &str, rest: &str) -> String {
        format!("{{\"do\":\"{action}\",\"page\":{page}{rest}}}")
    }

    fn kinds(events: &[Event]) -> Vec<Kind> {
        events.iter().map(|event| event.kind).collect()
    }

    fn show(page: u32, width: f64, height: f64, across: f64, dark: bool) -> bool {
        loom_webkit_input(page, LoomWebkitInput { kind: LoomWebkitInputKind::Show, x: width, y: height, dx: across, dy: 0., button: 0, clicks: 0, modifiers: dark.into() })
    }

    fn hide(page: u32) -> bool {
        loom_webkit_input(page, LoomWebkitInput { kind: LoomWebkitInputKind::Hide, x: 0., y: 0., dx: 0., dy: 0., button: 0, clicks: 0, modifiers: 0 })
    }

    fn place(helper: &mut Helper, page: u32) {
        assert!(show(page, 1., 1., 1., false));
        helper.command();
    }

    fn mouse(page: u32, kind: LoomWebkitInputKind, button: u32) {
        assert!(loom_webkit_input(page, LoomWebkitInput { kind, x: 1.5, y: 2., dx: 0., dy: 0., button, clicks: 1, modifiers: 17 }));
    }

    fn pointer(page: u32, kind: u32, button: u32, held: bool) -> String {
        asks(page, "pointer", &format!(",\"kind\":{kind},\"x\":1.5,\"y\":2,\"clicks\":1,\"modifiers\":1,\"button\":{button},\"held\":{held}"))
    }

    #[test]
    fn a_run_that_ends_takes_only_its_own_pages() {
        let mut helper = Helper::new();
        let old = helper.open();
        loom_webkit_focus(old, true, 0);
        helper.restart();
        let new = helper.open();
        let events = helper.hear(new, "paste", ",\"question\":12");
        assert_eq!(events.iter().map(|event| (event.kind, event.page)).collect::<Vec<_>>(), [(Kind::Ended, old), (Kind::Failed, old), (Kind::Paste, new)]);
        assert_eq!((FOCUS.get(), HELD.get()), (None, Some(new)));
        assert!(!send(old, "reload", 0, "{}"));
        arrive(Arrived::Ended(LAST_RUN.load(Ordering::Relaxed) - 1));
        assert_eq!(kinds(&helper.take()), []);
        assert!(send(new, "stop", 0, "{}"));
        assert_eq!(helper.command(), asks(new, "stop", ""));
    }

    #[test]
    fn a_size_is_refused_only_by_a_page_that_ended_and_the_next_page_takes_it() {
        let mut helper = Helper::new();
        let size = |page| show(page, 100., 80., 100., false);
        let taken = |page| asks(page, "size", ",\"width\":100,\"height\":80,\"scale\":1,\"dark\":false");
        let old = helper.open();
        assert!(size(old));
        assert_eq!(helper.command(), taken(old));
        helper.quit();
        assert!(!size(old));
        assert_eq!(kinds(&helper.take()), [Kind::Ended, Kind::Failed]);
        helper.restart();
        assert!(!size(old));
        let new = helper.open();
        assert!(size(new));
        assert_eq!(helper.command(), taken(new));
    }

    #[test]
    fn what_an_earlier_run_sent_is_dropped() {
        let mut helper = Helper::new();
        let page = helper.open();
        helper.write(TEXT, asks(page, "", "").replace("\"do\":\"\"", "\"event\":\"started\"").as_bytes());
        until(has_arrived);
        let run = LAST_RUN.load(Ordering::Relaxed);
        helper.quit();
        assert_eq!(kinds(&helper.take()), [Kind::Ended, Kind::Failed]);
        arrive(Arrived::Text(run - 1, format!("{{\"event\":\"started\",\"page\":{page}}}")));
        assert_eq!(kinds(&helper.take()), []);
    }

    #[test]
    fn overlapping_starts_launch_one_helper_at_a_time() {
        for (first, launches) in [(Some(true), 1), (Some(false), 2), (None, 2)] {
            let alone = lock(&ALONE);
            let (entered, is_entered) = channel();
            let (release, is_released) = channel::<()>();
            let install = || *lock(&RUN) = Some(Run { number: 0, commands: channel().0, sheets: HashMap::new() });
            let one = thread::spawn(move || {
                start(|| {
                    entered.send(()).unwrap();
                    is_released.recv().unwrap();
                    if first == Some(true) {
                        install();
                    }
                    if first == Some(false) { Err(io::ErrorKind::NotFound.into()) } else { Ok(()) }
                })
            });
            is_entered.recv_timeout(SOON).unwrap();
            let (launched, count) = channel();
            let two = thread::spawn(move || {
                start(|| {
                    launched.send(()).unwrap();
                    install();
                    Ok(())
                })
            });
            assert!(count.recv_timeout(Duration::from_millis(50)).is_err());
            release.send(()).unwrap();
            assert_eq!((one.join().unwrap(), two.join().unwrap()), (first == Some(true), true));
            assert_eq!(1 + count.try_iter().count(), launches);
            lock(&RUN).take();
            drop(alone);
        }
    }

    #[test]
    fn a_page_opens_only_with_a_helper_and_whole_options() {
        let mut helper = Helper::new();
        assert_eq!(loom_webkit_open(c"[]".into()), 0);
        let page = helper.open();
        assert_ne!(page, 0);
        helper.quit();
        assert_eq!(loom_webkit_open(c"{}".into()), 0);
        assert_eq!(PAGES.with_borrow(BTreeMap::len), 1);
    }

    #[test]
    fn a_load_that_fails_ends_the_page_unless_it_loads_again() {
        let mut helper = Helper::new();
        let page = helper.open();
        assert!(!send(page, "load", 0, "[]"));
        helper.quit();
        helper.take();
        assert!(!send(page, "load", 0, "{\"url\":\"a\"}"));
        assert_eq!(kinds(&helper.take()), [Kind::Address, Kind::Abandoned]);

        helper.restart();
        let page = helper.open();
        with(page, |page| page.run = 0);
        assert!(!send(page, "load", 0, "{\"url\":\"a\"}"));
        with(page, |page| page.run = LAST_RUN.load(Ordering::Relaxed));
        assert!(send(page, "load", 0, "{\"url\":\"b\"}"));
        assert_eq!(helper.command(), asks(page, "load", ",\"url\":\"b\""));
        assert_eq!(kinds(&helper.take()), [Kind::Address, Kind::Address]);
        with(page, |page| page.run = 0);
        assert!(!send(page, "load", 0, "{\"url\":\"c\"}"));
        assert_eq!(kinds(&helper.take()), [Kind::Address, Kind::Ended, Kind::Address, Kind::Failed, Kind::Abandoned]);
    }

    #[test]
    fn only_the_open_menu_chooses_and_only_once() {
        let mut helper = Helper::new();
        let page = helper.open();
        let mut offer = |helper: &mut Helper, count: usize| {
            let entries = vec!["{\"title\":\"One\"}"; count].join(",");
            helper.hear(page, "options", &format!(",\"entries\":[{entries}]")).remove(0).ticket
        };
        let first = offer(&mut helper, 2);
        let second = offer(&mut helper, 1);
        assert!(!send(page, "answer", first, "{\"index\":0,\"text\":\"\"}"));
        assert_eq!(HELD.get(), Some(page));
        assert!(send(page, "answer", second, "{\"index\":0,\"text\":\"a\\\"b\"}"));
        assert!(!send(page, "answer", second, "{}"));
        assert_eq!((helper.command(), HELD.get()), (asks(page, "choose", ",\"index\":0,\"text\":\"a\\\"b\""), None));
        for values in ["{\"index\":5,\"text\":\"\"}", "{\"index\":-1}", "{}"] {
            let menu = offer(&mut helper, 2);
            assert!(send(page, "answer", menu, values));
            assert_eq!(helper.command(), asks(page, "choose", ""));
        }
        offer(&mut helper, 1);
        assert_eq!(helper.hear(page, "options", ",\"entries\":[]")[0].options, []);
        assert_eq!(HELD.get(), None);
        let menu = offer(&mut helper, 1);
        assert_eq!(kinds(&helper.hear(page, "crashed", "")), [Kind::Ended, Kind::Failed]);
        assert!(!send(page, "answer", menu, "{\"index\":0}"));
        assert_eq!(HELD.get(), None);
    }

    #[test]
    fn a_page_reads_the_clipboard_once_and_only_after_a_yes() {
        let mut helper = Helper::new();
        let page = helper.open();
        let mut paste = |helper: &mut Helper, question: u32| helper.hear(page, "paste", &format!(",\"question\":{question}")).remove(0).ticket;
        let denied = |question: u32| asks(page, "answer", &format!(",\"question\":{question},\"value\":false"));
        for (question, values) in [(1, "{\"index\":1,\"text\":\"\"}"), (2, "{\"index\":-1,\"text\":\"\"}"), (3, "{}")] {
            let menu = paste(&mut helper, question);
            assert!(send(page, "answer", menu, values));
            assert!(!send(page, "answer", menu, "{\"index\":0,\"text\":\"example\"}"));
            assert_eq!(helper.command(), denied(question));
        }
        let menu = paste(&mut helper, 4);
        assert!(send(page, "answer", menu, "{\"index\":0,\"text\":\"example\"}"));
        assert_eq!(helper.command(), asks(page, "answer", ",\"question\":4,\"value\":\"example\""));

        let old = paste(&mut helper, 11);
        paste(&mut helper, 12);
        assert_eq!((helper.command(), HELD.get()), (denied(11), Some(page)));
        assert!(!send(page, "answer", old, "{\"index\":0,\"text\":\"\"}"));
        helper.hear(page, "options", ",\"entries\":[]");
        assert_eq!(helper.command(), denied(12));
        paste(&mut helper, 13);
        assert!(send(page, "reload", 0, "{}"));
        assert_eq!(helper.commands(), [denied(13), asks(page, "reload", "")]);
        helper.hear(page, "started", "");
        paste(&mut helper, 14);
        helper.hear(page, "crashed", "");
        assert_eq!((helper.command(), HELD.get()), (denied(14), None));
        helper.hear(page, "started", "");
        paste(&mut helper, 15);
        loom_webkit_close(page);
        assert_eq!((helper.commands(), HELD.get()), ([denied(15), asks(page, "close", "")], None));
        loom_webkit_close(page);
        assert!(!send(page, "stop", 0, "{}"));
    }

    #[test]
    fn a_question_is_answered_once_and_not_after_a_restart() {
        let mut helper = Helper::new();
        let page = helper.open();
        let first = helper.hear(page, "decide", ",\"question\":0,\"url\":\"a\"").remove(0);
        assert_eq!((first.kind, first.text.as_deref()), (Kind::Decide, Some("a")));
        assert!(send(page, "answer", first.ticket, "{\"value\":true}"));
        assert!(!send(page, "answer", first.ticket, "{\"value\":true}"));
        assert_eq!(helper.command(), asks(page, "answer", ",\"question\":0,\"value\":true"));
        let old = helper.hear(page, "confirm", ",\"question\":1,\"text\":\"Sure?\"").remove(0);
        helper.restart();
        let next = helper.open();
        assert!(!send(page, "answer", old.ticket, "{\"value\":true}"));
        assert!(!send(next, "answer", old.ticket, "{\"value\":true}"));
    }

    #[test]
    fn dialogs_files_and_captures_are_asked_about_and_refused_when_the_page_closes() {
        let mut helper = Helper::new();
        let page = helper.open();
        let ask = |helper: &mut Helper, name: &str, rest: &str| helper.hear(page, name, rest).remove(0);
        let alert = ask(&mut helper, "alert", ",\"question\":0,\"text\":\"Hi\"");
        let confirm = ask(&mut helper, "confirm", ",\"question\":1,\"text\":\"Hi\"");
        let files = ask(&mut helper, "files", ",\"question\":2,\"multiple\":true");
        let captures = [0, 1, 2].map(|kind| ask(&mut helper, "capture", &format!(",\"question\":{},\"kind\":{kind}", kind + 3)));
        assert_eq!([&alert, &confirm].map(|event| (event.kind, event.text.as_deref())), [(Kind::Alert, Some("Hi")), (Kind::Confirm, Some("Hi"))]);
        assert_eq!((files.kind, files.flag), (Kind::Files, true));
        assert_eq!(captures.each_ref().map(|event| (event.kind, event.code)), [0, 1, 2].map(|kind| (Kind::Capture, kind)));
        for (event, value) in [(&alert, "true"), (&confirm, "false"), (&files, "[]"), (&captures[0], "true"), (&captures[1], "false")] {
            assert!(send(page, "answer", event.ticket, &format!("{{\"value\":{value}}}")));
        }
        let answers = ["true", "false", "[]", "true", "false"].iter().enumerate().map(|(question, value)| asks(page, "answer", &format!(",\"question\":{question},\"value\":{value}")));
        assert_eq!(helper.commands::<5>().to_vec(), answers.collect::<Vec<_>>());
        loom_webkit_close(page);
        assert!(!send(page, "answer", captures[2].ticket, "{\"value\":true}"));
        assert_eq!(helper.command(), asks(page, "close", ""));
    }

    #[test]
    fn scripts_reach_the_page_and_bring_values_and_errors_back() {
        let mut helper = Helper::new();
        let page = helper.open();
        assert!(send(page, "call", 1, "{\"arguments\":{\"a\":\"x\"},\"function\":\"return a\",\"isolated\":false}"));
        assert!(send(page, "run", 2, "{\"script\":\"1\"}"));
        assert!(send(page, "find", 3, "{\"backwards\":true,\"text\":\"text\"}"));
        let sent = [
            asks(page, "call", ",\"call\":1,\"arguments\":{\"a\":\"x\"},\"function\":\"return a\",\"isolated\":false"),
            asks(page, "run", ",\"call\":2,\"script\":\"1\""),
            asks(page, "find", ",\"call\":3,\"backwards\":true,\"text\":\"text\""),
        ];
        assert_eq!(helper.commands(), sent);
        let mut answer = |rest: &str| {
            let event = helper.hear(page, "answer", rest).remove(0);
            (event.kind, event.ticket, event.text, event.detail)
        };
        assert_eq!(answer(",\"call\":1,\"value\":5"), (Kind::Answer, 1, Some("5".into()), None));
        assert_eq!(answer(",\"call\":2,\"error\":\"Error: no\""), (Kind::Answer, 2, None, Some("Error: no".into())));
        loom_webkit_close(page);
        assert!(["call", "run", "find"].iter().all(|action| !send(page, action, 4, "{}")));
    }

    #[test]
    fn an_own_scheme_is_asked_about_and_answered_by_its_ticket() {
        let mut helper = Helper::new();
        let page = helper.open();
        let ask = |helper: &mut Helper, question: u32, url: &str| helper.hear(page, "resource", &format!(",\"question\":{question},\"url\":\"{url}\"")).remove(0);
        let [first, second] = [(0, "site://a/b"), (1, "site://a/c")].map(|(question, url)| ask(&mut helper, question, url));
        assert_eq!([&first, &second].map(|event| (event.kind, event.text.as_deref())), [(Kind::Resource, Some("site://a/b")), (Kind::Resource, Some("site://a/c"))]);
        assert!(send(page, "answer", second.ticket, "{\"value\":{}}"));
        assert!(send(page, "answer", first.ticket, "{\"value\":{\"status\":201}}"));
        assert_eq!(helper.commands(), [asks(page, "answer", ",\"question\":1,\"value\":{}"), asks(page, "answer", ",\"question\":0,\"value\":{\"status\":201}")]);
    }

    #[test]
    fn a_load_names_its_cache_and_referrer() {
        let mut helper = Helper::new();
        let page = helper.open();
        let values = "{\"cached\":true,\"referrer\":\"https://a.test/two\",\"url\":\"https://a.test/one\"}";
        assert!(send(page, "load", 1, values));
        assert_eq!(helper.command(), asks(page, "load", &format!(",{}", &values[1..values.len() - 1])));
    }

    #[test]
    fn a_held_button_ends_with_its_release_focus_picture_or_page() {
        use LoomWebkitInputKind::*;
        let mut helper = Helper::new();
        let page = helper.open();
        mouse(page, Press, 0);
        mouse(page, Move, 0);
        mouse(page, Release, 0);
        mouse(page, Move, 0);
        assert_eq!(helper.commands(), [pointer(page, 1, 1, true), pointer(page, 0, 1, true), pointer(page, 2, 1, true), pointer(page, 0, 1, false)]);
        mouse(page, Press, 1);
        loom_webkit_focus(page, false, 0);
        mouse(page, Move, 0);
        assert_eq!(helper.commands(), [pointer(page, 1, 3, true), asks(page, "focus", ",\"value\":false"), pointer(page, 0, 1, false)]);
        place(&mut helper, page);
        mouse(page, Press, 2);
        assert!(hide(page));
        mouse(page, Move, 0);
        assert_eq!(helper.commands(), [pointer(page, 1, 2, true), asks(page, "hide", ""), pointer(page, 0, 1, false)]);
        mouse(page, Press, 9);
        helper.hear(page, "crashed", "");
        mouse(page, Move, 0);
        assert_eq!(helper.commands(), [pointer(page, 1, 1, true), pointer(page, 0, 1, false)]);
        let wheel = LoomWebkitInput { kind: Wheel, x: 3., y: 4., dx: 40., dy: -20., button: 0, clicks: 0, modifiers: 18 };
        assert!(loom_webkit_input(page, wheel));
        assert_eq!(helper.command(), asks(page, "wheel", ",\"x\":3,\"y\":4,\"dx\":-1,\"dy\":0.5,\"modifiers\":2"));
        assert!(!loom_webkit_input(page, LoomWebkitInput { x: f64::NAN, ..wheel }));
    }

    #[test]
    fn a_crashed_page_is_silent_until_it_loads_again() {
        let mut helper = Helper::new();
        let page = helper.open();
        assert_eq!(kinds(&helper.hear(page, "crashed", "")), [Kind::Ended, Kind::Failed]);
        assert_eq!(kinds(&helper.hear(page, "finished", "")), []);
        assert_eq!(kinds(&helper.hear(page, "crashed", "")), []);
        for action in ["run", "call", "find"] {
            assert!(!send(page, action, 1, "{}"));
        }
        assert!(send(page, "reload", 0, "{}"));
        assert!(send(page, "find", 7, "{\"text\":\"a\"}"));
        assert_eq!(helper.commands(), [asks(page, "reload", ""), asks(page, "find", ",\"call\":7,\"text\":\"a\"")]);
        assert_eq!(kinds(&helper.hear(page, "started", "")), [Kind::Started]);
        assert_eq!(kinds(&helper.hear(page, "finished", "")), [Kind::Finished]);
        assert_eq!(kinds(&helper.hear(page, "crashed", "")), [Kind::Ended, Kind::Failed]);
        assert_eq!(kinds(&helper.hear(page, "started", "")), [Kind::Started]);
        assert_eq!(kinds(&helper.hear(page, "crashed", "")), [Kind::Ended, Kind::Failed]);
        helper.hear(page, "started", "");
        loom_webkit_close(page);
        assert_eq!(kinds(&helper.hear(page, "crashed", "")), []);
    }

    #[test]
    fn progress_of_the_page_before_is_dropped() {
        let mut helper = Helper::new();
        let page = helper.open();
        helper.hear(page, "started", "");
        assert_eq!(helper.hear(page, "progress", ",\"value\":0.4")[0].value, 0.4);
        assert!(send(page, "reload", 0, "{}"));
        assert_eq!(kinds(&helper.hear(page, "progress", ",\"value\":0.9")), []);
        helper.hear(page, "started", "");
        assert_eq!(helper.hear(page, "progress", ",\"value\":0.2")[0].value, 0.2);
    }

    #[test]
    fn a_frame_is_shown_once_also_while_the_page_is_hidden_or_has_a_menu() {
        let mut helper = Helper::new();
        let page = helper.open();
        helper.paint(page, 7);
        until(has_arrived);
        assert_eq!(helper.events.recv_timeout(SOON), Ok(Event::default()));
        let picture = helper.take().remove(0);
        assert_eq!((picture.kind, picture.page), (Kind::Picture, page));
        assert_eq!((loom_image_width(picture.code), loom_image_height(picture.code)), (2, 1));
        loom_webkit_receive();
        assert_eq!(helper.command(), asks(page, "shown", ""));
        place(&mut helper, page);
        assert!(hide(page));
        helper.hear(page, "options", ",\"entries\":[{\"title\":\"One\"}]");
        assert_eq!(helper.commands(), [asks(page, "hide", "")]);
        helper.paint(page, 8);
        until(has_arrived);
        assert_eq!(kinds(&helper.take()), []);
        assert!(send(page, "stop", 0, "{}"));
        assert_eq!(helper.commands(), [asks(page, "shown", ""), asks(page, "stop", "")]);
        loom_webkit_close(page);
        assert_eq!(loom_image_width(picture.code), 0);
    }

    #[test]
    fn a_frame_on_its_way_ends_with_its_page_and_its_run() {
        let mut helper = Helper::new();
        let page = helper.open();
        helper.paint(page, 7);
        until(has_arrived);
        loom_webkit_close(page);
        assert_eq!(kinds(&helper.take()), []);
        let page = helper.open_after(asks(page, "close", ""));
        helper.paint(page, 7);
        until(has_arrived);
        let earlier = LAST_RUN.load(Ordering::Relaxed);
        helper.restart();
        let next = helper.open();
        let head: Vec<u8> = [next, 2, 1, 0, 0, 2, 1].iter().flat_map(|part: &u32| part.to_le_bytes()).collect();
        assert!(!paint(earlier, &[head.as_slice(), &[1; 8]].concat()));
        helper.paint(page, 9);
        helper.paint(next, 9);
        until(has_arrived);
        let events = helper.take();
        assert_eq!(events.iter().map(|event| (event.kind, event.page)).collect::<Vec<_>>(), [(Kind::Picture, next), (Kind::Ended, page), (Kind::Failed, page)]);
        assert_eq!(helper.command(), asks(next, "shown", ""));
    }

    #[test]
    fn a_frame_wakes_only_the_window_loop() {
        let mut helper = Helper::new();
        let page = helper.open();
        let (send, mut frames) = unbounded();
        *lock(&FRAMES) = Some(send);
        helper.paint(page, 7);
        until(|| frames.try_recv().is_ok());
        lock(&FRAMES).take();
        assert!(helper.events.try_recv().is_err());
        assert!(draw());
        assert!(!draw());
        assert_eq!(helper.command(), asks(page, "shown", ""));
    }

    fn strike(page: u32, name: &str, text: &str, flags: u32) -> bool {
        send(page, "key", 0, &format!("{{\"key\":{},\"text\":{},\"flags\":{flags}}}", quoted(name), quoted(text)))
    }

    fn typed_key(page: u32, name: &str, text: &str, modifiers: u32, down: bool) -> String {
        asks(page, "key", &format!(",\"key\":\"{name}\",\"text\":\"{text}\",\"modifiers\":{modifiers},\"down\":{down}"))
    }

    fn offered(helper: &Helper) -> Vec<(String, u32)> {
        helper.events.try_iter().filter(|event| event.kind == Kind::Key).map(|event| (event.detail.unwrap(), event.code)).collect()
    }

    #[test]
    fn a_focused_page_has_the_keys_and_the_app_only_escape() {
        let mut helper = Helper::new();
        let page = helper.open();
        let press = |text: &'static str, down| typed(&Keystroke::parse(text).unwrap(), down, false, |key: &str| key.to_owned(), || Some("pasted".into()));
        assert!(!press("escape", true));
        loom_webkit_focus(page, true, -1);
        assert_eq!(helper.commands(), [asks(page, "focus", ",\"value\":true"), typed_key(page, "tab", "", 1, true), typed_key(page, "tab", "", 1, false)]);
        assert!(press("escape", true) && press("ctrl-f", true) && press("ctrl-v", true) && press("ctrl-v", false));
        assert_eq!(offered(&helper), [("escape".to_owned(), 0)]);
        assert_eq!(helper.commands(), [typed_key(page, "escape", "", 0, true), typed_key(page, "f", "", 2, true), asks(page, "insert", ",\"text\":\"pasted\"")]);

        helper.hear(page, "options", ",\"entries\":[{\"title\":\"One\"}]");
        assert!(!press("escape", true));
        helper.hear(page, "options", ",\"entries\":[]");
        with(page, |page| page.ended = true);
        assert!(press("escape", true));
        with(page, |page| page.ended = false);
        assert_eq!(offered(&helper), []);
        loom_webkit_focus(page, false, 0);
        assert!(!press("a", true));
    }

    #[test]
    fn control_and_a_french_number_key_reach_the_page_and_the_app_as_the_digit() {
        let mut helper = Helper::new();
        let page = helper.open();
        loom_webkit_focus(page, true, -1);
        let _: [String; 3] = helper.commands();
        for (sign, digit, code) in [("&", "1", 49_u32), ("\"", "3", 51), ("'", "4", 52), ("(", "5", 53), ("_", "8", 56)] {
            let key = Keystroke { key: sign.into(), key_char: Some(sign.into()), modifiers: Modifiers::control() };
            let french = |base: &str| if base == sign { digit.to_owned() } else { base.to_owned() };
            assert!(typed(&key, true, false, french, || None), "{sign}");
            assert_eq!(helper.commands(), [typed_key(page, digit, "", 2, true)], "{sign}");
            let heard = helper.hear(page, "message", &format!(",\"body\":\"key left by the page {code}\""));
            assert_eq!(heard.iter().map(|event| (event.kind, event.detail.as_deref())).collect::<Vec<_>>(), [(Kind::Key, Some(digit))], "{sign}");
        }
        for (sign, modifiers) in [("-", Modifiers::control()), ("&", Modifiers::none()), ("&", Modifiers::control_shift())] {
            let key = Keystroke { key: sign.into(), key_char: None, modifiers };
            assert_eq!(number_row(&key, |_| String::from("1")).key, sign);
        }
    }

    #[test]
    fn escape_that_the_app_takes_never_reaches_the_page() {
        let mut helper = Helper::new();
        let page = helper.open();
        TAKES.store(true, Ordering::Relaxed);
        assert!(strike(page, "escape", "", 16) && strike(page, "escape", "", 48));
        assert_eq!(offered(&helper), [("escape".to_owned(), 0), ("escape".to_owned(), 32)]);
        assert!(strike(page, "escape", "", 0));
        assert!(send(page, "compose", 0, "{\"text\":\"x\"}"));
        assert!(strike(page, "escape", "", 16));
        assert!(send(page, "compose", 0, "{\"text\":\"\"}"));
        helper.take();
        assert_eq!(kinds(&helper.hear(page, "fullscreen", ",\"value\":true")), []);
        assert!(strike(page, "escape", "", 16));
        assert_eq!(helper.commands(), [false, true, true].map(|down| typed_key(page, "escape", "", 0, down)));
        assert_eq!(offered(&helper), []);
        helper.hear(page, "fullscreen", ",\"value\":false");
        assert!(strike(page, "escape", "", 16));
        assert_eq!(offered(&helper).len(), 1);
    }

    #[test]
    fn a_shortcut_that_the_page_leaves_goes_to_the_app_once_and_is_no_message() {
        let mut helper = Helper::new();
        let page = helper.open();
        assert!(strike(page, "g", "", 16 | 2 | 1 | 32));
        assert_eq!(helper.command(), typed_key(page, "g", "", 3, true));
        let left = ",\"body\":\"key left by the page 71\"";
        let heard = helper.hear(page, "message", left);
        assert_eq!(heard.iter().map(|event| (event.kind, event.detail.as_deref(), event.code)).collect::<Vec<_>>(), [(Kind::Key, Some("g"), 51)]);
        assert_eq!(kinds(&helper.hear(page, "message", left)), []);
        assert_eq!(kinds(&helper.hear(page, "message", ",\"body\":\"71\"")), [Kind::Message]);
        assert_eq!(kinds(&helper.hear(page, "message", ",\"body\":{\"a\":\"key left by the page 71\"}")), [Kind::Message]);
    }

    #[test]
    fn editing_keys_copy_cut_and_paste_only_when_pressed() {
        let mut helper = Helper::new();
        let page = helper.open();
        assert!(strike(page, "c", "", 18) && strike(page, "x", "", 18) && strike(page, "v", "a\"b", 18));
        assert!(!strike(page, "v", "", 18));
        for name in ["c", "x", "v"] {
            assert!(!strike(page, name, "", 2));
        }
        assert!(strike(page, "c", "", 19));
        let cuts = |cuts: bool| asks(page, "copy", &format!(",\"cuts\":{cuts}"));
        assert_eq!(helper.commands(), [cuts(false), cuts(true), asks(page, "insert", ",\"text\":\"a\\\"b\""), typed_key(page, "c", "", 3, true)]);
    }

    #[test]
    fn a_dead_key_waits_for_its_letter() {
        let mut helper = Helper::new();
        let page = helper.open();
        let composed = |helper: &Helper| helper.events.try_iter().map(|event| (event.kind, event.text.unwrap())).collect::<Vec<_>>();
        assert!(send(page, "compose", 0, "{\"text\":\"\u{b4}\"}"));
        assert!(!strike(page, "'", "", 16));
        assert_eq!(composed(&helper), [(Kind::Field, "\u{b4}".to_owned())]);
        assert!(strike(page, "'", "", 0) && strike(page, "enter", "", 16) && strike(page, "'", "", 18));
        assert_eq!(composed(&helper), []);
        assert!(strike(page, "e", "\u{e9}", 16));
        assert_eq!(composed(&helper), [(Kind::Field, String::new())]);
        let sent = [typed_key(page, "'", "", 0, false), typed_key(page, "enter", "", 0, true), typed_key(page, "'", "", 2, true), typed_key(page, "e", "\u{e9}", 0, true)];
        assert_eq!(helper.commands(), sent);
    }

    #[test]
    fn text_ends_what_was_composed_and_an_empty_one_is_not_sent() {
        let mut helper = Helper::new();
        let page = helper.open();
        for (action, text, sent) in [("commit", "a", true), ("insert", "b", true), ("commit", "", false)] {
            assert!(send(page, "compose", 0, "{\"text\":\"x\"}"));
            assert_eq!(send(page, action, 0, &format!("{{\"text\":\"{text}\"}}")), sent);
            assert_eq!(helper.events.try_iter().filter_map(|event| event.text).collect::<Vec<_>>(), ["x", ""]);
        }
        assert_eq!(helper.commands(), [asks(page, "commit", ",\"text\":\"a\""), asks(page, "insert", ",\"text\":\"b\"")]);
    }

    #[test]
    fn leaving_the_page_or_its_field_ends_the_field_and_what_was_composed() {
        let mut helper = Helper::new();
        let page = helper.open();
        let field = ",\"field\":{\"x\":1,\"y\":2,\"height\":16,\"size\":12}";
        let state = |helper: &Helper| helper.events.try_iter().filter(|event| event.kind == Kind::Field).map(|event| (event.kind, event.flag, event.text.unwrap_or_default())).collect::<Vec<_>>();
        for action in ["load", "reload", "go"] {
            assert!(helper.hear(page, "field", field)[0].flag);
            send(page, "compose", 0, "{\"text\":\"x\"}");
            assert!(send(page, action, 0, "{\"url\":\"https://a.test\"}"));
            assert_eq!(state(&helper), [(Kind::Field, true, "x".into()), (Kind::Field, false, String::new())]);
            assert!(send(page, action, 0, "{\"url\":\"https://a.test\"}"));
            assert_eq!(state(&helper), []);
        }
        helper.hear(page, "field", field);
        send(page, "compose", 0, "{\"text\":\"x\"}");
        loom_webkit_focus(page, false, 0);
        assert_eq!(state(&helper), [(Kind::Field, true, "x".into()), (Kind::Field, true, String::new())]);
        send(page, "compose", 0, "{\"text\":\"x\"}");
        assert_eq!(helper.hear(page, "field", ",\"field\":null").last().map(|event| (event.flag, event.text.clone())), Some((false, Some(String::new()))));
        helper.hear(page, "field", field);
        send(page, "compose", 0, "{\"text\":\"x\"}");
        helper.hear(page, "crashed", "");
        assert_eq!(with(page, |page| (page.field.is_none(), page.composed.is_empty())), Some((true, true)));
    }

    #[test]
    fn a_size_is_sent_once_and_only_when_it_can_be_drawn() {
        let mut helper = Helper::new();
        let page = helper.open();
        let size = |width, height, across, dark| show(page, width, height, across, dark);
        let sent = |width: u32, height: u32, scale: f64, dark: bool| asks(page, "size", &format!(",\"width\":{width},\"height\":{height},\"scale\":{scale},\"dark\":{dark}"));
        for (width, height, across) in [(10., 10., 0.), (10., 10., -1.), (0.4, 10., 10.), (10., 0.4, 10.), (-10., 10., 10.)] {
            assert!(!size(width, height, across, false), "{width} {height} {across}");
        }
        assert!(!hide(page));
        assert!(size(200.5, 99.4, 100.25, false));
        assert!(!size(200.5, 99.4, 100.25, false));
        assert!(size(200.5, 99.4, 100.25, true));
        assert!(hide(page) && !hide(page));
        assert!(size(200.5, 99.4, 100.25, true));
        assert_eq!(helper.commands(), [sent(201, 99, 2., false), sent(201, 99, 2., true), asks(page, "hide", ""), sent(201, 99, 2., true)]);
    }

    #[test]
    fn places_follow_the_scale_of_the_page() {
        let mut helper = Helper::new();
        let page = helper.open();
        assert!(show(page, 200., 100., 100., false));
        assert!(loom_webkit_input(page, LoomWebkitInput { kind: LoomWebkitInputKind::Wheel, x: 3., y: 4., dx: 40., dy: -20., button: 0, clicks: 0, modifiers: 0 }));
        mouse(page, LoomWebkitInputKind::Move, 0);
        helper.command();
        assert_eq!(helper.command(), asks(page, "wheel", ",\"x\":6,\"y\":8,\"dx\":-2,\"dy\":1,\"modifiers\":0"));
        assert_eq!(helper.command(), asks(page, "pointer", ",\"kind\":0,\"x\":3,\"y\":4,\"clicks\":1,\"modifiers\":1,\"button\":1,\"held\":false"));
        let menu = helper.hear(page, "options", ",\"entries\":[{\"title\":\"One\"}],\"x\":2,\"y\":4,\"width\":6,\"height\":8").remove(0);
        assert_eq!((menu.flag, menu.area), (true, LoomWebkitArea { x: 1., y: 2., width: 3., height: 4. }));
    }

    #[test]
    fn a_page_that_does_not_scroll_leaves_the_wheel_unless_it_goes_across() {
        let mut helper = Helper::new();
        let page = loom_webkit_open(c"{\"store\":\"private\",\"scrolls\":false}".into());
        assert_eq!(helper.command(), asks(page, "open", ",\"store\":\"private\""));
        let wheel = |dx, dy| loom_webkit_input(page, LoomWebkitInput { kind: LoomWebkitInputKind::Wheel, x: 0., y: 0., dx, dy, button: 0, clicks: 0, modifiers: 0 });
        assert_eq!([wheel(0., 40.), wheel(0., -4.), wheel(40., 40.)], [false, false, true]);
    }

    #[test]
    fn a_page_hears_its_keys_before_the_scripts_of_the_app() {
        for name in ["foo\"bar\\baz", "foo\nbar"] {
            let mut helper = Helper::new();
            let name = quoted(name);
            let options = format!("{{\"message\":{name},\"scripts\":[{{\"source\":\"own\",\"end\":true,\"main\":true}}],\"store\":\"private\"}}");
            let options = char_p::Box::try_from(options).unwrap();
            assert_ne!(loom_webkit_open(options.as_ref()), 0);
            let command = helper.command();
            let command = Parts::read(&command).unwrap();
            assert_eq!((command.get("message").unwrap().source(), command.text("store").as_deref()), (name.clone(), Some("private")));
            let scripts = command.list("scripts");
            assert_eq!(scripts.len(), 2);
            let first = scripts[0].source();
            let keys = Parts::read(&first).unwrap();
            assert!(keys.text("source").unwrap().contains(&format!("window.webkit.messageHandlers[{name}]")));
            assert_eq!((keys.flag("end"), keys.flag("main")), (Some(false), Some(false)));
            assert_eq!(scripts[1].source(), "{\"source\":\"own\",\"end\":true,\"main\":true}");
        }
    }

    #[test]
    fn a_question_for_the_clipboard_is_a_menu_with_paste_alone() {
        let mut helper = Helper::new();
        let page = helper.open();
        let menu = helper.hear(page, "paste", ",\"question\":1").remove(0);
        assert_eq!((menu.kind, menu.flag, menu.options), (Kind::Paste, false, vec![Choice { command: Some("paste".into()), enabled: true, ..Choice::default() }]));
    }

    #[test]
    fn leaving_the_page_closes_its_menu_but_a_script_address_does_not() {
        let mut helper = Helper::new();
        let page = helper.open();
        for (action, values, closes) in [("load", "javascript:1", false), ("load", "https://a.test", true), ("reload", "", true), ("go", "", true)] {
            helper.hear(page, "options", ",\"entries\":[{\"title\":\"One\"}]");
            assert!(send(page, action, 0, &format!("{{\"url\":\"{values}\"}}")));
            let menus: Vec<_> = helper.take().into_iter().filter(|event| event.kind == Kind::Options).map(|event| event.options).collect();
            assert_eq!(menus, if closes { vec![vec![]] } else { vec![] }, "{action} {values}");
        }
    }
}
