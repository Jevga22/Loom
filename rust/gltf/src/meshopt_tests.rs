use super::checks::read;
use super::meshopt::decode;
use super::testing::{base64, payload, standard};
use super::{Error, Options, read_buffers};
use loom_wire_bytes::{crc32, decode_base64};
use std::collections::BTreeMap;

const URI: &str = "data:application/octet-stream;base64,";
const POSITIONS: &[u8] = b"oAAAAT8AAAD///8BPwAAAH59fgAAAQwAAAD/AQwAAAB+AAAAAQMAAAB+AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
const TRIANGLES: &[u8] = b"4fAQAHaHVmd4qYZliWiYAWkAAA==";

struct Sample {
    name: &'static str,
    count: usize,
    stride: usize,
    mode: String,
    filter: String,
    checksum: u32,
    data: Vec<u8>,
}

impl Sample {
    fn decode(&self, data: &[u8]) -> Option<Vec<u8>> {
        decode(data, &self.mode, &self.filter, self.count, self.stride)
    }
}

fn samples() -> Vec<Sample> {
    let samples: Vec<_> = include_str!("../tests/fixtures/meshopt.txt")
        .lines()
        .map(|line| {
            let field = |key: &str| {
                let rest = line.split_once(key).unwrap().1;
                rest.split([',', '"']).next().unwrap()
            };
            Sample {
                name: field("name: \""),
                count: field("count: ").parse().unwrap(),
                stride: field("stride: ").parse().unwrap(),
                mode: field("mode: .").to_uppercase(),
                filter: field("filter: .").to_uppercase(),
                checksum: u32::from_str_radix(field("checksum: 0x"), 16).unwrap(),
                data: decode_base64(field("data: \"").as_bytes()).unwrap(),
            }
        })
        .collect();
    assert_eq!(samples.len(), 17);
    samples
}

#[test]
fn reads_the_same_bytes_as_meshoptimizer() {
    for s in samples() {
        let out = s.decode(&s.data).expect(s.name);
        assert_eq!(out.len(), s.count * s.stride, "{}", s.name);
        assert_eq!(crc32(&out), s.checksum, "{}", s.name);
    }
}

#[test]
fn cut_and_extended_streams_are_refused() {
    for s in samples() {
        for length in 0..s.data.len() {
            assert!(s.decode(&s.data[..length]).is_none(), "{} {length}", s.name);
        }
        let mut longer = s.data.clone();
        longer.push(0);
        assert!(s.decode(&longer).is_none(), "{}", s.name);
    }
}

#[test]
fn damaged_streams_do_not_crash() {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    for s in samples() {
        for _ in 0..400 {
            let mut damaged = s.data.clone();
            for _ in 0..=next(4) {
                let place = next(s.data.len());
                damaged[place] = next(256) as u8;
            }
            if let Some(out) = s.decode(&damaged) {
                assert_eq!(out.len(), s.count * s.stride, "{}", s.name);
            }
        }
    }
}

#[test]
fn edges_and_vertices_not_written_are_refused() {
    let read = |code: u8| {
        let mut data = vec![0xE1, code, 0, 0x10];
        data.resize(18, 0);
        decode(&data, "TRIANGLES", "NONE", 3, 4)
    };
    assert_eq!(read(0xF0), Some(vec![0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]));
    assert!(read(0x00).is_none());
    assert!(read(0xF1).is_none());
}

#[test]
fn layouts_outside_the_format_are_refused() {
    let valid = |count: usize, stride: usize, mode: &str, filter: &str| {
        let length = count * stride;
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"extensionsRequired":["EXT_meshopt_compression"],"buffers":[{{"byteLength":8192,"uri":"data:application/octet-stream;base64,{}"}},{{"byteLength":8192}}],"bufferViews":[{{"buffer":1,"byteLength":{length},"extensions":{{"EXT_meshopt_compression":{{"buffer":0,"byteLength":8,"count":{count},"byteStride":{stride},"mode":"{mode}","filter":"{filter}"}}}}}}]}}"#,
            base64(&[0; 8192])
        );
        match read_buffers(json.as_bytes(), standard(), None) {
            Ok(_) => true,
            Err(Error::Malformed(text)) if text == "bufferView 0 compressed data is damaged" => {
                true
            }
            Err(Error::Malformed(text))
                if text == "bufferView 0 compression is invalid"
                    || text == "bufferView 0 has no byteLength" =>
            {
                false
            }
            Err(error) => panic!("{error:?}"),
        }
    };
    assert!(valid(1, 256, "ATTRIBUTES", "NONE"));
    assert!(valid(3, 2, "TRIANGLES", "NONE"));
    assert!(valid(1, 12, "ATTRIBUTES", "EXPONENTIAL"));
    for (count, stride, mode, filter) in [
        (0, 4, "ATTRIBUTES", "NONE"),
        (1, 260, "ATTRIBUTES", "NONE"),
        (1, 6, "ATTRIBUTES", "NONE"),
        (4, 2, "TRIANGLES", "NONE"),
        (3, 1, "INDICES", "NONE"),
        (3, 4, "INDICES", "EXPONENTIAL"),
        (1, 12, "ATTRIBUTES", "OCTAHEDRAL"),
        (1, 4, "ATTRIBUTES", "QUATERNION"),
        (1, 16, "ATTRIBUTES", "COLOR"),
    ] {
        assert!(
            !valid(count, stride, mode, filter),
            "{count} {stride} {mode} {filter}"
        );
    }
}

fn copy_uri() -> String {
    let floats = [0f32, 0., 0., 1., 0., 0., 0., 1., 0., 1., 1., 0.5];
    let mut data: Vec<u8> = floats.iter().flat_map(|v| v.to_le_bytes()).collect();
    data.extend([0u16, 1, 2, 2, 1, 3].iter().flat_map(|v| v.to_le_bytes()));
    format!("{URI}{}", base64(&data))
}

fn quad(buffers: &str, views: &str, extensions: &str) -> Vec<u8> {
    format!(
        r#"{{"asset":{{"version":"2.0"}},{extensions}"buffers":[{buffers}],"bufferViews":[{views}],"accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[0,0,0],"max":[1,1,0.5]}},{{"bufferView":1,"componentType":5123,"count":6,"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#
    )
    .into_bytes()
}

fn plain() -> Vec<u8> {
    let data = quad(
        &format!(r#"{{"byteLength":60,"uri":"{}"}}"#, copy_uri()),
        r#"{"buffer":0,"byteLength":48},{"buffer":0,"byteOffset":48,"byteLength":12}"#,
        "",
    );
    payload(&data).unwrap()
}

#[test]
fn compressed_models_give_the_payload_of_plain_ones() {
    let plain = plain();
    let positions = decode_base64(POSITIONS).unwrap();
    let triangles = decode_base64(TRIANGLES).unwrap();
    let packed = [&positions[..], &triangles].concat();
    for name in ["KHR_meshopt_compression", "EXT_meshopt_compression"] {
        let view = |from: usize, len: usize, count: usize, stride: usize, mode: &str, at: usize| {
            format!(
                r#"{{"buffer":1,"byteOffset":{at},"byteLength":{},"extensions":{{"{name}":{{"buffer":0,"byteOffset":{from},"byteLength":{len},"count":{count},"byteStride":{stride},"mode":"{mode}"}}}}}}"#,
                count * stride
            )
        };
        let views = format!(
            "{},{}",
            view(0, positions.len(), 4, 12, "ATTRIBUTES", 0),
            view(positions.len(), triangles.len(), 6, 2, "TRIANGLES", 48)
        );
        let first = format!(
            r#"{{"byteLength":{},"uri":"data:application/octet-stream;base64,{}"}}"#,
            packed.len(),
            base64(&packed)
        );
        let extensions = format!(r#""extensionsUsed":["{name}"],"extensionsRequired":["{name}"],"#);
        for second in [
            r#"{"byteLength":60}"#.to_owned(),
            format!(
                r#"{{"byteLength":60,"uri":"copy.bin","extensions":{{"{name}":{{"fallback":true}}}}}}"#
            ),
        ] {
            let json = quad(&format!("{first},{second}"), &views, &extensions);
            assert_eq!(payload(&json).unwrap(), plain, "{name} {second}");
        }
    }
}

const ALL: usize = 1 << 27;
const INT: usize = i32::MAX as usize;
const LONG: usize = i64::MAX as usize;

type Fields = BTreeMap<&'static str, String>;

struct Quad {
    packed: Fields,
    length: usize,
    triangles: String,
    first: Fields,
    second: Fields,
    more: String,
    is_required: bool,
}

fn object(fields: &Fields) -> String {
    let members: Vec<_> = fields.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect();
    format!("{{{}}}", members.join(","))
}

fn compressed(at: usize, length: usize, packed: &Fields) -> String {
    format!(
        r#"{{"buffer":1,"byteOffset":{at},"byteLength":{length},"extensions":{{"EXT_meshopt_compression":{}}}}}"#,
        object(packed)
    )
}

fn packed(from: usize, length: usize, [count, stride]: [usize; 2], mode: &str) -> Fields {
    [
        ("buffer", 0),
        ("byteOffset", from),
        ("byteLength", length),
        ("count", count),
        ("byteStride", stride),
    ]
    .map(|(key, value)| (key, value.to_string()))
    .into_iter()
    .chain([("mode", format!("\"{mode}\""))])
    .collect()
}

fn buffer(data: &[u8]) -> Fields {
    let uri = format!("\"{URI}{}\"", base64(data));
    [("byteLength", data.len().to_string()), ("uri", uri)].into()
}

fn stored() -> [Vec<u8>; 2] {
    [POSITIONS, TRIANGLES].map(|text| decode_base64(text).unwrap())
}

impl Quad {
    fn new() -> Self {
        let [positions, triangles] = stored();
        let order = packed(positions.len(), triangles.len(), [6, 2], "TRIANGLES");
        Self {
            packed: packed(0, positions.len(), [4, 12], "ATTRIBUTES"),
            length: 48,
            triangles: compressed(48, 12, &order),
            first: buffer(&[positions, triangles].concat()),
            second: [("byteLength", "60".into())].into(),
            more: String::new(),
            is_required: true,
        }
    }

    fn with_copy() -> Self {
        let mut quad = Self::new();
        quad.is_required = false;
        quad.second.insert("uri", format!("\"{}\"", copy_uri()));
        quad
    }

    fn with_packed(mut self, key: &'static str, value: impl ToString) -> Self {
        self.packed.insert(key, value.to_string());
        self
    }

    fn first(mut self, key: &'static str, value: impl ToString) -> Self {
        self.first.insert(key, value.to_string());
        self
    }

    fn second(mut self, key: &'static str, value: impl ToString) -> Self {
        self.second.insert(key, value.to_string());
        self
    }

    fn data(&self) -> Vec<u8> {
        let lists: &[&str] = if self.is_required {
            &["Used", "Required"]
        } else {
            &["Used"]
        };
        let extensions: String = lists
            .iter()
            .map(|list| format!(r#""extensions{list}":["EXT_meshopt_compression"],"#))
            .collect();
        quad(
            &format!("{},{}", object(&self.first), object(&self.second)),
            &format!(
                "{},{}{}",
                compressed(0, self.length, &self.packed),
                self.triangles,
                self.more
            ),
            &extensions,
        )
    }

    fn read(&self) -> Result<Vec<u8>, Error> {
        payload(&self.data())
    }

    #[track_caller]
    fn assert_refused(&self, options: Options, is_limit: bool) {
        let error = read(&self.data(), options).unwrap_err();
        let expected = match error {
            Error::Malformed(_) => !is_limit,
            Error::LimitExceeded(_) => is_limit,
            _ => false,
        };
        assert!(expected, "{error:?}");
    }
}

#[test]
fn the_copy_is_read_when_the_extension_is_optional() {
    let plain = plain();
    let damaged = base64(&vec![0; stored().concat().len()]);
    let tagged = r#"{"EXT_meshopt_compression":{"fallback":true}}"#;
    let mut silent = Quad::with_copy();
    silent.first.remove("uri");
    for (name, quad) in [
        ("intact", Quad::with_copy()),
        (
            "damaged",
            Quad::with_copy().first("uri", format!("\"{URI}{damaged}\"")),
        ),
        (
            "unknown filter",
            Quad::with_copy().with_packed("filter", r#""FUTURE""#),
        ),
        (
            "missing file",
            Quad::with_copy().first("uri", r#""packed.bin""#),
        ),
        ("no data", silent),
        (
            "tagged copy",
            Quad::with_copy().second("extensions", tagged),
        ),
    ] {
        assert_eq!(quad.read().as_ref(), Ok(&plain), "{name}");
    }
}

#[test]
fn missing_data_is_an_error_where_it_is_needed() {
    let missing = r#""packed.bin""#;
    let mut silent = Quad::new();
    silent.first.remove("uri");
    let mut alone = Quad::with_copy();
    alone.second.remove("uri");
    assert!(alone.read().is_ok());
    let mut shared = Quad::with_copy().first("uri", missing);
    shared.more = r#",{"buffer":0,"byteLength":4}"#.into();
    for (name, quad) in [
        ("packed file", Quad::new().first("uri", missing)),
        ("no data", silent),
        ("copy", Quad::with_copy().second("uri", r#""copy.bin""#)),
        ("neither", alone.first("uri", missing)),
        ("used by another view", shared),
    ] {
        assert!(quad.read().is_err(), "{name}");
    }
}

#[test]
fn compressed_views_that_do_not_fit_are_refused() {
    for (key, value) in [
        ("byteLength", "4000"),
        ("byteOffset", "4000"),
        ("count", "3"),
        ("byteStride", "16"),
        ("byteStride", "0"),
        ("buffer", "1"),
        ("buffer", "2"),
        ("mode", r#""POINTS""#),
        ("filter", r#""OCTAHEDRAL""#),
        ("filter", "1"),
    ] {
        Quad::new()
            .with_packed(key, value)
            .assert_refused(standard(), false);
    }
    let mut plain = Quad::new();
    plain.triangles = r#"{"buffer":1,"byteOffset":48,"byteLength":12}"#.into();
    plain.assert_refused(standard(), false);
    let short = Quad::new().second("byteLength", 59);
    short.assert_refused(standard(), false);
}

#[test]
fn the_size_after_decompression_is_limited_before_reading() {
    let count = 1 << 24;
    let mut large = Quad::new()
        .with_packed("count", count)
        .second("byteLength", count * 12);
    large.length = count * 12;
    large.triangles = large
        .triangles
        .replace(r#""byteOffset":48"#, r#""byteOffset":0"#);
    large.assert_refused(standard(), true);
    let mut options = standard();
    options.buffer_bytes = stored().concat().len() + 59;
    Quad::new().assert_refused(options, true);
    options.buffer_bytes += 1;
    assert!(read(&Quad::new().data(), options).is_ok());
}

#[test]
fn wrong_sizes_are_refused_in_every_field() {
    let stored = stored()[0].len();
    let values = [0, 1, stored, stored + 1, ALL, ALL + 1, INT, INT + 1, LONG];
    for value in values {
        for key in ["count", "byteStride", "byteLength", "byteOffset"] {
            if (key, value) != ("byteOffset", 0) && (key, value) != ("byteLength", stored) {
                Quad::new()
                    .with_packed(key, value)
                    .assert_refused(standard(), false);
            }
        }
        if value < 60 || value == LONG {
            let quad = Quad::new().second("byteLength", value);
            quad.assert_refused(standard(), false);
        }
        let mut quad = Quad::new()
            .second("byteLength", INT)
            .with_packed("count", value);
        quad.length = if value > LONG / 12 { value } else { value * 12 };
        quad.assert_refused(standard(), (ALL..=INT / 12).contains(&value));
    }
    for value in [60, ALL + 1, INT] {
        assert!(
            Quad::new().second("byteLength", value).read().is_ok(),
            "{value}"
        );
    }
}

#[test]
fn many_views_of_one_piece_share_the_limit_of_the_file() {
    let count = 1 << 16;
    let size = count * 4;
    let mut zeros = vec![0xA1];
    zeros.resize(1 + count / 256, 0xAA);
    zeros.resize(zeros.len() + 24, 0);
    let mut options = standard();
    options.buffer_bytes = 4 * size + 1000;
    let model = |copies: usize| {
        let data = stored().concat();
        let view = packed(data.len(), zeros.len(), [count, 4], "ATTRIBUTES");
        let mut quad = Quad::new().second("byteLength", size);
        quad.first = buffer(&[&data[..], &zeros].concat());
        quad.more = format!(",{}", compressed(0, size, &view)).repeat(copies);
        quad
    };
    assert!(read(&model(4).data(), options).is_ok());
    for copies in [5, 1000] {
        model(copies).assert_refused(options, true);
    }
}
