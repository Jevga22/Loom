use loom_pixels::{Clip, Image, Page, Place, coverage, draw};

type Rect = [f64; 4];

const IDENTITY: Place = Place { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };

#[derive(Clone, Copy, Debug)]
enum Form {
    Rect(Rect),
    Ellipse(Rect),
    Rounded(Rect, f64),
    Star(Rect),
}

fn point(place: &Place, x: f64, y: f64) -> [f64; 2] {
    [place.a * x + place.c * y + place.tx, place.b * x + place.d * y + place.ty]
}

fn inverted(place: &Place) -> Place {
    let Place { a, b, c, d, tx, ty } = *place;
    let whole = a * d - b * c;
    Place {
        a: d / whole,
        b: -b / whole,
        c: -c / whole,
        d: a / whole,
        tx: (c * ty - d * tx) / whole,
        ty: (b * tx - a * ty) / whole,
    }
}

fn places(transform: &Place) -> Vec<f64> {
    [*transform, inverted(transform)]
        .into_iter()
        .flat_map(|Place { a, b, c, d, tx, ty }| [a, b, c, d, tx, ty])
        .collect()
}

fn frame([x, y, width, height]: Rect, transform: &Place) -> [f64; 4] {
    let corners =
        [(x, y), (x + width, y), (x, y + height), (x + width, y + height)].map(|(x, y)| point(transform, x, y));
    let least = |axis: usize| corners.iter().fold(f64::INFINITY, |least, corner| least.min(corner[axis]));
    let most = |axis: usize| corners.iter().fold(f64::NEG_INFINITY, |most, corner| most.max(corner[axis]));
    [least(0), least(1), most(0), most(1)]
}

fn star([x, y, width, height]: Rect) -> Vec<Vec<[f64; 2]>> {
    let place = |[across, down]: [f64; 2]| [x + across * width / 24.0, y + height - down * height / 24.0];
    let mut outer = vec![[0.0, 0.0], [24.0, 0.0], [24.0, 24.0], [14.0, 8.0]].into_iter().map(place).collect::<Vec<_>>();
    let [from, first, second, to] = [[14.0, 8.0], [12.0, 4.0], [10.0, 6.0], [9.0, 9.0]].map(place);
    let span = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    let length: f64 = span(from, first) + span(first, second) + span(second, to);
    let count = ((length.sqrt() * 2.0) as i64).clamp(4, 64);
    for step in 1..=count {
        let t = step as f64 / count as f64;
        let u = 1.0 - t;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        outer.push(std::array::from_fn(|axis| a * from[axis] + b * first[axis] + c * second[axis] + d * to[axis]));
    }
    outer.push(place([0.0, 24.0]));
    let holes =
        [[[3.0, 3.0], [3.0, 8.0], [6.0, 8.0], [6.0, 3.0]], [[11.0, 16.0], [11.0, 22.0], [14.0, 22.0], [14.0, 16.0]]];
    [vec![outer], holes.map(|hole| hole.map(place).to_vec()).to_vec()].concat()
}

impl Form {
    fn rect(&self) -> Rect {
        match *self {
            Self::Rect(rect) | Self::Ellipse(rect) | Self::Rounded(rect, _) | Self::Star(rect) => rect,
        }
    }

    fn numbers(&self) -> Vec<f64> {
        let mut numbers = match *self {
            Self::Rect(_) => vec![0.0],
            Self::Ellipse(_) => vec![1.0],
            Self::Rounded(_, radius) => vec![2.0, radius],
            Self::Star(rect) => {
                let rings = star(rect);
                let mut numbers = vec![3.0, 0.0, rings.iter().map(Vec::len).sum::<usize>() as f64];
                for ring in rings {
                    for (index, [x, y]) in ring.into_iter().enumerate() {
                        numbers.extend([if index == 0 { 0.0 } else { 1.0 }, x, y]);
                    }
                }
                return numbers;
            }
        };
        numbers.extend(self.rect());
        numbers
    }

    fn holds(&self, [x, y]: [f64; 2]) -> bool {
        let [left, top, width, height] = self.rect();
        let (across, down) = (x - (left + width / 2.0), y - (top + height / 2.0));
        match *self {
            Self::Rect(_) => x >= left && x < left + width && y >= top && y < top + height,
            Self::Ellipse(_) => (across / (width / 2.0)).powi(2) + (down / (height / 2.0)).powi(2) <= 1.0,
            Self::Rounded(_, radius) => {
                let across = (across.abs() - width / 2.0 + radius).max(0.0);
                let down = (down.abs() - height / 2.0 + radius).max(0.0);
                let is_inside = x >= left && x <= left + width && y >= top && y <= top + height;
                across * across + down * down <= radius * radius && is_inside
            }
            Self::Star(rect) => {
                let mut turns = 0;
                for ring in star(rect) {
                    for (index, &[to_x, to_y]) in ring.iter().enumerate() {
                        let [from_x, from_y] = ring[(index + ring.len() - 1) % ring.len()];
                        let is_crossed = (from_y <= y) != (to_y <= y);
                        if is_crossed && from_x + (y - from_y) / (to_y - from_y) * (to_x - from_x) > x {
                            turns += if to_y > from_y { 1 } else { -1 };
                        }
                    }
                }
                turns != 0
            }
        }
    }

    fn sampled(&self, inverse: &Place, x: usize, y: usize) -> f32 {
        let holds = |across: f64, down: f64| self.holds(point(inverse, x as f64 + across, y as f64 + down));
        if holds(0.0, 0.0) && holds(1.0, 0.0) && holds(0.0, 1.0) && holds(1.0, 1.0) {
            return 1.0;
        }
        let place = |step: usize| (step as f64 + 0.5) / 8.0;
        (0..64).filter(|step| holds(place(step % 8), place(step / 8))).count() as f32 / 64.0
    }
}

fn covered(form: &Form, transform: &Place, width: usize, height: usize) -> Vec<f32> {
    let mut values = vec![9.0; width * height];
    let program = [places(transform), form.numbers()].concat();
    assert_eq!(coverage(&program, width, height, false, &mut values), Ok(()));
    values
}

fn noise(width: usize, height: usize, mut state: u32) -> Vec<u8> {
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let alpha = if y % 3 == 0 || x % 5 == 0 { 255 } else { state >> 24 };
            pixels.extend([0, 8, 16].map(|shift| ((state >> shift & 255) * alpha / 255) as u8));
            pixels.push(alpha as u8);
        }
    }
    pixels
}

fn copied(image: Image, rect: Rect, quality: f64, transform: &Place, width: usize, height: usize) -> Vec<u8> {
    let frame = frame(rect, transform);
    let mut program = vec![0.0, 1.0, 1.0, 3.0];
    program.extend(places(transform));
    program.extend(rect);
    program.extend(frame);
    program.push(quality);
    program.push(0.0);
    let page = Page { width, height, bytes_per_row: width * 4, is_opaque: false };
    let mut pixels = vec![0; width * height * 4];
    assert_eq!(draw(&mut pixels, &page, &program, &[image], None), Ok(()));
    pixels
}

fn pixel(pixels: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    std::array::from_fn(|channel| pixels[(y * width + x) * 4 + channel])
}

#[test]
fn a_smaller_picture_is_copied_to_its_place() {
    let source = noise(40, 30, 11);
    let transform = Place { a: 1.0, b: 0.0, c: 0.0, d: -1.0, tx: 0.0, ty: 40.0 };
    for (width, height) in [(32, 24), (20, 15), (13, 30), (7, 4)] {
        let rect = [5.0, 3.0, width as f64, height as f64];
        let image = Image::new(&source, 40, 30, 160).unwrap();
        let pixels = copied(image, rect, 3.0, &transform, 50, 40);
        let (across, down) = (40.0 / width as f64, 30.0 / height as f64);
        let share = |index: usize, step: f64, pixel: usize| {
            let (from, to) = (index as f64 * step, (index + 1) as f64 * step);
            ((pixel as f64 + 1.0).min(to) - (pixel as f64).max(from)).max(0.0) / step
        };
        let top = 40 - 3 - height;
        for y in 0..40 {
            for x in 0..50 {
                let mut sums = [0.0; 4];
                if (5..5 + width).contains(&x) && (top..top + height).contains(&y) {
                    for (index, level) in source.as_chunks::<4>().0.iter().enumerate() {
                        let part = share(x - 5, across, index % 40) * share(y - top, down, index / 40);
                        sums.iter_mut().zip(level).for_each(|(sum, &level)| *sum += f64::from(level) * part);
                    }
                }
                for (level, sum) in pixel(&pixels, 50, x, y).into_iter().zip(sums) {
                    assert!((f64::from(level) - sum).abs() <= 0.5 + 1e-9, "{width} {height} {x} {y}");
                }
            }
        }
    }
}

#[test]
fn rows_of_a_gradient_hold_the_color_of_every_pixel() {
    let colors = [[1.0, 0.2, 0.0, 1.0], [0.0, 0.4, 1.0, 0.5], [0.3, 0.9, 0.1, 1.0]];
    let turned = Place { b: 0.5, ..IDENTITY };
    let page = Page { width: 12, height: 14, bytes_per_row: 48, is_opaque: false };
    for (end, place) in [([0.0, 12.0], IDENTITY), ([9.0, 12.0], IDENTITY), ([0.0, 12.0], turned)] {
        let mut program = vec![0.0, 0.0, 0.5, 4.0];
        program.extend(places(&inverted(&place)));
        program.extend([0.0, 0.0, end[0], end[1], 3.0]);
        program.extend(colors.as_flattened());
        program.push(0.0);
        let drawn = |columns: std::ops::Range<usize>| {
            let mut pixels = vec![0; 14 * 48];
            let clip = Clip { columns, rows: 0..14, mask: None, is_crisp: false };
            assert_eq!(draw(&mut pixels, &page, &program, &[], Some(&clip)), Ok(()));
            pixels
        };
        let rows = drawn(2..12);
        for x in 0..12 {
            let alone = drawn(x..x + 1);
            for y in 0..14 {
                let expected = if x < 2 { [0; 4] } else { pixel(&alone, 12, x, y) };
                assert_eq!(pixel(&rows, 12, x, y), expected, "{end:?} {x} {y}");
            }
        }
    }
}

#[test]
fn rows_of_an_ellipse_count_the_samples_of_every_pixel() {
    let ellipse = Form::Ellipse([1.5, 2.0, 17.0, 11.0]);
    let values = covered(&ellipse, &IDENTITY, 24, 16);
    for (index, value) in values.into_iter().enumerate() {
        assert_eq!(value, ellipse.sampled(&IDENTITY, index % 24, index / 24), "{index}");
    }
}

#[test]
fn rows_of_a_rect_share_the_edges() {
    let values = covered(&Form::Rect([1.25, 0.5, 2.5, 2.0]), &IDENTITY, 5, 3);
    let expected = [[0.0, 0.375, 0.5, 0.375, 0.0], [0.0, 0.75, 1.0, 0.75, 0.0], [0.0, 0.375, 0.5, 0.375, 0.0]];
    assert_eq!(values, expected.as_flattened());
}

#[test]
fn a_small_fill_blends_fractional_edges_inside_the_clip() {
    let page = Page { width: 4, height: 3, bytes_per_row: 20, is_opaque: false };
    let clip = Clip { columns: 1..3, rows: 0..3, mask: None, is_crisp: false };
    let mut program = vec![0.0, 0.0, 0.5, 1.0, 1.0, 0.0, 0.0, 0.5];
    program.extend(places(&IDENTITY));
    program.extend(Form::Rect([0.25, 0.5, 2.5, 2.0]).numbers());
    let mut pixels = [0, 0, 255, 255].repeat(15);
    draw(&mut pixels, &page, &program, &[], Some(&clip)).unwrap();
    let red = [0, 32, 24, 0, 0, 0, 64, 48, 0, 0, 0, 32, 24, 0, 0];
    assert_eq!(pixels, red.map(|r| [r, 0, 255 - r, 255]).as_flattened());
}

#[test]
fn turned_and_reflected_shapes_match_the_sample_grid() {
    let place = |a, b, c, d, tx, ty| Place { a, b, c, d, tx, ty };
    let upright = [IDENTITY, place(-1.5, 0.0, 0.0, 0.75, 10.25, 0.5), place(0.5, 0.0, 0.0, -2.0, 0.25, 8.75)];
    let turned = [
        place(1.0, 0.25, -0.5, 1.0, 1.5, 0.0),
        place(0.7, 0.7, -0.7, 0.7, 5.0, -1.0),
        place(0.0, 1.25, -0.8, 0.1, 8.0, 1.0),
        place(1.0, 0.0, 0.6, 1.0, 0.0, 0.0),
        place(1.0, -0.4, 0.0, 1.0, 0.0, 3.0),
    ];
    let rects: [Rect; 4] =
        [[0.2, 0.3, 0.6, 0.4], [-1.25, 1.3, 9.75, 0.25], [0.75, -0.5, 7.5, 6.25], [0.5, 0.0625, 5.0, 2.375]];
    for (index, transform) in upright.iter().chain(&turned).enumerate() {
        let inverse = inverted(transform);
        for rect in rects {
            let corner = rect[2].min(rect[3]) / 3.0;
            let mut forms = vec![Form::Ellipse(rect), Form::Rounded(rect, corner), Form::Star(rect)];
            forms.extend((index >= upright.len()).then_some(Form::Rect(rect)));
            for form in forms {
                for (index, value) in covered(&form, transform, 12, 10).into_iter().enumerate() {
                    let (x, y) = (index % 12, index / 12);
                    assert_eq!(value, form.sampled(&inverse, x, y), "{form:?} {transform:?} {x} {y}");
                }
            }
        }
        let [x, y, width, height] = rects[2];
        let grown = |by: f64| Form::Ellipse([x - by, y - by, width + by * 2.0, height + by * 2.0]);
        let (outer, inner) = (grown(0.75), grown(-0.75));
        let mut program = vec![0.0, 0.0, 1.0, 2.0, 0.0, 0.0, 0.0, 1.0];
        program.extend(places(transform));
        program.extend([x, y, width, height, 1.5]);
        let page = Page { width: 12, height: 10, bytes_per_row: 48, is_opaque: false };
        let mut pixels = vec![0; 480];
        assert_eq!(draw(&mut pixels, &page, &program, &[], None), Ok(()));
        for (index, level) in pixels.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (index % 12, index / 12);
            let part = outer.sampled(&inverse, x, y) - inner.sampled(&inverse, x, y);
            assert_eq!(level[3], (part * 255.0).round() as u8, "ring {transform:?} {x} {y}");
        }
    }
}

#[test]
fn a_turned_picture_reads_between_its_pixels() {
    const BLENDS: [f32; 9] = [0.0, 0.0625, 0.125, 0.25, 0.5, 0.75, 0.875, 0.9375, 1.0];
    let (source, rect) = (noise(9, 7, 13), [1.0, 2.0, 18.0, 10.5]);
    let transform = inverted(&Place { a: 0.8, b: 0.3, c: -0.25, d: 0.9, tx: 1.1, ty: -0.7 });
    let inverse = inverted(&transform);
    let shares = covered(&Form::Rect(rect), &transform, 24, 16);
    let color = |x: f64, y: f64| {
        let level = pixel(&source, 9, x.clamp(0.0, 8.0) as usize, y.clamp(0.0, 6.0) as usize);
        level.map(|level| f32::from(level) / 255.0)
    };
    let mix = |a: [f32; 4], b: [f32; 4], part: f32| -> [f32; 4] {
        std::array::from_fn(|channel| a[channel] * (1.0 - part) + b[channel] * part)
    };
    for quality in [1.0, 0.0] {
        let pixels = copied(Image::new(&source, 9, 7, 36).unwrap(), rect, quality, &transform, 24, 16);
        for (index, &share) in shares.iter().enumerate() {
            let [x, y] = point(&inverse, (index % 24) as f64 + 0.5, (index / 24) as f64 + 0.5);
            let (u, v) = ((x - rect[0]) / rect[2] * 9.0, (rect[1] + rect[3] - y) / rect[3] * 7.0);
            let expected = if quality == 1.0 {
                color(u.floor(), v.floor())
            } else {
                let (left, top) = ((u - 0.5).floor(), (v - 0.5).floor());
                let [across, down] = [u - 0.5 - left, v - 0.5 - top].map(|part| BLENDS[(part * 8.0).round() as usize]);
                let upper = mix(color(left, top), color(left + 1.0, top), across);
                let lower = mix(color(left, top + 1.0), color(left + 1.0, top + 1.0), across);
                mix(upper, lower, down)
            };
            let expected = expected.map(|value| (value * share * 255.0).round() as u8);
            assert_eq!(pixel(&pixels, 24, index % 24, index / 24), expected, "{quality} {index}");
        }
    }
}

#[test]
fn a_moved_picture_reads_padded_rows_and_limits_color_to_alpha() {
    let pixels = [80, 35, 80, 80, 10, 20, 30, 40, 255, 255, 255, 0, 0, 0, 0, 0, 245, 50, 201, 255, 255, 255, 255, 0];
    let mut over_alpha = pixels;
    (over_alpha[0], over_alpha[2], over_alpha[13]) = (140, 91, 45);
    let transform = Place { a: 1.0, b: 0.0, c: 0.0, d: -1.0, tx: 4.0, ty: 5.0 };
    for bytes in [pixels, over_alpha] {
        let image = Image::new(&bytes, 2, 2, 12).unwrap();
        let drawn = copied(image, [0.0, 0.0, 2.0, 2.0], 0.0, &transform, 8, 6);
        let expected = [[80, 35, 80, 80], [10, 20, 30, 40], [0; 4], [245, 50, 201, 255]];
        for (index, expected) in expected.into_iter().enumerate() {
            assert_eq!(pixel(&drawn, 8, 4 + index % 2, 3 + index / 2), expected);
        }
        assert_eq!(drawn.iter().filter(|&&level| level > 0).count(), 12);
    }
}

#[test]
fn every_pixel_is_mixed_by_its_blend() {
    let (under, packed) = (noise(16, 9, 3), noise(16, 9, 5));
    let over: Vec<u8> = packed.chunks(64).flat_map(|row| [row, &[77; 4]].concat()).collect();
    let images = [Image::new(&under, 16, 9, 64).unwrap(), Image::new(&over, 16, 9, 68).unwrap()];
    let (rect, transform) = ([0.0, 0.0, 16.0, 9.0], Place { a: 1.0, b: 0.0, c: 0.0, d: -1.0, tx: 0.0, ty: 9.0 });
    let step = |blend: f64, opacity: f64, image: f64| {
        let mut program = vec![0.0, blend, opacity, 3.0];
        program.extend(places(&transform));
        program.extend(rect);
        program.extend(frame(rect, &transform));
        program.extend([0.0, image]);
        program
    };
    for (name, blend) in [("normal", 0.0), ("copy", 1.0), ("source in", 3.0), ("destination in", 4.0)] {
        for (opacity, is_opaque) in [(1.0, false), (1.0, true), (0.5, false)] {
            let page = Page { width: 16, height: 9, bytes_per_row: 64, is_opaque };
            let mut pixels = [0, 0, 0, if is_opaque { 255 } else { 0 }].repeat(16 * 9);
            let program = [step(1.0, 1.0, 0.0), step(blend, opacity, 1.0)].concat();
            assert_eq!(draw(&mut pixels, &page, &program, &images, None), Ok(()));
            for (x, y) in (0..9).flat_map(|y| (0..16).map(move |x| (x, y))) {
                let mut bottom = pixel(&under, 16, x, y).map(|level| f32::from(level) / 255.0);
                let top = pixel(&packed, 16, x, y).map(|level| f32::from(level) / 255.0 * opacity as f32);
                if is_opaque {
                    bottom[3] = 1.0;
                }
                let expected: [u8; 4] = std::array::from_fn(|channel| {
                    let mixed = match name {
                        "normal" => top[channel] + bottom[channel] * (1.0 - top[3]),
                        "source in" => top[channel] * bottom[3],
                        "destination in" => bottom[channel] * top[3],
                        _ => top[channel],
                    };
                    if is_opaque && channel == 3 { 255 } else { (mixed * 255.0).round().clamp(0.0, 255.0) as u8 }
                });
                assert_eq!(pixel(&pixels, 16, x, y), expected, "{name} {opacity} {is_opaque} {x} {y}");
            }
        }
    }
}

#[test]
fn a_picture_of_the_same_size_still_filters_and_reflects() {
    let image = Image::new(&[20, 60, 80, 100, 100, 120, 140, 200], 2, 1, 8).unwrap();
    for (a, tx, expected) in [(1.0, -0.5, [60, 50]), (-1.0, 2.0, [100, 20])] {
        let transform = Place { a, b: 0.0, c: 0.0, d: -1.0, tx, ty: 1.0 };
        let drawn = copied(image, [0.0, 0.0, 2.0, 1.0], 0.0, &transform, 2, 1);
        assert_eq!([drawn[0], drawn[4]], expected);
    }
}
