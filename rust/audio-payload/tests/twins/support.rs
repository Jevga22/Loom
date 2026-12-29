use loom_audio_payload::{Error, Limits, Payload, decode_file};

pub fn limits(max_file_bytes: usize, max_seconds: f64, max_payload_bytes: i64) -> Limits {
    Limits {
        max_file_bytes: max_file_bytes as i64,
        max_seconds,
        max_payload_bytes,
        ..Limits::STANDARD
    }
}

pub fn decode_with(file: &[u8], limits: Limits) -> Payload {
    let payload = decode_file(file, limits).unwrap();
    assert_eq!(payload.validate(limits), Ok(()));
    payload
}

pub fn decode(file: &[u8]) -> Payload {
    decode_with(file, Limits::PLUGIN)
}

#[track_caller]
pub fn reject_with(file: &[u8], expected: Error, limits: Limits) {
    assert_eq!(decode_file(file, limits).map(|p| p.frames), Err(expected));
}

#[track_caller]
pub fn reject(file: &[u8], expected: Error) {
    reject_with(file, expected, Limits::PLUGIN);
}

pub fn shape(payload: &Payload) -> [i64; 3] {
    [payload.rate, payload.channels, payload.frames]
}

pub fn frames(payload: &Payload) -> usize {
    payload.frames as usize
}

#[track_caller]
pub fn assert_near(value: f32, expected: f32, accuracy: f32) {
    assert!(
        (value - expected).abs() <= accuracy,
        "{value} is not {expected}"
    );
}

pub fn xorshift(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

pub fn step(state: &mut u32) {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
}

pub fn number(value: i64, width: usize) -> Vec<u8> {
    (0..width)
        .map(|i| (value >> ((width - 1 - i) * 8).min(63)) as u8)
        .collect()
}
