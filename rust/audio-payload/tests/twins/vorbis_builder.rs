use crate::support::xorshift;

#[derive(Default)]
pub struct Bits {
    pub bytes: Vec<u8>,
    count: usize,
}

type Values<'a> = Option<(i64, &'a [i64], bool)>;

impl Bits {
    pub fn kind(kind: u8) -> Self {
        let mut bits = Self::default();
        for byte in [&[kind][..], b"vorbis"].concat() {
            bits.write(i64::from(byte), 8);
        }
        bits
    }

    pub fn write(&mut self, value: i64, width: usize) {
        for shift in 0..width {
            if self.count.is_multiple_of(8) {
                self.bytes.push(0);
            }
            self.bytes[self.count / 8] |= ((value >> shift.min(63)) as u8 & 1) << (self.count % 8);
            self.count += 1;
        }
    }

    pub fn put(&mut self, fields: &[(i64, usize)]) {
        for (value, width) in fields {
            self.write(*value, *width);
        }
    }

    fn book(&mut self, dimensions: i64, lengths: &[i64], values: Values) {
        let is_sparse = lengths.contains(&0);
        self.put(&[
            (0x564342, 24),
            (dimensions, 16),
            (lengths.len() as i64, 24),
            (0, 1),
            (i64::from(is_sparse), 1),
        ]);
        for length in lengths {
            if is_sparse {
                self.write(i64::from(*length > 0), 1);
            }
            if *length > 0 {
                self.write(length - 1, 5);
            }
        }
        self.values(values);
    }

    fn ordered(&mut self, dimensions: i64, first: i64, counts: &[i64], values: Values) {
        let mut left: i64 = counts.iter().sum();
        self.put(&[
            (0x564342, 24),
            (dimensions, 16),
            (left, 24),
            (1, 1),
            (first - 1, 5),
        ]);
        for count in counts {
            self.write(*count, width(left));
            left -= count;
        }
        self.values(values);
    }

    fn values(&mut self, values: Values) {
        self.write(values.map_or(0, |v| v.0), 4);
        let Some((_, steps, is_sequence)) = values else {
            return;
        };
        self.put(&[
            (float(-3, 4), 32),
            (float(1, 4), 32),
            (3, 4),
            (i64::from(is_sequence), 1),
        ]);
        for step in steps {
            self.write(*step, 4);
        }
    }
}

pub fn width(value: i64) -> usize {
    (64 - value.leading_zeros()) as usize
}

fn float(size: i64, shift: i64) -> i64 {
    size.abs() | (788 - shift) << 21 | if size < 0 { 1 << 31 } else { 0 }
}

pub struct Header {
    pub channels: i64,
    pub rate: i64,
    pub version: i64,
    pub short: i64,
    pub long: i64,
    pub end: i64,
}

impl Default for Header {
    fn default() -> Self {
        Self {
            channels: 1,
            rate: 8000,
            version: 0,
            short: 6,
            long: 8,
            end: 1,
        }
    }
}

impl Header {
    pub fn bytes(&self) -> Vec<u8> {
        let mut bits = Bits::kind(1);
        bits.put(&[
            (self.version, 32),
            (self.channels, 8),
            (self.rate, 32),
            (0, 48),
            (0, 48),
            (self.short, 4),
            (self.long, 4),
            (self.end, 1),
        ]);
        bits.bytes
    }
}

pub fn header(channels: i64) -> Vec<u8> {
    Header {
        channels,
        ..Header::default()
    }
    .bytes()
}

pub fn comment() -> Vec<u8> {
    [Bits::kind(3).bytes, vec![0; 8], vec![1]].concat()
}

const MODES: i64 = 7;

pub fn setup(channels: i64) -> Vec<u8> {
    setup_with(channels, 1, false)
}

pub fn setup_with(channels: i64, couples: i64, is_sparse: bool) -> Vec<u8> {
    let mut bits = Bits::kind(5);
    bits.write(6, 8);
    if is_sparse {
        bits.book(2, &[1, 0, 2, 4, 0, 4, 4, 4], Some((1, &[0, 3], false)));
    } else {
        bits.book(2, &[1, 2, 4, 4, 4, 4], None);
    }
    bits.ordered(2, 3, &[7, 2], Some((1, &[0, 3, 6], false)));
    bits.book(
        4,
        &[1, 0, 1],
        Some((2, &[3, 4, 2, 3, 0, 0, 0, 0, 2, 3, 3, 5], true)),
    );
    let lengths: Vec<i64> = (1..=12).chain([12]).collect();
    let steps: Vec<i64> = (0..13).collect();
    bits.book(1, &lengths, Some((1, &steps, false)));
    bits.book(3, &[0, 1], Some((2, &[0, 0, 0, 5, 2, 4], false)));
    bits.ordered(1, 1, &[0, 0, 0, 0, 0, 64], None);
    bits.book(
        3,
        &[2, 2, 2, 2],
        Some((2, &[9, 10, 11, 10, 9, 10, 11, 9, 9, 9, 11, 10], true)),
    );
    bits.put(&[(0, 6), (0, 16)]);
    bits.write(2, 6);
    bits.put(&[
        (0, 16),
        (7, 8),
        (8000, 16),
        (40, 16),
        (4, 6),
        (40, 8),
        (1, 4),
        (6, 8),
        (6, 8),
    ]);
    bits.put(&[(1, 16), (3, 5), (0, 4), (1, 4), (0, 4)]);
    bits.put(&[
        (1, 3),
        (0, 2),
        (6, 8),
        (2, 3),
        (1, 2),
        (0, 8),
        (0, 8),
        (6, 8),
    ]);
    bits.put(&[
        (1, 2),
        (5, 4),
        (12, 5),
        (3, 5),
        (20, 5),
        (7, 5),
        (28, 5),
        (30, 5),
        (9, 5),
    ]);
    bits.put(&[(1, 16), (0, 5), (3, 2), (7, 4)]);
    bits.write(2, 6);
    for (kind, start, end, size) in [(0, 0, 128, 8), (1, 6, 90, 12), (2, 0, 250, 8)] {
        bits.put(&[
            (kind, 16),
            (start, 24),
            (end, 24),
            (size - 1, 24),
            (1, 6),
            (0, 8),
        ]);
        bits.put(&[
            (5, 3),
            (0, 1),
            (2, 3),
            (1, 1),
            (17, 5),
            (1, 8),
            (3, 8),
            (2, 8),
            (3, 8),
            (4, 8),
        ]);
    }
    bits.write(MODES - 1, 6);
    for index in 0..MODES {
        let is_split = index == 6 && channels > 1;
        bits.put(&[(0, 16), (i64::from(is_split), 1)]);
        if is_split {
            bits.write(1, 4);
        }
        bits.write(i64::from(channels > 1), 1);
        if channels > 1 {
            bits.write(couples - 1, 8);
            for _ in 0..couples {
                let size = width(channels - 1);
                bits.put(&[(index % 2, size), (1 - index % 2, size)]);
            }
        }
        bits.write(0, 2);
        if is_split {
            for channel in 0..channels {
                bits.write(channel % 2, 4);
            }
        }
        bits.put(&[
            (0, 8),
            (if index == 6 { 2 } else { index % 2 }, 8),
            (index % 3, 8),
        ]);
        if is_split {
            bits.put(&[(0, 8), (1, 8), (1, 8)]);
        }
    }
    bits.write(MODES * 2 - 1, 6);
    for index in 0..MODES * 2 {
        bits.put(&[(index % 2, 1), (0, 32), (index / 2, 8)]);
    }
    bits.write(1, 1);
    bits.bytes
}

pub fn sound(mode: i64, is_long: bool, content: &[u8]) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.put(&[
        (0, 1),
        (mode * 2 + i64::from(is_long), width(MODES * 2 - 1)),
    ]);
    if is_long {
        bits.write(3, 2);
    }
    for byte in content {
        bits.write(i64::from(*byte), 8);
    }
    bits.bytes
}

pub fn sounds(count: usize, seed: u64) -> Vec<Vec<u8>> {
    let mut state = seed;
    let mut next = move |count: i64| (xorshift(&mut state) >> 11) as i64 % count;
    (0..count)
        .map(|_| {
            let mode = next(MODES);
            let is_long = next(3) > 0;
            let content: Vec<u8> = (0..next(60)).map(|_| next(256) as u8).collect();
            sound(mode, is_long, &content)
        })
        .collect()
}

pub fn frames(sounds: &[Vec<u8>]) -> Vec<i64> {
    let (mut last, mut count) = (0i64, 0i64);
    sounds
        .iter()
        .map(|packet| {
            let size: i64 = 1 << if packet[0] >> 1 & 1 == 1 { 8 } else { 6 };
            count += if last == 0 { 0 } else { (last + size) / 4 };
            last = size;
            count
        })
        .collect()
}

pub struct Ogg {
    pub bytes: Vec<u8>,
    pub serial: i64,
    pub number: i64,
}

impl Default for Ogg {
    fn default() -> Self {
        Self {
            bytes: Vec::new(),
            serial: 7,
            number: 0,
        }
    }
}

pub fn lacing(packets: &[&[u8]]) -> Vec<u8> {
    packets
        .iter()
        .flat_map(|p| {
            let mut sizes = vec![255; p.len() / 255];
            sizes.push((p.len() % 255) as u8);
            sizes
        })
        .collect()
}

impl Ogg {
    pub fn page(&mut self, packets: &[&[u8]], granule: i64, kind: u8) {
        self.laced(&lacing(packets), &packets.concat(), granule, kind);
    }

    pub fn laced(&mut self, sizes: &[u8], body: &[u8], granule: i64, kind: u8) {
        let mut page = [&b"OggS"[..], &[0, kind]].concat();
        for (value, count) in [
            (granule, 8),
            (self.serial, 4),
            (self.number, 4),
            (0, 4),
            (sizes.len() as i64, 1),
        ] {
            page.extend((0..count).map(|i| (value >> (i * 8)) as u8));
        }
        page.extend(sizes);
        page.extend(body);
        self.bytes.extend(sealed(page));
        self.number += 1;
    }
}

fn sealed(mut page: Vec<u8>) -> Vec<u8> {
    page[22..26].fill(0);
    let mut value = 0u32;
    for byte in &page {
        value ^= u32::from(*byte) << 24;
        for _ in 0..8 {
            value = value << 1 ^ if value >> 31 == 1 { 0x04c1_1db7 } else { 0 };
        }
    }
    page[22..26].copy_from_slice(&value.to_le_bytes());
    page
}

pub struct Stream<'a> {
    pub packets: &'a [Vec<u8>],
    pub frames: &'a [i64],
    pub per_page: usize,
    pub shift: i64,
    pub cut: i64,
}

impl<'a> Stream<'a> {
    pub fn new(packets: &'a [Vec<u8>], frames: &'a [i64]) -> Self {
        Self {
            packets,
            frames,
            per_page: 4,
            shift: 0,
            cut: 0,
        }
    }

    pub fn build(self) -> Vec<u8> {
        let mut file = Ogg::default();
        file.page(&[&self.packets[0]], 0, 2);
        file.page(&[&self.packets[1], &self.packets[2]], 0, 0);
        let sounds = &self.packets[3..];
        for start in (0..sounds.len()).step_by(self.per_page) {
            let end = (start + self.per_page).min(sounds.len());
            let is_last = end == sounds.len();
            let packets: Vec<&[u8]> = sounds[start..end].iter().map(Vec::as_slice).collect();
            let granule = (self.frames[end - 1] + self.shift).saturating_sub(if is_last {
                self.cut
            } else {
                0
            });
            file.page(&packets, granule, if is_last { 4 } else { 0 });
        }
        file.bytes
    }
}

pub fn joined(head: Vec<u8>, setup: Vec<u8>, sounds: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut packets = vec![head, comment(), setup];
    packets.extend_from_slice(sounds);
    packets
}

pub struct File {
    pub channels: i64,
    pub count: usize,
    pub seed: u64,
    pub per_page: usize,
    pub shift: i64,
    pub cut: i64,
}

impl Default for File {
    fn default() -> Self {
        Self {
            channels: 1,
            count: 40,
            seed: 0,
            per_page: 4,
            shift: 0,
            cut: 0,
        }
    }
}

impl File {
    pub fn build(&self) -> Vec<u8> {
        let sounds = sounds(self.count, self.seed);
        let packets = joined(header(self.channels), setup(self.channels), &sounds);
        let frames = frames(&sounds);
        Stream {
            per_page: self.per_page,
            shift: self.shift,
            cut: self.cut,
            ..Stream::new(&packets, &frames)
        }
        .build()
    }
}
