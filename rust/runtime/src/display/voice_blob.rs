use super::{
    PathSource, Rgba, Shell, Step,
    motion::FRAME,
    outline::{Tracer, Traces},
    remembered::locked,
    scene::{Pen, Playing},
};
use crate::{
    model::{Frame, Value},
    session::EvaluatedProperty,
    values::{Result, Values},
};
use loom_motion::{Curve, CurveKind, TimingCurve};
use loom_vectors::path::Path;
use std::f64::consts::{PI, TAU};
use std::sync::{Arc, Mutex};

type Point = [f64; 2];
type Points = [Point; 8];
const DEFAULT_WAVE_MAX: f64 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Voice {
    ranges: [Point; 3],
    level: f64,
    animated: bool,
}

impl Voice {
    pub(super) fn may_overflow(&self, frame: Frame) -> bool {
        let [low, high] = self.ranges[0];
        let circle = low.max(high);
        let width = frame.width * circle;
        let height = frame.height * circle;
        width > frame.height || 2. * height - width > frame.height
            || circle > 1.
            || self.ranges[1..].iter().flatten().any(|&scale| scale > DEFAULT_WAVE_MAX)
    }

    pub(super) fn read(values: Values<'_>, props: &[EvaluatedProperty]) -> Result<Self> {
        let property = |key| {
            props
                .iter()
                .rev()
                .find(|p| p.key == key && p.action.is_none())
                .map(|p| p.value)
        };
        let number = |v| values.double(v).unwrap_or(f64::NAN);
        let mut ranges = [[f64::NAN; 2]; 3];
        if let Some(Value::List(items)) = property(158)
            && items.count == 3
        {
            for (slot, pair) in ranges.iter_mut().zip(values.list(items)?) {
                if let Value::List(parts) = *pair {
                    for (dst, &v) in slot.iter_mut().zip(values.list(parts)?) {
                        *dst = number(v);
                    }
                }
            }
        }
        Ok(Self::new(
            property(30).map_or(0., number),
            property(32).map_or(1., number),
            property(143).map_or(Ok(true), |v| values.truth(v))?,
            ranges,
        ))
    }

    fn new(level: f64, limit: f64, animated: bool, ranges: [Point; 3]) -> Self {
        let finite = |x: f64| x.is_finite().then_some(x);
        let limit = finite(limit).filter(|v| *v > 0.).unwrap_or(1.);
        let mut scales = [[0., 0.], [0.7, 0.8], [0.8, DEFAULT_WAVE_MAX]];
        for (slot, [low, high]) in scales.iter_mut().zip(ranges) {
            let low = finite(low);
            *slot = [low.unwrap_or(slot[0]), finite(high).or(low).unwrap_or(slot[1])];
        }
        Self {
            ranges: scales,
            level: (finite(level).unwrap_or(0.) / limit).clamp(0., 1.),
            animated,
        }
    }
}

struct Random(u64);
impl Random {
    fn next(&mut self, n: u32) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        f64::from((self.0.wrapping_mul(2685821657736338717) >> 32) as u32 % n)
    }

    fn points(&mut self, size: Point) -> Points {
        let angle = TAU / 8.;
        let low = 1. / 1.1;
        let start = angle * self.next(100) / 100.;
        std::array::from_fn(|i| {
            let radius = (low + self.next(1000) / 1000. * (1. - low)) / 2.;
            let jitter = angle * 0.1;
            let step = angle + angle * (jitter * self.next(100) / 100. - jitter * 0.5);
            let a = start + i as f64 * step;
            [a.sin() * radius * size[0], a.cos() * radius * size[1]]
        })
    }
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[derive(Default)]
struct Wave {
    from: Option<Points>,
    to: Option<Points>,
    begin: f64,
    duration: f64,
    speed: f64,
    shrinking: bool,
}

impl Wave {
    fn points(&self, now: f64) -> Option<Points> {
        let a = self.from?;
        let Some(b) = self.to else { return Some(a) };
        let t = TimingCurve::new([0., 0., 0.58, 1.]).value((now - self.begin) / self.duration);
        Some(std::array::from_fn(|i| {
            [mix(a[i][0], b[i][0], t), mix(a[i][1], b[i][1], t)]
        }))
    }
    fn cycle(&mut self, size: Point, random: &mut Random, now: f64) {
        if self.from.is_none() {
            self.from = Some(random.points(size));
        }
        self.to = Some(random.points(size));
        self.begin = now;
        self.duration = 1. / (1.5 + 5.5 * self.speed);
        self.speed = 0.;
    }
}

#[derive(Clone, Copy)]
struct Shown {
    voice: Voice,
    frame: Frame,
    layers: [bool; 2],
    color: Rgba,
    still: bool,
}

pub struct VoiceLoop {
    motion: Arc<Mutex<Motion>>,
    pub reach: Frame,
    now: f64,
}

impl VoiceLoop {
    pub(super) fn new(motion: Arc<Mutex<Motion>>, frame: Frame, now: f64) -> Self {
        let most = locked(&motion).ranges.as_flattened().iter().fold(0., |most: f64, &scale| most.max(scale)) * 1.15;
        let reach = Frame {
            x: frame.x - frame.width * (most - 1.) / 2.,
            y: frame.y - frame.height * (most - 1.) / 2.,
            width: frame.width * most,
            height: frame.height * most,
        };
        Self { motion, reach, now }
    }

    pub fn sample(&self, elapsed: f64, mut draw: impl FnMut(Step, Option<Path>)) -> f64 {
        let Some((Shown { frame, color, .. }, sample)) = locked(&self.motion).go_on(self.now + elapsed) else { return f64::INFINITY };
        let wait = if sample.moving { FRAME } else { f64::INFINITY };
        for (i, scale, points) in sample.layers() {
            let color = band_color(color, i);
            match points {
                None => draw(Step::Fill { shell: circle(frame, scale), color }, None),
                Some(points) => draw(
                    Step::Path { path: 0, frame, fits: false, fill: Some(color), even_odd: false, stroke: None },
                    Traces::path(|tracer| outline(&points, scale, frame, tracer)),
                ),
            }
        }
        wait
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeavingWave {
    pub id: u64,
    pub paths: [Option<u32>; 2],
}

pub struct VoiceBand {
    pub circle: bool,
    pub scale: [f64; 2],
    pub fill: Rgba,
    pub path: bool,
    pub cycle: Option<(f64, f64)>,
    pub changing_level: bool,
}

pub struct VoicePlayback {
    pub bands: [VoiceBand; 3],
    pub spring: Option<(f64, Curve, f64)>,
}

const CIRCLE: usize = 2;

fn band_color(mut color: Rgba, index: usize) -> Rgba {
    color[3] *= [0.15, 0.3, 1.][index];
    color
}

pub(super) struct Motion {
    shown: Option<Shown>,
    random: Random,
    waves: [Wave; 2],
    ranges: [Point; 3],
    size: Point,
    heard: f64,
    value: f64,
    target: f64,
    since: f64,
    spring: Option<(f64, f64)>,
    moving: bool,
}

impl Motion {
    pub(super) fn new(serial: u64) -> Self {
        Self {
            shown: None,
            random: Random(serial.wrapping_mul(0x9e3779b97f4a7c15) | 1),
            waves: Default::default(),
            ranges: Default::default(),
            size: [0.; 2],
            heard: 0.,
            value: 0.,
            target: 0.,
            since: 0.,
            spring: None,
            moving: false,
        }
    }

    pub(super) fn show(&mut self, voice: Voice, frame: Frame, color: Rgba, now: f64, still: bool) -> Sample {
        let sample = self.sample(voice, frame, now, still);
        let layers = [0, 1].map(|i| sample.path(i).is_some());
        self.shown = Some(Shown { voice, frame, layers, color, still });
        sample
    }

    fn go_on(&mut self, now: f64) -> Option<(Shown, Sample)> {
        let shown = self.shown?;
        Some((shown, self.sample(shown.voice, shown.frame, now, shown.still)))
    }

    pub(super) fn shrinking(&self) -> bool {
        self.waves.iter().any(|wave| wave.shrinking && wave.to.is_some())
    }

    pub(super) fn leave(&mut self, now: f64, traces: &mut Traces, paths: &mut Vec<PathSource>) -> [Option<u32>; 2] {
        let Some((Shown { frame, layers, .. }, sample)) = self.go_on(now) else { return [None; 2] };
        let mut drawn = [0, 1].into_iter().filter(|&i| layers[i]);
        std::array::from_fn(|_| {
            let (scale, points) = sample.path(drawn.next()?)?;
            paths.push(traces.trace(|tracer| outline(&points, scale, frame, tracer)));
            Some(paths.len() as u32 - 1)
        })
    }

    fn level(&self, time: f64) -> f64 {
        let k = 0.9f64.powf((time - self.since).max(0.) * 60.);
        self.value * k + self.target * (1. - k)
    }

    pub(super) fn playback(&self) -> Option<VoicePlayback> {
        let shown = self.shown?;
        Some(VoicePlayback {
            bands: std::array::from_fn(|i| {
                let scale = self.ranges[CIRCLE - i];
                let wave = self.waves.get(i);
                VoiceBand {
                    circle: i == CIRCLE,
                    scale,
                    fill: band_color(shown.color, i),
                    path: shown.layers.get(i).copied().unwrap_or(false),
                    cycle: wave.and_then(|w| w.to.map(|_| (w.begin, w.duration))),
                    changing_level: self.moving && self.value != self.target && scale[0] != scale[1],
                }
            }),
            spring: self.spring.filter(|(start, _)| start.is_finite()).map(|(start, _)| {
                (start, self.curve(), self.target_spread())
            }),
        })
    }

    fn curve(&self) -> Curve {
        let (mass, stiffness, damping, spring_duration) = if self.moving {
            (5., 900., 88., Curve::stiff(5., 900., 88., 0.).duration)
        } else {
            (3., 1000., 500., 0.5)
        };
        Curve::new(
            CurveKind::Spring {
                mass,
                stiffness,
                damping,
                spring_duration,
            },
            0.6,
            0.,
        )
    }

    fn target_spread(&self) -> f64 {
        if self.moving { 1. } else { 0.1 }
    }

    fn spread(&self, now: f64) -> f64 {
        let Some((start, from)) = self.spring else { return 1. };
        mix(from, self.target_spread(), self.curve().progress(now - start))
    }

    pub(super) fn sample(&mut self, voice: Voice, frame: Frame, now: f64, still: bool) -> Sample {
        if self.ranges != voice.ranges {
            let seed = self.random.0;
            *self = Self::new(0);
            self.random.0 = seed;
            self.ranges = voice.ranges;
        }
        let size = [frame.width, frame.height];
        let resized = self.size != size;
        let shrinking = self.size[0] > size[0] || self.size[1] > size[1];
        self.size = size;
        let moves = voice.animated && !still;
        let changed = moves != self.moving;
        if self.heard != voice.level {
            self.heard = voice.level;
            for w in &mut self.waves {
                w.speed = w.speed.max(voice.level);
            }
            if self.moving {
                self.value = self.level(now);
                self.target = voice.level;
                self.since = now;
            }
        }
        if changed {
            let from = if self.spring.is_some() { self.spread(now) } else { 0.1 };
            self.spring = Some((now, from));
            self.moving = moves;
            self.value = self.level(now);
            self.target = if moves { self.heard } else { self.value };
            self.since = now;
        }
        if still {
            self.spring = (!voice.animated).then_some((f64::NEG_INFINITY, 1.));
        }
        for (i, w) in self.waves.iter_mut().enumerate() {
            let [low, high] = voice.ranges[CIRCLE - i];
            if low <= 0. && high <= 0. {
                continue;
            }
            if changed && !moves {
                w.from = w.points(now);
                w.to = None;
            }
            w.shrinking |= shrinking && w.from.is_some();
            if moves && (changed || resized) {
                w.from = w.points(now);
                w.cycle(size, &mut self.random, now);
            }
            if still && voice.animated && (resized || w.from.is_none()) {
                *w = Wave::default();
                w.cycle(size, &mut self.random, now);
                w.from = w.to.take();
            }
            while w.to.is_some() && now >= w.begin + w.duration {
                let end = w.begin + w.duration;
                let next = if now - end > w.duration { now } else { end };
                w.from = w.to;
                w.shrinking = false;
                w.cycle(size, &mut self.random, next);
                if w.begin + w.duration <= w.begin {
                    break;
                }
            }
        }
        let level = if still { 0. } else { self.level(now) };
        let spread = self.spread(now);
        let delta = (self.value - self.target).abs();
        let settling = moves
            && delta > 0.0005
            && now < self.since + (0.001 / delta).ln() / (60. * 0.9f64.ln());
        let bouncing = self.spring.is_some_and(|(start, _)| now < start + 0.6);
        let mut moving = false;
        let shapes = std::array::from_fn(|i| {
            let [low, high] = voice.ranges[CIRCLE - i];
            if low <= 0. && high <= 0. {
                return None;
            }
            let scale = mix(low, high, level);
            moving |= low != high && settling;
            if i == CIRCLE {
                return (scale > 0.).then_some((scale, None));
            }
            let w = &self.waves[i];
            let visible = mix(low, high, self.target) > 0.;
            moving |= visible && (w.to.is_some() || bouncing && w.from.is_some());
            if scale > 0. && (still || visible || settling) {
                Some((scale * spread, Some(w.points(now)?)))
            } else {
                None
            }
        });
        Sample {
            shapes,
            moving: !still && moving,
        }
    }
}

pub(super) struct Sample {
    shapes: [Option<(f64, Option<Points>)>; 3],
    moving: bool,
}

impl Sample {
    fn path(&self, layer: usize) -> Option<(f64, Points)> {
        let (scale, points) = (*self.shapes.get(layer)?)?;
        Some((scale, points?)).filter(|_| scale.is_finite() && scale > 0. && scale <= 1e6)
    }

    pub(super) fn reaches_clip(&self, frame: Frame, clip: Frame) -> bool {
        if !self.moving {
            return false;
        }
        let center = [frame.x + frame.width * 0.5, frame.y + frame.height * 0.5];
        for layer in 0..CIRCLE {
            let Some((scale, points)) = self.path(layer) else { continue };
            let mut min = [f64::INFINITY; 2];
            let mut max = [f64::NEG_INFINITY; 2];
            curves(&points, |a, b, end| {
                for point in [a, b, end] {
                    for axis in 0..2 {
                        let position = center[axis] + point[axis] * scale;
                        min[axis] = min[axis].min(position);
                        max[axis] = max[axis].max(position);
                    }
                }
            });
            if min[0] < clip.x + clip.width && max[0] > clip.x && min[1] < clip.y + clip.height && max[1] > clip.y {
                return true;
            }
        }
        false
    }

    pub(super) fn has_paths(&self) -> bool {
        [0, 1].iter().any(|&i| self.path(i).is_some())
    }

    fn layers(self) -> impl Iterator<Item = (usize, f64, Option<Points>)> {
        let shown = self.shapes.into_iter().enumerate().filter_map(|(i, shape)| shape.map(|(scale, points)| (i, scale, points)));
        shown.filter(|(_, scale, _)| scale.is_finite() && *scale > 0. && *scale <= 1e6)
    }

    pub(super) fn draw(self, motion: Arc<Mutex<Motion>>, frame: Frame, color: Rgba, now: f64, pen: &mut Pen<'_>) {
        let (first, moving) = (pen.reached(), self.moving);
        for (i, scale, points) in self.layers() {
            let fill = band_color(color, i);
            let Some(points) = points else {
                pen.put(Step::Fill { shell: circle(frame, scale), color: fill });
                continue;
            };
            let path = pen.trace(|tracer| outline(&points, scale, frame, tracer));
            pen.put(Step::Path {
                frame,
                path,
                fits: false,
                fill: Some(fill),
                stroke: None,
                even_odd: false,
            });
        }
        if moving && pen.reached() > first {
            let playing = VoiceLoop::new(motion, frame, now);
            pen.plays(first, (None, [frame.x, frame.y]), Playing::Voice(Arc::new(playing)), FRAME);
        } else if moving {
            pen.again(FRAME);
        }
    }
}

fn circle(frame: Frame, scale: f64) -> Shell {
    let width = frame.width * scale;
    let height = frame.height * scale;
    let frame = Frame {
        x: frame.x + (frame.width - width) * 0.5,
        y: frame.y + (frame.height - width) * 0.5,
        width,
        height,
    };
    Shell { frame, radii: [width.min(height) / 2.; 4], smooth: false }
}

fn outline(points: &Points, scale: f64, frame: Frame, tracer: &mut Tracer<'_>) {
    let place = |p: Point| {
        [
            frame.width * 0.5 + p[0] * scale,
            frame.height * 0.5 + p[1] * scale,
        ]
    };
    tracer.start(place(points[0]));
    curves(points, |a, b, end| tracer.curve(place(a), place(b), place(end)));
    tracer.close();
}

fn curves(points: &[Point], mut emit: impl FnMut(Point, Point, Point)) {
    let n = points.len();
    if n == 0 {
        return;
    }
    let angle = TAU / 8.;
    let smooth = (4. / 3.) * (angle / 4.).tan() / (angle / 2.).sin() / 2.;
    let controls = |i: usize| {
        let prev = points[if i == 0 { n - 1 } else { i - 1 }];
        let p = points[i];
        let next = points[if i + 1 == n { 0 } else { i + 1 }];
        let raw = (prev[1] - next[1]).atan2(next[0] - prev[0]);
        let a = if raw < 0. { -raw } else { TAU - raw };
        let handle = |q: Point, angle: f64| {
            let dx = q[0] - p[0];
            let dy = q[1] - p[1];
            let len = smooth * (dx * dx + dy * dy).sqrt();
            [p[0] + len * angle.cos(), p[1] + len * angle.sin()]
        };
        (handle(prev, a + PI), handle(next, a))
    };
    let (first, mut out) = controls(0);
    for (i, &point) in points.iter().enumerate().skip(1) {
        let (end, after) = controls(i);
        emit(out, end, point);
        out = after;
    }
    emit(out, first, points[0]);
}

#[cfg(test)]
mod tests {
    use super::*;
    const FRAME64: Frame = Frame {
        x: 0.,
        y: 0.,
        width: 64.,
        height: 64.,
    };
    fn voice() -> Voice {
        Voice {
            ranges: [[0., 0.], [0.7, 0.8], [0.8, 0.9]],
            level: 0.5,
            animated: true,
        }
    }

    #[test]
    fn voice_blob_initial_spring_and_pause() {
        let mut model = Motion::new(1);
        let initial = model.sample(voice(), FRAME64, 0., false);
        assert!(initial.moving);
        assert!(initial.shapes[2].is_none());
        assert_eq!(initial.shapes[0].unwrap().0, 0.8 * 0.1);
        assert_eq!(
            initial.shapes,
            model.sample(voice(), FRAME64, 0., false).shapes
        );
        let second = model.sample(voice(), FRAME64, 0.6, false);
        assert_ne!(second.shapes[0], initial.shapes[0]);
        assert!(second.shapes[0].unwrap().0 > 0.84);
        let off = Voice {
            animated: false,
            ..voice()
        };
        assert!(model.sample(off, FRAME64, 0.6, false).moving);
        assert!(!model.sample(off, FRAME64, 1.3, false).moving);
    }

    #[test]
    fn voice_blob_samples_elapsed_time_near_the_last_spring_tick() {
        let mut model = Motion::new(1);
        let voice = Voice { level: 0., ..voice() };
        model.sample(voice, FRAME64, 0., false);
        let off = Voice { animated: false, ..voice };
        model.sample(off, FRAME64, 5., false);
        let boundary = 336. / 60.;
        let progress = model.curve().progress(boundary - 5.);
        assert!(progress < 1.);
        let wave = model.sample(off, FRAME64, boundary, false).shapes[0].unwrap();
        assert_eq!(wave.0, 0.8 * mix(1., 0.1, progress));
        let rest = model.sample(off, FRAME64, boundary + FRAME, false);
        assert_eq!(rest.shapes[0].unwrap().0, 0.8 * mix(1., 0.1, 1.));
        assert!(!rest.moving);
    }

    #[test]
    fn voice_blob_reduced_motion_uses_still_outlines() {
        let mut model = Motion::new(2);
        let first = model.sample(voice(), FRAME64, 0., true);
        assert!(!first.moving);
        assert_eq!(first.shapes[0].unwrap().0, 0.8);
        assert_eq!(
            first.shapes,
            model.sample(voice(), FRAME64, 5., true).shapes
        );
        let other = Motion::new(3).sample(voice(), FRAME64, 0., true);
        assert_ne!(first.shapes, other.shapes);
    }

    #[derive(Clone, Copy)]
    struct Input {
        level: f64,
        limit: f64,
        animated: bool,
        ranges: [Point; 3],
        side: f64,
        still: bool,
    }

    const LOUD: Input = Input { level: 1., limit: 1., animated: true, ranges: [[f64::NAN; 2]; 3], side: 100., still: false };
    const QUIET: Input = Input { level: 0., ..LOUD };
    const CIRCLE_ONLY: [Point; 3] = [[0.5, 1.], [0., 0.], [0., 0.]];

    struct Blob {
        motion: Motion,
        input: Input,
    }

    impl Blob {
        fn new(seed: u64) -> Self {
            Self { motion: Motion::new(seed), input: QUIET }
        }

        fn sample(&mut self, now: f64) -> Sample {
            let Input { level, limit, animated, ranges, side, still } = self.input;
            let frame = Frame { width: side, height: side, ..FRAME64 };
            self.motion.sample(Voice::new(level, limit, animated, ranges), frame, now, still)
        }

        fn update(&mut self, now: f64, input: Input) {
            self.input = input;
            self.sample(now);
        }

        fn moving(&mut self, now: f64) -> bool {
            self.sample(now).moving
        }

        fn outlines(&mut self, now: f64) -> Vec<Points> {
            let sample = self.sample(now);
            (0..CIRCLE).filter_map(|i| Some(sample.path(i)?.1)).collect()
        }

        fn scales(&mut self, now: f64) -> Vec<f64> {
            let sample = self.sample(now);
            let circle = sample.shapes[CIRCLE].map(|(scale, _)| scale);
            (0..CIRCLE).filter_map(|i| Some(sample.path(i)?.0)).chain(circle).collect()
        }
    }

    fn near(shown: &[f64], expected: &[f64], accuracy: f64) {
        assert_eq!(shown.len(), expected.len());
        assert!(shown.iter().zip(expected).all(|(a, b)| (a - b).abs() <= accuracy), "{shown:?} {expected:?}");
    }

    fn ends(points: &[Point]) -> Vec<Point> {
        let mut ends = vec![];
        curves(points, |_, _, end| ends.push(end));
        ends
    }

    #[test]
    fn a_morph_goes_on_until_the_voice_stops() {
        let mut blob = Blob::new(71);
        blob.update(0., Input { animated: false, ..QUIET });
        assert!(blob.outlines(0.).is_empty());
        blob.update(1., QUIET);
        let mut last = blob.outlines(1.);
        for now in [1.05, 1.25, 2.] {
            let next = blob.outlines(now);
            assert_ne!(next, last);
            last = next;
        }
        blob.update(2.25, Input { animated: false, ..QUIET });
        let stopped = blob.outlines(2.25);
        assert_eq!(stopped.len(), 2);
        assert_eq!(blob.outlines(5.), stopped);
    }

    #[test]
    fn ranges_fall_back_to_the_defaults() {
        let limits = |ranges| {
            let mut blob = Blob::new(7);
            blob.update(0., Input { ranges, ..QUIET });
            let low = blob.scales(1.);
            blob.update(2., Input { ranges, ..LOUD });
            (low, blob.scales(100.))
        };
        assert_eq!(limits([[f64::NAN; 2]; 3]), (vec![0.8, 0.7], vec![0.9, 0.8]));
        let partial = [[0.4, f64::NAN], [f64::NAN; 2], [0.5, 0.6]];
        assert_eq!(limits(partial), (vec![0.5, 0.7, 0.4], vec![0.6, 0.8, 0.4]));
        assert_eq!([0, 1, 2].map(|i| band_color([1.; 4], i)[3]), [0.15, 0.3, 1.]);
    }

    #[test]
    fn the_same_seed_and_clock_give_the_same_shapes() {
        let [mut first, mut second, mut other] = [7, 7, 9].map(Blob::new);
        for tick in 0..=120 {
            let now = f64::from(tick) * FRAME;
            let input = Input { level: f64::from(tick % 10) / 10., ..QUIET };
            for blob in [&mut first, &mut second, &mut other] {
                blob.update(now, input);
            }
            assert_eq!(first.sample(now).shapes, second.sample(now).shapes);
        }
        assert_eq!(first.outlines(2.).len(), 2);
        assert_ne!(first.outlines(2.), other.outlines(2.));
    }

    #[test]
    fn each_curve_takes_its_handles_from_its_own_length_and_the_last_one_closes_the_shape() {
        let traced = |points: &[Point]| {
            let mut all = Vec::new();
            curves(points, |out, back, end| all.push((out, back, end)));
            all
        };
        let points = [[0., 0.], [3., 0.], [3., 4.]];
        let shape = traced(&points);
        assert_eq!(shape.iter().map(|curve| curve.2).collect::<Vec<_>>(), [points[1], points[2], points[0]]);
        let apart = |a: Point, b: Point| (a[0] - b[0]).hypot(a[1] - b[1]);
        for (start, (out, back, end)) in points.into_iter().zip(shape) {
            let length = apart(start, end) * (4. / 3.) * (PI / 16.).tan() / (PI / 8.).sin() / 2.;
            assert!((apart(out, start) - length).abs() < 1e-10);
            assert!((apart(back, end) - length).abs() < 1e-10);
        }
        assert!(traced(&[]).is_empty());
        assert_eq!(traced(&points[1..2]).iter().map(|curve| curve.2).collect::<Vec<_>>(), [points[1]]);
    }

    #[test]
    fn the_outline_is_closed_and_stays_inside_the_view() {
        let mut blob = Blob::new(7);
        for tick in 0..=300 {
            let now = f64::from(tick) * FRAME;
            blob.update(now, LOUD);
            let outlines = blob.outlines(now);
            assert_eq!(outlines.len(), 2);
            for points in outlines {
                let ends = ends(&points);
                assert_eq!(ends.len(), 8);
                assert_eq!(ends[7], points[0]);
                assert!(ends.iter().all(|end| (40.0..=50.001).contains(&end[0].hypot(end[1]))));
            }
        }
    }

    #[test]
    fn the_morph_is_continuous_across_cycles() {
        let mut blob = Blob::new(7);
        blob.update(0., LOUD);
        let first = blob.outlines(0.)[0];
        let mut last = first;
        for tick in 1..=600 {
            let now = f64::from(tick) / 600.;
            blob.update(now, LOUD);
            let next = blob.outlines(now)[0];
            assert!((next[0][0] - last[0][0]).hypot(next[0][1] - last[0][1]) < 2.5);
            last = next;
        }
        assert_ne!(first, last);
    }

    #[test]
    fn a_brief_pause_reverses_both_rings_at_their_shown_scale() {
        let mut blob = Blob::new(7);
        blob.update(0., QUIET);
        let growing = blob.scales(0.05);
        assert!(growing[0] > 0.08 && growing[0] < 0.8);
        blob.update(0.05, Input { animated: false, ..QUIET });
        near(&blob.scales(0.05), &growing, 1e-9);
        let shrinking = blob.scales(0.2);
        assert!(shrinking[0] > 0.08 && shrinking[0] < growing[0]);
        blob.update(0.2, QUIET);
        near(&blob.scales(0.2), &shrinking, 1e-9);
        near(&blob.scales(1.), &[0.8, 0.7], 1e-9);
    }

    #[test]
    fn the_rings_spring_in_and_back() {
        let mut blob = Blob::new(7);
        blob.update(10., QUIET);
        assert_eq!(blob.scales(10.), [0.8 * 0.1, 0.7 * 0.1]);
        assert!(blob.scales(10.3)[0] > 0.8);
        assert_eq!(blob.scales(10.7), [0.8, 0.7]);
        blob.update(20., Input { animated: false, ..QUIET });
        assert_eq!(blob.scales(20.), [0.8, 0.7]);
        let frozen = blob.outlines(20.);
        assert!(blob.moving(20.5));
        assert!(!blob.moving(20.7));
        near(&blob.scales(20.7), &[0.08, 0.07], 1e-9);
        assert_eq!(blob.outlines(25.), frozen);
    }

    #[test]
    fn the_level_is_smoothed_per_frame_and_settles() {
        let mut blob = Blob::new(7);
        let circle = Input { limit: 2., ranges: CIRCLE_ONLY, ..QUIET };
        blob.update(0., circle);
        assert_eq!(blob.scales(0.), [0.5]);
        assert!(!blob.moving(0.));
        blob.update(1., Input { level: 2., ..circle });
        near(&blob.scales(1.), &[0.5], 1e-9);
        near(&blob.scales(1. + FRAME), &[0.55], 1e-9);
        near(&blob.scales(1. + 2. * FRAME), &[0.595], 1e-9);
        assert!(blob.moving(2.));
        assert!(!blob.moving(2.2));
        near(&blob.scales(2.2), &[1.], 0.001);
    }

    #[test]
    fn an_idle_blob_keeps_its_level_and_needs_no_frames() {
        let mut blob = Blob::new(7);
        let idle = Input { animated: false, ..LOUD };
        blob.update(0., idle);
        assert!(blob.scales(0.).is_empty());
        assert!(!blob.moving(0.));
        let circle = Input { ranges: CIRCLE_ONLY, ..idle };
        blob.update(1., circle);
        assert_eq!(blob.scales(1.), [0.5]);
        assert!(!blob.moving(1.));
        blob.update(2., Input { animated: true, ..circle });
        blob.update(2. + FRAME, circle);
        blob.update(3., Input { level: 0., ..circle });
        assert!(!blob.moving(3.));
        near(&blob.scales(3.), &[0.55], 1e-9);
        blob.update(4., Input { level: 0., animated: true, ..circle });
        near(&blob.scales(4. + FRAME), &[0.545], 1e-9);
    }

    #[test]
    fn a_long_pause_resumes_from_the_current_time() {
        let mut blob = Blob::new(7);
        blob.update(0., QUIET);
        blob.update(1_000_000., QUIET);
        assert!(blob.moving(1_000_000.));
        let shape = blob.outlines(1_000_000.);
        blob.update(1_000_000.1, QUIET);
        assert_ne!(blob.outlines(1_000_000.1), shape);
    }

    #[test]
    fn reduced_motion_shows_a_still_shape() {
        let mut blob = Blob::new(7);
        let still = Input { still: true, ..LOUD };
        blob.update(0., Input { level: 0.2, ..still });
        let shape = blob.outlines(0.);
        assert_eq!(blob.scales(0.), [0.8, 0.7]);
        assert!(!blob.moving(0.));
        blob.update(5., still);
        assert_eq!(blob.outlines(5.), shape);
        assert_eq!(blob.scales(5.), [0.8, 0.7]);
        blob.update(6., Input { animated: false, ..still });
        near(&blob.scales(6.), &[0.08, 0.07], 1e-9);
        assert!(!blob.moving(6.));
        blob.update(7., LOUD);
        assert!(blob.moving(7.));
        blob.update(8., still);
        assert!(!blob.moving(8.));
        assert_eq!(blob.scales(8.), [0.8, 0.7]);
    }

    #[test]
    fn reduced_motion_follows_the_view_size() {
        let mut blob = Blob::new(7);
        let still = Input { still: true, ..QUIET };
        blob.update(0., still);
        blob.update(1., Input { side: 50., ..still });
        let [x, y] = blob.outlines(1.)[0][0];
        assert!(x.hypot(y) <= 25.001);
    }

    #[test]
    fn changing_only_the_maximum_retargets_from_the_current_scale() {
        let mut blob = Blob::new(7);
        let circle = Input { ranges: CIRCLE_ONLY, ..LOUD };
        blob.update(0., circle);
        blob.update(2., Input { limit: 2., ..circle });
        near(&blob.scales(2.), &[1.], 0.001);
        assert!(blob.moving(2.));
        near(&blob.scales(4.), &[0.75], 0.001);
        assert!(!blob.moving(4.));
    }

    #[test]
    fn waves_that_shrink_to_zero_sleep_and_wake_on_the_next_reading() {
        let mut blob = Blob::new(7);
        let ranges = [[0., 0.], [0., 1.], [0., 1.]];
        blob.update(0., Input { ranges, ..QUIET });
        assert!(!blob.moving(0.));
        blob.update(1., Input { ranges, ..LOUD });
        assert!(blob.moving(1.));
        assert_eq!(blob.scales(1.5).len(), 2);
        blob.update(2., Input { ranges, ..QUIET });
        assert!(blob.moving(2.));
        assert!(!blob.moving(4.));
        assert!(blob.scales(4.).is_empty());
        blob.update(5., Input { ranges, ..LOUD });
        assert!(blob.moving(5.));
    }
}
