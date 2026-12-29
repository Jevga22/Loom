#[repr(C)]
#[derive(Default)]
pub struct Presentation {
    pub visual_effect: bool,
    pub content_below: bool,
    pub redirects_mouse: bool,
    pub releases_pointer_lock: bool,
    pub strip_border: bool,
}

pub fn presentation(effect: bool, below: bool, redirects: bool, passive: bool, full: bool) -> Presentation {
    Presentation {
        visual_effect: effect && !passive,
        content_below: below && !passive,
        redirects_mouse: redirects && !passive,
        releases_pointer_lock: !passive,
        strip_border: full || below && !passive,
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Placement {
    pub full_screen: bool,
    pub reposition: bool,
    pub refresh_anchor: bool,
}

pub fn placement(full: bool, below: bool, sheet: bool, anchored: bool) -> Placement {
    Placement {
        full_screen: full,
        reposition: !full && !below && (sheet || anchored),
        refresh_anchor: anchored,
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Events {
    pub install_window_close_observer: bool,
    pub try_window_escape_handler: bool,
    pub monitor_keys: bool,
    pub monitor_presses: bool,
}

pub fn events(bound: bool, overlay: bool, window: bool, passive: bool, redirects: bool, anchored: bool) -> Events {
    let monitor_keys = !bound && !passive;
    Events {
        install_window_close_observer: !bound && !overlay && window,
        try_window_escape_handler: monitor_keys && !redirects && !anchored && window,
        monitor_keys,
        monitor_presses: monitor_keys && redirects,
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Visibility {
    pub presented: bool,
    pub blocks_input: bool,
    pub can_close: bool,
    pub try_morph: bool,
}

pub fn visibility(attached: bool, closing: bool, passive: bool, common: bool) -> Visibility {
    Visibility {
        presented: !closing && attached,
        blocks_input: !closing && !passive,
        can_close: !closing,
        try_morph: !closing && common,
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Source {
    pub select_region: bool,
    pub restore_container: bool,
    pub hold_view: bool,
    pub hold_region: bool,
}

pub fn source(started: bool, view: bool, region: bool) -> Source {
    Source {
        select_region: !view && region,
        restore_container: !started,
        hold_view: started && view,
        hold_region: started && !view && region,
    }
}
