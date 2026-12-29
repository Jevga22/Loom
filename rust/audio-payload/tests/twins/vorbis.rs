use crate::samples::{HAND_MADE, JOINT, JOINT_VALUES, LOW, LOW_VALUES};
use crate::support::{assert_near, decode, frames, limits, reject, reject_with, shape};
use crate::vorbis_builder::{
    Bits, File, Header, Ogg, Stream, comment, frames as positions, header, joined, lacing, setup,
    setup_with, sound, sounds, width,
};
use loom_audio_payload::{Error, Limits, Payload, decode_file};

fn read(file: &[u8]) -> Result<Payload, Error> {
    decode_file(file, Limits::PLUGIN)
}

fn pages(file: &[u8]) -> Vec<usize> {
    (0..file.len())
        .filter(|i| file[*i..].starts_with(b"OggS"))
        .collect()
}

fn whole(packets: &[Vec<u8>], frames: &[i64]) -> Vec<u8> {
    Stream::new(packets, frames).build()
}

fn made(setup: Vec<u8>, head: Vec<u8>) -> Vec<u8> {
    let sounds = sounds(8, 5);
    whole(&joined(head, setup, &sounds), &positions(&sounds))
}

fn plain() -> Vec<u8> {
    made(setup(1), header(1))
}

fn mono(count: usize, seed: u64) -> Vec<u8> {
    File {
        count,
        seed,
        ..File::default()
    }
    .build()
}

#[test]
fn encoded_sounds_match_the_reference_decoder() {
    for (data, values, rate, channels, length, step) in [
        (JOINT, JOINT_VALUES, 44100, 2, 5292, 397),
        (LOW, LOW_VALUES, 8000, 1, 900, 78),
    ] {
        let payload = decode(data);
        assert_eq!(shape(&payload), [rate, channels, length]);
        for (index, value) in values.iter().enumerate() {
            let place = index * step + 7;
            if place < length as usize {
                let sample = payload.samples[index % channels as usize * length as usize + place];
                assert_near(sample, *value, 1e-6);
            }
        }
    }
}

#[test]
fn an_encoded_tone_starts_on_the_same_sample() {
    let samples = decode(LOW).samples;
    for (index, sample) in samples[..860].iter().enumerate().skip(40) {
        assert_near(*sample, 0.4 * (index as f32 * 0.3).sin(), 0.05);
    }
}

#[test]
fn every_part_of_the_format_matches_the_reference_decoder() {
    for (index, values) in HAND_MADE.iter().enumerate() {
        let file = File {
            channels: index as i64 + 1,
            seed: (index as u64 + 1) * 977,
            ..File::default()
        };
        let payload = decode(&file.build());
        for (frame, channel, value) in *values {
            let sample = payload.samples[channel * frames(&payload) + frame];
            assert_near(sample, *value, 1e-4);
        }
    }
}

#[test]
fn packets_may_be_split_between_pages() {
    let sounds = sounds(12, 3);
    let granules = positions(&sounds);
    let expected = decode(&mono(12, 3));
    for per_page in [1, 3, 12] {
        let file = File {
            count: 12,
            seed: 3,
            per_page,
            ..File::default()
        };
        assert_eq!(decode(&file.build()), expected);
    }
    let mut packets = vec![comment(), setup(1)];
    packets.extend(sounds);
    let sizes = lacing(&packets.iter().map(Vec::as_slice).collect::<Vec<_>>());
    let body = packets.concat();
    let mut ogg = Ogg::default();
    let mut other = Ogg {
        serial: 8,
        ..Ogg::default()
    };
    other.page(&[b"fishead"], 0, 2);
    ogg.page(&[&header(1)], 0, 2);
    ogg.bytes = [other.bytes.clone(), ogg.bytes.clone()].concat();
    let mut place = 0;
    let mut is_inside = false;
    for (index, size) in sizes.iter().enumerate() {
        let end = place + usize::from(*size);
        let is_last = index == sizes.len() - 1;
        let kind = u8::from(is_inside) | if is_last { 4 } else { 0 };
        let granule = if is_last { granules[11] } else { -1 };
        ogg.laced(&[*size], &body[place..end], granule, kind);
        place = end;
        is_inside = *size == 255;
        other.bytes.clear();
        other.page(&[&[1, 2, 3]], index as i64, 0);
        ogg.bytes.extend(&other.bytes);
    }
    assert_eq!(decode(&ogg.bytes), expected);
    assert_eq!(decode(&[&ogg.bytes[..], &[1, 2, 3]].concat()), expected);
    reject(&[ogg.bytes.clone(), mono(40, 3)].concat(), Error::BadFormat);
    other.bytes.clear();
    other.page(&[&header(1)], 0, 2);
    let file = mono(12, 3);
    let places = pages(&file);
    let split = |place: usize| [&file[..place], &other.bytes, &file[place..]].concat();
    assert_eq!(decode(&split(places[1])), expected);
    for page in &places[2..] {
        reject(&split(*page), Error::BadFormat);
    }
}

#[test]
fn empty_packets_are_skipped() {
    let sounds = sounds(6, 9);
    let granules = positions(&sounds);
    let packets = joined(header(1), setup(1), &sounds);
    let expected = decode(&whole(&packets, &granules));
    let mut gaps = packets.clone();
    gaps.insert(6, Vec::new());
    gaps.insert(3, Vec::new());
    let mut shifted = granules.clone();
    shifted.insert(3, granules[2]);
    shifted.insert(0, 0);
    assert_eq!(decode(&whole(&gaps, &shifted)), expected);
}

#[test]
fn positions_cut_the_start_and_the_end() {
    let stereo = |shift, cut| {
        File {
            channels: 2,
            seed: 21,
            shift,
            cut,
            ..File::default()
        }
        .build()
    };
    let all = decode(&stereo(0, 0));
    for (shift, cut) in [(0, 0), (0, 37), (-50, 0), (-50, 37), (9000, 0), (9000, 37)] {
        let payload = decode(&stereo(shift, cut));
        let start = (-shift).max(0) as usize;
        let end = frames(&all) - cut as usize;
        assert_eq!(payload.frames as usize, end - start);
        let part = [&all.channel(0)[start..end], &all.channel(1)[start..end]].concat();
        assert_eq!(payload.samples, part);
    }
    assert_eq!(decode(&stereo(0, -500)).frames, all.frames);
    reject(&stereo(0, all.frames), Error::BadFormat);
    reject(&stereo(0, i64::MAX), Error::BadFormat);
}

#[test]
fn damaged_and_short_files_are_refused() {
    let file = plain();
    let places = pages(&file);
    let short = decode(&file[..places[3]]);
    let other_stream = places[3] + 14..places[3] + 18;
    for index in 0..file.len() {
        let mut damaged = file.clone();
        damaged[index] ^= 1 << (index % 8);
        if other_stream.contains(&index) {
            assert_eq!(decode(&damaged), short);
        } else {
            assert!(read(&damaged).is_err(), "byte {index}");
        }
        if !places[3..].contains(&index) {
            assert!(read(&file[..index]).is_err(), "{index} bytes");
        }
    }
    assert!(short.frames < decode(&file).frames);
    reject(
        &[&file[..places[1]], &file[places[2]..]].concat(),
        Error::BadFormat,
    );
    reject(&file[places[1]..], Error::BadMagic);
    reject(b"OggS", Error::Truncated);
}

#[test]
fn any_fields_of_the_headers_are_read_or_refused() {
    let tables = setup(2);
    let mut count = 0;
    for bit in 0..tables.len() * 8 {
        let mut damaged = tables.clone();
        damaged[bit / 8] ^= 1 << (bit % 8);
        let Ok(payload) = read(&made(damaged, header(2))) else {
            continue;
        };
        count += 1;
        assert_eq!(payload.validate(Limits::PLUGIN), Ok(()), "bit {bit}");
    }
    assert!(count > 100);
    for length in 0..tables.len() {
        let cut = made(tables[..length].to_vec(), header(2));
        assert!(read(&cut).is_err(), "{length} bytes");
    }
}

#[test]
fn impossible_headers_are_refused() {
    assert!(read(&plain()).is_ok());
    let head = |change: fn(&mut Header)| {
        let mut fields = Header::default();
        change(&mut fields);
        made(setup(1), fields.bytes())
    };
    reject(&head(|h| h.version = 1), Error::UnsupportedVersion);
    for file in [
        head(|h| h.channels = 0),
        head(|h| h.rate = 0),
        head(|h| h.short = 5),
        head(|h| h.short = 9),
        head(|h| h.long = 14),
        head(|h| h.end = 0),
        head(|h| h.rate = 4000),
        head(|h| h.rate = 96000),
    ] {
        reject(&file, Error::BadFormat);
    }
    reject(&made(setup(3), header(3)), Error::BadFormat);
    assert!(read(&made(setup_with(2, 8, false), header(2))).is_ok());
    reject(&made(setup_with(2, 9, false), header(2)), Error::BadFormat);
    let refuse = |packets: &[Vec<u8>], expected| reject(&whole(packets, &[0]), expected);
    refuse(&[header(1), setup(1), comment(), vec![0]], Error::BadFormat);
    for packet in [1, 28, 0] {
        refuse(
            &[header(1), comment(), setup(1), vec![packet]],
            Error::BadFormat,
        );
    }
    refuse(
        &[b"OpusHead".to_vec(), vec![0], vec![0], vec![0]],
        Error::BadMagic,
    );
}

#[test]
fn limits_are_checked_before_the_memory_is_taken() {
    let tables = |fields: &[(i64, usize)]| {
        let mut bits = Bits::kind(5);
        bits.put(&[(255, 8), (0x564342, 24)]);
        bits.put(fields);
        bits.put(&[(0, 48), (0, 48)]);
        bits.bytes
    };
    for (dimensions, entries) in [
        (1, (1 << 24) - 1),
        (65535, 1 << 20),
        (65535, 1 << 10),
        (5, 1 << 20),
    ] {
        let size = width(entries);
        let length = (size as i64 - 1).min(31);
        let fields = [
            (dimensions, 16),
            (entries, 24),
            (1, 1),
            (length - 1, 5),
            (entries, size),
            (1, 4),
        ];
        reject(&made(tables(&fields), header(1)), Error::BadFormat);
    }
    let long = mono(1200, 4);
    let length = decode(&long).frames;
    reject_with(&long, Error::LimitExceeded, Limits::UNTRUSTED);
    let damaged: Vec<Vec<u8>> = sounds(1200, 4).iter().map(|s| s[..1].to_vec()).collect();
    let packets = joined(header(1), setup(1), &damaged);
    reject_with(
        &whole(&packets, &positions(&damaged)),
        Error::LimitExceeded,
        limits(long.len(), 1.0, 1 << 20),
    );
    reject_with(
        &long,
        Error::LimitExceeded,
        limits(long.len(), 60.0, length * 4 + 15),
    );
    assert!(decode_file(&long, limits(long.len(), 60.0, length * 4 + 16)).is_ok());
}

#[test]
fn a_sparse_book_with_values_still_gives_its_entry_numbers() {
    let sounds = sounds(12, 977);
    let packets = joined(header(2), setup_with(2, 1, true), &sounds);
    let payload = decode(&whole(&packets, &positions(&sounds)));
    assert_eq!(payload.frames, 1120);
    for (frame, channel, value) in [
        (949, 0, -0.012_768_392),
        (1106, 0, 0.475_058_23),
        (122, 1, 0.005_052_579_6),
        (175, 1, 0.015_937_99),
        (1105, 1, -3.720_693_3),
    ] {
        let sample = payload.samples[channel * frames(&payload) + frame];
        assert_near(sample, value, 1e-5);
    }
}

#[test]
fn ogg_checksum_covers_every_tail_remainder() {
    for extra in 0..4 {
        let packet = sound(0, false, &vec![0x3c; 10 + extra]);
        let pair = [packet.clone(), packet];
        let packets = joined(header(1), setup(1), &pair);
        let granules = positions(&pair);
        let bytes = Stream {
            per_page: 1,
            ..Stream::new(&packets, &granules)
        }
        .build();
        assert!(decode(&bytes).frames > 0);
        let mut bad = bytes.clone();
        *bad.last_mut().unwrap() ^= 1;
        reject(&bad, Error::BadFormat);
    }
}
