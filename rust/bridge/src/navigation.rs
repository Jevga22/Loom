use crate::scroll::ControlRect;
use loom_motion::pages::{PageMetrics, StageGeometry, SwipePhase, SwipeTracker};
#[repr(C)]
pub struct Stage {
    width: f64,
    exit_x: f64,
    leading: f64,
    trailing: f64,
    depth: f64,
}
impl From<Stage> for StageGeometry {
    fn from(s: Stage) -> Self {
        Self {
            width: s.width,
            exit_x: s.exit_x,
            leading: s.leading,
            trailing: s.trailing,
            depth: s.depth,
        }
    }
}
#[repr(C)]
pub struct Route {
    keep: f64,
    inset: f64,
    full: bool,
}
impl From<Route> for PageMetrics {
    fn from(r: Route) -> Self {
        Self {
            keep_left: r.keep,
            inset_left: r.inset,
            full_slide: r.full,
            ..Self::default()
        }
    }
}

fn optional(n: f64) -> Option<f64> {
    (!n.is_nan()).then_some(n)
}
pub use loom_runtime::layout::request::center;

use loom_motion::pages::{Direction, Scroll};

#[repr(C)]
#[derive(Default)]
pub struct Stack {
    replace: bool,
    animate: bool,
    abort: bool,
    remove: bool,
}

pub fn change(
    attached: bool,
    motion: bool,
    push: bool,
    swiping: bool,
    remove: bool,
    inset: f64,
) -> Stack {
    let animate = attached && motion;
    Stack {
        animate,
        abort: attached && (!animate || (push && swiping)),
        remove: remove || inset > 0.,
        ..Default::default()
    }
}

pub fn target(
    close: bool,
    empty: bool,
    index: isize,
    specified: bool,
    depth: isize,
    locked: bool,
    at_root: bool,
) -> isize {
    let valid = depth > 1 && specified;
    let root = if close {
        depth > 1 && !locked
    } else if empty {
        !at_root
    } else {
        valid && index < 0 && !at_root
    };
    if root {
        -2
    } else if valid && index >= 0 && index < depth {
        index
    } else {
        -1
    }
}

#[repr(C)]
#[derive(Default)]
pub struct KeyRoute {
    consumes: bool,
    forwards: bool,
    pops: bool,
}

pub fn key_route(locked: bool, covered: bool, depth: isize) -> KeyRoute {
    KeyRoute {
        consumes: locked,
        forwards: !locked && covered,
        pops: depth > 1,
    }
}

#[repr(C)]
#[derive(Default)]
pub struct PageFrame {
    rect: ControlRect,
    offset: f64,
    keep: f64,
}

#[repr(C)]
pub struct Layout {
    width: f64,
    height: f64,
    host: f64,
    inset: f64,
    overflow: f64,
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    requested: f64,
    reserve: f64,
    bar: f64,
    behind: bool,
    absorbs: bool,
    full: bool,
    resize: bool,
    show: bool,
    swipe: bool,
    update: bool,
    tied: bool,
}

impl Layout {
    pub fn frame(self) -> PageFrame {
        let inset = if self.behind {
            0.
        } else {
            self.inset + if self.absorbs { self.overflow } else { 0. }
        };
        let offset = if self.behind {
            self.inset + self.overflow
        } else if self.absorbs {
            0.
        } else {
            self.overflow
        };
        let split = self.show || self.resize;
        let keep = if split && self.width != self.requested {
            self.requested
        } else {
            0.
        };
        let x = if self.swipe && self.full {
            -self.host
        } else {
            keep
        };
        let reserve = if (split || self.update)
            && (if self.resize { self.width } else { self.host }) != self.requested
        {
            self.reserve
        } else {
            0.
        };
        let y = inset + self.top;
        let rect = if self.tied {
            ControlRect {
                x: 0.,
                y: self.inset + self.bar,
                width: self.width,
                height: self.height - self.inset - self.bar,
            }
        } else {
            ControlRect {
                x: x + self.left,
                y: y + reserve,
                width: (self.width - keep - self.left - self.right).max(0.),
                height: (self.height - y - self.bottom - if self.resize { 0. } else { reserve })
                    .max(0.),
            }
        };
        PageFrame { rect, offset, keep }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Columns {
    leading: f64,
    trailing: f64,
    header_x: f64,
    width: f64,
}

pub fn columns(
    width: f64,
    leading: f64,
    trailing: f64,
    stake: f64,
    rtl: bool,
    own: f64,
    host: f64,
    reserved: bool,
    hosted: bool,
) -> Columns {
    let keep = if width == stake { 0. } else { stake };
    let left = if !rtl || reserved || !hosted {
        leading
    } else {
        (leading - (host - trailing).max(0.)).max(0.)
    };
    let right = if rtl {
        trailing
    } else if reserved {
        own
    } else if hosted {
        0.
    } else {
        trailing
    };
    Columns {
        leading: left,
        trailing: right,
        header_x: leading + if rtl { 0. } else { keep },
        width: (width - keep - leading - trailing).max(0.),
    }
}

pub fn initial(bounds: ControlRect, left: f64, top: f64) -> ControlRect {
    ControlRect {
        x: bounds.x + left,
        y: bounds.y + top,
        width: (bounds.width - 2. * left).max(0.),
        height: (bounds.height - 2. * top).max(0.),
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SwipeUpdate {
    distance: f64,
    velocity: f64,
    time: f64,
    finger: f64,
    phase: u8,
    back: bool,
    moved: bool,
    starts: bool,
}

impl SwipeUpdate {
    fn of(tracker: SwipeTracker, time: f64) -> Self {
        Self {
            distance: tracker.distance,
            velocity: tracker.velocity,
            time,
            phase: write_phase(tracker.phase),
            back: tracker.direction == Direction::Back,
            moved: tracker.moved(),
            ..Self::default()
        }
    }

    fn tracker(self) -> SwipeTracker {
        let mut tracker = SwipeTracker::new(if self.back { 1. } else { -1. }, self.time);
        tracker.phase = read_phase(self.phase);
        tracker.velocity = self.velocity;
        tracker.distance = self.distance;
        tracker
    }
}

pub fn advance(
    swipe: SwipeUpdate,
    event: u64,
    x: f64,
    y: f64,
    time: f64,
    inverted: bool,
    rtl: bool,
    width: f64,
    flings: bool,
) -> SwipeUpdate {
    let input = Scroll {
        phase: loom_motion::Phase(event),
        x,
        y,
        time,
    };
    if swipe.phase == 0 {
        let finger = SwipeTracker::finger_delta(x, inverted, rtl);
        return SwipeUpdate {
            finger,
            starts: SwipeTracker::begin(input, inverted, rtl).is_some(),
            ..SwipeUpdate::of(SwipeTracker::new(finger, time), time)
        };
    }
    let next = swipe.tracker().advanced(
        (event != u64::MAX).then_some(input),
        inverted,
        rtl,
        width,
        flings,
    );
    next.map_or_else(SwipeUpdate::default, |tracker| {
        let answer = SwipeUpdate::of(tracker, time);
        if answer.phase <= 2 { answer } else { SwipeUpdate { time: swipe.time, ..answer } }
    })
}

#[cfg(test)]
mod motion_tests;
#[cfg(test)]
pub(super) mod replay;

use loom_motion::pages;
pub fn frame_step(current: ControlRect, target: ControlRect, animated: bool, layer: bool) -> u8 {
    match pages::frame_step(current.menu_rect(), target.menu_rect(), animated, layer) {
        pages::Step::Keep => 0,
        pages::Step::Place => 1,
        pages::Step::Animate => 2,
    }
}

pub fn frame_change(y: f64, shown: ControlRect, placed_y: f64, placed: ControlRect) -> u8 {
    let (slide, grow) = pages::frame_change(y, shown.menu_rect(), placed_y, placed.menu_rect());
    u8::from(slide.is_some()) | (u8::from(grow.is_some()) << 1)
}

#[repr(C)]
#[derive(Default)]
pub struct Header {
    reserved: f64,
    bottom: f64,
    top: f64,
    overflow: f64,
    returns: bool,
}
pub fn header(reserved: f64, bottom: f64, height: f64, real: f64, returns: bool) -> Header {
    let mut rows = pages::HeaderRows::default();
    rows.add(reserved, bottom);
    let top = rows.add(height, real);
    Header {
        reserved: reserved + height,
        bottom: top + real,
        top,
        overflow: rows.overflow(),
        returns,
    }
}

fn read_phase(phase: u8) -> SwipePhase {
    match phase {
        1 => SwipePhase::Began,
        2 => SwipePhase::Changed,
        3 => SwipePhase::Committed,
        _ => SwipePhase::Cancelled,
    }
}

fn write_phase(phase: SwipePhase) -> u8 {
    match phase {
        SwipePhase::Began => 1,
        SwipePhase::Changed => 2,
        SwipePhase::Committed => 3,
        SwipePhase::Cancelled => 4,
    }
}

pub fn settle(swipe: SwipeUpdate, distance: f64) -> f64 {
    let mut tracker = swipe.tracker();
    tracker.settle(distance);
    tracker.distance
}

#[cfg(test)]
mod swipe_update_tests {
    use super::*;
    use loom_motion::Phase;

    fn event(swipe: SwipeUpdate, phase: Phase, delta: f64, time: f64) -> SwipeUpdate {
        advance(swipe, phase.0, delta, 0., time, true, false, 0., false)
    }

    fn start(delta: f64, time: f64) -> SwipeUpdate {
        event(SwipeUpdate::default(), Phase::BEGAN, delta, time)
    }

    #[test]
    fn the_first_move_starts_at_zero_and_later_moves_accumulate_toward_the_direction() {
        let back = start(4., 0.);
        assert!(back.back);
        assert!(!back.moved);
        let back = event(back, Phase::CHANGED, 4., 0.01);
        assert!(back.moved);
        assert_eq!(back.phase, 2);
        assert_eq!(back.distance, 0.);
        let back = event(event(back, Phase::CHANGED, 30., 0.02), Phase::CHANGED, -10., 0.03);
        assert_eq!(back.distance, 20.);
        let forward = start(-4., 0.);
        assert!(!forward.back);
        let forward = event(event(forward, Phase::CHANGED, -4., 0.01), Phase::CHANGED, -30., 0.02);
        assert_eq!(forward.distance, 30.);
        assert_eq!(settle(forward, 12.), 12.);
    }

    #[test]
    fn a_fresh_event_reads_the_finger_and_says_whether_it_starts_a_swipe() {
        let fresh = |phase: Phase, x, y, rtl| {
            advance(SwipeUpdate::default(), phase.0, x, y, 3., true, rtl, 0., false)
        };
        assert!(fresh(Phase::BEGAN, 5., 0., false).starts);
        assert!(!fresh(Phase::BEGAN, 5., 1., false).starts);
        assert!(!fresh(Phase::CHANGED, 5., 0., false).starts);
        assert_eq!(fresh(Phase::BEGAN, 5., 1., true).finger, -5.);
        let still = fresh(Phase::BEGAN, 0., 0., false);
        assert!(!still.starts && !still.back && !still.moved);
        assert_eq!((still.phase, still.time), (1, 3.));
    }

    #[test]
    fn a_finished_swipe_keeps_its_travel_and_the_time_of_its_last_move() {
        let moved = event(event(start(5., 0.), Phase::CHANGED, 5., 0.01), Phase::CHANGED, 140., 0.02);
        let ended = advance(moved, Phase::ENDED.0, 0., 0., 0.03, true, false, 400., true);
        assert_eq!((ended.phase, ended.distance, ended.time), (3, 140., 0.02));
        let aborted = advance(ended, u64::MAX, 0., 0., 0., true, false, 0., false);
        assert_eq!((aborted.phase, aborted.distance, aborted.time), (4, 140., 0.02));
        let after = event(aborted, Phase::CHANGED, 60., 0.04);
        assert_eq!((after.phase, after.distance, after.time), (4, 140., 0.02));
        assert_eq!(settle(after, 10.), 140.);
    }
}

pub fn navigate(back: bool, phase: u8, previous: u8, answer: bool) -> u8 {
    const MOVING: u8 = 1;
    const COVERED: u8 = 2;
    const CLAIMED: u8 = 3;
    const ANNOUNCE: u8 = 4;
    const AVAILABLE: u8 = 5;
    const BEGIN: u8 = 6;
    const TRACK: u8 = 7;
    const UNLOCK: u8 = 8;
    const RETURN: u8 = 9;
    const OPEN: u8 = 10;
    const ABORT: u8 = 11;
    const SETTLE: u8 = 12;
    use SwipePhase::*;
    if !back {
        return 0;
    }
    match (read_phase(phase), previous, answer) {
        (Began, 0, _) => MOVING,
        (_, 0, _) => ANNOUNCE,
        (Began, MOVING, false) => COVERED,
        (Began, COVERED, false) => CLAIMED,
        (Began, CLAIMED, false) => ANNOUNCE,
        (Began, ANNOUNCE, _) => AVAILABLE,
        (Began, AVAILABLE, true) => BEGIN,
        (Changed, ANNOUNCE, _) => TRACK,
        (Committed, ANNOUNCE, _) => UNLOCK,
        (Committed, UNLOCK, _) => COVERED,
        (Committed, COVERED, false) => RETURN,
        (Committed, COVERED | RETURN, _) => OPEN,
        (Committed, OPEN, true) => ABORT,
        (Cancelled, ANNOUNCE, _) => SETTLE,
        _ => 0,
    }
}

#[test]
fn swipe_queries_observe_the_stage_after_callbacks() {
    let steps = |phase, positive: &[u8]| {
        let mut seen = vec![];
        let mut step = 0;
        loop {
            step = navigate(true, phase, step, positive.contains(&step));
            if step == 0 {
                break;
            }
            seen.push(step);
            assert!(seen.len() < 8);
        }
        seen
    };
    assert_eq!(navigate(false, 1, 0, false), 0);
    assert_eq!(steps(1, &[1]), [1]);
    assert_eq!(steps(1, &[3]), [1, 2, 3]);
    assert_eq!(steps(1, &[5]), [1, 2, 3, 4, 5, 6]);
    assert_eq!(steps(2, &[]), [4, 7]);
    assert_eq!(steps(3, &[2, 10]), [4, 8, 2, 10, 11]);
    assert_eq!(steps(3, &[]), [4, 8, 2, 9, 10]);
    assert_eq!(steps(4, &[]), [4, 12]);
}

pub fn pending(minimal: bool, same: bool, matching: bool, waiting: bool, answer: u8) -> u8 {
    if !matching || minimal && !same {
        return 0;
    }
    if !minimal {
        return 1;
    }
    match answer {
        0 => 2,
        1 if !waiting => 3,
        4 => 4,
        _ => 5,
    }
}

#[test]
fn pending_reveals_do_not_retry_missing_rows_or_confuse_replacements() {
    assert_eq!(pending(false, false, true, false, 0), 1);
    assert_eq!(pending(true, false, true, false, 0), 0);
    assert_eq!(pending(true, true, true, false, 0), 2);
    assert_eq!(pending(true, true, true, false, 1), 3);
    assert_eq!(pending(true, true, true, true, 1), 5);
    assert_eq!(pending(true, true, true, true, 4), 4);
}

#[test]
fn a_locked_route_consumes_and_an_index_below_the_depth_is_a_screen() {
    let locked = key_route(true, true, 2);
    assert!(locked.consumes);
    assert!(!locked.forwards);
    assert_eq!(target(false, false, 1, true, 3, false, false), 1);
}
