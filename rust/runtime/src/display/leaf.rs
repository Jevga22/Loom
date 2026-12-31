use super::affine::Affine;
use super::keyframes::{Channel, Playing as Track};
use super::motion::{FRAME, Radii, Shown, held};
use super::outline::PathSource;
use super::Rgba;
use super::scene::{Command, Effect, GradientShape, Shell, Step, UNSEEN};
use crate::layout::tree::Kind;
use crate::model::Frame;
use std::sync::Arc;

#[derive(Clone)]
pub struct LeafLoop {
    pub(super) track: Track,
    pub(super) kind: Kind,
    pub(super) rest: Frame,
    pub(super) origin: [f64; 2],
    pub(super) anchor: [f64; 2],
    pub(super) moves_anchor: bool,
    pub(super) is_mirrored: bool,
    pub(super) shown: Shown,
    pub(super) now: f64,
    pub step: Step,
    pub shade: Option<(GradientShape, Box<[(f64, Rgba)]>)>,
    pub(super) carrier: Option<Carrier>,
}

#[derive(Clone)]
pub(super) struct Carrier {
    pub track: Track,
    pub rest: [f64; 2],
    pub is_mirrored: bool,
}

impl Carrier {
    pub fn place(&self, progress: f64) -> [f64; 2] {
        let across = self.track.value(Channel::X, progress).map(|x| if self.is_mirrored { -x } else { x });
        [across.unwrap_or(self.rest[0]), self.track.value(Channel::Y, progress).unwrap_or(self.rest[1])]
    }

    fn sample(&self, time: f64) -> Option<([f64; 2], f64)> {
        let progress = self.track.progress(time)?;
        let [x, y] = self.place(progress);
        Some(([x - self.rest[0], y - self.rest[1]], self.track.rest_at(time, progress, |_| true).unwrap_or(0.)))
    }
}

fn ends(track: &Track, channel: Channel, rest: f64, is_mirrored: bool) -> [f64; 2] {
    let values = track.source.tracks().find(|(own, ..)| *own == channel).map(|(_, values, _)| values);
    let end = |of: fn(f64, f64) -> f64| values.and_then(|values| values.iter().copied().reduce(of));
    end(f64::min).zip(end(f64::max)).map_or([rest; 2], |(low, high)| if is_mirrored && channel == Channel::X { [-high, -low] } else { [low, high] })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Leaf {
    pub offset: [f64; 2],
    pub opacity: f64,
    pub step: Step,
    pub path: Option<Arc<str>>,
    pub wait: f64,
}

impl LeafLoop {
    pub fn sample(&self, elapsed: f64) -> Option<Leaf> {
        let time = self.now + elapsed;
        let progress = self.track.progress(time)?;
        let value = |channel| self.track.value(channel, progress);
        let [left, top] = self.shown.turn.offset;
        let across = value(Channel::X).map(|x| if self.is_mirrored { -x } else { x });
        let (carried, wait) = match &self.carrier {
            Some(carrier) => carrier.sample(time)?,
            None => ([0.; 2], f64::INFINITY),
        };
        let path = match &self.track.source.path {
            Some(path) => Some(path.sample(progress)?),
            None => None,
        };
        Some(Leaf {
            offset: [across.unwrap_or(left) + carried[0], value(Channel::Y).unwrap_or(top) + carried[1]],
            opacity: value(Channel::Opacity).map_or(self.shown.opacity, |value| value.clamp(0., 1.)),
            step: self.step(value(Channel::Width), value(Channel::Height)),
            path,
            wait: self.track.rest_at(time, progress, |_| true).unwrap_or(0.).min(wait).max(FRAME),
        })
    }

    fn step(&self, width: Option<f64>, height: Option<f64>) -> Step {
        let Step::Fill { color, .. } = self.step else { return self.step };
        let (x, width) = held(self.rest.x, self.rest.width, width, self.anchor[0], self.moves_anchor);
        let (y, height) = held(self.rest.y, self.rest.height, height, self.anchor[1], self.moves_anchor);
        let frame = Frame { x: x + self.origin[0], y: y + self.origin[1], width, height };
        let half = width.min(height) / 2.;
        let Radii { values, smooth } = self.shown.corners();
        let values = if self.kind == Kind::Circle { [half; 4] } else { values.map(|radius| radius.min(half)) };
        Step::Fill { shell: Shell::new(self.kind, frame, Radii { values, smooth }), color }
    }

    pub(super) fn shows(&self, commands: &[Command], paths: &[PathSource]) -> bool {
        let Some(leaf) = self.sample(0.) else { return false };
        let (pose, commands) = match commands {
            [Command { step: Step::Group { effect: Effect::Transform(pose), .. }, .. }, rest @ ..] => (*pose, rest),
            _ => (Affine::moved(0., 0.), commands),
        };
        let (opacity, commands) = match commands {
            [Command { step: Step::Group { effect: Effect::Opacity(by), .. }, .. }, rest @ ..] => (*by, rest),
            _ => (1., commands),
        };
        let [Command { step, .. }] = commands else { return false };
        let is_placed = [pose.a, pose.b, pose.c, pose.d] == [1., 0., 0., 1.]
            && (pose.tx - leaf.offset[0]).abs() < UNSEEN && (pose.ty - leaf.offset[1]).abs() < UNSEEN;
        is_placed && opacity == leaf.opacity && *step == leaf.step && match (step, leaf.path) {
            (Step::Fill { .. }, None) => true,
            (Step::Shade { .. }, None) => self.shade.is_some(),
            (Step::Path { path, fits: false, stroke, .. }, Some(shown)) => {
                paths.get(*path as usize).and_then(PathSource::text) == Some(&shown)
                    && stroke.is_none_or(|line| line.dash.count == 0 && line.trim.is_none())
            }
            _ => false,
        }
    }

    pub fn reach(&self) -> Frame {
        let ends = |channel, rest| ends(&self.track, channel, rest, self.is_mirrored);
        let [[left, right], [top, bottom]] = [(Channel::X, 0), (Channel::Y, 1)].map(|(channel, axis)| {
            let [low, high] = ends(channel, self.shown.turn.offset[axis]);
            self.carrier.as_ref().map_or([low, high], |carrier| {
                let rest = carrier.rest[axis];
                let [least, most] = self::ends(&carrier.track, channel, rest, carrier.is_mirrored);
                [low + least - rest, high + most - rest]
            })
        });
        let [[_, width], [_, height]] = [ends(Channel::Width, self.rest.width), ends(Channel::Height, self.rest.height)];
        let Frame { x, y, width, height } = match self.step(Some(width), Some(height)) {
            Step::Fill { shell, .. } | Step::Shade { shell, .. } => shell.frame,
            Step::Path { frame, stroke, .. } => {
                let line = stroke.map_or(0., |line| line.width * 5.);
                let points = self.track.source.path.iter().flat_map(|path| &path.frames).flat_map(|path| &path.points);
                let [low, high] = points.fold([[f64::MAX; 2], [f64::MIN; 2]], |[low, high], &[x, y]| {
                    [[low[0].min(x), low[1].min(y)], [high[0].max(x), high[1].max(y)]]
                });
                Frame { x: frame.x + low[0] - line, y: frame.y + low[1] - line, width: high[0] - low[0] + 2. * line, height: high[1] - low[1] + 2. * line }
            }
            _ => Frame::default(),
        };
        Frame { x: x + left, y: y + top, width: width + right - left, height: height + bottom - top }
    }
}
