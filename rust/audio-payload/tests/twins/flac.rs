use crate::flac_builder::{Channel, Flac, Kind, checksum, header, of, seal, split};
use crate::samples::{DEEP_FILE, STEREO_FILE};
use crate::sound_builder::Bits;
use crate::support::{limits, number, reject_with, shape, step};
use loom_audio_payload::{Error, Limits, Payload, decode_file};

struct Source(u32);

impl Source {
    fn random(&mut self, count: i64) -> i64 {
        step(&mut self.0);
        i64::from(self.0 >> 8) % count
    }

    fn wave(&mut self, count: usize, depth: usize, noise: i64) -> Vec<i64> {
        let top = 1i64 << (depth - 1);
        let step = self.random(90) + 5;
        let spread = noise.min(top / 4 + 1);
        (0..count as i64)
            .map(|i| {
                let tone = (((i * step) % 512 - 256).abs() - 128) * (top / 2) / 128;
                (tone + self.random(spread) - spread / 2).clamp(-top, top - 1)
            })
            .collect()
    }

    fn taps(&mut self, order: usize, precision: usize) -> Vec<i64> {
        let top = 1i64 << (precision - 1);
        let order = order as i64;
        (0..order)
            .map(|i| {
                if i == 0 {
                    top - 1
                } else {
                    self.random(top) / (order + 1) - top / (2 * order + 2)
                }
            })
            .collect()
    }
}

fn read(file: &[u8]) -> Result<Payload, Error> {
    decode_file(file, Limits::PLUGIN)
}

#[track_caller]
fn check(file: &Flac, planes: &[Vec<i64>], name: &str) {
    let payload = read(&file.file()).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    assert_eq!(payload.validate(Limits::PLUGIN), Ok(()), "{name}");
    assert_eq!(
        shape(&payload),
        [file.rate, planes.len() as i64, planes[0].len() as i64],
        "{name}"
    );
    let expected: Vec<f32> = planes
        .concat()
        .iter()
        .map(|v| *v as f32 / (1i64 << (file.depth - 1)) as f32)
        .collect();
    assert_eq!(payload.samples, expected, "{name}");
}

#[track_caller]
fn reject_as(file: &[u8], expected: Error) {
    reject_with(file, expected, Limits::PLUGIN);
}

#[track_caller]
fn reject(file: &[u8]) {
    reject_as(file, Error::BadFormat);
}

fn depth_file(depth: usize) -> Flac {
    Flac {
        depth,
        ..Flac::default()
    }
}

#[test]
fn files_of_the_reference_encoder_return_the_exact_source() {
    for (data, rate, frames, is_deep, seed) in [
        (STEREO_FILE, 44100, 600, false, 2),
        (DEEP_FILE, 48000, 300, true, 3),
    ] {
        let payload = read(data).unwrap();
        assert_eq!(shape(&payload), [rate, 2, frames]);
        let mut state: u32 = seed;
        for frame in 0..frames {
            for channel in 0..2 {
                step(&mut state);
                let value = (((frame * (37 + channel * 8)) % 2048 - 1024).abs() - 512) * 24
                    + i64::from(state >> 28)
                    - 8;
                let expected = if is_deep {
                    (value << 8 | i64::from(state >> 8 & 255)) as f32 / 8_388_608.0
                } else {
                    value as f32 / 32768.0
                };
                assert_eq!(
                    payload.samples[(channel * frames + frame) as usize],
                    expected
                );
            }
        }
    }
}

#[test]
fn every_predictor_returns_the_source_at_every_depth() {
    let mut source = Source(1);
    for depth in 4..=24 {
        let mut kinds = vec![Kind::Verbatim];
        kinds.extend((0..=4).map(Kind::Fixed));
        for order in 1..=32 {
            let precision = 2 + source.random(14) as usize;
            let taps = source.taps(order, precision);
            kinds.push(Kind::Linear(
                taps,
                precision,
                (precision as i64 - 1).min(15),
            ));
        }
        for kind in kinds {
            let mut file = depth_file(depth);
            let samples = source.wave(64, depth, 8);
            let layout = Channel {
                method: usize::from(depth > 15),
                parts: 1,
                ..of(kind.clone())
            };
            file.add(std::slice::from_ref(&samples), &[layout]);
            check(&file, &[samples], &format!("{kind:?} at {depth} bits"));
        }
        let mut file = depth_file(depth);
        let flat = vec![-1i64 << (depth - 1); 40];
        file.add(std::slice::from_ref(&flat), &[of(Kind::Constant)]);
        check(&file, &[flat], "constant");
    }
}

#[test]
fn frames_of_every_length_return_the_source_for_every_predictor_order() {
    let mut source = Source(1);
    for depth in [16, 24] {
        for order in 1..=32 {
            let mut file = depth_file(depth);
            let mut all = Vec::new();
            let precision = if order % 2 == 0 { 6 } else { 14 };
            let taps = source.taps(order, precision);
            for count in 32..=49 {
                let samples = source.wave(count, depth, 1 << (count % 12));
                for kind in [
                    Kind::Linear(taps.clone(), precision, precision as i64 - 1),
                    Kind::Fixed(order % 5),
                ] {
                    let layout = Channel {
                        method: 1,
                        ..of(kind)
                    };
                    file.add(std::slice::from_ref(&samples), &[layout]);
                    all.extend(&samples);
                }
            }
            check(&file, &[all], &format!("order {order} at {depth} bits"));
        }
    }
}

#[test]
fn every_way_to_write_residuals_is_read() {
    let mut source = Source(1);
    for method in 0..=1 {
        for parts in 0..=6 {
            for raw in 0..4 {
                for noise in [1, 9, 3000] {
                    let mut file = Flac::default();
                    let samples = source.wave(256, 16, noise);
                    let order = (source.random(5) % ((256 >> parts) + 1)) as usize;
                    let layout = Channel {
                        method,
                        parts,
                        raw: if raw == 0 {
                            Vec::new()
                        } else {
                            (0..1 << parts).filter(|p| p % raw == 0).collect()
                        },
                        ..of(Kind::Fixed(order))
                    };
                    file.add(std::slice::from_ref(&samples), &[layout]);
                    let name = format!("method {method}, parts {parts}, raw {raw}, noise {noise}");
                    check(&file, &[samples], &name);
                }
            }
        }
    }
    for (parameter, value) in [(0, 200), (0, -90), (1, 700), (14, -30000), (3, 32767)] {
        let mut file = Flac::default();
        let samples: Vec<i64> = (0..50)
            .map(|i| if i % 7 == 3 { value } else { 0 })
            .collect();
        let layout = Channel {
            parameter: Some(parameter),
            ..of(Kind::Fixed(0))
        };
        file.add(std::slice::from_ref(&samples), &[layout]);
        check(&file, &[samples], &format!("parameter {parameter}"));
    }
}

#[test]
fn stereo_and_wasted_bits_are_undone() {
    let mut source = Source(1);
    for depth in [8, 16, 24] {
        for stereo in [8, 9, 10] {
            for wasted in [0, 1, 3, depth - 1] {
                let mut file = Flac {
                    channels: 2,
                    ..depth_file(depth)
                };
                let top = 1i64 << (depth - 1);
                let ends = [
                    [top - 1, -top, -top, top - 1],
                    [-top, top - 1, -top, top - 1],
                ];
                let planes: Vec<Vec<i64>> = ends
                    .iter()
                    .map(|end| {
                        let mut plane = source.wave(192, depth, 8);
                        plane.extend(end);
                        plane.iter().map(|v| v & (-1i64 << wasted)).collect()
                    })
                    .collect();
                let layout = Channel {
                    method: 1,
                    ..of(Kind::Fixed(1))
                };
                file.add_stereo(
                    &split(&planes[0], &planes[1], stereo),
                    &[layout.clone(), layout],
                    Some(stereo),
                );
                let kind = if source.random(2) == 0 {
                    Kind::Verbatim
                } else {
                    Kind::Fixed(2)
                };
                let plain = Channel {
                    wasted,
                    method: 1,
                    ..of(kind)
                };
                let linear = Channel {
                    wasted,
                    method: 1,
                    ..of(Kind::Linear(vec![3, -1], 4, 1))
                };
                file.add(&planes, &[plain, linear]);
                let twice: Vec<Vec<i64>> = planes.iter().map(|p| p.repeat(2)).collect();
                let name = format!("{depth} bits, stereo {stereo}, {wasted} wasted");
                check(&file, &twice, &name);
            }
        }
    }
}

#[test]
fn every_frame_header_is_read() {
    let constant = [of(Kind::Constant)];
    for (code, count) in [
        (1, 192),
        (2, 576),
        (3, 1152),
        (4, 2304),
        (5, 4608),
        (8, 256),
        (9, 512),
        (12, 4096),
        (15, 32768),
    ] {
        let mut file = Flac {
            block: 32768,
            ..Flac::default()
        };
        let samples = [vec![5; count]];
        file.add_with(&samples, &constant, None, |bits| {
            bits.put(&[(0x7ffc, 15), (1, 1), (code, 4), (0, 12), (0, 8)]);
        });
        check(&file, &samples, &format!("size {code}"));
    }
    for (code, rate, detail) in [
        (4, 8000, 0),
        (5, 16000, 0),
        (6, 22050, 0),
        (7, 24000, 0),
        (8, 32000, 0),
        (9, 44100, 0),
        (10, 48000, 0),
        (12, 11000, 11),
        (13, 11025, 11025),
        (14, 44100, 4410),
    ] {
        for (width, depth) in [(0, 13), (1, 8), (2, 12), (4, 16), (5, 20), (6, 24)] {
            let mut file = Flac {
                rate,
                ..depth_file(depth)
            };
            let samples = [vec![3; 3]];
            file.add_with(&samples, &constant, None, |bits| {
                let size = match code {
                    12 => 8,
                    13 | 14 => 16,
                    _ => 0,
                };
                bits.put(&[
                    (0x7ffc, 15),
                    (0, 1),
                    (6, 4),
                    (code, 4),
                    (0, 4),
                    (width, 3),
                    (0, 1),
                    (0, 8),
                    (2, 8),
                    (detail, size),
                ]);
            });
            check(&file, &samples, &format!("rate {code}, depth {width}"));
        }
    }
    for frame in [
        0,
        127,
        128,
        0x7ff,
        0x800,
        0xffff,
        0x10000,
        0x1fffff,
        0x3ffffff,
        0x4000000,
        0x7fffffff,
        0xfffffffff,
    ] {
        let mut file = Flac::default();
        let samples = [vec![7; 2]];
        file.add_with(&samples, &constant, None, |bits| {
            header(bits, 2, 0, frame, false);
        });
        check(&file, &samples, &format!("number {frame}"));
    }
    let good = [
        (0x7ffc, 15),
        (0, 1),
        (6, 4),
        (9, 4),
        (0, 4),
        (4, 3),
        (0, 1),
        (0, 8),
        (2, 8),
    ];
    for (index, value) in [
        (0, 0x7ffd),
        (2, 0),
        (3, 15),
        (3, 10),
        (4, 1),
        (4, 11),
        (4, 15),
        (5, 3),
        (5, 6),
        (6, 1),
        (7, 0x80),
        (7, 0xff),
    ] {
        let mut file = Flac::default();
        file.add_with(&[vec![3; 3]], &constant, None, |bits| {
            let mut fields = good;
            fields[index].0 = value;
            bits.put(&fields);
        });
        reject(&file.file());
    }
}

#[test]
fn metadata_and_tags_are_skipped() {
    let mut source = Source(1);
    let samples = [source.wave(100, 16, 8)];
    let layout = [Channel::default()];
    let mut file = Flac {
        total: Some(100),
        extra: vec![
            (3, vec![9; 18 * 40]),
            (1, Vec::new()),
            (6, vec![255; 70000]),
            (126, vec![1]),
        ],
        ..Flac::default()
    };
    file.add(&samples, &layout);
    check(&file, &samples, "metadata");
    let expected = read(&file.file()).unwrap();
    let joined = |head: &[u8], tail: &[u8]| [head, &file.file(), tail].concat();
    let tag = [&b"ID3"[..], &[4, 0, 0, 0, 0, 1, 5], &[0x66; 133]].concat();
    assert_eq!(read(&joined(&tag, &[])).as_ref(), Ok(&expected));
    assert_eq!(read(&joined(&[], b"anything")).as_ref(), Ok(&expected));
    file.total = None;
    for tail in [
        [&b"TAG"[..], &[7; 125]].concat(),
        [&b"APETAGEX"[..], &[7; 99]].concat(),
        vec![0],
        vec![0; 5000],
    ] {
        let bytes = [file.file(), tail].concat();
        assert_eq!(read(&bytes).as_ref(), Ok(&expected));
    }
    for tail in [
        b"anything".to_vec(),
        [&b"TAG"[..], &[7; 124]].concat(),
        [vec![0; 50], vec![1]].concat(),
    ] {
        reject(&[file.file(), tail].concat());
    }
    file.total = Some(101);
    reject_as(&file.file(), Error::Truncated);
    file.total = Some(99);
    reject(&file.file());
    for extra in [vec![(0, vec![0; 34])], vec![(127, Vec::new())]] {
        let mut file = Flac {
            extra,
            ..Flac::default()
        };
        file.add(&samples, &layout);
        reject(&file.file());
    }
    reject_as(b"fLaC", Error::Truncated);
    for size in [101, 0xffffff] {
        let bytes = [&file.file()[..42], &[3], &number(size, 3), &[1; 100]].concat();
        reject_as(&bytes, Error::Truncated);
    }
    reject(&[&b"fLaC\x84\x00\x00\x00"[..], &file.file()[42..]].concat());
    reject(&Flac::default().file());
}

#[test]
fn a_missing_frame_is_noticed() {
    for (is_by_sample, stride) in [(false, 1), (true, 40), (false, 40)] {
        let mut file = Flac::default();
        for index in 0..5 {
            file.add_with(&[vec![index; 40]], &[of(Kind::Constant)], None, |bits| {
                header(bits, 40, 0, 126 + index * stride, is_by_sample);
            });
        }
        let all: Vec<i64> = (0..5).flat_map(|i| vec![i; 40]).collect();
        check(&file, &[all], "all frames");
        for index in 1..=3 {
            let mut damaged = file.clone();
            damaged.frames.remove(index);
            reject(&damaged.file());
            damaged = file.clone();
            damaged.frames.swap(index, index + 1);
            reject(&damaged.file());
            damaged = file.clone();
            damaged.frames.insert(index, damaged.frames[index].clone());
            reject(&damaged.file());
        }
    }
}

#[test]
fn damaged_and_short_files_are_refused() {
    let mut source = Source(1);
    let mut file = Flac {
        channels: 2,
        total: Some(200),
        ..Flac::default()
    };
    for _ in 0..2 {
        let planes = [source.wave(100, 16, 8), source.wave(100, 16, 8)];
        let first = Channel {
            parts: 1,
            raw: vec![1],
            ..of(Kind::Fixed(3))
        };
        file.add_stereo(
            &split(&planes[0], &planes[1], 10),
            &[first, of(Kind::Linear(vec![5, -2], 5, 2))],
            Some(10),
        );
    }
    let bytes = file.file();
    assert!(read(&bytes).is_ok());
    for bit in 42 * 8..bytes.len() * 8 {
        let mut damaged = bytes.clone();
        damaged[bit / 8] ^= 128 >> (bit % 8);
        assert!(read(&damaged).is_err(), "bit {bit}");
    }
    for count in 0..bytes.len() {
        assert!(read(&bytes[..count]).is_err(), "{count} bytes");
    }
}

#[test]
fn impossible_subframes_are_refused() {
    let refuse = |count: usize, fields: &[(i64, usize)]| {
        let mut bits = Bits::default();
        header(&mut bits, count, 0, 0, false);
        bits.write(checksum(&bits.bytes, 0x107, 8), 8);
        bits.put(fields);
        for _ in 0..40 {
            bits.write(0x5555_5555, 32);
        }
        let file = Flac {
            frames: vec![seal(bits)],
            ..Flac::default()
        };
        assert!(read(&file.file()).is_err(), "{fields:?}");
    };
    refuse(64, &[(1, 1)]);
    for kind in [2, 7, 13, 31] {
        refuse(64, &[(kind, 7), (0, 1)]);
    }
    refuse(64, &[(1, 7), (1, 1), (1, 16)]);
    refuse(64, &[(1, 7), (1, 1), (0, 60), (1, 1)]);
    refuse(3, &[(12, 7), (0, 1)]);
    refuse(8, &[(40, 7), (0, 1)]);
    for method in [2, 3] {
        refuse(64, &[(8, 7), (0, 1), (method, 2), (0, 4), (4, 4)]);
    }
    refuse(63, &[(8, 7), (0, 1), (0, 2), (1, 4), (4, 4)]);
    refuse(64, &[(12, 7), (0, 1), (0, 64), (0, 2), (5, 4), (4, 4)]);
    refuse(
        64,
        &[
            (32, 7),
            (0, 1),
            (0, 16),
            (15, 4),
            (3, 5),
            (0, 16),
            (0, 2),
            (0, 4),
            (4, 4),
        ],
    );
    refuse(
        64,
        &[
            (32, 7),
            (0, 1),
            (0, 16),
            (4, 4),
            (31, 5),
            (0, 5),
            (0, 2),
            (0, 4),
            (4, 4),
        ],
    );
    refuse(
        64,
        &[
            (8, 7),
            (0, 1),
            (1, 2),
            (0, 4),
            (30, 5),
            (0, 40),
            (1, 1),
            (0, 30),
        ],
    );
}

#[test]
fn overflowing_predictions_stay_inside_the_scale() {
    for depth in [4usize, 16, 24] {
        for order in [0usize, 1, 4, 32] {
            let mut bits = Bits::default();
            header(&mut bits, 200, 0, 0, false);
            bits.write(checksum(&bits.bytes, 0x107, 8), 8);
            bits.write(if order < 32 { 8 + order as i64 } else { 63 }, 7);
            bits.write(0, 1);
            for index in 0..order {
                let value = if index % 2 == 0 {
                    (1i64 << (depth - 1)) - 1
                } else {
                    1i64 << (depth - 1)
                };
                bits.write(value, depth);
            }
            if order == 32 {
                bits.put(&[(14, 4), (0, 5)]);
                bits.put(&[(0x3fff, 15); 32]);
            }
            bits.put(&[(1, 2), (0, 4), (31, 5), (31, 5)]);
            for index in order..200 {
                let value = if index % 3 == 0 {
                    0x4000_0000
                } else {
                    0x3fff_ffff
                };
                bits.write(value, 31);
            }
            let file = Flac {
                frames: vec![seal(bits)],
                ..depth_file(depth)
            };
            let payload = read(&file.file()).unwrap();
            assert!(payload.samples.iter().all(|v| (-1.0..1.0).contains(v)));
        }
    }
}

#[test]
fn every_combination_of_header_fields_is_read_or_refused() {
    let counts = [
        0, 192, 576, 1152, 2304, 4608, 200, 300, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768,
    ];
    let rates = [
        44100, 88200, 176_400, 192_000, 8000, 16000, 22050, 24000, 32000, 44100, 48000, 96000,
        44000, 44100, 44100,
    ];
    let depths = [16, 8, 12, 16, 16, 20, 24, 32];
    let wide = Limits {
        min_sample_rate: 1,
        max_sample_rate: 1 << 20,
        max_channels: 8,
        ..limits(1 << 20, 10.0, 1 << 22)
    };
    for size in 0..16usize {
        for rate in 0..16usize {
            for layout in 0..16usize {
                for width in 0..8usize {
                    let is_tried =
                        size == 6 || rate == 9 && (layout == 0 || width == 4) && size < 14;
                    if !is_tried {
                        continue;
                    }
                    let channels = if layout < 8 { layout + 1 } else { 2 };
                    let count: i64 = if size == 0 { 16 } else { counts[size] };
                    let mut file = Flac {
                        rate: *rates.get(rate).unwrap_or(&44100),
                        channels,
                        block: 32768,
                        ..depth_file(depths[width])
                    };
                    file.add_with(
                        &vec![vec![1]; channels],
                        &vec![of(Kind::Constant); channels],
                        (layout > 7).then_some(layout as i64),
                        |bits| {
                            bits.put(&[
                                (0x7ffc, 15),
                                (0, 1),
                                (size as i64, 4),
                                (rate as i64, 4),
                                (layout as i64, 4),
                                (width as i64, 3),
                                (0, 1),
                                (0, 8),
                            ]);
                            if size == 6 {
                                bits.write(199, 8);
                            }
                            if size == 7 {
                                bits.write(299, 16);
                            }
                            if rate == 12 {
                                bits.write(44, 8);
                            }
                            if rate > 12 && rate < 15 {
                                bits.write(if rate == 13 { 44100 } else { 4410 }, 16);
                            }
                        },
                    );
                    let is_good = size > 0 && rate < 15 && layout < 11 && width != 3 && width != 7;
                    let found = decode_file(&file.file(), wide).ok().map(|p| shape(&p));
                    let expected = is_good.then(|| [rates[rate], channels as i64, count]);
                    assert_eq!(
                        found, expected,
                        "size {size}, rate {rate}, layout {layout}, width {width}"
                    );
                }
            }
        }
    }
}

#[test]
fn every_partition_order_follows_the_order_of_the_predictor() {
    let mut source = Source(1);
    for count in [16, 32, 96, 192] {
        for order in (0..=32).filter(|o| *o <= count) {
            for parts in 0..=8 {
                for raw in [vec![], vec![0], vec![1]] {
                    let mut file = Flac::default();
                    let samples = [source.wave(count, 16, 8)];
                    let kind = if order < 5 {
                        Kind::Fixed(order)
                    } else {
                        let weights = (0..order).map(|i| if i == 0 { 7 } else { 0 });
                        Kind::Linear(weights.collect(), 4, 3)
                    };
                    let layout = Channel {
                        parts,
                        raw: raw.clone(),
                        ..of(kind)
                    };
                    file.add(&samples, &[layout]);
                    if count % (1 << parts) == 0 && count >> parts >= order {
                        let name = format!("{count}, order {order}, parts {parts}, raw {raw:?}");
                        check(&file, &samples, &name);
                    } else {
                        reject(&file.file());
                    }
                }
            }
        }
    }
}

#[test]
fn limits_are_checked_before_the_memory_is_taken() {
    let mut file = Flac {
        channels: 2,
        block: 65535,
        total: Some((1 << 36) - 1),
        ..Flac::default()
    };
    reject_as(&file.file(), Error::LimitExceeded);
    file.total = None;
    let pair = [of(Kind::Constant), of(Kind::Constant)];
    for index in 0..60 {
        file.add_with(&[vec![1], vec![2]], &pair, None, |bits| {
            header(bits, 65535, 1, index, false);
        });
    }
    assert!(file.file().len() < 1200);
    reject_as(&file.file(), Error::LimitExceeded);
    assert_eq!(
        decode_file(&file.file(), Limits::STANDARD).unwrap().frames,
        60 * 65535
    );
    file.frames.truncate(1);
    reject_with(
        &file.file(),
        Error::LimitExceeded,
        limits(2000, 60.0, 65535 * 8 + 15),
    );
    assert!(decode_file(&file.file(), limits(2000, 60.0, 65535 * 8 + 16)).is_ok());
    reject_with(
        &file.file(),
        Error::LimitExceeded,
        limits(20, 60.0, 1 << 20),
    );
    file.block = 4096;
    reject(&file.file());
    for (rate, channels, depth) in [
        (7999, 1, 16),
        (48001, 1, 16),
        (0, 1, 16),
        (44100, 3, 16),
        (44100, 8, 16),
        (44100, 1, 3),
        (44100, 1, 25),
        (44100, 1, 32),
    ] {
        let mut file = Flac {
            rate,
            channels,
            ..depth_file(depth)
        };
        file.add(
            &vec![vec![1, 1]; channels],
            &vec![of(Kind::Constant); channels],
        );
        reject(&file.file());
    }
}
