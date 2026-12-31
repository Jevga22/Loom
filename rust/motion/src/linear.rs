use crate::curve::{Curve, CurveKind, Preset};
use crate::geometry::{Insets, Point, Rect, Size};
use crate::number::{max, min};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Bottom,
    Center,
    Top,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub start: f64,
    pub end: f64,
}

impl Range {
    pub fn contains(&self, value: f64) -> bool {
        self.start <= value && value < self.end
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinearOptions {
    pub align: Align,
    pub round: bool,
    pub radius: Option<f64>,
    pub minimum: bool,
    pub fetching: f64,
    pub ranges: Vec<Range>,
    pub preview: Option<f64>,
    pub scrub_uses_control_width: bool,
}

#[derive(Clone, Debug)]
pub struct LinearGeometry {
    pub options: LinearOptions,
    pub height: f64,
    pub insets: Insets,
}

impl Default for LinearGeometry {
    fn default() -> Self {
        Self { options: LinearOptions::default(), height: 4.0, insets: Insets::default() }
    }
}

fn lower_pixel(value: f64, scale: f64) -> f64 {
    let scale = max(1.0, scale);
    (value * scale).floor() / scale
}

fn share(value: f64) -> f64 {
    min(max(if value.is_nan() { 0.0 } else { value }, 0.0), 1.0)
}

impl LinearGeometry {
    pub fn radius(&self) -> f64 {
        if self.options.round { self.height / 2.0 } else { 0.0 }
    }

    pub fn progress_radius(&self) -> f64 {
        self.options.radius.unwrap_or_else(|| self.radius())
    }

    pub fn container(&self, bounds: &Rect, scale: f64) -> Rect {
        let width = bounds.width() - self.insets.leading - self.insets.trailing;
        let y = match self.options.align {
            Align::Bottom => bounds.height() - self.height,
            Align::Top => 0.0,
            Align::Center => lower_pixel((bounds.height() - self.height) / 2.0, scale),
        };
        Rect::new(self.insets.leading, y, width, self.height)
    }

    pub fn fraction(&self, x: f64, bounds: &Rect, scale: f64) -> f64 {
        let container = self.container(bounds, scale);
        if container.width() > 0.0 {
            min(max(max(x - container.min_x(), 0.0) / container.width(), 0.0), 1.0)
        } else {
            0.0
        }
    }

    pub fn scrub_fraction(&self, x: f64, bounds: &Rect, scale: f64) -> f64 {
        if !self.options.scrub_uses_control_width {
            return f64::from(self.fraction(x, bounds, scale) as f32);
        }
        if bounds.width() > 0.0 { min(max((x - bounds.min_x()) / bounds.width(), 0.0), 1.0) } else { 0.0 }
    }

    pub fn progress(&self, value: f64, container: &Rect, scale: f64) -> Rect {
        let least = if self.options.minimum { self.height } else { 0.0 };
        Rect::new(0.0, 0.0, lower_pixel(max(container.width() * value, least), scale), self.height)
    }

    pub fn fetching(&self, container: &Rect, scale: f64) -> Rect {
        let width = max(0.0, lower_pixel(container.width() * self.options.fetching, scale));
        Rect::new(0.0, 0.0, width, max(0.0, self.height))
    }

    pub fn visible_ranges(&self, value: f64) -> impl Iterator<Item = &Range> {
        self.options.ranges.iter().filter(move |range| range.contains(value))
    }

    pub fn range_frame(&self, range: &Range, container: &Rect, scale: f64) -> Rect {
        let width = container.width();
        let y = lower_pixel((container.height() - self.height) / 2.0, scale);
        Rect::new(range.start * width, y, (range.end - range.start) * width, self.height)
    }

    pub fn preview(&self, value: f64, container: &Rect, scale: f64) -> Option<(Rect, bool)> {
        let preview = share(self.options.preview?);
        let width = lower_pixel(container.width() * preview, scale);
        Some((Rect::new(0.0, 0.0, width, self.height), preview <= share(value)))
    }

    pub fn scrubber(&self, size: Size, progress_width: f64, container: &Rect, bounds: &Rect, scale: f64) -> Rect {
        let middle = container.min_x() + progress_width - size.width / 2.0;
        let x = max(0.0, min(middle, container.max_x() - size.width));
        Rect { origin: Point { x, y: lower_pixel((bounds.height() - size.height) / 2.0, scale) }, size }
    }

    pub fn keeps_playback_layout(&self, from: f64, to: f64) -> bool {
        let crosses = self.options.ranges.iter().any(|range| range.contains(from) != range.contains(to));
        let passes =
            self.options.preview.map(share).is_some_and(|preview| (preview <= share(from)) != (preview <= share(to)));
        !crosses && !passes
    }

    pub fn parts(&self, value: f64, bounds: &Rect, scale: f64, scrubber: Option<Size>) -> LinearParts {
        let container = self.container(bounds, scale);
        let progress = self.progress(value, &container, scale);
        let preview = self.preview(value, &container, scale).filter(|(_, hidden)| !hidden).map(|(frame, _)| frame);
        LinearParts {
            container,
            fetching: self.fetching(&container, scale),
            preview,
            progress,
            scrubber: scrubber.map(|size| self.scrubber(size, progress.width(), &container, bounds, scale)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinearParts {
    pub container: Rect,
    pub fetching: Rect,
    pub preview: Option<Rect>,
    pub progress: Rect,
    pub scrubber: Option<Rect>,
}

impl LinearParts {
    pub fn played(mut self, fraction: f64) -> Self {
        let width = self.container.width() * fraction;
        self.progress.size.width = width;
        if let Some(scrubber) = &mut self.scrubber {
            scrubber.origin.x = self.container.min_x() + width - scrubber.width() / 2.0;
        }
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LinearGlide {
    from: LinearParts,
    to: LinearParts,
    curve: Curve,
    start: f64,
}

impl LinearGlide {
    pub fn new(from: Option<&LinearParts>, to: &LinearParts, curve: Option<Curve>, time: f64) -> Option<Self> {
        let (from, curve) = (from?, curve?);
        let is_same = from.container == to.container && from.progress == to.progress && from.scrubber == to.scrubber;
        let has_end = (curve.delay + curve.duration).is_finite();
        (has_end && !is_same).then_some(Self { from: *from, to: *to, curve, start: time })
    }

    pub fn from(&self) -> &LinearParts {
        &self.from
    }

    pub fn to(&self) -> &LinearParts {
        &self.to
    }

    pub fn width(&self) -> Option<Curve> {
        (self.from.progress.width() != self.to.progress.width()).then_some(self.curve)
    }

    pub fn scrubber(&self) -> Option<Curve> {
        if self.from.scrubber?.origin == self.to.scrubber?.origin {
            return None;
        }
        Some(Self::scrubber_curve(self.curve))
    }

    pub fn scrubber_curve(curve: Curve) -> Curve {
        let kind = match curve.kind {
            CurveKind::Spring { .. } => CurveKind::Preset(Preset::Linear),
            kind => kind,
        };
        Curve::new(kind, 0.2, 0.0)
    }

    pub fn is_over(&self, time: f64) -> bool {
        let scrubber = self.scrubber().map_or(0.0, |curve| curve.duration);
        time - self.start >= max(self.curve.delay + self.curve.duration, scrubber)
    }

    pub fn place(&self, mut parts: LinearParts, time: f64) -> LinearParts {
        let left = |curve: Option<Curve>| 1.0 - curve.map_or(1.0, |curve| curve.progress(time - self.start));
        let (from, to) = (self.from.progress.width(), self.to.progress.width());
        parts.progress.size.width = max(0.0, to + (from - to) * left(self.width()));
        if let (Some(from), Some(to)) = (self.from.scrubber, self.to.scrubber) {
            let left = left(self.scrubber());
            if let Some(scrubber) = &mut parts.scrubber {
                scrubber.origin = Point {
                    x: to.origin.x + (from.origin.x - to.origin.x) * left,
                    y: to.origin.y + (from.origin.y - to.origin.y) * left,
                };
            }
        }
        parts
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playback {
    pub duration: f64,
    pub begin: Option<f64>,
    pub offset: f64,
    pub speed: f32,
    pub seek: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LinearStep {
    Keep,
    Finish,
    Start(Playback),
}

#[derive(Clone, Copy, Debug)]
struct Applied {
    seek: Option<i64>,
    duration: f64,
    begin: f64,
    offset: f64,
    speed: f32,
    width: f64,
    scrubber: Rect,
}

impl Applied {
    fn end(&self) -> f64 {
        self.begin + (self.duration - self.offset) / f64::from(self.speed)
    }

    fn time(&self, now: f64) -> f64 {
        (now - self.begin) * f64::from(self.speed) + self.offset
    }

    fn continues(&self, next: &Self) -> bool {
        self.seek == next.seek
            && self.speed == next.speed
            && self.duration == next.duration
            && self.width == next.width
            && self.scrubber == next.scrubber
            && ((self.offset - next.offset) + (next.begin - self.begin) * f64::from(self.speed)).abs() < 0.2
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LinearPlayback {
    applied: Option<Applied>,
    source: Option<Playback>,
    started_at: Option<f64>,
}

impl LinearPlayback {
    pub fn source(&self) -> Option<&Playback> {
        self.source.as_ref()
    }

    pub fn is_playing(&self) -> bool {
        self.applied.is_some()
    }

    pub fn reposition(&mut self) {
        self.applied = None;
    }

    pub fn is_running(&self, now: f64) -> bool {
        self.applied.is_some_and(|applied| applied.speed <= 0.0 || now < applied.end())
    }

    pub fn apply(
        &mut self,
        playback: &Playback,
        now: f64,
        width: f64,
        scrubber: Rect,
        is_attached: bool,
    ) -> LinearStep {
        let is_same = self.source.as_ref() == Some(playback);
        if is_same && is_attached {
            return LinearStep::Keep;
        }
        let mut run = *playback;
        if run.begin.is_none() && is_same {
            run.begin = self.started_at;
        }
        self.source = Some(*playback);
        let next = Applied {
            seek: run.seek,
            duration: run.duration,
            begin: run.begin.unwrap_or(now),
            offset: run.offset,
            speed: run.speed,
            width,
            scrubber,
        };
        self.started_at = Some(next.begin);
        if is_attached && self.applied.is_some_and(|applied| applied.continues(&next)) {
            return LinearStep::Keep;
        }
        if next.speed > 0.0 && now >= next.end() {
            self.applied = None;
            return LinearStep::Finish;
        }
        self.applied = Some(next);
        LinearStep::Start(run)
    }

    pub fn fraction(&self, now: f64) -> f64 {
        match &self.applied {
            Some(applied) if applied.duration > 0.0 => {
                let fraction = applied.time(now) / applied.duration;
                if fraction.is_nan() { 0.0 } else { max(0.0, min(1.0, fraction)) }
            }
            _ => 1.0,
        }
    }

    pub fn until(&self, now: f64, fractions: impl IntoIterator<Item = f64>) -> Option<f64> {
        let applied = self.applied.as_ref().filter(|applied| applied.duration > 0. && applied.speed > 0.)?;
        let time = applied.time(now);
        fractions.into_iter().map(|fraction| fraction.min(1.) * applied.duration - time)
            .chain([applied.duration - time])
            .filter(|left| *left > 0.)
            .reduce(f64::min)
            .map(|left| left / f64::from(applied.speed))
            .filter(|wait| wait.is_finite())
    }

    pub fn wait(&self, now: f64, steps: f64) -> Option<f64> {
        let applied = self.applied.as_ref().filter(|applied| applied.duration > 0.0 && applied.speed != 0.0)?;
        if steps.is_nan() || steps <= 0.0 {
            return None;
        }
        let time = applied.time(now);
        let (left, early) =
            if applied.speed > 0.0 { (applied.duration - time, -time) } else { (time, time - applied.duration) };
        if left.is_nan() || left <= 0.0 {
            return None;
        }
        let distance = if early > 0.0 { early } else { min(left, applied.duration / steps) };
        Some(distance / f64::from(applied.speed).abs()).filter(|wait| wait.is_finite())
    }
}
