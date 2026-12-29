use loom_animation_clock::{
    FramePacer, RatePreference, clamped_bench_rate, clamped_frame_period, clamped_requested_fps, desired_timer_rate, divisor, paced_rate,
    should_pace, top_rate,
};

fn rates(minimum: f32, maximum: f32, preferred: f32) -> Option<RatePreference> {
    Some(RatePreference { minimum, maximum, preferred })
}

#[test]
fn a_rate_preference_follows_the_fast_and_the_steady_rules() {
    assert_eq!(Some(RatePreference::steady(60.0)), rates(60.0, 60.0, 60.0));
    assert_eq!(RatePreference::fast(60.0, false), None);
    assert_eq!(RatePreference::fast(120.0, true), None);
    assert_eq!(RatePreference::fast(144.0, false), rates(80.0, 120.0, 120.0));
    assert_eq!(RatePreference::resolve(true, Some(40.0), 0.0, 120.0, true), rates(40.0, 40.0, 40.0));
    assert_eq!(RatePreference::resolve(true, None, 30.0, 90.0, false), rates(80.0, 90.0, 90.0));
    assert_eq!(RatePreference::resolve(false, None, 30.0, 120.0, false), rates(10.0, 30.0, 30.0));
    assert_eq!(RatePreference::resolve(false, None, 5.0, 120.0, false), rates(5.0, 5.0, 5.0));
    assert_eq!(RatePreference::resolve(false, None, 0.0, 120.0, false), None);
}

#[test]
fn the_policy_clamps_periods_and_rates_and_paces_by_the_divisor() {
    assert!((clamped_frame_period(0.0001) - 1.0 / 480.0).abs() <= 1e-9);
    assert!((clamped_frame_period(1.0) - 0.1).abs() <= 1e-9);
    assert!((clamped_frame_period(1.0 / 60.0) - 1.0 / 60.0).abs() <= 1e-9);

    assert_eq!(clamped_requested_fps(f64::NAN, false), 0.0);
    assert_eq!(clamped_requested_fps(f64::INFINITY, true), 30.0);
    assert_eq!(clamped_requested_fps(-5.0, false), 0.0);
    assert_eq!(clamped_requested_fps(0.0, true), 30.0);
    assert_eq!(clamped_requested_fps(120.0, true), 30.0);
    assert_eq!(clamped_requested_fps(15.0, true), 15.0);

    assert_eq!(clamped_bench_rate(-10), 1);
    assert_eq!(clamped_bench_rate(999), 240);
    assert_eq!(clamped_bench_rate(90), 90);

    assert_eq!(top_rate(120.0, 144.0), 120.0);
    assert_eq!(top_rate(120.0, 60.0), 60.0);

    assert_eq!(divisor(60.0, 80.0, Some(4), true, 3), 1);
    assert_eq!(divisor(120.0, 80.0, Some(3), true, 1), 3);
    assert_eq!(divisor(120.0, 80.0, None, true, 1), 2);
    assert_eq!(divisor(120.0, 80.0, None, false, 3), 3);

    assert_eq!(paced_rate(1, 120.0, 120.0), None);
    assert_eq!(paced_rate(2, 120.0, 60.0), None);
    assert_eq!(paced_rate(2, 120.0, 90.0), Some(60.0));

    assert!(!should_pace(false, 120.0, 80.0, 120.0, 120.0));
    assert!(!should_pace(true, 60.0, 80.0, 60.0, 60.0));
    assert!(!should_pace(true, 120.0, 80.0, 120.0 / FramePacer::LOWEST as f32, 120.0));
    assert!(should_pace(true, 120.0, 80.0, 120.0, 120.0));

    assert_eq!(desired_timer_rate(true, 48.0, 15.0, None), 60.0);
    assert_eq!(desired_timer_rate(true, 120.0, 15.0, Some(60.0)), 60.0);
    assert_eq!(desired_timer_rate(false, 120.0, 0.0, None), 60.0);
    assert_eq!(desired_timer_rate(false, 120.0, 30.0, Some(20.0)), 20.0);
}

#[test]
fn the_requested_rate_follows_removal_during_delivery() {
    let mut registry = loom_animation_clock::FrameClockRegistry::new();
    let slow = registry.add(10., false, None);
    let fast = registry.add(0., true, None);
    assert_eq!(registry.max_rate(), 0.);
    assert_eq!(registry.requested_rate(120.), 120.);
    assert_eq!(registry.begin_delivery(), [slow, fast]);
    assert!(registry.notify(slow, 10.).is_some());
    registry.remove(fast);
    registry.end_delivery();
    assert_eq!(registry.max_rate(), 10.);
    assert_eq!(registry.requested_rate(120.), 10.);
}

#[test]
fn a_fixed_rate_divides_the_display_without_exceeding_the_pacer_limit() {
    use loom_animation_clock::RateMode;
    assert_eq!(RateMode::Auto.divisor(120.), None);
    assert_eq!(RateMode::Native.divisor(120.), Some(1));
    for (rate, expected) in [(60., 2), (40., 3), (24., 5), (10., 5), (200., 1), (0., 1), (f64::NAN, 1)] {
        assert_eq!(RateMode::Fixed(rate).divisor(120.), Some(expected));
    }
    for (setting, expected) in [("40", 3), ("24", 5), ("10", 5), ("1e-20", FramePacer::LOWEST), ("1e-320", FramePacer::LOWEST)] {
        assert_eq!(RateMode::parse(setting).unwrap().divisor(120.), Some(expected));
    }
    assert_eq!(RateMode::Fixed(60.).divisor(f64::INFINITY), Some(1));
}
