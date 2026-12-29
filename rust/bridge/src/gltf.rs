#![forbid(unsafe_code)]

use crate::{DONE, LoomBridgeAnswer, REFUSED_ANSWER, bytes, find, free, keep};
use loom_gltf::{
    Block, Error, Options, Picture, ask_for_buffers, encoded_payload, payload_with_pictures_apart,
};
use loom_model_payload::{Limits, Rule, Step, Walk};
use std::cell::RefCell;
use std::sync::{Mutex, PoisonError};

type Blocks = Mutex<Vec<Option<Block>>>;

const PAYLOAD: u8 = 0;
const NOT_GLTF: u8 = 1;
const MALFORMED: u8 = 2;
const LIMIT_EXCEEDED: u8 = 3;
const UNSUPPORTED: u8 = 4;
const NEEDS: u8 = 5;

const NUMBERS: usize = 33;
const LIMIT_NUMBERS: usize = 16;
const STAND_IN: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 248, 15, 4, 0, 9, 251, 3,
    253, 251, 94, 107, 43, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn limits(numbers: &[u64]) -> Option<Limits> {
    let size = |index: usize| usize::try_from(numbers[index]).unwrap_or(usize::MAX);
    Some(Limits {
        file_bytes: size(0),
        meshes: size(1),
        materials: size(2),
        textures: size(3),
        vertices: size(4),
        triangles: size(5),
        texture_dimension: size(6),
        texture_bytes: size(7),
        payload_bytes: size(8),
        joints: size(9),
        clips: size(10),
        keys_per_track: size(11),
        total_keys: size(12),
        events: size(13),
        name_bytes: size(14),
        duration: f32::from_bits(u32::try_from(numbers[15]).ok()?),
    })
}

fn options(numbers: &[u64]) -> Option<(Options, bool)> {
    let numbers: &[u64; NUMBERS] = numbers.try_into().ok()?;
    let size = |index: usize| usize::try_from(numbers[index]).unwrap_or(usize::MAX);
    let limits = limits(numbers)?;
    let options = Options {
        limits,
        json_bytes: size(16),
        depth: size(17),
        nodes: size(18),
        accessors: size(19),
        views: size(20),
        buffers: size(21),
        images: size(22),
        animations: size(23),
        channels: size(24),
        node_depth: size(25),
        morph_targets: size(26),
        morph_bytes: size(27),
        buffer_bytes: size(28),
        image_bytes: size(29),
        source_pixels: size(30),
        components: size(31),
    };
    Some((options, numbers[32] & 1 != 0))
}

fn take<'a>(input: &mut &'a [u8], length: usize) -> Option<&'a [u8]> {
    let (taken, rest) = input.split_at_checked(length)?;
    *input = rest;
    Some(taken)
}

fn number(input: &mut &[u8]) -> Option<usize> {
    let bytes = take(input, 8)?.try_into().ok()?;
    usize::try_from(u64::from_le_bytes(bytes)).ok()
}

fn loaded(mut input: &[u8]) -> Option<Vec<(&str, Option<&[u8]>)>> {
    let mut files = Vec::new();
    while !input.is_empty() {
        let length = number(&mut input)?;
        let name = std::str::from_utf8(take(&mut input, length)?).ok()?;
        let found = take(&mut input, 1)?[0] != 0;
        let length = number(&mut input)?;
        let bytes = take(&mut input, length)?;
        files.push((name, found.then_some(bytes)));
    }
    Some(files)
}

fn tagged(mut answer: Vec<u8>, tag: u8) -> Vec<u8> {
    answer.reserve_exact(1);
    answer.push(tag);
    answer
}

fn answer(model: &[u8], numbers: &[u64], files: &[u8]) -> Option<Vec<u8>> {
    let (options, has_resolver) = options(numbers)?;
    let files = loaded(files)?;
    let wanted = RefCell::new(Vec::<String>::new());
    let uses = RefCell::new(vec![0usize; files.len()]);
    let resolve = |name: &str| {
        if let Some(known) = files.iter().position(|(known, _)| *known == name) {
            uses.borrow_mut()[known] += 1;
            return files[known].1.map(<[u8]>::to_vec);
        }
        let mut wanted = wanted.borrow_mut();
        if !wanted.iter().any(|known| known == name) {
            wanted.push(name.to_owned());
        }
        Some(STAND_IN.to_vec())
    };
    let resolver = has_resolver.then_some(&resolve as &dyn Fn(&str) -> Option<Vec<u8>>);
    if has_resolver {
        let ahead = |name: &str| {
            if let Some((_, found)) = files.iter().find(|(known, _)| *known == name) {
                return found.map(|_| Vec::new());
            }
            let mut wanted = wanted.borrow_mut();
            if !wanted.iter().any(|known| known == name) {
                wanted.push(name.to_owned());
            }
            Some(Vec::new())
        };
        let _ = ask_for_buffers(model, options, &ahead);
        if !wanted.borrow().is_empty() {
            return Some(needs(wanted.into_inner()));
        }
    }
    let is_apart = numbers[32] & 2 != 0;
    let result = if is_apart {
        payload_with_pictures_apart(model, options, resolver)
    } else {
        encoded_payload(model, options, resolver).map(|payload| (payload, Vec::new(), Vec::new()))
    };
    let names = wanted.into_inner();
    if !names.is_empty() {
        return Some(needs(names));
    }
    Some(match result {
        Ok((payload, pictures, blocks)) => {
            let payload = if is_apart {
                handed_over(payload, pictures, blocks)
            } else if numbers[32] & 4 != 0 {
                kept_whole(payload)
            } else {
                payload
            };
            tagged(with_repeats(payload, &files, &uses.into_inner()), PAYLOAD)
        }
        Err(Error::NotGltf) => vec![NOT_GLTF],
        Err(Error::Malformed(text)) => tagged(text.into_bytes(), MALFORMED),
        Err(Error::LimitExceeded(text)) => tagged(text.into_bytes(), LIMIT_EXCEEDED),
        Err(Error::Unsupported(text)) => tagged(text.into_bytes(), UNSUPPORTED),
    })
}

fn needs(names: Vec<String>) -> Vec<u8> {
    let mut listed = Vec::new();
    for name in names {
        listed.extend((name.len() as u64).to_le_bytes());
        listed.extend(name.into_bytes());
    }
    tagged(listed, NEEDS)
}

fn with_repeats(mut payload: Vec<u8>, files: &[(&str, Option<&[u8]>)], uses: &[usize]) -> Vec<u8> {
    let start = payload.len();
    for ((name, _), uses) in files.iter().zip(uses) {
        for _ in 1..*uses {
            payload.extend((name.len() as u64).to_le_bytes());
            payload.extend(name.bytes());
        }
    }
    let length = (payload.len() - start) as u64;
    payload.extend(length.to_le_bytes());
    payload
}

fn kept_blocks(table: Vec<u32>, blocks: impl Iterator<Item = Block>) -> LoomBridgeAnswer {
    let count = table.len();
    let blocks = std::iter::once(Block::U32(table)).chain(blocks);
    let blocks = blocks.map(Some).collect();
    keep(|_| count, || Some(Blocks::new(blocks)))
}

fn handed_over(table: Vec<u8>, pictures: Vec<Picture>, blocks: Vec<Block>) -> Vec<u8> {
    let words = table.as_chunks::<4>().0.iter();
    let words: Vec<u32> = words.map(|word| u32::from_le_bytes(*word)).collect();
    let count = words.len() as u64;
    let pictures = pictures.into_iter().map(|picture| picture.pixels);
    let pictures = pictures.filter(|pixels| !pixels.is_empty()).map(Block::U8);
    let id = kept_blocks(words, pictures.chain(blocks)).id;
    [count.to_le_bytes(), id.to_le_bytes()].concat()
}

fn refusal(error: loom_model_payload::Error) -> u8 {
    match error {
        loom_model_payload::Error::Malformed => 1,
        loom_model_payload::Error::LimitExceeded => 2,
        loom_model_payload::Error::Empty => 3,
    }
}

#[repr(C)]
pub struct LoomModelStep {
    pub answer: LoomBridgeAnswer,
    pub start: u64,
    pub end: u64,
}

fn stopped(answer: LoomBridgeAnswer) -> LoomModelStep {
    LoomModelStep {
        answer,
        start: 0,
        end: 0,
    }
}

pub(crate) const WALK_FAILED: LoomModelStep = LoomModelStep {
    answer: crate::FAILED_ANSWER,
    start: 0,
    end: 0,
};

fn started(base: u64, total: usize, numbers: Option<&[u64]>) -> Option<Mutex<Walk>> {
    let numbers = numbers.filter(|numbers| numbers.len() == LIMIT_NUMBERS)?;
    Walk::new(base, total, limits(numbers)?.into()).map(Mutex::new)
}

pub(crate) fn walk(
    id: u64,
    window: Option<&[u8]>,
    base: u64,
    total: usize,
    numbers: Option<&[u64]>,
) -> LoomModelStep {
    let id = match id {
        0 => keep(|_| 0, || started(base, total, numbers)).id,
        id => id,
    };
    let Some(walk) = find::<Mutex<Walk>>(id) else {
        return stopped(REFUSED_ANSWER);
    };
    let Some(window) = window else {
        free(id);
        return stopped(REFUSED_ANSWER);
    };
    let step = walk
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .step(window);
    match step {
        Ok(Step::Need(start, end)) => LoomModelStep {
            answer: LoomBridgeAnswer {
                id,
                length: 0,
                state: DONE,
                reason: 0,
            },
            start,
            end,
        },
        Ok(Step::Done(table, blocks)) => {
            free(id);
            stopped(kept_blocks(table, blocks.into_iter()))
        }
        Err(error) => {
            free(id);
            stopped(kept_blocks(
                vec![u32::from(refusal(error))],
                std::iter::empty(),
            ))
        }
    }
}

pub(crate) struct Lent {
    pub(crate) bytes: usize,
    rules: Vec<Rule>,
}

impl Lent {
    pub(crate) fn holds(&self, values: Option<&[u8]>) -> bool {
        values.is_some_and(|values| self.rules.iter().all(|rule| rule.holds(values)))
    }
}

fn agrees(block: &Block, count: usize, length: usize) -> bool {
    let Block::Lent { size, count: lent, .. } = block else {
        return false;
    };
    *lent == count && lent.checked_mul(*size) == Some(length)
}

pub(crate) fn lent(id: u64, index: usize, count: usize, length: usize) -> Option<Lent> {
    let blocks = find::<Blocks>(id)?;
    let mut blocks = blocks.lock().unwrap_or_else(PoisonError::into_inner);
    let slot = blocks.get_mut(index)?;
    let Some(Block::Lent { rules, .. }) = slot.take_if(|block| agrees(block, count, length)) else {
        return None;
    };
    Some(Lent { bytes: length, rules })
}

fn handed<T: Copy>(
    id: u64,
    index: usize,
    output: Option<&mut [T]>,
    values: fn(&Block) -> Option<&[T]>,
) -> bool {
    let (Some(output), Some(blocks)) = (output, find::<Blocks>(id)) else {
        return false;
    };
    let mut blocks = blocks.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(slot) = blocks.get_mut(index) else {
        return false;
    };
    let Some(found) = slot.as_ref().and_then(values) else {
        return false;
    };
    if found.len() != output.len() {
        return false;
    }
    output.copy_from_slice(found);
    *slot = None;
    true
}

pub(crate) fn floats(id: u64, index: usize, output: Option<&mut [f32]>) -> bool {
    handed(id, index, output, |block| match block {
        Block::F32(values) => Some(values),
        _ => None,
    })
}

pub(crate) fn indices(id: u64, index: usize, output: Option<&mut [u32]>) -> bool {
    handed(id, index, output, |block| match block {
        Block::U32(values) => Some(values),
        _ => None,
    })
}

pub(crate) fn joints(id: u64, index: usize, output: Option<&mut [u16]>) -> bool {
    handed(id, index, output, |block| match block {
        Block::U16(values) => Some(values),
        _ => None,
    })
}

pub(crate) fn colors(id: u64, index: usize, output: Option<&mut [u8]>) -> bool {
    handed(id, index, output, |block| match block {
        Block::U8(values) => Some(values),
        _ => None,
    })
}

fn kept_whole(payload: Vec<u8>) -> Vec<u8> {
    let length = payload.len() as u64;
    let blocks = vec![Some(Block::U8(payload))];
    let id = keep(|_| 0, || Some(Blocks::new(blocks))).id;
    [length.to_le_bytes(), id.to_le_bytes()].concat()
}

pub(crate) fn range(id: u64, offset: usize, output: Option<&mut [u8]>) -> bool {
    let (Some(output), Some(blocks)) = (output, find::<Blocks>(id)) else {
        return false;
    };
    let blocks = blocks.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(Some(Block::U8(bytes))) = blocks.first() else {
        return false;
    };
    let Some(found) = offset
        .checked_add(output.len())
        .and_then(|end| bytes.get(offset..end))
    else {
        return false;
    };
    output.copy_from_slice(found);
    true
}

pub(crate) fn read(
    model: Option<&[u8]>,
    numbers: Option<&[u64]>,
    files: Option<&[u8]>,
) -> LoomBridgeAnswer {
    bytes(|| answer(model?, numbers?, files?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit_numbers() -> Vec<u64> {
        let mut numbers = vec![1 << 20; LIMIT_NUMBERS];
        numbers[15] = u64::from(3600f32.to_bits());
        numbers
    }

    fn triangle() -> Vec<u8> {
        let one = 1.0f32.to_bits();
        let words = [
            0x334d4754,
            1,
            0,
            0,
            1,
            3,
            1,
            0,
            u32::MAX,
            0,
            0,
            0,
            one,
            0,
            0,
            0,
            one,
            0,
            0,
            1,
            2,
        ];
        words.into_iter().flat_map(u32::to_le_bytes).collect()
    }

    fn walked(bytes: &[u8], numbers: &[u64]) -> LoomBridgeAnswer {
        let mut step = walk(0, Some(&[]), 0, bytes.len(), Some(numbers));
        while step.end > step.start {
            let window = &bytes[step.start as usize..step.end as usize];
            step = walk(step.answer.id, Some(window), 0, bytes.len(), Some(numbers));
        }
        step.answer
    }

    fn refused(payload: &[u8], numbers: &[u64]) -> u32 {
        let answer = walked(payload, numbers);
        let mut word = [0u32];
        assert_eq!(answer.length, 1);
        assert!(indices(answer.id, 0, Some(&mut word)));
        word[0]
    }

    #[test]
    fn a_walk_names_each_refusal_of_a_payload() {
        let bytes = triangle();
        let numbers = limit_numbers();
        for length in 0..bytes.len() {
            assert_eq!(refused(&bytes[..length], &numbers), 1, "{length}");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(refused(&longer, &numbers), 1);
        let mut small = numbers.clone();
        small[4] = 2;
        assert_eq!(refused(&bytes, &small), 2);
        small = numbers.clone();
        small[8] = bytes.len() as u64 - 1;
        assert_eq!(refused(&bytes, &small), 2);
        let mut empty = bytes[..20].to_vec();
        empty[16] = 0;
        assert_eq!(refused(&empty, &numbers), 3);
        assert_eq!(walked(&bytes, &numbers[..15]).id, 0);
        let mut bad = numbers.clone();
        bad[15] = u64::MAX;
        assert_eq!(walked(&bytes, &bad).id, 0);
        assert_eq!(walk(0, None, 0, bytes.len(), Some(&numbers)).answer.id, 0);
        assert_eq!(walk(0, Some(&[]), 0, bytes.len(), None).answer.id, 0);
        assert_eq!(walk(0, Some(&[]), u64::MAX, bytes.len(), Some(&numbers)).answer.id, 0);
    }

    #[test]
    fn a_walked_model_hands_a_table_and_lends_its_arrays_once_for_their_rules() {
        let bytes = triangle();
        let numbers = limit_numbers();
        let answer = walked(&bytes, &numbers);
        let mut table = vec![0u32; answer.length];
        assert!(indices(answer.id, 0, Some(&mut table)));
        assert_eq!(
            table,
            [
                0, 0, 1, 0, 0, 0, u32::MAX, 0, 9, 36, 0, 72, 0, 0, 0, 0, 0, 0, 0, 0, 3, 72, 0, 84,
                0
            ]
        );
        assert!(lent(answer.id, 1, 8, 32).is_none());
        let positions = lent(answer.id, 1, 9, 36).unwrap();
        assert_eq!(positions.bytes, 36);
        assert!(positions.holds(Some(&bytes[36..72])));
        assert!(!positions.holds(None));
        let mut damaged = bytes[36..72].to_vec();
        damaged[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(!positions.holds(Some(&damaged)));
        assert!(lent(answer.id, 1, 9, 36).is_none());
        let corners = lent(answer.id, 2, 3, 12).unwrap();
        assert_eq!(corners.bytes, 12);
        assert!(corners.holds(Some(&bytes[72..84])));
        let mut outside = bytes[72..84].to_vec();
        outside[0] = 3;
        assert!(!corners.holds(Some(&outside)));
        assert!(lent(answer.id, 3, 3, 12).is_none());
        assert!(lent(answer.id, 0, answer.length, answer.length * 4).is_none());
    }

    #[test]
    fn a_lent_array_shorter_than_its_count_is_refused_and_stays_for_the_right_length() {
        let bytes = triangle();
        let answer = walked(&bytes, &limit_numbers());
        assert!(lent(answer.id, 1, 9, 35).is_none());
        assert!(lent(answer.id, 1, 9, 32).is_none());
        assert!(lent(answer.id, 1, 9, 0).is_none());
        assert!(lent(answer.id, 1, 9, 37).is_none());
        assert!(lent(answer.id, 1, usize::MAX, 36).is_none());
        assert!(lent(answer.id, 1, 9, 36).is_some());
    }

    #[test]
    fn a_lent_array_of_another_element_type_is_refused() {
        let bytes = triangle();
        let answer = walked(&bytes, &limit_numbers());
        assert!(lent(answer.id, 1, 9, 9 * size_of::<u16>()).is_none());
        assert!(lent(answer.id, 1, 9, 9 * size_of::<u8>()).is_none());
        assert!(lent(answer.id, 1, 9, 9 * size_of::<f64>()).is_none());
        assert!(lent(answer.id, 2, 3, 3 * size_of::<u16>()).is_none());
        assert!(lent(answer.id, 1, 9, 9 * size_of::<f32>()).is_some());
        assert!(lent(answer.id, 2, 3, 3 * size_of::<u32>()).is_some());
    }

    fn numbers(resolver: bool) -> Vec<u64> {
        let mut numbers = vec![1 << 20; NUMBERS];
        numbers[15] = u64::from(3600f32.to_bits());
        numbers[32] = u64::from(resolver);
        numbers
    }

    #[test]
    fn every_number_of_the_request_is_the_limit_of_its_place() {
        let mut request: Vec<u64> = (1..=NUMBERS as u64).collect();
        request[15] = u64::from(16f32.to_bits());
        let (options, has_resolver) = options(&request).unwrap();
        let l = options.limits;
        let limits = [
            l.file_bytes,
            l.meshes,
            l.materials,
            l.textures,
            l.vertices,
            l.triangles,
            l.texture_dimension,
            l.texture_bytes,
            l.payload_bytes,
            l.joints,
            l.clips,
            l.keys_per_track,
            l.total_keys,
            l.events,
            l.name_bytes,
        ];
        assert_eq!(limits.to_vec(), (1..=15).collect::<Vec<_>>());
        assert_eq!(l.duration, 16.0);
        let rest = [
            options.json_bytes,
            options.depth,
            options.nodes,
            options.accessors,
            options.views,
            options.buffers,
            options.images,
            options.animations,
            options.channels,
            options.node_depth,
            options.morph_targets,
            options.morph_bytes,
            options.buffer_bytes,
            options.image_bytes,
            options.source_pixels,
            options.components,
        ];
        assert_eq!(rest.to_vec(), (17..=32).collect::<Vec<_>>());
        assert!(has_resolver);
    }

    #[test]
    fn a_short_request_is_refused() {
        assert!(answer(b"{}", &numbers(false)[1..], &[]).is_none());
        assert!(answer(b"{}", &numbers(false), &[1]).is_none());
    }

    #[test]
    fn what_is_not_gltf_says_so() {
        assert_eq!(answer(b"x", &numbers(false), &[]), Some(vec![NOT_GLTF]));
    }

    fn listed(names: &[&str]) -> Vec<u8> {
        let mut out = Vec::new();
        for name in names {
            out.extend((name.len() as u64).to_le_bytes());
            out.extend(name.bytes());
        }
        tagged(out, NEEDS)
    }

    fn entry(files: &mut Vec<u8>, name: &str, found: Option<&[u8]>) {
        files.extend((name.len() as u64).to_le_bytes());
        files.extend(name.bytes());
        files.push(u8::from(found.is_some()));
        let bytes = found.unwrap_or_default();
        files.extend((bytes.len() as u64).to_le_bytes());
        files.extend(bytes);
    }

    fn pictured(count: usize) -> Vec<u8> {
        let each = |one: fn(usize) -> String| (0..count).map(one).collect::<Vec<_>>().join(",");
        format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":96,"uri":"a.bin"}}],
            "bufferViews":[{{"buffer":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":24}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
            {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}}],
            "images":[{}],"textures":[{}],"materials":[{}],
            "meshes":[{{"primitives":[{}]}}],"nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}]}}"#,
            each(|i| format!(r#"{{"uri":"p{i}.png"}}"#)),
            each(|i| format!(r#"{{"source":{i}}}"#)),
            each(|i| format!(r#"{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":{i}}}}}}}"#)),
            each(|i| format!(
                r#"{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"material":{i}}}"#
            )),
        )
        .into_bytes()
    }

    #[test]
    fn thirty_external_pictures_are_asked_for_in_three_passes() {
        for (names, listed) in [("p{}.png", 30), ("p%20{}.png", 30), ("one.png", 1)] {
            let mut model = String::from_utf8(pictured(30)).unwrap();
            for i in 0..30 {
                let name = names.replace("{}", &i.to_string());
                model = model.replace(&format!("\"p{i}.png\""), &format!("\"{name}\""));
            }
            let mut numbers = numbers(true);
            numbers[0..15].fill(1 << 24);
            let (mut files, mut calls, mut asked) = (Vec::new(), 0, Vec::new());
            let last = loop {
                calls += 1;
                let mut answer = answer(model.as_bytes(), &numbers, &files).unwrap();
                let tag = answer.pop().unwrap();
                if tag != NEEDS {
                    break tag;
                }
                let mut rest = &answer[..];
                while !rest.is_empty() {
                    let length = number(&mut rest).unwrap();
                    let name = std::str::from_utf8(take(&mut rest, length).unwrap()).unwrap();
                    let found = if name == "a.bin" {
                        vec![0; 96]
                    } else {
                        STAND_IN.to_vec()
                    };
                    entry(&mut files, name, Some(&found));
                    asked.push(name.to_owned());
                }
            };
            assert_eq!((last, calls), (PAYLOAD, 3), "{names}");
            assert_eq!(asked.len(), 1 + listed, "{names}");
        }
    }

    #[test]
    fn many_external_buffers_are_listed_in_one_pass() {
        let buffers: Vec<_> = (0..8)
            .map(|i| format!(r#"{{"byteLength":4,"uri":"b{i}.bin"}}"#))
            .collect();
        let model = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{}]}}"#,
            buffers.join(",")
        );
        let first = answer(model.as_bytes(), &numbers(true), &[]).unwrap();
        let names: Vec<_> = (0..8).map(|i| format!("b{i}.bin")).collect();
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        assert_eq!(first, listed(&names));
    }

    #[test]
    fn a_name_is_listed_once_in_a_pass() {
        let model = String::from_utf8(pictured(2))
            .unwrap()
            .replace("p0.png", "p.png")
            .replace("p1.png", "p.png")
            .into_bytes();
        let mut numbers = numbers(true);
        numbers[0..15].fill(1 << 24);
        let mut files = Vec::new();
        entry(&mut files, "a.bin", Some(&[0; 96]));
        assert_eq!(
            answer(&model, &numbers, &files).unwrap(),
            listed(&["p.png"])
        );
    }

    #[test]
    fn a_picture_with_a_hundred_uses_is_listed_once() {
        let mut model = String::from_utf8(pictured(100)).unwrap();
        for i in 0..100 {
            model = model.replace(&format!("\"p{i}.png\""), "\"p.png\"");
        }
        let mut numbers = numbers(true);
        numbers[0..15].fill(1 << 24);
        let mut files = Vec::new();
        entry(&mut files, "a.bin", Some(&[0; 96]));
        assert_eq!(
            answer(model.as_bytes(), &numbers, &files).unwrap(),
            listed(&["p.png"])
        );
        entry(&mut files, "p.png", Some(STAND_IN));
        let last = answer(model.as_bytes(), &numbers, &files).unwrap();
        assert_eq!(*last.last().unwrap(), PAYLOAD);
    }

    #[test]
    fn a_missing_file_with_an_escape_is_asked_for_again_under_its_plain_name() {
        let model =
            br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":4,"uri":"a%20b.bin"}]}"#;
        let first = answer(model, &numbers(true), &[]).unwrap();
        assert_eq!(first, listed(&["a%20b.bin"]));
        let mut files = Vec::new();
        entry(&mut files, "a%20b.bin", None);
        let second = answer(model, &numbers(true), &files).unwrap();
        assert_eq!(second, listed(&["a b.bin"]));
        entry(&mut files, "a b.bin", None);
        let third = answer(model, &numbers(true), &files).unwrap();
        assert_eq!(*third.last().unwrap(), MALFORMED);
    }

    #[test]
    fn entries_that_nobody_asks_for_are_left_alone() {
        let model = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":4,"uri":"a.bin"}]}"#;
        assert_eq!(
            answer(model, &numbers(true), &[]).unwrap(),
            listed(&["a.bin"])
        );
        let mut files = Vec::new();
        entry(&mut files, "b.bin", None);
        entry(&mut files, "a.bin", None);
        let second = answer(model, &numbers(true), &files).unwrap();
        assert_eq!(*second.last().unwrap(), MALFORMED);
    }

    #[test]
    fn a_block_goes_only_into_an_array_of_its_length_and_kind_and_only_once() {
        let blocks = vec![Some(Block::F32(vec![1.0, 2.0]))];
        let id = keep(|_| 0, || Some(Blocks::new(blocks))).id;
        assert!(!floats(id, 0, Some(&mut [0.0; 1])));
        assert!(!floats(id, 0, Some(&mut [0.0; 3])));
        assert!(!indices(id, 0, Some(&mut [0; 2])));
        assert!(!floats(id, 1, Some(&mut [0.0; 2])));
        let mut values = [0.0; 2];
        assert!(floats(id, 0, Some(&mut values)));
        assert_eq!(values, [1.0, 2.0]);
        assert!(!floats(id, 0, Some(&mut values)));
    }

    #[test]
    fn a_packed_answer_is_read_in_ranges_and_never_past_its_end() {
        let mut head = kept_whole(vec![1, 2, 3, 4, 5]);
        let mut rest = &head.split_off(0)[..];
        assert_eq!(number(&mut rest), Some(5));
        let id = u64::from_le_bytes(take(&mut rest, 8).unwrap().try_into().unwrap());
        let mut part = [0; 2];
        assert!(range(id, 3, Some(&mut part)));
        assert_eq!(part, [4, 5]);
        assert!(!range(id, 4, Some(&mut part)));
        assert!(!range(id, usize::MAX, Some(&mut part)));
    }
}
