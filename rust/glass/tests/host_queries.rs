#![forbid(unsafe_code)]

use loom_glass::{
    Point, Rect,
    sdf::{self, Step},
    segments::{SegmentSize, SegmentedLayout},
};

#[test]
fn group_clamp_follows_the_captured_glass_effect_containers() {
    assert!((sdf::group_clamp(114., 0., true) - 25.94648645627689).abs() <= 0.01);
    for (side, spacing, limit, accuracy) in [
        (114., 20., 24.28562952656624, 1e-9),
        (114., 40., 44., 1e-12),
        (57., 0., 12.890357668551713, 1e-12),
        (95., 0., 17.50482282025848, 1e-9),
        (171., 20., 41.90279930729474, 1e-12),
    ] {
        assert!((sdf::group_clamp(side, spacing, false) - limit).abs() <= accuracy);
    }
}

#[test]
fn jump_flood_steps_halve_down_to_one() {
    assert_eq!(sdf::jumps(552, 532), [512, 256, 128, 64, 32, 16, 8, 4, 2, 1]);
    assert_eq!(sdf::jumps(3, 2), [2, 1]);
}

#[test]
fn half_bits_are_binary16() {
    for (x, bits) in [
        (0.5, 0x3800),
        (1., 0x3c00),
        (512., 0x6000),
        (-2., 0xc000),
        (0., 0),
        (1e-7, 2),
    ] {
        assert_eq!(sdf::half_bits(x), bits);
    }
}

#[test]
fn half_bits_encode_nan_without_trapping() {
    assert_eq!(sdf::half_bits(f32::NAN), 0x7e00);
    assert_eq!(sdf::half_bits(-f32::NAN), 0x7e00);
}

fn lines(steps: &[Step]) -> Vec<f32> {
    sdf::segments(steps, 0.02, sdf::SEGMENT_LIMIT).unwrap()
}

#[test]
fn intersections_are_counted_up_to_the_limit() {
    let path = |a, b| {
        lines(&[
            Step::Move(Point::new(0., 0.)),
            Step::Line(Point::new(10., a)),
            Step::Line(Point::new(10., b)),
            Step::Line(Point::new(0., 10.)),
            Step::Close,
        ])
    };
    assert_eq!(sdf::intersections(&path(0., 10.), 0), Some(0));
    let bow = path(10., 0.);
    assert_eq!(sdf::intersections(&bow, 1), Some(1));
    assert_eq!(sdf::intersections(&bow, 0), None);
}

#[test]
fn many_separate_bars_are_fillable_in_either_direction() {
    for flipped in [false, true] {
        let mut bars = Vec::new();
        for i in 0..1000 {
            let x = i as f32 * 2.;
            let corners = [(x, 0.), (x + 1., 0.), (x + 1., 100.), (x, 100.)];
            for k in 0..4 {
                let (a, b) = (corners[k], corners[(k + 1) % 4]);
                bars.extend(if flipped { [a.1, a.0, b.1, b.0] } else { [a.0, a.1, b.0, b.1] });
            }
        }
        assert_eq!(sdf::intersections(&bars, sdf::INTERSECTION_LIMIT), Some(0));
    }
}

#[test]
fn intersections_match_a_comparison_of_every_pair() {
    for seed in 1..=12 {
        let steps: Vec<_> = (0..6 * seed).map(|i| {
            let x = (i * i * 37 + seed * 11) % 101;
            let y = (i * 53 + i * i * seed) % 89;
            let p = Point::new(f64::from(x), f64::from(y));
            if i == 0 { Step::Move(p) } else { Step::Line(p) }
        }).collect();
        let s = lines(&steps);
        let mut expected = 0;
        for i in (0..s.len()).step_by(4) {
            for j in (i + 4..s.len()).step_by(4) {
                let rx = s[i + 2] - s[i];
                let ry = s[i + 3] - s[i + 1];
                let sx = s[j + 2] - s[j];
                let sy = s[j + 3] - s[j + 1];
                let d = rx * sy - ry * sx;
                if d == 0. {
                    continue;
                }
                let qx = s[j] - s[i];
                let qy = s[j + 1] - s[i + 1];
                let t = (qx * sy - qy * sx) / d;
                let u = (qx * ry - qy * rx) / d;
                if t > 1e-4 && t < 1. - 1e-4 && u > 1e-4 && u < 1. - 1e-4 {
                    expected += 1;
                }
            }
        }
        assert_eq!(sdf::intersections(&s, isize::MAX as usize), Some(expected), "{seed}");
    }
}

#[test]
fn segment_queries_respect_edited_frames_and_label_count() {
    let mut layout = SegmentedLayout::new(&[12., 14., 16.], SegmentSize::ExtraLarge);
    layout.pill_frames[1] = Rect::new(55., 6., 39., 22.);
    layout.control_size.width = 120.;
    layout.text_widths[1] = 15.;
    let labels = ["a", "b"];
    assert_eq!(layout.size.pressed_frame(layout.pill_frames[1], 1, 0, labels.len()), Rect::new(56., 6., 40., 22.));
    assert_eq!(layout.segment_at(56.), 1);
}
