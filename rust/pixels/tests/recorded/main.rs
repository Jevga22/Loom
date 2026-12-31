#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use loom_pixels::{Blur, Canvas, Clip, Image, Page, blur, box_blur, bytes, coverage, draw, floats};

mod dice;
mod replay;

use dice::Source;
use replay::Log;

const SWIFT: &[u8] = b"f908a8a1446dac951a1171b7e17982b76b4c2f50 35f92ad2140de9ab0581ab114be37ba9f1a8bdbd 36662d7480814d876247b3e0d0737ffe43b87ae7\n";
const KINDS: [&str; 6] = ["box blur", "blur", "shapes", "picture", "layers", "ink"];
const ROUND_JOINS_AT_FLAT_ENDS: [(&str, usize, u64); 2] = [("layers", 538, 0x8f61_2d90), ("ink", 119, 0xd9ca_bf0f)];

struct Words<'a>(&'a [u64]);

impl<'a> Words<'a> {
    fn take(&mut self, count: usize) -> &'a [u64] {
        let (taken, rest) = self.0.split_at(count);
        self.0 = rest;
        taken
    }

    fn array<const COUNT: usize>(&mut self) -> [u64; COUNT] {
        self.take(COUNT).try_into().unwrap()
    }

    fn sizes<const COUNT: usize>(&mut self) -> [usize; COUNT] {
        self.array().map(|word| word as usize)
    }

    fn size(&mut self) -> usize {
        self.sizes::<1>()[0]
    }

    fn numbers(&mut self) -> Vec<f64> {
        let count = self.size();
        self.take(count).iter().copied().map(f64::from_bits).collect()
    }

    fn sources(&mut self) -> Vec<Source> {
        (0..self.size()).map(|_| Source::new(self.array())).collect()
    }
}

fn recording(bytes: &[u8]) -> Vec<u64> {
    let (size, compressed) = bytes.strip_prefix(SWIFT).expect("Swift commits").split_at(4);
    let size = u32::from_le_bytes(size.try_into().unwrap()) as usize;
    assert!(size <= 1 << 22);
    let data = loom_wire_bytes::inflate_zlib(compressed, size).expect("recording");
    let (words, rest) = data.as_chunks::<8>();
    assert!(data.len() == size && rest.is_empty());
    words.iter().copied().map(u64::from_le_bytes).collect()
}

fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))
        >> 32
}

fn little_endian(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn box_blurred(words: &mut Words) -> Vec<u8> {
    let [width, height, row, kernel, passes] = words.sizes();
    let mut pixels = dice::bytes(words.array());
    box_blur(&mut pixels, width, height, row, kernel, passes);
    pixels
}

fn blurred(words: &mut Words) -> Vec<u8> {
    let [width, height, extends, light, has_within] = words.sizes();
    let numbers = words.numbers();
    let [radius, radius_y, left, top, right, bottom] = std::array::from_fn(|index| numbers[index] as f32);
    let look = Blur {
        radius,
        radius_y,
        within: (has_within == 1).then_some([left, top, right, bottom]),
        extends_edges: extends == 1,
        linear_light: light == 1,
        size: [numbers[6], numbers[7]],
        scale: numbers[8],
    };
    let mut pixels = if words.size() == 1 {
        let source = Source::new(words.array());
        floats(&source.pixels, width, height, source.row).unwrap()
    } else {
        dice::floats(words.array())
    };
    blur(&mut pixels, width, height, &look);
    bytes(&pixels)
}

fn joined(words: &mut Words) -> Vec<u8> {
    let [width, height, even_odd] = words.sizes();
    let mut values = vec![0.0; width * height];
    coverage(&Log(&words.numbers()).shapes(), width, height, even_odd == 1, &mut values).unwrap();
    little_endian(&values)
}

fn pictured(words: &mut Words) -> Vec<u8> {
    let [is_opaque, length, calls] = words.sizes();
    let mut pixels = vec![0; length];
    if is_opaque == 1 {
        pixels.iter_mut().skip(3).step_by(4).for_each(|alpha| *alpha = 255);
    }
    for _ in 0..calls {
        let [width, height, bytes_per_row, is_opaque, left, right, top, bottom, is_crisp] = words.sizes();
        let mask = dice::mask(words.array());
        let sources = words.sources();
        let images: Vec<Image> = sources.iter().map(Source::image).collect();
        let page = Page { width, height, bytes_per_row, is_opaque: is_opaque == 1 };
        let clip = Clip {
            columns: left..right,
            rows: top..bottom,
            mask: (!mask.is_empty()).then_some(&mask),
            is_crisp: is_crisp == 1,
        };
        draw(&mut pixels, &page, &Log(&words.numbers()).picture(), &images, Some(&clip)).unwrap();
    }
    pixels
}

fn layered(kind: usize, words: &mut Words) -> Vec<u8> {
    let [left, top, width, height] = words.array().map(|word| word as i64);
    let (log, sources) = (words.numbers(), words.sources());
    let images: Vec<Image> = sources.iter().map(Source::image).collect();
    let canvas = Canvas::new(left, top, width as usize, height as usize).unwrap();
    if kind == 5 {
        let stack = replay::layers(&mut Log(&log), &images, canvas);
        stack.iter().flat_map(Canvas::bytes).copied().collect()
    } else {
        replay::ink(&mut Log(&log), &images, canvas).canvas().bytes().to_vec()
    }
}

#[test]
fn pictures_repeat_the_recorded_swift_answers() {
    let words = recording(include_bytes!("pictures.zlib"));
    let mut words = Words(&words);
    let mut counts = [0; KINDS.len()];
    while !words.0.is_empty() {
        let [kind, index, expected, size] = words.sizes();
        let mut case = Words(words.take(size));
        let pixels = match kind {
            1 => box_blurred(&mut case),
            2 => blurred(&mut case),
            3 => joined(&mut case),
            4 => pictured(&mut case),
            _ => layered(kind, &mut case),
        };
        let name = KINDS[kind - 1];
        assert!(case.0.is_empty(), "{name} {index}");
        let repaired = ROUND_JOINS_AT_FLAT_ENDS.iter().find(|case| (case.0, case.1) == (name, index));
        assert_eq!(hash(&pixels), repaired.map_or(expected as u64, |case| case.2), "{name} {index}");
        counts[kind - 1] += 1;
    }
    assert_eq!(counts, [100, 100, 400, 1073, 293, 100]);
}
