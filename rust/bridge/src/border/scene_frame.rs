#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Target {
    width: usize,
    height: usize,
    scale: f64,
    bytes: usize,
}

pub(super) fn grid_budget(size: [usize; 2], cap: isize, shadow: usize, frames: usize) -> usize {
    let area = size[0].saturating_mul(size[1]);
    let pixels = area
        .saturating_mul(frames)
        .saturating_add(shadow.saturating_mul(shadow));
    (cap.max(0) as usize)
        .saturating_sub(pixels.saturating_mul(4))
        .max(1 << 20)
}

pub(super) fn target(
    [width, height]: [f64; 2],
    scale: f64,
    cap: isize,
    shadow: usize,
    frames: usize,
    samples: usize,
    ascii: bool,
    memoryless: bool,
    tilt: bool,
) -> Target {
    let valid = 1.0..=16384.0;
    if !valid.contains(&width) || !valid.contains(&height) {
        return Target::default();
    }
    let mut scale = if scale.is_finite() {
        scale.clamp(1., 8.)
    } else {
        1.
    };
    let attachments = if ascii {
        3.
    } else if memoryless {
        0.
    } else {
        8. * samples as f64
    };
    let per_pixel = frames as f64 * 4. + attachments + if tilt { 4. / 3. } else { 0. };
    let bytes = width * height * per_pixel;
    let budget = grid_budget([0, 0], cap, shadow, frames) as f64;
    if bytes * (scale * scale) > budget {
        scale = (budget / bytes).sqrt();
    }
    let side = |v: f64| (v * scale).floor().clamp(1., 16384.) as usize;
    let (width, height) = (side(width), side(height));
    let draw = ((width * height) as f64 * per_pixel) as usize;
    let shadow_bytes = shadow.saturating_mul(shadow).saturating_mul(4);
    Target {
        width,
        height,
        scale,
        bytes: draw.saturating_add(shadow_bytes),
    }
}

#[test]
fn texture_budget_includes_the_depth_map_and_the_resolve_pass() {
    let main = target([200., 120.], 2., 1 << 26, 512, 3, 4, false, false, false);
    assert_eq!(
        (main.width, main.height, main.bytes),
        (400, 240, 400 * 240 * 44 + 512 * 512 * 4)
    );
    let cells = target(
        [200., 120.],
        f64::NAN,
        1 << 26,
        512,
        3,
        4,
        true,
        false,
        false,
    );
    assert_eq!(cells.bytes, 200 * 120 * 15 + 512 * 512 * 4);
    assert_eq!(
        grid_budget([200, 120], 1 << 26, 512, 3),
        (1 << 26) - 512 * 512 * 4 - 200 * 120 * 12
    );
    let small = target([8192., 4096.], 4., 0, 0, 3, 4, false, true, true);
    assert!(small.bytes <= 1 << 20 && small.scale < 1.);
    assert_eq!(
        target([0., 30.], 1., 0, 0, 3, 4, false, false, false).width,
        0
    );
}
