use crate::sound_builder::core_audio;
use crate::support::{decode_with, frames, limits, number, reject_with, shape, xorshift};
use loom_audio_payload::{Error, Limits, Payload, decode_file};

fn extended_raw(exponent: u16, mantissa: u64) -> Vec<u8> {
    [&exponent.to_be_bytes()[..], &mantissa.to_be_bytes()].concat()
}

fn extended_bytes(value: i64) -> Vec<u8> {
    if value <= 0 {
        return vec![0; 10];
    }
    let shift = (value as u64).leading_zeros();
    extended_raw(16383 + 63 - shift as u16, (value as u64) << shift)
}

fn chunk_with(name: &str, body: &[u8], size: Option<i64>, pad: bool) -> Vec<u8> {
    let size = size.unwrap_or(body.len() as i64);
    let mut bytes = [name.as_bytes(), &number(size, 4), body].concat();
    if pad && !body.len().is_multiple_of(2) {
        bytes.push(0);
    }
    bytes
}

fn chunk(name: &str, body: &[u8]) -> Vec<u8> {
    chunk_with(name, body, None, true)
}

fn form_with(chunks: &[&[u8]], kind: &str, size: Option<i64>) -> Vec<u8> {
    let body = chunks.concat();
    let size = size.unwrap_or(body.len() as i64 + 4);
    [&b"FORM"[..], &number(size, 4), kind.as_bytes(), &body].concat()
}

fn form(chunks: &[&[u8]]) -> Vec<u8> {
    form_with(chunks, "AIFF", None)
}

#[derive(Clone)]
struct Aiff {
    kind: &'static str,
    sample_type: Option<&'static str>,
    channels: i64,
    frames: i64,
    bits: i64,
    rate: i64,
    data: Vec<u8>,
    offset: i64,
    skipped: Vec<u8>,
    block: i64,
    ssnd_size: Option<i64>,
    form_size: Option<i64>,
    extra: Vec<Vec<u8>>,
    comm_name: Vec<u8>,
    rate_bytes: Option<Vec<u8>>,
}

impl Default for Aiff {
    fn default() -> Self {
        Self {
            kind: "AIFF",
            sample_type: None,
            channels: 1,
            frames: 0,
            bits: 16,
            rate: 8000,
            data: Vec::new(),
            offset: 0,
            skipped: Vec::new(),
            block: 0,
            ssnd_size: None,
            form_size: None,
            extra: Vec::new(),
            comm_name: vec![0, 0],
            rate_bytes: None,
        }
    }
}

impl Aiff {
    fn comm(&self) -> Vec<u8> {
        let rate = self.rate_bytes.clone();
        let mut body = [
            number(self.channels, 2),
            number(self.frames, 4),
            number(self.bits, 2),
            rate.unwrap_or_else(|| extended_bytes(self.rate)),
        ]
        .concat();
        if let Some(sample_type) = self.sample_type {
            body.extend(sample_type.as_bytes());
            body.extend(&self.comm_name);
        }
        body
    }

    fn build(&self) -> Vec<u8> {
        let comm = chunk("COMM", &self.comm());
        let body = ssnd_body(self.offset, self.block, &self.skipped, &self.data);
        let ssnd = chunk_with("SSND", &body, self.ssnd_size, true);
        let mut parts: Vec<&[u8]> = self.extra.iter().map(Vec::as_slice).collect();
        parts.extend([&comm[..], &ssnd]);
        form_with(&parts, self.kind, self.form_size)
    }
}

fn ssnd_body(offset: i64, block: i64, skipped: &[u8], data: &[u8]) -> Vec<u8> {
    [&number(offset, 4)[..], &number(block, 4), skipped, data].concat()
}

fn mono(frames: i64, bits: i64, data: &[u8]) -> Aiff {
    Aiff {
        frames,
        bits,
        data: data.to_vec(),
        ..Aiff::default()
    }
}

fn aifc(sample_type: &'static str, frames: i64, bits: i64, data: &[u8]) -> Aiff {
    Aiff {
        kind: "AIFC",
        sample_type: Some(sample_type),
        ..mono(frames, bits, data)
    }
}

fn typed(sample_type: Option<&'static str>, frames: i64, bits: i64, data: &[u8]) -> Aiff {
    match sample_type {
        Some(sample_type) => aifc(sample_type, frames, bits, data),
        None => mono(frames, bits, data),
    }
}

fn decode(file: &[u8]) -> Payload {
    decode_with(file, Limits::PLUGIN)
}

fn values(file: &[u8]) -> Vec<f32> {
    decode(file).samples
}

#[track_caller]
fn reject_as(file: &[u8], expected: Error) {
    reject_with(file, expected, Limits::PLUGIN);
}

#[track_caller]
fn reject(file: &[u8]) {
    reject_as(file, Error::BadFormat);
}

fn integer_bytes(raw: i64, width: usize, is_little: bool) -> Vec<u8> {
    let mut bytes = number(raw, width);
    if is_little {
        bytes.reverse();
    }
    bytes
}

fn expected_integer(raw: i64, width: usize) -> f32 {
    let sign = 1i64 << (width * 8 - 1);
    let value = if raw >= 0 && raw & sign != 0 {
        raw - (1i64 << (width * 8))
    } else {
        raw
    };
    (value as f64 / sign as f64) as f32
}

fn float_bytes(value: f32) -> Vec<u8> {
    value.to_be_bytes().to_vec()
}

fn double_bytes(value: f64) -> Vec<u8> {
    value.to_be_bytes().to_vec()
}

fn alaw_sample(code: u8) -> f32 {
    let value = code ^ 0x55;
    let segment = i32::from(value & 0x70) >> 4;
    let low = i32::from(value & 0x0f) << 4;
    let magnitude = if segment == 0 {
        low + 8
    } else {
        (low + 0x108) << (segment - 1)
    };
    let signed = if value & 0x80 != 0 {
        magnitude
    } else {
        -magnitude
    };
    signed as f32 / 32768.0
}

fn ulaw_sample(code: u8) -> f32 {
    let value = 255 - code;
    let segment = i32::from(value & 0x70) >> 4;
    let magnitude = (((i32::from(value & 0x0f) << 3) + 0x84) << segment) - 0x84;
    let signed = if value & 0x80 != 0 {
        -magnitude
    } else {
        magnitude
    };
    signed as f32 / 32768.0
}

fn raw_sample(code: u8) -> f32 {
    (i32::from(code) - 128) as f32 / 128.0
}

#[test]
fn aiff_depths_keep_left_aligned_samples() {
    let vectors: [(i64, &[u8], [f32; 3]); 6] = [
        (8, &[0x80, 0x40, 0x7f], [-1.0, 0.5, 127.0 / 128.0]),
        (
            12,
            &[0x12, 0x34, 0x80, 0x00, 0xff, 0xf0],
            [0x1234 as f32 / 32768.0, -1.0, -16.0 / 32768.0],
        ),
        (16, &[0x80, 0x00, 0x40, 0x00, 0xc0, 0x00], [-1.0, 0.5, -0.5]),
        (
            20,
            &[0x12, 0x34, 0x5a, 0x80, 0x00, 0x00, 0xff, 0xff, 0xf0],
            [0x12345a as f32 / 8_388_608.0, -1.0, -16.0 / 8_388_608.0],
        ),
        (
            24,
            &[0x80, 0x00, 0x00, 0x40, 0x00, 0x00, 0xc0, 0x00, 0x00],
            [-1.0, 0.5, -0.5],
        ),
        (
            32,
            &[0x80, 0, 0, 0, 0x40, 0, 0, 0, 0xc0, 0, 0, 0],
            [-1.0, 0.5, -0.5],
        ),
    ];
    for (bits, data, expected) in vectors {
        let payload = decode(&mono(3, bits, data).build());
        assert_eq!(shape(&payload), [8000, 1, 3]);
        assert_eq!(payload.samples, expected, "{bits} bit");
    }
}

#[test]
fn aifc_fixed_types_have_exact_samples() {
    let integers = |sample_type, bits, width: usize, raw: &[i64]| {
        let data: Vec<u8> = raw
            .iter()
            .flat_map(|v| integer_bytes(*v, width, false))
            .collect();
        let expected: Vec<f32> = raw.iter().map(|v| expected_integer(*v, width)).collect();
        let file = aifc(sample_type, raw.len() as i64, bits, &data).build();
        assert_eq!(values(&file), expected, "{sample_type}");
    };
    for sample_type in ["in24", "twos"] {
        integers(sample_type, 24, 3, &[0x800000, 0, 0x400000, 0x123456]);
    }
    for sample_type in ["in32", "NONE", "twos"] {
        let raw = [0x80000000, 0, 0x40000000, 0x12345678, 0xffffffff];
        integers(sample_type, 32, 4, &raw);
    }
    for sample_type in ["fl32", "FL32"] {
        let floats = [0.5, -0.5, 4.0, -4.0, 0.25];
        let data: Vec<u8> = floats.iter().flat_map(|v| float_bytes(*v)).collect();
        assert_eq!(values(&aifc(sample_type, 5, 32, &data).build()), floats);
    }
    for sample_type in ["fl64", "FL64"] {
        let doubles = [0.25, -0.5, 4.0, -4.0, 0.1];
        let data: Vec<u8> = doubles.iter().flat_map(|v| double_bytes(*v)).collect();
        let expected = doubles.map(|v| v as f32);
        assert_eq!(values(&aifc(sample_type, 5, 64, &data).build()), expected);
    }
    let data = [0, 1, 64, 127, 128, 129, 192, 254, 255];
    assert_eq!(
        values(&aifc("raw ", 9, 8, &data).build()),
        data.map(raw_sample)
    );
    let codes: Vec<u8> = (0..=255).collect();
    for (sample_type, sample) in [
        ("alaw", alaw_sample as fn(u8) -> f32),
        ("ALAW", alaw_sample),
        ("ulaw", ulaw_sample),
        ("ULAW", ulaw_sample),
    ] {
        let expected: Vec<f32> = codes.iter().map(|c| sample(*c)).collect();
        let file = aifc(sample_type, 256, 8, &codes).build();
        assert_eq!(values(&file), expected, "{sample_type}");
    }
}

#[test]
fn integer_types_and_depths_use_their_byte_order() {
    let by_width: [&[i64]; 4] = [
        &[0x80, 0x00, 0x40, 0x7f],
        &[0x8000, 0x0000, 0x4000, 0xffff, 0x1234],
        &[0x800000, 0x000000, 0x400000, 0xffffff, 0x12345a],
        &[0x80000000, 0x00000000, 0x40000000, 0xffffffff, 0x12345678],
    ];
    for bits in [8, 12, 16, 20, 24, 32] {
        let width = (bits as usize).div_ceil(8);
        let raw = by_width[width - 1];
        let expected: Vec<f32> = raw.iter().map(|v| expected_integer(*v, width)).collect();
        for (sample_type, is_little) in [
            (None, false),
            (Some("NONE"), false),
            (Some("twos"), false),
            (Some("sowt"), true),
        ] {
            let data: Vec<u8> = raw
                .iter()
                .flat_map(|v| integer_bytes(*v, width, is_little))
                .collect();
            let file = typed(sample_type, raw.len() as i64, bits, &data).build();
            assert_eq!(values(&file), expected, "{sample_type:?} {bits}");
        }
    }
}

fn pairs(left: &[i64], right: &[i64]) -> Vec<u8> {
    left.iter()
        .zip(right)
        .flat_map(|(l, r)| [integer_bytes(*l, 2, false), integer_bytes(*r, 2, false)].concat())
        .collect()
}

#[test]
fn channels_are_interleaved_and_planes_are_ordered() {
    let left = [-32768, -1234, 0, 32767];
    let right = [12345, -23456, 100, -100];
    let stereo = Aiff {
        channels: 2,
        ..mono(4, 16, &pairs(&left, &right))
    };
    let payload = decode(&stereo.build());
    assert_eq!(payload.channel(0), left.map(|v| expected_integer(v, 2)));
    assert_eq!(payload.channel(1), right.map(|v| expected_integer(v, 2)));
    let data: Vec<u8> = left
        .iter()
        .zip(&right)
        .flat_map(|(l, r)| {
            let pair = [*l as f32 / 32768.0, *r as f32 / 32768.0];
            pair.into_iter().flat_map(float_bytes).collect::<Vec<_>>()
        })
        .collect();
    let floats = Aiff {
        channels: 2,
        ..aifc("fl32", 4, 32, &data)
    };
    let payload = decode(&floats.build());
    assert_eq!(payload.channel(0), left.map(|v| v as f32 / 32768.0));
    assert_eq!(payload.channel(1), right.map(|v| v as f32 / 32768.0));
}

#[track_caller]
fn check_both_planes(
    name: &str,
    bits: usize,
    is_little: bool,
    is_float: bool,
    sample: Option<fn(u8) -> f32>,
    file: &dyn Fn(&[u8]) -> Vec<u8>,
) {
    let width = bits / 8;
    let count = 11;
    let floating = |value: f32| {
        let mut bytes = if bits == 32 {
            float_bytes(value)
        } else {
            double_bytes(f64::from(value))
        };
        if is_little {
            bytes.reverse();
        }
        bytes
    };
    let mut samples = Vec::new();
    let mut expected = Vec::new();
    for index in 0..count * 2 {
        if is_float {
            expected.push((index as f32 - 10.0) / 32.0);
            samples.push(floating(expected[index]));
        } else {
            let raw = (index as i64 * 0x1357_9bdf + 0x0181_8283) & ((1 << bits) - 1);
            expected.push(match sample {
                Some(sample) => sample(raw as u8),
                None => expected_integer(raw, width),
            });
            samples.push(integer_bytes(raw, width, is_little));
        }
    }
    let planes: Vec<f32> = (0..2)
        .flat_map(|channel| (0..count).map(move |i| i * 2 + channel))
        .map(|i| expected[i])
        .collect();
    assert_eq!(values(&file(&samples.concat())), planes, "{name} {bits}");
    if !is_float {
        return;
    }
    for index in 0..samples.len() {
        let mut bad = samples.clone();
        bad[index] = floating(5.0);
        reject_as(&file(&bad.concat()), Error::BadSamples);
    }
}

#[test]
fn every_interchange_type_fills_both_planes_and_checks_every_float() {
    let check = |sample_type, bits: usize, is_float, sample| {
        let file = |data: &[u8]| {
            Aiff {
                channels: 2,
                ..typed(sample_type, 11, bits as i64, data)
            }
            .build()
        };
        let name = sample_type.unwrap_or("AIFF");
        let is_little = sample_type == Some("sowt");
        check_both_planes(name, bits, is_little, is_float, sample, &file);
    };
    for bits in [8, 16, 24, 32] {
        for sample_type in [None, Some("NONE"), Some("twos"), Some("sowt")] {
            check(sample_type, bits, false, None);
        }
    }
    check(Some("in24"), 24, false, None);
    check(Some("in32"), 32, false, None);
    check(Some("raw "), 8, false, Some(raw_sample as fn(u8) -> f32));
    for sample_type in ["alaw", "ALAW"] {
        check(Some(sample_type), 8, false, Some(alaw_sample));
    }
    for sample_type in ["ulaw", "ULAW"] {
        check(Some(sample_type), 8, false, Some(ulaw_sample));
    }
    for sample_type in ["fl32", "FL32"] {
        check(Some(sample_type), 32, true, None);
    }
    for sample_type in ["fl64", "FL64"] {
        check(Some(sample_type), 64, true, None);
    }
}

#[test]
fn every_core_audio_sample_type_fills_both_planes_and_checks_every_float() {
    for is_little in [false, true] {
        for (is_float, depths) in [(false, &[8, 16, 24, 32][..]), (true, &[32, 64][..])] {
            for &bits in depths {
                let flags = i64::from(is_float) + if is_little { 2 } else { 0 };
                let file = |data: &[u8]| {
                    let fields = [flags, 2 * bits as i64 / 8, 1, 2, bits as i64];
                    let description = [
                        number(8000.0f64.to_bits() as i64, 8),
                        b"lpcm".to_vec(),
                        fields.iter().flat_map(|v| number(*v, 4)).collect(),
                    ]
                    .concat();
                    let sound = [number(0, 4), data.to_vec()].concat();
                    core_audio(&[("desc", description), ("data", sound)])
                };
                let name = format!("CAF flags {flags}");
                check_both_planes(&name, bits, is_little, is_float, None, &file);
            }
        }
    }
}

#[test]
fn chunk_orders_markers_padding_and_form_sizes() {
    let data = [0x40, 0x00, 0xc0, 0x00];
    let expected = [0.5, -0.5];
    let comm = chunk("COMM", &mono(2, 16, &[]).comm());
    let ssnd = chunk("SSND", &ssnd_body(0, 0, &[], &data));
    let forward = form(&[&comm, &ssnd]);
    assert_eq!(values(&forward), expected);
    assert_eq!(values(&form(&[&ssnd, &comm])), expected);
    for size in [0, 4, 8, 12, forward.len() as i64 + 100, 0xffff_ffff] {
        let file = form_with(&[&comm, &ssnd], "AIFF", Some(size));
        assert_eq!(values(&file), expected, "{size}");
    }
    let marked = [
        chunk("MARK", &[0, 1, 0, 1, 0, 0, 0, 1, 0x41]),
        chunk("INST", &[1, 2, 3]),
        chunk("NAME", b"a"),
        chunk("ID3 ", &[4, 5, 6, 7, 8]),
        chunk("FVER", &[0xa2, 0x80, 0x51, 0x40]),
        chunk("CHAN", &[1, 2]),
        chunk("APPL", &[9, 8, 7, 6, 5]),
    ]
    .concat();
    assert_eq!(values(&form(&[&marked, &comm, &marked, &ssnd])), expected);
    let tail = chunk_with("NAME", &[1, 2, 3], None, false);
    assert_eq!(values(&form(&[&comm, &ssnd, &tail])), expected);
    let name = chunk("NAME", &[1, 2, 3]);
    assert_eq!(values(&form(&[&name, &comm, &ssnd])), expected);
    let odd = [0x80, 0x40, 0x7f];
    let three = [-1.0, 0.5, 127.0 / 128.0];
    let sound = Aiff {
        extra: vec![chunk("MARK", &[1, 2, 3])],
        ..mono(3, 8, &odd)
    };
    assert_eq!(values(&sound.build()), three);
    let missing_pad = [
        chunk("COMM", &mono(3, 8, &[]).comm()),
        chunk_with("SSND", &ssnd_body(0, 0, &[], &odd), None, false),
    ]
    .concat();
    assert_eq!(values(&form(&[&missing_pad])), three);
    let odd_comm = Aiff {
        comm_name: vec![3, 0x41, 0x42, 0x43, 0],
        ..aifc("NONE", 2, 16, &data)
    };
    assert_eq!(values(&odd_comm.build()), expected);
}

#[test]
fn offsets_block_sizes_and_frame_counts() {
    let samples = [0x40, 0x00, 0xc0, 0x00, 0x20, 0x00];
    let offset = Aiff {
        offset: 4,
        skipped: vec![0x11, 0x22, 0x33, 0x44],
        block: 7,
        ..mono(3, 16, &samples)
    };
    assert_eq!(values(&offset.build()), [0.5, -0.5, 0.25]);
    let block = Aiff {
        block: 123,
        ..mono(3, 16, &samples)
    };
    assert_eq!(values(&block.build()), [0.5, -0.5, 0.25]);
    let check = |file: Aiff, expected: &[f32]| {
        let payload = decode(&file.build());
        assert_eq!(payload.frames, expected.len() as i64);
        assert_eq!(payload.samples, expected);
    };
    check(mono(2, 16, &samples), &[0.5, -0.5]);
    check(mono(5, 16, &samples[..4]), &[0.5, -0.5]);
    check(mono(5, 16, &samples[..3]), &[0.5]);
    assert_eq!(
        decode(&mono(0xffff_ffff, 16, &samples[..4]).build()).frames,
        2
    );
    for size in [1000, 0xffff_ffff] {
        let oversized = Aiff {
            ssnd_size: Some(size),
            ..mono(2, 16, &samples[..4])
        };
        assert_eq!(values(&oversized.build()), [0.5, -0.5]);
    }
    let leaves_one = Aiff {
        offset: 2,
        skipped: vec![0x11, 0x22],
        ..mono(2, 16, &samples[..2])
    };
    check(leaves_one, &[0.5]);
    let clamped = Aiff {
        ssnd_size: Some(100),
        ..mono(5, 16, &samples[..4])
    };
    check(clamped, &[0.5, -0.5]);
}

fn at_rate(rate: i64) -> Vec<u8> {
    Aiff {
        rate,
        ..mono(1, 16, &[0, 0])
    }
    .build()
}

fn with_rate_bytes(bytes: Vec<u8>) -> Vec<u8> {
    Aiff {
        rate_bytes: Some(bytes),
        ..mono(1, 16, &[0, 0])
    }
    .build()
}

#[test]
fn rate_is_rounded_to_an_integer() {
    for (bytes, rate) in [
        (extended_raw(0x400d, 0xaddd_1745_d174_5d17), 22255),
        (extended_raw(0x400c, 0xaddd_1745_d174_5d17), 11127),
        (extended_raw(0x400e, 88201 << 47), 44101),
        (extended_raw(0x400e, (88201 << 47) - 1), 44100),
    ] {
        assert_eq!(decode(&with_rate_bytes(bytes)).rate, rate);
    }
    for rate in [8000, 11025, 22050, 44100, 48000] {
        assert_eq!(decode(&at_rate(rate)).rate, rate);
    }
    let high = Limits {
        max_sample_rate: 192_000,
        ..Limits::PLUGIN
    };
    assert_eq!(decode_with(&at_rate(96_000), high).rate, 96_000);
    reject(&at_rate(96_000));
    for bytes in [
        extended_raw(0, 0),
        extended_raw(0x3fff, 1 << 63),
        extended_raw(0x7fff, 1 << 63),
        extended_raw(0x407d, 1 << 63),
        extended_raw(0x800e, 44100 << 48),
        extended_raw(0xc00e, 44100 << 48),
        extended_raw(1, 1 << 63),
        extended_raw(1, 0),
    ] {
        reject(&with_rate_bytes(bytes));
    }
    reject(&at_rate(7999));
    reject(&at_rate(48001));
    let low = Limits {
        min_sample_rate: 44101,
        ..Limits::PLUGIN
    };
    reject_with(&at_rate(44100), Error::BadFormat, low);
}

#[test]
fn malformed_chunks_and_unsupported_formats_are_rejected() {
    let data = [0x40, 0x00, 0xc0, 0x00];
    let body = mono(2, 16, &[]).comm();
    let typed_body = aifc("NONE", 2, 16, &[]).comm();
    let comm = chunk("COMM", &body);
    let ssnd = chunk("SSND", &ssnd_body(0, 0, &[], &data));
    let other = [&b"FORM\0\0\0\0ILBW"[..], &comm, &ssnd].concat();
    reject_as(&other, Error::BadMagic);
    reject_as(&[&b"OggS"[..], &[0; 60]].concat(), Error::BadMagic);
    reject(&form(&[&comm]));
    reject(&form(&[&ssnd]));
    reject(&form(&[&comm, &comm, &ssnd]));
    reject(&form(&[&comm, &ssnd, &ssnd]));
    reject(&form(&[&chunk("COMM", &body[..16]), &ssnd]));
    reject(&form_with(&[&comm, &ssnd], "AIFC", None));
    let cut = chunk("COMM", &typed_body[..21]);
    reject(&form_with(&[&cut, &ssnd], "AIFC", None));
    let shortest = Aiff {
        comm_name: Vec::new(),
        ..aifc("NONE", 2, 16, &data)
    };
    assert_eq!(values(&shortest.build()), [0.5, -0.5]);
    for sample_type in ["raw\0", "raw", "none", "xyz ", "ima4"] {
        reject(&aifc(sample_type, 2, 16, &data).build());
    }
    for bits in [0, 33, 64] {
        reject(&mono(2, bits, &data).build());
        reject(&aifc("NONE", 2, bits, &data).build());
        reject(&aifc("sowt", 2, bits, &data).build());
    }
    for (channels, count) in [(0, 2), (3, 2), (1, 0)] {
        let file = Aiff {
            channels,
            ..mono(count, 16, &data)
        };
        reject(&file.build());
    }
    let truncated = |parts: &[&[u8]]| reject_as(&form(parts), Error::Truncated);
    truncated(&[&comm, &chunk_with("SSND", &[], Some(0), true)]);
    for size in [1, 4, 7] {
        truncated(&[&comm, &chunk_with("SSND", &vec![0; size], None, false)]);
    }
    let skipped = Aiff {
        offset: 9,
        skipped: vec![0; 4],
        ..mono(2, 16, &data)
    };
    reject_as(&skipped.build(), Error::Truncated);
    reject_as(&mono(2, 16, &[]).build(), Error::Truncated);
    reject_as(&mono(2, 16, &[0]).build(), Error::Truncated);
    truncated(&[
        &comm,
        &chunk_with("NOPE", &[1, 2, 3, 4], Some(100), true),
        &ssnd,
    ]);
    for tail in 1..=7 {
        let file = [form(&[&ssnd]), vec![0; tail]].concat();
        reject_as(&file, Error::Truncated);
    }
    truncated(&[&ssnd, &chunk_with("COMM", &body, Some(100), true)]);
    let name = chunk_with("NAME", &[1, 2, 3], None, false);
    truncated(&[&name, &comm, &ssnd]);
    let short = chunk_with("COMM", &body, Some(18), true);
    reject(&form(&[&comm, &short, b"junk", &ssnd]));
}

#[test]
fn float_and_law_sample_errors() {
    let single = |sample_type, value: f64| {
        let (bits, data) = match sample_type {
            "fl32" | "FL32" => (32, float_bytes(value as f32)),
            _ => (64, double_bytes(value)),
        };
        aifc(sample_type, 1, bits, &data).build()
    };
    for bad in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        4.0f32.next_up(),
        (-4.0f32).next_down(),
    ] {
        let file = aifc("fl32", 1, 32, &float_bytes(bad)).build();
        reject_as(&file, Error::BadSamples);
    }
    for bad in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        4.0f64.next_up(),
        (-4.0f64).next_down(),
    ] {
        reject_as(&single("fl64", bad), Error::BadSamples);
    }
    for sample_type in ["fl32", "FL32", "fl64", "FL64"] {
        assert_eq!(values(&single(sample_type, -4.0)), [-4.0]);
    }
}

#[test]
fn limits_use_the_same_rules_as_caf() {
    let data = [0x80, 0x00, 0x40, 0x00, 0x20, 0x00, 0x10, 0x00];
    let input = Aiff {
        channels: 2,
        ..mono(4, 8, &data)
    }
    .build();
    assert_eq!(input.len(), 12 + 8 + 18 + 8 + 8 + 8);
    let exact = limits(input.len(), 0.001, 48);
    assert_eq!(decode_with(&input, exact).encode().unwrap().len(), 48);
    let mut changed = exact;
    changed.max_file_bytes -= 1;
    reject_with(&input, Error::LimitExceeded, changed);
    for seconds in [0.00049, 0.0] {
        changed = exact;
        changed.max_seconds = seconds;
        reject_with(&input, Error::LimitExceeded, changed);
    }
    for budget in [47, 16, 15, i64::MIN] {
        changed = exact;
        changed.max_payload_bytes = budget;
        reject_with(&input, Error::LimitExceeded, changed);
    }
    let refused = |change: fn(&mut Limits)| {
        let mut changed = exact;
        change(&mut changed);
        reject_with(&input, Error::BadFormat, changed);
    };
    refused(|l| l.max_channels = 1);
    refused(|l| l.min_sample_rate = 8001);
    refused(|l| l.max_sample_rate = 7999);
    changed = exact;
    changed.max_payload_bytes = i64::MAX;
    assert_eq!(decode_with(&input, changed).samples.len(), 8);
}

#[test]
fn a_file_that_ends_after_its_sound_keeps_the_sound() {
    let comm = chunk("COMM", &mono(2, 16, &[]).comm());
    let ssnd = chunk("SSND", &ssnd_body(0, 0, &[], &[0x40, 0x00, 0xc0, 0x00]));
    for file in [form(&[&comm, &ssnd]), form(&[&ssnd, &comm])] {
        for tail in 0..=7 {
            let longer = [file.clone(), vec![0; tail]].concat();
            assert_eq!(values(&longer), [0.5, -0.5]);
        }
        for size in [5, 256, 0xffff_ffff] {
            let tag = chunk_with("ID3 ", &[1, 2, 3, 4], Some(size), true);
            assert_eq!(values(&[file.clone(), tag].concat()), [0.5, -0.5]);
        }
    }
}

fn small(count: i64, data: &[u8]) -> Vec<u8> {
    Aiff {
        channels: 2,
        extra: vec![chunk("NAME", &[1, 2, 3]), chunk("MARK", &[4, 5, 6, 7, 8])],
        ..mono(count, 16, data)
    }
    .build()
}

#[test]
fn every_cut_of_a_small_file_is_safe() {
    let left = [-32768, -1234, 0, 1234, 32767, 16384];
    let right = [100, -100, 200, -200, 300, -300];
    let expected = [left, right].map(|plane| plane.map(|v| expected_integer(v, 2)));
    let bytes = small(6, &pairs(&left, &right));
    let mut decoded = 0;
    for end in 0..=bytes.len() {
        let Ok(payload) = decode_file(&bytes[..end], Limits::UNTRUSTED) else {
            continue;
        };
        decoded += 1;
        assert_eq!(payload.validate(Limits::UNTRUSTED), Ok(()));
        assert_eq!((payload.rate, payload.channels), (8000, 2));
        assert!(payload.frames > 0 && payload.frames <= 6);
        for (channel, plane) in expected.iter().enumerate() {
            assert_eq!(payload.channel(channel as i64), &plane[..frames(&payload)]);
        }
    }
    assert!(decoded > 0);
}

#[test]
fn random_byte_changes_never_crash() {
    let data: Vec<u8> = (0..32).map(|i| (i * 37 + 11) as u8).collect();
    let source = small(8, &data);
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = |bound: usize| (xorshift(&mut state) % bound as u64) as usize;
    for _ in 0..20_000 {
        let mut bytes = source.clone();
        let place = next(bytes.len());
        bytes[place] = next(256) as u8;
        if let Ok(payload) = decode_file(&bytes, Limits::UNTRUSTED) {
            assert_eq!(payload.validate(Limits::UNTRUSTED), Ok(()));
        }
    }
}
