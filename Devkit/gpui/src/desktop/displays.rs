use super::{
    arrangement::{Arrangement, LoomScreen, Monitor, Rect},
    panes,
    place::{self, SCREENS, Screen},
};
use display_info::DisplayInfo;
use gpui::{App, Bounds, DisplayId, point, px, size};
use safer_ffi::prelude::*;
use std::{
    cell::Cell,
    sync::{Mutex, PoisonError},
    time::Duration,
};
use winsafe::{DEVMODE, EnumDisplayDevices, EnumDisplaySettings, GmidxEnum, HDC, HMONITOR, HWND, MONITORINFOEX, RECT, co, prelude::*};

const SETTLE: Duration = Duration::from_millis(100);

static ARRANGED: Mutex<Option<Arrangement>> = Mutex::new(None);
static CHANGED: Mutex<Option<extern "C" fn()>> = Mutex::new(None);

thread_local! {
    static BURST: Cell<u64> = const { Cell::new(0) };
}

fn path(device: &str) -> String {
    EnumDisplayDevices(Some(device), Some(co::EDD::GET_DEVICE_INTERFACE_NAME))
        .map_while(Result::ok)
        .map(|monitor| monitor.DeviceID())
        .find(|path| !path.is_empty())
        .unwrap_or_else(|| device.to_owned())
}

fn number(device: &str) -> Option<usize> {
    EnumDisplayDevices(None, None).map_while(Result::ok).position(|listed| listed.DeviceName() == device)
}

fn refresh(device: &str) -> u32 {
    let mut mode = DEVMODE::default();
    match EnumDisplaySettings(Some(device), GmidxEnum::Enum(co::ENUM_SETTINGS::CURRENT), &mut mode) {
        Ok(true) => mode.dmDisplayFrequency,
        _ => 0,
    }
}

fn dpi(bounds: RECT) -> u32 {
    let center = (bounds.left.midpoint(bounds.right), bounds.top.midpoint(bounds.bottom));
    DisplayInfo::from_point(center.0, center.1).map_or(0, |info| (info.scale_factor * 96.).round() as u32)
}

pub(super) fn rect(area: RECT) -> Rect {
    Rect { start: [area.left, area.top], end: [area.right, area.bottom] }
}

fn describe(info: &MONITORINFOEX, id: u64) -> Monitor {
    let device = info.szDevice();
    Monitor {
        id,
        path: path(&device),
        device: number(&device),
        bounds: rect(info.rcMonitor),
        work: rect(info.rcWork),
        dpi: dpi(info.rcMonitor),
        refresh: refresh(&device),
        primary: info.dwFlags == co::MONITORINFOF::PRIMARY,
    }
}

fn monitors() -> Vec<HMONITOR> {
    let mut monitors = Vec::new();
    let listed = HDC::NULL.EnumDisplayMonitors(None, |monitor, _, _| {
        monitors.push(monitor);
        true
    });
    if listed.is_ok() { monitors } else { Vec::new() }
}

pub(super) fn name(device: u32) -> Option<String> {
    EnumDisplayDevices(None, None).map_while(Result::ok).nth(device as usize).map(|listed| listed.DeviceName())
}

pub(super) fn bounds(name: &str) -> Option<RECT> {
    let mut infos = monitors().into_iter().filter_map(|monitor| monitor.GetMonitorInfo().ok());
    infos.find(|info| info.szDevice() == name).map(|info| info.rcMonitor)
}

fn displays() -> Vec<Monitor> {
    monitors().iter().filter_map(|monitor| monitor.GetMonitorInfo().ok().map(|info| describe(&info, monitor.ptr() as u64))).collect()
}

pub(super) fn arranged<T>(read: impl FnOnce(&Arrangement) -> T) -> T {
    let mut arrangement = ARRANGED.lock().unwrap_or_else(PoisonError::into_inner);
    read(arrangement.get_or_insert_with(|| Arrangement::new(displays())))
}

pub(super) fn frame(window: Rect) -> Option<[f64; 4]> {
    arranged(|arrangement| arrangement.window(window))
}

fn places(arrangement: &Arrangement) -> Vec<Screen> {
    if arrangement.has_one_scale() {
        return Vec::new();
    }
    let corner = |x: f64, y: f64| point(px(x as f32), px(y as f32));
    let area = |x: f64, y: f64, width: f64, height: f64| Bounds::new(corner(x, arrangement.top() - y - height), size(px(width as f32), px(height as f32)));
    let placed = arrangement.placed().map(|(monitor, screen)| {
        let frame = area(screen.x, screen.y, screen.width, screen.height);
        let [left, top] = monitor.bounds.start.map(|side| f64::from(side) / monitor.scale());
        let work = area(screen.work_x, screen.work_y, screen.work_width, screen.work_height);
        Screen { id: DisplayId::new(monitor.id), frame, work, offset: corner(left, top) - frame.origin }
    });
    placed.collect()
}

fn arrange(monitors: Vec<Monitor>) {
    let arrangement = Arrangement::new(monitors);
    SCREENS.set(places(&arrangement));
    let mut kept = ARRANGED.lock().unwrap_or_else(PoisonError::into_inner);
    let is_changed = kept.as_ref().is_some_and(|earlier| !earlier.is_like(&arrangement));
    *kept = Some(arrangement);
    drop(kept);
    let changed = *CHANGED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(changed) = changed.filter(|_| is_changed) {
        changed();
    }
}

fn tell_windows(cx: &mut App) {
    for handle in panes::windows() {
        let _ = handle.update(cx, |_, window, cx| {
            panes::enter(window);
            place::tell_work_area(panes::current(), window, cx);
            place::moved(window, cx);
        });
    }
}

pub fn watch(cx: &mut App) {
    follow(displays, cx);
}

fn follow(read: fn() -> Vec<Monitor>, cx: &mut App) {
    arrange(read());
    cx.observe_displays(move |_, cx| {
        let burst = BURST.get() + 1;
        BURST.set(burst);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(SETTLE).await;
            if BURST.get() == burst {
                arrange(read());
                cx.update(tell_windows);
            }
        })
        .detach();
    })
    .detach();
}

#[ffi_export]
pub fn loom_displays_observe(changed: extern "C" fn()) {
    *CHANGED.lock().unwrap_or_else(PoisonError::into_inner) = Some(changed);
}

#[ffi_export]
pub fn loom_displays_screens(screen: extern "C" fn(LoomScreen)) {
    let front = HWND::GetForegroundWindow().map(|window| window.MonitorFromWindow(co::MONITOR::DEFAULTTONEAREST).ptr() as u64);
    for value in arranged(|arrangement| arrangement.screens(front)) {
        screen(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::{place::LoomWindowPlace, window::screen_view};
    use gpui::TestAppContext;
    use std::{cell::RefCell, collections::HashSet, sync::mpsc, thread};
    use winsafe::SetLastError;

    fn monitor(id: u64, [x, y, width, height]: [i32; 4], taskbar: i32, dpi: u32) -> Monitor {
        let bounds = Rect { start: [x, y], end: [x + width, y + height] };
        let work = Rect { end: [x + width, y + height - taskbar], ..bounds };
        Monitor { id, path: id.to_string(), bounds, work, dpi, primary: x == 0 && y == 0, ..Default::default() }
    }

    #[test]
    fn every_window_learns_its_work_area_and_corner_and_the_app_hears_of_a_change_once() {
        thread_local! {
            static AREAS: RefCell<Vec<(u32, [f32; 3])>> = const { RefCell::new(Vec::new()) };
            static CORNERS: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
            static MONITORS: RefCell<Vec<Monitor>> = const { RefCell::new(Vec::new()) };
            static CHANGES: RefCell<Vec<Option<[f64; 4]>>> = const { RefCell::new(Vec::new()) };
        }
        extern "C" fn told(id: u32, area: LoomWindowPlace) {
            AREAS.with_borrow_mut(|areas| areas.push((id, [area.x, area.width, area.height])));
        }
        extern "C" fn moved(x: f32, _: f32) {
            CORNERS.with_borrow_mut(|corners| corners.push(x));
        }
        extern "C" fn changed() {
            let window = Rect { start: [2600, 0], end: [2800, 100] };
            CHANGES.with_borrow_mut(|changes| changes.push(frame(window)));
        }
        fn read() -> Vec<Monitor> {
            MONITORS.with_borrow(Vec::clone)
        }
        place::loom_host_on_work_area(told);
        place::loom_host_on_corner(moved);
        MONITORS.set(vec![monitor(9, [0, 0, 1920, 1080], 0, 96), monitor(1, [1920, 0, 3840, 2160], 80, 192)]);
        let mut cx = TestAppContext::builder().with_text_system(gpui_platform::current_text_system()).build();
        cx.update(|cx| follow(read, cx));
        loom_displays_observe(changed);
        let windows = [0, 1].map(|_| cx.open_window(size(px(480.), px(320.)), screen_view));
        assert_eq!(AREAS.take(), [0, 1].map(|id| (id, [1920., 1920., 1040.])));
        for window in windows {
            window.update(&mut cx, |_, window, cx| {
                panes::enter(window);
                place::moved(window, cx);
            }).unwrap();
        }
        let corners = CORNERS.take();
        assert_eq!(corners.len(), 2);
        MONITORS.set(vec![monitor(9, [0, 0, 2560, 1440], 0, 96), monitor(1, [2560, 0, 2560, 1440], 80, 192)]);
        for added in [2, 3] {
            cx.platform().simulate_display_added(DisplayId::new(added), None);
            cx.advance_clock(SETTLE);
            cx.run_until_parked();
            assert_eq!(AREAS.take(), [0, 1].map(|id| (id, [2560., 1280., 680.])));
        }
        assert_eq!(CORNERS.take(), corners.iter().map(|x| x + 320.).collect::<Vec<_>>());
        assert_eq!(CHANGES.take(), [Some([2580., 1390., 100., 50.])]);
        SCREENS.take();
    }

    #[test]
    fn windows_of_gpui_are_moved_only_between_different_scales() {
        let first = monitor(1, [0, 0, 1920, 1080], 40, 96);
        let beside = |dpi| Arrangement::new(vec![first.clone(), monitor(2, [1920, -540, 3840, 2160], 80, dpi)]);
        assert!(places(&beside(96)).is_empty());
        let found = places(&beside(192));
        let area = |x: f32, y: f32, width: f32, height: f32| Bounds::new(point(px(x), px(y)), size(px(width), px(height)));
        let shown: Vec<_> = found.iter().map(|screen| (screen.id, screen.frame, screen.work, screen.offset)).collect();
        assert_eq!(shown, [
            (DisplayId::new(1), area(0., 0., 1920., 1080.), area(0., 0., 1920., 1040.), point(px(0.), px(0.))),
            (DisplayId::new(2), area(1920., -270., 1920., 1080.), area(1920., -270., 1920., 1040.), point(px(-960.), px(0.))),
        ]);
    }

    #[test]
    fn a_device_without_monitors_is_named_after_an_unrelated_error() {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            SetLastError(co::ERROR::ACCESS_DENIED);
            sender.send(path("no such display")).unwrap();
        });
        assert_eq!(receiver.recv_timeout(Duration::from_secs(5)).as_deref(), Ok("no such display"));
    }

    #[test]
    fn every_monitor_has_the_number_of_its_display_device() {
        let monitors = displays();
        let numbers: HashSet<_> = monitors.iter().filter_map(|monitor| monitor.device).collect();
        assert_eq!(numbers.len(), monitors.iter().filter(|monitor| monitor.path != "WinDisc").count());
        for Monitor { path, device, .. } in monitors {
            let Some(index) = device else { continue };
            let device = EnumDisplayDevices(None, None).nth(index).unwrap().unwrap();
            assert!(device.StateFlags.has(co::DISPLAY_DEVICE::ATTACHED_TO_DESKTOP));
            let name = device.DeviceName();
            let mut attached = EnumDisplayDevices(Some(&name), Some(co::EDD::GET_DEVICE_INTERFACE_NAME)).map_while(Result::ok);
            assert!(path == name || attached.any(|monitor| monitor.DeviceID() == path));
        }
    }

    #[test]
    fn the_session_has_one_primary_display_with_usable_values() {
        let found = displays();
        println!("{found:#?}");
        assert_eq!(found.iter().filter(|monitor| monitor.primary).count(), 1);
        for Monitor { path, device, bounds: area, work, dpi, .. } in &found {
            assert!(!path.is_empty());
            assert!((0..2).all(|axis| area.start[axis] < area.end[axis] && work.start[axis] >= area.start[axis] && work.end[axis] <= area.end[axis]));
            assert!(*dpi >= 96);
            if path != "WinDisc" {
                assert_eq!(name(device.expect(path) as u32).and_then(|name| bounds(&name)).map(rect), Some(*area));
            }
        }
        assert!(name(u32::MAX).is_none() && bounds("no such display").is_none());
    }
}
