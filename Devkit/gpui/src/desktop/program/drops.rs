use super::{super::{drops, held_keys}, Input, Page, input::{Reader, point}, running};

const FILES: i64 = 1;
const IMAGE: i64 = 2;
const TEXT: i64 = 4;

const MOVED: u32 = 0;
const LANDED: u32 = 1;

#[derive(Default)]
pub(super) struct Dropped {
    kinds: i64,
    paths: Vec<String>,
    text: String,
}

impl Page {
    fn drag(&self, kind: u32, at: [f64; 2]) {
        let (phase, dropped) = match kind {
            MOVED => ("over", None),
            LANDED => ("land", Some(self.0.hands.dropped.take())),
            _ => ("leave", Some(self.0.hands.dropped.take())),
        };
        let held = self.0.hands.dropped.borrow();
        let Dropped { kinds, paths, text } = dropped.as_ref().unwrap_or(&held);
        let paths = paths.iter().map(|path| Input::Text(path)).collect::<Vec<_>>();
        let [x, y] = point(at);
        self.command(&[Input::Text("drop"), Input::Text(phase), x, y, Input::Int(*kinds), Input::List(&paths), Input::Text(text), Input::Text("")]);
        drop(held);
        self.changed();
    }

    fn release_key(&self, name: Input<'_>) {
        let Some(released) = self.ask(&[Input::Text("gameKey"), name]) else { return };
        let mut released = Reader(&released);
        released.flag();
        while let Some(handler) = released.text() {
            let count = released.count().unwrap_or_default();
            let arguments = (0..count).map_while(|_| released.key_argument()).collect::<Vec<_>>();
            let arguments = arguments.iter().map(|name| name.as_deref().map_or(Input::Bool(false), Input::Text));
            self.handle(&handler, &arguments.collect::<Vec<_>>());
        }
    }
}

fn path(path: &str) {
    if let Some(page) = running() {
        let mut dropped = page.0.hands.dropped.borrow_mut();
        dropped.kinds |= FILES;
        dropped.paths.push(path.to_owned());
    }
}

fn carry(text: Option<&str>, has_picture: bool) {
    if let Some(page) = running() {
        let kinds = if text.is_some() { TEXT } else { 0 } | if has_picture { IMAGE } else { 0 };
        page.0.hands.dropped.replace(Dropped { kinds, paths: Vec::new(), text: text.unwrap_or_default().to_owned() });
    }
}

extern "C" fn change(kind: u32, x: f32, y: f32) {
    if let Some(page) = running() {
        page.drag(kind, [x.into(), y.into()]);
    }
}

fn released(name: &str) {
    if let Some(page) = running() {
        page.release_key(Input::Text(super::input::documented(&name.to_lowercase())));
    }
}

pub(super) fn listen() {
    drops::drop_with(path, change, carry);
    held_keys::release_with(Some(released));
}

pub(super) fn forget() {
    drops::drop_no_more();
    held_keys::release_with(None);
}
