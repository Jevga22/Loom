use loom_wire_bytes::{adler32, decode_base64, decode_zstandard, inflate_raw, inflate_zlib};

const LARGEST_BLOCK: usize = 128 << 10;
const STORED: u8 = 0;
const REPEATED: u8 = 1;
const PACKED: u8 = 2;

#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    held: u64,
    count: usize,
}

impl Bits {
    fn add(&mut self, value: usize, count: usize) {
        self.held |= (value as u64) << self.count;
        self.count += count;
        while self.count >= 8 {
            self.bytes.push(self.held as u8);
            self.held >>= 8;
            self.count -= 8;
        }
    }

    fn done(mut self) -> Vec<u8> {
        self.add(0, (8 - self.count) % 8);
        self.bytes
    }
}

fn little(value: usize, count: usize) -> Vec<u8> {
    value.to_le_bytes()[..count].to_vec()
}

fn block(kind: u8, size: usize, content: &[u8], is_last: bool) -> Vec<u8> {
    let header = size << 3 | usize::from(kind) << 1 | usize::from(is_last);
    [&little(header, 3), content].concat()
}

fn frame(descriptor: u8, header: &[u8], blocks: &[u8]) -> Vec<u8> {
    [&[0x28, 0xB5, 0x2F, 0xFD, descriptor], header, blocks].concat()
}

fn packed(content: &[&[u8]]) -> Vec<u8> {
    let content = content.concat();
    frame(0, &[0x58], &block(PACKED, content.len(), &content, true))
}

fn unpacks(source: &[u8], expected: usize) -> bool {
    decode_zstandard(source, expected).is_some()
}

fn table(log: usize, symbols: usize) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.add(log - 5, 4);
    let mut left = 1 << log;
    let mut share = |bits: &mut Bits, share: usize| {
        let short = (left + 1usize).ilog2() as usize;
        let spare = (2 << short) - 2 - left;
        let value = share + 1;
        bits.add(
            value + spare * (value >> short),
            short + usize::from(value >= spare),
        );
        left -= share;
    };
    if symbols == 1 {
        share(&mut bits, 1 << log);
        return bits.done();
    }
    share(&mut bits, (1 << log) - 1);
    share(&mut bits, 0);
    let zeros = symbols - 3;
    for _ in 0..zeros / 3 {
        bits.add(3, 2);
    }
    bits.add(zeros % 3, 2);
    share(&mut bits, 1);
    bits.done()
}

fn copies(before: usize, modes: u8, tables: &[u8], stream: &[u8]) -> Vec<u8> {
    let first = block(STORED, before, &vec![7; before], false);
    let second = [&[0, 1, modes], tables, stream].concat();
    let second = block(PACKED, second.len(), &second, true);
    frame(0, &[0x58], &[first, second].concat())
}

fn literals(weights: &[u8], stream: &[u8]) -> Vec<u8> {
    let mut tree = vec![127 + weights.len() as u8];
    tree.extend(
        weights
            .chunks(2)
            .map(|pair| pair[0] << 4 | pair.get(1).unwrap_or(&0)),
    );
    let size = tree.len() + stream.len();
    packed(&[&little(2 | 1 << 4 | size << 14, 3), &tree, stream, &[0]])
}

#[test]
fn a_block_has_at_most_128_kilobytes_and_not_more_than_the_window() {
    for (window, limit) in [(0x5F, LARGEST_BLOCK), (0, 1 << 10)] {
        for size in [limit, limit + 1] {
            let is_allowed = size == limit;
            let run = frame(0, &[window], &block(REPEATED, size, b"a", true));
            assert_eq!(unpacks(&run, size), is_allowed, "{size}");
            let content = [&little(size << 4 | 13, 3), &b"a\0"[..]].concat();
            let run = frame(0, &[window], &block(PACKED, content.len(), &content, true));
            assert_eq!(unpacks(&run, size), is_allowed, "{size}");
        }
    }
    for (extra, size) in [(0xFC, LARGEST_BLOCK), (0xFD, LARGEST_BLOCK + 1)] {
        let run = packed(&[&[1 << 3, 6, 1, 0x54, 1, 0, 52, extra, 0xFF, 1]]);
        assert_eq!(unpacks(&run, size), size == LARGEST_BLOCK);
    }
}

#[test]
fn many_blocks_grow_to_almost_32768_times_the_input() {
    let blocks: Vec<u8> = (1..=64)
        .flat_map(|index| block(REPEATED, LARGEST_BLOCK, b"a", index == 64))
        .collect();
    let run = frame(0, &[0x58], &blocks);
    let output = decode_zstandard(&run, 64 * LARGEST_BLOCK).unwrap();
    assert!(output.len() == 64 * LARGEST_BLOCK && output.iter().all(|byte| *byte == b'a'));
    assert!(!unpacks(&run, (run.len() + 1) << 15));
}

#[test]
fn tables_of_sequences_have_a_largest_size_and_a_last_symbol() {
    for (place, log, symbols) in [(6, 9, 36), (4, 8, 32), (2, 9, 53)] {
        let unpacks = |log: usize, symbols: usize| {
            let modes = 0x54 ^ 3 << place;
            let tables: Vec<u8> = [6, 4, 2]
                .into_iter()
                .flat_map(|other| {
                    if other == place {
                        table(log, symbols)
                    } else {
                        vec![0]
                    }
                })
                .collect();
            let stream = little(1 << log, log / 8 + 1);
            unpacks(&copies(4, modes, &tables, &stream), 7)
        };
        assert!(unpacks(log, 1) && !unpacks(log + 1, 1), "{place}");
        assert!(unpacks(5, symbols) && !unpacks(5, symbols + 1), "{place}");
    }
}

#[test]
fn single_codes_end_at_the_last_length_and_match() {
    let many = little(65_536 << 4 | 13, 3);
    let run = |code| packed(&[&many, b"a", &[1, 0x54, code, 0, 0, 0, 0, 1]]);
    assert!(unpacks(&run(35), 65_539) && !unpacks(&run(36), 65_539));
    let run = |code| packed(&[&[1 << 3, 6, 1, 0x54, 1, 0, code, 0, 0, 1]]);
    assert!(unpacks(&run(52), 65_540) && !unpacks(&run(53), 65_540));
}

#[test]
fn a_copy_stays_inside_its_frame_and_its_literals() {
    let copy = |before| copies(before, 0x54, &[0, 0, 0], &[1]);
    assert!(unpacks(&copy(4), 7) && !unpacks(&copy(3), 6));
    assert!(unpacks(&[copy(4), copy(4)].concat(), 14));
    assert!(!unpacks(&[copy(4), copy(0)].concat(), 10));
    let one = packed(&[&[1 << 3, b'a', 1, 0x54, 1, 0, 0, 1]]);
    assert!(unpacks(&one, 4));
    let none = packed(&[&[0, 1, 0x54, 1, 0, 0, 1]]);
    assert!(!unpacks(&none, 4));
}

#[test]
fn a_huffman_code_has_at_most_11_bits_and_255_weights() {
    let falling: Vec<u8> = (1..=11).rev().collect();
    assert!(unpacks(&literals(&falling, &[3]), 1));
    let longer = [&[11, 11][..], &falling].concat();
    assert!(!unpacks(&literals(&longer, &[5]), 1));
    for (is_allowed, source) in [
        (true, "KLUv/QBYjQAAEkADC/ANzKG9rdbWcnEBAwA="),
        (false, "KLUv/QBYlQAAEoADDPAN8nbOqTqR/+6DGAcA"),
        (true, "KLUv/QBYZQAAEgACBpF+E/DuAQMA"),
        (false, "KLUv/QBYbQAAEkACBxL9AXuu6A4DAA=="),
    ] {
        let source = decode_base64(source.as_bytes()).unwrap();
        assert_eq!(unpacks(&source, 1), is_allowed);
    }
}

#[test]
fn four_streams_need_10_bytes_and_6_literals() {
    let run = |count: usize, last: &[u8]| {
        let size = 11 + last.len();
        let header = little(2 | 1 << 2 | count << 4 | size << 14, 3);
        let content = [128, 0x10, 1, 0, 1, 0, 1, 0, 4, 4, 4];
        packed(&[&header, &content, last, &[0]])
    };
    assert!(unpacks(&run(6, &[1]), 6));
    assert!(!unpacks(&run(5, &[1]), 5) && !unpacks(&run(6, &[]), 6));
}

#[test]
fn frames_have_no_dictionary_and_no_reserved_bit() {
    let run = block(REPEATED, 4, b"a", true);
    assert!(unpacks(&frame(1, &[0x58, 0], &run), 4));
    assert!(!unpacks(&frame(1, &[0x58, 1], &run), 4));
    assert!(!unpacks(&frame(8, &[0x58], &run), 4));
    let skipped = |size| [&little(0x184D_2A50, 4), &little(size, 4), &b"hello"[..]].concat();
    assert!(unpacks(&skipped(5), 0) && !unpacks(&skipped(6), 0));
}

#[test]
fn zlib_has_a_window_of_at_most_32_kilobytes_and_no_dictionary() {
    let body = [1, 3, 0, 0xFC, 0xFF, b'a', b'b', b'c'];
    for header in 0..=u16::MAX {
        let [method, flags] = header.to_be_bytes();
        let source = [&[method, flags], &body[..], &adler32(b"abc").to_be_bytes()].concat();
        let is_allowed = method & 15 == 8 && method >> 4 <= 7 && flags & 32 == 0;
        let found = inflate_zlib(&source, 3).is_some();
        assert_eq!(found, is_allowed && header % 31 == 0, "{header}");
    }
}

#[test]
fn deflate_has_at_most_286_and_30_codes() {
    let run = |literals: usize, distances: usize, repeated: usize| {
        let mut bits = Bits::default();
        bits.add(5, 3);
        bits.add(literals - 257, 5);
        bits.add(distances - 1, 5);
        bits.add(15, 4);
        for code in [
            16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
        ] {
            bits.add(4 + usize::from(code > 12), 3);
        }
        for code in 0..literals + distances - repeated {
            bits.add(
                if [65, 256, literals].contains(&code) {
                    8
                } else {
                    0
                },
                4,
            );
        }
        if repeated > 0 {
            bits.add(31, 5);
            bits.add(18 - 11, 7);
        }
        bits.add(1 << 5, 6);
        inflate_raw(&bits.done(), 5).is_some()
    };
    for literals in 257..=288 {
        for distances in 1..=32 {
            let is_allowed = literals <= 286 && distances <= 30;
            assert_eq!(run(literals, distances, 0), is_allowed);
        }
    }
    assert!(run(257, 30, 18) && !run(257, 30, 17));
}

#[test]
fn deflate_copies_from_at_most_32768_bytes_back() {
    let run = |before: usize, after: usize| {
        let stored =
            |count: usize| [&little(count, 2)[..], &little(!count, 2), &vec![0; count]].concat();
        let mut bits = Bits::default();
        bits.add(2, 3);
        bits.add(0b100_0000, 7);
        bits.add(0b1_0111, 5);
        bits.add((1 << 13) - 1, 13);
        bits.add(0, 7);
        bits.add(1, 3);
        let source = [vec![0], stored(before), bits.done(), stored(after)].concat();
        inflate_raw(&source, before + 3 + after).is_some()
    };
    for after in [0, 5000] {
        assert!(run(32_768, after) && !run(32_767, after), "{after}");
    }
}

#[test]
fn adler32_of_long_input_follows_the_rule_for_single_bytes() {
    let plain = |bytes: &[u8]| {
        let (low, high) = bytes.iter().fold((1, 0), |(low, high), &byte| {
            let low = (low + u32::from(byte)) % 65521;
            (low, (high + low) % 65521)
        });
        high << 16 | low
    };
    for count in [0u64, 1, 5551, 5552, 5553, 11104, 11105, 200_000] {
        let full = vec![255; count as usize];
        assert_eq!(adler32(&full), plain(&full), "{count}");
        let mixed: Vec<u8> = (0..count)
            .map(|i| ((i * 2_654_435_761) >> 13) as u8)
            .collect();
        assert_eq!(adler32(&mixed), plain(&mixed), "{count}");
    }
}
