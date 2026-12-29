use crate::support::number;

#[derive(Default)]
pub struct Bits {
    pub bytes: Vec<u8>,
    pub count: usize,
}

impl Bits {
    pub fn write(&mut self, value: i64, width: usize) {
        for shift in (0..width).rev() {
            if self.count.is_multiple_of(8) {
                self.bytes.push(0);
            }
            self.bytes[self.count / 8] |=
                ((value >> shift.min(63)) as u8 & 1) << (7 - self.count % 8);
            self.count += 1;
        }
    }

    pub fn put(&mut self, fields: &[(i64, usize)]) {
        for (value, width) in fields {
            self.write(*value, *width);
        }
    }

    pub fn window(&mut self) {
        self.put(&[(0, 4), (10, 6), (0, 1)]);
    }

    pub fn channel(&mut self, channel: Channel) {
        self.write(channel.gain, 8);
        if !channel.is_shared {
            self.window();
        }
        for (book, bands) in &channel.sections {
            self.write(*book, 4);
            self.write(*bands as i64, 5);
        }
        self.put(&channel.factors);
        self.write(i64::from(!channel.pulses.is_empty()), 1);
        if !channel.pulses.is_empty() {
            self.write(channel.pulses.len() as i64 - 1, 2);
            self.write(2, 6);
            for (offset, amount) in &channel.pulses {
                self.write(*offset, 5);
                self.write(*amount, 4);
            }
        }
        self.write(i64::from(!channel.filters.is_empty()), 1);
        self.put(&channel.filters);
        self.write(0, 1);
        self.put(&channel.codes);
        let mut band = 0;
        for (book, bands) in &channel.sections {
            if *book == 1 && channel.codes.is_empty() {
                for line in (band * 4..(band + bands) * 4).step_by(4) {
                    match channel.lines.iter().find(|l| l.0 == line).map(|l| l.1) {
                        Some(1) => self.write(16, 5),
                        Some(-1) => self.write(17, 5),
                        _ => self.write(0, 1),
                    }
                }
            }
            band += bands;
        }
    }
}

pub struct Channel {
    pub gain: i64,
    pub lines: Vec<(usize, i64)>,
    pub pulses: Vec<(i64, i64)>,
    pub is_shared: bool,
    pub sections: Vec<(i64, usize)>,
    pub filters: Vec<(i64, usize)>,
    pub codes: Vec<(i64, usize)>,
    pub factors: Vec<(i64, usize)>,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            gain: 200,
            lines: Vec::new(),
            pulses: Vec::new(),
            is_shared: false,
            sections: vec![(1, 10)],
            filters: Vec::new(),
            codes: Vec::new(),
            factors: vec![(0, 10)],
        }
    }
}

pub fn packet(body: impl FnOnce(&mut Bits)) -> Vec<u8> {
    let mut bits = Bits::default();
    body(&mut bits);
    bits.write(7, 3);
    bits.bytes
}

pub struct Lossless<'a> {
    pub width: usize,
    pub mix: (i64, i64),
    pub mode: i64,
    pub shift: i64,
    pub weights: &'a [i64],
}

impl Default for Lossless<'_> {
    fn default() -> Self {
        Self {
            width: 16,
            mix: (0, 0),
            mode: 0,
            shift: 4,
            weights: &[],
        }
    }
}

pub fn lossless_packet(residuals: &[&[i64]], form: Lossless) -> Vec<u8> {
    packet(|bits| {
        let is_partial = residuals[0].len() < 4;
        bits.put(&[
            (residuals.len() as i64 - 1, 3),
            (0, 16),
            (i64::from(is_partial), 1),
            (0, 3),
        ]);
        if is_partial {
            bits.write(residuals[0].len() as i64, 32);
        }
        bits.write(form.mix.0, 8);
        bits.write(form.mix.1, 8);
        for _ in residuals {
            bits.put(&[
                (form.mode, 4),
                (form.shift, 4),
                (4, 3),
                (form.weights.len() as i64, 5),
            ]);
            for weight in form.weights {
                bits.write(*weight, 16);
            }
        }
        for value in residuals.iter().flat_map(|r| r.iter()) {
            bits.write(511, 9);
            let folded = if *value < 0 {
                -2 * value - 1
            } else {
                2 * value
            };
            bits.write(folded, form.width);
        }
    })
}

pub fn lossless(
    depth: i64,
    packets: &[Vec<u8>],
    frames: i64,
    length: i64,
    channels: i64,
) -> Vec<u8> {
    let settings = [depth, 40, 10, 14, channels]
        .iter()
        .flat_map(|v| number(*v, 1))
        .collect();
    let cookie = [
        number(length, 4),
        vec![0],
        settings,
        number(255, 2),
        number(0, 8),
        number(44100, 4),
    ]
    .concat();
    Core {
        cookie: Some(cookie),
        channels,
        ..Core::new("alac", packets, frames)
    }
    .build()
}

pub fn setup_with(kind: i64, rate: i64, channels: i64, body: impl FnOnce(&mut Bits)) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.put(&[(kind, 5), (rate, 4), (channels, 4)]);
    body(&mut bits);
    bits.bytes
}

pub fn setup(channels: i64) -> Vec<u8> {
    setup_with(2, 4, channels, |bits| bits.write(0, 3))
}

pub fn descriptor(setup: &[u8]) -> Vec<u8> {
    let details = [&[5, setup.len() as u8], setup].concat();
    let decoder = [
        vec![4, details.len() as u8 + 13, 0x40, 0x15],
        number(0, 11),
        details,
    ]
    .concat();
    [vec![3, decoder.len() as u8 + 3, 0, 0, 0], decoder].concat()
}

pub struct Core<'a> {
    pub format: &'a str,
    pub cookie: Option<Vec<u8>>,
    pub packets: &'a [Vec<u8>],
    pub skipped: i64,
    pub frames: i64,
    pub rate: f64,
    pub channels: i64,
}

impl<'a> Core<'a> {
    pub fn new(format: &'a str, packets: &'a [Vec<u8>], frames: i64) -> Self {
        Self {
            format,
            cookie: None,
            packets,
            skipped: 0,
            frames,
            rate: 44100.0,
            channels: 1,
        }
    }

    pub fn build(self) -> Vec<u8> {
        let mut table = [
            number(self.packets.len() as i64, 8),
            number(self.frames, 8),
            number(self.skipped, 4),
            number(0, 4),
        ]
        .concat();
        for packet in self.packets {
            if packet.len() > 127 {
                table.extend([(packet.len() >> 7 | 128) as u8, (packet.len() & 127) as u8]);
            } else {
                table.push(packet.len() as u8);
            }
        }
        let description = [
            number(self.rate.to_bits() as i64, 8),
            self.format.as_bytes().to_vec(),
            number(0, 8),
            number(1024, 4),
            number(self.channels, 4),
            number(0, 4),
        ]
        .concat();
        let mut chunks = vec![
            ("desc", description),
            ("free", vec![1, 2, 3]),
            ("pakt", table),
        ];
        if let Some(cookie) = self.cookie {
            chunks.push(("kuki", cookie));
        }
        chunks.push(("data", [number(0, 4), self.packets.concat()].concat()));
        core_audio(&chunks)
    }
}

pub fn aac(cookie_setup: &[u8], packets: &[Vec<u8>], frames: i64, channels: i64) -> Vec<u8> {
    Core {
        cookie: Some(descriptor(cookie_setup)),
        channels,
        ..Core::new("aac ", packets, frames)
    }
    .build()
}

pub fn core_audio(chunks: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut file = b"caff\x00\x01\x00\x00".to_vec();
    for (name, body) in chunks {
        file.extend(name.as_bytes());
        file.extend(number(body.len() as i64, 8));
        file.extend(body);
    }
    file
}

pub struct Movie<'a> {
    pub setup: &'a [u8],
    pub packets: &'a [Vec<u8>],
    pub copies: usize,
    pub chunks: Option<Vec<usize>>,
    pub edit: Option<(i64, i64)>,
    pub movie_scale: i64,
    pub gaps: Option<&'a str>,
}

fn boxed(name: &str, parts: &[&[u8]]) -> Vec<u8> {
    let body = parts.concat();
    [
        number(body.len() as i64 + 8, 4),
        name.as_bytes().to_vec(),
        body,
    ]
    .concat()
}

fn words(values: &[i64]) -> Vec<u8> {
    values.iter().flat_map(|v| number(*v, 4)).collect()
}

impl<'a> Movie<'a> {
    pub fn new(setup: &'a [u8], packets: &'a [Vec<u8>]) -> Self {
        Self {
            setup,
            packets,
            copies: 1,
            chunks: None,
            edit: None,
            movie_scale: 1000,
            gaps: None,
        }
    }

    pub fn build(self) -> Vec<u8> {
        let packets = self.packets;
        let head = boxed("ftyp", &[b"M4A ", &words(&[0])]);
        let esds = boxed("esds", &[&words(&[0]), &descriptor(self.setup)]);
        let sound = boxed(
            "mp4a",
            &[
                &number(0, 6),
                &number(1, 2),
                &number(0, 8),
                &number(2, 2),
                &number(16, 2),
                &words(&[0, 44100 << 16]),
                &esds,
            ],
        );
        let count = packets.len() * self.copies;
        let chunks = self.chunks.unwrap_or_else(|| vec![packets.len()]);
        let entries: Vec<u8> = chunks
            .iter()
            .enumerate()
            .flat_map(|(i, n)| words(&[i as i64 + 1, *n as i64, 1]))
            .collect();
        let runs = boxed("stsc", &[&words(&[0, chunks.len() as i64]), &entries]);
        let lengths: Vec<u8> = (0..count)
            .flat_map(|i| number(packets[i % packets.len()].len() as i64, 4))
            .collect();
        let sizes = boxed("stsz", &[&words(&[0, 0, count as i64]), &lengths]);
        let starts: Vec<u8> = (0..chunks.len())
            .flat_map(|index| {
                let before: usize = chunks[..index].iter().sum();
                let start = packets[..before.min(packets.len())]
                    .iter()
                    .fold(head.len() + 8, |sum, p| sum + p.len());
                number(start as i64, 4)
            })
            .collect();
        let places = boxed(
            "stco",
            &[
                &words(&[0, (self.copies * chunks.len()) as i64]),
                &starts.repeat(self.copies),
            ],
        );
        let table = boxed(
            "stbl",
            &[
                &boxed("stsd", &[&words(&[0, 1]), &sound]),
                &boxed("stts", &[&words(&[0, 1, count as i64, 1024])]),
                &runs,
                &sizes,
                &places,
            ],
        );
        let handler = boxed("hdlr", &[&words(&[0, 0]), b"soun", &number(0, 13)]);
        let media = boxed(
            "mdia",
            &[
                &boxed("mdhd", &[&words(&[0, 0, 0, 44100, 0, 0])]),
                &handler,
                &boxed("minf", &[&table]),
            ],
        );
        let edits = self.edit.map_or(Vec::new(), |(start, length)| {
            boxed(
                "edts",
                &[&boxed("elst", &[&words(&[0, 1, length, start, 65536])])],
            )
        });
        let notes = self.gaps.map_or(Vec::new(), |gaps| {
            let mean = boxed("mean", &[&words(&[0]), b"com.apple.iTunes"]);
            let name = boxed("name", &[&words(&[0]), b"iTunSMPB"]);
            let data = boxed("data", &[&words(&[1, 0]), gaps.as_bytes()]);
            let entry = boxed("----", &[&mean, &name, &data]);
            let list = boxed("ilst", &[&entry]);
            boxed("udta", &[&boxed("meta", &[&words(&[0]), &list])])
        });
        let movie = boxed(
            "moov",
            &[
                &boxed(
                    "mvhd",
                    &[&words(&[0, 0, 0, self.movie_scale]), &number(0, 84)],
                ),
                &boxed("trak", &[&edits, &media]),
                &notes,
            ],
        );
        [head, boxed("mdat", &[&packets.concat()]), movie].concat()
    }
}

pub fn stream(packets: &[Vec<u8>], channels: i64) -> Vec<u8> {
    packets
        .iter()
        .flat_map(|packet| {
            let mut bits = Bits::default();
            bits.put(&[
                (0xfff1, 16),
                (1, 2),
                (4, 4),
                (0, 1),
                (channels, 3),
                (0, 4),
                (packet.len() as i64 + 7, 13),
                (0x7ff, 11),
                (0, 2),
            ]);
            [bits.bytes, packet.clone()].concat()
        })
        .collect()
}
