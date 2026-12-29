#![forbid(unsafe_code)]

use loom_model_payload::{Error, Limits, decode};

fn words(bytes: &mut Vec<u8>, values: &[u32]) {
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes())
    }
}

fn name(bytes: &mut Vec<u8>, name: &str) {
    words(bytes, &[name.len() as u32]);
    bytes.extend_from_slice(name.as_bytes());
}

fn triangle() -> Vec<u8> {
    let mut bytes = Vec::new();
    let one = 1.0f32.to_bits();
    words(&mut bytes, &[0x334d4754, 1, 0, 0, 1, 3, 1, 0, u32::MAX]);
    words(&mut bytes, &[0x80000000, 0, 0, one, 0, 0, 0, one, 0]);
    words(&mut bytes, &[0, 1, 2]);
    bytes
}

fn rigged(mesh_name: &str, joint_name: &str, clips: &[String]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let one = 1.0f32.to_bits();
    let flags = if mesh_name.is_empty() { 0 } else { 8 };
    words(
        &mut bytes,
        &[0x334d4754, 2, 0, 0, 1, 1, clips.len() as u32, 0],
    );
    words(&mut bytes, &[1, 1, flags, u32::MAX]);
    if !mesh_name.is_empty() {
        name(&mut bytes, mesh_name);
    }
    words(&mut bytes, &[0; 6]);
    name(&mut bytes, joint_name);
    words(&mut bytes, &[u32::MAX]);
    let mut joint = [0.0f32; 26];
    for i in [6, 7, 8, 9, 10, 15, 20, 25] {
        joint[i] = 1.0
    }
    words(&mut bytes, &joint.map(f32::to_bits));
    for clip in clips {
        name(&mut bytes, clip);
        words(
            &mut bytes,
            &[one, 1, 1, 0, 2, 1, 0, one, 0, 0, 0, 0, 0, 0, 0],
        );
        name(&mut bytes, "step");
    }
    bytes
}

fn clips(count: usize) -> Vec<String> {
    (0..count).map(|i| format!("clip{i}")).collect()
}

#[test]
fn version_one_golden_keeps_the_sign_of_zero_in_a_slice() {
    let bytes = triangle();
    let mut framed = vec![7, 8, 9];
    framed.extend_from_slice(&bytes);
    framed.push(10);
    let slice = &framed[3..framed.len() - 1];
    let model = decode(slice, Limits::PLUGIN).unwrap();
    assert_eq!(
        model.meshes()[0]
            .positions
            .floats()
            .next()
            .unwrap()
            .to_bits(),
        0x80000000
    );
    assert_eq!(model.encoded(), bytes);
}

#[test]
fn every_shorter_length_and_one_byte_more_are_refused() {
    let bytes = rigged("", "根", &["走".to_owned()]);
    assert_eq!(&bytes[..8], &[0x54, 0x47, 0x4d, 0x33, 2, 0, 0, 0]);
    let mut framed = vec![7, 8, 9];
    framed.extend_from_slice(&bytes);
    framed.push(10);
    let slice = &framed[3..3 + bytes.len()];
    assert_eq!(decode(slice, Limits::PLUGIN).unwrap().encoded(), bytes);
    for length in 0..slice.len() {
        assert!(
            decode(&slice[..length], Limits::PLUGIN).is_err(),
            "length {length}"
        );
    }
    assert_eq!(
        decode(&framed[3..], Limits::PLUGIN).unwrap_err(),
        Error::Malformed
    );
}

#[test]
fn optional_names_respect_the_boundaries() {
    let limit = Limits::PLUGIN.name_bytes;
    let longest = "a".repeat(limit);
    let over = "a".repeat(limit - 1) + "é";
    for bad in ["a\0b", over.as_str()] {
        assert!(decode(&rigged(bad, "root", &[]), Limits::PLUGIN).is_err());
        assert!(decode(&rigged("", bad, &[]), Limits::PLUGIN).is_err());
        assert!(decode(&rigged("", "root", &[bad.to_owned()]), Limits::PLUGIN).is_err());
    }
    assert_eq!(
        decode(&rigged(&over, "root", &[]), Limits::PLUGIN).unwrap_err(),
        Error::LimitExceeded
    );
    assert_eq!(
        decode(&rigged("a\0b", "root", &[]), Limits::PLUGIN).unwrap_err(),
        Error::Malformed
    );
    let bytes = rigged(
        &longest,
        "\u{feff}",
        &["walk".to_owned(), "\u{feff}walk".to_owned()],
    );
    let model = decode(&bytes, Limits::PLUGIN).unwrap();
    assert_eq!(model.meshes()[0].name, longest);
    assert_eq!(model.joints()[0].name, "\u{feff}");
    assert_eq!(model.clips()[1].name, "\u{feff}walk");
    assert_eq!(model.encoded(), bytes);
}

fn painted(material_name: &str) -> Vec<u8> {
    let one = 1.0f32.to_bits();
    let mut bytes = Vec::new();
    words(&mut bytes, &[0x334d4754, 2, 1, 0, 1, 0, 0, 0]);
    words(&mut bytes, &[one, one, one, one, 0, one, u32::MAX, 0, 2]);
    name(&mut bytes, material_name);
    words(&mut bytes, &[3, 1, 0, 0]);
    words(&mut bytes, &[0, 0, 0, one, 0, 0, 0, one, 0, 0, 1, 2]);
    bytes
}

#[test]
fn a_material_name_respects_the_boundaries() {
    let limit = Limits::PLUGIN.name_bytes;
    let longest = "a".repeat(limit);
    let over = "a".repeat(limit - 1) + "é";
    assert_eq!(
        decode(&painted(&over), Limits::PLUGIN).unwrap_err(),
        Error::LimitExceeded
    );
    for bad in ["a\0b", ""] {
        assert_eq!(
            decode(&painted(bad), Limits::PLUGIN).unwrap_err(),
            Error::Malformed
        );
    }
    for good in [longest.as_str(), "\u{feff}skin"] {
        let bytes = painted(good);
        let model = decode(&bytes, Limits::PLUGIN).unwrap();
        assert_eq!(model.materials()[0].name, good);
        assert_eq!(
            model.handed().0[16..][..good.len()],
            good.bytes().map(u32::from).collect::<Vec<_>>()
        );
        assert_eq!(model.encoded(), bytes);
    }
}

#[test]
fn plugin_limits_take_sixty_four_clips() {
    assert_eq!(Limits::PLUGIN.clips, 64);
    let bytes = rigged("", "root", &clips(64));
    assert_eq!(decode(&bytes, Limits::PLUGIN).unwrap().clips().len(), 64);
    assert_eq!(
        decode(&bytes, Limits::UNTRUSTED).unwrap_err(),
        Error::LimitExceeded
    );
    let bytes = rigged("", "root", &clips(65));
    assert_eq!(
        decode(&bytes, Limits::PLUGIN).unwrap_err(),
        Error::LimitExceeded
    );
}

#[test]
fn positions_that_are_not_finite_and_indices_out_of_range_are_malformed() {
    let bytes = triangle();
    for bits in [0x7f80_0000u32, 0xff80_0000, 0x7f80_0001, 0xffc0_abcd] {
        let mut damaged = bytes.clone();
        damaged[36..40].copy_from_slice(&bits.to_le_bytes());
        assert_eq!(
            decode(&damaged, Limits::PLUGIN).unwrap_err(),
            Error::Malformed
        );
    }
    let mut damaged = bytes.clone();
    let last = damaged.len() - 4;
    damaged[last] = 3;
    assert_eq!(
        decode(&damaged, Limits::PLUGIN).unwrap_err(),
        Error::Malformed
    );
}

#[test]
fn counts_larger_than_the_buffer_a_wrong_magic_and_unknown_versions_are_refused() {
    for word in 2..7 {
        let mut damaged = rigged("", "root", &clips(1));
        damaged[word * 4..word * 4 + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(
            decode(&damaged, Limits::STANDARD).is_err(),
            "header word {word}"
        );
    }
    for word in [5, 6] {
        let mut damaged = triangle();
        damaged[word * 4..word * 4 + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(
            decode(&damaged, Limits::STANDARD).is_err(),
            "mesh word {word}"
        );
    }
    let mut damaged = triangle();
    damaged[..4].copy_from_slice(&0x334d4755u32.to_le_bytes());
    assert_eq!(
        decode(&damaged, Limits::STANDARD).unwrap_err(),
        Error::Malformed
    );
    for version in [0u32, 4, u32::MAX] {
        let mut damaged = triangle();
        damaged[4..8].copy_from_slice(&version.to_le_bytes());
        assert_eq!(
            decode(&damaged, Limits::STANDARD).unwrap_err(),
            Error::Malformed
        );
    }
}

#[test]
fn four_thousand_single_byte_changes_never_break_the_reader() {
    let models = [triangle(), rigged("", "根", &["走".to_owned()])];
    let mut random = 0x1012_4aed_ba91_3323u64;
    let mut accepted = 0;
    for i in 0..4096 {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let mut bytes = vec![7, 8, 9];
        bytes.extend_from_slice(&models[i % models.len()]);
        let position = 3 + (random % (bytes.len() as u64 - 3)) as usize;
        bytes[position] ^= (random >> 32) as u8;
        let slice = &bytes[3..];
        if let Ok(model) = decode(slice, Limits::PLUGIN) {
            accepted += 1;
            assert_eq!(model.encoded(), slice);
        }
    }
    assert!(accepted > 0);
}
