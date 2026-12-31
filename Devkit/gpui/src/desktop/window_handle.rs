use super::{panes, processes};
use gpui::{App, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use safer_ffi::prelude::*;
use std::{cell::{Cell, RefCell}, collections::HashMap};
use winsafe::{co, prelude::*};

thread_local! {
    static CHANGED: Cell<Option<extern "C" fn(u64, bool, bool, bool)>> = const { Cell::new(None) };
    static ENDING: Cell<Option<extern "C" fn()>> = const { Cell::new(None) };
    static HANDLES: RefCell<HashMap<u32, u64>> = RefCell::default();
}

pub fn watch(cx: &mut App) {
    cx.on_app_quit(|_| {
        if let Some(ending) = ENDING.get() {
            ending();
        }
        async {}
    })
    .detach();
}

fn handle(window: &Window) -> Option<u64> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as u64),
        _ => None,
    }
}

pub fn tell() {
    super::taskbar::changed(false);
    if let Some(changed) = CHANGED.get() {
        let (window, (active, visible)) = (loom_window_handle(panes::front_id()), panes::presence());
        let minimized = !visible && processes::find(window).is_some_and(|window| window.IsIconic());
        changed(window, active, visible, minimized);
    }
}

pub fn activate(window: &Window) {
    let Some(blocked) = handle(window).and_then(processes::find).filter(|window| !window.IsWindowEnabled()) else {
        return window.activate_window();
    };
    if blocked.IsIconic() {
        blocked.ShowWindow(co::SW::RESTORE);
    }
    if !blocked.GetLastActivePopup().unwrap_or(blocked).SetForegroundWindow() {
        super::taskbar::loom_taskbar_flash(3);
    }
}

pub fn opened(id: u32, window: &Window) {
    if let Some(handle) = handle(window) {
        HANDLES.with_borrow_mut(|handles| handles.insert(id, handle));
    }
}

pub fn closed(id: u32) {
    HANDLES.with_borrow_mut(|handles| handles.remove(&id));
}

pub fn is_open(window: u64) -> bool {
    HANDLES.with_borrow(|handles| handles.values().any(|handle| *handle == window))
}

#[ffi_export]
pub fn loom_window_handle(id: u32) -> u64 {
    HANDLES.with_borrow(|handles| handles.get(&id).copied().unwrap_or(0))
}

#[ffi_export]
pub fn loom_window_observe(changed: extern "C" fn(u64, bool, bool, bool), ending: extern "C" fn()) {
    CHANGED.set(Some(changed));
    ENDING.set(Some(ending));
}

#[cfg(test)]
mod tests {
    use super::{
        super::{notify_icon::tests::enter_hidden_desktop, window::{loom_host_activate_main, screen, settle}},
        *,
    };
    use gpui::{AsyncApp, QuitMode, WindowOptions};
    use std::{thread, time::Duration};
    use winsafe::HWND;

    type State = (u64, bool, bool, bool);

    thread_local! {
        static SEEN: Cell<State> = const { Cell::new((0, false, false, false)) };
        static ENDED: Cell<u32> = const { Cell::new(0) };
        static KNOWN: RefCell<Vec<State>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn seen(window: u64, active: bool, visible: bool, minimized: bool) {
        SEEN.set((window, active, visible, minimized));
    }

    extern "C" fn ended() {
        ENDED.update(|ended| ended + 1);
    }

    async fn wait(cx: &mut AsyncApp, until: impl Fn() -> bool) {
        for _ in 0..200 {
            if until() {
                return;
            }
            cx.background_executor().timer(Duration::from_millis(10)).await;
        }
    }

    fn in_a_window(check: impl AsyncFnOnce(HWND, u64, &mut AsyncApp) + Send + 'static) -> (Vec<State>, u32) {
        thread::spawn(move || {
            let _desktop = enter_hidden_desktop();
            loom_window_observe(seen, ended);
            gpui_platform::application().run(|cx| {
                watch(cx);
                cx.set_quit_mode(QuitMode::Explicit);
                let window = cx.open_window(WindowOptions { show: false, focus: false, ..Default::default() }, screen);
                cx.spawn(async move |cx| {
                    let handle = window.await.map_or(0, |_| SEEN.get().0);
                    if let Some(window) = processes::find(handle) {
                        KNOWN.with_borrow_mut(|known| known.push(SEEN.get()));
                        check(window, handle, cx).await;
                    }
                    cx.update(|cx| cx.quit());
                })
                .detach();
            });
            (KNOWN.take().into_iter().map(|(window, active, visible, minimized)| (u64::from(window != 0), active, visible, minimized)).collect(), ENDED.get())
        })
        .join()
        .unwrap()
    }

    #[test]
    fn a_window_reports_its_state_and_the_end_on_its_own_thread() {
        let (known, ended) = in_a_window(async |window, handle, cx| {
            for (show, visible, minimized) in [(co::SW::SHOWNA, true, false), (co::SW::SHOWMINNOACTIVE, false, true), (co::SW::SHOWNOACTIVATE, true, false), (co::SW::HIDE, false, false)] {
                window.ShowWindow(show);
                wait(cx, || SEEN.get() == (handle, SEEN.get().1, visible, minimized)).await;
                KNOWN.with_borrow_mut(|known| known.push(SEEN.get()));
            }
            window.DestroyWindow().ok();
            wait(cx, || SEEN.get().0 == 0).await;
            KNOWN.with_borrow_mut(|known| known.push(SEEN.get()));
        });
        let known: Vec<_> = known.into_iter().map(|(window, _, visible, minimized)| (window, visible, minimized)).collect();
        assert_eq!(known, [(1, false, false), (1, true, false), (1, false, true), (1, true, false), (1, false, false), (0, false, false)]);
        assert_eq!(ended, 1);
    }

    #[test]
    fn a_window_with_an_open_dialog_is_restored_and_stays_blocked() {
        let (known, _) = in_a_window(async |window, _, cx| {
            window.ShowWindow(co::SW::SHOWMINNOACTIVE);
            window.EnableWindow(false);
            wait(cx, || SEEN.get().3).await;
            loom_host_activate_main();
            cx.update(|cx| cx.windows()[0].update(cx, |_, window, cx| settle(window, cx))).unwrap();
            wait(cx, || !window.IsIconic()).await;
            KNOWN.with_borrow_mut(|known| known.push((1, window.IsIconic(), window.IsWindowEnabled(), window.IsWindowVisible())));
        });
        assert_eq!(known.last(), Some(&(1, false, false, true)));
    }
}
