use crate::gradient::{Stop, interpolate};
use std::f32::consts::TAU;

pub(crate) struct Packet<'a>(pub &'a [u8]);

impl Packet<'_> {
    pub fn word(&mut self) -> Option<u32> {
        let (bytes, tail) = self.0.split_first_chunk()?;
        self.0 = tail;
        Some(u32::from_le_bytes(*bytes))
    }

    pub fn scalar(&mut self) -> Option<f32> {
        let value = f32::from_bits(self.word()?);
        value.is_finite().then_some(value)
    }
}

fn sample(stops: &[Stop], t: f32) -> [u8; 4] {
    let [r, g, b, a] = interpolate(stops, t);
    let premul = |channel: f32| (channel * (a / 255.)).round() as u8;
    [premul(r), premul(g), premul(b), a.round() as u8]
}

pub(crate) const MAX_PIXELS: usize = 16_777_216;

pub(crate) fn gradient(kind: u32, payload: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let pixels = width.checked_mul(height)?;
    if !(1..=MAX_PIXELS).contains(&(pixels as usize)) || !matches!(kind, 4 | 64 | 65) {
        return None;
    }
    let mut input = Packet(payload.get(32..)?);
    let (sx, sy) = (input.scalar()?, input.scalar()?);
    let (dx, dy) = (input.scalar()? - sx, input.scalar()? - sy);
    let count = input.word()? as usize;
    if !(2..=4096).contains(&count) || input.0.len() != count * 8 {
        return None;
    }
    let mut stops = Vec::with_capacity(count);
    let mut previous = 0.;
    for _ in 0..count {
        let location = input.scalar()?;
        if !(previous..=1.).contains(&location) {
            return None;
        }
        previous = location;
        stops.push(Stop {
            location,
            color: input.word()?.to_be_bytes().map(f32::from),
        });
    }

    let length_sq = dx * dx + dy * dy;
    let angle = dy.atan2(dx);
    let mut out = Vec::with_capacity(pixels as usize * 4);
    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32 - sy;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32 - sx;
            let t = match kind {
                4 if length_sq > 0. => (u * dx + v * dy) / length_sq,
                64 if dx != 0. && dy != 0. => (u / dx).hypot(v / dy),
                65 => (v.atan2(u) - angle).rem_euclid(TAU) / TAU,
                _ => 0.,
            };
            let [r, g, b, a] = sample(&stops, t);
            out.extend_from_slice(&[b, g, r, a]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_stops_and_alpha() {
        let stop = |location, color: u32| Stop {
            location,
            color: color.to_be_bytes().map(f32::from),
        };
        let stops = [
            stop(0.2, 0xff0000ff),
            stop(0.5, 0x0000ff00),
            stop(0.5, 0xffffff80),
        ];
        assert_eq!(sample(&stops, 0.), [255, 0, 0, 255]);
        assert_eq!(sample(&stops, 0.35), [64, 0, 64, 128]);
        assert_eq!(sample(&stops, 0.5), [128; 4]);
        assert_eq!(sample(&stops, 1.), [128; 4]);
    }

    #[test]
    fn reject_invalid_gradients() {
        assert!(gradient(64, &[0; 32], 8, 8).is_none());
        assert!(gradient(65, &[0; 68], u32::MAX, 2).is_none());
        let mut data = [0; 68];
        data[48] = 2;
        data[52..56].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(gradient(4, &data, 1, 1).is_none());
    }
}
