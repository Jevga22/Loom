use crate::sound_builder::Bits;
use crate::support::number;

#[derive(Clone, Debug)]
pub enum Kind {
    Constant,
    Verbatim,
    Fixed(usize),
    Linear(Vec<i64>, usize, i64),
}

#[derive(Clone)]
pub struct Channel {
    pub kind: Kind,
    pub wasted: usize,
    pub method: usize,
    pub parts: usize,
    pub raw: Vec<usize>,
    pub parameter: Option<i64>,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            kind: Kind::Fixed(2),
            wasted: 0,
            method: 0,
            parts: 0,
            raw: Vec::new(),
            parameter: None,
        }
    }
}

pub fn of(kind: Kind) -> Channel {
    Channel {
        kind,
        ..Channel::default()
    }
}

#[derive(Clone)]
pub struct Flac {
    pub rate: i64,
    pub channels: usize,
    pub depth: usize,
    pub block: i64,
    pub total: Option<i64>,
    pub extra: Vec<(u8, Vec<u8>)>,
    pub frames: Vec<Vec<u8>>,
}

impl Default for Flac {
    fn default() -> Self {
        Self {
            rate: 44100,
            channels: 1,
            depth: 16,
            block: 4096,
            total: None,
            extra: Vec::new(),
            frames: Vec::new(),
        }
    }
}

impl Flac {
    pub fn file(&self) -> Vec<u8> {
        let mut bits = Bits::default();
        for (value, width) in [
            (16, 16),
            (self.block, 16),
            (0, 48),
            (self.rate, 20),
            (self.channels as i64 - 1, 3),
            (self.depth as i64 - 1, 5),
            (self.total.unwrap_or(0), 36),
        ] {
            bits.write(value, width);
        }
        let mut blocks = vec![(0, [bits.bytes, vec![0; 16]].concat())];
        blocks.extend(self.extra.clone());
        let mut file = b"fLaC".to_vec();
        for (index, (kind, body)) in blocks.iter().enumerate() {
            file.push(kind | if index == blocks.len() - 1 { 128 } else { 0 });
            file.extend(number(body.len() as i64, 3));
            file.extend(body);
        }
        file.extend(self.frames.concat());
        file
    }

    pub fn add(&mut self, samples: &[Vec<i64>], layouts: &[Channel]) {
        self.add_stereo(samples, layouts, None);
    }

    pub fn add_stereo(&mut self, samples: &[Vec<i64>], layouts: &[Channel], stereo: Option<i64>) {
        let mut bits = Bits::default();
        let layout = stereo.unwrap_or(self.channels as i64 - 1);
        header(
            &mut bits,
            samples[0].len(),
            layout,
            self.frames.len() as i64,
            false,
        );
        self.finish(bits, samples, layouts, stereo);
    }

    pub fn add_with(
        &mut self,
        samples: &[Vec<i64>],
        layouts: &[Channel],
        stereo: Option<i64>,
        head: impl FnOnce(&mut Bits),
    ) {
        let mut bits = Bits::default();
        head(&mut bits);
        self.finish(bits, samples, layouts, stereo);
    }

    fn finish(
        &mut self,
        mut bits: Bits,
        samples: &[Vec<i64>],
        layouts: &[Channel],
        stereo: Option<i64>,
    ) {
        bits.write(checksum(&bits.bytes, 0x107, 8), 8);
        for (index, (values, channel)) in samples.iter().zip(layouts).enumerate() {
            let is_side = match stereo {
                Some(9) => index == 0,
                Some(_) => index == 1,
                None => false,
            };
            write(
                values,
                channel,
                self.depth + usize::from(is_side),
                &mut bits,
            );
        }
        self.frames.push(seal(bits));
    }
}

pub fn seal(mut bits: Bits) -> Vec<u8> {
    while bits.count % 8 != 0 {
        bits.write(0, 1);
    }
    bits.write(checksum(&bits.bytes, 0x18005, 16), 16);
    bits.bytes
}

pub fn header(bits: &mut Bits, count: usize, layout: i64, frame: i64, is_by_sample: bool) {
    for (value, width) in [
        (0x7ffc, 15),
        (i64::from(is_by_sample), 1),
        (7, 4),
        (0, 4),
        (layout, 4),
        (0, 3),
        (0, 1),
    ] {
        bits.write(value, width);
    }
    coded(frame, bits);
    bits.write(count as i64 - 1, 16);
}

fn coded(value: i64, bits: &mut Bits) {
    if value <= 127 {
        return bits.write(value, 8);
    }
    let more = (64 - value.leading_zeros() as i64 - 2) / 5;
    bits.write((0xff00 >> (more + 1)) & 0xff | value >> (more * 6), 8);
    for step in (0..more).rev() {
        bits.write(128 | value >> (step * 6) & 63, 8);
    }
}

pub fn split(left: &[i64], right: &[i64], stereo: i64) -> Vec<Vec<i64>> {
    let side: Vec<i64> = left.iter().zip(right).map(|(l, r)| l - r).collect();
    match stereo {
        8 => vec![left.to_vec(), side],
        9 => vec![side, right.to_vec()],
        _ => vec![
            left.iter().zip(right).map(|(l, r)| (l + r) >> 1).collect(),
            side,
        ],
    }
}

pub fn checksum(bytes: &[u8], polynomial: i64, width: usize) -> i64 {
    let mut value = 0i64;
    for byte in bytes.iter().copied().chain(vec![0; width / 8]) {
        for shift in (0..8).rev() {
            value = value << 1 | i64::from(byte >> shift & 1);
            if value >> width != 0 {
                value ^= polynomial;
            }
        }
    }
    value
}

fn write(samples: &[i64], channel: &Channel, full_depth: usize, bits: &mut Bits) {
    let values: Vec<i64> = samples.iter().map(|v| v >> channel.wasted).collect();
    let depth = full_depth - channel.wasted;
    let begin = |bits: &mut Bits, kind: usize| {
        bits.write(kind as i64, 7);
        bits.write(i64::from(channel.wasted > 0), 1);
        if channel.wasted > 0 {
            bits.write(1, channel.wasted);
        }
    };
    let (weights, shift): (Vec<i64>, i64) = match &channel.kind {
        Kind::Constant => {
            begin(bits, 0);
            return bits.write(values[0], depth);
        }
        Kind::Verbatim => {
            begin(bits, 1);
            return values.iter().for_each(|v| bits.write(*v, depth));
        }
        Kind::Fixed(order) => {
            begin(bits, 8 + order);
            values[..*order].iter().for_each(|v| bits.write(*v, depth));
            let taps: [&[i64]; 5] = [&[], &[1], &[2, -1], &[3, -3, 1], &[4, -6, 4, -1]];
            (taps[*order].to_vec(), 0)
        }
        Kind::Linear(taps, precision, down) => {
            begin(bits, 31 + taps.len());
            values[..taps.len()]
                .iter()
                .for_each(|v| bits.write(*v, depth));
            bits.write(*precision as i64 - 1, 4);
            bits.write(*down, 5);
            taps.iter().for_each(|t| bits.write(*t, *precision));
            (taps.clone(), *down)
        }
    };
    bits.write(channel.method as i64, 2);
    bits.write(channel.parts as i64, 4);
    let length = values.len() >> channel.parts;
    let width = 4 + channel.method;
    for part in 0..(1 << channel.parts) {
        let end = (part + 1) * length;
        let first = end.min((part * length).max(weights.len()));
        let residuals: Vec<i64> = (first..end)
            .map(|index| {
                let mut sum = 0;
                for (tap, weight) in weights.iter().enumerate() {
                    sum += weight * values[index - 1 - tap];
                }
                values[index] - (sum >> shift)
            })
            .collect();
        let largest = residuals
            .iter()
            .map(|r| if *r < 0 { !*r } else { *r })
            .max()
            .unwrap_or(0);
        let size = 64 - largest.leading_zeros() as usize;
        if channel.raw.contains(&part) {
            bits.write((1 << width) - 1, width);
            let is_silent = residuals.iter().all(|r| *r == 0);
            bits.write(if is_silent { 0 } else { size as i64 + 1 }, 5);
            if !is_silent {
                residuals.iter().for_each(|r| bits.write(*r, size + 1));
            }
        } else {
            let parameter = channel
                .parameter
                .unwrap_or(((1 << width) - 2).min((size as i64 - 2).max(0)));
            bits.write(parameter, width);
            for value in residuals {
                let folded = if value < 0 { -2 * value - 1 } else { 2 * value };
                for _ in 0..(folded >> parameter) {
                    bits.write(0, 1);
                }
                bits.write(1, 1);
                bits.write(folded & ((1 << parameter) - 1), parameter as usize);
            }
        }
    }
}
