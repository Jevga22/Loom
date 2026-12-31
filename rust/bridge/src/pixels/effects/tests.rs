use super::*;

fn bitmap(width: usize, height: usize, padding: usize) -> Page {
    Page {
        width,
        height,
        bytes_per_row: width * 4 + padding,
        is_opaque: false,
    }
}

#[test]
fn scaled_radii_truncate_and_skip_invalid_or_empty_corners() {
    assert_eq!([3.7, 0., -2., 0.4].map(|r| side(r, 2.)), [Some(7), None, None, None]);
    assert_eq!(side(0.4, 3.), Some(1));
    assert_eq!(side(4096.9, 1.), Some(4096));
    for r in [4097., f64::INFINITY, f64::NAN, 1e9] {
        assert_eq!(side(r, 1.), None);
    }
}

#[test]
fn each_disc_faces_inward_and_leaves_the_middle_and_padding_untouched() {
    let page = bitmap(20, 12, 16);
    let mut pixels = vec![255; page.bytes_per_row * page.height];
    for corner in 0..4 {
        let mask = disc(corner, 5).unwrap();
        let outer = [0, 4, 20, 24][corner];
        assert_eq!(mask[outer], 0);
        assert_eq!(mask[24 - outer], 255);
    }
    apply(&page, &[IMAGE, 1., 5., 5., 5., 5., 1.], &mut pixels).unwrap();
    let alpha = |x: usize, y: usize| pixels[y * page.bytes_per_row + x * 4 + 3];
    for (x, y) in [(0, 0), (19, 0), (0, 11), (19, 11)] {
        assert_eq!(alpha(x, y), 0);
    }
    for (x, y) in [(10, 0), (0, 6), (19, 6), (10, 11), (10, 6)] {
        assert_eq!(alpha(x, y), 255);
    }
    for y in 0..12 {
        for x in 0..20 {
            assert_eq!(alpha(x, y), alpha(19 - x, y));
            assert_eq!(alpha(x, y), alpha(x, 11 - y));
        }
        assert_eq!(
            &pixels[y * page.bytes_per_row + 80..(y + 1) * page.bytes_per_row],
            &[255; 16]
        );
    }
}

#[test]
fn overlapping_discs_are_cropped_from_their_own_corner_in_order() {
    let page = bitmap(4, 3, 0);
    let mut pixels = [255; 48];
    apply(&page, &[IMAGE, 1., 9., 0., 0., 7., 1.], &mut pixels).unwrap();
    assert_eq!(pixels[3], 0);
    assert_eq!(pixels[47], 0);
    let mask: Vec<_> = (0..49).collect();
    pixels.fill(255);
    multiply(&page, &mut pixels, 3, 7, &mask);
    for y in 0..3 {
        for x in 0..4 {
            assert_eq!(pixels[(y * 4 + x) * 4], mask[(y + 4) * 7 + x + 3]);
        }
    }
    let mut pair = [200, 100, 50, 128, 255, 255, 255, 255];
    multiply(&bitmap(2, 1, 0), &mut pair, 0, 1, &[128]);
    assert_eq!(pair, [100, 50, 25, 64, 255, 255, 255, 255]);
}

#[test]
fn masks_are_shared_by_key_and_evicted_as_a_group() {
    let cache = Cache(Mutex::new(BTreeMap::new()));
    let first = cache.get(0, 2).unwrap();
    assert!(Arc::ptr_eq(&first, &cache.get(0, 2).unwrap()));
    assert!(!Arc::ptr_eq(&first, &cache.get(1, 2).unwrap()));
    for n in 3..=65 {
        cache.get(0, n).unwrap();
    }
    assert_eq!(cache.0.lock().unwrap().len(), 1);
    assert!(cache.get(0, 0).is_none());
    assert_eq!(cache.0.lock().unwrap().len(), 1);
}

#[test]
fn malformed_effects_never_touch_the_destination() {
    let mut short = [255; 12];
    assert!(
        apply(
            &bitmap(2, 2, 0),
            &[IMAGE, 1., 1., 1., 1., 1., 1.],
            &mut short
        )
        .is_none()
    );
    assert_eq!(short, [255; 12]);
    let mut pixels = [255; 16];
    multiply(&bitmap(2, 2, 0), &mut pixels, 0, 2, &[0; 3]);
    let header = [2., 2., 8., 0., 0., 2., 0., 2., 0., 0.];
    let command = [&header[..], &[IMAGE, 1., 1., 1., 1., 1., 1.]].concat();
    assert!(!crate::pixels::draw(&command, &[], &[1.; 4], &mut pixels));
    assert!(!crate::pixels::draw(&command[..15], &[], &[], &mut pixels));
    assert!(
        apply(
            &bitmap(2, 2, 0),
            &[SHADOW, 1., 1., 0., 1., 0., 1., f64::NAN],
            &mut pixels
        )
        .is_none()
    );
    assert_eq!(pixels, [255; 16]);
}

#[test]
fn image_effects_handle_plain_rounded_blurred_and_oversized_corners() {
    let page = bitmap(12, 12, 0);
    let solid = [255; 12 * 12 * 4];
    for (radius, kernel) in [(0., 1.), (4., 1.), (4., 3.), (1e9, 1.)] {
        let mut pixels = solid;
        apply(
            &page,
            &[IMAGE, 1., radius, radius, radius, radius, kernel],
            &mut pixels,
        )
        .unwrap();
        if radius == 4. {
            assert_eq!(pixels[3], 0);
            assert_eq!(pixels[(6 * 12 + 6) * 4 + 3], 255);
        } else {
            assert_eq!(pixels, solid);
        }
    }
}

#[test]
fn image_blurs_three_times_before_masking_and_keeps_row_padding() {
    let mut pixels = [0; 7 * 31];
    for row in pixels.chunks_exact_mut(31) {
        row[..4].fill(255);
        row[28..].fill(123);
    }
    let program = [
        7., 7., 31., 0., 0., 7., 0., 7., 0., 0., IMAGE, 2., 2., 0., 0., 0., 3.,
    ];
    assert!(crate::pixels::draw(&program, &[], &[], &mut pixels));
    assert_eq!(&pixels[..4], &[0; 4]);
    for row in pixels.chunks_exact(31) {
        assert_eq!(&row[28..], &[123; 3]);
    }
    for (pixel, expected) in pixels[6 * 31..]
        .chunks_exact(4)
        .zip([123, 85, 38, 9, 0, 0, 0])
    {
        assert_eq!(pixel, &[expected; 4]);
    }
}

#[test]
fn invalid_image_kernels_leave_every_byte_untouched() {
    let original = [167; 64];
    for kernel in [-7., 0., 2., 3.5, 4294967296., f64::INFINITY, f64::NAN] {
        let mut pixels = original;
        assert!(
            apply(
                &bitmap(4, 4, 0),
                &[IMAGE, 1., 4., 4., 4., 4., kernel],
                &mut pixels
            )
            .is_none()
        );
        assert_eq!(pixels, original);
    }
}

#[test]
fn picture_corners_match_the_previous_swift_masks() {
    let sizes = [(19., 23.), (40., 40.), (23.5, 18.25)];
    let shapes = [
        [0., 0., 0., 0.],
        [1., 1., 1., 1.],
        [11., 11., 11., 11.],
        [2., 4., 7., 1.],
        [0., 0., 4., 8.],
        [3.5, 0.5, 2.25, 1.25],
        [0., 0., 20., 20.],
        [4., 4., 25., 19.],
        [25., 0., 9., 19.],
        [8., 10., 25., 30.],
    ];
    let colors = [[0, 0, 0, 255], [255; 4], [115, 77, 32, 128]];
    let mut recorded = 14_695_981_039_346_656_037u64;
    for scale in [1., 1.25, 1.5, 1.75, 2., 3.] {
        for (w, h) in sizes {
            let (width, height) = ((w * scale) as usize, (h * scale) as usize);
            let page = bitmap(width, height, (64 - width * 4 % 64) % 64);
            for radii in shapes {
                let [tl, tr, bl, br] = radii.map(|r| (r * scale) as usize);
                let overlaps = tl + tr > width || bl + br > width
                    || tl + bl > height || tr + br > height
                    || (tl + br).max(tr + bl) > width.max(height);
                let limit = if radii == [0.; 4] { 0 } else if overlaps { 2 } else { 1 };
                for color in colors {
                    let mut source = vec![0; page.bytes_per_row * height];
                    for row in source.chunks_exact_mut(page.bytes_per_row) {
                        for pixel in row[..width * 4].chunks_exact_mut(4) {
                            pixel.copy_from_slice(&color);
                        }
                    }
                    let mut expected = source.clone();
                    for (corner, radius) in [tl, tr, bl, br].into_iter().enumerate() {
                        if radius == 0 {
                            continue;
                        }
                        let alpha = disc(corner, radius).unwrap();
                        let mask: Vec<_> = alpha.iter().flat_map(|&a| [0, 0, 0, a]).collect();
                        let image = loom_pixels::Image::new(&mask, radius, radius, radius * 4).unwrap();
                        let pixels = radius as f64;
                        let side = pixels / scale;
                        let x = if corner % 2 == 0 { 0. } else { (width as f64 - pixels) / scale };
                        let y = if corner < 2 { (height as f64 - pixels) / scale } else { 0. };
                        let rect = [x, y, side, side];
                        let transform = [scale, 0., 0., -scale, 0., height as f64];
                        let inverse = [1. / scale, 0., 0., -1. / scale, 0., height as f64 / scale];
                        let frame = [x * scale, height as f64 - (y + side) * scale, (x + side) * scale, height as f64 - y * scale];
                        let program = [&[0., 4., 1., 3.][..], &transform, &inverse, &rect, &frame, &[0., 0.]].concat();
                        draw(&mut expected, &page, &program, &[image], None).unwrap();
                    }
                    for &byte in &expected {
                        recorded = (recorded ^ u64::from(byte)).wrapping_mul(1_099_511_628_211);
                    }
                    let mut actual = source;
                    apply(&page, &[IMAGE, scale, radii[0], radii[1], radii[2], radii[3], 1.], &mut actual).unwrap();
                    let delta = actual.iter().zip(&expected).map(|(&a, &b)| a.abs_diff(b)).max().unwrap();
                    assert!(delta <= limit, "{w}x{h} at {scale}, {radii:?}, overlapping={overlaps}: {delta} > {limit}");
                }
            }
        }
    }
    assert_eq!(recorded, 0x39d0a41c8caa1b1c, "recorded legacy Swift pictures");
}
