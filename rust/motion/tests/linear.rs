mod common;

use common::assert_near;
use loom_motion::*;

const KNOB: Option<Size> = Some(Size { width: 10.0, height: 6.0 });
const WIDE: Rect = Rect::new(0.0, 0.0, 210.0, 21.0);
const PLAYBACK: Playback = Playback { duration: 10.0, begin: Some(100.0), offset: 0.0, speed: 1.0, seek: None };

fn linear() -> Curve {
    Curve::named("linear", 0.4, 0.0)
}

fn range(start: f64, end: f64) -> Range {
    Range { start, end }
}

fn insets(leading: f64, trailing: f64) -> Insets {
    Insets { leading, trailing, ..Insets::default() }
}

fn geometry(options: LinearOptions) -> LinearGeometry {
    LinearGeometry { options, height: 4.0, insets: insets(4.0, 6.0) }
}

fn plain() -> LinearGeometry {
    geometry(LinearOptions::default())
}

fn parts(value: f64, knob: Option<Size>) -> LinearParts {
    LinearGeometry::default().parts(value, &Rect::new(0.0, 0.0, 200.0, 20.0), 2.0, knob)
}

fn glide(from: LinearParts, to: LinearParts, curve: Curve) -> LinearGlide {
    LinearGlide::new(Some(&from), &to, Some(curve), 0.0).unwrap()
}

#[test]
fn one_value_gives_every_part() {
    let options = LinearOptions {
        align: Align::Center,
        fetching: 0.7,
        preview: Some(0.6),
        ranges: vec![range(0.4, 0.8), range(0.9, 1.0)],
        ..LinearOptions::default()
    };
    let bounds = Rect::new(0.0, 0.0, 200.0, 20.0);
    let geometry = LinearGeometry { options, height: 4.0, insets: insets(20.0, 30.0) };
    let shown = geometry.parts(0.503, &bounds, 2.0, KNOB);
    assert_eq!(shown.container, Rect::new(20.0, 8.0, 150.0, 4.0));
    assert_eq!(shown.fetching, Rect::new(0.0, 0.0, 105.0, 4.0));
    let ranges = geometry.visible_ranges(0.503).map(|range| geometry.range_frame(range, &shown.container, 2.0).min_x());
    assert_eq!(ranges.collect::<Vec<_>>(), [60.0]);
    assert_eq!(shown.preview, Some(Rect::new(0.0, 0.0, 90.0, 4.0)));
    assert_eq!(shown.progress, Rect::new(0.0, 0.0, 75.0, 4.0));
    assert_eq!(shown.scrubber, Some(Rect::new(90.0, 7.0, 10.0, 6.0)));
    let later = geometry.parts(0.6, &bounds, 2.0, None);
    assert!(later.preview.is_none() && later.scrubber.is_none());
    let full = LinearGeometry { insets: Insets::default(), ..geometry };
    let later = full.parts(0.6, &bounds, 2.0, None);
    assert!(later.preview.is_none() && later.scrubber.is_none());
}

#[test]
fn a_played_bar_reaches_both_ends_with_half_of_its_scrubber_outside() {
    let geometry = LinearGeometry { insets: insets(20.0, 30.0), ..LinearGeometry::default() };
    let shown = geometry.parts(0.5, &Rect::new(0.0, 0.0, 200.0, 20.0), 2.0, KNOB);
    for (fraction, width, x) in [(0.0, 0.0, 15.0), (0.5, 75.0, 90.0), (1.0, 150.0, 165.0)] {
        let played = shown.played(fraction);
        assert_eq!(played.progress, Rect::new(0.0, 0.0, width, 4.0));
        assert_eq!(played.scrubber, Some(Rect::new(x, 7.0, 10.0, 6.0)));
        assert_eq!(played.container, shown.container);
    }
}

#[test]
fn only_a_change_with_a_curve_from_a_shown_bar_glides() {
    let (from, to) = (parts(0.2, None), parts(0.8, None));
    let mut fetched = from;
    fetched.fetching.size.width = 200.0;
    assert!(LinearGlide::new(None, &to, Some(linear()), 0.0).is_none());
    assert!(LinearGlide::new(Some(&from), &to, None, 0.0).is_none());
    assert!(LinearGlide::new(Some(&from), &fetched, Some(linear()), 0.0).is_none());
    let mut bar = LinearGeometry::default();
    bar.options.fetching = 1.0;
    let full = bar.parts(0.2, &Rect::new(0.0, 0.0, 200.0, 20.0), 2.0, KNOB);
    assert!(LinearGlide::new(Some(&parts(0.2, KNOB)), &full, Some(linear()), 0.0).is_none());
    assert!(LinearGlide::new(Some(&from), &to, Some(linear()), 0.0).is_some());
}

#[test]
fn the_width_follows_the_curve_and_the_scrubber_is_there_after_a_fifth_of_a_second() {
    let end = LinearGeometry::default().parts(0.8, &Rect::new(0.0, 0.0, 200.0, 40.0), 2.0, KNOB);
    let glide = LinearGlide::new(Some(&parts(0.2, KNOB)), &end, Some(linear()), 5.0).unwrap();
    for (time, width, x, y) in
        [(5.0, 40.0, 35.0, 7.0), (5.1, 70.0, 95.0, 12.0), (5.2, 100.0, 155.0, 17.0), (5.4, 160.0, 155.0, 17.0)]
    {
        let shown = glide.place(end, time);
        let scrubber = shown.scrubber.unwrap();
        assert_near(shown.progress.width(), width, 1e-6);
        assert_near(scrubber.min_x(), x, 1e-6);
        assert_near(scrubber.min_y(), y, 1e-6);
    }
    assert!(!glide.is_over(5.39) && glide.is_over(5.41));
}

#[test]
fn a_short_or_late_curve_waits_for_both_parts() {
    let over = |delay: f64, knob: Option<Size>, time: f64| {
        glide(parts(0.2, knob), parts(0.8, knob), Curve::named("linear", 0.1, delay)).is_over(time)
    };
    assert!(over(0.0, None, 0.11));
    assert!(!over(0.0, KNOB, 0.19) && over(0.0, KNOB, 0.21));
    assert!(!over(0.3, KNOB, 0.39) && over(0.3, KNOB, 0.41));
}

#[test]
fn a_change_in_the_middle_starts_from_what_is_on_the_screen() {
    let end = parts(0.8, KNOB);
    let first = glide(parts(0.2, KNOB), end, linear());
    let next = parts(0.1, KNOB);
    let second = LinearGlide::new(Some(&first.place(end, 0.1)), &next, Some(linear()), 0.1).unwrap();
    assert_near(second.place(next, 0.1).progress.width(), 70.0, 1e-6);
    assert_near(second.place(next, 0.1).scrubber.unwrap().min_x(), 95.0, 1e-6);
    assert_near(second.place(next, 0.3).progress.width(), 45.0, 1e-6);
    assert_eq!(second.place(next, 0.6).progress.width(), 20.0);
}

#[test]
fn a_bar_that_changes_its_own_width_keeps_the_track_it_is_given() {
    let at =
        |value: f64, width: f64| LinearGeometry::default().parts(value, &Rect::new(0.0, 0.0, width, 20.0), 2.0, None);
    let glide = glide(at(0.4, 200.0), at(0.8, 100.0), linear());
    assert!(glide.width().is_none());
    let shown = glide.place(at(0.8, 150.0), 0.2);
    assert_eq!((shown.container.width(), shown.progress.width()), (150.0, 80.0));
}

#[test]
fn the_scrubber_keeps_named_and_bezier_timing_and_is_linear_for_a_spring() {
    let named = CurveKind::Preset(Preset::EaseOut);
    let bezier = CurveKind::Bezier([0.1, 0.0, 0.8, 1.0]);
    let spring = CurveKind::Spring { mass: 1.0, stiffness: 80.0, damping: 7.0, spring_duration: 0.0 };
    for (kind, slide) in [(named, named), (bezier, bezier), (spring, CurveKind::Preset(Preset::Linear))] {
        let glide = glide(parts(0.2, KNOB), parts(0.8, KNOB), Curve::new(kind, 1.0, 0.5));
        assert_eq!(glide.width(), Some(Curve::new(kind, 1.0, 0.5)));
        assert_eq!(glide.scrubber(), Some(Curve::new(slide, 0.2, 0.0)));
    }
    let still = glide(parts(0.01, KNOB), parts(0.02, KNOB), linear());
    assert!(still.scrubber().is_none());
    assert_eq!(still.place(*still.to(), 0.0).scrubber.unwrap().min_x(), 0.0);
}

#[test]
fn a_spring_that_swings_past_the_start_leaves_no_negative_width() {
    let spring = Curve::spring(0.4, 0.6, 0.0);
    let glide = glide(parts(0.5, None), parts(0.0, None), spring);
    let widths = (0..=40).map(|step| glide.place(*glide.to(), f64::from(step) / 40.0 * spring.duration));
    let widths: Vec<f64> = widths.map(|parts| parts.progress.size.width).collect();
    assert!(widths.iter().all(|width| *width >= 0.0) && widths.contains(&0.0) && widths[0] == 100.0);
}

#[test]
fn a_range_without_ends_keeps_finite_frames_on_a_track_without_width() {
    let geometry = geometry(LinearOptions { ranges: vec![range(-1e7, 1e7)], ..LinearOptions::default() });
    let frame = geometry.range_frame(&geometry.options.ranges[0], &Rect::new(0.0, 0.0, 0.0, 4.0), 2.0);
    assert_eq!(frame, Rect::new(0.0, 0.0, 0.0, 4.0));
}

#[test]
fn the_container_follows_alignment_insets_and_pixels() {
    let container = |align: Align, scale: f64| {
        geometry(LinearOptions { align, ..LinearOptions::default() }).container(&WIDE, scale)
    };
    assert_eq!(container(Align::Bottom, 2.0), Rect::new(4.0, 17.0, 200.0, 4.0));
    assert_eq!(container(Align::Top, 2.0), Rect::new(4.0, 0.0, 200.0, 4.0));
    assert_eq!(container(Align::Center, 2.0).min_y(), 8.5);
    assert_eq!(container(Align::Center, 1.0).min_y(), 8.0);
}

#[test]
fn pointer_fractions_stay_on_the_track_or_the_control() {
    let track = plain();
    let control = geometry(LinearOptions { scrub_uses_control_width: true, ..LinearOptions::default() });
    let fractions = [-5.0, 4.0, 104.0, 204.0, 300.0].map(|x| track.fraction(x, &WIDE, 1.0));
    assert_eq!(fractions, [0.0, 0.0, 0.5, 1.0, 1.0]);
    assert_eq!(track.scrub_fraction(104.0, &WIDE, 1.0), 0.5);
    assert_eq!(control.scrub_fraction(105.0, &WIDE, 1.0), 0.5);
    assert_eq!(track.fraction(5.0, &Rect::new(0.0, 0.0, 10.0, 4.0), 1.0), 0.0);
    assert_eq!(control.scrub_fraction(5.0, &Rect::ZERO, 1.0), 0.0);
}

#[test]
fn frames_snap_to_pixels_and_keep_the_least_width() {
    let geometry = geometry(LinearOptions { minimum: true, round: true, fetching: 0.333, ..LinearOptions::default() });
    let container = geometry.container(&WIDE, 2.0);
    assert_eq!(geometry.progress(0.0, &container, 2.0).width(), 4.0);
    assert_eq!(geometry.progress(0.333, &container, 2.0).width(), 66.5);
    assert_eq!(geometry.fetching(&container, 1.0).width(), 66.0);
    assert_eq!((geometry.radius(), geometry.progress_radius()), (2.0, 2.0));
    let sharp = LinearGeometry {
        options: LinearOptions { radius: Some(1.0), ..LinearOptions::default() },
        ..LinearGeometry::default()
    };
    assert_eq!((sharp.radius(), sharp.progress_radius()), (0.0, 1.0));
    assert_eq!(plain().progress(0.0, &container, 2.0).width(), 0.0);
}

#[test]
fn ranges_appear_only_around_the_value() {
    let ranges = vec![range(0.0, 0.5), range(0.25, 0.75)];
    let geometry = geometry(LinearOptions { ranges: ranges.clone(), ..LinearOptions::default() });
    let visible = |value: f64| geometry.visible_ranges(value).copied().collect::<Vec<_>>();
    assert_eq!(visible(0.1), ranges[..1]);
    assert_eq!(visible(0.3), ranges);
    assert_eq!(visible(0.9), []);
    let container = geometry.container(&WIDE, 1.0);
    assert_eq!(geometry.range_frame(&ranges[1], &container, 1.0), Rect::new(50.0, 0.0, 100.0, 4.0));
    assert!(geometry.keeps_playback_layout(0.3, 0.4) && !geometry.keeps_playback_layout(0.4, 0.6));
}

#[test]
fn a_preview_hides_once_the_progress_reaches_it() {
    let at = |preview: Option<f64>| geometry(LinearOptions { preview, ..LinearOptions::default() });
    let half = at(Some(0.5));
    let container = half.container(&WIDE, 1.0);
    let shown = |value: f64| half.preview(value, &container, 1.0).unwrap();
    assert_eq!((shown(0.4).0.width(), shown(0.4).1), (100.0, false));
    assert!(shown(0.5).1 && !shown(f64::NAN).1);
    assert!(!half.keeps_playback_layout(0.4, 0.5));
    assert!(plain().preview(0.0, &container, 1.0).is_none());
    assert_eq!(at(Some(f64::NAN)).preview(0.0, &container, 1.0).unwrap().0.width(), 0.0);
}

#[test]
fn the_scrubber_is_centered_on_the_progress_and_stays_inside_the_track() {
    let geometry = plain();
    let container = geometry.container(&WIDE, 1.0);
    let size = Size { width: 10.0, height: 10.0 };
    let at = |width: f64, scale: f64| geometry.scrubber(size, width, &container, &WIDE, scale);
    assert_eq!([0.0, 100.0, 200.0].map(|width| at(width, 1.0).min_x()), [0.0, 99.0, 194.0]);
    assert_eq!(at(0.0, 2.0).min_y(), 5.5);
}

#[test]
fn playback_starts_again_only_for_a_visible_change() {
    let mut run = LinearPlayback::default();
    let p = PLAYBACK;
    assert_eq!(run.apply(&p, 100.0, 200.0, Rect::ZERO, false), LinearStep::Start(p));
    assert_eq!(run.apply(&p, 101.0, 200.0, Rect::ZERO, true), LinearStep::Keep);
    let mut next = Playback { begin: Some(102.0), offset: 2.1, ..p };
    assert_eq!(run.apply(&next, 102.0, 200.0, Rect::ZERO, true), LinearStep::Keep);
    next.offset = 2.5;
    assert_eq!(run.apply(&next, 102.0, 200.0, Rect::ZERO, true), LinearStep::Start(next));
    next.seek = Some(1);
    assert_eq!(run.apply(&next, 102.0, 200.0, Rect::ZERO, true), LinearStep::Start(next));
    next.duration = 11.0;
    assert_eq!(run.apply(&next, 102.0, 190.0, Rect::ZERO, true), LinearStep::Start(next));
    assert!(run.is_running(110.0) && !run.is_running(111.0));
    assert_eq!(run.apply(&next, 111.0, 190.0, Rect::ZERO, false), LinearStep::Finish);
    assert!(!run.is_playing());
    assert_eq!(run.source(), Some(&next));
}

#[test]
fn detached_playback_without_a_begin_goes_on_where_it_started() {
    let mut run = LinearPlayback::default();
    let p = Playback { begin: None, offset: 1.0, ..PLAYBACK };
    assert_eq!(run.apply(&p, 50.0, 200.0, Rect::ZERO, false), LinearStep::Start(p));
    let resumed = Playback { begin: Some(50.0), ..p };
    assert_eq!(run.apply(&p, 53.0, 200.0, Rect::ZERO, false), LinearStep::Start(resumed));
    let paused = Playback { speed: 0.0, ..p };
    assert_eq!(run.apply(&paused, 54.0, 200.0, Rect::ZERO, true), LinearStep::Start(paused));
    assert!(run.is_running(1000.0));
    run.reposition();
    assert!(!run.is_playing() && !run.is_running(1000.0));
}

fn run(duration: f64, begin: f64, offset: f64, speed: f32, now: f64) -> LinearPlayback {
    let mut run = LinearPlayback::default();
    let source = Playback { duration, begin: Some(begin), offset, speed, seek: None };
    run.apply(&source, now, 0.0, Rect::ZERO, false);
    run
}

#[test]
fn the_fraction_follows_the_clock_at_its_speed_and_stops_at_the_end() {
    let twice = run(100.0, 1000.0, 20.0, 2.0, 1000.0);
    let fractions = [990.0, 1000.0, 1010.0, 1040.0, 2000.0].map(|now| twice.fraction(now));
    assert_eq!(fractions, [0.0, 0.2, 0.4, 1.0, 1.0]);
    assert_eq!(LinearPlayback::default().fraction(5.0), 1.0);
    assert_eq!(run(100.0, 1000.0, 0.0, 1.0, 1200.0).fraction(1200.0), 1.0);
}

#[test]
fn a_paused_run_holds_and_a_backward_run_ends_at_zero() {
    assert_eq!(run(100.0, 1000.0, 25.0, 0.0, 1000.0).fraction(5000.0), 0.25);
    let back = run(10.0, 1000.0, 5.0, -1.0, 1000.0);
    assert_eq!([1000.0, 1002.0, 1009.0].map(|now| back.fraction(now)), [0.5, 0.3, 0.0]);
    assert!(back.wait(1005.0, 100.0).is_none());
}

#[test]
fn the_next_step_is_due_when_the_bar_reaches_another_pixel() {
    let twice = run(100.0, 1000.0, 20.0, 2.0, 1000.0);
    assert_eq!(twice.wait(1000.0, 100.0), Some(0.5));
    assert_eq!(twice.wait(1039.75, 100.0), Some(0.25));
    assert_eq!(twice.wait(1040.0, 100.0), None);
    assert_eq!(twice.wait(1000.0, 0.0), None);
    assert_eq!(run(100.0, 1000.0, 0.0, 0.0, 1000.0).wait(1000.0, 100.0), None);
    assert_eq!(run(10.0, 1003.0, 0.0, 1.0, 1000.0).wait(1000.0, 100.0), Some(3.0));
}

#[test]
fn broken_numbers_stay_inside_the_bar() {
    let (nan, endless) = (f64::NAN, f64::INFINITY);
    let ordinary = [(0.0, 0.0), (-5.0, 0.0), (nan, 1.0), (endless, 1.0), (10.0, nan), (10.0, endless)];
    let runs = ordinary.map(|(duration, offset)| (duration, offset, 1.0));
    for (duration, offset, speed) in runs.into_iter().chain([(10.0, 1.0, f32::NAN), (10.0, 1.0, f32::INFINITY)]) {
        let run = run(duration, 1000.0, offset, speed, 1000.0);
        assert!((0.0..=1.0).contains(&run.fraction(1006.0)), "{duration} {offset} {speed}");
        assert!(
            run.wait(1006.0, 100.0).is_none_or(|wait| wait.is_finite() && wait > 0.0),
            "{duration} {offset} {speed}"
        );
    }
}
