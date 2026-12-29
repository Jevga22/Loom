use crate::{Error, Limits, Payload};
use std::ops::Range;

pub(crate) trait Reader: Send + Sync {
    fn fill(&self, input: &[u8], samples: &mut [f32]) -> Option<()>;
    fn whole(&self, input: &[u8]) -> Result<Payload, Error>;
    fn is_plain(&self) -> bool {
        false
    }
}

enum Source {
    Read(Payload),
    Later(Box<dyn Reader>),
}

pub struct Sound {
    rate: i64,
    channels: usize,
    frames: usize,
    source: Source,
}

impl Sound {
    pub(crate) fn new(
        rate: i64,
        channels: usize,
        frames: usize,
        reader: impl Reader + 'static,
    ) -> Self {
        let source = Source::Later(Box::new(reader));
        Self {
            rate,
            channels,
            frames,
            source,
        }
    }

    pub(crate) fn ready(payload: Payload) -> Self {
        Self {
            rate: payload.rate,
            channels: payload.channels as usize,
            frames: payload.frames as usize,
            source: Source::Read(payload),
        }
    }

    pub fn rate(&self) -> i64 {
        self.rate
    }
    pub fn channels(&self) -> usize {
        self.channels
    }
    pub fn frames(&self) -> usize {
        self.frames
    }

    pub fn read(&self, input: &[u8], samples: &mut [f32]) -> Result<usize, Error> {
        if Some(samples.len()) != self.frames.checked_mul(self.channels) {
            return Err(Error::BadFormat);
        }
        let again;
        let sound = match &self.source {
            Source::Read(sound) => sound,
            Source::Later(reader) => {
                if reader.fill(input, samples).is_some() {
                    return Ok(self.frames);
                }
                again = reader.whole(input)?;
                &again
            }
        };
        let samples = samples.get_mut(..sound.samples.len());
        samples
            .ok_or(Error::BadFormat)?
            .copy_from_slice(&sound.samples);
        Ok(sound.frames as usize)
    }

    pub(crate) fn checked_payload(self, input: &[u8], limits: Limits) -> Result<Payload, Error> {
        let payload = self.payload(input)?;
        payload.validate_layout(limits)?;
        Ok(payload)
    }

    pub(crate) fn payload(self, input: &[u8]) -> Result<Payload, Error> {
        let reader = match self.source {
            Source::Read(sound) => return Ok(sound),
            Source::Later(reader) => reader,
        };
        if !reader.is_plain()
            && let Some(mut samples) = silence(self.frames, self.channels)
            && reader.fill(input, &mut samples).is_some()
        {
            return Ok(Payload {
                rate: self.rate,
                channels: self.channels as i64,
                frames: self.frames as i64,
                samples,
            });
        }
        reader.whole(input)
    }
}

fn silence(frames: usize, channels: usize) -> Option<Vec<f32>> {
    let count = frames.checked_mul(channels)?;
    let mut samples = Vec::new();
    samples.try_reserve_exact(count).ok()?;
    samples.resize(count, 0.0);
    Some(samples)
}

pub(crate) fn place(input: &[u8], part: &[u8]) -> Result<Range<usize>, Error> {
    let start = part.as_ptr().addr().wrapping_sub(input.as_ptr().addr());
    let place = start..start.saturating_add(part.len());
    match input.get(place.clone()) {
        Some(found) if std::ptr::eq(found, part) => Ok(place),
        _ => Err(Error::BadFormat),
    }
}

pub(crate) fn slices<'a>(input: &'a [u8], places: &[Range<usize>]) -> Option<Vec<&'a [u8]>> {
    places
        .iter()
        .map(|place| input.get(place.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Error, Limits, Payload, Sound};

    #[test]
    fn decoded_audio_checks_the_actual_layout_before_the_budget() {
        let limits = Limits {
            max_seconds: 2.0 / 8000.0,
            max_payload_bytes: 32,
            ..Limits::STANDARD
        };
        let decode = |rate, channels, frames, count, limits| {
            Sound::ready(Payload {
                rate,
                channels,
                frames,
                samples: vec![0.25; count],
            })
            .checked_payload(&[], limits)
        };
        let exact = decode(8000, 2, 2, 4, limits).expect("exact frame and byte limits");
        assert_eq!(exact.samples, [0.25; 4]);
        for (rate, channels, frames, count) in [
            (7999, 2, 2, 4),
            (48001, 2, 2, 4),
            (8000, 0, 2, 0),
            (8000, 3, 2, 6),
            (8000, 2, 0, 0),
            (8000, 2, 2, 3),
            (8000, 2, 2, 6),
            (8000, 2, i64::MAX, 1),
        ] {
            assert_eq!(
                decode(rate, channels, frames, count, limits),
                Err(Error::BadFormat)
            );
        }
        for limits in [
            Limits {
                max_payload_bytes: 31,
                ..limits
            },
            Limits {
                max_payload_bytes: 15,
                ..limits
            },
            Limits {
                max_seconds: 1.0 / 8000.0,
                ..limits
            },
        ] {
            assert_eq!(decode(8000, 2, 2, 4, limits), Err(Error::LimitExceeded));
        }
    }
}
