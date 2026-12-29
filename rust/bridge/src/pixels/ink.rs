use crate::scroll::ControlRect;

#[derive(Default, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct PathStep {
    pub kind: u64,
    pub point: [f64; 2],
    pub a: [f64; 2],
    pub b: [f64; 2],
}

pub fn selection(rects: &[ControlRect], radius: f64, output: &mut [PathStep]) -> usize {
    use loom_render::selection_shape::{Step, path};
    let lines: Vec<_> = rects.iter().copied().map(Into::into).collect();
    let mut count = 0;
    path(&lines, radius, |step| {
        if let Some(to) = output.get_mut(count) {
            *to = match step {
                Step::Move(point) => PathStep { point, ..PathStep::default() },
                Step::Line(point) => PathStep { kind: 1, point, ..PathStep::default() },
                Step::Curve(a, b, point) => PathStep { kind: 2, point, a, b },
                Step::Close => PathStep { kind: 3, ..PathStep::default() },
            };
        }
        count += 1;
    });
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_motion::Point;

    use loom_motion::{
        Size,
        placement::{Gravity, placed},
        transforms::Affine,
    };

    #[derive(Default)]
    struct Turn {
        matrix: [f64; 6],
        kind: u8,
    }

    fn turn(frame: ControlRect, anchor_x: f64, anchor_y: f64, degrees: f64, scale: f64, sx: f64, sy: f64, mirrored: bool) -> Turn {
        let (x, y) = (scale * sx, scale * sy);
        if degrees == 0. && x == 1. && y == 1. {
            return Turn::default();
        }
        if !x.is_finite() || !y.is_finite() || x == 0. || y == 0. {
            return Turn { kind: 1, ..Turn::default() };
        }
        if mirrored {
            return Turn { kind: 2, ..Turn::default() };
        }
        let ax = frame.x + frame.width * anchor_x;
        let ay = frame.y + frame.height * anchor_y;
        let transform = Affine::IDENTITY
            .translated(ax, ay)
            .rotated(degrees * std::f64::consts::PI / 180.)
            .scaled(x, y)
            .translated(-ax, -ay);
        Turn { matrix: transform.0, kind: 3 }
    }

    #[derive(Clone, Copy, Default)]
    struct Number {
        value: f64,
        present: bool,
    }

    impl Number {
        fn or(self, default: f64) -> f64 {
            if self.present { self.value } else { default }
        }
    }

    #[derive(Clone, Copy, Default)]
    struct Shadow {
        radius: f64,
        opacity: f64,
        x: f64,
        y: f64,
        theme: bool,
        follows: bool,
        valid: bool,
    }

    fn shadow(plain: f64, clipped: bool, themed: bool, path: bool, content: bool, radius: Number, opacity: Number, x: Number, y: Number) -> Shadow {
        let radius = if themed { radius.or(6.) } else { plain };
        let x = x.or(0.);
        let y = y.or(radius / 3.);
        Shadow {
            radius,
            opacity: opacity.or(0.18).clamp(0., 1.),
            x,
            y,
            theme: themed,
            follows: themed && (path || content),
            valid: !clipped && radius.is_finite() && radius >= 0. && x.is_finite() && y.is_finite(),
        }
    }

    #[derive(Default)]
    struct Raster {
        pixels: ControlRect,
        area: ControlRect,
        away: f64,
        x: f64,
        y: f64,
        blur: f64,
        valid: bool,
    }

    impl Shadow {
        fn extent(self, frame: ControlRect) -> ControlRect {
            let reach = 3. * self.radius;
            ControlRect {
                x: frame.x + self.x - reach,
                y: frame.y + self.y - reach,
                width: frame.width + 2. * reach,
                height: frame.height + 2. * reach,
            }
        }

        fn raster(self, frame: ControlRect, scale: f64, side: usize, limit: usize) -> Option<Raster> {
            if !self.valid || !scale.is_finite() || scale <= 0. {
                return None;
            }
            let scaled = Affine::IDENTITY.scaled(scale, scale).rect(self.extent(frame).menu_rect());
            let x = scaled.min_x().floor();
            let y = scaled.min_y().floor();
            let pixels = ControlRect {
                x,
                y,
                width: scaled.max_x().ceil() - x,
                height: scaled.max_y().ceil() - y,
            };
            let inverse = scale.recip();
            let area: ControlRect = Affine::IDENTITY.scaled(inverse, inverse).rect(pixels.menu_rect()).into();
            if ![area.x, area.y, area.width, area.height].iter().all(|v| v.abs() <= 1e9) {
                return None;
            }
            let w = (area.width * scale).ceil();
            let h = (area.height * scale).ceil();
            if !(1. ..=side as f64).contains(&w) || !(1. ..=side as f64).contains(&h) || w * h > limit as f64 {
                return None;
            }
            let away = 2. * (area.width + self.x.abs());
            Some(Raster {
                pixels,
                area,
                away,
                x: (away + self.x) * scale,
                y: -self.y * scale,
                blur: 2. * self.radius * scale,
                valid: true,
            })
        }
    }

    fn device_scale(a: f64, b: f64, c: f64, d: f64, raster: bool) -> f64 {
        let x = a.hypot(b);
        let y = c.hypot(d);
        let scale = if x < y { y } else { x };
        if raster { ((scale * 4.).ceil() / 4.).max(1.) } else { scale }
    }

    fn picture(bounds: ControlRect, mut size: Size, mode: &[u8], scale: f64) -> ControlRect {
        let gravity = match mode {
            b"center" => {
                size.width /= scale;
                size.height /= scale;
                Gravity::Center
            }
            b"stretch" | b"resize" => return bounds,
            b"fill" | b"aspectFill" => Gravity::Fill,
            _ => Gravity::Aspect,
        };
        if size.width > 0. && size.height > 0. {
            placed(size, gravity, bounds.menu_rect()).into()
        } else {
            bounds
        }
    }

    fn frame(x: f64, y: f64, width: f64, height: f64) -> ControlRect {
        ControlRect { x, y, width, height }
    }

    fn rect(r: ControlRect) -> [f64; 4] {
        [r.x, r.y, r.width, r.height]
    }

    #[test]
    fn turns_follow_the_anchor_and_reject_mirrored_content_after_scale_checks() {
        let bounds = frame(10., 20., 40., 20.);
        let corner = Point { x: 10., y: 20. };
        let first = |turn: Turn| {
            assert_eq!(turn.kind, 3);
            let p = Affine(turn.matrix).apply(corner);
            [p.x, p.y]
        };
        let quarter = first(turn(bounds, 0.5, 0.5, 90., 1., 1., 1., false));
        assert!((quarter[0] - 40.).abs() < 1e-9 && (quarter[1] - 10.).abs() < 1e-9);
        assert_eq!(first(turn(bounds, 0.5, 0.5, 0., 2., 1.5, 1., false)), [-30., 10.]);
        assert_eq!(first(turn(bounds, 0.5, 0.5, 0., 1., 1., 0.5, false)), [10., 25.]);
        assert_eq!(first(turn(bounds, 0., 1., 0., 2., 1., 1., false)), [10., 0.]);
        for rtl in [false, true] {
            assert_eq!(turn(bounds, 0., 0., 0., 1., 1., 1., rtl).kind, 0);
            for (scale, x, y) in [(0., 1., 1.), (1., f64::INFINITY, 1.), (1., 1., 0.)] {
                assert_eq!(turn(bounds, 0., 0., 10., scale, x, y, rtl).kind, 1);
            }
        }
        assert_eq!(turn(bounds, 0., 0., 10., 1., 1., 1., true).kind, 2);
    }

    fn field(value: f64) -> Number {
        Number { value, present: true }
    }

    #[test]
    fn shadow_raster_covers_whole_pixels() {
        let plan = shadow(0., false, true, false, false, field(2.), Number::default(), field(3.), field(-1.));
        let bounds = frame(10., 10., 20.25, 10.);
        assert_eq!(rect(plan.extent(bounds)), [7., 3., 32.25, 22.]);
        let raster = |bounds, scale| plan.raster(bounds, scale, 8192, 4096 * 4096);
        let result = raster(bounds, 2.).unwrap();
        assert_eq!(rect(result.pixels), [14., 6., 65., 44.]);
        assert_eq!(rect(result.area), [7., 3., 32.5, 22.]);
        assert_eq!(result.away, 71.);
        assert_eq!([result.x, result.y], [148., 2.]);
        assert_eq!(result.blur, 8.);
        assert_eq!(raster(frame(-6.3, 14., 1.3, 4.), 0.75).unwrap().pixels.width, 11.);
        assert_eq!(raster(frame(-8.1, 15.8, 1.5, 4.), 1.25).unwrap().pixels.width, 17.);
        assert!(raster(bounds, 0.).is_none());
        assert!(raster(frame(0., 0., 9000., 10.), 1.).is_none());
        assert!(raster(frame(1e10, 0., 10., 10.), 1.).is_none());
        assert!(raster(frame(0., 0., 4096., 4096.), 1.).is_none());
        assert!(raster(bounds, f64::INFINITY).is_none());
    }

    #[test]
    fn pictures_rasterize_in_quarter_steps() {
        assert_eq!(device_scale(2., 0., 0., 2., true), 2.);
        assert_eq!(device_scale(1.2, 0., 0., 1.2, true), 1.25);
        assert_eq!(device_scale(0.4, 0., 0., 0.4, true), 1.);
        assert_eq!(device_scale(1., 0., 0., -3., true), 3.);
        assert_eq!(device_scale(0., 2., -2., 0., true), 2.);
        assert_eq!(device_scale(3., 4., 0., 1., false), 5.);
    }

    #[test]
    fn picture_modes_use_center_density_and_fit_unknown_modes() {
        let bounds = frame(10., 0., 40., 20.);
        let place = |mode: &str, scale| {
            rect(picture(bounds, Size { width: 40., height: 40. }, mode.as_bytes(), scale))
        };
        for mode in ["stretch", "resize"] {
            assert_eq!(place(mode, 2.), rect(bounds));
        }
        for mode in ["center", "fit", "aspect", "", "original"] {
            assert_eq!(place(mode, 2.), [20., 0., 20., 20.]);
        }
        for mode in ["fill", "aspectFill"] {
            assert_eq!(place(mode, 2.), [10., -10., 40., 40.]);
        }
        assert_eq!(place("center", 1.), [10., -10., 40., 40.]);
    }
}
