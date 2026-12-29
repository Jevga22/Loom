use loom_animation_clock::bezier;

#[test]
fn flat_start_preserves_early_progress() {
    assert!((bezier(0.0, 1.0, 0.0, 1.0, 0.000001) - 0.029701).abs() <= 1e-6);
}

#[test]
fn flat_end_preserves_late_progress() {
    assert!((bezier(1.0, 0.0, 1.0, 0.0, 0.999999) - 0.970299).abs() <= 1e-6);
}

#[test]
fn stationary_midpoint_and_nearby_samples() {
    for t in [0.49, 0.5, 0.51] {
        let offset = t - 0.5;
        let x = 0.5 + 4.0 * offset * offset * offset;
        let y = bezier(1.0, 0.0, 0.0, 1.0, x);
        assert!((y - t * t * (3.0 - 2.0 * t)).abs() <= 1e-7, "t={t}");
    }
}
