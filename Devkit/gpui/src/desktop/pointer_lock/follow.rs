use super::{wayland, x11};
use crate::desktop::{panes, window::moved};
use gpui::{App, Pixels, Point, Window};

pub fn pressed(window: &Window) {
    wayland::pressed(window);
    x11::pressed(window);
}

pub fn follow(position: Point<Pixels>, window: &Window, cx: &mut App) {
    if wayland::starts_following() {
        window.defer(cx, |window, cx| {
            panes::enter(window);
            window.refresh();
            window.draw(cx).clear(cx);
            wayland::conceal();
        });
        watch(position, window);
    }
}

fn watch(position: Point<Pixels>, window: &Window) {
    window.on_next_frame(move |window, cx| {
        if wayland::is_held() {
            if wayland::has_news() {
                moved(position, window, cx);
            }
            watch(position, window);
        }
    });
}
