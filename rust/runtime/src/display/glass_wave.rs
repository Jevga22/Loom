use super::{
    Ink, Rgba, Theme,
    effects::Fields,
    motion::FRAME,
    remembered::locked,
    scene::{GradientShape, Pen, SceneGradient, Shell, Step},
};
use crate::{
    model::{Frame, TableRange, Value},
    session::EvaluatedProperty,
    values::{Result, Values},
};
use loom_glass::{
    wave::{DiscModel, WaveFields, WaveModel, WaveSpec},
    wave_rules::{self, WaveColors, WaveShapes},
};
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Wave {
    spec: WaveSpec,
    pub level: f64,
    pub colors: [Ink; 2],
}

impl Wave {
    pub(super) fn read(
        values: Values<'_>,
        props: &[EvaluatedProperty],
        theme: &mut Theme,
    ) -> Result<Self> {
        let property = |key| {
            props
                .iter()
                .rev()
                .find(|p| p.key == key && p.action.is_none())
                .map_or(Value::Null, |p| p.value)
        };
        let fields = Fields {
            values,
            record: property(279),
        };
        let number = |name| -> Result<_> { Ok(fields.find(name)?.and_then(|v| values.double(v))) };
        let animated = fields.find("animated")?.unwrap_or(Value::Null);
        let spec = WaveSpec::new(WaveFields {
            rest: number("rest")?,
            max: number("max")?,
            crests: number("crests")?,
            amplitude: number("amplitude")?,
            travel: number("travel")?,
            disc: number("disc")?,
            flat: values.truth(fields.find("flat")?.unwrap_or(Value::Null))?,
            animated: Some(animated == Value::Null || values.truth(animated)?),
            seed: fields.find("seed")?.and_then(|v| values.integer(v)),
        });
        let colors = fields.list("colors")?.unwrap_or_default();
        let first = colors.first().copied().unwrap_or(Value::Null);
        let colors = [
            fields.ink(first, theme)?,
            fields.ink(colors.get(1).copied().unwrap_or(first), theme)?,
        ];
        let level = values
            .double(property(30))
            .filter(|x| x.is_finite())
            .unwrap_or_default();
        Ok(Self {
            spec,
            level,
            colors,
        })
    }

    pub(super) fn seeded(&self, seed: Option<i64>) -> WaveSpec {
        WaveSpec {
            seed: self.spec.seed.or(seed),
            ..self.spec
        }
    }
}

type Point = [f64; 2];

#[derive(Clone, Copy, Debug, Default)]
pub struct Arc {
    pub start: Point,
    pub out: Point,
    pub into: Point,
    pub end: Point,
}

fn mix<const N: usize>(a: &[f64; N], b: &[f64; N], t: f64) -> [f64; N] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

impl Arc {
    fn bounds(self) -> [f64; 2] {
        let [p0, p1, p2, p3] = [self.start, self.out, self.into, self.end].map(|p| p[0]);
        let mut low = p0.min(p3);
        let mut high = p0.max(p3);
        let a = 3. * (-p0 + 3. * p1 - 3. * p2 + p3);
        let b = 6. * (p0 - 2. * p1 + p2);
        let c = 3. * (p1 - p0);
        let mut sample = |t: f64| {
            if t > 0. && t < 1. {
                let u = 1. - t;
                let x = u * u * u * p0 + 3. * u * u * t * p1 + 3. * u * t * t * p2 + t * t * t * p3;
                low = low.min(x);
                high = high.max(x);
            }
        };
        if a.abs() < 1e-12 {
            if b.abs() > 1e-12 {
                sample(-c / b);
            }
        } else {
            let d = b * b - 4. * a * c;
            if d >= 0. {
                let root = d.sqrt();
                sample((-b - root) / (2. * a));
                sample((-b + root) / (2. * a));
            }
        }
        [low, high]
    }
}

fn length(a: Point, b: Point) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn outline<const N: usize>(points: [Point; N], handle: f64, closed: bool) -> [Arc; N] {
    std::array::from_fn(|i| {
        let point = |j: usize| points[if closed { j % N } else { j.min(N - 1) }];
        let start = points[i];
        let end = point(i + 1);
        let reach = handle * length(start, end);
        let toward = |a: Point, b: Point| {
            let k = reach / length(a, b).max(f64::MIN_POSITIVE);
            [(b[0] - a[0]) * k, (b[1] - a[1]) * k]
        };
        let out = toward(
            if i > 0 {
                points[i - 1]
            } else if closed {
                points[N - 1]
            } else {
                start
            },
            end,
        );
        let into = toward(start, point(i + 2));
        Arc {
            start,
            end,
            out: [start[0] + out[0], start[1] + out[1]],
            into: [end[0] - into[0], end[1] - into[1]],
        }
    })
}

#[derive(Default)]
pub struct Crest {
    pub arcs: Vec<Arc>,
    pub range: [f64; 2],
    pub opacity: f64,
}

#[derive(Clone, Copy)]
pub enum WaveArea {
    Disc { center: [f64; 2] },
    Bar { width: f64, rest: f64, amplitude: f64 },
}

impl WaveArea {
    pub fn arc_count(self) -> usize {
        match self {
            Self::Disc { .. } => DiscModel::POINT_COUNT,
            Self::Bar { .. } => WaveModel::POINT_COUNT - 1,
        }
    }

    pub fn parameter_count(self) -> usize {
        match self {
            Self::Disc { .. } => 3 * (4 * DiscModel::POINT_COUNT + 2) + 2,
            Self::Bar { .. } => 3 * (4 * WaveModel::POINT_COUNT + 2) + 4,
        }
    }

    pub fn crest(self, values: &[f32], index: usize, arcs: &mut [Arc]) -> Option<([f64; 2], f64)> {
        if index >= 3 || arcs.len() != self.arc_count() || values.len() != self.parameter_count() {
            return None;
        }
        Some(match self {
            Self::Disc { .. } => self.shape::<{ DiscModel::POINT_COUNT }>(values, index, arcs),
            Self::Bar { .. } => self.shape::<{ WaveModel::POINT_COUNT }>(values, index, arcs),
        })
    }

    fn shape<const N: usize>(
        self,
        values: &[f32],
        index: usize,
        arcs: &mut [Arc],
    ) -> ([f64; 2], f64) {
        let stride = 4 * N + 2;
        let closed = matches!(self, Self::Disc { .. });
        let chunk = &values[index * stride..(index + 1) * stride];
        let size = f64::from(values[values.len() - 2]) * f64::from(chunk[4 * N + 1]);
        let handle = if closed {
            f64::from(values[values.len() - 1])
        } else {
            0.5
        };
        let make = |offset: usize| {
            outline::<N>(
                std::array::from_fn(|i| {
                    let x = f64::from(chunk[offset + i * 2]);
                    let y = f64::from(chunk[offset + i * 2 + 1]);
                    match self {
                        Self::Disc { center } => [center[0] + x * size, center[1] + y * size],
                        Self::Bar { width, rest, amplitude } => [x * width, rest + y * amplitude],
                    }
                }),
                handle,
                closed,
            )
        };
        let t = f64::from(chunk[4 * N]);
        let (mut range, opacity) = match self {
            Self::Disc { .. } => ([f64::INFINITY, f64::NEG_INFINITY], wave_rules::DISC_ALPHAS[index]),
            Self::Bar { width, .. } => ([0., width], wave_rules::BAR_ALPHAS[index]),
        };
        for (arc, (a, b)) in arcs.iter_mut().zip(make(0).into_iter().zip(make(2 * N))) {
            *arc = Arc {
                start: mix(&a.start, &b.start, t),
                out: mix(&a.out, &b.out, t),
                into: mix(&a.into, &b.into, t),
                end: mix(&a.end, &b.end, t),
            };
            if closed {
                let [low, high] = arc.bounds();
                range = [range[0].min(low), range[1].max(high)];
            }
        }
        (range, opacity)
    }
}

pub trait WavePath {
    fn begin(&mut self, point: [f64; 2]);
    fn line(&mut self, x: f64, y: f64);
    fn cubic(&mut self, a: [f64; 2], b: [f64; 2], end: [f64; 2]);
    fn shadow_fill(&mut self, alpha: f64);

    fn crest(&mut self, wave: &Sample, i: usize, crest: &Crest, width: f64, alpha: f64) -> bool {
        if wave.disc {
            let Some(arc) = crest.arcs.first() else {
                return false;
            };
            self.begin(arc.start);
            for arc in &crest.arcs {
                self.cubic(arc.out, arc.into, arc.end);
            }
        } else {
            if i == 0 {
                self.shadow(crest, width, wave.edge, wave.rest, alpha);
            }
            self.outline(crest, width, wave.edge, wave.rest);
        }
        true
    }

    fn edge(&mut self, crest: &Crest, dy: f64) {
        let lower = |[x, y]: [f64; 2]| [x, y + dy];
        for a in crest.arcs.iter().rev() {
            self.cubic(lower(a.into), lower(a.out), lower(a.start));
        }
    }
    fn shadow(&mut self, crest: &Crest, width: f64, x: f64, rest: f64, alpha: f64) {
        const STEPS: [f64; 9] = [
            -1.593, -0.967, -0.589, -0.282, 0., 0.282, 0.589, 0.967, 1.593,
        ];
        for (i, step) in STEPS.into_iter().enumerate() {
            let dy = 2. + step * 6.;
            let side = rest + dy.max(0.);
            let left = x * (1. - (i as f64 + 0.5) / STEPS.len() as f64 / 2.);
            self.begin([width - x, rest]);
            self.line(width - left, rest);
            self.line(width - left, side);
            self.line(width - x, side);
            self.line(width - x, rest + dy);
            self.edge(crest, dy);
            self.line(x, side);
            self.line(left, side);
            self.line(left, rest);
            self.line(x, rest);
            self.shadow_fill(0.07 / STEPS.len() as f64 * alpha);
        }
    }
    fn outline(&mut self, crest: &Crest, width: f64, x: f64, rest: f64) {
        let y = rest.min(width) * 0.5;
        let k = 0.4477152501;
        self.begin([x, 0.]);
        self.line(width - x, 0.);
        self.cubic([width - x * k, 0.], [width, y * k], [width, y]);
        self.line(width, rest - y);
        self.cubic(
            [width, rest - y * k],
            [width - x * k, rest],
            [width - x, rest],
        );
        self.edge(crest, 0.);
        self.cubic([x * k, rest], [0., rest - y * k], [0., rest - y]);
        self.line(0., y);
        self.cubic([0., y * k], [x * k, 0.], [x, 0.]);
    }
}

#[derive(Default)]
pub struct Sample {
    pub colors: [Rgba; 2],
    pub disc: bool,
    pub rest: f64,
    pub edge: f64,
    pub crests: Vec<Crest>,
}

#[derive(Default)]
pub struct Motion {
    pub instance: u32,
    pub sample: Sample,
    flow: std::sync::Arc<Mutex<Flow>>,
}

#[derive(Default)]
struct Flow {
    spec: WaveSpec,
    ends: [Rgba; 2],
    moods: (bool, bool),
    frame: Frame,
    time: Option<f64>,
    shapes: WaveShapes,
    colors: WaveColors<Rgba, Rgba>,
}

pub struct WaveLoop {
    pub frame: Frame,
    flow: std::sync::Arc<Mutex<Flow>>,
    now: f64,
}

impl WaveLoop {
    pub fn sample(&self, elapsed: f64) -> (Sample, f64) {
        let mut sample = Sample::default();
        let moves = locked(&self.flow).show(self.now + elapsed, &mut sample);
        (sample, if moves { FRAME } else { f64::INFINITY })
    }
}

impl Motion {
    pub fn update(&mut self, spec: WaveSpec, level: f64, ends: [Rgba; 2], time: f64, moods: (bool, bool), frame: Frame) -> bool {
        let mut flow = locked(&self.flow);
        let previous = std::mem::replace(&mut flow.spec, spec);
        flow.shapes.configure(&spec, &previous);
        if flow.shapes.hears(level) {
            flow.shapes.set_level(level, &spec);
        }
        (flow.ends, flow.moods, flow.frame) = (ends, moods, frame);
        flow.show(time, &mut self.sample)
    }

    pub(super) fn playing(&self, frame: Frame, now: f64) -> WaveLoop {
        WaveLoop { frame, flow: self.flow.clone(), now }
    }
}

impl Flow {
    fn show(&mut self, time: f64, sample: &mut Sample) -> bool {
        let Self { spec, ends, moods: (still, active), frame, .. } = *self;
        let flows = || {
            wave_rules::should_animate_wave(
                spec.flat,
                || still,
                self.shapes.disc().map(DiscModel::is_settled),
                spec.animated,
                || active,
            )
        };
        if let Some(last) = self.time.replace(time)
            && time > last
        {
            let seconds = wave_rules::step(time - last);
            if flows() {
                self.shapes.advance(seconds);
            }
            self.colors.advance(seconds);
        }
        self.colors.change(ends.to_vec(), !still);
        self.colors.show(ends.to_vec(), mix);
        sample.colors.copy_from_slice(self.colors.shown());
        sample.disc = spec.disc.is_some();
        sample.rest = spec.rest;
        sample.edge = spec.edge_inset(frame.width) * frame.width;
        if spec.flat && !sample.disc {
            sample.crests.clear();
        } else if let Some(values) = self.shapes.parameters(frame.width, &spec) {
            let count = if spec.flat { 1 } else { spec.crests };
            sample.crests.resize_with(count, Crest::default);
            let area = if sample.disc {
                WaveArea::Disc { center: [frame.width * 0.5, frame.height * 0.5] }
            } else {
                WaveArea::Bar { width: frame.width, rest: spec.rest, amplitude: spec.amplitude }
            };
            for (crest, index) in sample.crests.iter_mut().zip(3 - count..3) {
                crest.arcs.resize(area.arc_count(), Arc::default());
                if let Some((range, opacity)) = area.crest(&values, index, &mut crest.arcs) {
                    crest.range = range;
                    crest.opacity = opacity;
                }
            }
        }
        wave_rules::should_animate_wave(
            spec.flat,
            || still,
            self.shapes.disc().map(DiscModel::is_settled),
            spec.animated,
            || active,
        ) || self.colors.is_fading()
    }
}

pub struct Bar {
    pub frame: Frame,
    pub colors: [Rgba; 2],
    pub radius: f64,
}
impl Sample {
    pub fn flat_bar(&self, mut frame: Frame) -> Option<Bar> {
        if self.disc || !self.crests.is_empty() {
            return None;
        }
        frame.height = frame.height.min(self.rest);
        let [mut first, mut last] = self.colors;
        first[3] = 1.;
        last[3] = 1.;
        Some(Bar {
            frame,
            colors: [first, mix(&first, &last, 0.5)],
            radius: frame.height.min(frame.width) * 0.5,
        })
    }
}
impl Bar {
    pub(super) fn draw(self, pen: &mut Pen<'_>) {
        let start = pen.stops().len() as u32;
        let [first, last] = self.colors;
        pen.stops().extend([(0., first), (1., last)]);
        let gradient = pen.shade(SceneGradient {
            shape: GradientShape::Linear { angle: 90. },
            stops: TableRange { start, count: 2 },
        });
        pen.put(Step::Shade {
            shell: Shell {
                frame: self.frame,
                radii: [self.radius; 4],
                smooth: false,
            },
            gradient,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(disc: Option<f64>, flat: bool) -> WaveSpec {
        WaveSpec::new(WaveFields {
            disc,
            flat,
            seed: Some(1),
            ..Default::default()
        })
    }
    const MOVES: (bool, bool) = (false, true);
    const STILL: (bool, bool) = (true, true);
    const COLORS: [Rgba; 2] = [[1., 0., 0., 0.2], [0., 0., 1., 0.8]];
    fn frame() -> Frame {
        Frame {
            x: 12.,
            y: 12.,
            width: 616.,
            height: 85.,
        }
    }

    #[test]
    fn bar_keeps_its_edges_between_frames_and_changes_only_when_time_advances() {
        let mut state = Motion::default();
        let wave = wave(None, false);
        let mut update = |time| {
            assert!(state.update(wave, 0.3, COLORS, time, MOVES, frame()));
            assert_eq!(state.sample.edge, 17.5);
            assert_eq!(state.sample.crests.len(), 3);
            let crest = &state.sample.crests[0];
            assert_eq!(crest.arcs.len(), 5);
            assert_eq!(crest.range, [0., 616.]);
            crest.arcs[1].start
        };
        assert_eq!(update(0.), update(0.));
        assert_ne!(update(0.), update(0.05));
        assert!(!state.update(wave, 0.3, COLORS, 0.1, (false, false), frame()));
    }

    #[test]
    fn disc_closes_each_outline_and_flat_keeps_only_the_opaque_one() {
        let mut state = Motion::default();
        for flat in [false, true] {
            let wave = wave(Some(88.), flat);
            state.update(wave, 0.3, COLORS, 0., MOVES, frame());
            let crests = &state.sample.crests;
            assert_eq!(crests.len(), if flat { 1 } else { 3 });
            assert_eq!(crests.last().unwrap().opacity, 1.);
            for crest in crests {
                assert_eq!(crest.arcs.len(), 8);
                assert_eq!(crest.arcs[0].start, crest.arcs[7].end);
                for arc in &crest.arcs {
                    assert!((crest.range[0]..=crest.range[1]).contains(&arc.start[0]));
                }
            }
        }
    }

    #[test]
    fn flat_bar_clamps_the_radius_and_reduced_motion_skips_the_fade() {
        let mut state = Motion::default();
        let wave = wave(None, true);
        assert!(!state.update(wave, 0.3, COLORS, 0., STILL, frame()));
        let bar = state
            .sample
            .flat_bar(Frame {
                height: 9.,
                ..frame()
            })
            .unwrap();
        assert_eq!(bar.radius, 4.5);
        assert_eq!(bar.colors, [[1., 0., 0., 1.], [0.5, 0., 0.5, 1.]]);
        let colors = [COLORS[1], COLORS[0]];
        assert!(!state.update(wave, 0.3, colors, 0.01, STILL, frame()));
        assert_eq!(state.sample.colors, colors);
    }

    #[test]
    fn a_bar_moves_only_in_an_active_app_and_a_disc_moves_until_it_rests() {
        let mut state = Motion::default();
        let bar = wave(None, false);
        let mut moves = |time, active| state.update(bar, 1., COLORS, time, (false, active), frame());
        assert_eq!([moves(0., false), moves(1., true), moves(9., true), moves(10., false)], [false, true, true, false]);
        let mut state = Motion::default();
        let disc = wave(Some(40.), false);
        assert!(state.update(disc, 1., COLORS, 0., (false, false), frame()));
        let still = WaveSpec { animated: false, ..bar };
        assert!(!Motion::default().update(still, 1., COLORS, 0., MOVES, frame()));
    }

    #[test]
    fn a_color_change_fades_by_the_time_drawn_and_a_late_frame_counts_for_50_ms() {
        let mut state = Motion::default();
        let still = WaveSpec { animated: false, ..wave(None, false) };
        let (black, white) = ([[0., 0., 0., 1.]; 2], [[1.; 4]; 2]);
        let mut show = |colors, time| (state.update(still, 0., colors, time, MOVES, frame()), state.sample.colors[0][0]);
        assert_eq!(show(black, 0.), (false, 0.));
        assert_eq!(show(white, 1.), (true, 0.));
        let shown = [1.03, 1.06, 1.09, 1.12, 1.15].map(|time| show(white, time));
        assert!(shown[4].0 && (shown[4].1 - 0.5).abs() < 1e-9);
        assert!((show(white, 9.).1 - 2. / 3.).abs() < 1e-9);
        let rest = [9.05, 9.11, 9.2].map(|time| show(white, time));
        assert_eq!(rest[2], (false, 1.));
    }

    #[test]
    fn crests_join_the_ends_of_the_bar() {
        let mut state = Motion::default();
        let spec = wave(None, false);
        for i in 0..40 {
            state.update(spec, 1., COLORS, f64::from(i) / 60., MOVES, Frame { width: 400., height: 100., ..Frame::default() });
        }
        for (crest, opacity) in state.sample.crests.iter().zip(wave_rules::BAR_ALPHAS) {
            assert_eq!((crest.arcs.len(), crest.opacity), (5, opacity));
            for (point, end) in [(crest.arcs[0].start, [17.5, 35.]), (crest.arcs[4].end, [382.5, 35.])] {
                assert!((point[0] - end[0]).abs() < 0.001 && (point[1] - end[1]).abs() < 0.001);
            }
            assert!(crest.arcs.windows(2).all(|pair| pair[0].end == pair[1].start));
        }
        let area = WaveArea::Bar { width: 400., rest: 35., amplitude: 20. };
        let values = WaveModel::new(3, Some(7)).parameters(400., &spec);
        let mut arcs = [Arc::default(); 5];
        assert!(area.crest(&values[..81], 0, &mut arcs).is_none());
        assert!(area.crest(&values, 3, &mut arcs).is_none());
        assert!(area.crest(&values, 0, &mut arcs[..4]).is_none());
    }

    #[test]
    fn a_disc_takes_its_range_from_the_curves_and_not_from_the_points() {
        let knots = [1., -1., 1., 1., 0.5, 1., -0.5, 1., -1., 1., -1., -1., -0.5, -1., 0.5, -1.];
        let ring: Vec<f32> = knots.iter().chain(&knots).copied().chain([0., 1.]).collect();
        let values: Vec<f32> = ring.iter().cycle().take(3 * ring.len()).copied().chain([1., 0.5]).collect();
        let mut arcs = [Arc::default(); 8];
        let ([low, high], opacity) = WaveArea::Disc { center: [10., 10.] }.crest(&values, 2, &mut arcs).unwrap();
        assert_eq!(opacity, 1.);
        assert!((low - (9. - 0.75 / 17_f64.sqrt())).abs() < 1e-12);
        assert!((high - (11. + 0.75 / 17_f64.sqrt())).abs() < 1e-12);
    }

    #[test]
    fn gradient_span_uses_the_cubic_extrema() {
        let arc = Arc {
            start: [0.; 2],
            end: [0.; 2],
            out: [4., 0.],
            into: [4., 1.],
        };
        assert_eq!(arc.bounds(), [0., 3.]);
        let turn = Arc {
            start: [10., 0.],
            out: [-10., 5.],
            into: [30., 10.],
            end: [10., 15.],
        };
        let [low, high] = turn.bounds();
        assert!(low < 10. && high > 10.);
        assert!((low - (10. - 10. / 3_f64.sqrt())).abs() < 1e-12);
        assert!((high - (10. + 10. / 3_f64.sqrt())).abs() < 1e-12);
    }
}
