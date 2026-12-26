use std::{array::from_fn, f64::consts::PI, iter::zip, sync::Mutex, thread};

const LOBES: f64 = 3.;
const ONE: f32 = 16384.;
const LEVELS: f32 = 32.;
const MOST_IN_SINGLE: usize = 1 << 13;
const MAX_THREADS: usize = 4;
const PIXELS_FOR_THREADS: usize = 1 << 18;

type Pixel = [u8; 4];

struct Taps {
    count: usize,
    first: Vec<usize>,
    weights: Vec<f32>,
}

impl Taps {
    fn new(cells: usize, length: f64, count: usize) -> Self {
        let scale = length / count as f64;
        let reach = scale * LOBES;
        let taps = cells.min((reach * 2.).ceil() as usize + 1);
        let mut first = Vec::with_capacity(count);
        let mut weights = Vec::with_capacity(count * taps);
        for index in 0..count {
            let center = (index as f64 + 0.5) * scale - 0.5;
            let start = ((center - reach).ceil().max(0.) as usize).min(cells - taps);
            let parts: Vec<f64> = (start..start + taps)
                .map(|cell| cell as f64)
                .map(|cell| lanczos((cell - center) / scale) * (length - cell).min(1.))
                .collect();
            let sum: f64 = parts.iter().sum();
            weights.extend(parts.iter().map(|part| (part / sum) as f32));
            first.push(start);
        }
        Self { count: taps, first, weights }
    }

    fn at(&self, index: usize) -> (usize, &[f32]) {
        (self.first[index], &self.weights[index * self.count..][..self.count])
    }
}

fn lanczos(x: f64) -> f64 {
    if x == 0. {
        1.
    } else if x.abs() < LOBES {
        let angle = x * PI;
        LOBES * angle.sin() * (angle / LOBES).sin() / (angle * angle)
    } else {
        0.
    }
}

fn averaged(pixels: &[Pixel], width: usize, (across, down): (usize, usize)) -> Vec<Pixel> {
    let mut sums = vec![[0_u32; 4]; width];
    let mut cells = Vec::with_capacity(width.div_ceil(across) * pixels.len().div_ceil(width * down));
    for rows in pixels.chunks(width * down) {
        sums.fill([0; 4]);
        for row in rows.chunks_exact(width) {
            for (sum, &byte) in zip(sums.as_flattened_mut(), row.as_flattened()) {
                *sum += u32::from(byte);
            }
        }
        let lines = rows.len() / width;
        cells.extend(sums.chunks(across).map(|cell| match cell.len() * lines {
            count @ ..=MOST_IN_SINGLE => {
                let mut sum = [count as u32 / 2; 4];
                for pixel in cell {
                    for channel in 0..4 {
                        sum[channel] += pixel[channel];
                    }
                }
                let share = (1. / count as f32).next_up();
                sum.map(|value| (value as f32 * share) as u8)
            }
            count => from_fn(|channel| {
                let sum: u64 = cell.iter().map(|pixel| u64::from(pixel[channel])).sum();
                ((sum + count as u64 / 2) / count as u64) as u8
            }),
        }));
    }
    cells
}

fn whole(weights: &[f32]) -> Vec<i16> {
    let mut parts: Vec<i16> = weights.iter().map(|weight| (weight * ONE).round() as i16).collect();
    let rest = ONE as i16 - parts.iter().sum::<i16>();
    if let Some(largest) = parts.iter_mut().max() {
        *largest += rest;
    }
    parts
}

fn add_rows(sums: &mut [i16], upper: &[u8], lower: &[u8], [first, second]: [i16; 2]) {
    let part = |byte: u8, weight: i16| ((i32::from(i16::from(byte) << 7) * i32::from(weight)) >> 16) as i16;
    for (sum, (&byte, &next)) in zip(sums, zip(upper, lower)) {
        *sum = sum.wrapping_add(part(byte, first)).wrapping_add(part(next, second));
    }
}

struct Shrinking<'a> {
    pixels: &'a [Pixel],
    width: usize,
    across: Taps,
    down: Taps,
}

impl Shrinking<'_> {
    fn draw(&self, top: usize, out: &mut [Pixel]) {
        let mut sums = vec![0_i16; self.width * 4];
        let mut line = vec![[0_f32; 4]; self.width];
        for (index, out) in out.chunks_exact_mut(self.across.first.len()).enumerate() {
            let (first, weights) = self.down.at(top + index);
            let rows = &self.pixels[first * self.width..][..weights.len() * self.width];
            let weights = whole(weights);
            sums.fill(weights.iter().filter(|&&weight| weight != 0).count() as i16 / 2);
            for (rows, weights) in zip(rows.chunks(self.width * 2), weights.chunks(2)) {
                let (upper, lower) = rows.split_at(self.width);
                match (lower, weights) {
                    (lower, &[first, second]) => add_rows(&mut sums, upper.as_flattened(), lower.as_flattened(), [first, second]),
                    (_, weights) => add_rows(&mut sums, upper.as_flattened(), upper.as_flattened(), [weights[0], 0]),
                }
            }
            for (value, &sum) in zip(line.as_flattened_mut(), &sums) {
                *value = f32::from(sum) / LEVELS;
            }
            for (index, out) in out.iter_mut().enumerate() {
                let (first, weights) = self.across.at(index);
                let mut sum = [0_f32; 4];
                for (pixel, weight) in zip(&line[first..], weights) {
                    for channel in 0..4 {
                        sum[channel] += pixel[channel] * weight;
                    }
                }
                let alpha = sum[3].clamp(0., 255.);
                *out = sum.map(|value| (value.clamp(0., alpha) + 0.5) as u8);
            }
        }
    }
}

pub(super) fn shrink(
    pixels: &[Pixel],
    (width, height): (usize, usize),
    (columns, rows): (usize, usize),
    out: &mut [Pixel],
) {
    let parts = (width / columns, height / rows);
    if (width, height) == (columns * parts.0, rows * parts.1) {
        out.copy_from_slice(&averaged(pixels, width, parts));
        return;
    }
    let steps = ((parts.0 / 2).max(1), (parts.1 / 2).max(1));
    let coarse = if steps == (1, 1) { Vec::new() } else { averaged(pixels, width, steps) };
    let pixels = if steps == (1, 1) { pixels } else { &coarse };
    let cells = (width.div_ceil(steps.0), height.div_ceil(steps.1));
    let across = Taps::new(cells.0, width as f64 / steps.0 as f64, columns);
    let down = Taps::new(cells.1, height as f64 / steps.1 as f64, rows);
    let shrinking = Shrinking { pixels, width: cells.0, across, down };
    let threads = if pixels.len() < PIXELS_FOR_THREADS {
        1
    } else {
        thread::available_parallelism().map_or(1, usize::from).min(MAX_THREADS)
    };
    let band = rows.div_ceil(threads);
    let bands = Mutex::new(out.chunks_mut(band * columns).enumerate());
    let work = || loop {
        let next = bands.lock().ok().and_then(|mut bands| bands.next());
        let Some((index, out)) = next else { break };
        shrinking.draw(index * band, out);
    };
    thread::scope(|scope| {
        for _ in 1..threads {
            if thread::Builder::new().spawn_scoped(scope, work).is_err() {
                break;
            }
        }
        work();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shrunk(pixels: &[Pixel], from: (usize, usize), to: (usize, usize)) -> Vec<Pixel> {
        let mut out = vec![[7; 4]; to.0 * to.1];
        shrink(pixels, from, to, &mut out);
        out
    }

    fn exact(pixels: &[Pixel], (width, height): (usize, usize), (columns, rows): (usize, usize)) -> Vec<[f64; 4]> {
        let weights = |index: usize, count: usize, length: usize| -> Vec<f64> {
            let scale = length as f64 / count as f64;
            let center = (index as f64 + 0.5) * scale - 0.5;
            let parts: Vec<f64> = (0..length).map(|cell| lanczos((cell as f64 - center) / scale)).collect();
            let sum: f64 = parts.iter().sum();
            parts.iter().map(|part| part / sum).collect()
        };
        (0..rows * columns)
            .map(|at| {
                let (across, down) = (weights(at % columns, columns, width), weights(at / columns, rows, height));
                let sum: [f64; 4] = from_fn(|channel| {
                    zip(pixels.chunks_exact(width), &down)
                        .map(|(row, down)| down * zip(row, &across).map(|(pixel, across)| f64::from(pixel[channel]) * across).sum::<f64>())
                        .sum()
                });
                let alpha = sum[3].clamp(0., 255.);
                sum.map(|value| value.clamp(0., alpha))
            })
            .collect()
    }

    fn noise(count: usize) -> Vec<Pixel> {
        let mut seed = 7_u32;
        let mut next = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as u8
        };
        (0..count)
            .map(|_| {
                let alpha = if next() < 128 { 255 } else { next() };
                let mut color = || next().min(alpha);
                [color(), color(), color(), alpha]
            })
            .collect()
    }

    #[test]
    fn every_pixel_is_the_windowed_sinc_of_its_place() {
        for (from, to) in [((100, 60), (31, 19)), ((9, 7), (4, 3)), ((30, 20), (20, 13)), ((40, 31), (11, 30)), ((5, 40), (5, 11)), ((3, 4), (2, 3)), ((12, 1), (5, 1))] {
            let pixels = noise(from.0 * from.1);
            for (at, (ours, right)) in zip(shrunk(&pixels, from, to), exact(&pixels, from, to)).enumerate() {
                for (ours, right) in zip(ours, right) {
                    assert!((f64::from(ours) - right).abs() < 0.95, "{from:?} {to:?} {at}: {ours} {right}");
                }
            }
        }
    }

    #[test]
    fn whole_parts_are_averaged_without_their_neighbors() {
        let corners = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [0, 0, 0, 0]];
        for part in [1, 2, 3, 7] {
            let side = part * 2;
            let pixels: Vec<Pixel> = (0..side * side)
                .map(|at| corners[at / side / part * 2 + at % side / part])
                .collect();
            assert_eq!(shrunk(&pixels, (side, side), (2, 2)), corners, "{part}");
        }
        assert_eq!(shrunk(&[[0, 1, 2, 255], [1, 1, 5, 255], [0, 1, 2, 255], [1, 1, 4, 254]], (2, 2), (1, 1)), [[1, 1, 3, 255]]);
    }

    #[test]
    fn one_color_stays_the_same_at_every_size() {
        for color in [[255; 4], [0; 4], [90, 12, 200, 200], [1; 4]] {
            for (from, to) in [((97, 61), (50, 33)), ((640, 500), (3, 2)), ((1000, 7), (1, 1)), ((3, 1000), (1, 128)), ((900, 700), (281, 219)), ((8, 8), (7, 8)), ((1300, 1300), (2, 2))] {
                let pixels = vec![color; from.0 * from.1];
                assert!(shrunk(&pixels, from, to).iter().all(|&pixel| pixel == color), "{color:?} {from:?} {to:?}");
            }
        }
    }

    #[test]
    fn stripes_keep_one_brightness_when_the_size_is_no_whole_part() {
        let stripes: Vec<Pixel> = (0..300 * 8).map(|at| if at % 2 == 0 { [255; 4] } else { [0, 0, 0, 255] }).collect();
        let row = shrunk(&stripes, (300, 8), (110, 5));
        let middle = row[10..90].iter().map(|pixel| pixel[0]);
        assert!(middle.clone().max().unwrap() - middle.min().unwrap() < 4);
    }

    #[test]
    fn a_large_picture_keeps_its_place_in_both_directions() {
        let (width, height) = (1003, 701);
        let ramp: Vec<Pixel> = (0..width * height)
            .map(|at| [(at % width * 255 / (width - 1)) as u8, (at / width * 255 / (height - 1)) as u8, 0, 255])
            .collect();
        for (columns, rows) in [(50, 35), (413, 289), (1002, 700)] {
            for (at, pixel) in shrunk(&ramp, (width, height), (columns, rows)).iter().enumerate() {
                let place = |index: usize, count: usize| (index as f64 + 0.5) / count as f64 * 255.;
                let right = [place(at % columns, columns), place(at / columns, rows)];
                for (ours, right) in zip(pixel, right) {
                    assert!((f64::from(*ours) - right).abs() < 3., "{columns} {rows} {at}: {ours} {right}");
                }
            }
        }
    }

    #[test]
    fn the_last_pixels_of_every_side_count() {
        let edge = |at: usize, side: usize| if at >= side - 3 { [255; 4] } else { [0, 0, 0, 255] };
        let row: Vec<Pixel> = (0..19).map(|at| edge(at, 19)).collect();
        for (from, to) in [((19, 1), (2, 1)), ((1, 19), (1, 2))] {
            let out = shrunk(&row, from, to);
            assert!(out[0][0] < 8 && out[1][0] > 60, "{out:?}");
        }
    }

    #[test]
    fn averages_are_exact_where_the_rounding_turns() {
        for (width, height) in [(2, 1), (3, 1), (2, 2), (5, 1), (3, 2), (7, 7), (128, 64), (91, 90), (128, 65)] {
            let count = width * height;
            for level in (0..255).step_by(if count < 64 { 1 } else { 23 }) {
                for rest in [0, 1, (count - 1) / 2, count / 2, count / 2 + 1, count - 1] {
                    let picture: Vec<Pixel> = (0..count).map(|at| [level + u8::from(at < rest), 0, 0, 255]).collect();
                    let right = level + u8::from(2 * rest >= count);
                    assert_eq!(shrunk(&picture, (width, height), (1, 1)), [[right, 0, 0, 255]], "{count} {level} {rest}");
                }
            }
        }
    }

    #[test]
    fn averages_are_rounded_once() {
        let mut few = vec![[0, 0, 0, 255]; 8192];
        few[..2048].fill([1, 0, 0, 255]);
        assert_eq!(shrunk(&few, (8192, 1), (1, 1)), [[0, 0, 0, 255]]);
        let mut half = vec![[129, 129, 129, 255]; 512 * 512];
        half[..131_073].fill([128, 128, 128, 255]);
        assert_eq!(shrunk(&half, (512, 512), (1, 1)), [[128, 128, 128, 255]]);
        let rows = [[1, 1, 1, 255], [0, 0, 0, 255], [1, 1, 1, 255], [1, 1, 1, 255]].repeat(7);
        let one = shrunk(&rows[..4], (4, 1), (3, 1));
        assert_eq!(shrunk(&rows, (4, 7), (3, 7)), one.repeat(7));
    }
}
