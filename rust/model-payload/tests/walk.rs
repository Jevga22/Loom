#![forbid(unsafe_code)]

use loom_model_payload::{Block, Error, Limits, Step, Walk, decode};

const BASE: u64 = 1000;

fn words(bytes: &mut Vec<u8>, values: &[u32]) {
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes())
    }
}

fn meshes(count: u32, vertices: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    words(&mut bytes, &[0x334d4754, 1, 0, 0, count]);
    for _ in 0..count {
        words(&mut bytes, &[vertices, 1, 0, u32::MAX]);
        for vertex in 0..vertices * 3 {
            words(&mut bytes, &[(vertex as f32).to_bits()]);
        }
        words(&mut bytes, &[0, 1, 2]);
    }
    bytes
}

struct Walked {
    answer: Result<Vec<Block>, Error>,
    steps: usize,
    kept: usize,
}

fn walked(payload: &[u8], limits: Limits) -> Walked {
    let mut walk = Walk::new(BASE, payload.len(), limits.into()).unwrap();
    let mut window: &[u8] = &[];
    let answer = loop {
        match walk.step(window) {
            Ok(Step::Need(start, end)) => {
                assert!(start >= BASE && start < end);
                assert!(end - start <= Walk::WINDOW as u64);
                assert!(end - BASE <= payload.len() as u64);
                window = &payload[(start - BASE) as usize..(end - BASE) as usize];
            }
            Ok(Step::Done(_, blocks)) => break Ok(blocks),
            Err(error) => break Err(error),
        }
    };
    Walked {
        answer,
        steps: walk.steps(),
        kept: walk.kept_bytes(),
    }
}

fn agrees(payload: &[u8], limits: Limits) {
    let whole = decode(payload, limits).map(|model| model.handed().1);
    let walked = walked(payload, limits);
    assert!(walked.steps <= payload.len() / Walk::WINDOW + 2);
    assert!(walked.kept <= payload.len());
    let Ok(lent) = walked.answer else {
        assert_eq!(walked.answer.err(), whole.err());
        return;
    };
    let mut held = true;
    let mut copied = Vec::new();
    for block in &lent {
        let Block::Lent {
            start,
            end,
            size,
            count,
            rules,
        } = block
        else {
            panic!("a walk lends every block")
        };
        let bytes = &payload[(start - BASE) as usize..(end - BASE) as usize];
        assert_eq!(bytes.len(), size * count);
        held &= rules.iter().all(|rule| rule.holds(bytes));
        copied.push(bytes);
    }
    let Ok(whole) = whole else {
        assert!(!held);
        assert_eq!(whole.err(), Some(Error::Malformed));
        return;
    };
    assert!(held);
    assert_eq!(whole.len(), copied.len());
    for (block, bytes) in whole.iter().zip(copied) {
        let expected: Vec<u8> = match block {
            Block::F32(values) => values.iter().flat_map(|v| v.to_le_bytes()).collect(),
            Block::U32(values) => values.iter().flat_map(|v| v.to_le_bytes()).collect(),
            Block::U16(values) => values.iter().flat_map(|v| v.to_le_bytes()).collect(),
            Block::U8(values) => values.clone(),
            Block::Lent { .. } => panic!("the whole reader copies every block"),
        };
        assert_eq!(expected, bytes);
    }
}

fn name(bytes: &mut Vec<u8>, name: &str) {
    words(bytes, &[name.len() as u32]);
    bytes.extend_from_slice(name.as_bytes());
}

fn floats(bytes: &mut Vec<u8>, values: &[f32]) {
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes())
    }
}

fn posed(skinned: bool, clip: bool, morphs: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    let joints = u32::from(skinned || clip);
    let flags = 4 * u32::from(skinned) + 64 * u32::from(morphs);
    words(
        &mut bytes,
        &[0x334d4754, 2 + u32::from(morphs), 0, 0, 1, joints, u32::from(clip), 0],
    );
    words(&mut bytes, &[3, 1, flags, u32::MAX]);
    floats(&mut bytes, &[0., 0., 0., 1., 0., 0., 0., 1., 0.]);
    if skinned {
        bytes.extend_from_slice(&[0; 24]);
        floats(&mut bytes, &[1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0.]);
    }
    if morphs {
        words(&mut bytes, &[2]);
        floats(&mut bytes, &[0., 0.5]);
        for shift in [0.25, 0.5] {
            words(&mut bytes, &[1]);
            floats(&mut bytes, &[shift; 9]);
        }
    }
    words(&mut bytes, &[0, 1, 2]);
    if joints == 1 {
        name(&mut bytes, "root");
        words(&mut bytes, &[u32::MAX]);
        let mut joint = [0.0f32; 26];
        for index in [6, 7, 8, 9, 10, 15, 20, 25] {
            joint[index] = 1.0
        }
        floats(&mut bytes, &joint);
    }
    let one = 1.0f32.to_bits();
    if clip {
        name(&mut bytes, "walk");
        words(
            &mut bytes,
            &[one, 1, 1, 0, 2, 1, 0, one, 0, 0, 0, 0, 0, 0, 0],
        );
        name(&mut bytes, "step");
    }
    if morphs {
        words(&mut bytes, &[1]);
        name(&mut bytes, "open");
        words(&mut bytes, &[one, 1, 0, 2]);
        floats(&mut bytes, &[0., 1., 0., 0., 1., 1.]);
    }
    bytes
}

fn lit() -> Vec<u8> {
    let mut bytes = Vec::new();
    words(&mut bytes, &[0x334d4754, 3, 1, 1, 1, 0, 0, 0]);
    floats(&mut bytes, &[1., 1., 1., 1., 0., 1.]);
    words(&mut bytes, &[0, 0, 4 | 1 << 8 | 1 << 9]);
    words(&mut bytes, &[1, 0.5f32.to_bits(), 0]);
    floats(&mut bytes, &[1., 0.5, 0.]);
    words(&mut bytes, &[0, 0, 0, 1f32.to_bits(), 0]);
    words(&mut bytes, &[1, 1, u32::MAX]);
    words(&mut bytes, &[3, 1, 0, 0]);
    floats(&mut bytes, &[0., 0., 0., 1., 0., 0., 0., 1., 0.]);
    words(&mut bytes, &[0, 1, 2]);
    bytes
}

fn agrees_for_every_length_and_byte_change(payload: &[u8]) {
    for length in 0..=payload.len() {
        agrees(&payload[..length], Limits::UNTRUSTED);
    }
    let mut longer = payload.to_vec();
    longer.push(0);
    agrees(&longer, Limits::UNTRUSTED);
    for index in 0..payload.len() {
        for bit in [1, 0x80, 0xff] {
            let mut changed = payload.to_vec();
            changed[index] ^= bit;
            agrees(&changed, Limits::UNTRUSTED);
        }
    }
}

#[test]
fn a_walk_answers_as_the_whole_reader_for_every_length_and_byte_change() {
    agrees_for_every_length_and_byte_change(&meshes(2, 3));
}

#[test]
fn a_walk_answers_as_the_whole_reader_on_skinned_animated_and_morph_payloads() {
    let kinds = [
        (true, false, false),
        (false, true, false),
        (false, false, true),
        (true, true, true),
    ];
    for (skinned, clip, morphs) in kinds {
        let payload = posed(skinned, clip, morphs);
        let model = decode(&payload, Limits::UNTRUSTED);
        let model = model.unwrap_or_else(|error| panic!("{skinned} {clip} {morphs} {error:?}"));
        assert_eq!(model.meshes()[0].joint_indices.is_empty(), !skinned);
        assert_eq!(model.clips().len(), usize::from(clip));
        assert_eq!(model.morph_clips().len(), usize::from(morphs));
        agrees_for_every_length_and_byte_change(&payload);
    }
}

#[test]
fn a_walk_answers_as_the_whole_reader_on_a_material_with_maps_and_glow() {
    let payload = lit();
    let model = decode(&payload, Limits::UNTRUSTED).unwrap();
    let material = &model.materials()[0];
    assert_eq!((material.normal, material.finish), (Some((0, 1.)), Some(0)));
    let surface = material.surface;
    assert_eq!((surface.coverage, surface.cutoff), (1, 0.5));
    assert_eq!(
        (surface.emission, surface.emission_texture),
        ([1., 0.5, 0.], 0)
    );
    agrees_for_every_length_and_byte_change(&payload);
}

#[test]
fn a_content_fault_is_judged_after_the_morph_budget() {
    let mut payload = posed(false, false, true);
    payload[48..52].copy_from_slice(&f32::NAN.to_le_bytes());
    let tight = Limits {
        total_keys: 1,
        ..Limits::UNTRUSTED
    };
    assert_eq!(decode(&payload, tight).err(), Some(Error::Malformed));
    assert_eq!(
        walked(&payload, tight).answer.err(),
        Some(Error::LimitExceeded)
    );
    agrees(&payload, Limits::UNTRUSTED);
    let sound = posed(false, false, true);
    assert_eq!(decode(&sound, tight).err(), Some(Error::LimitExceeded));
    assert_eq!(
        walked(&sound, tight).answer.err(),
        Some(Error::LimitExceeded)
    );
}

#[test]
fn windows_stay_small_and_round_trips_follow_the_payload_size() {
    let payload = meshes(8, 20_000);
    agrees(&payload, Limits::STANDARD);
    let walked = walked(&payload, Limits::STANDARD);
    assert_eq!(walked.steps, 9);
    assert!(walked.kept <= 8 * Walk::WINDOW);
    assert_eq!(walked.answer.map(|blocks| blocks.len()), Ok(16));
}

#[test]
fn a_count_beyond_the_end_is_refused_without_a_request_for_it() {
    let mut payload = meshes(1, 20_000);
    payload.truncate(payload.len() - 4);
    let walked = walked(&payload, Limits::STANDARD);
    assert_eq!(walked.answer.err(), Some(Error::Malformed));
    assert_eq!(walked.steps, 2);
    assert_eq!(
        decode(&payload, Limits::STANDARD).err(),
        Some(Error::Malformed)
    );
}

#[test]
fn a_window_of_another_size_and_an_overflowing_base_are_refused() {
    let payload = meshes(1, 3);
    let mut walk = Walk::new(BASE, payload.len(), Limits::UNTRUSTED.into()).unwrap();
    assert!(matches!(walk.step(&payload), Err(Error::Malformed)));
    let mut walk = Walk::new(BASE, payload.len(), Limits::UNTRUSTED.into()).unwrap();
    assert!(matches!(walk.step(&[]), Ok(Step::Need(1000, _))));
    assert!(matches!(walk.step(&payload[1..]), Err(Error::Malformed)));
    assert!(Walk::new(u64::MAX, 1, Limits::UNTRUSTED.into()).is_none());
}
