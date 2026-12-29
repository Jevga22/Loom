use super::{loom_bridge_free, loom_bridge_read, loom_picture_png, loom_wire_bytes_checksum};
use crate::{DONE, LoomBridgeAnswer, picture::Rows};
use std::ops::Range;

fn encode(width: usize, height: usize, bytes: &[u8]) -> LoomBridgeAnswer {
    loom_picture_png(
        Rows {
            width,
            height,
            stride: 0,
        },
        true,
        bytes.as_ptr(),
        bytes.len(),
    )
}

fn checksum(kind: u32, bytes: &[u8], range: Range<usize>) -> u64 {
    let mut sum = 0;
    assert_eq!(
        loom_wire_bytes_checksum(
            kind,
            bytes.as_ptr(),
            bytes.len(),
            range.start,
            range.end,
            &mut sum
        ),
        DONE
    );
    sum
}

#[test]
fn checksums_match_standard_vectors() {
    assert_eq!(checksum(0, b"123456789", 0..9), 0xcbf4_3926);
    assert_eq!(checksum(1, b"Wikipedia", 0..9), 0x11e6_0398);
}

#[test]
fn encode_rgba_produces_valid_chunk_structure_and_crcs() {
    let mut pixels = [255; 16];
    pixels[..3].copy_from_slice(&[0x11, 0x22, 0x33]);
    let answer = encode(2, 2, &pixels);
    assert_eq!(answer.state, DONE);
    let mut png = vec![0; answer.length];
    assert!(loom_bridge_read(answer.id, png.as_mut_ptr(), png.len()));
    assert!(loom_bridge_free(answer.id));
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");

    let be32 = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    let mut at = 8;
    let mut chunks = Vec::new();
    while at < png.len() {
        let start = at + 4;
        let end = start + 4 + be32(at) as usize;
        let name = std::str::from_utf8(&png[start..start + 4]).unwrap();
        assert!(name.is_ascii());
        assert_eq!(
            checksum(0, &png, start..end),
            u64::from(be32(end)),
            "{name}"
        );
        chunks.push(name);
        at = end + 4;
    }
    assert_eq!(at, png.len());
    assert_eq!(chunks, ["IHDR", "IDAT", "IEND"]);
    assert_eq!((be32(16), be32(20)), (2, 2));
    assert_eq!(&png[24..29], &[8, 6, 0, 0, 0]);
}

#[test]
fn encode_rgba_rejects_invalid_dimensions_and_buffer_length() {
    for (width, height, pixels) in [
        (0, 1, &[][..]),
        (1, 0, &[]),
        (2, 2, &[1, 2, 3, 4]),
        (isize::MAX as usize, 1, &[]),
    ] {
        let answer = encode(width, height, pixels);
        assert_ne!(answer.state, DONE);
        assert_eq!((answer.id, answer.length), (0, 0));
    }
}
