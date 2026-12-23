use loom_media::{SOUND_RATE, decode_sound};
use std::fs;

fn crossings(samples: &[f32]) -> usize {
    let side: Vec<_> = samples.iter().step_by(2).collect();
    side.windows(2).filter(|pair| *pair[0] < 0. && *pair[1] >= 0.).count()
}

#[test]
fn compressed_sounds_decode_to_the_same_tone() {
    for name in ["tone.ogg", "tone.opus", "tone.mp3", "tone.m4a", "tone.flac", "tone.caf", "tone.aiff"] {
        let samples = decode_sound(&fs::read(format!("fixtures/{name}")).unwrap()).expect(name);
        let seconds = samples.len() as f64 / 2. / f64::from(SOUND_RATE);
        assert!((0.19..0.3).contains(&seconds), "{name} {seconds}");
        let pitch = crossings(&samples) as f64 / seconds;
        assert!((850.0..1100.0).contains(&pitch), "{name} {pitch}");
        let peak = samples.iter().fold(0f32, |peak, sample| peak.max(sample.abs()));
        assert!((0.3..0.8).contains(&peak), "{name} {peak}");
        assert!(samples.chunks_exact(2).all(|sides| sides[0] == sides[1]), "{name}");
    }
}

#[test]
fn a_video_without_sound_is_no_sound() {
    assert!(decode_sound(&fs::read("fixtures/sample.mp4").unwrap()).is_none());
}
