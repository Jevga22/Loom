use crate::support::{decode_with, limits};
use loom_audio_payload::{Error, Limits, Pcm, decode_wave};

fn chunk(name: &str, body: &[u8]) -> Vec<u8> {
    let mut result = [name.as_bytes(), &(body.len() as u32).to_le_bytes(), body].concat();
    if !body.len().is_multiple_of(2) {
        result.push(0);
    }
    result
}

fn wave(chunks: &[&[u8]]) -> Vec<u8> {
    let chunks = chunks.concat();
    let size = (chunks.len() as u32 + 4).to_le_bytes();
    [&b"RIFF"[..], &size, b"WAVE", &chunks].concat()
}

fn format(bits: u16, channels: u16, tag: u16, precision: Option<u16>, mask: u32) -> Vec<u8> {
    let stride = channels * (bits / 8);
    let code: u16 = if precision.is_none() { tag } else { 0xfffe };
    let mut body = [code.to_le_bytes(), channels.to_le_bytes()].concat();
    body.extend(8000u32.to_le_bytes());
    body.extend((u32::from(stride) * 8000).to_le_bytes());
    body.extend(stride.to_le_bytes());
    body.extend(bits.to_le_bytes());
    if let Some(precision) = precision {
        body.extend(22u16.to_le_bytes());
        body.extend(precision.to_le_bytes());
        body.extend(mask.to_le_bytes());
        body.extend(tag.to_le_bytes());
        body.extend([0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
    } else if tag == 3 {
        body.extend([0, 0]);
    }
    chunk("fmt ", &body)
}

fn plain(bits: u16) -> Vec<u8> {
    format(bits, 1, 1, None, 0)
}

fn float(bits: u16) -> Vec<u8> {
    format(bits, 1, 3, None, 0)
}

fn extended(bits: u16, channels: u16, precision: u16, mask: u32) -> Vec<u8> {
    format(bits, channels, 1, Some(precision), mask)
}

fn samples(file: &[u8], limits: Limits) -> Vec<f32> {
    decode_wave(file, limits).unwrap().samples
}

#[track_caller]
fn reject_with(file: &[u8], expected: Error, limits: Limits) {
    assert_eq!(decode_wave(file, limits).map(|p| p.frames), Err(expected));
}

#[track_caller]
fn reject_as(file: &[u8], expected: Error) {
    reject_with(file, expected, Limits::UNTRUSTED);
}

#[track_caller]
fn reject(file: &[u8]) {
    reject_as(file, Error::BadFormat);
}

#[test]
fn integer_endpoints_and_sign_extension() {
    let vectors: [(u16, &[u8], [f32; 3]); 4] = [
        (8, &[0, 128, 255], [-1.0, 0.0, 127.0 / 128.0]),
        (
            16,
            &[0, 128, 255, 255, 255, 127],
            [-1.0, -1.0 / 32768.0, 32767.0 / 32768.0],
        ),
        (
            24,
            &[0, 0, 128, 255, 255, 255, 255, 255, 127],
            [-1.0, -1.0 / 8388608.0, 8388607.0 / 8388608.0],
        ),
        (
            32,
            &[0, 0, 0, 128, 255, 255, 255, 255, 255, 255, 255, 127],
            [-1.0, -1.0 / 2147483648.0, 1.0],
        ),
    ];
    for (bits, data, expected) in vectors {
        let input = wave(&[&plain(bits), &chunk("data", data)]);
        assert_eq!(samples(&input, Limits::UNTRUSTED), expected);
    }
}

#[test]
fn sliced_stereo_with_ancillary_chunks_round_trips_through_pcm() {
    let junk = chunk("JUNK", &[1, 2, 3]);
    let body = chunk("data", &[0, 128, 64, 192, 255, 1]);
    let fmt = format(8, 2, 1, None, 0);
    let file = wave(&[&junk, &fmt, &junk, &body, &chunk("LIST", &[])]);
    let framed = [&[1, 2, 3][..], &file].concat();
    let input = &framed[3..];
    let payload = decode_wave(input, Limits::PLUGIN).unwrap();
    assert_eq!(
        (payload.rate, payload.frames, payload.channels),
        (8000, 3, 2)
    );
    assert_eq!(
        payload.samples,
        [-1.0, -0.5, 127.0 / 128.0, 0.0, 0.5, -127.0 / 128.0]
    );
    let encoded = payload.encode().unwrap();
    let pcm = Pcm::parse(&encoded, Limits::PLUGIN).unwrap();
    let mut output = [2.0; 4];
    pcm.read(1, 1, &mut output[1..3]);
    assert_eq!(output, [2.0, 0.5, -127.0 / 128.0, 2.0]);
    assert!(Pcm::parse(input, Limits::PLUGIN).is_err());
}

#[test]
fn extensible_left_aligned_pcm_and_channel_masks() {
    let fmt = extended(24, 2, 20, 3);
    let input = wave(&[&fmt, &chunk("data", &[16, 0, 0, 240, 255, 255])]);
    assert_eq!(
        samples(&input, Limits::PLUGIN),
        [1.0 / 524288.0, -1.0 / 524288.0]
    );
    let low = wave(&[&fmt, &chunk("data", &[1, 0, 0, 0, 0, 0])]);
    reject_as(&low, Error::BadSamples);
    for bad in [
        extended(24, 1, 0, 0),
        extended(24, 1, 25, 0),
        extended(24, 1, 24, 3),
        extended(24, 2, 24, 12),
        format(32, 1, 3, Some(24), 0),
    ] {
        reject(&wave(&[&bad, &chunk("data", &[0; 12])]));
    }
    for index in [24, 34, 47] {
        let mut malformed = fmt.clone();
        malformed[index] ^= 1;
        reject(&wave(&[&malformed, &chunk("data", &[0; 6])]));
    }
}

#[test]
fn every_sample_of_every_format_is_read_and_checked() {
    for (tag, bits, precision) in [
        (1, 8, 6),
        (1, 16, 12),
        (1, 24, 20),
        (1, 32, 24),
        (3, 32, 32),
        (3, 64, 64),
    ] {
        for channels in 1..=2usize {
            let expected: Vec<f32> = (0..channels as i32 * 9)
                .map(|i| (i - 8) as f32 / 32.0)
                .collect();
            let width = usize::from(bits / 8);
            let mut body = Vec::new();
            for index in 0..expected.len() {
                let value = expected[index % channels * 9 + index / channels];
                if tag == 1 {
                    let whole = ((value * 2_147_483_648.0) as i32).to_le_bytes();
                    body.extend(&whole[4 - width..]);
                    if bits == 8 {
                        body[index] ^= 0x80;
                    }
                } else if bits == 32 {
                    body.extend(value.to_bits().to_le_bytes());
                } else {
                    body.extend(f64::from(value).to_bits().to_le_bytes());
                }
            }
            let fmt = format(bits, channels as u16, tag, Some(precision), 0);
            let input = wave(&[&fmt, &chunk("data", &body)]);
            assert_eq!(samples(&input, Limits::PLUGIN), expected);
            for index in 0..expected.len() {
                let mut bad = body.clone();
                if tag == 1 {
                    bad[index * width] ^= 1;
                } else {
                    bad[index * width + width - 1] = 0x7f;
                }
                reject_as(&wave(&[&fmt, &chunk("data", &bad)]), Error::BadSamples);
            }
        }
    }
}

#[test]
fn float_headroom_and_rejection_before_narrowing() {
    for fmt in [float(32), format(32, 1, 3, Some(32), 4)] {
        let body = [(-4.0f32).to_le_bytes(), 1.5f32.to_le_bytes()].concat();
        let fact = chunk("fact", &2u32.to_le_bytes());
        let input = wave(&[&fmt, &fact, &chunk("data", &body)]);
        assert_eq!(samples(&input, Limits::PLUGIN), [-4.0, 1.5]);
        for value in [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            4.0f32.next_up(),
            (-4.0f32).next_down(),
        ] {
            let bad = wave(&[&fmt, &chunk("data", &value.to_le_bytes())]);
            reject_as(&bad, Error::BadSamples);
        }
    }
    let fmt = float(64);
    let pi = std::f64::consts::PI;
    let input = wave(&[&fmt, &chunk("data", &pi.to_le_bytes())]);
    assert_eq!(samples(&input, Limits::PLUGIN), [pi as f32]);
    for value in [
        f64::NAN,
        f64::INFINITY,
        4.0f64.next_up(),
        (-4.0f64).next_down(),
    ] {
        let bad = wave(&[&fmt, &chunk("data", &value.to_le_bytes())]);
        reject_as(&bad, Error::BadSamples);
    }
}

#[test]
fn truncation_chunk_boundaries_and_ambiguity() {
    let fmt = plain(8);
    let body = chunk("data", &[128]);
    let file = wave(&[&fmt, &body]);
    for end in 0..file.len() {
        reject_as(&file[..end], Error::Truncated);
    }
    reject_as(&[&file[..], &[0]].concat(), Error::TrailingBytes);
    reject_as(&[0; 12], Error::BadMagic);
    reject_as(&wave(&[&fmt, &body[..body.len() - 1]]), Error::Truncated);
    reject_as(&wave(&[&fmt, &body, &[0]]), Error::Truncated);
    let endless = [&b"JUNK"[..], &u32::MAX.to_le_bytes()].concat();
    reject_as(&wave(&[&fmt, &body, &endless]), Error::Truncated);
    let empty = chunk("data", &[]);
    let odd = [format(16, 2, 1, None, 0), chunk("data", &[0, 1])].concat();
    let bare = [chunk("fmt ", &[]), body.clone()].concat();
    for chunks in [
        vec![&fmt[..]],
        vec![&body],
        vec![&body, &fmt],
        vec![&fmt, &fmt, &body],
        vec![&fmt, &body, &body],
        vec![&fmt, &empty],
        vec![&odd],
        vec![&bare],
    ] {
        reject(&wave(&chunks));
    }
}

#[test]
fn truncated_extensions_cannot_read_into_following_chunk() {
    let body = chunk("data", &[0; 4]);
    let whole = format(32, 1, 3, Some(32), 0);
    let fields = &whole[8..];
    for count in 0..fields.len() {
        reject(&wave(&[&chunk("fmt ", &fields[..count]), &body]));
    }
    let mut malformed = float(32);
    malformed[24] = 2;
    reject(&wave(&[&malformed, &body]));
}

#[test]
fn invalid_format_fields_and_unsupported_codecs() {
    let body = chunk("data", &[0; 8]);
    for index in [8, 10, 12, 16, 20, 22] {
        let mut fmt = plain(16);
        fmt[index] = 0xff;
        reject(&wave(&[&fmt, &body]));
    }
    for fmt in [
        float(16),
        format(8, 1, 7, None, 0),
        plain(64),
        plain(12),
        format(16, 0, 1, None, 0),
        format(16, 3, 1, None, 0),
        format(16, 1, 0xfffe, None, 0),
        format(16, 1, 7, Some(16), 0),
    ] {
        reject(&wave(&[&fmt, &body]));
    }
}

#[test]
fn exact_budgets_include_header_and_expanded_samples() {
    let input = wave(&[&format(8, 2, 1, None, 0), &chunk("data", &[128; 16])]);
    let exact = limits(input.len(), 0.001, 80);
    assert_eq!(decode_with(&input, exact).encode().unwrap().len(), 80);
    let mut changed = exact;
    changed.max_file_bytes -= 1;
    reject_with(&input, Error::LimitExceeded, changed);
    changed = exact;
    changed.max_seconds = 0.00099;
    reject_with(&input, Error::LimitExceeded, changed);
    for budget in [79, 16, i64::MIN] {
        changed = exact;
        changed.max_payload_bytes = budget;
        reject_with(&input, Error::LimitExceeded, changed);
    }
    changed = exact;
    changed.max_channels = 1;
    reject_with(&input, Error::BadFormat, changed);
    changed = exact;
    changed.min_sample_rate = 8001;
    reject_with(&input, Error::BadFormat, changed);
}
