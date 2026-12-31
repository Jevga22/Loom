use super::{Effect, Grid, Ink, Leaf, Paint, Playing, Rgba, Shell, Step, Theme, effects::Fields, motion::FRAME, scene::Pen, slider::put};
use crate::{
    layout::{box_model::Insets, page::input, style::COORDINATE},
    model::{Frame, Value},
    values::{Result, Values},
};
use loom_motion::{
    Align, Curve, LinearGeometry, LinearGlide, LinearOptions, LinearParts, LinearPlayback,
    Playback, Range, Rect,
};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Bar {
    options: LinearOptions,
    playback: Option<Playback>,
    scrubber: std::sync::Arc<str>,
    fetching: Ink,
    preview: Ink,
}

pub(super) struct Animation {
    pub view: super::View,
    pub time: f64,
    pub media: f64,
    pub curve: Option<Curve>,
    pub target: Frame,
}

#[derive(Default)]
pub(super) struct Motion {
    scrubbed: Option<f64>,
    run: LinearPlayback,
    pub(super) shown: Option<LinearParts>,
    pub(super) ranges: Vec<Rect>,
    pub(super) wait: Option<f64>,
    end: Option<LinearParts>,
    glide: Option<LinearGlide>,
    knob: Knob,
    line: Option<std::sync::Arc<LineLoop>>,
}

pub struct LineLoop {
    pub track: Frame,
    run: LinearPlayback,
    media: f64,
    scale: f64,
    radius: f64,
    color: Rgba,
}

impl LineLoop {
    fn width(&self, media: f64) -> f64 {
        (self.track.width * self.run.fraction(media) * self.scale).floor() / self.scale
    }

    pub fn sample(&self, elapsed: f64) -> Leaf {
        let media = self.media + elapsed;
        let frame = Frame { width: self.width(media), ..self.track };
        Leaf {
            offset: [0.; 2],
            opacity: 1.,
            step: Step::Fill { shell: rounded(frame, self.radius), color: self.color },
            path: None,
            wait: self.run.wait(media, self.track.width * self.scale).map_or(f64::INFINITY, |wait| if wait > FRAME { wait } else { 0. }),
        }
    }
}

fn rounded(frame: Frame, radius: f64) -> Shell {
    let most = frame.width.min(frame.height).max(0.) / 2.;
    Shell { frame, radii: [radius.max(0.).min(most); 4], smooth: false }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    bounds: Rect,
    track: Rect,
    progress: f64,
    playback_center: Option<f64>,
}

impl Spot {
    fn origin(&self, size: loom_motion::Size, scale: f64) -> loom_motion::Point {
        let mut origin = LinearGeometry::default()
            .scrubber(size, self.progress, &self.track, &self.bounds, scale)
            .origin;
        if let Some(center) = self.playback_center {
            origin.x = center - size.width / 2.;
        }
        origin
    }
}

#[derive(Default)]
struct Knob {
    to: Option<Spot>,
    from: Vec<(f64, Spot)>,
    curve: Option<Curve>,
    start: f64,
}

impl Knob {
    fn rest(&mut self, spot: Spot) {
        *self = Self { to: Some(spot), ..Self::default() };
    }

    fn left(&self, time: f64) -> Vec<(f64, Spot)> {
        let left = self.curve.map_or(0., |curve| 1. - curve.progress(time - self.start));
        self.from
            .iter()
            .map(|(weight, spot)| (weight * left, *spot))
            .filter(|(weight, _)| weight.abs() > 1e-4)
            .collect()
    }

    fn sample(&mut self, to: Spot, curve: Option<Curve>, time: f64) -> Option<Vec<(f64, Spot)>> {
        if self.to != Some(to) {
            let mut from = self.left(time);
            let left: f64 = from.iter().map(|(weight, _)| weight).sum();
            from.extend(self.to.map(|spot| (1. - left, spot)));
            self.curve = curve.filter(|_| !from.is_empty()).map(LinearGlide::scrubber_curve);
            (self.to, self.from, self.start) = (Some(to), from, time);
        }
        if self.curve.is_none_or(|curve| time - self.start >= curve.duration) {
            self.rest(to);
            return None;
        }
        Some(self.left(time))
    }
}

impl Motion {
    pub(super) fn preview(&mut self, fraction: Option<f64>) -> bool {
        if self.scrubbed == fraction {
            return false;
        }
        *self = Self { scrubbed: fraction, ..Self::default() };
        true
    }

    pub(super) fn keep_playback(&mut self) {
        *self = Self { run: std::mem::take(&mut self.run), ..Self::default() };
    }

    fn sample(
        &mut self,
        target: LinearParts,
        curve: Option<Curve>,
        time: f64,
        scale: f64,
    ) -> LinearParts {
        let mut parts = target;
        if self.end != Some(target) {
            let from = self
                .shown
                .map(|p| self.glide.map_or(p, |g| g.place(p, time)));
            self.glide = LinearGlide::new(from.as_ref(), &target, curve, time);
            self.end = Some(target);
        }
        if self.glide.is_some_and(|g| g.is_over(time)) {
            self.glide = None;
        }
        if let Some(glide) = self.glide {
            parts = glide.place(parts, time);
            parts.progress.size.width = (parts.progress.width() * scale).floor() / scale;
        }
        self.shown = Some(parts);
        parts
    }
}

impl Bar {
    fn read_playback(values: Values<'_>, record: Option<Value>) -> Result<Option<Playback>> {
        let Some(record @ Value::Record(_)) = record else {
            return Ok(None);
        };
        let fields = Fields { values, record };
        let Some(duration) = fields.input("duration")?.double() else {
            return Ok(None);
        };
        let begin = fields.input("begin")?.double();
        let offset = fields.input("offset")?.double().unwrap_or(0.);
        let speed = fields.input("speed")?.double().unwrap_or(1.) as f32;
        let seek = fields.input("seek")?.double().and_then(|v| {
            let t = v.trunc();
            (t.is_finite() && t >= i64::MIN as f64 && t < -(i64::MIN as f64)).then_some(t as i64)
        });
        Ok(Some(Playback {
            duration,
            begin,
            offset,
            speed,
            seek,
        }))
    }

    pub fn read(
        values: Values<'_>,
        record: Value,
        playback: Option<Value>,
        theme: &mut Theme,
    ) -> Result<Self> {
        let fields = Fields { values, record };
        let color =
            |name, theme: &mut Theme| fields.ink(fields.find(name)?.unwrap_or(Value::Null), theme);
        let mut options = LinearOptions {
            align: match fields.input("align")?.text() {
                Some("center") => Align::Center,
                Some("top") => Align::Top,
                _ => Align::Bottom,
            },
            round: fields.input("round")?.truthy(),
            radius: fields.input("radius")?.double(),
            minimum: fields.input("minimum")?.truthy(),
            fetching: fields.input("fetching")?.double().unwrap_or(0.),
            preview: fields.input("preview")?.double(),
            ..Default::default()
        };
        let coordinate = |v| -> Result<Option<f64>> {
            Ok(input(values, v)?
                .double()
                .filter(|v| !v.is_nan())
                .map(|v| v.clamp(-COORDINATE, COORDINATE)))
        };
        for item in fields.list("ranges")?.unwrap_or_default() {
            if let Value::List(pair) = item
                && let &[a, b] = values.list(*pair)?
                && let (Some(start), Some(end)) = (coordinate(a)?, coordinate(b)?)
                && start <= end
            {
                options.ranges.push(Range { start, end });
            }
        }
        Ok(Self {
            options,
            playback: Self::read_playback(values, playback)?,
            scrubber: fields.input("scrubber")?.text().unwrap_or_default().into(),
            fetching: color("fetchingColor", theme)?,
            preview: color("previewColor", theme)?,
        })
    }

    pub fn draw(
        &self,
        frame: Frame,
        padding: Insets,
        height: f64,
        fraction: f64,
        grid: Grid,
        paint: &Paint,
        theme: &Theme,
        animation: Option<Animation>,
        pen: &mut Pen<'_>,
    ) {
        let scale = grid.density().max(1.);
        let geometry = LinearGeometry {
            height,
            options: self.options.clone(),
            insets: loom_motion::Insets {
                leading: padding.leading,
                trailing: padding.trailing,
                ..Default::default()
            },
        };
        let visible = !pen.unseen;
        let is_native = pen.native_cycle();
        let mut line = None;
        let view = animation.as_ref().map(|a| a.view);
        let mut motion = animation.map(|a| {
            let state = pen.bar(a.view);
            (a, state)
        });
        let scrubbed = motion.as_ref().and_then(|(_, state)| state.scrubbed);
        let played = if scrubbed.is_none()
            && let Some(playback) = self.playback
            && let Some((animation, state)) = motion.as_mut()
        {
            let _ = state.run.apply(
                &playback,
                animation.media,
                0.,
                Rect::default(),
                state.run.is_running(animation.media),
            );
            Some(state.run.fraction(animation.media))
        } else {
            None
        };
        let fraction = scrubbed.or(played).unwrap_or(fraction);
        let layout =
            |f: Frame| geometry.parts(fraction, &Rect::new(0., 0., f.width, f.height), scale, None);
        let mut parts = layout(frame);
        let spot = |f: Frame, parts: &LinearParts, playback_center| Spot {
            bounds: Rect::new(0., 0., f.width, f.height),
            track: parts.container,
            progress: parts.progress.width(),
            playback_center,
        };
        let mut knob = spot(frame, &parts, None);
        let mut knob_from = Vec::new();
        if let Some((animation, state)) = motion {
            state.wait = None;
            if let (Some(line), Some(shown)) = (state.line.take(), &mut state.shown) {
                shown.progress.size.width = line.width(animation.media);
                if let Some(spot) = &mut state.knob.to {
                    spot.progress = shown.progress.width();
                    spot.playback_center = Some(spot.track.min_x() + spot.track.width() * line.run.fraction(animation.media));
                }
            }
            if scrubbed.is_some() {
                state.shown = Some(parts);
            } else if let Some(played) = played {
                parts = parts.played(played);
                let center = parts.container.min_x() + parts.progress.width();
                parts.progress.size.width = (parts.progress.width() * scale).floor() / scale;
                knob = spot(frame, &parts, Some(center));
                state.knob.rest(knob);
                let wait = state
                    .run
                    .wait(animation.media, parts.container.width() * scale);
                state.glide = None;
                state.end = None;
                state.shown = Some(parts);
                state.wait = wait.filter(|_| visible);
                let edges = self.options.ranges.iter().flat_map(|range| [range.start, range.end]).chain(self.options.preview);
                line = state.wait.filter(|_| !is_native && self.scrubber.is_empty() && played > 0.)
                    .and_then(|wait| Some((state.run, animation.media, wait, state.run.until(animation.media, edges)?)));
            } else {
                state.run = LinearPlayback::default();
                let target = if frame.width == animation.target.width
                    && frame.height == animation.target.height
                {
                    parts
                } else {
                    layout(animation.target)
                };
                parts = state.sample(target, animation.curve, animation.time, scale);
                if !self.scrubber.is_empty() {
                    let to = spot(animation.target, &target, None);
                    if let Some(from) = state.knob.sample(to, animation.curve, animation.time) {
                        (knob, knob_from) = (to, from);
                    }
                }
                if visible && (state.glide.is_some() || !knob_from.is_empty()) {
                    state.wait = Some(super::motion::FRAME);
                }
            }
            state.ranges.clear();
            if let Some(wait) = line.map(|(.., until)| until).or(state.wait) {
                pen.again(wait);
            }
        }
        let track = parts.container;
        let shell = |x: f64, y: f64, rect: Rect, radius: f64| rounded(
            Frame {
                x: x + rect.min_x(),
                y: y + rect.min_y(),
                width: rect.width(),
                height: rect.height(),
            },
            radius,
        );
        if track.width() > 0. && track.height() > 0. {
            let radius = geometry.radius();
            let clip = shell(frame.x, frame.y, track, radius);
            let level = pen.level();
            pen.open(Effect::Clip(clip));
            if let Some(ink) = paint.background.shown() {
                put(pen, clip, theme.rgba(ink));
            }
            let fill = |rect, radius| shell(clip.frame.x, clip.frame.y, rect, radius);
            let loaded = theme.color(self.fetching, "disabledTrack");
            put(pen, fill(parts.fetching, radius), loaded);
            for range in geometry.visible_ranges(fraction) {
                let rect = geometry.range_frame(range, &track, scale);
                if let Some(view) = view {
                    pen.bar(view).ranges.push(rect);
                }
                put(pen, fill(rect, radius), loaded);
            }
            if let Some(preview) = parts.preview
                && let Some(ink) = self.preview.shown()
            {
                put(pen, fill(preview, 0.), theme.rgba(ink));
            }
            let progress = fill(parts.progress, geometry.progress_radius());
            let color = theme.color(paint.tint, "accent");
            if is_native {
                pen.put(Step::Fill { shell: progress, color });
            } else {
                let first = pen.reached();
                put(pen, progress, color);
                if let (Some((run, media, wait, _)), Some(view)) = (line, view) {
                    let track = Frame { width: track.width(), ..progress.frame };
                    let line = std::sync::Arc::new(LineLoop { track, run, media, scale, radius: geometry.progress_radius(), color });
                    pen.bar(view).line = Some(line.clone());
                    pen.plays(first, (None, [track.x, track.y]), Playing::Line(line), wait);
                }
            }
            pen.close(level);
        }
        if !self.scrubber.is_empty() {
            pen.scrubber(
                Scrubber {
                    name: self.scrubber.clone(),
                    frame,
                    spot: knob,
                    from: knob_from,
                    scale,
                },
                frame,
            );
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Scrubber {
    name: std::sync::Arc<str>,
    frame: Frame,
    spot: Spot,
    from: Vec<(f64, Spot)>,
    scale: f64,
}

impl super::Scene {
    pub fn scrubber_name(&self, element: u32) -> Option<&str> {
        Some(&self.scrubbers.get(&element)?.name)
    }

    pub fn scrubber_frame(
        &self,
        element: u32,
        size: crate::layout::box_model::Size,
    ) -> Option<Frame> {
        let part = self.scrubbers.get(&element)?;
        let place = loom_motion::Size { width: size.width, height: size.height };
        let to = part.spot.origin(place, part.scale);
        let mut origin = to;
        for (weight, spot) in &part.from {
            let from = spot.origin(place, part.scale);
            origin.x += (from.x - to.x) * weight;
            origin.y += (from.y - to.y) * weight;
        }
        Some(Frame {
            x: part.frame.x + origin.x,
            y: part.frame.y + origin.y,
            width: size.width,
            height: size.height,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{binary::Constants, session::Input, values::Arena};

    #[test]
    fn linear_bar_retargets_from_its_current_width_and_stops_at_the_end() {
        let geometry = LinearGeometry::default();
        let bounds = Rect::new(0., 0., 101., 4.);
        let curve = Some(Curve::named("linear", 1., 0.));
        for scale in [1., 2.] {
            let mut state = Motion::default();
            let mut show = |time, value| {
                let parts = geometry.parts(value, &bounds, scale, None);
                state
                    .sample(parts, curve, time, scale)
                    .progress
                    .width()
            };
            assert_eq!(show(0., 1.), 101.);
            assert_eq!(show(1., 0.), 101.);
            let middle = (50.5 * scale).floor() / scale;
            assert_eq!(show(1.5, 0.), middle);
            assert_eq!(show(1.5, 1.), middle);
            assert_eq!(show(2., 1.), (75.75 * scale).floor() / scale);
            assert_eq!(show(2.5, 1.), 101.);
            assert!(state.glide.is_none());
        }
    }

    #[test]
    fn scrubber_stays_inside_the_track_and_snaps_the_vertical_center() {
        use crate::{display::Scene, layout::box_model::Size};
        let mut scene = Scene::default();
        let size = Size {
            width: 8.,
            height: 8.,
        };
        for (progress, x) in [(0., 12.), (15.5, 25.5), (38., 44.)] {
            scene.scrubbers.insert(
                3,
                Scrubber {
                    name: "scrubber".into(),
                    frame: Frame {
                        x: 12.,
                        y: 3.,
                        width: 40.,
                        height: 15.,
                    },
                    spot: Spot {
                        bounds: Rect::new(0., 0., 40., 15.),
                        track: Rect::new(2., 5., 38., 5.),
                        progress,
                        playback_center: None,
                    },
                    from: Vec::new(),
                    scale: 2.,
                },
            );
            assert_eq!(scene.scrubber_name(3), Some("scrubber"));
            assert_eq!(
                scene.scrubber_frame(3, size),
                Some(Frame {
                    x,
                    y: 6.5,
                    width: 8.,
                    height: 8.
                })
            );
        }
        assert!(scene.scrubber_frame(5, size).is_none());
    }

    #[test]
    fn linear_tracks_preserve_valid_buffered_intervals_and_preview_ink() {
        let constants = Constants::default();
        let mut arena = Arena::default();
        let ranges = [
            Input::List(&[Input::Double(0.2), Input::Double(0.7)]),
            Input::List(&[Input::Double(0.7), Input::Double(0.1)]),
            Input::List(&[Input::Int(0)]),
            Input::List(&[Input::Null, Input::Int(1)]),
        ];
        let record = Input::Record(&[
            ("align", Input::Text("center")),
            ("round", Input::Bool(true)),
            ("radius", Input::Int(0)),
            ("minimum", Input::Bool(true)),
            ("preview", Input::Double(0.6)),
            ("previewColor", Input::Text("#ff0000")),
            ("ranges", Input::List(&ranges)),
        ])
        .value(&constants, &mut arena)
        .unwrap();
        let mut theme = Theme::standard(false);
        let bar = Bar::read(
            Values {
                constants: &constants,
                arena: &arena,
            },
            record,
            None,
            &mut theme,
        )
        .unwrap();
        assert_eq!(bar.options.align, Align::Center);
        assert!(bar.options.round);
        assert_eq!(bar.options.radius, Some(0.));
        assert!(bar.options.minimum);
        assert_eq!(
            bar.options.ranges,
            [Range {
                start: 0.2,
                end: 0.7
            }]
        );
        assert_eq!(bar.options.preview, Some(0.6));
        assert_eq!(theme.rgba(bar.preview), [1., 0., 0., 1.]);
    }

    #[test]
    fn endless_ranges_are_clamped_and_ranges_without_a_number_are_dropped() {
        let constants = Constants::default();
        let mut arena = Arena::default();
        let ranges = [
            Input::List(&[Input::Text("-inf"), Input::Text("inf")]),
            Input::List(&[Input::Text("nan"), Input::Int(1)]),
            Input::List(&[Input::Int(0), Input::Double(f64::NAN)]),
        ];
        let record = Input::Record(&[("ranges", Input::List(&ranges))]).value(&constants, &mut arena).unwrap();
        let mut theme = Theme::standard(false);
        for (record, ranges) in [(record, vec![Range { start: -1e7, end: 1e7 }]), (Value::Null, vec![])] {
            let bar = Bar::read(Values { constants: &constants, arena: &arena }, record, None, &mut theme).unwrap();
            assert_eq!(bar.options, LinearOptions { ranges, ..Default::default() });
        }
    }

    #[test]
    fn playback_needs_a_duration_and_truncates_a_seek_that_fits() {
        let constants = Constants::default();
        let read = |fields: &[(&str, Input<'_>)]| {
            let mut arena = Arena::default();
            let record = Input::Record(fields).value(&constants, &mut arena).unwrap();
            Bar::read_playback(Values { constants: &constants, arena: &arena }, Some(record)).unwrap()
        };
        assert_eq!(read(&[("begin", Input::Int(1))]), None);
        let whole = Playback { duration: 30., begin: Some(9.), offset: 3., speed: 2., seek: Some(7) };
        let fields = [("duration", Input::Int(30)), ("speed", Input::Int(2)), ("begin", Input::Int(9)), ("seek", Input::Int(7)), ("offset", Input::Int(3))];
        assert_eq!(read(&fields), Some(whole));
        let plain = Playback { duration: 10., begin: None, offset: 0., speed: 1., seek: None };
        for (seek, whole) in [(2.9, Some(2)), (1e300, None), (-1e300, None), (f64::INFINITY, None), (f64::NAN, None)] {
            assert_eq!(read(&[("seek", Input::Double(seek)), ("duration", Input::Int(10))]), Some(Playback { seek: whole, ..plain }));
        }
    }

    #[test]
    fn linear_playback_clamps_before_begin_and_advances_on_media_clock() {
        let constants = Constants::default();
        let mut arena = Arena::default();
        let linear = Input::Record(&[("align", Input::Text("center")), ("round", Input::Bool(true))])
            .value(&constants, &mut arena)
            .unwrap();
        let clock = Input::Record(&[
            ("duration", Input::Double(180.)),
            ("begin", Input::Int(100)),
            ("offset", Input::Int(10)),
            ("speed", Input::Int(1)),
            ("seek", Input::Int(1)),
        ])
        .value(&constants, &mut arena)
        .unwrap();
        let mut theme = Theme::standard(false);
        let bar = Bar::read(
            Values {
                constants: &constants,
                arena: &arena,
            },
            linear,
            Some(clock),
            &mut theme,
        )
        .unwrap();
        assert_eq!(
            bar.playback,
            Some(Playback {
                duration: 180.,
                begin: Some(100.),
                offset: 10.,
                speed: 1.,
                seek: Some(1),
            })
        );
        let mut scene = crate::display::Scene::default();
        let frame = Frame {
            x: 0.,
            y: 0.,
            width: 180.,
            height: 12.,
        };
        let draw_at = |scene: &mut crate::display::Scene, media: f64| {
            scene.commands.clear();
            let mut pen = scene.pen(0, 0);
            bar.draw(
                frame,
                Insets::default(),
                4.,
                0.5,
                Grid { backing: 1., factor: 1. },
                &Paint::default(),
                &theme,
                Some(Animation {
                    view: super::super::View { element: 1, id: crate::identity::InstanceId(1) },
                    time: 0.,
                    media,
                    curve: None,
                    target: frame,
                }),
                &mut pen,
            );
            scene.commands.iter().rev().find_map(|c| match c.step {
                crate::display::Step::Fill { shell, .. } => Some(shell.frame.width),
                _ => None,
            })
        };
        assert_eq!(draw_at(&mut scene, 0.), None);
        assert_eq!(draw_at(&mut scene, 100.), Some(10.));
        assert_eq!(draw_at(&mut scene, 120.), Some(30.));
    }

    #[test]
    fn playback_centers_the_scrubber_before_snapping_the_progress_fill() {
        use crate::{display::Scene, layout::box_model::Size};
        let bar = Bar {
            options: LinearOptions { align: Align::Center, ..Default::default() },
            playback: Some(Playback {
                duration: 4.,
                begin: Some(0.),
                offset: 0.,
                speed: 1.,
                seek: None,
            }),
            scrubber: "knob".into(),
            fetching: Ink::NONE,
            preview: Ink::NONE,
        };
        let frame = Frame { x: 119., y: 307., width: 109., height: 12. };
        let theme = Theme::standard(false);
        for backing in [1., 2.] {
            let mut scene = Scene::default();
            for (media, center, fill) in [(0., 123.5, 0.), (1.25, 154.75, 31.), (4., 223.5, 100.)] {
                scene.commands.clear();
                bar.draw(
                    frame,
                    Insets { leading: 4.5, trailing: 4.5, ..Default::default() },
                    5.,
                    0.5,
                    Grid { backing, factor: 1. },
                    &Paint::default(),
                    &theme,
                    Some(Animation {
                        view: super::super::View { element: 1, id: crate::identity::InstanceId(1) },
                        time: 0.,
                        media,
                        curve: None,
                        target: frame,
                    }),
                    &mut scene.pen(3, 3),
                );
                assert_eq!(scene.scrubbers[&3].spot.progress, fill);
                for side in [8., 16.] {
                    let size = Size { width: side, height: side };
                    let knob = scene.scrubber_frame(3, size).unwrap();
                    assert_eq!(knob.x, center - side / 2.);
                    assert_eq!(knob.y, 313. - side / 2.);
                }
            }
        }
    }

    #[test]
    fn zero_width_bar_keeps_its_scrubber() {
        let constants = Constants::default();
        let mut arena = Arena::default();
        let record = Input::Record(&[("scrubber", Input::Text("knob"))])
            .value(&constants, &mut arena)
            .unwrap();
        let mut theme = Theme::standard(false);
        let bar = Bar::read(Values { constants: &constants, arena: &arena }, record, None, &mut theme).unwrap();
        let mut scene = crate::display::Scene::default();
        let frame = Frame { x: 65., y: 307., width: 0., height: 12. };
        let mut pen = scene.pen(4, 4);
        bar.draw(frame, Insets { leading: 4.5, trailing: 4.5, ..Default::default() }, 5., 0.25, Grid { backing: 1., factor: 1. }, &Paint::default(), &theme, None, &mut pen);
        assert_eq!(scene.scrubber_name(4), Some("knob"));
        assert!(scene.commands.iter().any(|c| matches!(c.step, crate::display::Step::Group { effect: Effect::Clip(shell), .. } if shell.radii == [0.; 4])));
        assert!(scene.commands.iter().any(|c| matches!(c.step, crate::display::Step::Fill { shell, .. } if shell.frame.x == 60.5 && shell.frame.width == 2.)));
        assert!(scene.commands.iter().any(|c| matches!(c.step, crate::display::Step::Content(_))));
    }
}
