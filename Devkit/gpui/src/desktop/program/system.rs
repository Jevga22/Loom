use super::{Input, Page, PictureSource, View, set_own, super::{spelling, window}, running};
use std::{
    cell::Cell,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct System {
    pub is_dark: bool,
    pub reduces_motion: bool,
    pub reduces_transparency: bool,
}

static HAS_CHANGED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static SPELLER: Cell<u64> = const { Cell::new(0) };
    static WORDS: Cell<usize> = const { Cell::new(0) };
}

#[cfg(target_os = "linux")]
mod desk {
    use super::{super::super::portal, System, changed};

    extern "C" fn told(_: portal::LoomPortalEvent) {
        changed();
    }

    pub fn follow() {
        portal::loom_portal_connect(told);
    }

    pub fn state() -> System {
        const DARK: u32 = 1;
        let told = portal::loom_portal_appearance();
        System { is_dark: told.color_scheme == DARK, reduces_motion: told.reduced_motion, reduces_transparency: told.high_contrast }
    }
}

#[cfg(target_os = "windows")]
mod desk {
    use super::{super::super::appearance, System, changed};

    extern "C" fn told() {
        changed();
    }

    pub fn follow() {
        appearance::loom_appearance_observe(told);
    }

    pub fn state() -> System {
        let told = appearance::loom_appearance_state();
        System { is_dark: told.dark, reduces_motion: told.known && !told.animations, reduces_transparency: told.known && !told.transparency }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod desk {
    pub fn follow() {}

    pub fn state() -> super::System {
        super::System::default()
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn changed() {
    HAS_CHANGED.store(true, Relaxed);
    window::loom_host_signal();
}

pub fn system() -> System {
    desk::follow();
    desk::state()
}

extern "C" fn attend() {
    let Some(page) = running() else { return };
    if HAS_CHANGED.swap(false, Relaxed) {
        page.follow_system(desk::state());
    }
}

pub(super) fn open_speller() {
    SPELLER.set(spelling::loom_host_speller());
}

pub(super) fn listen() {
    window::loom_host_attend(attend);
}

pub(super) fn forget() {
    let speller = SPELLER.take();
    if speller != 0 {
        loom_bridge::loom_bridge_free(speller);
    }
}

impl Page {
    pub(super) fn follow_system(&self, system: System) {
        let System { is_dark, reduces_motion, reduces_transparency } = system;
        let earlier = self.0.system.replace(system);
        let view = self.0.view.get();
        if view.reduces_motion != reduces_motion || earlier.reduces_transparency != reduces_transparency {
            self.0.view.set(View { reduces_motion, ..view });
            self.changed();
        }
        if earlier.is_dark != is_dark
            && let Ok(mut program) = self.0.program.try_borrow_mut()
        {
            self.0.is_told.set(true);
            program.darkened(self, is_dark);
            self.0.is_told.set(false);
        }
        self.tell();
    }

    pub fn wear(&self, is_dark: bool, palette: &[(String, [f64; 4])], pictures: PictureSource) {
        set_own(Some(pictures));
        let colors = palette.iter().map(|(name, color)| (&**name, color.map(Input::Double))).collect::<Vec<_>>();
        let colors = colors.iter().map(|(name, color)| (*name, Input::List(color))).collect::<Vec<_>>();
        let levels = self.levels();
        for page in levels.iter().map(|(page, _)| page).chain([self]) {
            page.0.view.set(View { is_dark, ..page.0.view.get() });
            page.command(&[Input::Text("theme"), Input::Record(&colors), Input::Null]);
        }
        for (page, _) in &levels {
            page.set("dark", Input::Bool(is_dark));
        }
        self.changed();
    }

    pub(super) fn check_spelling(&self) {
        let speller = SPELLER.get();
        if speller == 0 {
            return;
        }
        let Some(found) = loom_bridge::spell_page(self.0.id, speller, WORDS.get(), self.0.view.get().is_capturing) else { return };
        WORDS.set(found.revision);
        if found.is_changed {
            self.0.is_changed.set(true);
        }
        if found.is_pending {
            window::loom_host_wake(1. / 60.);
        }
    }
}
