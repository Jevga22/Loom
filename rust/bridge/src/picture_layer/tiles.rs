use super::{Rect, change};
use crate::{LoomBridgeAnswer, find, keep};
use loom_render::picture_layer::tiles::{Action, Tiles};
use std::sync::Mutex;

#[derive(Default)]
#[repr(C)]
pub(crate) struct Tile {
    key: u64,
    device: Rect,
    frame: Rect,
    width: usize,
    height: usize,
    kind: u32,
}

pub(crate) fn open() -> LoomBridgeAnswer {
    keep(|_: &Mutex<Tiles>| 0, || Some(Mutex::new(Tiles::default())))
}

pub(crate) fn with<T: Default>(id: u64, work: impl FnOnce(&mut Tiles) -> T) -> T {
    find::<Mutex<Tiles>>(id)
        .and_then(|t| t.lock().ok().map(|mut g| work(&mut g)))
        .unwrap_or_default()
}

pub(crate) fn next(id: u64) -> Tile {
    with(id, |t| match t.action() {
        Some(Action::Paint(device, frame)) => Tile {
            device: device.into(),
            frame: frame.into(),
            kind: 1,
            ..Default::default()
        },
        Some(Action::Retire(key)) => Tile {
            key,
            kind: 2,
            ..Default::default()
        },
        Some(Action::Clear(key)) => Tile {
            key,
            kind: 3,
            ..Default::default()
        },
        Some(Action::Show(key, frame, width, height, changed)) => Tile {
            key,
            frame: frame.into(),
            width,
            height,
            kind: if changed { 4 } else { 5 },
            ..Default::default()
        },
        None => Tile::default(),
    })
}

pub(crate) fn painted(id: u64, canvas: u64) {
    if !change(canvas, |stack| {
        with(id, |t| t.painted(stack.last()));
        Some(())
    }) {
        with(id, |t| t.painted(None));
    }
}
