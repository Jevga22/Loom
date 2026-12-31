use super::{arrangement::Rect, displays};
use safer_ffi::prelude::*;
use std::{ops::Deref, path::Path};
use winsafe::{DwmAttr, EnumWindows, FILETIME, HPROCESS, HVERSIONINFO, HWND, RECT, co};

const STILL_ACTIVE: u32 = 259;
const FRAME: &str = "ApplicationFrameWindow";
const TICKS_IN_A_SECOND: f64 = 10_000_000.0;
const FLOATING: i32 = 3;

#[derive(Clone, Copy, Debug, Default)]
pub struct ProcessWindow {
    pub handle: u64,
    pub process: u32,
    pub bounds: Rect,
    pub enabled: bool,
    pub visible: bool,
    pub cloaked: bool,
    pub tool: bool,
    pub topmost: bool,
    pub top_level: bool,
    pub minimized: bool,
    pub last_active: bool,
    pub owned: bool,
    pub app: bool,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomScreenWindow {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    process: i32,
    layer: i32,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoomProcess {
    started: i64,
    window: u64,
    process: u32,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct LoomProcessUsage {
    seconds: f64,
    memory: u64,
    timed: bool,
    measured: bool,
}

pub(super) fn handle(window: &HWND) -> u64 {
    window.ptr() as u64
}

fn describe(window: &HWND) -> ProcessWindow {
    let last = window.GetAncestor(co::GA::ROOTOWNER).and_then(|owner| owner.GetLastActivePopup());
    let frame = match window.DwmGetWindowAttribute(co::DWMWA::EXTENDED_FRAME_BOUNDS) {
        Ok(DwmAttr::ExtendedFrameBounds(frame)) => frame,
        _ => RECT::default(),
    };
    ProcessWindow {
        handle: handle(window),
        process: window.GetWindowThreadProcessId().1,
        bounds: displays::rect(frame),
        enabled: window.IsWindowEnabled(),
        visible: window.IsWindowVisible(),
        cloaked: matches!(window.DwmGetWindowAttribute(co::DWMWA::CLOAKED), Ok(DwmAttr::Cloaked(state)) if state.raw() != 0),
        tool: window.style_ex().has(co::WS_EX::TOOLWINDOW),
        topmost: window.style_ex().has(co::WS_EX::TOPMOST),
        top_level: window.GetAncestor(co::GA::ROOT).is_some_and(|root| root == *window),
        minimized: window.IsIconic(),
        last_active: last.is_some_and(|last| last == *window),
        owned: window.GetWindow(co::GW::OWNER).is_ok(),
        app: window.style_ex().has(co::WS_EX::APPWINDOW),
    }
}

pub(super) fn find(handle: u64) -> Option<HWND> {
    let mut found = None;
    let _ = EnumWindows(|window| {
        if self::handle(&window) == handle {
            found = Some(window);
        }
        found.is_none()
    });
    found
}

fn ticks(time: &FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

fn start(process: &HPROCESS) -> Option<i64> {
    if process.GetExitCodeProcess().ok()? != STILL_ACTIVE {
        return None;
    }
    i64::try_from(ticks(&process.GetProcessTimes().ok()?.0)).ok()
}

fn description(path: &str) -> Option<String> {
    let info = HVERSIONINFO::GetFileVersionInfo(path).ok()?;
    let language = *info.langs_and_cps().ok()?.first()?;
    let text = info.str_val(language, "FileDescription").ok()?;
    Some(text.trim_end_matches('\0').trim().to_owned()).filter(|text| !text.is_empty())
}

fn name(process: &HPROCESS) -> Option<String> {
    let path = process.QueryFullProcessImageName(co::PROCESS_NAME::WIN32).ok()?;
    description(&path).or_else(|| Some(Path::new(&path).file_stem()?.to_string_lossy().into_owned()))
}

fn open(process: u32) -> Option<impl Deref<Target = HPROCESS>> {
    HPROCESS::OpenProcess(co::PROCESS::QUERY_LIMITED_INFORMATION, false, process).ok()
}

fn written(text: Option<String>) -> Option<char_p::Box> {
    text.filter(|text| !text.is_empty()).and_then(|text| char_p::Box::try_from(text).ok())
}

fn tell(text: Option<String>, found: extern "C" fn(char_p::Raw)) {
    if let Some(text) = written(text) {
        found(text.as_ref().into());
    }
}

fn program(process: u32, window: u64) -> Option<LoomProcess> {
    let started = start(&*open(process)?)?;
    Some(LoomProcess { started, window, process })
}

fn running(program: LoomProcess) -> Option<impl Deref<Target = HPROCESS>> {
    open(program.process).filter(|process| start(process) == Some(program.started))
}

fn frame_title(window: u64) -> Option<String> {
    if window == 0 {
        return None;
    }
    let framed = find(window).filter(|window| window.GetClassName().is_ok_and(|class| class == FRAME))?;
    Some(loom_win32_shell::window_title(handle(&framed))).filter(|title| !title.is_empty())
}

fn program_name(program: LoomProcess) -> Option<String> {
    frame_title(program.window).or_else(|| name(&*running(program)?))
}

fn program_app(program: LoomProcess) -> Option<String> {
    let framed = (program.window != 0).then(|| loom_win32_shell::window_app(program.window).ok()).flatten().filter(|app| !app.is_empty());
    framed.or_else(|| loom_win32_shell::process_app(running(program)?.ptr() as u64))
}

fn on_screen(window: &ProcessWindow, frame: impl FnOnce(Rect) -> Option<[f64; 4]>) -> Option<LoomScreenWindow> {
    let process = i32::try_from(window.process).ok().filter(|process| *process > 0)?;
    if !window.visible || !window.top_level || window.cloaked || window.minimized {
        return None;
    }
    let [x, y, width, height] = frame(window.bounds)?;
    Some(LoomScreenWindow { x, y, width, height, process, layer: if window.topmost || window.tool { FLOATING } else { 0 } })
}

fn owner_name(window: &ProcessWindow) -> Option<String> {
    frame_title(window.handle).or_else(|| program_name(program(window.process, 0)?))
}

fn takes_focus(window: &&ProcessWindow) -> bool {
    window.handle != 0 && window.process != 0 && window.enabled && window.visible && !window.cloaked && !window.tool && window.top_level
}

fn activation_window(windows: &[ProcessWindow], front: u64) -> Option<ProcessWindow> {
    let able = || windows.iter().filter(takes_focus);
    let ready = || able().filter(|window| !window.minimized);
    let chosen = ready().find(|window| window.handle == front).or_else(|| ready().find(|window| window.last_active)).or_else(|| ready().next());
    chosen.or_else(|| able().find(|window| window.last_active)).or_else(|| able().next()).copied()
}

fn activate(window: ProcessWindow, restore: impl FnOnce(u64) -> bool, focus: impl FnOnce(u64) -> bool) -> bool {
    (!window.minimized || restore(window.handle)) && focus(window.handle)
}

fn activation(program: LoomProcess) -> Option<ProcessWindow> {
    running(program)?;
    activation_window(&list(|window| window.GetWindowThreadProcessId().1 == program.process, describe), program.window)
}

fn restore(window: u64) -> bool {
    find(window).is_some_and(|window| window.ShowWindowAsync(co::SW::RESTORE).is_ok())
}

fn focus(window: u64) -> bool {
    find(window).is_some_and(|window| window.SetForegroundWindow())
}

#[ffi_export]
pub fn loom_process_find(process: u32) -> LoomProcess {
    program(process, 0).unwrap_or_default()
}

#[ffi_export]
pub fn loom_process_foreground() -> LoomProcess {
    HWND::GetForegroundWindow().and_then(|window| program(window.GetWindowThreadProcessId().1, handle(&window))).unwrap_or_default()
}

#[ffi_export]
pub fn loom_process_running(program: LoomProcess) -> bool {
    running(program).is_some()
}

#[ffi_export]
pub fn loom_process_name(program: LoomProcess, found: extern "C" fn(char_p::Raw)) {
    tell(program_name(program), found);
}

#[ffi_export]
pub fn loom_process_app(program: LoomProcess, found: extern "C" fn(char_p::Raw)) {
    tell(program_app(program), found);
}

#[ffi_export]
pub fn loom_process_can_activate(program: LoomProcess) -> bool {
    activation(program).is_some()
}

#[ffi_export]
pub fn loom_process_activate(program: LoomProcess) {
    if let Some(window) = activation(program) {
        activate(window, restore, focus);
    }
}

fn seconds(kernel: &FILETIME, user: &FILETIME) -> f64 {
    (ticks(kernel) as f64 + ticks(user) as f64) / TICKS_IN_A_SECOND
}

fn usage(process: &HPROCESS) -> LoomProcessUsage {
    let time = process.GetProcessTimes().ok().map(|(_, _, kernel, user)| seconds(&kernel, &user));
    let memory = process.GetProcessMemoryInfo().ok().map(|memory| memory.PrivateUsage as u64);
    LoomProcessUsage { seconds: time.unwrap_or_default(), memory: memory.unwrap_or_default(), timed: time.is_some(), measured: memory.is_some() }
}

#[ffi_export]
pub fn loom_process_usage() -> LoomProcessUsage {
    usage(&HPROCESS::GetCurrentProcess())
}

fn list<T>(is_wanted: impl Fn(&HWND) -> bool, read: impl Fn(&HWND) -> T) -> Vec<T> {
    let mut windows = Vec::new();
    let _ = EnumWindows(|window| {
        if is_wanted(&window) {
            windows.push(read(&window));
        }
        true
    });
    windows
}

pub(super) fn visible() -> Vec<(ProcessWindow, String)> {
    list(HWND::IsWindowVisible, |window| (describe(window), window.GetClassName().unwrap_or_default()))
}

#[ffi_export]
pub fn loom_process_screen_window(window: u64, found: extern "C" fn(LoomScreenWindow, Option<char_p::Raw>, Option<char_p::Raw>)) {
    let Some(window) = find(window).map(|window| describe(&window)) else { return };
    let Some(shown) = on_screen(&window, displays::frame) else { return };
    let (name, title) = (written(owner_name(&window)), written(Some(loom_win32_shell::window_title(window.handle))));
    found(shown, name.as_ref().map(|name| name.as_ref().into()), title.as_ref().map(|title| title.as_ref().into()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        process,
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };
    use winsafe::{
        HPROCESSLIST, HwndPlace, POINT, PostQuitMessage, SIZE,
        gui::{WindowMain, WindowMainOpts},
        prelude::*,
    };

    fn window(handle: u64) -> ProcessWindow {
        ProcessWindow { handle, process: 42, enabled: true, visible: true, top_level: true, ..Default::default() }
    }

    fn activated(windows: &[ProcessWindow], restores: bool, focuses: bool) -> (Vec<u64>, Vec<u64>) {
        let (mut restored, mut focused) = (Vec::new(), Vec::new());
        let restore = |window| {
            restored.push(window);
            restores
        };
        let focus = |window| {
            focused.push(window);
            focuses
        };
        assert_eq!(activate(activation_window(windows, 0).unwrap(), restore, focus), restores && focuses);
        (restored, focused)
    }

    fn with_hidden_window<T>(class_name: &'static str, title: &'static str, read: impl FnOnce(u64) -> T) -> T {
        let (opened, windows) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        let owner = thread::spawn(move || {
            let window = WindowMain::new(WindowMainOpts {
                class_name,
                title,
                style: co::WS::POPUP,
                ex_style: co::WS_EX::TOOLWINDOW,
                size: (300, 200),
                ..Default::default()
            });
            let created = window.clone();
            window.on().wm_create(move |_| {
                opened.send(handle(created.hwnd())).unwrap();
                _ = released.recv();
                PostQuitMessage(0);
                Ok(0)
            });
            window.run_main(Some(co::SW::HIDE)).unwrap();
        });
        let found = read(windows.recv().unwrap());
        drop(release);
        owner.join().unwrap();
        found
    }

    #[test]
    fn missing_invalid_and_inaccessible_processes_stay_missing() {
        let own = loom_process_find(process::id());
        assert!(own.started > 0 && own.process == process::id() && own.window == 0);
        assert_eq!(own, loom_process_find(process::id()));
        for missing in [0, u32::MAX] {
            let missing = loom_process_find(missing);
            assert_eq!(missing, LoomProcess::default());
            assert!(!loom_process_running(missing) && !loom_process_can_activate(missing));
        }
    }

    #[test]
    fn a_reused_number_does_not_replace_the_program() {
        let own = loom_process_find(process::id());
        let earlier = LoomProcess { started: own.started - 1, ..own };
        assert!(loom_process_running(own) && !loom_process_running(earlier));
        assert!(program_name(own).is_some());
        assert_eq!((program_name(earlier), program_app(earlier)), (None, None));
        assert!(!loom_process_can_activate(earlier));
        loom_process_activate(earlier);
    }

    #[test]
    fn activation_skips_windows_that_cannot_take_focus() {
        let windows = [
            ProcessWindow { enabled: false, ..window(1) },
            ProcessWindow { visible: false, ..window(2) },
            ProcessWindow { cloaked: true, ..window(3) },
            ProcessWindow { tool: true, ..window(4) },
            ProcessWindow { top_level: false, ..window(5) },
            window(0),
            ProcessWindow { process: 0, ..window(6) },
            window(7),
        ];
        assert_eq!(activated(&windows, true, true), (vec![], vec![7]));
        assert!(activation_window(&windows[..7], 1).is_none());
    }

    #[test]
    fn activation_prefers_a_visible_window_then_the_last_active_one() {
        let hidden = ProcessWindow { minimized: true, last_active: true, ..window(1) };
        let windows = [hidden, window(2), ProcessWindow { last_active: true, ..window(3) }, ProcessWindow { last_active: true, ..window(4) }];
        let chosen = |windows: &[ProcessWindow], front| activation_window(windows, front).map(|window| window.handle);
        assert_eq!(chosen(&windows, 0), Some(3));
        assert_eq!((chosen(&windows, 2), chosen(&windows, 1), chosen(&windows, 9)), (Some(2), Some(3), Some(3)));
        assert_eq!((chosen(&windows[..2], 0), chosen(&windows[..1], 0)), (Some(2), Some(1)));
        assert_eq!(chosen(&[ProcessWindow { minimized: true, ..window(5) }, hidden], 0), Some(1));
    }

    #[test]
    fn a_minimized_window_is_restored_before_focus() {
        let windows = [ProcessWindow { minimized: true, ..window(4) }];
        assert_eq!(activated(&windows, true, true), (vec![4], vec![4]));
        assert_eq!(activated(&windows, false, true), (vec![4], vec![]));
    }

    #[test]
    fn denied_focus_does_not_try_another_window() {
        let windows = [ProcessWindow { last_active: true, ..window(2) }, window(3)];
        assert_eq!(activated(&windows, true, false), (vec![], vec![2]));
    }

    #[test]
    fn kernel_and_user_time_become_seconds() {
        let time = |high, low| FILETIME { dwHighDateTime: high, dwLowDateTime: low };
        assert_eq!(seconds(&time(0, 15_000_000), &time(0, 5_000_000)), 2.0);
        assert_eq!(seconds(&time(1, 0), &time(0, 0)), 429.496_729_6);
        let (first, later) = (loom_process_usage(), loom_process_usage());
        assert!(first.timed && first.measured && first.memory > 0);
        assert!(later.seconds >= first.seconds);
    }

    #[test]
    fn a_process_that_windows_does_not_measure_has_no_time_or_memory() {
        let unknown = usage(&HPROCESS::NULL);
        assert!(!unknown.timed && !unknown.measured);
        assert_eq!((unknown.seconds, unknown.memory), (0.0, 0));
    }

    #[test]
    fn programs_in_one_frame_host_keep_their_own_names() {
        let own = loom_process_find(process::id());
        let named = |window| program_name(LoomProcess { window, ..own });
        let (mail, photos) = with_hidden_window(FRAME, "Mail", |mail| with_hidden_window(FRAME, "Photos", |photos| (named(mail), named(photos))));
        assert_eq!((mail.as_deref(), photos.as_deref()), (Some("Mail"), Some("Photos")));
        assert!(named(0).is_some_and(|host| host != "Mail" && host != "Photos"));
        assert_eq!(program_app(own), None);
    }

    #[test]
    fn a_program_is_named_by_its_description_or_its_file() {
        let own = open(process::id()).and_then(|process| name(&process)).unwrap();
        assert_eq!(own, std::env::current_exe().unwrap().file_stem().unwrap().to_string_lossy());
        let shell = std::env::var("ComSpec").unwrap();
        assert!(description(&shell).is_some_and(|name| !name.contains('\0') && !name.eq_ignore_ascii_case("cmd")));
        assert_eq!(description("C:\\loom-missing.exe"), None);
    }

    #[test]
    fn a_missing_window_is_neither_restored_nor_focused() {
        for missing in [0, u64::MAX] {
            assert!(!restore(missing) && !focus(missing));
            assert_eq!(frame_title(missing), None);
            assert!(find(missing).is_none());
        }
    }

    #[test]
    fn only_a_window_that_can_be_seen_is_on_a_screen() {
        let bounds = Rect { start: [2120, 200], end: [3720, 1400] };
        let seen = ProcessWindow { bounds, ..window(1) };
        let shown = |window: ProcessWindow| on_screen(&window, |rect| (rect == bounds).then_some([2020., 380., 800., 600.]));
        let expected = LoomScreenWindow { x: 2020., y: 380., width: 800., height: 600., process: 42, layer: 0 };
        assert_eq!(shown(seen), Some(expected));
        assert_eq!(shown(ProcessWindow { enabled: false, last_active: false, owned: true, ..seen }), Some(expected));
        for floating in [ProcessWindow { topmost: true, ..seen }, ProcessWindow { tool: true, ..seen }] {
            assert_eq!(shown(floating), Some(LoomScreenWindow { layer: 3, ..expected }));
        }
        let unseen = [
            ProcessWindow { visible: false, ..seen },
            ProcessWindow { cloaked: true, ..seen },
            ProcessWindow { minimized: true, ..seen },
            ProcessWindow { top_level: false, ..seen },
            ProcessWindow { process: 0, ..seen },
            ProcessWindow { process: u32::MAX, ..seen },
            ProcessWindow { bounds: Rect { start: [2121, 200], ..bounds }, ..seen },
        ];
        assert!(unseen.into_iter().all(|window| shown(window).is_none()));
    }

    #[test]
    fn missing_windows_are_not_described_and_empty_texts_are_missing() {
        extern "C" fn found(window: LoomScreenWindow, _: Option<char_p::Raw>, _: Option<char_p::Raw>) {
            panic!("{window:?}");
        }
        for missing in [0, u64::MAX] {
            loom_process_screen_window(missing, found);
        }
        assert!(written(None).is_none() && written(Some(String::new())).is_none());
        assert_eq!(written(Some("Новое окно 👋".into())).unwrap().as_ref().to_str(), "Новое окно 👋");
    }

    #[test]
    fn a_window_that_hangs_is_described_at_once() {
        let (window, found, texts) = with_hidden_window("", "Loom 👋", |window| {
            let texts = (loom_win32_shell::window_title(window), loom_win32_shell::window_app(window).unwrap());
            (window, describe(&find(window).unwrap()), texts)
        });
        assert_eq!((found.handle, found.process), (window, process::id()));
        assert!(found.top_level && found.tool && !found.visible && !found.topmost);
        assert_eq!(texts, ("Loom 👋".into(), String::new()));
        assert!(find(window).is_none());
        assert_eq!(loom_win32_shell::window_title(window), "");
    }

    #[test]
    fn only_packaged_programs_have_an_app_id() {
        let app = |id| open(id).and_then(|process| loom_win32_shell::process_app(process.ptr() as u64));
        let mut running = HPROCESSLIST::CreateToolhelp32Snapshot(co::TH32CS::SNAPPROCESS, None).unwrap();
        let packaged: Vec<_> = running.iter_processes().filter_map(|entry| app(entry.unwrap().th32ProcessID)).collect();
        assert!(packaged.iter().all(|id| id.contains('!')));
        assert_eq!(app(process::id()), None);
    }

    #[test]
    fn listed_windows_belong_to_the_process() {
        let all = list(|_| true, describe);
        let owner = all.first().map_or(0, |window| window.process);
        let owned = list(|window| window.GetWindowThreadProcessId().1 == owner, describe);
        assert!(owned.iter().all(|window| window.process == owner && window.top_level && window.handle != 0));
    }

    #[test]
    fn a_visible_window_is_listed_with_its_class_owner_and_style() {
        let (opened, windows) = mpsc::channel();
        let owner = thread::spawn(move || {
            let window = WindowMain::new(WindowMainOpts {
                class_name: "LoomListedWindow",
                title: "Loom listed",
                style: co::WS::POPUP,
                ex_style: co::WS_EX::NOACTIVATE | co::WS_EX::APPWINDOW,
                size: (300, 200),
                ..Default::default()
            });
            let (created, disabled) = (window.clone(), window.clone());
            window.on().wm_create(move |_| {
                let place = co::SWP::NOSIZE | co::SWP::NOACTIVATE;
                created.hwnd().SetWindowPos(HwndPlace::None, POINT::with(-4000, -4000), SIZE::with(0, 0), place)?;
                opened.send(handle(created.hwnd())).unwrap();
                Ok(0)
            });
            window.on().wm_enable(move |_| Ok(disabled.hwnd().DestroyWindow()?));
            window.run_main(Some(co::SW::SHOWNOACTIVATE)).unwrap();
        });
        let window = windows.recv().unwrap();
        let found = find(window).unwrap();
        found.ShowWindow(co::SW::SHOWNOACTIVATE);
        let shown = found.IsWindowVisible();
        let described = visible().into_iter().find(|(described, _)| described.handle == window);
        let front = LoomProcess { window, ..loom_process_find(process::id()) };
        let (able, name) = (loom_process_can_activate(front), program_name(front));
        found.ShowWindow(co::SW::SHOWMINNOACTIVE);
        let minimized = describe(&found).minimized && restore(window);
        let begun = Instant::now();
        while found.IsIconic() && begun.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(5));
        }
        let restored = minimized && !found.IsIconic();
        found.EnableWindow(false);
        owner.join().unwrap();
        if !shown {
            println!("skipped: a window is never visible without a visible desktop");
            return;
        }
        let (described, class) = described.unwrap();
        assert!(described.visible && !described.owned && described.app);
        assert!(described.enabled && described.top_level && described.last_active);
        assert!(!described.tool && !described.minimized && !described.cloaked);
        assert_eq!(owner_name(&described), name);
        assert_eq!(class, "LoomListedWindow");
        assert!(able && restored);
        assert_eq!(name, open(process::id()).and_then(|process| super::name(&process)));
    }
}
