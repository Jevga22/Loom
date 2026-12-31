use super::{
    arrangement::{Arrangement, Rect},
    displays,
    processes::{self, ProcessWindow},
};
use loom_win32_shell::{screen_share::answers, window_title};
use safer_ffi::prelude::*;
use std::process;

pub(super) const ANSWER: u32 = 50;
const UNSHARED: [&str; 3] = ["", "Progman", "Button"];

#[derive_ReprC]
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoomScreenShareKind {
    Screen,
    Window,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoomScreenShareSource {
    number: i64,
    kind: LoomScreenShareKind,
    width: u32,
    height: u32,
}

type Titled = (LoomScreenShareSource, String);

impl LoomScreenShareSource {
    fn new(kind: LoomScreenShareKind, number: i64, bounds: Rect) -> Self {
        let [width, height] = bounds.sides().map(|side| side as u32);
        Self { number, kind, width, height }
    }
}

fn screens(arrangement: &Arrangement) -> Vec<Titled> {
    let numbered = arrangement.placed().filter_map(|(monitor, _)| Some((monitor.device?, monitor.bounds)));
    let screens: Vec<_> = numbered.map(|(device, bounds)| LoomScreenShareSource::new(LoomScreenShareKind::Screen, device as i64, bounds)).collect();
    let is_alone = screens.len() == 1;
    let title = |place| if is_alone { "Screen".to_owned() } else { format!("Screen {place}") };
    screens.into_iter().zip(1..).map(|(screen, place)| (screen, title(place))).collect()
}

fn is_offered(window: &ProcessWindow, class: &str, own: u32) -> bool {
    let is_shown = window.visible && window.top_level && !window.minimized && !window.cloaked && window.bounds.area() > 0.;
    let is_on_the_taskbar = window.app || !(window.owned || window.tool);
    window.handle != 0 && ![0, own].contains(&window.process) && is_shown && is_on_the_taskbar && !UNSHARED.contains(&class)
}

fn windows(windows: Vec<(ProcessWindow, String)>, own: u32, answers: impl Fn(u64, u32) -> bool, title: impl Fn(u64) -> String) -> Vec<Titled> {
    let offered = windows.into_iter().filter(|(window, class)| is_offered(window, class, own) && answers(window.handle, ANSWER));
    let titled = offered.map(|(window, _)| {
        let source = LoomScreenShareSource::new(LoomScreenShareKind::Window, window.handle as i64, window.bounds);
        (source, title(window.handle))
    });
    titled.filter(|(_, title)| !title.trim().is_empty()).collect()
}

fn sources() -> impl Iterator<Item = Titled> {
    displays::arranged(screens).into_iter().chain(windows(processes::visible(), process::id(), answers, window_title))
}

#[ffi_export]
pub fn loom_screen_share_list(found: extern "C" fn(LoomScreenShareSource, char_p::Raw)) {
    for (source, title) in sources() {
        if let Ok(title) = char_p::Box::try_from(title) {
            found(source, title.as_ref().into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::arrangement::Monitor;
    use super::*;
    use std::cell::RefCell;

    const OWN: u32 = 1;

    fn rect([x, y, width, height]: [i32; 4]) -> Rect {
        Rect { start: [x, y], end: [x + width, y + height] }
    }

    fn monitor(path: &str, device: Option<usize>, bounds: [i32; 4]) -> Monitor {
        Monitor { path: path.into(), device, bounds: rect(bounds), work: rect(bounds), dpi: 96, ..Default::default() }
    }

    fn screen(number: i64, title: &str, width: u32, height: u32) -> Titled {
        (LoomScreenShareSource { number, kind: LoomScreenShareKind::Screen, width, height }, title.into())
    }

    fn listed(monitors: Vec<Monitor>) -> Vec<Titled> {
        screens(&Arrangement::new(monitors))
    }

    fn window(handle: u64) -> ProcessWindow {
        ProcessWindow { handle, process: 2, bounds: rect([-100, 50, 800, 600]), visible: true, top_level: true, ..Default::default() }
    }

    fn source(number: i64, title: &str, width: u32, height: u32) -> Titled {
        (LoomScreenShareSource { number, kind: LoomScreenShareKind::Window, width, height }, title.into())
    }

    #[test]
    fn screens_keep_the_number_of_their_device_when_others_are_off() {
        let devices = vec![
            monitor("b", Some(0), [1920, 0, 1920, 1080]),
            Monitor { primary: true, ..monitor("a", Some(2), [0, 0, 2560, 1440]) },
            monitor("c", Some(5), [-1920, 0, 1920, 1080]),
        ];
        assert_eq!(listed(devices), [screen(2, "Screen 1", 2560, 1440), screen(5, "Screen 2", 1920, 1080), screen(0, "Screen 3", 1920, 1080)]);
        let main = monitor("a", Some(1), [0, 0, 1920, 1080]);
        for unseen in [monitor("empty", Some(0), [0, 0, 0, 1080]), monitor("WinDisc", None, [1920, 0, 1920, 1080])] {
            assert_eq!(listed(vec![unseen.clone(), main.clone()]), [screen(1, "Screen", 1920, 1080)]);
            assert!(listed(vec![unseen]).is_empty());
        }
    }

    #[test]
    fn screens_come_in_the_order_of_the_system_list() {
        let monitors = vec![
            monitor("d", Some(0), [3840, 0, 1800, 1080]),
            monitor("c", Some(1), [1920, 0, 1920, 1080]),
            Monitor { primary: true, ..monitor("a", Some(2), [0, 0, 1000, 1080]) },
            monitor("b", Some(3), [-1280, 0, 1280, 1080]),
        ];
        let arrangement = Arrangement::new(monitors);
        let offered = screens(&arrangement);
        assert_eq!(offered.iter().map(|(screen, _)| screen.number).collect::<Vec<_>>(), [2, 3, 1, 0]);
        let widths: Vec<_> = offered.iter().map(|(screen, _)| f64::from(screen.width)).collect();
        assert_eq!(widths, arrangement.screens(None).iter().map(|screen| screen.width).collect::<Vec<_>>());
    }

    #[test]
    fn every_listed_window_is_one_a_call_can_capture() {
        let mut count = 0;
        for flags in 0..1_u32 << 8 {
            let has = |bit: u32| flags & 1 << bit != 0;
            let window = ProcessWindow {
                process: if has(0) { OWN } else { 2 },
                visible: !has(1),
                cloaked: has(2),
                tool: has(3),
                minimized: has(4),
                owned: has(5),
                app: has(6),
                ..window(7)
            };
            let does_answer = !has(7);
            let is_capturable = window.visible && !window.minimized && !window.cloaked && (!window.owned || window.app) && does_answer;
            for (class, title) in [("Notepad", "Notes"), ("Progman", "Notes"), ("Button", "Notes"), ("", "Notes"), ("Notepad", ""), ("Notepad", " \t")] {
                let found = windows(vec![(window, class.into())], OWN, |_, _| does_answer, |_| title.into());
                if !found.is_empty() {
                    assert!(is_capturable && !title.is_empty() && !["", "Progman", "Button"].contains(&class), "{window:?} {class}");
                    assert_eq!(found, [source(7, title, 800, 600)]);
                    count += 1;
                }
            }
        }
        assert_eq!(count, 5);
    }

    #[test]
    fn only_windows_of_the_taskbar_are_listed() {
        let is_listed = |window: ProcessWindow| is_offered(&window, "Notepad", OWN);
        assert!(is_listed(window(7)));
        for asking in [ProcessWindow { owned: true, ..window(7) }, ProcessWindow { tool: true, ..window(7) }] {
            assert!(!is_listed(asking) && is_listed(ProcessWindow { app: true, ..asking }));
        }
        let unlisted = [
            window(0),
            ProcessWindow { process: 0, ..window(7) },
            ProcessWindow { process: OWN, ..window(7) },
            ProcessWindow { top_level: false, ..window(7) },
            ProcessWindow { visible: false, ..window(7) },
            ProcessWindow { minimized: true, ..window(7) },
            ProcessWindow { cloaked: true, ..window(7) },
            ProcessWindow { bounds: rect([5, 5, 0, 95]), ..window(7) },
            ProcessWindow { bounds: rect([5, 5, 95, -1]), ..window(7) },
        ];
        assert!(unlisted.into_iter().all(|window| !is_listed(window) && !is_listed(ProcessWindow { app: true, ..window })));
        assert!(UNSHARED.iter().all(|class| !is_offered(&window(7), class, OWN)));
    }

    #[test]
    fn own_and_hidden_windows_are_never_asked() {
        let named = |window| vec![(window, "Notepad".to_owned())];
        for quiet in [ProcessWindow { process: OWN, ..window(3) }, ProcessWindow { visible: false, ..window(4) }] {
            assert!(windows(named(quiet), OWN, |_, _| panic!("asked"), |_| panic!("read")).is_empty());
        }
        assert!(windows(named(window(5)), OWN, |_, _| false, |_| panic!("read")).is_empty());
    }

    #[test]
    fn windows_come_from_front_to_back_and_are_asked_once() {
        let small = ProcessWindow { bounds: rect([0, 0, 400, 300]), ..window(10) };
        let front = [window(30), small, window(20), ProcessWindow { process: OWN, ..window(40) }, window(u64::MAX - 1)];
        let (asked, read) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
        let answers = |window: u64, limit: u32| {
            asked.borrow_mut().push((window, limit));
            window != 20
        };
        let title = |window: u64| {
            read.borrow_mut().push(window);
            format!("Window {window}")
        };
        let found = windows(front.map(|window| (window, "Notepad".to_owned())).into(), OWN, answers, title);
        let last = u64::MAX - 1;
        assert_eq!(found, [source(30, "Window 30", 800, 600), source(10, "Window 10", 400, 300), source(-2, &format!("Window {last}"), 800, 600)]);
        assert_eq!(asked.take(), [30, 10, 20, last].map(|window| (window, 50)));
        assert_eq!(read.take(), [30, 10, last]);
    }

    #[test]
    fn the_list_of_this_session_has_screens_first_and_no_window_of_this_program() {
        let sources: Vec<_> = sources().collect();
        assert!(sources.is_sorted_by_key(|(source, _)| source.kind == LoomScreenShareKind::Window));
        for (LoomScreenShareSource { number, kind, width, height }, title) in sources {
            let is_own = || processes::find(number as u64).is_some_and(|window| window.GetWindowThreadProcessId().1 == process::id());
            assert!(width > 0 && height > 0 && !title.trim().is_empty());
            assert!(kind == LoomScreenShareKind::Screen || !is_own());
        }
    }
}
