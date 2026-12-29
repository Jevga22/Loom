use loom_ascii_3d::{Analyzer, Cell, Composer, Config, Error, Frame, Glyphs, Image, Masks, byte, display_byte};
use std::collections::BTreeSet;
use std::f32::consts::{FRAC_PI_4, PI};

const LETTERS: &str = " .:-=+*#%@|/-\\ .-~=≈ .,;!|·+* .,";

struct Random(u64);

impl Random {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % count as u64) as usize
    }

    fn unit(&mut self) -> f32 {
        self.below(4096) as f32 / 4095.
    }

    fn byte(&mut self) -> u8 {
        self.below(256) as u8
    }

    fn color(&mut self) -> [u8; 3] {
        std::array::from_fn(|_| byte(self.unit()))
    }

    fn cells(&mut self, count: usize, letters: usize, modes: &[u8]) -> Vec<Cell> {
        (0..count)
            .map(|_| Cell {
                ink: self.color(),
                paper: self.color(),
                glyph: self.below(letters) as u8,
                mode: if modes.is_empty() { 0 } else { modes[self.below(modes.len())] },
            })
            .collect()
    }
}

struct Noise {
    size: [usize; 2],
    grid: [usize; 2],
    pixels: Vec<u8>,
    depth: Vec<f32>,
    info: Vec<[u8; 4]>,
}

impl Noise {
    fn new(random: &mut Random, grid: [usize; 2], size: [usize; 2]) -> Self {
        let mut noise = Self { size, grid, pixels: Vec::new(), depth: Vec::new(), info: Vec::new() };
        let smooth = random.below(3) == 0;
        for y in 0..size[1] {
            for x in 0..size[0] {
                let block = (x / 5 + y / 3) % 3;
                if random.below(4) == 0 {
                    noise.depth.push(random.unit());
                    noise.info.push([random.byte(), random.below(8) as u8, random.below(3) as u8, random.byte()]);
                    noise.pixels.extend([random.byte(), random.byte(), random.byte(), 255]);
                } else {
                    noise.depth.push(if smooth { 0.5 + x as f32 * 0.001 } else { [0.2, 0.6, 1.][block] });
                    noise.info.push([random.byte(), block as u8, random.below(3) as u8, block as u8 * 90]);
                    noise.pixels.extend([block as u8 * 100, 80, block as u8 * 60, 255]);
                }
            }
        }
        noise
    }

    fn frame(&self) -> Frame<'_> {
        Frame {
            width: self.size[0],
            height: self.size[1],
            cols: self.grid[0],
            rows: self.grid[1],
            pixels: &self.pixels,
            info: &self.info,
            depth: &self.depth,
            sets: &[[1., 0., 0., 1.], [0.7, 0.4, 1., 1.], [1.6, 0., 0., 1.]],
            tints: &[[0.; 4], [0.6, 0.1, -0.1, 0.7], [0.; 4]],
            ..Frame::default()
        }
    }
}

fn edges(frame: &Frame<'_>) -> Vec<u8> {
    let (width, height) = (frame.width as isize, frame.height as isize);
    let at = |x: isize, y: isize| (y.clamp(0, height - 1) * width + x.clamp(0, width - 1)) as usize;
    let luma = |x, y| {
        let [r, g, b] = std::array::from_fn(|k| f32::from(frame.pixels[at(x, y) * 4 + k]) / 255.);
        r * 0.2126 + g * 0.7152 + b * 0.0722
    };
    let narrow = |x, y| (luma(x - 1, y) + 2. * luma(x, y) + luma(x + 1, y)) / 4.;
    let wide =
        |x, y| (luma(x - 2, y) + 4. * luma(x - 1, y) + 6. * luma(x, y) + 4. * luma(x + 1, y) + luma(x + 2, y)) / 16.;
    let detail = |i: usize| {
        let (x, y) = (i as isize % width, i as isize / width);
        let fine = (narrow(x, y - 1) + 2. * narrow(x, y) + narrow(x, y + 1)) / 4.;
        let side = wide(x, y - 2) + 4. * wide(x, y - 1) + 4. * wide(x, y + 1) + wide(x, y + 2);
        if fine - (side + 6. * wide(x, y)) / 16. > 0.004 { 1. } else { 0. }
    };
    let direction = |x: f32, y: f32| {
        let angle = y.atan2(x);
        ((if angle < 0. { angle + PI } else { angle }) / FRAC_PI_4 + 0.5) as u8 & 3
    };
    let edge = |i: usize| {
        let signs = |x: isize, y: isize| {
            let p = at(i as isize % width + x, i as isize / width + y);
            [frame.depth[p], f32::from(frame.info[p][3]) / 255., detail(p)]
        };
        let [a, b, c, d] = [signs(-1, -1), signs(0, -1), signs(1, -1), signs(-1, 0)];
        let [e, f, g, h] = [signs(1, 0), signs(-1, 1), signs(0, 1), signs(1, 1)];
        let x: [f32; 3] = std::array::from_fn(|k| c[k] + 2. * e[k] + h[k] - (a[k] + 2. * d[k] + f[k]));
        let y: [f32; 3] = std::array::from_fn(|k| f[k] + 2. * g[k] + h[k] - (a[k] + 2. * b[k] + c[k]));
        let strength: [f32; 3] = std::array::from_fn(|k| x[k] * x[k] + y[k] * y[k]);
        let center = frame.depth[i];
        let bend = (4. * center - b[0] - g[0] - d[0] - e[0]).abs();
        let near = (1. - center.max(b[0]).max(g[0]).max(d[0]).max(e[0])).max(1e-6);
        if bend > 0.6 * near && strength[0] > 0. {
            5 + direction(x[0], y[0])
        } else if strength[1] > 0.55 * 0.55 && center < 1. {
            1 + direction(x[1], y[1])
        } else if ![1, 2].contains(&frame.info[i][1]) && strength[2] > 2.25 {
            1 + direction(x[2], y[2])
        } else {
            0
        }
    };
    (0..frame.width * frame.height).map(edge).collect()
}

fn mix(a: [f32; 3], b: [f32; 3], share: f32) -> [f32; 3] {
    std::array::from_fn(|k| a[k] * (1. - share) + b[k] * share)
}

fn coverage(masks: Masks<'_>, glyph: u8, x: usize, y: usize) -> f32 {
    let i = (glyph as usize * masks.slot[1] + y) * masks.slot[0] + x;
    masks.alpha.get(i).map_or(0., |&alpha| f32::from(alpha) / 255.)
}

fn picture(image: &Image<'_>, width: usize, height: usize) -> Vec<u8> {
    let frame = image.frame;
    let ([cw, ch], level, config) = (frame.cell, frame.fine_level, &frame.config);
    let unit = |color: [u8; 3]| color.map(|v| f32::from(v) / 255.);
    let quantize = |color: [f32; 3]| {
        let steps = f32::from(config.levels) - 1.;
        if config.levels < 2 { color } else { color.map(|v| (v * steps).round() / steps) }
    };
    let pixel = |x: usize, y: usize| {
        let (col, row) = (x / cw, y / ch);
        let index = row * frame.cols + col;
        let cell = image.coarse[index];
        let (u, v) = (x as f32 + 0.5, y as f32 + 0.5);
        let mut color = if cell.mode == 2 {
            let (u, v) = (u / (frame.cols * cw) as f32, v / (frame.rows * ch) as f32);
            let left = ((u * frame.width as f32) as usize).min(frame.width - 1);
            let top = ((v * frame.height as f32) as usize).min(frame.height - 1);
            let exposure = frame.sets[frame.info[top * frame.width + left][2] as usize][0];
            frame.sample_rgb(u, v).expect("a pixel of the scene").map(|value| value * exposure)
        } else if let (1, Some(fine)) = (cell.mode, image.fine) {
            let (w, h) = ((cw / level).max(1), (ch / level).max(1));
            let sx = (x / w).min((col + 1) * level - 1);
            let sy = (y / h).min((row + 1) * level - 1);
            let start = image.coarse[..index].iter().filter(|c| c.mode == 1).count() * level * level;
            let part = image.detail[start + (sy - row * level) * level + sx - col * level];
            let alpha = coverage(fine, part.glyph, (x - sx * w).min(w - 1), (y - sy * h).min(h - 1));
            mix(quantize(unit(part.paper)), quantize(unit(part.ink)), alpha)
        } else {
            let (px, py) = ((u / cw as f32 - 0.5).max(0.), (v / ch as f32 - 0.5).max(0.));
            let (left, top) = (px as usize, py as usize);
            let paper = |x: usize, y: usize| {
                unit(image.coarse[y.min(frame.rows - 1) * frame.cols + x.min(frame.cols - 1)].paper)
            };
            let upper = mix(paper(left, top), paper(left + 1, top), px - left as f32);
            let lower = mix(paper(left, top + 1), paper(left + 1, top + 1), px - left as f32);
            let base = if config.crisp { unit(cell.paper) } else { mix(upper, lower, py - top as f32) };
            let alpha = coverage(image.atlas, cell.glyph, x - col * cw, y - row * ch);
            mix(quantize(base), quantize(unit(cell.ink)), alpha)
        };
        if config.vignette > 0. {
            let middle = |cell: usize, size: usize| (cell * size) as f32 + size as f32 * 0.5;
            let [x, y] = if config.crisp { [middle(col, cw), middle(row, ch)] } else { [u, v] };
            let (x, y) = (x / width as f32 * 2. - 1., y / height as f32 * 2. - 1.);
            color = color.map(|value| value * (1. - config.vignette * 0.225 * (x * x + y * y)));
        }
        let [r, g, b] = color.map(|value| if value > 0. { (value.min(1.) * 255.).round_ties_even() as u8 } else { 0 });
        [r, g, b, 255]
    };
    (0..width * height).flat_map(|i| pixel(i % width, i / width)).collect()
}

fn composed(image: &Image<'_>, width: usize, height: usize) -> Vec<u8> {
    let mut pixels = vec![0; width * height * 4];
    Composer::default().compose(image, width, height, &mut pixels).expect("a picture");
    pixels
}

fn atlas(slot: [usize; 2], alpha: impl Fn(usize, usize) -> u8) -> Vec<u8> {
    LETTERS
        .chars()
        .flat_map(|letter| (0..slot[0] * slot[1]).map(move |i| (i, letter as usize)))
        .map(|(i, code)| alpha(i, code))
        .collect()
}

#[test]
fn a_display_byte_is_the_rounded_power_of_its_value() {
    let reference = |value: f32| byte(if value > 0. { value.powf(1. / 2.2) } else { 0. });
    let limits =
        [-1., -f32::EPSILON, -0., 0., f32::from_bits(1), f32::EPSILON, 1. - f32::EPSILON, 1., 1.5, f32::INFINITY];
    for value in limits {
        assert_eq!(display_byte(value), reference(value), "{value:e}");
    }
    for t in (0..=10000).map(|i| i as f32 / 10000.) {
        for value in [t, t * t * t] {
            assert_eq!(display_byte(value), reference(value), "{value:e}");
        }
    }
}

#[test]
fn edges_follow_their_formula_for_every_width() {
    let mut random = Random(1);
    let mut found = BTreeSet::new();
    for width in 1..=21 {
        for height in [1, 2, 3, 4, 7, 12] {
            let noise = Noise::new(&mut random, [1, 1], [width, height]);
            let (frame, mut cells) = (noise.frame(), [Cell::default()]);
            let mut analyzer = Analyzer::default();
            let table = analyzer.analyze(&frame, Glyphs::default(), None, &mut cells).expect("edges");
            assert_eq!(table.edges, edges(&frame), "{width} x {height}");
            found.extend(table.edges.iter().copied());
        }
    }
    assert!(found.into_iter().eq(0..=8));
}

#[test]
fn edges_follow_their_formula_when_an_analyzer_is_used_again() {
    let mut random = Random(7);
    let mut analyzer = Analyzer::default();
    assert_eq!(analyzer.bytes(), 0);
    for size in [[4, 1], [8, 2], [12, 4], [24, 10], [16, 7], [48, 12], [4, 5]] {
        let noise = Noise::new(&mut random, [1, 1], size);
        let (frame, mut cells) = (noise.frame(), [Cell::default()]);
        let table = analyzer.analyze(&frame, Glyphs::default(), None, &mut cells).expect("edges");
        assert_eq!(table.edges, edges(&frame), "{size:?}");
    }
    assert!(analyzer.bytes() > 0);
}

#[test]
fn the_picture_follows_its_formula_for_every_look() {
    let mut random = Random(2);
    let mut modes = BTreeSet::new();
    for look in 0..96 {
        let tiny = look >= 48;
        let cols = 1 + random.below(5);
        let rows = if tiny { 1 } else { 1 + random.below(4) };
        let cell = if tiny { [4 * (1 + random.below(4)), 16] } else { [4 + random.below(9), 6 + random.below(9)] };
        let noise = Noise::new(&mut random, [cols, rows], [cols * 6, rows * 8]);
        let level = 1 + look % 4;
        let config = Config {
            crisp: look % 2 == 0,
            levels: if look % 3 == 0 { 2 + random.below(6) as u8 } else { 0 },
            vignette: if look % 5 < 2 { random.unit() } else { 0. },
            ..Config::default()
        };
        let frame = Frame { cell, fine_level: level, config, ..noise.frame() };
        let ink = |i: usize, code: usize| [0, 255, (i * 31 + code * 7) as u8][(i + 1) % 3];
        let coarse = random.cells(cols * rows, 40, if level > 1 { &[0, 0, 1, 2] } else { &[0, 0, 2] });
        let small = [(cell[0] / level).max(2), (cell[1] / level).max(2)];
        let (large, fine) = (atlas(cell, ink), atlas(small, ink));
        let marked = coarse.iter().filter(|cell| cell.mode == 1).count();
        let detail = random.cells(marked * level * level, 40, &[0]);
        let image = Image {
            frame: &frame,
            atlas: Masks { slot: cell, alpha: &large },
            coarse: &coarse,
            fine: (level > 1).then_some(Masks { slot: small, alpha: &fine }),
            detail: &detail,
        };
        let width = (cols * cell[0] - random.below(cell[0])).max(1);
        let height = if tiny { 1 + random.below(5) } else { (rows * cell[1] - random.below(cell[1])).max(1) };
        assert_eq!(composed(&image, width, height), picture(&image, width, height), "look {look}");
        modes.extend(coarse.iter().map(|cell| cell.mode));
    }
    assert!(modes.into_iter().eq(0..=2));
}

#[test]
fn the_picture_follows_its_formula_for_aligned_cells_and_a_strong_vignette() {
    let mut random = Random(11);
    for (cw, cols) in [(4, 4), (8, 4), (12, 4), (4, 23), (8, 13), (6, 11)] {
        for crisp in [false, true] {
            for vignette in [0., 0.5, 2.5] {
                let (rows, cell) = (3, [cw, 8]);
                let noise = Noise::new(&mut random, [cols, rows], [cols * 6, rows * 8]);
                let config = Config { crisp, vignette, ..Config::default() };
                let frame = Frame { cell, config, ..noise.frame() };
                let alpha = atlas(cell, |i, code| match (i + code) % 7 {
                    0 => 0,
                    1 => 255,
                    k => k as u8 * 37,
                });
                let coarse = random.cells(cols * rows, LETTERS.chars().count(), &[]);
                let image = Image {
                    frame: &frame,
                    atlas: Masks { slot: cell, alpha: &alpha },
                    coarse: &coarse,
                    fine: None,
                    detail: &[],
                };
                let (width, height) = (cols * cw, rows * 8);
                let expected = picture(&image, width, height);
                assert_eq!(composed(&image, width, height), expected, "{cw} {crisp} {vignette}");
            }
        }
    }
}

#[test]
fn a_plain_node_table_gives_the_cells_of_the_general_path() {
    let mut random = Random(19);
    let mut noise = Noise::new(&mut random, [6, 4], [36, 32]);
    noise.info.iter_mut().for_each(|info| info[2] = 0);
    let config =
        Config { outline: 0.6, hue_shift: 0.35, fog: Some([4., 30.]), aerial: 0.4, stars: 0.3, ..Config::default() };
    let frame = Frame { sets: &[[1., 0., 0., 1.]], tints: &[[0.; 4]], time: 2.25, config, ..noise.frame() };
    let general = Frame { sets: &[[1., 0., 0., 1.], [0.99, 0., 0., 1.]], ..frame.clone() };
    let [fast, general] = [frame, general].map(|frame| {
        let mut cells = [Cell::default(); 24];
        Analyzer::default().analyze_cells(&frame, Glyphs::default(), &mut cells).expect("cells");
        cells
    });
    assert_eq!(fast, general);
}

#[test]
fn one_pass_draws_divided_and_ordinary_frames_with_two_fonts() {
    let mut noise = Noise::new(&mut Random(402), [3, 2], [18, 16]);
    noise.info.iter_mut().for_each(|info| info[1] = 7);
    let letters = Glyphs::default();
    let few = Glyphs { ramp: 2, water: 1, grass: 1, stars: 1 };
    let large = vec![180; 6 * 10 * LETTERS.chars().count()];
    let small: Vec<_> = (0..12 * 15).map(|i| if i / 15 == 1 { 255 } else { 0 }).collect();
    let mut analyzer = Analyzer::default();
    let mut composer = Composer::default();
    for level in [2, 1, 2] {
        let divided = level > 1;
        let fine_rects: &[_] = if divided { &[[0., 0., 2., 2.]] } else { &[] };
        let frame = Frame { fine_level: level, fine_rects, ..noise.frame() };
        let mut coarse = [Cell::default(); 6];
        Analyzer::default().analyze_cells(&frame, letters, &mut coarse).expect("cells");
        let mut other = Analyzer::default();
        let detail = other.refine(&frame, few, &coarse).expect("detail");
        assert_eq!(detail.len(), if divided { 16 } else { 0 });
        let image = Image {
            frame: &frame,
            atlas: Masks { slot: frame.cell, alpha: &large },
            coarse: &coarse,
            fine: divided.then_some(Masks { slot: [3, 5], alpha: &small }),
            detail,
        };
        let expected = picture(&image, 17, 19);
        let mut drawn = [Cell::default(); 6];
        let detail = analyzer.analyze_detail(&frame, letters, divided.then_some(few), &mut drawn).expect("one pass");
        let mut pixels = vec![0; 17 * 19 * 4];
        composer.compose(&Image { coarse: &drawn, detail, ..image }, 17, 19, &mut pixels).expect("a picture");
        assert_eq!(pixels, expected);
        let broken = Frame { info: &frame.info[1..], ..frame.clone() };
        let refused = analyzer.analyze_detail(&broken, letters, divided.then_some(few), &mut drawn);
        assert_eq!(refused.err(), Some(Error::Length));
    }
}
