mod access;
mod drops;
mod input;
mod menu;
mod popup;
mod system;
#[cfg(feature = "capture")]
mod steps;
#[cfg(all(test, feature = "capture"))]
mod tests;

use super::{field, media::named_pictures::set_own, pinch, stage, window};
use loom_bridge::{CallKind, Opening, PageCall, View, commands::{self, typing}, Sign, Theme};
pub use super::place::LoomWindowPlace as Place;
pub use loom_bridge::{open_sounds, Environment, FunctionKind, Input, NamedBinding, Snapshot, Trust};
pub use loom_render::text::{NamedPicture, PictureSource, TextStyles};
pub use super::spelling::spell;
pub use system::{System, system};
pub use popup::{Anchor, MenuAnswer, MenuPage, MenuRows};
pub use loom_bridge::menu_levels::Row as MenuRow;
pub use stage::runtime_render::OwnModels;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

const ROUNDS: usize = 8;
const MOST_CALLS: usize = 4096;
const SHORTEST: f64 = 0.001;
const TOGGLED: u32 = 2;

pub struct Document<'a> {
    pub bytes: &'a [u8],
    pub trust: Trust,
    pub is_dark: bool,
    pub is_right_to_left: bool,
    pub background: Option<&'a str>,
    pub glass: Option<Glass>,
    pub state: &'a [(&'a str, Input<'a>)],
    pub functions: &'a [NamedBinding<'a, 'static>],
    pub environment: Environment<'static>,
    pub pictures: PictureSource,
    pub models: OwnModels,
    pub sounds: Option<u64>,
    pub fonts: Option<TextStyles>,
    pub menu: Option<MenuPage>,
    pub checks_words: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glass {
    Gpui,
    Flat,
}

#[derive(Clone, Copy)]
struct Panels {
    are_kept: bool,
    are_blurred: bool,
}

impl Panels {
    fn drawn(self, system_reduces: bool) -> [bool; 2] {
        let reduces = system_reduces || super::glass::loom_renderer_is_software() && !self.are_kept;
        [reduces, self.are_blurred && !reduces]
    }
}

fn panels(chosen: Option<Glass>) -> Panels {
    let named = std::env::var("LOOM_GLASS").ok().and_then(|name| match &*name {
        "gpui" => Some(Glass::Gpui),
        "flat" => Some(Glass::Flat),
        _ => None,
    });
    let wanted = chosen.or(named);
    let are_kept = wanted.map_or_else(|| std::env::var("GPUI_RENDERER").is_ok_and(|name| name == "wgpu"), |glass| glass == Glass::Gpui);
    Panels { are_kept, are_blurred: wanted != Some(Glass::Flat) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Call(CallKind);

impl Call {
    pub fn kind(&self) -> FunctionKind {
        match self.0 {
            CallKind::Source { .. } => FunctionKind::Source,
            CallKind::Async { .. } => FunctionKind::Async,
            _ => FunctionKind::Action,
        }
    }
}

pub enum Note<'a> {
    Copied(&'a str),
    Field { session: u32, text: Option<&'a str>, selection: [u32; 2], marked: Option<[u32; 2]>, undo: u32, caret: [f64; 4] },
}

pub trait Program {
    fn opened(&mut self, _page: &Page) {}
    fn moved(&mut self, _page: &Page, _place: Place) {}
    fn darkened(&mut self, _page: &Page, _is_dark: bool) {}
    fn note(&mut self, _note: Note<'_>) {}
    fn menu(&mut self, _page: &Page, _answer: MenuAnswer<'_>) {}
    fn drawn(&mut self, _page: &Page) {}
    fn event(&mut self, page: &Page, name: &str, args: &[Input<'_>]);
    fn call(&mut self, page: &Page, call: Call, name: &str, args: &[Input<'_>]);
}

type Work = Box<dyn FnOnce(&Page)>;

struct Timer {
    at: f64,
    order: u64,
    work: Work,
}

struct Running {
    id: u64,
    slots: Vec<String>,
    background: Option<String>,
    panels: Panels,
    view: Cell<View>,
    ahead: Cell<f64>,
    is_told: Cell<bool>,
    is_changed: Cell<bool>,
    is_secret: Cell<bool>,
    system: Cell<System>,
    orders: Cell<u64>,
    timers: RefCell<Vec<Timer>>,
    calls: RefCell<VecDeque<PageCall>>,
    answers: RefCell<VecDeque<MenuAnswer<'static>>>,
    program: RefCell<Box<dyn Program>>,
    hands: input::Hands,
    described: RefCell<access::Described>,
    menu: Option<MenuPage>,
    popup: RefCell<Option<popup::Popup>>,
}

struct Own {
    background: Option<String>,
    panels: Panels,
    menu: Option<MenuPage>,
    program: Box<dyn Program>,
}

impl Drop for Running {
    fn drop(&mut self) {
        loom_bridge::loom_bridge_free(self.id);
    }
}

thread_local! {
    static RUNNING: RefCell<Option<Page>> = const { RefCell::new(None) };
}

fn running() -> Option<Page> {
    RUNNING.with_borrow(Clone::clone)
}

struct Shown;

impl Drop for Shown {
    fn drop(&mut self) {
        RUNNING.take();
        system::forget();
        set_own(None);
        field::reset();
        drops::forget();
        window::forget_scrolls();
        pinch::forget();
    }
}

#[cfg(feature = "capture")]
pub use steps::Mouse;
pub use loom_strings::characters;

#[derive(Clone)]
pub struct Page(Rc<Running>);

impl Page {
    fn start(document: Document<'_>, size: [f32; 2], scale: f32, is_capturing: bool, program: Box<dyn Program>) -> Result<Self, String> {
        let Document { bytes, trust, is_dark, is_right_to_left, background, glass, state, functions, environment, pictures, models, sounds, fonts, menu, checks_words } = document;
        if checks_words {
            system::open_speller();
        }
        super::text::ensure_system();
        stage::runtime_render::answer_pages();
        set_own(Some(pictures));
        stage::runtime_render::set_own_models(models);
        let panels = panels(glass);
        let [reduces_transparency, blurs] = panels.drawn(false);
        let view = View {
            size: size.map(f64::from), scale: scale.into(), now: 0., is_dark, is_right_to_left, is_capturing,
            is_active: true, is_key: true, reduces_transparency, blurs, is_spoken: false, reduces_motion: false,
        };
        let fonts = fonts.map(|fonts| stage::runtime_render::page_styles(&fonts)).unwrap_or_default();
        let sounds = (!is_capturing).then_some(sounds);
        let own = Own { background: background.map(str::to_owned), panels, menu, program };
        Self::begin(Opening { bytes, trust, state, functions, environment, view, sounds, fonts: &fonts }, own)
    }

    fn begin(opening: Opening<'_>, Own { background, panels, menu, program }: Own) -> Result<Self, String> {
        let view = opening.view;
        let (id, slots) = loom_bridge::open_page(opening)?;
        let page = Self(Rc::new(Running {
            id,
            slots,
            background,
            panels,
            view: Cell::new(view),
            ahead: Cell::new(0.),
            is_told: Cell::new(false),
            is_changed: Cell::new(false),
            is_secret: Cell::new(false),
            system: Cell::new(System { is_dark: view.is_dark, ..System::default() }),
            orders: Cell::new(0),
            timers: RefCell::default(),
            calls: RefCell::default(),
            answers: RefCell::default(),
            program: RefCell::new(program),
            hands: input::Hands::default(),
            described: RefCell::default(),
            menu,
            popup: RefCell::default(),
        }));
        page.tick();
        page.command(&[Input::Text("projectChanges"), Input::List(&[])]);
        page.command(&[Input::Text("resume")]);
        Ok(page)
    }

    fn command(&self, command: &[Input<'_>]) -> bool {
        let is_done = loom_bridge::command_page(self.0.id, command).is_some();
        self.collect();
        is_done
    }

    fn ask(&self, question: &[Input<'_>]) -> Option<Vec<u8>> {
        loom_bridge::ask_page(self.0.id, question)
    }

    fn collect(&self) {
        self.0.calls.borrow_mut().extend(loom_bridge::page_calls(self.0.id));
    }

    fn send(&self, event: &[Input<'_>]) -> bool {
        self.command(&[Input::Text("send"), Input::Double(self.0.view.get().now), Input::List(event), Input::Bool(false)])
    }

    fn tick(&self) {
        self.send(&[Input::Int(commands::TICK), Input::Int(0)]);
    }

    fn change(&self, event: &[Input<'_>]) -> bool {
        let is_done = self.send(event);
        self.changed();
        is_done
    }

    fn changed(&self) {
        self.0.is_changed.set(true);
        window::loom_host_redraw();
        window::loom_host_signal();
        self.tell();
    }

    fn note(&self, note: Note<'_>) {
        if let Ok(mut program) = self.0.program.try_borrow_mut() {
            program.note(note);
        }
    }

    fn tell(&self) {
        if self.0.is_told.replace(true) {
            return;
        }
        for _ in 0..MOST_CALLS {
            let answer = self.0.answers.borrow_mut().pop_front();
            if let Some(answer) = answer {
                self.0.program.borrow_mut().menu(self, answer);
                continue;
            }
            let next = self.0.calls.borrow_mut().pop_front();
            let Some(call) = next else { break };
            let mut program = self.0.program.borrow_mut();
            call.with(|args| match call.kind {
                CallKind::Event if self.takes(&call.name, args) => (),
                CallKind::Event => program.event(self, &call.name, args),
                kind => program.call(self, Call(kind), &call.name, args),
            });
        }
        self.0.is_told.set(false);
    }

    fn takes(&self, event: &str, args: &[Input<'_>]) -> bool {
        if self.read(|page| page.session.trust()) != Some(Trust::App) {
            return false;
        }
        match (event, args) {
            ("fullScreen", [] | [Input::Bool(_), ..]) => {
                let wanted = if let [Input::Bool(wanted), ..] = args { u32::from(*wanted) } else { TOGGLED };
                if !self.0.view.get().is_capturing {
                    super::place::loom_host_full_screen(wanted);
                }
                true
            }
            ("dragFiles", args) => {
                let paths = args.iter().flat_map(|arg| if let Input::List(paths) = arg { paths } else { std::slice::from_ref(arg) });
                let paths = paths.filter_map(|path| if let Input::Text(path) = path { Some(*path) } else { None });
                let files = paths.filter(|path| std::path::Path::new(path).exists()).filter_map(field::sanitized_c_box);
                files.fold(false, |is_dragged, file| super::drag_out::loom_host_drag_file(file.as_ref()) || is_dragged)
            }
            _ => false,
        }
    }

    pub fn answer(&self, call: Call, value: Result<Input<'_>, Input<'_>>) -> bool {
        match (call.0, value) {
            (CallKind::Source { slot, generation }, Ok(value)) => {
                self.change(&[Input::Int(commands::SOURCE), Input::Int(slot.into()), Input::Int(generation as i64), value])
            }
            (CallKind::Async { request, branch }, value) => {
                let is_success = value.is_ok();
                let value = value.unwrap_or_else(|reason| reason);
                self.change(&[Input::Int(commands::ANSWER), Input::Int(request as i64), Input::Int(branch.into()), Input::Bool(is_success), value])
            }
            _ => false,
        }
    }

    pub fn set(&self, slot: &str, value: Input<'_>) -> bool {
        let Some(at) = self.0.slots.iter().position(|name| name == slot) else { return false };
        self.change(&[Input::Int(commands::SET), Input::Int(at as i64), value])
    }

    pub fn handle(&self, name: &str, args: &[Input<'_>]) -> bool {
        self.read(|page| page.session.has_handler(name)) == Some(true) && self.change(&[Input::Int(commands::HANDLE), Input::Text(name), Input::List(args)])
    }

    pub fn after(&self, seconds: f64, work: impl FnOnce(&Page) + 'static) {
        let order = self.0.orders.get();
        self.0.orders.set(order + 1);
        let at = self.0.view.get().now + if seconds > SHORTEST { seconds } else { SHORTEST };
        self.0.timers.borrow_mut().push(Timer { at, order, work: Box::new(work) });
        window::loom_host_wake(at - self.0.view.get().now);
        window::loom_host_signal();
    }

    #[cfg(feature = "capture")]
    pub fn input(&self, input: gpui::PlatformInput) {
        window::queue_input(input);
    }

    #[cfg(feature = "capture")]
    pub fn wait(&self, seconds: f64) {
        self.0.ahead.set(self.0.ahead.get() + seconds.max(0.));
        window::loom_host_redraw();
    }

    pub fn theme(&self) -> Option<Theme> {
        let is_dark = self.0.view.get().is_dark;
        self.read(|page| page.session.theme(is_dark))
    }

    pub fn read<T>(&self, work: impl FnOnce(Snapshot<'_, 'static>) -> T) -> Option<T> {
        loom_bridge::with_page_snapshot(self.0.id, work)
    }

    pub fn with<T>(&self, work: impl FnOnce(&mut loom_bridge::Page<'static>) -> T) -> Option<T> {
        loom_bridge::with_page(self.0.id, work)
    }

    pub fn focus_field(&self, id: &str, selects_all: bool) {
        self.type_row(&[Input::Int(typing::FOCUS), Input::Text(id), Input::Int(selects_all.into())]);
    }

    pub fn end_typing(&self) {
        self.type_row(&[Input::Int(typing::FOCUS), Input::Null]);
    }

    pub fn shake(&self, id: &str, is_whole: bool) {
        loom_bridge::with_page(self.0.id, |page| page.point_out(id, Sign::Shake { whole: is_whole, start: None }));
        self.changed();
    }

    fn move_clock(&self, now: f64) {
        let view = self.0.view.get();
        self.0.view.set(View { now: now.max(view.now), ..view });
    }

    fn catch_up(&self) {
        if !self.0.view.get().is_capturing {
            self.move_clock(window::now());
        }
    }

    fn run_timers(&self, now: f64) {
        loop {
            let work = {
                let mut timers = self.0.timers.borrow_mut();
                let soonest = (0..timers.len()).min_by(|&a, &b| {
                    let [a, b] = [a, b].map(|at| &timers[at]);
                    a.at.total_cmp(&b.at).then(a.order.cmp(&b.order))
                });
                let Some(at) = soonest.filter(|&at| timers[at].at <= now) else { break };
                timers.swap_remove(at)
            };
            self.move_clock(work.at);
            (work.work)(self);
        }
    }

    fn render(&self) {
        for _ in 0..ROUNDS {
            self.0.is_changed.set(false);
            let now = self.0.view.get().now;
            if self.deadline() <= now {
                self.tick();
            }
            self.0.view.get().with(|settings| self.command(&[Input::Text("render"), settings, Input::List(&[])]));
            self.tell();
            self.load_more();
            if !self.0.is_changed.get() {
                break;
            }
        }
    }

    fn deadline(&self) -> f64 {
        self.read(|page| page.session.next_deadline()).flatten().unwrap_or(f64::INFINITY)
    }

    fn load_more(&self) {
        let Some(wanted) = self.ask(&[Input::Text("loadMore")]) else { return };
        let mut wanted = input::Reader(&wanted);
        while let Some(id) = wanted.text() {
            self.change(&[Input::Int(commands::HANDLE), Input::Text("loadMore"), Input::List(&[Input::Text(&id)])]);
        }
    }

    fn background(&self) -> Option<[f64; 4]> {
        self.read(|page| {
            let theme = &page.layout.theme;
            let chosen = self.0.background.as_deref().or_else(|| page.session.meta_text("background"));
            let color = chosen.filter(|&name| name != "clear").and_then(|name| theme.resolve_color(name));
            let base = theme.token("background");
            let [red, green, blue, opacity] = color.unwrap_or(base);
            let opacity = (opacity * 255.).round() / 255.;
            let over = |part: f64, under: f64| under + (part - under) * opacity;
            [over(red, base[0]), over(green, base[1]), over(blue, base[2]), base[3]]
        })
    }

    fn frame(&self, size: [f32; 2], scale: f32, time: f64) {
        let view = self.0.view.get();
        let [is_active, is_key] = if view.is_capturing { [true; 2] } else { [window::loom_host_active(), window::is_key_window()] };
        let [reduces_transparency, blurs] = self.0.panels.drawn(self.0.system.get().reduces_transparency);
        let [width, height] = size.map(f64::from);
        self.0.view.set(View { size: [width, height], scale: scale.into(), is_active, is_key, reduces_transparency, blurs, is_spoken: view.is_spoken || super::access::loom_access_active(), ..view });
        self.resize_menu(size);
        if !is_key || view.size != [width, height] {
            self.close_menu();
        }
        let now = if view.is_capturing { 0. } else { time } + self.0.ahead.get();
        self.run_timers(now);
        self.move_clock(now);
        self.run_menu();
        self.render();
        self.follow();
        self.check_spelling();
        if let Ok(mut program) = self.0.program.try_borrow_mut() {
            program.drawn(self);
        }
        self.0.is_secret.set(loom_bridge::with_page(self.0.id, |page| page.holds_secret_input()).unwrap_or(true));
        window::loom_host_shield(self.0.is_secret.get());
        if view.is_capturing && self.0.is_secret.get() {
            return;
        }
        let Some(background) = self.background() else { return };
        let background = loom_render::runtime::packed(background, 1.);
        let now = self.0.view.get().now;
        window::loom_host_page_begin_at(now, false, false, 0, true, false);
        let menu = self.menu_under();
        let hands = &menu.as_ref().unwrap_or(self).0.hands;
        stage::loom_cursor(if self.has_popup() && menu.is_none() { 0 } else { hands.cursor() }, hands.is_pressed.get());
        window::loom_host_page_place(
            self.0.id, size[0], size[1], scale, 0., 0., 1., 1., false, background, c"".into(), 0., 0., 0, 0, 0, None,
        );
        let soonest = self.0.timers.borrow().iter().map(|timer| timer.at).fold(self.deadline().min(self.hold()).min(self.show_popup()).min(self.describe()), f64::min);
        if !view.is_capturing {
            window::loom_host_wake((soonest - now).max(0.));
        }
        if self.0.is_changed.get() {
            window::loom_host_redraw();
        }
    }
}

extern "C" fn frame(width: f32, height: f32, scale: f32, time: f64) {
    if let Some(page) = running() {
        page.frame([width, height], scale, time);
    }
}

extern "C" fn moved(place: Place) {
    if let Some(page) = running()
        && let Ok(mut program) = page.0.program.try_borrow_mut()
    {
        program.moved(&page, place);
    }
}

pub fn stand(place: Place) {
    super::place::loom_host_place_window(super::stay::MAIN, place);
}

pub fn keep_larger([least_width, least_height]: [f32; 2]) {
    super::wm::loom_host_limit_window(super::stay::MAIN, super::wm::LoomHostLimits { least_width, least_height, ..Default::default() });
}

fn show(page: &Page) {
    RUNNING.set(Some(page.clone()));
    page.tell();
    page.0.is_told.set(true);
    page.0.program.borrow_mut().opened(page);
    page.0.is_told.set(false);
    page.tell();
}

fn hooks() -> window::Hooks {
    window::Hooks { frame, input: Some(input::hooks()) }
}

pub fn open(document: Document<'_>, title: &str, size: [f32; 2], program: impl Program + 'static) -> Result<(), String> {
    let _shown = Shown;
    let page = Page::start(document, size, 1., false, Box::new(program))?;
    system::listen();
    page.follow_system(system::system());
    show(&page);
    super::place::loom_host_on_place(moved);
    if window::run(title.to_owned(), size, hooks()) { Ok(()) } else { Err("the window did not open".into()) }
}

#[cfg(feature = "capture")]
pub fn picture(
    document: Document<'_>,
    size: [f32; 2],
    scale: f32,
    program: impl Program + 'static,
    mut step: impl FnMut(u32, &Page) -> bool,
) -> Result<image::RgbaImage, String> {
    let _shown = Shown;
    let page = Page::start(document, size, scale, true, Box::new(program))?;
    show(&page);
    let image = window::capture(size, scale, hooks(), |index| step(index, &page));
    let mut image = image.map_err(|error| format!("{error:#}"))?.ok_or("the picture is empty")?;
    if page.0.is_secret.get() {
        let [red, green, blue, _] = page.background().ok_or("the page is closed")?.map(|part| (part * 255.).round() as u8);
        image.pixels_mut().for_each(|pixel| *pixel = image::Rgba([red, green, blue, 255]));
    }
    Ok(image)
}
