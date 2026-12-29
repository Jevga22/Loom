use super::guard;
use loom_motion::transforms::Matrix;
use loom_runtime::controls::{Point, hit::ProjectivePose};

#[repr(C)]
#[derive(Clone, Copy)]
struct Transform {
    elements: [f64; 16],
}

impl From<Matrix> for Transform {
    fn from(value: Matrix) -> Self {
        Self { elements: value.0 }
    }
}

#[derive(Default)]
#[repr(C)]
struct Hit {
    x: f64,
    y: f64,
    found: bool,
}

impl Transform {
    fn pose(&self, x: f64, y: f64) -> ProjectivePose {
        let [xx, xy, _, xw, yx, yy, _, yw, _, _, _, _, tx, ty, _, tw] = self.elements;
        ProjectivePose {
            center: Point { x, y },
            xx,
            xy,
            xw,
            yx,
            yy,
            yw,
            tx,
            ty,
            tw,
        }
    }
}

fn unpose(t: Transform, x: f64, y: f64, cx: f64, cy: f64, plugin: bool) -> Hit {
    let pose = t.pose(cx, cy);
    let Some(p) = pose.unpose(Point { x, y }, plugin) else {
        return Hit::default();
    };
    let projective = pose.xw != 0. || pose.yw != 0. || pose.tw != 1.;
    Hit {
        x: p.x,
        y: p.y,
        found: plugin || !projective || p.x != -f64::MAX,
    }
}

control_calls! {
    fn loom_matrix_unpose(t:Transform, x:f64, y:f64, cx:f64, cy:f64, plugin:bool) -> Hit = Hit::default(),
        unpose(t, x, y, cx, cy, plugin);
    fn loom_matrix_translation(t:Transform) -> bool = false, t.pose(0., 0.).is_translation();
    fn loom_matrix_rotation(angle:f64, x:f64, y:f64, z:f64) -> Transform = Matrix::IDENTITY.into(),
        Matrix::rotation(angle, [x, y, z]).into();
    fn loom_matrix_mix(a:Transform, b:Transform, k:f64) -> Transform = a,
        Matrix(a.elements).interpolated(Matrix(b.elements), k).into();
    fn loom_matrix_concat(a:Transform, b:Transform) -> Transform = a,
        Matrix(a.elements).concat(Matrix(b.elements)).into();
    fn loom_matrix_translate(a:Transform, x:f64, y:f64, z:f64) -> Transform = a,
        Matrix(a.elements).translated(x, y, z).into();
    fn loom_matrix_scale(a:Transform, x:f64, y:f64, z:f64) -> Transform = a,
        Matrix(a.elements).scaled(x, y, z).into();
    fn loom_matrix_rotate(a:Transform, angle:f64, x:f64, y:f64, z:f64) -> Transform = a,
        Matrix(a.elements).rotated(angle, [x, y, z]).into();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_border_preserves_every_component_and_composition_order() {
        let a = Matrix(std::array::from_fn(|i| i as f64 - 7.));
        let b = Matrix(std::array::from_fn(|i| (i * i) as f64 + 1.));
        assert_ne!(a.concat(b), b.concat(a));
        assert_eq!(
            loom_matrix_concat(a.into(), b.into()).elements,
            a.concat(b).0
        );
        assert_eq!(
            loom_matrix_mix(a.into(), b.into(), 0.25).elements,
            a.interpolated(b, 0.25).0
        );
        assert_eq!(
            loom_matrix_translate(a.into(), -2., 3., 4.).elements,
            a.translated(-2., 3., 4.).0
        );
        assert_eq!(
            loom_matrix_scale(a.into(), 3., 0.5, -1.).elements,
            a.scaled(3., 0.5, -1.).0
        );
        assert_eq!(
            loom_matrix_rotate(a.into(), 1., 3., 2., 1.).elements,
            a.rotated(1., [3., 2., 1.]).0
        );
    }

    #[test]
    fn rotation_is_independent_of_axis_magnitude_and_ignores_invalid_axes() {
        let rotation = |scale: f64| {
            loom_matrix_rotation(std::f64::consts::FRAC_PI_3, scale, -2. * scale, 2. * scale)
                .elements
        };
        for magnitude in [f64::MAX / 4., f64::MIN_POSITIVE] {
            assert_eq!(rotation(magnitude), rotation(1.));
        }
        for x in [0., f64::INFINITY, f64::NAN] {
            assert_eq!(
                loom_matrix_rotation(1., x, 0., 0.).elements,
                Matrix::IDENTITY.0
            );
        }
    }

    #[test]
    fn singular_local_poses_are_misses_but_plugins_preserve_the_point() {
        let singular: Transform = Matrix::IDENTITY.scaled(0., 1., 1.).into();
        assert!(!loom_matrix_unpose(singular, 5., 7., 10., 20., false).found);
        let p = loom_matrix_unpose(singular, 5., 7., 10., 20., true);
        assert_eq!((p.x, p.y, p.found), (5., 7., true));
    }

    #[test]
    fn points_behind_the_projection_remain_outside_for_plugins() {
        let mut t: Transform = Matrix::IDENTITY.into();
        assert!(loom_matrix_translation(t));
        t.elements[3] = -1.;
        assert!(!loom_matrix_translation(t));
        assert!(!loom_matrix_unpose(t, -2., 0., 0., 0., false).found);
        let p = loom_matrix_unpose(t, -2., 0., 0., 0., true);
        assert_eq!((p.x, p.y), (-f64::MAX, -f64::MAX));
    }

    #[test]
    fn a_centered_pose_inverts_translation_scale_and_axis_skew() {
        let mut t: Transform = Matrix::IDENTITY.into();
        t.elements[0] = 2.;
        t.elements[1] = 1.;
        t.elements[5] = 3.;
        t.elements[12] = 5.;
        t.elements[13] = -3.;
        for plugin in [true, false] {
            let p = loom_matrix_unpose(t, 23., 27., 10., 20., plugin);
            assert_eq!((p.x, p.y, p.found), (14., 22., true));
        }
    }
}
