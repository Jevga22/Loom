use crate::{FAILED_ANSWER, LoomBridgeAnswer, keep, with};
use loom_motion::surface::{Menu, MenuSettings, Morph};
use loom_motion::{Rect, Size};
use std::sync::{Mutex, PoisonError};

pub(crate) fn store(menu: Menu) -> LoomBridgeAnswer {
    keep(|_| 0, || Some(Mutex::new(menu)))
}

pub(crate) fn access<T: Default>(id: u64, work: impl FnOnce(&mut Menu) -> T) -> T {
    with(id, |menu: &Mutex<Menu>| {
        work(&mut menu.lock().unwrap_or_else(PoisonError::into_inner))
    })
    .unwrap_or_default()
}

#[repr(C)]
pub(crate) struct Initial {
    object: LoomBridgeAnswer,
    lens_blur_radius: f64,
}

impl Initial {
    pub(crate) const FAILED: Self = Self {
        object: FAILED_ANSWER,
        lens_blur_radius: 0.,
    };
}

pub(crate) fn create(
    source: Rect,
    destination: Rect,
    radius: f64,
    count: isize,
    reduced: bool,
    height: f64,
    inset: Size,
) -> Initial {
    let morph = Morph::new(source, destination, radius, Default::default(), false);
    let mut settings = MenuSettings::default();
    if height.is_finite() {
        settings.row_height = height;
    }
    if inset.width.is_finite() && inset.height.is_finite() {
        settings.row_inset = inset;
    }
    Initial {
        object: store(Menu::new(morph, count, reduced, settings)),
        lens_blur_radius: morph.settings.lens_blur_radius,
    }
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct Status {
    time: f64,
    presented: bool,
    at_rest: bool,
}

pub(crate) fn step(id: u64, presented: bool, delta: f64) -> Status {
    access(id, |menu| {
        menu.update(presented, delta);
        Status {
            time: menu.time,
            presented: menu.presented,
            at_rest: menu.at_rest(),
        }
    })
}
