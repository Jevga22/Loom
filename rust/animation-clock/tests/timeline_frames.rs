use loom_animation_clock::{
    Change, Completion, Easing, Frames, Keyframe, Kind, LayerId, LayerState, Output, Preset, Property, Segment, Timeline, Timing,
};
use std::sync::Arc;

fn linear(duration: f64, delay: f64) -> Timing {
    Timing::new(Kind::Timing(Preset::Linear), duration, delay)
}

fn set(layer: LayerId, property: Property, destination: f64, timing: Option<Timing>, token: Option<u64>) -> Change {
    Change {
        layer,
        property,
        destination,
        timing,
        frames: None,
        token,
    }
}

fn shown(timeline: &Timeline, layer: LayerId) -> LayerState {
    LayerState {
        position_x: timeline.presentation(layer, Property::PositionX).unwrap(),
        position_y: timeline.presentation(layer, Property::PositionY).unwrap(),
        opacity: timeline.presentation(layer, Property::Opacity).unwrap(),
    }
}

fn target(timeline: &Timeline, layer: LayerId) -> LayerState {
    LayerState {
        position_x: timeline.model(layer, Property::PositionX).unwrap(),
        position_y: timeline.model(layer, Property::PositionY).unwrap(),
        opacity: timeline.model(layer, Property::Opacity).unwrap(),
    }
}

fn at(position_x: f64, position_y: f64, opacity: f64) -> LayerState {
    LayerState {
        position_x,
        position_y,
        opacity,
    }
}

fn slide_and_fade(timeline: &mut Timeline, out: &mut Output) -> LayerId {
    let layer = timeline.make_layer(at(0.0, 0.0, 0.0));
    let changes = [
        set(layer, Property::PositionX, 120.0, Some(linear(0.3, 0.0)), None),
        set(layer, Property::Opacity, 1.0, Some(linear(0.3, 0.0)), None),
    ];
    timeline.commit(0.0, &changes, out);
    layer
}

fn near(left: f64, right: f64) -> bool {
    (left - right).abs() <= 1e-9
}

#[test]
fn a_retarget_keeps_the_visible_position_and_the_original_fade() {
    let mut timeline = Timeline::new();
    let mut out = Output::default();
    let layer = slide_and_fade(&mut timeline, &mut out);
    assert_eq!(target(&timeline, layer), at(120.0, 0.0, 1.0));
    assert_eq!(shown(&timeline, layer), at(0.0, 0.0, 0.0));
    assert!(out.updates.is_empty());

    timeline.advance(0.15, &mut out);
    let midpoint = at(60.0, 0.0, 0.5);
    assert_eq!(shown(&timeline, layer), midpoint);
    assert_eq!(out.updates.len(), 2);
    assert!(out.updates.iter().any(|update| update.property == Property::PositionX && update.value == 60.0));
    assert!(out.updates.iter().any(|update| update.property == Property::Opacity && update.value == 0.5));
    timeline.commit(0.15, &[set(layer, Property::PositionX, 20.0, Some(linear(0.2, 0.0)), None)], &mut out);
    assert_eq!(target(&timeline, layer), at(20.0, 0.0, 1.0));
    assert_eq!(shown(&timeline, layer), midpoint);
    assert_eq!(out.updates.len(), 2);

    timeline.advance(0.25, &mut out);
    assert!(near(shown(&timeline, layer).position_x, 40.0));
    assert!(near(shown(&timeline, layer).opacity, 5.0 / 6.0));
    timeline.advance(0.3, &mut out);
    assert_eq!(shown(&timeline, layer).opacity, 1.0);
    assert!(near(shown(&timeline, layer).position_x, 30.0));
    assert!(timeline.has_animations());
    timeline.advance(0.35, &mut out);
    assert_eq!(shown(&timeline, layer), target(&timeline, layer));
    assert!(!timeline.has_animations());
}

#[test]
fn a_retarget_between_frames_samples_at_the_commit_time() {
    let mut timeline = Timeline::new();
    let mut out = Output::default();
    let layer = slide_and_fade(&mut timeline, &mut out);
    timeline.advance(0.1, &mut out);
    assert!(near(shown(&timeline, layer).position_x, 40.0));
    timeline.commit(0.15, &[set(layer, Property::PositionX, 20.0, Some(linear(0.2, 0.0)), None)], &mut out);
    assert_eq!(shown(&timeline, layer), at(60.0, 0.0, 0.5));
    timeline.advance(0.25, &mut out);
    assert!(near(shown(&timeline, layer).position_x, 40.0));
}

#[test]
fn a_commit_keeps_the_last_write_of_each_property_and_shows_one_batch() {
    let mut timeline = Timeline::new();
    let mut out = Output::default();
    let first = timeline.make_layer(LayerState::default());
    let second = timeline.make_layer(LayerState::default());
    let changes = [
        set(first, Property::PositionX, -100.0, None, Some(1)),
        set(second, Property::PositionX, 40.0, None, None),
        set(first, Property::Opacity, 0.25, None, None),
        set(first, Property::PositionX, 12.0, None, None),
    ];
    timeline.commit(0.0, &changes, &mut out);
    assert_eq!(out.completions, [Completion { token: 1, finished: false }]);
    assert_eq!(out.updates.len(), 3);
    let values = |layer: LayerId, property: Property| {
        let matching = out.updates.iter().filter(|update| update.layer == layer && update.property == property);
        matching.map(|update| update.value).collect::<Vec<f64>>()
    };
    assert_eq!(values(first, Property::PositionX), [12.0]);
    assert_eq!(values(first, Property::Opacity), [0.25]);
    assert_eq!(values(second, Property::PositionX), [40.0]);
    assert_eq!(shown(&timeline, first), target(&timeline, first));
    assert_eq!(shown(&timeline, second), target(&timeline, second));
}

#[test]
fn a_delay_and_skipped_frames_use_elapsed_time_without_replaying_missed_updates() {
    let mut timeline = Timeline::new();
    let mut out = Output::default();
    let layer = timeline.make_layer(at(0.0, 8.0, 1.0));
    timeline.commit(10.0, &[set(layer, Property::PositionY, 24.0, Some(linear(0.5, 0.125)), None)], &mut out);
    timeline.advance(10.125, &mut out);
    assert_eq!(target(&timeline, layer).position_y, 24.0);
    assert_eq!(shown(&timeline, layer).position_y, 8.0);
    assert!(timeline.has_animations());
    assert!(out.updates.is_empty());
    timeline.advance(10.5, &mut out);
    assert_eq!(shown(&timeline, layer).position_y, 20.0);
    timeline.advance(10.25, &mut out);
    assert_eq!(shown(&timeline, layer).position_y, 20.0);
    timeline.advance(12.0, &mut out);
    assert_eq!(out.updates.iter().map(|update| update.value).collect::<Vec<f64>>(), [20.0, 24.0]);
    assert_eq!(shown(&timeline, layer), target(&timeline, layer));
    assert!(!timeline.has_animations());
}

#[test]
fn a_slide_and_a_fade_agree_at_shared_frames_at_60_and_120_hertz() {
    let mut sixty = Timeline::new();
    let mut faster = Timeline::new();
    let mut out = Output::default();
    let a = slide_and_fade(&mut sixty, &mut out);
    let b = slide_and_fade(&mut faster, &mut out);
    for frame in 1..=18 {
        sixty.advance(f64::from(frame) / 60.0, &mut out);
        faster.advance(f64::from(frame * 2 - 1) / 120.0, &mut out);
        faster.advance(f64::from(frame * 2) / 120.0, &mut out);
        assert_eq!(shown(&sixty, a), shown(&faster, b), "frame {frame}");
        assert!(near(shown(&sixty, a).position_x, 120.0 * f64::from(frame) / 18.0));
        assert!(near(shown(&sixty, a).opacity, f64::from(frame) / 18.0));
    }
    assert!(!sixty.has_animations());
    assert!(!faster.has_animations());
}

#[test]
fn a_retarget_at_a_rounded_deadline_finishes_the_original_once() {
    for (start, delay, duration, frame) in [(0.15, 0.1, 0.2, 27.0), (0.05, 0.56, 0.34, 57.0)] {
        let mut timeline = Timeline::new();
        let mut out = Output::default();
        let layer = timeline.make_layer(LayerState::default());
        timeline.commit(start, &[set(layer, Property::PositionX, 100.0, Some(linear(duration, delay)), Some(1))], &mut out);
        timeline.advance((frame - 1.0) / 60.0, &mut out);
        assert!(out.completions.is_empty());
        timeline.commit(frame / 60.0, &[set(layer, Property::PositionX, 20.0, Some(linear(0.2, 0.0)), None)], &mut out);
        assert_eq!(shown(&timeline, layer).position_x, 100.0);
        assert_eq!(out.completions, [Completion { token: 1, finished: true }]);
        timeline.advance(2.0, &mut out);
        assert_eq!(out.completions, [Completion { token: 1, finished: true }]);
    }
}

fn cube() -> Segment {
    Segment::Eased(Easing::new(1.0 / 3.0, 0.0, 2.0 / 3.0, 0.0).unwrap())
}

fn framed(change: Change, keyframes: &[(f64, f64)], segments: Vec<Segment>) -> Change {
    let keyframes = keyframes.iter().map(|&(time, value)| Keyframe { time, value }).collect();
    Change {
        frames: Some(Arc::new(Frames {
            keyframes,
            segments: Some(segments),
        })),
        ..change
    }
}

#[test]
fn a_delayed_global_curve_selects_the_interval_before_the_local_easing() {
    let mut timeline = Timeline::new();
    let mut out = Output::default();
    let layer = timeline.make_layer(LayerState::default());
    let timing = Timing::new(Kind::Bezier(0.0, 0.0, 0.0, 1.0), 8.0, 2.0);
    let change = framed(
        set(layer, Property::PositionY, 32.0, Some(timing), None),
        &[(0.25, 8.0), (0.75, 24.0)],
        vec![Segment::Hold, cube(), Segment::Linear],
    );
    timeline.commit(4.0, &[change], &mut out);
    timeline.advance(6.0, &mut out);
    assert_eq!(shown(&timeline, layer).position_y, 0.0);
    timeline.advance(7.0, &mut out);
    assert!((shown(&timeline, layer).position_y - 10.0).abs() <= 1e-10);
    timeline.advance(9.375, &mut out);
    assert!((shown(&timeline, layer).position_y - 27.0).abs() <= 1e-10);
}

#[test]
fn malformed_segment_counts_cannot_displace_the_active_track() {
    let mut timeline = Timeline::new();
    let mut out = Output::default();
    let mut results = Vec::new();
    let layer = timeline.make_layer(LayerState::default());
    let first = framed(set(layer, Property::PositionX, 64.0, Some(linear(1.0, 0.0)), Some(1)), &[], vec![cube()]);
    timeline.commit(0.0, &[first], &mut out);
    results.append(&mut out.completions);
    for (token, count) in [(2, 0), (3, 1), (4, 3)] {
        let change = set(layer, Property::PositionX, 99.0, Some(linear(1.0, 0.0)), Some(token));
        timeline.commit(0.5, &[framed(change, &[(0.5, 3.0)], vec![Segment::Hold; count])], &mut out);
        results.append(&mut out.completions);
    }
    let refused = [2, 3, 4].map(|token| Completion { token, finished: false });
    assert_eq!(results, refused);
    assert_eq!(target(&timeline, layer).position_x, 64.0);
    assert!((shown(&timeline, layer).position_x - 8.0).abs() <= 1e-12);
    timeline.advance(1.0, &mut out);
    results.append(&mut out.completions);
    assert_eq!(results[3..], [Completion { token: 1, finished: true }]);
    assert_eq!(results.len(), 4);
}
