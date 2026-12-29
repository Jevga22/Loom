use loom_glass::frame_grid::FrameGrid;
use loom_glass::lens_motion::{LensFlex, soft, spring, start_time};
use loom_glass::spring::Spring;
use loom_glass::{Rect, Size};

const BIG: Size = Size::new(94.6667, 70.0);

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect { x, y, width, height }
}

fn near(actual: f64, expected: f64, accuracy: f64) {
    assert!((actual - expected).abs() <= accuracy, "{actual} is not {expected}");
}

fn shape(flex: &LensFlex, time: f64) -> (f64, f64, f64) {
    let frame = flex.apply(rect(-50.0, -50.0, 100.0, 100.0), time);
    near(frame.mid_y(), 0.0, 1e-9);
    (frame.width / 100.0, frame.height / 100.0, frame.mid_x())
}

#[test]
fn live_motion_waits_for_its_frame_even_with_a_timer_tick() {
    let mut grid = FrameGrid::new(0.0, 0.01);
    grid.note_frame(0.01, 0.0, None, 512);
    let receipt = 0.012;
    let target = grid.target(receipt, 0);
    assert_eq!(start_time(receipt, false, Some(&grid), || Some(9.0)), None);
    grid.note_frame(target, target - grid.period, None, 512);
    assert_eq!(start_time(receipt, false, Some(&grid), || Some(9.0)), Some(target));
}

#[test]
fn replay_uses_the_receipt_and_timer_waits_for_its_first_tick() {
    let grid = FrameGrid::new(0.0, 0.01);
    assert_eq!(start_time(1.0, true, Some(&grid), || Some(3.0)), Some(1.0));
    assert_eq!(start_time(1.0, false, None, || None), None);
    assert_eq!(start_time(1.0, false, None, || Some(3.0)), Some(3.0));
}

#[test]
fn moving_by_more_than_a_point_overrides_lift_and_drop() {
    assert_eq!(spring(1.0, 0.0, 1.0), Spring::LIFT);
    assert_eq!(spring(-1.0, 1.0, 0.0), Spring::DROP);
    assert_eq!(spring(1.01, 0.0, 1.0), Spring::MOVE);
    assert_eq!(spring(-1.01, 1.0, 0.0), Spring::MOVE);
    assert_eq!(spring(0.0, 0.5, 0.5), Spring::MOVE);
}

#[test]
fn a_lens_follows_the_shapes_recorded_from_apple() {
    let centers = [248.33, 237.33, 224.85, 210.64, 196.08, 182.11, 169.29];
    let widths = [1.0, 1.0055, 1.0194, 1.0385, 1.0605, 1.0838, 1.1061];
    let heights = [1.0, 0.9926, 0.9738, 0.9479, 0.9181, 0.8867, 0.8556];
    let shifts = [0.0, -0.26, -0.93, -1.89, -3.04, -4.3, -5.55];
    let mut flex = LensFlex::default();
    for (index, center) in centers.into_iter().enumerate() {
        let time = index as f64 / 60.0;
        let (width, height, shift) = shape(&flex, time);
        near(width, widths[index], 0.0005);
        near(height, heights[index], 0.0005);
        near(shift, shifts[index], 0.02);
        flex.follow(center + shift, 111.67, BIG, true, time, 1.0 / 60.0);
    }
}

#[test]
fn the_push_past_a_limit_grows_slower_and_stops_a_third_of_the_range_beyond_it() {
    let range = (0.75, 1.15);
    assert_eq!(soft(1.1, range), 1.1);
    near(soft(100.0, range), 1.15 + 0.4 / 3.0, 1e-9);
    near(soft(-100.0, range), 0.75 - 0.4 / 3.0, 1e-9);
    assert!(soft(1.2, range) < 1.18);
}

#[test]
fn a_lens_moved_by_code_keeps_its_shape() {
    let mut flex = LensFlex::default();
    for frame in 0..30 {
        flex.follow(f64::from(frame * frame), 0.0, BIG, false, f64::from(frame) / 60.0, 1.0 / 60.0);
    }
    assert_eq!(shape(&flex, 0.5), (1.0, 1.0, 0.0));
    assert!(flex.is_settled(0.5));
}

#[test]
fn the_squash_dies_out_once_the_lens_stops() {
    let mut flex = LensFlex::default();
    for frame in 0..12 {
        flex.follow(f64::from(frame * 12), 140.0, BIG, true, f64::from(frame) / 60.0, 1.0 / 60.0);
    }
    assert!(!flex.is_settled(0.2));
    for frame in 12..150 {
        flex.follow(140.0, 140.0, BIG, frame < 30, f64::from(frame) / 60.0, 1.0 / 60.0);
    }
    assert!(flex.is_settled(2.5));
    let rest = rect(10.0, 4.0, 66.4, 40.0);
    assert_eq!(flex.apply(rest, 2.5), rest);
}
