use crate::number::{max, min};
use crate::transforms::{Affine, Matrix};
use crate::{Point, Rect, Size, bezier};
pub const CENTER: Point = Point { x: 0.5, y: 0.5 };
fn ratios(old: Size, new: Size) -> Option<Point> {
    if ![old.width, old.height, new.width, new.height].iter().all(|&v| v > 0.5) {
        return None;
    }
    let x = old.width / new.width;
    let y = old.height / new.height;
    (x.is_finite() && y.is_finite() && x > 0. && y > 0.).then_some(Point { x, y })
}
pub fn uniform(old: Size, new: Size, tolerance: f64) -> bool {
    ratios(old, new).is_some_and(|p| (p.x - p.y).abs() <= tolerance * max(p.x, p.y))
}
pub fn anchor(r: Rect, p: Point) -> Point {
    Point { x: r.min_x() + r.width() * p.x, y: r.min_y() + r.height() * p.y }
}
fn extent(r: Rect) -> Size {
    Size { width: r.width(), height: r.height() }
}
pub fn flip(old: Rect, new: Rect, p: Point) -> Option<Affine> {
    let ratio = ratios(extent(old), extent(new))?;
    let a = anchor(old, p);
    let b = anchor(new, p);
    Some(Affine([ratio.x, 0., 0., ratio.y, a.x - b.x, a.y - b.y]))
}
pub fn maps(point: Point, new: Rect, old: Rect, p: Point) -> Option<Point> {
    let ratio = ratios(extent(old), extent(new))?;
    let a = anchor(old, p);
    let b = anchor(new, p);
    Some(Point { x: a.x + (point.x - b.x) * ratio.x, y: a.y + (point.y - b.y) * ratio.y })
}
pub fn visual_radius(model: f64, scale: f64) -> f64 {
    model * max(scale, 0.)
}
pub fn model_radius(visual: f64, scale: f64) -> f64 {
    if scale > 0.0001 && scale.is_finite() { visual / scale } else { visual }
}
pub fn radius_samples(from: f64, to: f64, start: f64, end: f64, count: usize) -> impl Iterator<Item = f64> {
    let n = count.max(2);
    (0..n).map(move |i| {
        let t = i as f64 / (n - 1) as f64;
        model_radius(from + (to - from) * t, start + (end - start) * t)
    })
}
pub fn frames_match(a: Rect, b: Rect, tolerance: f64) -> bool {
    [(a.min_x(), b.min_x()), (a.min_y(), b.min_y()), (a.width(), b.width()), (a.height(), b.height())]
        .iter()
        .all(|(x, y)| (x - y).abs() <= tolerance)
}
#[derive(Debug, PartialEq)]
pub struct ZoomMotion {
    pub transform: Affine,
    pub radius: Option<(f64, f64, bool)>,
}
impl ZoomMotion {
    pub fn new(old: Rect, new: Rect, anchor: Point, axis: Point, presented: f64, target: Option<f64>) -> Option<Self> {
        let transform = flip(old, new, anchor)?;
        let radius = target.map(|r| {
            let visual = presented * max(axis.x.hypot(axis.y), 0.0001);
            let start = model_radius(visual, max(transform.0[0], 0.0001));
            let end = min(r, min(new.width(), new.height()) / 2.);
            (start, end, (visual - end).abs() > 0.01 || (start - end).abs() > 0.01)
        });
        Some(Self { transform, radius })
    }
}
pub struct ZoomGroup {
    pub old: Rect,
    pub new: Rect,
}
impl ZoomGroup {
    pub fn before_move(&self, r: Rect) -> Rect {
        r.moved(self.old.min_x() - self.new.min_x(), self.old.min_y() - self.new.min_y())
    }
    pub fn descendant_start(&self, old: Rect, new: Rect) -> Option<Rect> {
        let map = |r: Rect, a, b| {
            let point = |x, y| maps(Point { x, y }, a, b, CENTER);
            match (point(r.min_x(), r.min_y()), point(r.max_x(), r.max_y())) {
                (Some(p), Some(q)) => Rect::new(p.x, p.y, q.x - p.x, q.y - p.y),
                _ => r,
            }
        };
        (!frames_match(map(new, self.new, self.old), old, 0.51)).then(|| map(old, self.old, self.new))
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    X,
    Y,
}
impl Axis {
    pub fn path(self) -> &'static str {
        if self == Self::X { "position.x" } else { "position.y" }
    }
    pub fn suffix(self) -> &'static str {
        if self == Self::X { ".x" } else { ".y" }
    }
    pub fn value(self, p: Point) -> f64 {
        if self == Self::X { p.x } else { p.y }
    }
}
pub fn follows(repeats: f32, stays: bool, own: bool) -> bool {
    own || repeats <= 1. && !stays
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FollowGeometry {
    pub scale: Point,
    pub pivot: Point,
}
impl FollowGeometry {
    pub fn new(origin: Point, x: Point, y: Point, source: Point, follower: Point) -> Self {
        Self {
            scale: Point { x: x.x - origin.x, y: y.y - origin.y },
            pivot: Point { x: source.x - follower.x, y: source.y - follower.y },
        }
    }
    pub fn offset(self, value: f64, rest: f64, axis: Axis) -> f64 {
        (value - rest) * axis.value(self.scale)
    }
    pub fn relative(self, mut m: Matrix) -> Matrix {
        m.0[12] *= self.scale.x;
        m.0[13] *= self.scale.y;
        m.anchored(Point::default(), 0., Rect { origin: self.pivot, ..Rect::ZERO })
    }
    pub fn scaled(self, x: f64, y: f64) -> Matrix {
        self.relative(Matrix::affine(Affine([x, 0., 0., y, 0., 0.])))
    }
    pub fn scaled_to(self, value: f64, rest: f64, x: bool, y: bool) -> Matrix {
        let share = value / if rest == 0. { 1. } else { rest };
        self.scaled(if x { share } else { 1. }, if y { share } else { 1. })
    }
    pub fn turned(self, angle: f64) -> Matrix {
        self.relative(Matrix::affine(Affine::rotation(if self.scale.x * self.scale.y < 0. { -angle } else { angle })))
    }
}
#[derive(Default, Clone, Copy)]
pub struct FollowedMove {
    pub offset: Point,
}
impl FollowedMove {
    pub fn position(&mut self, from: Point, to: Point) {
        self.offset.x += from.x - to.x;
        self.offset.y += from.y - to.y
    }
    pub fn bounds(&mut self, a: Rect, b: Rect, mut anchor: Point, center: bool) {
        if center {
            anchor.x -= 0.5;
            anchor.y -= 0.5
        }
        self.offset.x -= (a.width() - b.width()) * anchor.x + (a.min_x() - b.min_x());
        self.offset.y -= (a.height() - b.height()) * anchor.y + (a.min_y() - b.min_y());
    }
    pub fn start_offsets(self, g: FollowGeometry) -> impl Iterator<Item = (Axis, f64)> {
        [Axis::X, Axis::Y]
            .into_iter()
            .map(move |a| (a, g.offset(a.value(self.offset), 0., a)))
            .filter(|(_, v)| v.abs() >= 0.01)
    }
}
fn turn_segment(turn: f64, curves: &[[f64; 4]], i: usize) -> ([f64; 4], bool, usize) {
    let line = [0., 0., 1., 1.];
    let curve = curves.get(i).or_else(|| curves.last()).copied().unwrap_or(line);
    let linear = curve == line;
    let steps = if turn == 0. {
        1
    } else {
        ((turn.abs() / (std::f64::consts::PI / 48.)).ceil() as usize).clamp(if linear { 2 } else { 8 }, 48)
    };
    (curve, linear, steps)
}

pub fn followed_turn_size(stops: &[f64], curves: &[[f64; 4]]) -> usize {
    if stops.len() < 2 { return 0; }
    stops.windows(2).enumerate().try_fold(1usize, |n, (i, v)| n.checked_add(turn_segment(v[1] - v[0], curves, i).2)).unwrap_or(0)
}

pub fn followed_turn<'a>(
    stops: &'a [f64],
    times: Option<&'a [f64]>,
    rest: f64,
    curves: &'a [[f64; 4]],
) -> Option<impl Iterator<Item = (f64, f64)> + 'a> {
    let n = stops.len();
    if n < 2 {
        return None;
    }
    let keys = times.filter(|t| t.len() == n);
    let key = move |i: usize| keys.map_or_else(|| i as f64 / (n - 1) as f64, |t| t[i]);
    let first = (stops[0] - rest, key(0));
    let mut cached = None;
    let mut samples = [0.; 48];
    let segments = stops.windows(2).enumerate().flat_map(move |(i, v)| {
        let turn = v[1] - v[0];
        let (curve, linear, steps) = turn_segment(turn, curves, i);
        let start = key(i);
        let span = key(i + 1) - start;
        if !linear && cached != Some((curve, steps)) {
            for (j, sample) in samples.iter_mut().take(steps).enumerate() {
                *sample = bezier(curve, (j + 1) as f64 / steps as f64);
            }
            cached = Some((curve, steps));
        }
        (1..=steps).map(move |step| {
            let t = step as f64 / steps as f64;
            let eased = if linear { t } else { samples[step - 1] };
            (v[0] + turn * eased - rest, start + span * t)
        })
    });
    Some(std::iter::once(first).chain(segments))
}
pub fn next_opacity(value: f32, shown: impl FnOnce() -> f32, held: &mut Option<f32>) -> Option<f32> {
    if value == 1. && held.is_none() {
        return None;
    }
    *held = (value != 1.).then_some(value);
    (shown() != value).then_some(value)
}
pub struct FollowedLevels {
    pub still: f32,
    moving: Option<f32>,
}
impl Default for FollowedLevels {
    fn default() -> Self {
        Self { still: 1., moving: None }
    }
}
impl FollowedLevels {
    pub fn rest(&self) -> f32 {
        self.still * self.moving.unwrap_or(1.)
    }
    pub fn add(&mut self, level: f32, moves: impl FnOnce() -> bool) -> bool {
        if self.moving.is_none() && moves() {
            self.moving = Some(level);
            true
        } else {
            self.still *= level;
            false
        }
    }
}
