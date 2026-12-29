use super::Words;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    Finite,
    Within(f32),
    Indices(usize),
    Joints(usize),
    Shares,
    Times(f32),
    Rotations,
}

impl Rule {
    pub fn holds(self, bytes: &[u8]) -> bool {
        let words = Words::from_little_endian_words(bytes.as_chunks().0);
        match self {
            Self::Finite => magnitude(words) < f32::INFINITY.to_bits(),
            Self::Within(bound) => {
                if bound >= 0.0 {
                    magnitude(words) <= bound.abs().to_bits()
                } else {
                    words.0.is_empty()
                }
            }
            Self::Indices(count) => words.integers().max().is_some_and(|i| (i as usize) < count),
            Self::Joints(count) => bytes
                .as_chunks()
                .0
                .iter()
                .map(|i| u16::from_le_bytes(*i))
                .max()
                .is_none_or(|i| usize::from(i) < count),
            Self::Shares => words.0.as_chunks::<4>().0.iter().all(|q| {
                let values = q.map(f32::from_le_bytes);
                values.iter().all(|v| (0.0..=1.01).contains(v))
                    && (values.into_iter().sum::<f32>() - 1.0).abs() <= 0.02
            }),
            Self::Times(duration) => {
                let mut previous = 0.0;
                words.floats().all(|t| {
                    let valid = previous <= t && t <= duration + 0.01;
                    previous = t;
                    valid
                })
            }
            Self::Rotations => words.0.chunks_exact(4).all(quaternion),
        }
    }
}

fn magnitude(words: Words<'_>) -> u32 {
    words.integers().map(|n| n & 0x7fff_ffff).max().unwrap_or(0)
}

pub(super) fn quaternion(words: &[[u8; 4]]) -> bool {
    let [x, y, z, w] = words else { return false };
    let [x, y, z, w] = [x, y, z, w].map(|b| f32::from_le_bytes(*b));
    let squares = [x * x, y * y, z * z, w * w];
    #[cfg(target_vendor = "apple")]
    let squared = (squares[0] + squares[2]) + (squares[1] + squares[3]);
    #[cfg(not(target_vendor = "apple"))]
    let squared = squares.into_iter().sum::<f32>();
    (0.96..=1.04).contains(&squared)
}
