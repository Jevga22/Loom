use loom_pixels::{Area, Canvas, Run, Runs, polygon_coverage};

type Polygon = Vec<[f64; 2]>;

struct Dice(u64);

impl Dice {
    fn next(&mut self, count: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % count
    }

    fn length(&mut self) -> f64 {
        (self.next(52 * 60) as f64 - 360.) / ([1., 2., 3., 7.][self.next(4) as usize] * 60.)
    }
}

fn sample_pixels(polygons: &[Polygon], even_odd: bool) -> Vec<f32> {
    let mut result = vec![0_f32; 40 * 40];
    for row in 0..40 {
        for step in 0..8 {
            let y = row as f64 + (step as f64 + 0.5) / 8.;
            let mut crossings = Vec::new();
            for polygon in polygons {
                for (first, second) in polygon.iter().zip(polygon.iter().cycle().skip(1)) {
                    let (a, b, way) = if first[1] < second[1] {
                        (first, second, 1)
                    } else {
                        (second, first, -1)
                    };
                    if a[1] <= y && y < b[1] {
                        crossings.push((a[0] + (y - a[1]) * ((b[0] - a[0]) / (b[1] - a[1])), way));
                    }
                }
            }
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            for pair in crossings.windows(2) {
                winding += pair[0].1;
                if winding == 0 || (even_odd && winding & 1 == 0) {
                    continue;
                }
                let from = pair[0].0.max(0.);
                let to = pair[1].0.min(40.);
                for column in 0..40 {
                    let part = to.min(column as f64 + 1.) - from.max(column as f64);
                    if part > 0. {
                        result[row * 40 + column] += part as f32 / 8.;
                    }
                }
            }
        }
    }
    result.into_iter().map(|v| v.min(1.)).collect()
}

fn coverage(polygons: &[Polygon], even_odd: bool, x: i64, y: i64) -> Vec<f32> {
    let area = Area {
        columns: x..x + 40,
        rows: y..y + 40,
    };
    let runs = polygon_coverage(polygons, even_odd, &area);
    assert!(runs.is_sound());
    let mut result = vec![0.; 40 * 40];
    let mut first = 0;
    for (row, end) in result.chunks_exact_mut(40).zip(runs.ends) {
        for run in &runs.runs[first..end] {
            row[(run.start - x) as usize..(run.end - x) as usize].fill(run.value);
        }
        first = end;
    }
    result
}

#[test]
fn shape_coverage_agrees_with_samples_of_every_pixel() {
    let outer = vec![[2., 1.], [30.5, 1.], [30.5, 17.], [2., 17.]];
    let hole = vec![[8.25, 4.3], [8.25, 12.], [20., 12.], [20., 4.3]];
    let mut cases = vec![
        vec![outer.clone()],
        vec![outer.clone(), hole.clone()],
        vec![outer.clone(), hole.iter().rev().copied().collect()],
        vec![outer.clone(), outer.clone()],
        vec![vec![[-9., -4.], [60., 11.], [-9., 40.]]],
        vec![hole, outer.iter().map(|[x, y]| [*x, y + 21.]).collect()],
    ];
    let mut dice = Dice(11);
    for _ in 0..60 {
        let mut polygons = Vec::new();
        for _ in 0..=dice.next(4) {
            polygons.push(
                (0..=2 + dice.next(5))
                    .map(|_| [dice.length(), dice.length()])
                    .collect(),
            );
        }
        cases.push(polygons);
    }
    for (index, polygons) in cases.iter().enumerate() {
        for even_odd in [false, true] {
            let expected = sample_pixels(polygons, even_odd);
            assert_eq!(
                coverage(polygons, even_odd, 0, 0),
                expected,
                "case {index}, even-odd {even_odd}"
            );
            let moved: Vec<Polygon> = polygons
                .iter()
                .map(|polygon| polygon.iter().map(|[x, y]| [x - 64., y + 128.]).collect())
                .collect();
            let shifted = coverage(&moved, even_odd, -64, 128);
            for (i, (a, b)) in shifted.iter().zip(expected).enumerate() {
                assert!(
                    (a - b).abs() <= 0.0001,
                    "case {index}, even-odd {even_odd}, pixel {i}: {a} != {b}"
                );
            }
        }
    }
}

#[test]
fn layer_mask_preserves_opaque_pixels_and_rounds_partial_alpha() {
    let mut canvas = Canvas::new(0, 0, 256, 4).unwrap();
    let mut pixels = Vec::new();
    let mut mask = Runs::default();
    for _ in 0..4 {
        for value in 0..=255_u8 {
            pixels.extend([value, value / 3, 0, value]);
            let start = i64::from(value);
            mask.runs.push(Run {
                start,
                end: start + 1,
                value: f32::from(value) / 255.,
            });
        }
        mask.ends.push(mask.runs.len());
    }
    assert!(canvas.replace_bytes(&pixels));
    assert_eq!(canvas.bytes(), pixels);
    assert!(mask.is_sound());
    canvas.keep(&mask);
    for row in canvas.bytes().chunks_exact(256 * 4) {
        assert_eq!(&row[255 * 4..], &pixels[255 * 4..256 * 4]);
        assert_eq!(row[128 * 4 + 3], 64);
        assert_eq!(&row[..4], &[0; 4]);
    }
}

use super::{Affine, Frame, PictureBitmap, PictureLayer};

#[test]
fn a_layer_ending_between_pixels_stays_inside_the_picture() {
    let layer = PictureLayer::covering(Frame {
        x: -3.,
        y: -3.,
        width: 10.,
        height: 10.,
    })
    .unwrap();
    for part in [0.2, 5. / 3., 8. / 11., 12. / 7.] {
        let covered = layer.covered(Frame {
            x: -3. + part,
            y: -3. + part,
            width: 50.,
            height: 50.,
        });
        assert_eq!([covered.columns.end, covered.rows.end], [7, 7]);
    }
}

#[test]
fn pictures_are_blended_to_the_nearest_level() {
    let area = Frame {
        x: 0.,
        y: 0.,
        width: 256.,
        height: 4.,
    };
    let levels = |value: fn(u8) -> [u8; 4]| {
        let bytes: Vec<u8> = (0..1024).flat_map(|i| value(i as u8)).collect();
        let image = PictureBitmap::from_bgra(256, 4, 1024, bytes.clone()).unwrap();
        let mut layer = PictureLayer::covering(area).unwrap();
        layer
            .draw_image(&image, area, Affine::IDENTITY, true, None, None)
            .unwrap();
        assert_eq!(layer.bgra(), bytes);
        layer
    };
    let below = levels(|v| [255 - v, v / 2, 0, 255]);
    let above = levels(|v| [v, v / 3, 0, v]);
    let original = below.bgra().to_vec();
    for opacity in [1., 0.5, 0.2] {
        let mut canvas = below.clone();
        canvas.composite(&above, opacity).unwrap();
        assert_eq!(below.bgra(), original);
        assert_eq!(canvas.bgra().len(), original.len());
        for (index, &actual) in canvas.bgra().iter().enumerate() {
            let alpha = above.bgra()[index / 4 * 4 + 3];
            let rest = 1. - f32::from(alpha) / 255. * opacity;
            let expected =
                f32::from(above.bgra()[index]) * opacity + f32::from(original[index]) * rest;
            assert!(
                (f32::from(actual) - expected).abs() <= 0.501,
                "offset {index}, opacity {opacity}"
            );
        }
    }
    let mut empty = above.empty();
    empty.composite(&above, 1.).unwrap();
    assert_eq!(empty.bgra(), above.bgra());
}
