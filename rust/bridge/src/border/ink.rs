use super::{guard, lend, lend_written, overlaps};
use crate::{pixels::ink, scroll::ControlRect};

impl super::Number for ink::PathStep {}

control_calls! {
    fn loom_ink_selection(rects:*const ControlRect, count:usize, radius:f64, output:*mut ink::PathStep, capacity:usize) -> usize = 0, {
        if count > 1_048_576 || capacity > 10_485_760 || overlaps(rects, count, output, capacity) { return 0; }
        lend(rects, count, |rects| lend_written(output, capacity, |steps| match (rects, steps) {
            (Some(rects), Some(steps)) => ink::selection(rects, radius, steps),
            _ => 0,
        }))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(x: f64, y: f64, width: f64, height: f64) -> ControlRect {
        ControlRect {
            x,
            y,
            width,
            height,
        }
    }

    fn path(lines: &[ControlRect], radius: f64) -> Vec<ink::PathStep> {
        let mut steps = vec![ink::PathStep::default(); lines.len() * 10];
        let n = loom_ink_selection(
            lines.as_ptr(),
            lines.len(),
            radius,
            steps.as_mut_ptr(),
            steps.len(),
        );
        assert!(n <= steps.len());
        steps.truncate(n);
        steps
    }

    #[test]
    fn tangent_controls_keep_fractional_radii_and_close_at_the_first_edge() {
        let radius = 2.123456789;
        let steps = path(&[line(0., 0., 20., 10.)], radius);
        assert_eq!(
            steps.iter().map(|s| s.kind).collect::<Vec<_>>(),
            [0, 1, 2, 1, 2, 1, 2, 1, 2, 3]
        );
        assert_eq!(steps[0].point, [10., 0.]);
        assert_eq!(steps[1].point, [20. - radius, 0.]);
        assert_eq!(steps[2].a, [20. - radius + radius * 0.5522847498, 0.]);
        assert_eq!(steps[2].b, [20., radius - radius * 0.5522847498]);
        assert_eq!(steps[2].point, [20., radius]);
        assert_eq!(steps[8].point, [radius, 0.]);
    }

    #[test]
    fn equal_endpoints_need_no_line_and_sharp_corners_need_no_control_points() {
        let r = line(0., 0., 4., 4.);
        let circle = path(&[r], 20.);
        assert_eq!(
            circle.iter().map(|s| s.kind).collect::<Vec<_>>(),
            [0, 2, 2, 2, 2, 3]
        );
        let square = path(&[r], 0.01);
        assert_eq!(
            square.iter().map(|s| s.kind).collect::<Vec<_>>(),
            [0, 1, 1, 1, 1, 3]
        );
        assert!(path(&[line(0., 0., 4., 0.), line(0., f64::NAN, 4., 4.)], 2.).is_empty());
    }

    #[test]
    fn separate_outlines_have_their_own_moves_and_partial_storage_reports_full_count() {
        let lines = [
            line(0., 16., 200., 16.),
            line(5., 90., 20., 16.),
            line(0., 0., 60., 16.),
        ];
        let steps = path(&lines, 4.);
        assert_eq!(
            steps
                .iter()
                .filter(|s| s.kind == 0)
                .map(|s| s.point)
                .collect::<Vec<_>>(),
            [[30., 0.], [15., 90.]]
        );
        assert_eq!(steps.iter().filter(|s| s.kind == 2).count(), 10);
        assert_eq!(steps.iter().filter(|s| s.kind == 3).count(), 2);
        let mut small = [ink::PathStep::default(); 3];
        assert_eq!(
            loom_ink_selection(lines.as_ptr(), lines.len(), 4., small.as_mut_ptr(), 2),
            steps.len()
        );
        assert_eq!(&small[..2], &steps[..2]);
        assert_eq!(small[2], ink::PathStep::default());
        assert_eq!(
            loom_ink_selection(lines.as_ptr(), 1_048_577, 4., small.as_mut_ptr(), 3),
            0
        );
    }
}
