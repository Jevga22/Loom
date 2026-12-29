use std::collections::HashSet;

use super::{
    Error, Reader, Rule, SignedLimits, Words, consume, exceeds, rules::quaternion, valid_index,
};
use Error::{LimitExceeded, Malformed};

#[derive(Debug)]
pub struct Joint<'a> {
    pub name: &'a str,
    pub parent: i32,
    pub transform: Words<'a>,
}

#[derive(Debug)]
pub struct Track<'a> {
    pub joint: u32,
    pub times: Words<'a>,
    pub translations: Words<'a>,
    pub rotations: Words<'a>,
    pub scales: Words<'a>,
}

#[derive(Debug)]
pub struct Event<'a> {
    pub time: f32,
    pub name: &'a str,
}

#[derive(Debug)]
pub struct Clip<'a> {
    pub name: &'a str,
    pub duration: f32,
    pub tracks: Vec<Track<'a>>,
    pub events: Vec<Event<'a>>,
}

#[cfg(target_vendor = "apple")]
pub use loom_strings::canonical as clip_key;

#[cfg(not(target_vendor = "apple"))]
pub fn clip_key(name: &str) -> std::borrow::Cow<'_, str> {
    use loom_strings::canonical;
    use std::borrow::Cow;

    if name.is_ascii() {
        return Cow::Borrowed(name);
    }
    let added_in_unicode_17 = |c: char| {
        matches!(u32::from(c),
        0x1acf..=0x1add | 0x1ae0..=0x1aeb | 0x10efa..=0x10efb
        | 0x1e6e3 | 0x1e6e6 | 0x1e6ee..=0x1e6ef | 0x1e6f5)
    };
    let mut marks = name.match_indices(added_in_unicode_17).peekable();
    if marks.peek().is_none() {
        return canonical(name);
    }
    let mut key = String::with_capacity(name.len());
    let mut start = 0;
    for (offset, mark) in marks {
        key.push_str(&canonical(&name[start..offset]));
        key.push_str(mark);
        start = offset + mark.len();
    }
    key.push_str(&canonical(&name[start..]));
    Cow::Owned(key)
}

#[test]
fn clip_keys_follow_the_swift_unicode_version() {
    assert_eq!(clip_key("e\u{301}\u{1acf}A\u{30a}"), clip_key("é\u{1acf}Å"));
    assert_eq!(
        clip_key("z\u{1acf}\u{334}") == clip_key("z\u{334}\u{1acf}"),
        cfg!(target_vendor = "apple")
    );
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.bytes().any(|b| b < 32 || matches!(b, 47 | 92 | 127))
}

pub(super) fn valid_times(times: Words<'_>, duration: f32) -> bool {
    times.holds(Rule::Times(duration))
}

pub(super) fn joints<'a>(
    reader: &mut Reader<'a>,
    count: usize,
    limits: SignedLimits,
    valid: &mut bool,
) -> Result<Vec<Joint<'a>>, Error> {
    let mut joints = Vec::with_capacity(count);
    for _ in 0..count {
        let name = reader.name(limits)?;
        let parent = reader.word()? as i32;
        if !valid_index(parent, count) {
            return Err(Malformed);
        }
        let transform = reader.row(26)?;
        *valid &= valid_name(name) && transform.finite() && quaternion(&transform.0[3..7]);
        joints.push(Joint {
            name,
            parent,
            transform,
        });
    }
    let mut visit = vec![0u8; count];
    for start in 0..count {
        if visit[start] != 0 {
            continue;
        }
        let mut node = start;
        while visit[node] == 0 {
            visit[node] = 1;
            let Ok(parent) = usize::try_from(joints[node].parent) else {
                break;
            };
            if visit[parent] == 1 {
                *valid = false;
                break;
            }
            node = parent;
        }
        node = start;
        while visit[node] == 1 {
            visit[node] = 2;
            let Ok(parent) = usize::try_from(joints[node].parent) else {
                break;
            };
            node = parent;
        }
    }
    Ok(joints)
}

pub(super) fn clips<'a>(
    reader: &mut Reader<'a>,
    count: usize,
    joints: usize,
    mut limits: SignedLimits,
    valid: &mut bool,
) -> Result<Vec<Clip<'a>>, Error> {
    let mut clips = Vec::with_capacity(count);
    let mut names = HashSet::new();
    for _ in 0..count {
        let name = reader.name(limits)?;
        let duration = f32::from_bits(reader.word()?);
        if !(0.0..=limits.duration).contains(&duration) {
            return Err(Malformed);
        }
        let track_count = reader.word()? as usize;
        let event_count = reader.word()? as usize;
        if track_count > joints || exceeds(event_count, limits.events) {
            return Err(LimitExceeded);
        }
        reader.check_size(&[(track_count, 16), (event_count, 9)])?;
        *valid &= valid_name(name) && names.insert(clip_key(name));
        let mut tracks = Vec::with_capacity(track_count);
        let mut seen = vec![false; joints];
        for _ in 0..track_count {
            let joint = reader.word()?;
            let keys = reader.word()? as usize;
            let flags = reader.word()?;
            if joint as usize >= joints || flags == 0 || flags > 7 || keys == 0 {
                return Err(Malformed);
            }
            if exceeds(keys, limits.keys_per_track) {
                return Err(LimitExceeded);
            }
            consume(&mut limits.total_keys, keys)?;
            let stride = |flag, size| if flags & flag != 0 { size } else { 0 };
            let t = stride(1, 12);
            let r = stride(2, 16);
            let s = stride(4, 12);
            reader.check_size(&[(keys, 4 + t + r + s)])?;
            let times = reader.words(keys, 4)?;
            let translations = reader.words(keys, t)?;
            let rotations = reader.words(keys, r)?;
            let scales = reader.words(keys, s)?;
            *valid &= !std::mem::replace(&mut seen[joint as usize], true)
                && valid_times(times, duration)
                && translations.finite()
                && scales.finite()
                && rotations.holds(Rule::Rotations);
            tracks.push(Track {
                joint,
                times,
                translations,
                rotations,
                scales,
            });
        }
        let mut events = Vec::with_capacity(event_count);
        for _ in 0..event_count {
            let time = f32::from_bits(reader.word()?);
            let name = reader.name(limits)?;
            *valid &= valid_name(name) && (0.0..=duration + 0.01).contains(&time);
            events.push(Event { time, name });
        }
        clips.push(Clip {
            name,
            duration,
            tracks,
            events,
        });
    }
    Ok(clips)
}
