use super::{badge, notify_icon};
use gpui::App;
use safer_ffi::prelude::*;
use std::{cell::RefCell, time::Duration};
use winsafe::{AtomStr, CoCreateInstance, EnumThreadWindows, FLASHWINFO, FlashWindowEx, GetCurrentThreadId, HWND, HrResult, ITaskbarList3, IUnknown, co, prelude::*};

const POLL: Duration = Duration::from_secs(1);
const ATTEMPTS: u32 = 5;
const SHELL: &str = "Shell_TrayWnd";

#[derive(Default)]
struct Taskbar {
    text: String,
    description: String,
    seen: Vec<usize>,
    attempts: u32,
}

impl Taskbar {
    fn needs_attempt(&mut self, seen: Vec<usize>) -> bool {
        if self.text.is_empty() {
            return false;
        }
        if self.seen != seen {
            self.seen = seen;
            self.attempts = ATTEMPTS;
        }
        let needed = self.attempts > 0;
        self.attempts = self.attempts.saturating_sub(1);
        needed
    }
}

thread_local! {
    static TASKBAR: RefCell<Taskbar> = RefCell::new(Taskbar::default());
}

fn has_button(window: &HWND) -> bool {
    window.IsWindowVisible() && !window.GetWindow(co::GW::OWNER).is_ok_and(|owner| owner != HWND::NULL) && !window.style_ex().has(co::WS_EX::TOOLWINDOW)
}

fn windows() -> Vec<HWND> {
    let mut windows = Vec::new();
    EnumThreadWindows(GetCurrentThreadId(), |window| {
        if has_button(&window) {
            windows.push(window);
        }
        true
    })
    .ok();
    windows
}

fn seen(windows: &[HWND]) -> Vec<usize> {
    let shell = HWND::FindWindow(Some(AtomStr::from_str(SHELL)), None).ok().flatten();
    shell.iter().chain(windows).map(|window| window.ptr() as usize).collect()
}

fn show(windows: &[HWND], text: &str, description: &str) -> HrResult<()> {
    let taskbar = CoCreateInstance::<ITaskbarList3>(&co::CLSID::TaskbarList, None::<&IUnknown>, co::CLSCTX::INPROC_SERVER)?;
    taskbar.HrInit()?;
    for window in windows {
        let side = notify_icon::icon_side(window.GetDpiForWindow());
        let icon = badge::draw(text, side).and_then(|image| notify_icon::icon_from(notify_icon::pixels(&image, side)?, side));
        taskbar.SetOverlayIcon(window, icon.as_deref(), description)?;
    }
    Ok(())
}

pub fn watch(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(POLL).await;
            if TASKBAR.with_borrow(|taskbar| taskbar.text.is_empty()) {
                continue;
            }
            let windows = windows();
            let seen = seen(&windows);
            let wanted = TASKBAR.with_borrow_mut(|taskbar| taskbar.needs_attempt(seen).then(|| (taskbar.text.clone(), taskbar.description.clone())));
            if let Some((text, description)) = wanted {
                show(&windows, &text, &description).ok();
            }
        }
    })
    .detach();
}

#[ffi_export]
pub fn loom_taskbar_badge(text: char_p::Ref<'_>, description: char_p::Ref<'_>) -> bool {
    let (text, description) = (text.to_str(), description.to_str());
    let windows = windows();
    TASKBAR.with_borrow_mut(|taskbar| *taskbar = Taskbar { text: text.to_owned(), description: description.to_owned(), seen: seen(&windows), attempts: 0 });
    !windows.is_empty() && show(&windows, text, description).is_ok()
}

#[ffi_export]
pub fn loom_taskbar_flash(times: u32) {
    let windows = windows();
    let foreground = HWND::GetForegroundWindow();
    if windows.iter().any(|window| foreground.as_ref() == Some(window)) {
        return;
    }
    if let Some(window) = windows.into_iter().next() {
        let mut flash = FLASHWINFO::default();
        flash.hwnd = window;
        flash.dwFlags = if times == 0 { co::FLASHW::ALL | co::FLASHW::TIMERNOFG } else { co::FLASHW::ALL };
        flash.uCount = if times == 0 { u32::MAX } else { times };
        FlashWindowEx(&flash);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_badge_is_set_again_after_the_taskbar_or_the_windows_change() {
        let mut taskbar = Taskbar { text: "3".into(), seen: vec![1, 2], ..Default::default() };
        assert!(!taskbar.needs_attempt(vec![1, 2]));
        for _ in 0..ATTEMPTS {
            assert!(taskbar.needs_attempt(vec![9, 2]));
        }
        assert!(!taskbar.needs_attempt(vec![9, 2]));
        assert!(taskbar.needs_attempt(vec![9, 2, 4]));
    }

    #[test]
    fn nothing_is_repeated_without_a_badge() {
        assert!(!Taskbar::default().needs_attempt(vec![1]));
    }
}
