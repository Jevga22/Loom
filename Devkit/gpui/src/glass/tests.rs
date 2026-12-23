use super::{
    cache::{Cache, MAX_ENTRIES},
    decode::{MAGIC, MAX_STEPS, decode},
    table::{self, ENTRIES, Kind, Slot},
};
use gpui::{BackdropEffect, EffectBinding, EffectContents, EffectImage, EffectStep};
use std::rc::Rc;

#[derive(Default, Clone)]
struct Words(Vec<u8>);

impl Words {
    fn word(mut self, value: u32) -> Self {
        self.0.extend(value.to_le_bytes());
        self
    }

    fn words(self, values: &[u32]) -> Self {
        values.iter().fold(self, |out, &value| out.word(value))
    }

    fn scalars(self, values: &[f32]) -> Self {
        values
            .iter()
            .fold(self, |out, value| out.word(value.to_bits()))
    }

    fn add(mut self, other: &Words) -> Self {
        self.0.extend(&other.0);
        self
    }

    fn floats(self, kind: u32, count: u32) -> Self {
        self.words(&[kind, count])
            .scalars(&vec![0.; count as usize])
    }
}

fn header(textures: u32, images: u32, steps: u32) -> Words {
    Words::default()
        .word(MAGIC)
        .scalars(&[0., 0., 64., 64.])
        .words(&[textures, images, steps])
}

fn compute(entry: [u32; 2], target: [u32; 3], workgroups: [u32; 2], bindings: &[Words]) -> Words {
    let start = Words::default()
        .word(0)
        .words(&entry)
        .words(&target)
        .words(&workgroups);
    bindings
        .iter()
        .fold(start.word(bindings.len() as u32), Words::add)
}

fn draw(entry: [u32; 2], target: [u32; 3], area: Option<[f32; 4]>, bindings: &[Words]) -> Words {
    let start = Words::default()
        .word(1)
        .words(&entry)
        .words(&target)
        .words(&[1, 0, 3, u32::from(area.is_some())]);
    let start = start
        .scalars(&area.unwrap_or_default())
        .word(bindings.len() as u32);
    bindings.iter().fold(start, Words::add)
}

fn bind(words: &[u32]) -> Words {
    Words::default().words(words)
}

fn uniform(count: u32) -> Words {
    Words::default().floats(5, count)
}

fn pixels(id: u32, value: u8) -> Words {
    Words::default()
        .words(&[id, 0, 2, 3, 3, 1, 0, 6])
        .add(&Words(vec![value, 2, 3, 4, 5, 6, 0, 0]))
}

fn field(id: u32) -> Words {
    let step = compute([6, 18], [2, 0, 0], [1, 1], &[uniform(16), bind(&[7])]);
    Words::default()
        .words(&[id, 0, 8, 8, 1, 1, 1, 0, 1])
        .add(&step)
}

fn capture(target: [u32; 3], source: &[u32]) -> Words {
    compute(
        [4, 10],
        target,
        [2, 2],
        &[bind(source), bind(&[7]), uniform(16), bind(&[4])],
    )
}

fn body(area: Option<[f32; 4]>) -> Words {
    draw(
        [1, 1],
        [0, 0, 0],
        area,
        &[
            bind(&[1, 0]),
            bind(&[4]),
            uniform(332),
            uniform(52),
            bind(&[3, 0]),
            uniform(4),
        ],
    )
}

fn program() -> Words {
    header(1, 2, 2)
        .words(&[16, 16, 0, 2])
        .add(&field(7))
        .add(&pixels(8, 1))
        .add(&capture([1, 0, 0], &[0]))
        .add(&body(Some([1., 2., 30., 40.])))
}

fn read(words: &Words) -> Option<BackdropEffect> {
    decode(&words.0, &mut Cache::default())
}

fn image(effect: &BackdropEffect) -> Rc<EffectImage> {
    match &effect.steps[1].bindings()[4] {
        EffectBinding::Image(image) => image.clone(),
        _ => panic!("no image"),
    }
}

#[test]
fn valid_program_decodes() {
    let effect = read(&program()).expect("valid");
    assert_eq!(effect.textures.len(), 1);
    assert_eq!(effect.steps.len(), 2);
    assert!(matches!(
        effect.steps[0],
        EffectStep::Compute {
            entry: "lg_capture",
            workgroups: [2, 2],
            ..
        }
    ));
    assert!(matches!(
        effect.steps[1],
        EffectStep::Draw {
            fragment: "glass_frag",
            area: Some(_),
            ..
        }
    ));
    assert!(matches!(
        image(&effect).contents,
        EffectContents::Steps { .. }
    ));
    assert_eq!(effect.bounds.size.width.0, 64.);
}

#[test]
fn every_truncation_and_extension_is_rejected() {
    let words = program();
    for length in 0..words.0.len() {
        assert!(
            decode(&words.0[..length], &mut Cache::default()).is_none(),
            "{length}"
        );
    }
    assert!(read(&words.clone().word(0)).is_none());
}

#[test]
fn random_corruption_never_panics() {
    let words = program();
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let mut cache = Cache::default();
    let special = [
        0,
        1,
        2,
        3,
        7,
        16,
        64,
        255,
        16384,
        16385,
        0x7fff_ffff,
        0x7f80_0000,
        0x7fc0_0000,
        u32::MAX,
    ];
    for _ in 0..200_000 {
        let mut bytes = words.0.clone();
        for _ in 0..1 + next(4) {
            match next(3) {
                0 => {
                    let at = next(bytes.len());
                    bytes[at] ^= 1 << next(8);
                }
                1 => {
                    let at = next(bytes.len().div_ceil(4)) * 4;
                    if let Some(word) = bytes.get_mut(at..at + 4) {
                        word.copy_from_slice(&special[next(special.len())].to_le_bytes());
                    }
                }
                _ => bytes.truncate(1 + next(bytes.len())),
            }
        }
        decode(&bytes, &mut cache);
    }
    for _ in 0..2_000 {
        let mut bytes = MAGIC.to_le_bytes().to_vec();
        bytes.extend((0..next(256)).map(|_| next(256) as u8));
        assert!(decode(&bytes, &mut cache).is_none());
    }
}

fn one(textures: &[[u32; 4]], step: Words) -> Words {
    let start = header(textures.len() as u32, 0, 1);
    textures
        .iter()
        .fold(start, |out, texture| out.words(texture))
        .add(&step)
}

#[test]
fn rejects_each_bad_field() {
    let rgba = [16, 16, 0, 2];
    assert!(read(&one(&[rgba], capture([1, 0, 0], &[0]))).is_some());
    let bad = [
        one(&[[0, 16, 0, 1]], capture([1, 0, 0], &[0])),
        one(&[[16385, 16, 0, 1]], capture([1, 0, 0], &[0])),
        one(&[[16, 16, 4, 1]], capture([1, 0, 0], &[0])),
        one(&[[16, 16, 0, 0]], capture([1, 0, 0], &[0])),
        one(&[[16, 16, 0, 6]], capture([1, 0, 0], &[0])),
        one(&[[16, 16, 1, 1]], capture([1, 0, 0], &[0])),
        one(&[rgba], capture([1, 1, 0], &[0])),
        one(&[rgba], capture([1, 0, 2], &[0])),
        one(&[rgba], capture([0, 0, 0], &[0])),
        one(&[rgba], capture([2, 0, 0], &[0])),
        one(&[rgba], capture([1, 0, 0], &[1, 0])),
        one(&[rgba], capture([1, 0, 0], &[2, 0, 0])),
        one(&[rgba], capture([1, 0, 0], &[2, 0, 2])),
        one(&[rgba], capture([1, 0, 0], &[3, 0])),
        one(
            &[rgba],
            compute(
                [4, 10],
                [1, 0, 0],
                [0, 2],
                &[bind(&[0]), bind(&[7]), uniform(16), bind(&[4])],
            ),
        ),
        one(
            &[rgba],
            compute(
                [4, 10],
                [1, 0, 0],
                [3000, 2],
                &[bind(&[0]), bind(&[7]), uniform(16), bind(&[4])],
            ),
        ),
        one(
            &[rgba],
            compute(
                [4, 10],
                [1, 0, 0],
                [2, 2],
                &[bind(&[0]), bind(&[7]), uniform(12), bind(&[4])],
            ),
        ),
        one(
            &[rgba],
            compute(
                [4, 10],
                [1, 0, 0],
                [2, 2],
                &[bind(&[0]), bind(&[7]), uniform(16)],
            ),
        ),
        one(
            &[rgba],
            compute(
                [4, 10],
                [1, 0, 0],
                [2, 2],
                &[bind(&[4]), bind(&[7]), uniform(16), bind(&[4])],
            ),
        ),
        one(&[rgba], compute([4, 1], [1, 0, 0], [2, 2], &[])),
        one(&[rgba], compute([9, 10], [1, 0, 0], [2, 2], &[])),
        one(&[], body(None)),
        one(&[rgba], body(None)),
        one(&[rgba], body(Some([0., 0., -1., 4.]))),
        one(&[rgba], body(Some([f32::NAN, 0., 1., 4.]))),
    ];
    for (number, words) in bad.iter().enumerate() {
        assert!(read(words).is_none(), "{number}");
    }
}

#[test]
fn rejects_unbounded_shader_loops() {
    let step = |values: &[f32], binding: u32, entry: u32, extra: &[Words]| {
        let data = Words::default()
            .words(&[binding, values.len() as u32])
            .scalars(values);
        let mut bindings = vec![data, bind(&[7])];
        bindings.extend_from_slice(extra);
        compute([6, entry], [1, 0, 0], [1, 1], &bindings)
    };
    let scalar = [16, 16, 2, 1];
    let path = |count: f32| {
        let mut segments = vec![0.; 8196];
        segments[0] = count;
        one(&[scalar], step(&segments, 6, 14, &[]))
    };
    assert!(read(&path(2048.)).is_some());
    assert!(read(&path(2049.)).is_none());
    assert!(read(&path(f32::NAN)).is_none());
    let blur = |sigma: f32| {
        let mut params = vec![0.; 16];
        params[2] = sigma;
        one(&[scalar, scalar], step(&params, 5, 15, &[bind(&[1, 1])]))
    };
    assert!(read(&blur(4.)).is_some());
    assert!(read(&blur(1e9)).is_none());
    let glass = |count: f32| {
        let mut values = vec![0.; 332];
        values[130] = count;
        let values = Words::default().words(&[5, 332]).scalars(&values);
        let bindings = [
            bind(&[0]),
            bind(&[4]),
            values,
            uniform(52),
            bind(&[0]),
            uniform(4),
        ];
        one(
            &[],
            draw([1, 1], [0, 0, 0], Some([0., 0., 8., 8.]), &bindings),
        )
    };
    assert!(read(&glass(16.)).is_some());
    assert!(read(&glass(17.)).is_none());
}

#[test]
fn rejects_counts_that_do_not_fit() {
    for words in [
        header(u32::MAX, 0, 0),
        header(0, u32::MAX, 0),
        header(0, 0, u32::MAX),
        header(64, 0, 0),
    ] {
        assert!(read(&words).is_none());
    }
    assert!(read(&header(0, 0, MAX_STEPS as u32 + 1).add(&Words(vec![0; 64 << 10]))).is_none());
    let huge = header(2, 0, 0)
        .words(&[16384, 16384, 1, 1])
        .words(&[16384, 16384, 1, 1]);
    assert!(read(&huge).is_none());
    assert!(read(&header(0, 0, 0)).is_some());
}

#[test]
fn image_steps_cannot_reach_the_frame_or_later_images() {
    let with = |target: [u32; 3], source: &[u32]| {
        let step = capture(target, source);
        header(0, 1, 0)
            .words(&[1, 0, 8, 8, 0, 1, 1, 0, 1])
            .add(&step)
    };
    assert!(read(&with([2, 0, 0], &[0])).is_none());
    assert!(read(&with([2, 0, 0], &[3, 0])).is_none());
    assert!(read(&with([0, 0, 0], &[4])).is_none());
    let twice = header(0, 2, 0).add(&pixels(3, 1)).add(&pixels(3, 2));
    assert!(read(&twice).is_none());
}

#[test]
fn images_are_reused_until_the_definition_changes() {
    let mut cache = Cache::default();
    let first = decode(&program().0, &mut cache).unwrap();
    let again = decode(&program().0, &mut cache).unwrap();
    assert!(Rc::ptr_eq(&image(&first), &image(&again)));
    let only = |id, value| header(0, 1, 0).add(&pixels(id, value));
    let kept = cache.totals();
    decode(&only(8, 1).0, &mut cache).unwrap();
    assert_eq!(cache.totals(), kept);
    decode(&only(8, 9).0, &mut cache).unwrap();
    assert_eq!(cache.totals(), kept);
    assert!(decode(&only(9, 1).word(0).0, &mut cache).is_none());
    assert_eq!(cache.totals(), kept);
    for id in 100..400 {
        decode(&only(id, 1).0, &mut cache).unwrap();
    }
    assert_eq!(cache.totals().0, MAX_ENTRIES);
    for id in 1000..1020 {
        let large = header(0, 1, 0).words(&[id, 0, 4096, 4096, 1, 1, 1, 0, 0]);
        decode(&large.0, &mut cache).unwrap();
        assert!(cache.totals().1 <= super::cache::MAX_COST);
    }
}

#[cfg(feature = "desktop")]
pub(crate) fn cached_image() -> Rc<EffectImage> {
    image(&super::decode(&program().0).unwrap())
}

#[test]
fn pixel_cache_reuses_the_upload_without_copying_its_bytes_into_the_key() {
    let program = |width, height, value, padding| {
        header(1, 1, 2)
            .words(&[16, 16, 0, 2])
            .words(&[8, 0, width, height, 3, 1, 0, 6])
            .add(&Words(vec![1, 2, 3, 4, 5, value, 0, padding]))
            .add(&capture([1, 0, 0], &[0]))
            .add(&body(Some([1., 2., 30., 40.])))
    };
    let mut cache = Cache::default();
    let mut read = |words: Words| image(&decode(&words.0, &mut cache).unwrap());
    let first = read(program(2, 3, 6, 0));
    assert!(Rc::ptr_eq(&first, &read(program(2, 3, 6, 0))));
    let changed = read(program(2, 3, 7, 0));
    assert!(!Rc::ptr_eq(&first, &changed));
    let resized = read(program(3, 2, 7, 0));
    assert!(!Rc::ptr_eq(&changed, &resized));
    let repadded = read(program(3, 2, 7, 1));
    assert!(!Rc::ptr_eq(&resized, &repadded));
    assert_eq!(cache.totals(), (1, 38));
    assert_eq!(cache.definition_bytes(8), 2);
}

#[test]
fn image_using_a_changed_image_is_rebuilt() {
    let mask = |value| {
        let step = compute(
            [6, 20],
            [2, 0, 0],
            [1, 1],
            &[uniform(16), bind(&[7]), bind(&[3, 0])],
        );
        let user = Words::default()
            .words(&[2, 0, 8, 8, 1, 1, 1, 0, 1])
            .add(&step);
        let sampled = draw(
            [7, 22],
            [0, 0, 0],
            Some([0., 0., 8., 8.]),
            &[bind(&[0]), bind(&[3, 1]), uniform(4)],
        );
        header(0, 2, 1)
            .add(&pixels(1, value))
            .add(&user)
            .add(&sampled)
    };
    let used = |effect: BackdropEffect| match &effect.steps[0].bindings()[1] {
        EffectBinding::Image(image) => image.clone(),
        _ => panic!("no image"),
    };
    let mut cache = Cache::default();
    let first = used(decode(&mask(1).0, &mut cache).unwrap());
    assert!(Rc::ptr_eq(
        &first,
        &used(decode(&mask(1).0, &mut cache).unwrap())
    ));
    assert!(!Rc::ptr_eq(
        &first,
        &used(decode(&mask(2).0, &mut cache).unwrap())
    ));
}

#[test]
fn table_matches_the_shared_text() {
    let mut rows = 0;
    for line in include_str!("table.txt")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
    {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [shader, number, kind, vertex, name, files, variants, format] = fields[..] else {
            panic!("{line}");
        };
        let (shader, number) = (shader.parse().unwrap(), number.parse().unwrap());
        let entry = table::entry(shader, number).unwrap_or_else(|| panic!("{line}"));
        match entry.kind {
            Kind::Compute(compute) => assert_eq!((kind, vertex, name), ("compute", "-", compute)),
            Kind::Draw(a, b) => assert_eq!((kind, vertex, name), ("draw", a, b)),
        }
        let module = table::shader(shader).unwrap();
        let files: String = files
            .split('+')
            .map(|file| {
                std::fs::read_to_string(format!("{}/src/glass/{file}", env!("CARGO_MANIFEST_DIR")))
                    .unwrap()
            })
            .collect();
        let files = files.replace("DST_FORMAT", format);
        assert!(module.source.ends_with(&files), "{line}");
        let prefixed = module.source.len() > files.len();
        assert_eq!(prefixed, variants != "none", "{line}");
        assert_eq!(
            module.half_source.is_some(),
            variants == "half+full",
            "{line}"
        );
        rows += 1;
    }
    assert_eq!(rows, ENTRIES.len());
}

fn words_of(module: &naga::Module, ty: naga::Handle<naga::Type>) -> usize {
    module.types[ty].inner.size(module.to_ctx()) as usize / 4
}

#[test]
fn slots_cover_what_each_entry_uses() {
    for entry in ENTRIES {
        let shader = table::shader(entry.shader).unwrap();
        for source in [Some(shader.source), shader.half_source]
            .into_iter()
            .flatten()
        {
            let module =
                naga::front::wgsl::parse_str(source).unwrap_or_else(|error| panic!("{error}"));
            let info = naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::SHADER_FLOAT16,
            )
            .validate(&module)
            .unwrap_or_else(|error| panic!("{}: {error:?}", shader.label));
            let names = match entry.kind {
                Kind::Compute(name) => vec![name],
                Kind::Draw(vertex, fragment) => vec![vertex, fragment],
            };
            for name in names {
                let index = module
                    .entry_points
                    .iter()
                    .position(|point| point.name == name)
                    .expect(name);
                let used = info.get_entry_point(index);
                for (handle, variable) in module.global_variables.iter() {
                    let Some(binding) = &variable.binding else {
                        continue;
                    };
                    if used[handle].is_empty() {
                        continue;
                    }
                    let slot = entry.slots[binding.binding as usize];
                    let fits = match (&module.types[variable.ty].inner, slot, variable.space) {
                        (naga::TypeInner::Sampler { .. }, Slot::Sampler, _) => true,
                        (naga::TypeInner::Image { class, .. }, slot, _) => matches!(
                            (class, slot),
                            (naga::ImageClass::Storage { .. }, Slot::Output(_))
                                | (
                                    naga::ImageClass::Sampled { .. },
                                    Slot::Sampled | Slot::Loaded
                                )
                        ),
                        (_, Slot::Uniform(length), naga::AddressSpace::Uniform) => {
                            length >= words_of(&module, variable.ty)
                        }
                        (_, Slot::Storage(length), naga::AddressSpace::Storage { .. }) => {
                            length >= words_of(&module, variable.ty)
                        }
                        _ => false,
                    };
                    assert!(fits, "{name} binding {} {slot:?}", binding.binding);
                }
            }
        }
    }
}

#[cfg(feature = "capture")]
pub(crate) fn shift_program(side: u32, shift: f32) -> Vec<u8> {
    let area = [0., 0., side as f32, side as f32];
    let params = |x: f32| Words::default().words(&[5, 4]).scalars(&[x, 0., 0., 0.]);
    let keep = draw(
        [7, 21],
        [1, 0, 0],
        None,
        &[bind(&[0]), bind(&[1, 1]), params(shift)],
    );
    let mix = draw(
        [7, 22],
        [0, 0, 0],
        Some(area),
        &[bind(&[0]), bind(&[1, 0]), params(0.)],
    );
    let header = Words::default()
        .word(MAGIC)
        .scalars(&area)
        .words(&[2, 0, 2]);
    let texture = [side, side, 0, 1];
    header
        .words(&texture)
        .words(&texture)
        .add(&keep)
        .add(&mix)
        .0
}

#[test]
fn programs_from_swift_decode() {
    let Some(folder) = std::env::var_os("LOOM_GLASS_PROGRAMS") else {
        return;
    };
    let mut cache = Cache::default();
    let mut seen = 0;
    for file in std::fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "bin") {
            let bytes = std::fs::read(&path).unwrap();
            for round in 0..2 {
                assert!(decode(&bytes, &mut cache).is_some(), "{path:?} {round}");
            }
            seen += 1;
        }
    }
    assert!(seen > 0);
}
