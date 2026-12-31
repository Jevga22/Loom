use super::motion::FRAME;
use super::outline::{Tracer, Traces};
use super::radial::Loading;
use super::scene::Pen;
use super::{Cap, Join, Rgba, Step, Stroke, View};
use crate::layout::style::Input;
use crate::model::Frame;
use loom_motion::policy::PausedLoop;
use loom_vectors::path::Path;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Ring {
    progress: Option<f64>,
    width: Option<f64>,
    inset: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Endless {
    frame: Frame,
    radius: f64,
    ahead: f64,
    kind: Ends,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ends {
    Cycle(f64),
    Loading(Loading),
}

impl Endless {
    pub const EVERY: f64 = FRAME;
    pub const PAUSED: f64 = 0.708;

    pub(super) fn after(self, start: f64) -> Self {
        Self { ahead: self.ahead - start, ..self }
    }

    pub(super) fn loading(frame: Frame, radius: f64, ring: Loading) -> Self {
        Self { frame, radius, ahead: 0., kind: Ends::Loading(ring) }
    }

    pub fn path(&self, time: f64) -> Option<Path> {
        let time = time + self.ahead;
        let [start, end] = match self.kind {
            Ends::Cycle(cycle) => around(turn(time), sweep_at(time - cycle)),
            Ends::Loading(ring) => ring.ends(time),
        };
        is_shown(start, end).then(|| self.trace(start, end))?
    }

    pub fn whole(&self) -> Option<Path> {
        self.trace(0., 2. * PI)
    }

    fn trace(&self, start: f64, end: f64) -> Option<Path> {
        Traces::path(|tracer| arc_path(self.frame, self.radius, start, end, tracer))
    }
}

fn is_shown(start: f64, end: f64) -> bool {
    (end - start).abs() > 0.001
}

#[inline]
fn phase(time: f64, period: f64) -> f64 {
    let t = if (period == 1.5 || period == 2.5) && time.abs() < (1_u64 << 51) as f64 {
        time - (time / period).trunc() * period
    } else {
        time % period
    };
    t / period
}

#[inline]
fn rotation(time: f64) -> f64 {
    let [from, to, period, _] = TURN;
    from + (to - from) * phase(time, period)
}

fn turn(time: f64) -> f64 { rotation(time) - PI / 2. }

#[inline]
fn sweep_at(time: f64) -> [f64; 2] {
    let phase = ease(phase(time, 2. * TURN[3])) * 2.;
    [(phase - 1.).max(0.), phase.min(1.)]
}

fn around(top: f64, [start, end]: [f64; 2]) -> [f64; 2] {
    [top + start * 2. * PI, top + end * 2. * PI]
}

impl Ring {
    pub(super) fn apply(&mut self, key: u16, value: Input<'_>) {
        let number = value.double().filter(|v| v.is_finite());
        match key {
            118 => self.progress = number.map(|v| v.clamp(0., 1.)),
            119 => self.width = number,
            124 => self.inset = number.unwrap_or(0.),
            _ => {}
        }
    }

    pub(super) fn geometry(self, bounds: Frame) -> [f64; 3] {
        let width = self
            .width
            .unwrap_or_else(|| 1.6_f64.max(2.25 * (bounds.width / 50.)));
        let margin = if self.width.is_none() { 5. } else { 0. };
        let radius = (bounds.width - width - margin - self.inset) / 2.;
        [radius.max(0.), width, self.progress.unwrap_or(-1.)]
    }

    pub(super) fn tick(
        self,
        view: View,
        now: Option<f64>,
        lag: f64,
        local: impl Fn(f64) -> f64,
        paused: bool,
        pen: &mut Pen<'_>,
    ) {
        if let Some(motion) = pen.ring(view) {
            motion.arc(self, now, lag, local, paused);
        }
    }

    pub(super) fn draw(
        self,
        view: View,
        bounds: Frame,
        color: Rgba,
        now: Option<f64>,
        lag: f64,
        local: impl Fn(f64) -> f64,
        paused: bool,
        pen: &mut Pen<'_>,
    ) {
        let Some(motion) = pen.ring(view) else { return };
        let (start, end, wake) = motion.arc(self, now, lag, local, paused);
        let (cycle, ahead) = (motion.elapsed - motion.cycle, motion.elapsed);
        let [radius, width, _] = self.geometry(bounds);
        if !(radius > 0. && width > 0. && color[3] > 0.) {
            return;
        }
        let shown = is_shown(start, end);
        if pen.native_cycle() {
            if !shown {
                pen.put(Step::Control { kind: crate::layout::tree::Kind::InfiniteProgress, frame: bounds });
                return;
            }
        } else if let Some(seconds) = wake {
            if shown && self.progress.is_none() { pen.arc(Endless { frame: bounds, radius, ahead, kind: Ends::Cycle(cycle) }, seconds) } else { pen.again(seconds) }
        }
        if !shown {
            return;
        }
        let path = pen.trace(|tracer| arc_path(bounds, radius, start, end, tracer));
        pen.round_stroke(bounds, path, width, color);
    }
}

impl Pen<'_> {
    pub(super) fn round_stroke(&mut self, frame: Frame, path: u32, width: f64, color: Rgba) {
        self.round_trim(frame, path, width, color, None);
    }

    pub(super) fn round_trim(&mut self, frame: Frame, path: u32, width: f64, color: Rgba, trim: Option<[f64; 2]>) {
        self.put(Step::Path {
            path,
            frame,
            fits: false,
            fill: None,
            even_odd: false,
            stroke: Some(Stroke {
                width,
                color,
                dash: Default::default(),
                phase: 0.,
                trim,
                cap: Cap::Round,
                join: Join::Round,
            }),
        });
    }
}

pub(super) fn arc_path(bounds: Frame, radius: f64, from: f64, to: f64, tracer: &mut Tracer<'_>) {
    let [cx, cy] = [bounds.width / 2., bounds.height / 2.];
    tracer.start([cx + from.cos() * radius, cy + from.sin() * radius]);
    sweep([cx, cy], radius, from, to, tracer);
}

pub(super) fn sweep([cx, cy]: [f64; 2], radius: f64, from: f64, to: f64, tracer: &mut Tracer<'_>) {
    let count = (((to - from).abs() / (PI / 4.)).ceil() as usize).clamp(1, 9);
    let step = (to - from) / count as f64;
    let k = 4. / 3. * (step / 4.).tan() * radius;
    for i in 0..count {
        let a = from + i as f64 * step;
        let b = a + step;
        let x = cx + b.cos() * radius;
        let y = cy + b.sin() * radius;
        tracer.curve(
            [cx + a.cos() * radius - a.sin() * k, cy + a.sin() * radius + a.cos() * k],
            [x + b.sin() * k, y - b.cos() * k],
            [x, y],
        );
    }
}

pub(super) const TURN: [f64; 4] = [PI + 0.58, 3. * PI + 0.58, 1.5, 1.25];

fn ease(t: f64) -> f64 {
    loom_animation_clock::bezier(0.42, 0., 0.58, 1., t.clamp(0., 1.))
}

#[derive(Clone, Copy, Debug)]
struct Sweep {
    from: f64,
    to: f64,
    begin: f64,
    duration: f64,
}

impl Sweep {
    fn new(from: f64, to: f64, begin: f64) -> Self {
        Self { from, to, begin, duration: 0.2 + (0.45 * ((to - from - 0.25) * 5.)).clamp(0., 0.45) }
    }

    fn value(self, time: f64) -> f64 {
        self.from + (self.to - self.from) * ease((time - self.begin) / self.duration)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Motion {
    style: Option<Ring>,
    clock: PausedLoop,
    turning: Option<f64>,
    cycling: Option<f64>,
    elapsed: f64,
    cycle: f64,
    sampled: f64,
    sweep: Option<Sweep>,
}

impl Motion {
    pub(super) fn fraction(&self) -> f64 {
        if let Some(sweep) = self.sweep {
            return sweep.value(self.sampled);
        }
        let [start, end] = sweep_at(self.cycle);
        end - start
    }

    pub(super) fn ramp(&self) -> [f64; 2] {
        self.sweep.map_or([0., 0.], |s| [s.from, s.duration])
    }

    fn arc(
        &mut self,
        style: Ring,
        now: Option<f64>,
        lag: f64,
        local: impl Fn(f64) -> f64,
        paused: bool,
    ) -> (f64, f64, Option<f64>) {
        let now = now.filter(|v| v.is_finite());
        let (apply_time, sample_time) = match now {
            Some(wall) => {
                self.clock.follow(paused, wall);
                let unlagged = self.clock.time(wall);
                (local(unlagged), local(unlagged - lag))
            }
            None => (0., 0.),
        };
        if self.style != Some(style) {
            let from = self.sweep.map_or(0., |s| if !paused && now.is_some() { s.value(apply_time) } else { s.to });
            let sweep = style.progress.map(|to| Sweep::new(from, to, apply_time));
            let begin = if !paused || sweep.is_some() { apply_time } else { apply_time - Endless::PAUSED };
            if self.turning.is_none() {
                self.turning = Some(begin);
            }
            if sweep.is_some() {
                self.cycling = None;
            } else if self.cycling.is_none() {
                self.cycling = Some(begin);
            }
            self.sweep = sweep;
            self.style = Some(style);
        }
        let turning = self.turning.unwrap_or(sample_time);
        let cycling = self.cycling.unwrap_or(sample_time);
        self.elapsed = (sample_time - turning).max(0.);
        self.cycle = (sample_time - cycling).max(0.);
        self.sampled = sample_time;
        let mut wake = now.filter(|_| !paused).map(|_| FRAME);
        let shares = if let Some(sweep) = &mut self.sweep {
            if now.is_none() || paused {
                sweep.from = sweep.to;
            }
            if !paused && sweep.from != sweep.to && sample_time < sweep.begin + sweep.duration {
                wake = Some(0.);
            } else if sweep.to == 0. || sweep.to == 1. {
                wake = None;
            }
            [0., sweep.value(sample_time)]
        } else {
            sweep_at(self.cycle)
        };
        let [start, end] = around(turn(self.elapsed), shares);
        (start, end, wake)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_grows_before_the_start_shrinks() {
        assert_eq!(TURN[3], 1.25);
        assert_eq!(sweep_at(0.), [0., 0.]);
        let growing = sweep_at(0.625);
        assert_eq!(growing[0], 0.);
        assert!(growing[1] > 0. && growing[1] < 1.);
        assert_eq!(sweep_at(1.25), [0., 1.]);
        let shrinking = sweep_at(1.875);
        assert_eq!(shrinking[1], 1.);
        assert!(shrinking[0] > 0. && shrinking[0] < 1.);
        assert_eq!(sweep_at(2.5), [0., 0.]);
    }

    #[test]
    fn one_turn_is_a_full_circle_without_a_pause() {
        let [from, to, period, _] = TURN;
        assert!((to - from - 2. * PI).abs() <= 1e-9);
        assert_eq!(period, 1.5);
        assert!((rotation(0.75) - from - PI).abs() <= 1e-9);
        assert_eq!(rotation(period), from);
    }

    #[test]
    fn a_sweep_eases_between_its_ends() {
        let sweep = Sweep::new(0.2, 0.6, 10.);
        assert_eq!(sweep.value(9.), 0.2);
        assert_eq!(sweep.value(10.), 0.2);
        assert!((sweep.value(10. + sweep.duration / 2.) - 0.4).abs() <= 1e-6);
        assert!((sweep.value(10. + sweep.duration / 4.) - (0.2 + 0.4 * 0.12916)).abs() <= 1e-4);
        assert!((sweep.value(10. + sweep.duration) - 0.6).abs() <= 1e-9);
        assert!((sweep.value(99.) - 0.6).abs() <= 1e-9);
    }

    #[test]
    fn cycle_grows_and_shrinks_and_restarts_on_return_from_progress() {
        let mut motion = Motion::default();
        let ring = Ring::default();
        let (a, b, wake) = motion.arc(ring, Some(5.), 0., |t| t, false);
        assert_eq!((a, wake), (b, Some(FRAME)));
        let (a, b, _) = motion.arc(ring, Some(6.25), 0., |t| t, false);
        assert!((b - a - 2. * PI).abs() < 1e-10);
        let (a, b, _) = motion.arc(ring, Some(7.5), 0., |t| t, false);
        assert_eq!(a, b);
        let full = Ring {
            progress: Some(1.),
            ..ring
        };
        assert_eq!(motion.arc(full, Some(8.), 0., |t| t, false).2, Some(0.));
        assert_eq!(motion.arc(full, Some(9.), 0., |t| t, false).2, None);
        let (a, b, _) = motion.arc(ring, Some(9.1), 0., |t| t, false);
        assert_eq!(a, b);
    }

    #[test]
    fn a_ring_opened_while_paused_starts_visible_and_continues_from_there() {
        let mut motion = Motion::default();
        let ring = Ring::default();
        let held = motion.arc(ring, Some(5.), 0., |t| t, true);
        let [start, end] = around(turn(0.708), sweep_at(0.708));
        assert_eq!(held, (start, end, None));
        assert_eq!(motion.arc(ring, Some(50.), 0., |t| t, true), held);
        assert_eq!(motion.arc(ring, Some(50.), 0., |t| t, false), (start, end, Some(FRAME)));
        assert_ne!(motion.arc(ring, Some(50.1), 0., |t| t, false).0, start);
    }

    #[test]
    fn a_ring_keeps_time_before_it_has_ink_or_room_to_draw() {
        use crate::display::Scene;
        use crate::identity::InstanceId;

        let view = View { element: 0, id: InstanceId(1) };
        let bounds = Frame { x: 0., y: 0., width: 24., height: 24. };
        let ink = [0.2, 0.5, 0.9, 1.];
        let ring = Ring::default();
        for (style, frame, color) in [
            (ring, bounds, [0.; 4]),
            (ring, Frame { width: 4., ..bounds }, ink),
            (Ring { width: Some(0.), ..ring }, bounds, ink),
            (Ring { inset: 24., ..ring }, bounds, ink),
        ] {
            let mut scene = Scene::default();
            style.draw(view, frame, color, Some(5.), 0., |t| t, false, &mut scene.pen(0, 0));
            assert!(scene.commands.is_empty());
            assert_eq!(scene.wake, None);
            ring.draw(view, bounds, ink, Some(6.), 0., |t| t, false, &mut scene.pen(0, 0));
            assert!(matches!(scene.commands.as_slice(), [c] if matches!(c.step, Step::Path { .. })));
            assert_eq!((scene.wake, scene.next_wake()), (None, Some(FRAME)));
        }
    }

    #[test]
    fn the_ring_fills_the_size_it_is_given() {
        let circle = |size: f64, width, inset| {
            let ring = Ring { progress: None, width, inset };
            let [radius, stroke, _] = ring.geometry(Frame { width: size, ..Frame::default() });
            [radius, stroke]
        };
        assert_eq!(circle(50., None, 0.), [21.375, 2.25]);
        assert_eq!(circle(50., Some(4.), 6.), [20., 4.]);
        assert_eq!(circle(4., None, 0.), [0., 1.6]);
        assert_eq!(circle(0., Some(2.), 0.)[0], 0.);
    }

    #[test]
    fn a_long_sweep_takes_longer() {
        for (from, to, duration) in [(0., 0.25, 0.2), (0., 0.35, 0.425), (0., 0.5, 0.65), (0., 1., 0.65), (1., 0., 0.2)] {
            assert!((Sweep::new(from, to, 0.).duration - duration).abs() <= 1e-9, "{from} {to}");
        }
    }

    fn toward(progress: f64) -> Ring {
        Ring { progress: Some(progress), ..Ring::default() }
    }

    fn degrees(motion: &mut Motion, ring: Ring, now: f64) -> (f64, f64) {
        let (start, end, _) = motion.arc(ring, Some(now), 0., |t| t, false);
        ((start.to_degrees() + 90.) % 360., (end - start).to_degrees())
    }

    #[test]
    fn the_arc_is_where_core_animation_draws_it() {
        let endless = [
            (0.1, 237.2, 2.3),
            (0.3, 285.3, 21.0),
            (0.6, 357.5, 85.1),
            (0.708, 23.2, 120.0),
            (0.9, 69.0, 194.9),
            (1.2, 141.2, 334.8),
            (1.3, 190.4, 334.8),
            (1.5, 334.6, 238.6),
            (1.8, 167.9, 117.4),
            (2.2, 0.3, 20.9),
            (2.4, 66.7, 2.3),
            (2.6, 117.2, 2.4),
            (3.0, 213.2, 58.4),
            (4.1, 282.4, 194.9),
            (5.9, 189.2, 194.9),
        ];
        let part = [
            (0.05, 225.4, 2.6),
            (0.1, 237.3, 10.4),
            (0.2, 261.2, 41.6),
            (0.3, 285.3, 86.2),
            (0.4, 309.2, 124.7),
            (0.5, 333.2, 142.5),
            (0.65, 9.3, 143.8),
            (1.0, 93.2, 143.8),
            (2.0, 333.2, 143.8),
        ];
        for (ring, moments) in [(Ring::default(), &endless[..]), (toward(0.4), &part[..])] {
            let mut motion = Motion::default();
            assert_eq!(degrees(&mut motion, ring, 7.).1, 0.);
            for &(time, from, length) in moments {
                let (found_from, found_length) = degrees(&mut motion, ring, 7. + time);
                assert!((found_from - from).abs() <= 0.6, "{ring:?} at {time}: {found_from} is not {from}");
                assert!((found_length - length).abs() <= 0.6, "{ring:?} at {time}: {found_length} is not {length}");
            }
        }
        let mut motion = Motion::default();
        degrees(&mut motion, Ring::default(), 0.);
        assert!((degrees(&mut motion, Ring::default(), 1.25).1 - 360.).abs() <= 0.001);
        assert_eq!(degrees(&mut motion, Ring::default(), 2.5).1, 0.);
    }

    #[test]
    fn a_sweep_starts_from_what_the_ring_shows() {
        let mut motion = Motion::default();
        motion.arc(toward(0.8), Some(0.), 0., |t| t, false);
        assert_eq!(motion.sweep.unwrap().from, 0.);
        let (start, end, _) = motion.arc(toward(0.8), Some(0.2), 0., |t| t, false);
        motion.arc(toward(0.1), Some(0.2), 0., |t| t, false);
        let from = motion.sweep.unwrap().from;
        assert!((from - (end - start) / (2. * PI)).abs() <= 1e-9 && from > 0.1 && from < 0.8, "{from}");
        motion.arc(Ring::default(), Some(0.3), 0., |t| t, false);
        assert!(motion.sweep.is_none());
        motion.arc(toward(0.5), Some(0.4), 0., |t| t, false);
        assert_eq!(motion.sweep.unwrap().from, 0.);
    }

    #[test]
    fn a_change_keeps_the_turn_and_starts_the_arc_anew() {
        let thick = Ring { width: Some(3.), ..Ring::default() };
        let half = Ring { progress: Some(0.5), ..thick };
        let turned = |start: f64, now: f64| (start - turn(now)).abs() <= 1e-9;
        let mut motion = Motion::default();
        motion.arc(Ring::default(), Some(0.), 0., |t| t, false);
        motion.arc(thick, Some(1.), 0., |t| t, false);
        let (start, end, _) = motion.arc(thick, Some(2.), 0., |t| t, false);
        let [first, second] = around(turn(2.), sweep_at(2.));
        assert_eq!((start, end), (first, second));
        let (start, end, _) = motion.arc(half, Some(2.), 0., |t| t, false);
        assert!(turned(start, 2.) && end == start);
        let (start, end, _) = motion.arc(half, Some(3.), 0., |t| t, false);
        assert!(turned(start, 3.) && (end - start - PI).abs() <= 1e-9);
        let (start, end, _) = motion.arc(thick, Some(4.), 0., |t| t, false);
        assert_eq!(start, end);
        let (start, end, _) = motion.arc(thick, Some(4.6), 0., |t| t, false);
        let [first, second] = around(turn(4.6), sweep_at(4.6 - 4.));
        assert!((start - first).abs() <= 1e-9 && (end - second).abs() <= 1e-9);
    }

    #[test]
    fn only_a_full_or_an_empty_ring_rests() {
        let woken = |ring, after: f64| {
            let mut motion = Motion::default();
            motion.arc(ring, Some(0.), 0., |t| t, false);
            motion.arc(ring, Some(after), 0., |t| t, false).2
        };
        assert_eq!(woken(Ring::default(), 100.), Some(FRAME));
        assert_eq!(woken(toward(0.4), 100.), Some(FRAME));
        assert_eq!(woken(toward(1.), 0.64), Some(0.));
        assert_eq!(woken(toward(1.), 0.65), None);
        assert_eq!(woken(toward(0.), 0.), None);
        let mut leaving = Motion::default();
        leaving.arc(toward(0.4), Some(0.), 0., |t| t, false);
        leaving.arc(toward(0.), Some(1.), 0., |t| t, false);
        assert_eq!(leaving.arc(toward(0.), Some(1.19), 0., |t| t, false).2, Some(0.));
        assert_eq!(leaving.arc(toward(0.), Some(1.2), 0., |t| t, false).2, None);
    }

    #[test]
    fn ring_clamps_progress_and_only_restarts_when_style_changes() {
        let mut ring = Ring::default();
        ring.apply(118, Input::Double(-3.0));
        assert_eq!(ring.progress, Some(0.0));
        ring.apply(118, Input::Double(7.0));
        assert_eq!(ring.progress, Some(1.0));
        let mut motion = Motion::default();
        let first = Ring { progress: Some(0.5), width: Some(2.0), inset: 2.0 };
        let _ = motion.arc(first, Some(0.0), 0., |t| t, false);
        let initial_begin = motion.sweep.unwrap().begin;
        let _ = motion.arc(first, Some(0.2), 0., |t| t, false);
        assert_eq!(motion.sweep.unwrap().begin, initial_begin);
        let mut same = Ring { progress: None, width: Some(2.0), inset: 2.0 };
        same.apply(118, Input::Double(0.5));
        let _ = motion.arc(same, Some(0.3), 0., |t| t, false);
        assert_eq!(motion.sweep.unwrap().begin, initial_begin);
        let changed = Ring { progress: Some(0.8), width: Some(2.0), inset: 2.0 };
        let _ = motion.arc(changed, Some(0.4), 0., |t| t, false);
        assert_eq!(motion.sweep.unwrap().begin, 0.4);
    }
}
