mod common;

use common::assert_all_near;
use loom_motion::*;

const OVERSHOOT: Timing = Timing::Bezier([0.34, 1.56, 0.64, 1.0]);
const MOMENTS: [f64; 5] = [0.1, 0.25, 0.5, 0.75, 0.9];

fn timed(times: &[f64], curves: &[Timing]) -> KeyframeOptions {
    let times = (!times.is_empty()).then(|| times.to_vec());
    KeyframeOptions { times, curves: curves.to_vec(), ..KeyframeOptions::default() }
}

fn values(track: &[f64], options: &KeyframeOptions, own: Option<Timing>, moments: &[f64]) -> Vec<f64> {
    let segments = Segments::new(track.len(), options, own);
    moments.iter().map(|moment| Track { values: track, segments: &segments }.value(*moment)).collect()
}

#[test]
fn every_curve_eases_between_two_keys() {
    let expected = [
        (Timing::named("linear"), [12.0, 15.0, 20.0, 25.0, 28.0]),
        (Timing::Bezier([0.0, 0.0, 1.0, 1.0]), [12.0, 15.0, 20.0, 25.0, 28.0]),
        (
            Timing::named("easeIn"),
            [10.340532209827522, 11.869293080315266, 16.30713637527697, 22.437237492979044, 26.788556973310506],
        ),
        (
            Timing::named("easeOut"),
            [13.211443158646714, 17.562762755841952, 23.692863906146172, 28.130707069545572, 29.659467828345804],
        ),
        (
            Timing::named("easeInOut"),
            [10.39444909571912, 12.583238775223798, 20.00000038537486, 27.41676155512912, 29.60555095928582],
        ),
        (
            Timing::named("default"),
            [11.895926124080555, 18.170211839874717, 26.048067757342395, 29.20917956822239, 29.886329549875985],
        ),
        (OVERSHOOT, [18.078660529604484, 26.32578351138027, 31.748013006829762, 31.1929370119936, 30.25231154039033]),
    ];
    for (timing, wanted) in expected {
        let options = KeyframeOptions { timing, ..KeyframeOptions::default() };
        assert_all_near(&values(&[10.0, 30.0], &options, None, &MOMENTS), &wanted, 1e-9);
        let ends = values(&[10.0, 30.0], &options, None, &[-1.0, 0.0, 1.0, 2.0]);
        assert_all_near(&ends, &[10.0, 10.0, 30.0, 30.0], 1e-9);
    }
}

#[test]
fn tracks_share_times_and_curves_unless_they_have_their_own() {
    let options = timed(&[0.0, 0.3, 0.6, 1.0], &[Timing::named("easeIn"), OVERSHOOT]);
    let opacity = values(&[0.0, 1.0, 0.4, 1.0], &options, Some(Timing::named("easeOut")), &MOMENTS);
    let shared = Segments::new(4, &options, None);
    let alongside = |values: &[f64]| MOMENTS.map(|t| Track { values, segments: &shared }.value(t));
    let x = alongside(&[0.0, 12.0, -6.0, 3.0]);
    let y = values(&[5.0, 25.0, 15.0], &options, None, &MOMENTS);
    let twice = alongside(&[0.0, 24.0, -12.0, 6.0]);
    let eased = [1.87396710676023, 8.875916089144987, -7.528870444308538, 3.0565577117085123, 3.5368216553971195];
    assert_all_near(
        &opacity,
        &[0.4883490105712881, 0.9555017310286962, 0.49369834910549915, 0.7243208291628715, 0.9439212120863671],
        1e-9,
    );
    assert_all_near(&x, &eased, 1e-9);
    assert_all_near(&y, &[6.245640051828358, 11.307136375276968, 25.0, 14.125993496585119, 14.575256265292554], 1e-9);
    assert_all_near(&twice, &eased.map(|value| value * 2.0), 1e-9);
}

#[test]
fn a_track_rests_until_its_value_changes() {
    let rests = |values: &[f64], times: &[f64], moments: &[f64]| {
        let segments = Segments::new(values.len(), &timed(times, &[]), None);
        moments.iter().map(|moment| Track { values, segments: &segments }.rest(*moment)).collect::<Vec<_>>()
    };
    let half = Some(0.5);
    let one = Some(1.0);
    assert_eq!(rests(&[0.0, 40.0, 40.0], &[0.0, 0.35, 1.0], &[0.0, 0.2, 0.35, 0.9, 1.0]), [None, None, one, one, one]);
    assert_eq!(
        rests(&[5.0, 5.0, 5.0, 9.0, 9.0], &[0.1, 0.2, 0.5, 0.6, 0.8], &[0.0, 0.1, 0.3, 0.5, 0.55, 0.7]),
        [half, half, half, None, None, one]
    );
    assert_eq!(rests(&[0.0, 0.0, 1.0, 1.0], &[0.0, 0.5, 0.5, 1.0], &[0.2, 0.5]), [half, one]);
    assert_eq!(rests(&[3.0; 3], &[], &[0.0, 0.5, 1.0]), [one; 3]);
    assert_eq!(rests(&[3.0], &[], &[0.0, 0.5]), [one; 2]);
    assert_eq!(rests(&[], &[], &[0.5]), [None]);
    assert_eq!(rests(&[f64::NAN; 2], &[], &[0.5]), [None]);
}

#[test]
fn a_clock_waits_for_a_moment_of_the_cycle() {
    let wait = |repeat_count: f32, autoreverse: bool, progress: f64, now: f64| {
        let options = KeyframeOptions { duration: 2.0, repeat_count, autoreverse, ..KeyframeOptions::default() };
        KeyframeClock::starting(&options, 10.0).wait(progress, now)
    };
    assert_eq!(wait(f32::INFINITY, false, 1.0, 11.0), Some(1.0));
    assert_eq!(wait(f32::INFINITY, false, 1.0, 13.5), Some(0.5));
    assert_eq!(wait(f32::INFINITY, false, 0.75, 12.5), Some(1.0));
    assert_eq!(wait(0.0, false, 0.5, 9.0), Some(2.0));
    assert_eq!(wait(2.0, false, 1.0, 13.0), Some(1.0));
    assert_eq!(wait(f32::INFINITY, true, 1.0, 11.0), None);
}

#[test]
fn keys_at_the_same_time_jump_to_the_last_of_them() {
    let start = values(&[1.0, 2.0, 3.0, 4.0], &timed(&[0.0, 0.0, 0.0, 1.0], &[]), None, &[0.0, 0.5]);
    assert_all_near(&start, &[3.0, 3.5], 1e-9);
    let middle = values(&[0.0, 1.0, 5.0, 6.0], &timed(&[0.0, 0.5, 0.5, 1.0], &[]), None, &[0.25, 0.5, 0.75]);
    assert_all_near(&middle, &[0.5, 5.0, 5.5], 1e-9);
}

#[test]
fn long_and_short_tracks_find_the_same_segments() {
    let keys: Vec<f64> = (0..200).map(|index| f64::from(index / 2 * 2) / 200.0).collect();
    let segments = Segments::new(200, &timed(&keys, &[]), None);
    for step in -5..=205 {
        let progress = f64::from(step) / 200.0;
        let found = segments.sample(progress).unwrap();
        let expected = keys.iter().rposition(|key| *key <= progress).unwrap_or(0);
        assert_eq!(found.from, expected, "{progress}");
    }
}

#[test]
fn a_clock_repeats_reverses_and_ends() {
    let expected = [
        (0.0, false, [Some(0.0), Some(0.125), Some(0.75), None, None, None]),
        (2.0, false, [Some(0.0), Some(0.125), Some(0.75), Some(0.375), None, None]),
        (2.0, true, [Some(0.0), Some(0.125), Some(0.75), Some(0.625), Some(0.625), None]),
        (f32::INFINITY, true, [Some(0.0), Some(0.125), Some(0.75), Some(0.625), Some(0.625), Some(0.5)]),
    ];
    for (repeat_count, autoreverse, wanted) in expected {
        let options =
            KeyframeOptions { duration: 0.8, repeat_count, autoreverse, offset: 0.1, ..KeyframeOptions::default() };
        let clock = KeyframeClock::starting(&options, 10.0);
        for (now, wanted) in [9.5, 10.0, 10.5, 11.0, 12.0, 13.5].into_iter().zip(wanted) {
            assert_all_near(clock.progress(now).as_slice(), wanted.as_slice(), 1e-9);
        }
    }
}

#[test]
fn a_track_starts_at_the_moment_that_the_document_knows_or_now() {
    let base = KeyframeOptions { duration: 2.0, ..KeyframeOptions::default() };
    let progress = |options: KeyframeOptions, media_offset: f64| {
        KeyframeClock::new(&options, 101.0, media_offset, |time| time - 1.0).progress(101.0)
    };
    let expected = [
        (base.clone(), 0.0, Some(0.5)),
        (KeyframeOptions { delay: 0.5, ..base.clone() }, 0.0, Some(0.25)),
        (KeyframeOptions { offset: 0.5, ..base.clone() }, 0.0, Some(0.75)),
        (KeyframeOptions { since: Some(101.5), ..base.clone() }, 0.0, Some(0.25)),
        (KeyframeOptions { since: Some(150.5), delay: 0.5, ..base.clone() }, 50.0, Some(0.5)),
        (KeyframeOptions { is_global: true, ..base.clone() }, 0.0, None),
        (KeyframeOptions { is_global: true, delay: 1.5, ..base.clone() }, 0.0, Some(0.0)),
        (KeyframeOptions { is_global: true, repeat_count: 3.0, delay: 0.5, ..base.clone() }, 0.0, Some(0.0)),
        (KeyframeOptions { is_global: true, autoreverse: true, repeat_count: 3.0, ..base }, 0.0, Some(1.0)),
    ];
    for (options, media_offset, wanted) in expected {
        assert_all_near(progress(options, media_offset).as_slice(), wanted.as_slice(), 1e-9);
    }
    assert_eq!(KeyframeClock::new(&KeyframeOptions::default(), 5.0, 0.0, |time| time).end(), 6.0);
}

#[test]
fn a_track_plays_the_values_that_the_mac_plays() {
    let played =
        |name: &str, values: [f64; 2], blur: f64| values.map(|value| Property::named(name).played(value, blur));
    assert_eq!(played("x", [0.0, 4.0], 200.0), [0.0, 4.0]);
    assert_eq!(played("blur", [-4.0, 900.0], 200.0), [0.0, 200.0]);
    assert_eq!(played("blur", [-4.0, 900.0], 30.0), [0.0, 30.0]);
    assert_eq!(played("lineWidth", [-2.0, 7.0], 200.0), [0.0, 7.0]);
    assert_eq!(played("strokeEnd", [-2.0, 7.0], 200.0), [0.0, 1.0]);
    assert_eq!(played("lineDashPhase", [-2.0, 7.0], 200.0), [-2.0, 7.0]);
    let own = values(&[0.0, 4.0], &KeyframeOptions::default(), Some(Timing::named("easeIn")), &[0.5]);
    assert!(own[0] < 1.5);
    assert!(folds_offset("x", 2, Some(2)));
    assert!(!folds_offset("y", 3, Some(2)) && !folds_offset("x", 2, None) && !folds_offset("blur", 2, Some(2)));
}

#[test]
fn a_warp_plays_a_part_of_the_track_on_its_own_curve() {
    let options = timed(&[0.0, 0.3, 0.6, 1.0], &[Timing::named("easeIn"), OVERSHOOT]);
    let segments = Segments::new(4, &options, None);
    let track = Track { values: &[0.0, 12.0, -6.0, 3.0], segments: &segments };
    let expected = [
        (Timing::named("linear"), [0.0, -7.2677435668792505, -3.6134602861594174, 3.8512096393351616]),
        (Timing::named("easeOut"), [0.0, -7.016440057461345, 1.6724006989166575, 3.8273044412386685]),
        (
            Timing::Bezier([0.333333, 0.0, 0.666667, 1.0]),
            [0.0, -3.9938881511274715, -4.332206863889003, 3.834904491177152],
        ),
        (Timing::Bezier([0.2, 0.1, 0.3, 0.9]), [0.0, -6.716397747949792, 2.0662790169497303, 3.805692972733876]),
    ];
    for (curve, wanted) in expected {
        let timeline = KeyframeTimeline { from: 0.5, to: 2.0, duration: 0.2, curve };
        let shown = [0.9, 1.05, 1.1, 1.15].map(|now| {
            let warp = KeyframeWarp::new(&timeline, 1.0, 2.0, now).unwrap();
            track.warped_value(&warp)
        });
        assert_all_near(&shown, &wanted, 1e-9);
        assert!(KeyframeWarp::new(&timeline, 1.0, 2.0, 1.25).is_none());
    }
}
