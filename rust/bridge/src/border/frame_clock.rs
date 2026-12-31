mod menu_panel;
mod navigation;
mod stack;
mod text_path;

use super::{Number, guard, lend, lend_mut, lend_written};
use loom_animation_clock::{
    self as clock, display, FramePacer, Kind, Preset, RatePreference, ResidualMotion, Timing,
};
use loom_motion::{Rect, modal};

impl Number for FramePacer {}
impl Number for display::Window {}
impl Number for display::Link {}

#[repr(C)]
#[derive(Default)]
struct RateChoice {
    minimum: f32,
    maximum: f32,
    preferred: f32,
    valid: bool,
}

impl From<Option<RatePreference>> for RateChoice {
    fn from(choice: Option<RatePreference>) -> Self {
        choice.map_or_else(Self::default, |r| Self { minimum: r.minimum, maximum: r.maximum, preferred: r.preferred, valid: true })
    }
}

#[repr(C)]
#[derive(Default)]
struct Schedule {
    choice: RateChoice,
    timer: f64,
    divisor: i64,
    native_rate: f32,
    pace: bool,
    shared: f64,
}

#[repr(C)]
#[derive(Default)]
struct SpringResponse {
    duration: f64,
    delay: f64,
    stiffness: f64,
    damping: f64,
}

control_calls! {
    fn loom_pacer_new() -> FramePacer = FramePacer::default(), FramePacer::default();
    fn loom_pacer_resume(state:*mut FramePacer, now:f64) -> () = (), {
        lend_written(state, 1, |states| {
            if let Some([pacer]) = states { pacer.resume(now) }
        });
    };
    fn loom_pacer_step(state:*mut FramePacer, timestamp:f64, period:f64, end:f64, work:f64, native_period:f64) -> bool = false,
        lend_written(state, 1, |states| {
            let Some([pacer]) = states else { return false };
            pacer.frame(timestamp, clock::clamped_frame_period(period), end, work, native_period)
        });
    fn loom_clock_commit(batching:bool, inside:bool, frame:bool, host:bool, delivery:bool, scheduled:bool, stepped:bool)
        -> loom_motion::scheduler::Commit = Default::default(),
        loom_motion::scheduler::Commit::plan(batching, inside, frame, host, delivery, scheduled, stepped);
    fn loom_clock_schedule(screen:f32, cap:f32, threshold:f32, automatic:bool, rate:f64, capped:bool, divisor:i64, fast:bool,
                           intervals:*const f64, count:usize, low_power:bool, scroll:bool) -> Schedule = Schedule::default(), {
        let top = clock::top_rate(cap, screen);
        let fixed = if automatic { None } else { clock::RateMode::Fixed(rate).divisor(f64::from(top)) };
        let (limit, shared) = lend(intervals, count, |values| {
            let intervals = values.unwrap_or_default();
            (clock::FrameClockRegistry::rate_limit(intervals.iter().copied()), display::rate(intervals, f64::from(screen)))
        });
        let native = scroll && fast && !low_power;
        let requested = clock::FrameClockRegistry::request(fast, limit, screen);
        let divisor = clock::divisor(screen, threshold, fixed, capped, if native { 1 } else { divisor });
        let rate = clock::paced_rate(divisor, top, requested);
        Schedule {
            choice: RatePreference::resolve(fast, rate, limit, screen, low_power).into(),
            timer: clock::desired_timer_rate(fast, screen, limit, rate),
            divisor: if rate.is_some() { divisor } else { 1 },
            native_rate: top,
            pace: clock::should_pace(automatic && !native, screen, threshold, requested, top),
            shared,
        }
    };
    fn loom_clock_window(state:*mut display::Window, links:*mut display::Link, count:usize, time:f64, refresh:f64, drawn:bool)
        -> display::Frame = display::Frame::default(),
        lend_written(state, 1, |states| lend_written(links, count, |links| match (states, links) {
            (Some([window]), Some(links)) => window.look(links, time, refresh, drawn),
            _ => display::Frame::default(),
        }));
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ResidualShift {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    starts: bool,
    moves: bool,
    changes_height: bool,
    changes_width: bool,
}

impl ResidualShift {
    fn of(motion: ResidualMotion, starts: bool) -> Self {
        Self {
            x: motion.x,
            y: motion.y,
            width: motion.width,
            height: motion.height,
            starts,
            moves: motion.moves(),
            changes_height: motion.changes_height(),
            changes_width: motion.changes_width(),
        }
    }

    fn folded(self, side: u8, first: f64, second: f64, left: f64) -> Self {
        let mut motion = ResidualMotion { x: self.x, y: self.y, width: self.width, height: self.height };
        match side {
            0 => motion.fold_offset((first, second), left),
            1 => motion.fold_height(first, left),
            2 => motion.fold_width(first, left),
            _ => {}
        }
        Self::of(motion, self.starts)
    }
}

control_calls! {
    fn loom_residual_motion(fx:f64, fy:f64, tx:f64, ty:f64, ow:f64, oh:f64, nw:f64, nh:f64) -> ResidualShift = ResidualShift::default(),
        ResidualMotion::new((fx, fy), (tx, ty), (ow, oh), (nw, nh)).map(|motion| ResidualShift::of(motion, true)).unwrap_or_default();
    fn loom_residual_fold(motion:ResidualShift, side:u8, first:f64, second:f64, left:f64) -> ResidualShift = motion,
        motion.folded(side, first, second, left);
    fn loom_residual_elapsed(begin:f64, now:f64) -> f64 = 0., ResidualMotion::elapsed(begin, now);
    fn loom_residual_disturbs(path:*const u8, length:usize) -> bool = false, lend(path, length, ResidualMotion::disturbs);
    fn loom_clock_spring(response:f64, bounce:f64, delay:f64) -> SpringResponse = SpringResponse::default(), {
        let timing = Timing::spring(response, bounce, delay);
        let Kind::Spring { stiffness, damping, .. } = timing.kind else { return SpringResponse::default() };
        SpringResponse { duration: timing.duration, delay: timing.delay, stiffness, damping }
    };
    fn loom_clock_settling(mass:f64, stiffness:f64, damping:f64) -> f64 = 0., Timing::settling(mass, stiffness, damping);
    fn loom_clock_settling_duration(mass:f64, stiffness:f64, damping:f64) -> f64 = 0.,
        Timing::settling_duration(mass, stiffness, damping);
    fn loom_clock_bezier(a:f64, b:f64, c:f64, d:f64, progress:f64) -> f64 = 0., clock::bezier(a, b, c, d, progress);
    fn loom_clock_residual(mass:f64, stiffness:f64, damping:f64, velocity:f64, time:f64) -> f64 = 0.,
        clock::residual_spring(mass, stiffness, damping, velocity, time);
    fn loom_clock_spring_progress(mass:f64, stiffness:f64, damping:f64, span:f64, duration:f64, time:f64) -> f64 = 0.,
        Timing::new(Kind::Spring { mass, stiffness, damping, spring_duration: span }, duration, 0.).progress(time);
    fn loom_clock_preset(preset:u8, duration:f64, time:f64) -> f64 = 0., {
        let kind = match preset {
            0 => Preset::Linear,
            1 => Preset::EaseIn,
            2 => Preset::EaseOut,
            3 => Preset::EaseInOut,
            _ => Preset::Default,
        };
        Timing::new(Kind::Timing(kind), duration, 0.).progress(time)
    };
}

use loom_motion::{Point, Size, modal::{Corners, Landing, ModalMorphFrame, ModalMorphPlayer, ModalMorphStyle, PlayerConfig}};
use std::sync::Mutex;

#[repr(C)]
struct Style {
    radius: f64,
    control_radius: f64,
    border: f64,
    alpha: f64,
    shadow: f64,
    corners: u8,
    has_control: bool,
}

impl From<Style> for ModalMorphStyle {
    fn from(s: Style) -> Self {
        Self {
            corner_radius: s.radius,
            control_corner_radius: s.control_radius,
            control_corners: Corners::mask(s.corners),
            border_width: s.border,
            background_alpha: Some(s.alpha),
            has_control: s.has_control,
            shadow_opacity: s.shadow,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Frame {
    fraction: f64,
    rect: Rect,
    radius: f64,
    radii: [f64; 4],
    shadow: f64,
    border: f64,
    background: f64,
    dim: f64,
    control_size: Size,
    control_opacity: f64,
    position: Point,
    content: Size,
    scale: f64,
    opacity: f64,
    offset: Point,
    landed: bool,
    valid: bool,
}

impl From<ModalMorphFrame> for Frame {
    fn from(f: ModalMorphFrame) -> Self {
        let r = f.radii;
        Self {
            fraction: f.fraction,
            rect: f.rect,
            radius: f.radius,
            radii: [r.bottom_left, r.bottom_right, r.top_right, r.top_left],
            shadow: f.shadow_opacity,
            border: f.border_width,
            background: f.background_opacity,
            dim: f.dim_opacity,
            control_size: f.control_size,
            control_opacity: f.control_opacity,
            position: f.content_position,
            content: f.content_size,
            scale: f.content_scale,
            opacity: f.content_opacity,
            offset: f.landing_offset.unwrap_or_default(),
            landed: f.landing_offset.is_some(),
            valid: true,
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct Ending {
    restore: bool,
    show: bool,
    remove: bool,
    outdated: bool,
}

impl From<Option<modal::Finish>> for Ending {
    fn from(finish: Option<modal::Finish>) -> Self {
        finish.map_or_else(Self::default, |f| Self { restore: true, show: f.shows_modal, remove: f.removes_bubble, outdated: false })
    }
}

use modal::order;

control_calls! {
    fn loom_modal_order(members:*mut order::Member, count:usize, changing:isize, closing:bool) -> order::Order = order::Order::NONE,
        super::lend_written(members, count, |members| members.map_or(order::Order::NONE, |members| order::order(members, changing, closing)));
}

impl Number for order::Member {}

#[repr(C)]
#[derive(Default)]
struct Track {
    duration: f64,
    count: usize,
    generation: u64,
}

impl Track {
    fn write(track: modal::Track<impl Iterator<Item = ModalMorphFrame>>, frames: *mut Frame, capacity: usize) -> Self {
        lend_mut(frames, capacity, |out| out.into_iter().flatten().zip(track.frames).for_each(|(out, frame)| *out = frame.into()));
        Self { duration: track.duration, count: track.count, generation: track.generation }
    }
}

#[repr(C)]
struct Start {
    answer: crate::LoomBridgeAnswer,
    track: Track,
}

#[repr(C)]
struct LandingPlace {
    frame: Rect,
    viewport: Rect,
    origin: Point,
    unit: Point,
    live: bool,
}

impl From<LandingPlace> for Option<Landing> {
    fn from(l: LandingPlace) -> Self {
        l.live.then(|| Landing { origin: l.origin, unit: l.unit, ..Landing::new(l.frame, l.viewport) })
    }
}

impl Number for Frame {}

#[repr(C)]
#[derive(Default)]
struct Tick {
    frame: Frame,
    finish: Ending,
    completed: bool,
}

fn player<T: Default>(id: u64, sample: impl FnOnce(&mut ModalMorphPlayer) -> T) -> T {
    crate::with(id, |p: &Mutex<ModalMorphPlayer>| {
        sample(&mut p.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }).unwrap_or_default()
}

control_calls! {
    fn loom_modal_displayed(bounds:Rect, layer:Size, anchor:Point, a:f64, b:f64, c:f64, d:f64, tx:f64, ty:f64) -> Rect = bounds,
        modal::displayed_bounds(bounds, layer, anchor, [a, b, c, d, tx, ty]);
    fn loom_modal_player(style:Style, control:Rect, modal:Rect, opening:bool, start:Rect, starting:bool, size:Size, anchor:Point, landing:LandingPlace, reduced:bool, keyframes:bool, scale:f64, frames:*mut Frame, capacity:usize) -> Start = Start { answer: crate::FAILED_ANSWER, track: Track::default() }, {
        let config = PlayerConfig { opening, control, modal, starting: starting.then_some(start), size, anchor, style: style.into(), landing: landing.into(), reduced, keyframes };
        let mut track = Track::default();
        let answer = crate::keep(|_| 0, || {
            let mut player = ModalMorphPlayer::new(config)?;
            track = player.track(scale, capacity).map(|first| Track::write(first, frames, capacity))?;
            Some(Mutex::new(player))
        });
        Start { answer, track }
    };
    fn loom_modal_redirect(id:u64, modal:Rect, size:Size, now:f64, scale:f64, shadow:f64, frames:*mut Frame, capacity:usize) -> Track = Track::default(), player(id, |p| {
        p.set_shadow_opacity(shadow);
        p.retarget(modal, size, now, scale, capacity).map(|next| Track::write(next, frames, capacity)).unwrap_or_default()
    });
    fn loom_modal_advance(id:u64, now:f64, shadow:f64) -> Tick = Tick::default(), player(id, |p| {
        p.set_shadow_opacity(shadow);
        let Some(tick) = p.advance(now) else { return Tick::default() };
        Tick { frame: tick.frame.into(), finish: tick.finish.into(), completed: tick.completed }
    });
    fn loom_modal_end(id:u64, generation:u64, cancelled:bool) -> Ending = Ending::default(), player(id, |p| {
        if cancelled {
            return p.cancel().into();
        }
        let (stop, finish) = p.end(generation);
        Ending { outdated: stop == modal::Stop::Outdated, ..finish.into() }
    });
}

#[derive(Default)]
#[repr(C)]
struct Capture {
    screen: Rect,
    width: isize,
    height: isize,
}

control_calls! {
    fn loom_modal_capture(rect:Rect,known:bool,height:f64,scale:f64) -> Capture = Capture::default(), {
        let screen = modal::cg_screen_rect(rect, known.then_some(height));
        let (width, height) = modal::snapshot_pixel_size(rect.size, scale).unwrap_or_default();
        Capture { screen, width: width as isize, height: height as isize }
    };
    fn loom_modal_blank(pixels:*const u8,count:usize,width:isize,height:isize,stride:isize,threshold:u8) -> bool = false,
        width > 0 && height > 0 && stride > 0 && super::lend(pixels, count, |input| input.is_some_and(|data|
            modal::is_mostly_blank(data, width as usize, height as usize, stride as usize, threshold)));
}

#[repr(C)]
#[derive(Default)]
struct Subscription {
    handle: u64,
    id: usize,
    index: usize,
    count: usize,
    interval: f64,
    fast: bool,
    changed: bool,
}

#[repr(C)]
#[derive(Default)]
struct ClockStep {
    index: usize,
    id: usize,
    dt: f64,
    fast: bool,
    due: bool,
}

#[repr(C)]
#[derive(Default)]
struct Deadline {
    time: f64,
    valid: bool,
}

fn registry<T: Default>(handle: u64, work: impl FnOnce(&mut clock::FrameClockRegistry) -> T) -> T {
    crate::with(handle, |state: &Mutex<clock::FrameClockRegistry>| {
        work(&mut state.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }).unwrap_or_default()
}

control_calls! {
    fn loom_clock_subscription(handle:u64, adding:bool, id:usize, fps:f64, fast:bool, started:bool, time:f64, untrusted:bool)
        -> Subscription = Subscription::default(), {
        let fps = clock::clamped_requested_fps(fps, untrusted);
        if !adding && handle == 0 {
            return Subscription { interval: clock::Subscriber::interval(fps), ..Subscription::default() };
        }
        let handle = if handle == 0 {
            crate::keep(|_| 0, || Some(Mutex::new(clock::FrameClockRegistry::new()))).id
        } else { handle };
        registry(handle, |clock| {
            let (id, removed) = if adding {
                (clock.add(fps, fast, started.then_some(time)), None)
            } else {
                (id, clock.remove_index(id))
            };
            let count = clock.count();
            Subscription {
                handle, id, count, index: if adding { count - 1 } else { removed.unwrap_or_default() },
                changed: adding || removed.is_some(), fast: clock.wants_fast(), interval: clock.shortest_interval(),
            }
        })
    };
    fn loom_clock_time(handle:u64, time:f64, reset:bool, started:bool, pause:bool) -> Deadline = Deadline::default(),
        registry(handle, |clock| {
            if reset {
                clock.reset_last_timestamps(started.then_some(time));
            } else if pause {
                clock.pause(time);
            } else if let Some(time) = clock.next_tick(time) {
                return Deadline { time, valid: true };
            }
            Deadline::default()
        });
    fn loom_clock_bracket(handle:u64, begin:bool) -> () = (), registry(handle, |clock| {
        if begin { clock.open_snapshot() } else { clock.close_snapshot() }
    });
    fn loom_clock_due(handle:u64, now:f64, start:usize, bracketed:bool) -> ClockStep = ClockStep::default(),
        registry(handle, |clock| {
            clock.next_due(start, now, bracketed).map_or_else(ClockStep::default, |(index, id, due)| {
                ClockStep { index, id, dt: due.dt, fast: due.fast, due: true }
            })
        });
}

mod painting;

#[cfg(test)]
mod modal_policy;

#[cfg(test)]
#[test]
fn display_schedule_agrees_with_the_rate_policy() {
    use clock::{FrameClockRegistry, RateMode};
    for screen in [48., 60., 80., 90., 120., 144.] {
        for mode in [RateMode::Auto, RateMode::Native, RateMode::Fixed(40.), RateMode::Fixed(1e-320)] {
            let rate = match mode {
                RateMode::Auto => 0.,
                RateMode::Native => 120.,
                RateMode::Fixed(hz) => hz,
            };
            for flags in 0..16 {
                let (fast, low, scroll, capped) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0, flags & 8 != 0);
                for intervals in [&[][..], &[0.], &[1. / 30., 1. / 90.]] {
                    let plan = loom_clock_schedule(screen, 120., 80., mode == RateMode::Auto, rate, capped, 3, fast,
                                                   intervals.as_ptr(), intervals.len(), low, scroll);
                    let top = clock::top_rate(120., screen);
                    let fixed = mode.divisor(f64::from(top));
                    let limit = FrameClockRegistry::rate_limit(intervals.iter().copied());
                    let requested = FrameClockRegistry::request(fast, limit, screen);
                    let native = scroll && fast && !low;
                    let divisor = clock::divisor(screen, 80., fixed, capped, if native { 1 } else { 3 });
                    let pace = clock::paced_rate(divisor, top, requested);
                    let choice = RatePreference::resolve(fast, pace, limit, screen, low);
                    assert_eq!(plan.native_rate, top);
                    assert_eq!(plan.shared, clock::display::rate(intervals, f64::from(screen)));
                    assert_eq!(plan.divisor, if pace.is_some() { divisor } else { 1 });
                    assert_eq!(plan.pace, clock::should_pace(fixed.is_none() && !native, screen, 80., requested, top));
                    assert_eq!(plan.timer, clock::desired_timer_rate(fast, screen, limit, pace));
                    assert_eq!(plan.choice.valid, choice.is_some());
                    if let Some(r) = choice {
                        assert_eq!((plan.choice.minimum, plan.choice.maximum, plan.choice.preferred), (r.minimum, r.maximum, r.preferred));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn subscriber_intervals_respect_trust_and_fast_frames_use_the_native_choice() {
    for fps in [0., -1., 24., 60., f64::NAN, f64::INFINITY] {
        for untrusted in [false, true] {
            let subscriber = loom_clock_subscription(0, true, 0, fps, false, true, 0., untrusted);
            let rate = clock::clamped_requested_fps(fps, untrusted);
            let next = loom_clock_time(subscriber.handle, 0., false, false, false);
            assert!(next.valid);
            assert_eq!(next.time, if rate == 0. { 0. } else { 1. / rate * 0.9 });
            assert_eq!(subscriber.interval, loom_clock_subscription(0, false, 0, fps, false, false, 0., untrusted).interval);
            assert!(super::loom_bridge_free(subscriber.handle));
        }
    }
    for rate in [48., 60., 80., 120., 144.] {
        for low in [false, true] {
            let choice = loom_clock_schedule(rate, rate, rate, true, 0., false, 1, true, [].as_ptr(), 0, low, false).choice;
            let expected = RatePreference::fast(rate, low);
            assert_eq!(choice.valid, expected.is_some());
            if let Some(fast) = expected {
                assert_eq!([choice.minimum, choice.maximum, choice.preferred], [fast.minimum, fast.maximum, fast.preferred]);
            }
        }
    }
}

#[cfg(test)]
#[test]
fn a_nested_clock_skips_removed_ticks_but_preserves_the_outer_order() {
    let first = loom_clock_subscription(0, true, 0, 0., false, true, 1., false);
    let h = first.handle;
    let second = loom_clock_subscription(h, true, 0, 0., true, true, 1., false);
    let last = loom_clock_subscription(h, true, 0, 10., false, false, 0., false);
    assert_eq!((first.id, second.id, last.id, last.count, last.fast), (0, 1, 2, 3, true));
    let step = loom_clock_due(h, 2., 0, false);
    assert_eq!((step.due, step.id, step.dt), (true, first.id, 1.));
    let remove = |id| loom_clock_subscription(h, false, id, 0., false, false, 0., false);
    assert_eq!(remove(first.id).index, 0);
    let remaining = remove(second.id);
    assert_eq!((remaining.index, remaining.count, remaining.fast, remaining.interval), (0, 1, false, 0.1));
    assert!(!remove(second.id).changed);
    let new = loom_clock_subscription(h, true, 0, 0., false, false, 0., false);
    loom_clock_time(h, 1., true, true, false);
    loom_clock_time(h, 0.25, false, false, true);
    let inner = loom_clock_due(h, 2., 0, false);
    assert_eq!((inner.index, inner.id, inner.dt), (0, last.id, 0.75));
    let added = loom_clock_due(h, 2., 1, false);
    assert_eq!((added.index, added.id, added.dt), (1, new.id, 0.75));
    let outer = loom_clock_due(h, 2., 1, false);
    assert_eq!((outer.index, outer.id, outer.dt, outer.fast), (1, second.id, 1., true));
    assert!(!loom_clock_due(h, 2., 2, false).due);
    assert_eq!(remove(new.id).index, 1);
    assert_eq!(loom_clock_time(h, 2., false, false, false).time, 2.09);
    assert_eq!(remove(last.id).count, 0);
    assert!(!loom_clock_time(h, 2., false, false, false).valid);
    assert!(super::loom_bridge_free(h));
}

#[cfg(test)]
#[test]
fn a_clock_skips_throttled_subscribers_and_rechecks_after_every_callback() {
    let slow = loom_clock_subscription(0, true, 0, 10., false, true, 1., false);
    let h = slow.handle;
    let fast = loom_clock_subscription(h, true, 0, 0., true, true, 1., false);
    let last = loom_clock_subscription(h, true, 0, 30., false, true, 0., false);
    assert_eq!((last.count, last.fast, last.interval), (3, true, 0.));
    let step = loom_clock_due(h, 1.01, 0, false);
    assert_eq!((step.index, step.id, step.fast), (1, fast.id, true));
    loom_clock_time(h, 1.01, true, true, false);
    assert!(!loom_clock_due(h, 1.01, step.index + 1, false).due);
    let remaining = loom_clock_subscription(h, false, fast.id, 0., false, false, 0., false);
    assert_eq!((remaining.index, remaining.count, remaining.fast, remaining.interval), (1, 2, false, 1. / 30.));
    let next = loom_clock_due(h, 1.05, 0, false);
    assert_eq!((next.index, next.id), (1, last.id));
    assert!(super::loom_bridge_free(h));
}

#[cfg(test)]
#[test]
fn a_clock_bracket_holds_its_snapshot_until_the_host_finishes() {
    let first = loom_clock_subscription(0, true, 0, 0., false, true, 1., false);
    let h = first.handle;
    loom_clock_bracket(h, true);
    loom_clock_subscription(h, false, first.id, 0., false, false, 0., false);
    assert!(!loom_clock_time(h, 3., false, false, false).valid);
    for dt in [2., 0.] {
        let step = loom_clock_due(h, 3., 0, true);
        assert_eq!((step.due, step.id, step.dt), (true, first.id, dt));
    }
    loom_clock_bracket(h, false);
    let new = loom_clock_subscription(h, true, 0, 10., false, true, 3., false);
    assert!(!loom_clock_due(h, 3.01, 0, false).due);
    assert_eq!(loom_clock_due(h, 3.1, 0, false).id, new.id);
    assert!(super::loom_bridge_free(h));
}

#[cfg(test)]
#[test]
fn the_pacer_clamps_the_period_of_a_link() {
    for delta in [f64::NAN, f64::NEG_INFINITY, -1., 0., 1e-4, 1. / 480., 0.004, 1. / 60., 0.1, 0.2, 3., f64::INFINITY] {
        let (mut raw, mut clamped) = (loom_pacer_new(), loom_pacer_new());
        let period = clock::clamped_frame_period(delta);
        for frame in 0..200 {
            let start = 1. + f64::from(frame) / 120.;
            let work = f64::from(frame % 7) * 0.002;
            let steps = [(&mut raw, delta), (&mut clamped, period)].map(|(pacer, period)| loom_pacer_step(pacer, start, period, start + work, work, 1. / 120.));
            assert_eq!(steps[0], steps[1], "{delta}, {frame}");
            let states = [&raw, &clamped].map(|pacer| format!("{pacer:?}"));
            assert_eq!(states[0], states[1], "{delta}, {frame}");
        }
    }
}

#[cfg(test)]
#[test]
fn a_window_without_links_answers_through_the_border() {
    let mut window = display::Window { rate: 0, ..display::Window::default() };
    let mut links: [display::Link; 0] = [];
    let frame = loom_clock_window(&mut window, links.as_mut_ptr(), 0, 0., 0., false);
    assert_eq!((window.rate, frame.wait, frame.grace), (60, 0., 0.02));
}
