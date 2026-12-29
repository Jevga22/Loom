use crate::{
    ContentPose,
    counter_roll::{LEAST_SCALE, RISE},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RollingDigit {
    pub byte: usize,
    pub steps: u32,
}

impl RollingDigit {
    pub const LIMIT: usize = 32;

    pub fn advance(before: &mut i64, value: i64, turns: i64) -> i64 {
        *before = before.saturating_mul(10).saturating_add(value).min(1_000_000);
        value.saturating_add(turns.min(*before / 10).saturating_mul(10))
    }

    pub fn visit(
        text: &str,
        is_picture: impl Fn(usize, usize) -> bool,
        turns: i64,
        mut take: impl FnMut(usize, usize, u8, i64) -> bool,
    ) -> Option<usize> {
        let (mut byte, mut unit, mut before) = (0, 0, 0i64);
        for character in loom_strings::characters(text) {
            if let &[code @ b'0'..=b'9'] = character.as_bytes()
                && !is_picture(byte, unit)
            {
                let value = code - b'0';
                let steps = Self::advance(&mut before, i64::from(value), turns);
                if !take(byte, unit, value, steps) {
                    return None;
                }
            }
            byte += character.len();
            unit += if character.len() == 1 { 1 } else { character.encode_utf16().count() };
        }
        Some(unit)
    }

    pub fn all(text: &str, is_picture: impl Fn(usize) -> bool, turns: u32) -> Option<Vec<RollingDigit>> {
        let mut found = Vec::new();
        Self::visit(
            text,
            |byte, _| is_picture(byte),
            turns.into(),
            |byte, _, _, steps| {
                if found.len() == Self::LIMIT {
                    return false;
                }
                found.push(Self { byte, steps: steps as u32 });
                true
            },
        )?;
        (!found.is_empty()).then_some(found)
    }

    pub fn visible(steps: usize, progress: f64) -> (usize, usize) {
        let position = progress * steps as f64;
        let bound = |at: f64| (at as usize).min(steps);
        (bound(position.floor()), bound(position.ceil()))
    }

    pub fn samples(duration: f64) -> usize {
        if duration.is_finite() { (duration * 120.).ceil().clamp(2., 1200.) as usize } else { 2 }
    }

    pub fn shown(self, progress: f64) -> impl Iterator<Item = (u32, ContentPose)> {
        let position = progress * f64::from(self.steps);
        let (first, last) = Self::visible(self.steps as usize, progress);
        (first as u32..=last as u32).filter_map(move |step| {
            let pose = Self::pose(step, position);
            (pose.opacity > 0.).then_some((step % 10, pose))
        })
    }

    pub fn pose(step: u32, position: f64) -> ContentPose {
        Self::morph(f64::from(step) - position, 1.)
    }

    pub fn morph(distance: f64, height: f64) -> ContentPose {
        let amount = distance.abs().min(1.);
        ContentPose {
            offset: distance.clamp(-1., 1.) * height * RISE,
            scale: 1. - (1. - LEAST_SCALE) * amount,
            opacity: f64::from((1. - amount) as f32),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, turns: u32) -> Vec<(usize, u32)> {
        let digits = RollingDigit::all(text, |_| false, turns).unwrap_or_default();
        digits.iter().map(|digit| (digit.byte, digit.steps)).collect()
    }

    #[test]
    fn only_separate_digits_roll_and_later_ones_turn_more_often() {
        assert_eq!(found("$1,2", 0), [(1, 1), (3, 2)]);
        assert_eq!(found("👋 7", 2), [(5, 7)]);
        assert_eq!(found("1\u{fe0f}\u{20e3}3", 2), [(7, 3)]);
        assert_eq!(found("٣ x", 2), []);
        assert_eq!(found("1234", 2), [(0, 1), (1, 12), (2, 23), (3, 24)]);
        assert_eq!(found("0.05", 2), [(0, 0), (2, 0), (3, 5)]);
        assert_eq!(found(&"7".repeat(32), 5).len(), 32);
        assert_eq!(found(&"7".repeat(33), 5), []);
        let digits = RollingDigit::all("45", |byte| byte == 0, 2).unwrap();
        assert_eq!(digits, [RollingDigit { byte: 1, steps: 5 }]);
    }

    #[test]
    fn a_digit_shows_the_two_steps_around_its_position() {
        let digit = RollingDigit { byte: 0, steps: 13 };
        let shown = |progress| digit.shown(progress).collect::<Vec<_>>();
        assert_eq!(shown(0.), [(0, ContentPose::REST)]);
        assert_eq!(shown(1.), [(3, ContentPose::REST)]);
        let [(old, leaving), (new, coming)] = shown(0.5)[..] else { panic!("two steps") };
        assert_eq!((old, new), (6, 7));
        assert_eq!((leaving.offset, coming.offset), (-0.3, 0.3));
        assert_eq!((leaving.scale, leaving.opacity), (0.65, 0.5));
        assert_eq!((coming.scale, coming.opacity), (0.65, 0.5));
        assert_eq!(shown(1.2), []);
    }
}
