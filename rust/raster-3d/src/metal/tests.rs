use super::commands::*;
use super::pipelines::Pipeline;
use super::*;
use crate::{
    Binding, Coverage, Emitter, Filter, Glyph, GlyphMaterial, GrassBlade, GrassField, Instance, Mesh, Panel, ParticleCard, PointLight,
    Texture, Vertex, WrapMode,
};
use std::sync::Arc;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn vertex() -> Vertex {
    Vertex { position: [2., 3., 4.], normal: [0.5, -1., 1.], color: 0xff402010, uv: [0.5, 0.25] }
}

fn shape() -> Mesh {
    Mesh::new(vec![vertex(); 3], vec![2, 0, 1]).unwrap()
}

fn model() -> Mesh {
    let binding = Binding { joints: [0, 1, 0, 0], weights: [0.25, 0.75, 0., 0.], card: [-17, 22] };
    Mesh::model(vec![vertex(); 3], vec![0, 1, 2], vec![binding; 3]).unwrap()
}

fn scene(items: Vec<Instance>) -> Scene {
    let mut scene = Scene::default();
    scene.view.view_proj = [[0.1, 0., 0., 0.], [0., 0.1, 0., 0.], [0., 0., 0.1, 0.], [0., 0., 0., 1.]];
    scene.instances = items;
    scene
}

fn item(mesh: &Mesh, surface: Surface) -> Instance {
    Instance { mesh: mesh.clone(), transform: IDENTITY, color: 0x87654321, surface }
}

fn shot(size: [usize; 2]) -> Shot {
    Shot { size, ..Shot::default() }
}

fn drawn(scene: &Scene) -> Arc<Draw> {
    Frames::default().draw(scene, &shot([40, 50])).unwrap().clone()
}

fn steps(draw: &Draw) -> String {
    let commands = draw.commands();
    let steps = commands.iter().zip(&commands[1..]).filter_map(|steps| {
        Some(match steps.0 {
            Command::Pass(Pass { depth: Some(Slot::Shadow), .. }) if *steps.1 == Command::End => return None,
            Command::Pass(pass) => format!("{:?}:", pass.resolve.or(pass.colors[0]).or(pass.depth)?),
            Command::Pipeline(pipeline) => format!("{pipeline:?}"),
            Command::Raster { cull, .. } => format!("{cull:?}"),
            Command::Scissor { top, height, .. } => format!("{top}+{height}"),
            Command::Indexed { count, instances } => format!("{count}x{instances}"),
            Command::Draw { vertices, instances } => format!("{vertices}x{instances}"),
            _ => return None,
        })
    });
    steps.collect::<Vec<_>>().join(" ")
}

fn records(draw: &Draw) -> usize {
    let mut commands = draw.commands().iter();
    commands
        .find_map(|command| match command {
            Command::Buffer { stage: Stage::Vertex, index: 1, offset, .. } => Some(*offset),
            _ => None,
        })
        .unwrap()
}

#[test]
fn instances_of_one_mesh_are_one_draw_wherever_they_stand_in_the_document() {
    let [first, second] = [shape(), shape()];
    let plain = || Surface::new(1, 0, 0);
    let draw = drawn(&scene(vec![item(&first, plain()), item(&second, plain()), item(&first, plain())]));
    assert_eq!(steps(&draw), "Screen: Mesh Back 3x2 3x1");
    assert_eq!(draw.bytes().len(), UNIFORMS + 3 * 80);
    assert_eq!(draw.resources().iter().map(Resource::id).collect::<Vec<_>>(), [first.0.id, second.0.id]);
    let pipelines = draw.commands().iter().filter(|command| matches!(command, Command::Pipeline(_)));
    assert_eq!(pipelines.count(), 1);
    assert_eq!(draw.commands()[0], Command::Surface { size: [40, 50], linear: false, is_read: false, keeps: 0 });
}

#[test]
fn what_nobody_sees_is_left_out_and_the_triangles_stay_within_the_limit() {
    let mut far = item(&shape(), Surface::new(1, 0, 0));
    far.transform[3] = [90., 0., 0., 1.];
    let mut scene = scene(vec![item(&shape(), Surface::new(1, 0, 0)), far, item(&shape(), Surface::new(1, 0, 0))]);
    assert_eq!(steps(&drawn(&scene)), "Screen: Mesh Back 3x1 3x1");
    scene.view.triangles = 1;
    assert_eq!(steps(&drawn(&scene)), "Screen: Mesh Back 3x1");
    scene.view.triangles = 0;
    assert_eq!(steps(&drawn(&scene)), "Screen:");
}

#[test]
fn models_share_geometry_and_keep_joints_and_materials_separate() {
    let mesh = model();
    let mut bone = IDENTITY;
    bone[3][0] = 9.;
    let mut surface = Surface::new(2, 137, 87);
    surface.culls = false;
    surface.wrap = crate::Wrap { u: crate::WrapMode::Clamp, v: crate::WrapMode::Mirror };
    surface.texture = Some(Texture::new(1, 1, vec![11, 22, 33, 255]).unwrap());
    let posed = |pose: &[crate::Matrix]| mesh.posed(Arc::from(pose)).unwrap();
    let mut scene = scene(vec![
        item(&posed(&[IDENTITY, bone]), surface.clone()),
        item(&posed(&[bone]), Surface::new(1, 0, 0)),
    ]);
    scene.view.light.points.push(PointLight { position: [3., 2., 1.], range: 42., color: [0.5; 3] });
    let draw = drawn(&scene);
    assert_eq!(steps(&draw), "Screen: Model None 3x1 Back 3x1");
    let bytes = draw.bytes();
    let start = records(&draw);
    assert_eq!(word(bytes, 14 * 16 + 12), 42f32.to_bits());
    assert_eq!(word(bytes, 18 * 16), 0.5f32.to_bits());
    assert_eq!(word(bytes, start + 64), 0x87654321);
    assert_eq!(word(bytes, start + 68), 2 | 4 | 8 | 16 | 32 | 137 << 8 | 87 << 16);
    assert_eq!([word(bytes, start + 72), word(bytes, start + 76)], [0, 2]);
    assert_eq!([word(bytes, start + 152), word(bytes, start + 156)], [2, 1]);
    let joints = Command::Buffer {
        stage: Stage::Vertex,
        index: 3,
        offset: start + 160,
        stride: 64,
        count: 3,
    };
    assert!(draw.commands().contains(&joints));
    assert_eq!(word(bytes, start + 160 + 64 + 48), 9f32.to_bits());
    assert!(draw.commands().contains(&Command::Sampler { index: 1, sampler: Sampler::of(surface.wrap) }));
    let upload = Resource::Mesh(mesh).upload().unwrap();
    let vertices = &upload.bytes;
    assert_eq!((upload.shape, vertices.len()), ([0, 64, 3, 3, 0], 3 * 64 + 12));
    assert_eq!(word(vertices, 12), 0.5f32.to_bits());
    assert_eq!(word(vertices, 28), 0.25f32.to_bits());
    assert_eq!(word(vertices, 36), 0.75f32.to_bits());
    assert_eq!(word(vertices, 48), 1 << 16);
    assert_eq!(word(vertices, 56), 22 << 16 | 0xffef);
    assert_eq!(word(vertices, 60), !vertex().color);
    let picture = Resource::Texture(surface.texture.unwrap()).upload().unwrap();
    assert_eq!((picture.shape, picture.bytes), ([70, 1, 1, 1, 1], vec![11, 22, 33, 255]));
}

#[test]
fn see_through_models_draw_their_solid_part_first_and_then_from_far_to_near() {
    let mesh = model();
    let mut scene = scene(Vec::new());
    scene.view.eye = [0.; 3];
    for (z, culls) in [(-3., true), (0., true), (0., true), (1., false)] {
        let mut one = item(&mesh, Surface { coverage: Coverage::Blend, culls, ..Surface::new(1, 1, 1) });
        one.transform[3][2] = z;
        scene.instances.push(one);
    }
    let draw = drawn(&scene);
    let solid = "Screen: ModelCut Back 3x3 None 3x1";
    let clear = "ModelClear Front 3x1 Back 3x1 3x1 3x1 3x1";
    assert_eq!(steps(&draw), format!("{solid} {clear}"));
    let start = records(&draw);
    let first = draw.commands().iter().filter_map(|command| match command {
        Command::Buffer { stage: Stage::Vertex, index: 1, offset, .. } => Some((offset - start) / 80),
        _ => None,
    });
    assert_eq!(first.collect::<Vec<_>>(), [0, 3, 1, 2, 0]);
}

#[test]
fn a_masked_model_keeps_its_cutoff_and_a_glow_its_colour() {
    let mut surface = Surface { coverage: Coverage::Mask(0.5), emission: [1., 2., 3.], ..Surface::new(1, 1, 1) };
    surface.emission_texture = Some(Texture::new(1, 1, vec![123, 20, 1, 255]).unwrap());
    let draw = drawn(&scene(vec![item(&model(), surface)]));
    assert_eq!(steps(&draw), "Screen: ModelCut Back 3x1");
    let offset = draw.commands().iter().find_map(|command| match command {
        Command::Buffer { stage: Stage::Fragment, index: 4, offset, .. } => Some(*offset),
        _ => None,
    });
    let offset = offset.unwrap();
    assert!(offset.is_multiple_of(256));
    let values: [f32; 8] = std::array::from_fn(|i| f32::from_bits(word(draw.bytes(), offset + i * 4)));
    assert_eq!(values, [1., 2., 3., 0., 0.5 - 0.001, 0., 1., 1.]);
}

#[test]
fn letters_come_as_one_sheet_that_stays_until_another_letter_comes() {
    let mut surface = Surface::new(3, 0, 0);
    surface.glyph = Some(0);
    let mut scene = scene(vec![item(&shape(), surface)]);
    let mut glyph = GlyphMaterial::default();
    glyph.codes = vec![35, 128];
    glyph.weight = 2;
    glyph.live.light = 0.25;
    scene.detail.glyphs.push(glyph);
    let mut frames = Frames::default();
    assert!(frames.draw(&scene, &shot([32, 32])).is_err());
    assert!(frames.shown().is_none());
    scene.detail.letters = vec![None; 768];
    scene.detail.letters[2 * 256 + 35] = Some(Glyph::new(&[7; 2560]).unwrap());
    scene.detail.letters[2 * 256 + 128] = Some(Glyph::new(&[9; 2560]).unwrap());
    let draw = frames.draw(&scene, &shot([32, 32])).unwrap().clone();
    assert_eq!(steps(&draw), "Screen: MeshLetters Back 3x1");
    let table = records(&draw) + 80;
    let bytes = draw.bytes();
    assert_eq!(word(bytes, table + 28), 2f32.to_bits());
    assert_eq!(word(bytes, table + 32), 0x8023);
    assert_eq!(word(bytes, table + 56), 0.25f32.to_bits());
    let sheet = |draw: &Draw| draw.resources().iter().find(|one| matches!(one, Resource::Sheet(_))).cloned().unwrap();
    let first = sheet(&draw);
    let upload = first.upload().unwrap();
    assert_eq!(upload.shape, [10, 40, 64, 474, 7]);
    let layer = |index: usize| upload.bytes[index * 3411..(index + 1) * 3411].iter().max().copied().unwrap();
    assert_eq!([layer(2), layer(188 + 2), layer(282 + 128), layer(282 + 129)], [0, 7, 9, 0]);
    assert_eq!(sheet(frames.draw(&scene, &shot([32, 32])).unwrap()).id(), first.id());
    scene.detail.letters[2 * 256 + 128] = None;
    let fewer = sheet(frames.draw(&scene, &shot([32, 32])).unwrap());
    assert_ne!(fewer.id(), first.id());
    assert_eq!(fewer.upload().unwrap().shape, [10, 40, 64, 282, 7]);
}

#[test]
fn grass_letters_panels_and_sparks_follow_the_surfaces_with_records_of_their_own() {
    let picture = Texture::new(1, 1, vec![255; 4]).unwrap();
    let blade = GrassBlade { root: [1., 2., 3.], height: 0.5, color: 0xff00ff00, glyph: 42 };
    let card = ParticleCard {
        centre: [4., 5., 6.],
        across: [1., 0., 0.],
        along: [0., 1., 0.],
        color: [0.5; 3],
        code: 42,
        lit: true,
        narrow: true,
    };
    let spark = Emitter {
        sprite: picture.clone(),
        place: [7., 0., 0., 1.],
        motion: [0.; 4],
        color: [1.; 4],
        extra: [0., 1., 1., 0.],
        additive: false,
        facing: None,
    };
    let mut scene = scene(vec![item(&shape(), Surface::new(1, 0, 0))]);
    let detail = &mut scene.detail;
    detail.grass = [2, 3].map(|count| GrassField { blades: vec![blade; count], ..GrassField::default() }).into();
    detail.particles = vec![card; 4];
    detail.panels = vec![Panel::new(picture.clone()), Panel { bevel: 0.2, ..Panel::new(picture) }];
    let bright = Emitter { additive: true, ..spark.clone() };
    detail.emitters = vec![spark.clone(), spark.clone(), bright, Emitter { place: [0.; 4], ..spark }];
    let rest = "Panel None 6x1 9600x1 Emitter None 6x2 BrightEmitter 6x1";
    assert_eq!(steps(&drawn(&scene)), format!("Screen: Mesh Back 3x1 {rest}"));
    scene.detail.letters = vec![None; 768];
    scene.detail.letters[42] = Some(Glyph::new(&[7; 2560]).unwrap());
    let draw = drawn(&scene);
    assert_eq!(steps(&draw), format!("Screen: Mesh Back 3x1 Grass None 6x2 6x3 Particle 6x4 {}", rest.replacen(" None", "", 1)));
    let records: Vec<[usize; 3]> = draw
        .commands()
        .iter()
        .filter_map(|command| match *command {
            Command::Buffer { stage: Stage::Vertex, index: 0, offset, stride, count } => Some([offset, stride, count]),
            _ => None,
        })
        .collect();
    assert_eq!(records.iter().map(|record| [record[1], record[2]]).collect::<Vec<_>>(), [[24, 2], [24, 3], [52, 4], [64, 2], [64, 1]]);
    let bytes = draw.bytes();
    assert_eq!([12, 16, 20].map(|at| word(bytes, records[1][0] + 48 + at)), [0.5f32.to_bits(), 0xff00ff00, 42]);
    assert_eq!([0, 48].map(|at| word(bytes, records[2][0] + 156 + at)), [4f32.to_bits(), 42 | 1 << 8 | 1 << 9]);
    assert_eq!([0, 12].map(|at| word(bytes, records[4][0] + at)), [7f32.to_bits(), 1f32.to_bits()]);
}

#[test]
fn primitives_use_signed_normals_and_pack_the_original_material_bytes() {
    let mesh = shape();
    let draw = drawn(&scene((0..=255).map(|i| item(&mesh, Surface::new(1, i, 255 - i))).collect()));
    assert_eq!(steps(&draw), "Screen: Mesh Back 3x256");
    let start = records(&draw);
    for i in 0..=255u32 {
        assert_eq!(word(draw.bytes(), start + i as usize * 80 + 68), 1 | 4 | 8 | i << 8 | (255 - i) << 16);
    }
    let upload = Resource::Mesh(mesh).upload().unwrap();
    assert_eq!(upload.shape, [0, 20, 3, 3, 0]);
    assert_eq!(&upload.bytes[12..16], &[64, 129, 127, 0]);
    assert_eq!(word(&upload.bytes, 16), vertex().color);
    assert_eq!(&upload.bytes[60..], [2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
}

#[test]
fn the_sun_draws_first_and_the_blur_last() {
    let mut scene = scene(vec![item(&shape(), Surface::new(1, 0, 0)), item(&model(), Surface::new(1, 0, 0))]);
    scene.view.light.projection = Some(crate::ShadowProjection { matrix: scene.view.view_proj, texel: 0.1, bias: 0.01 });
    scene.view.vignette = 0.5;
    let mut hidden = item(&shape(), Surface::new(1, 0, 0));
    hidden.transform[3] = [90., 0., 0., 1.];
    let mut still = item(&shape(), Surface { casts: false, ..Surface::new(1, 0, 0) });
    still.transform[3][1] = 1.;
    scene.instances.extend([hidden, still]);
    let mut frames = Frames::default();
    let view = Shot { tilt: Some([0.5, 0.25, 4., 1.]), moves: true, ..shot([40, 60]) };
    let draw = frames.draw(&scene, &view).unwrap().clone();
    let shadow = "Shadow: ShadowMesh Back 3x1 ShadowModel 3x1";
    let main = "Screen: Mesh Back 3x1 3x1 Model 3x1 Vignette None 3x1";
    let down = "Half: BlurDown None 3x1 Quarter: BlurDown None 3x1";
    let up = "Half: BlurUp None 0+9 3x1 21+9 3x1 Screen: BlurUp None 0+16 3x1 44+16 3x1";
    assert_eq!(steps(&draw), format!("{shadow} {main} {down} {up}"));
    assert_eq!(draw.commands()[0], Command::Surface { size: [40, 60], linear: false, is_read: true, keeps: 5 });
    let used = [0, 2, 5, 7, 16, 17, 18].iter().fold(0, |bits, at| bits | 1 << at);
    assert_eq!(draw.pipelines(), used);
}

#[test]
fn a_frame_stays_as_it_is_while_somebody_holds_it() {
    let mut scene = scene(vec![item(&shape(), Surface::new(1, 0, 0))]);
    let mut frames = Frames::default();
    let first = frames.draw(&scene, &shot([40, 50])).unwrap().clone();
    let bytes = first.bytes().to_vec();
    for step in 1..5 {
        scene.instances[0].transform[3][0] = step as f32;
        let next = frames.draw(&scene, &shot([40, 50])).unwrap();
        assert_eq!(word(next.bytes(), records(next) + 48), (step as f32).to_bits());
    }
    assert_eq!(first.bytes(), bytes);
}

#[test]
fn a_wrong_list_never_leaves() {
    let mut surface = Surface::new(1, 0, 0);
    surface.texture = Some(Texture::new(1, 1, vec![255; 4]).unwrap());
    let draw = drawn(&scene(vec![item(&shape(), Surface::new(1, 0, 0)), item(&model(), surface)]));
    let (length, resources) = (draw.bytes().len(), draw.resources());
    assert_eq!(check(draw.commands(), length, resources), Ok(()));
    let at = |wanted: fn(&Command) -> bool| draw.commands().iter().position(wanted).unwrap();
    let record = at(|c| matches!(c, Command::Buffer { index: 1, .. }));
    let indexed = at(|c| matches!(c, Command::Indexed { .. }));
    let texture = at(|c| matches!(c, Command::Texture { .. }));
    let pass = at(|c| matches!(c, Command::Pass(pass) if pass.resolve.is_some()));
    let pipeline = at(|c| matches!(c, Command::Pipeline(_)));
    let buffer = |offset, stride, count| Command::Buffer {
        stage: Stage::Vertex,
        index: 1,
        offset,
        stride,
        count,
    };
    let target = |slot, size, samples| Command::Target { slot, format: Format::Bgra, size, samples, is_passing: true };
    let Command::Pass(main) = draw.commands()[pass] else { unreachable!() };
    let wrong = [
        (record, buffer(length - 64, 80, 1)),
        (record, buffer(usize::MAX - 15, 80, 1)),
        (record, buffer(UNIFORMS, usize::MAX, 2)),
        (record, buffer(UNIFORMS + 8, 80, 1)),
        (record, buffer(UNIFORMS, 80, 0)),
        (record, buffer(UNIFORMS, 64, 1)),
        (indexed, Command::Indexed { count: 6, instances: 1 }),
        (indexed, Command::Indexed { count: 2, instances: 1 }),
        (indexed, Command::Indexed { count: 0, instances: 1 }),
        (indexed, Command::Indexed { count: 3, instances: 2 }),
        (indexed, Command::Indexed { count: 3, instances: 0 }),
        (indexed - 1, Command::Mesh(u64::MAX)),
        (record - 1, Command::Mesh(resources.iter().find(|r| !matches!(r, Resource::Mesh(_))).unwrap().id())),
        (texture, Command::Texture { index: 1, id: u64::MAX, is_decoded: false }),
        (texture, Command::Texture { index: 9, id: resources[0].id(), is_decoded: false }),
        (texture, Command::Shown { index: 1, slot: Slot::Color }),
        (texture, Command::Shown { index: 1, slot: Slot::Half }),
        (texture, Command::Shown { index: 1, slot: Slot::Screen }),
        (pass - 1, target(Slot::Depth, [40, 50], 4)),
        (pass - 1, target(Slot::Depth, [40, 0], 4)),
        (pass - 1, target(Slot::Depth, [1 << 20, 50], 4)),
        (pass - 2, target(Slot::Color, [41, 50], 4)),
        (pass - 2, target(Slot::Color, [40, 50], 3)),
        (pass, Command::Pass(Pass::of([Some(Slot::Info), None], Load::Cleared))),
        (pass, Command::Pass(Pass::of([None; 2], Load::Cleared))),
        (pass, Command::Pass(Pass { colors: [Some(Slot::Color); 2], ..main })),
        (pass, Command::Pass(Pass { load: Load::Kept, ..main })),
        (pass, Command::Pass(Pass { keeps_depth: true, ..main })),
        (pass, Command::Pass(Pass { depth: main.colors[0], colors: [main.depth, None], ..main })),
        (pass, Command::End),
        (pipeline, Command::Pipeline(super::pipelines::Pipeline::BlurDown)),
        (pipeline, Command::Pipeline(super::pipelines::Pipeline::MeshLetters)),
        (pipeline, Command::Scissor { left: 0, top: 1, width: 40, height: 50 }),
        (pipeline, Command::Scissor { left: usize::MAX, top: 0, width: 1, height: 1 }),
        (draw.commands().len() - 1, Command::Mesh(resources[0].id())),
    ];
    for (place, command) in wrong {
        let mut commands = draw.commands().to_vec();
        commands[place] = command;
        assert!(check(&commands, length, resources).is_err(), "{command:?} instead of {:?}", draw.commands()[place]);
    }
    for (place, command) in draw.commands().iter().enumerate() {
        let is_needed = !matches!(command, Command::Buffer { index: 3, .. } | Command::Pipeline(_) | Command::Raster { .. });
        let mut commands = draw.commands().to_vec();
        commands.remove(place);
        if is_needed && !matches!(command, Command::Indexed { .. } | Command::Mesh(_) | Command::Buffer { index: 1, .. }) {
            assert!(check(&commands, length, resources).is_err(), "without {command:?}");
        }
    }
    assert!(check(draw.commands(), length - 1, resources).is_err());
    assert!(check(draw.commands(), length, &resources[1..]).is_err());
}

#[test]
fn a_shader_needs_its_uniforms_and_no_more_instances_than_it_has() {
    let screen = Command::Pass(Pass::of([Some(Slot::Screen), None], Load::Cleared));
    let rows = |count| Command::Buffer { stage: Stage::Vertex, index: 1, offset: 160, stride: 80, count };
    let draw = |surface, body: &[Command]| {
        let commands = [&[surface, screen], body, &[Command::End]].concat();
        Draw::new(vec![0; 320], commands).is_ok()
    };
    let plain = Command::Surface { size: [40, 50], linear: false, is_read: false, keeps: 0 };
    let linear = Command::Surface { size: [40, 50], linear: true, is_read: false, keeps: 0 };
    let (shader, uniforms) = (Command::Shader(0), Command::Uniforms { offset: 0 });
    let strip = |instances| Command::Strip { instances };
    assert!(draw(plain, &[shader, uniforms, strip(3)]));
    assert!(draw(plain, &[shader, uniforms, rows(2), strip(2)]));
    assert!(draw(plain, &[shader, uniforms, Command::Draw { vertices: 600, instances: 1 }]));
    for body in [
        vec![shader, strip(1)],
        vec![uniforms, strip(1)],
        vec![shader, uniforms, rows(2), strip(3)],
        vec![shader, uniforms, strip(0)],
        vec![shader, Command::Uniforms { offset: 176 }, strip(1)],
        vec![shader, Command::Uniforms { offset: 8 }, strip(1)],
        vec![shader, uniforms, Command::Kept { slot: Slot::Scene, key: 1 }],
    ] {
        assert!(!draw(plain, &body), "{body:?}");
    }
    assert!(!draw(linear, &[shader, uniforms, strip(1)]));
}

#[test]
fn words_carry_every_number_of_a_command() {
    let pass = Pass {
        resolve: Some(Slot::Screen),
        depth: Some(Slot::Depth),
        keeps_depth: true,
        clear: [[1., 2., 3., 4.], [0.; 4]],
        ..Pass::of([Some(Slot::Color), None], Load::Cleared)
    };
    let bits = |a: f32, b: f32| u64::from(a.to_bits()) | u64::from(b.to_bits()) << 32;
    let pair = |a: u64, b: u64| a << 32 | b << 48;
    let list = [
        (
            Command::Surface { size: [40, 50], linear: true, is_read: true, keeps: 5 },
            vec![1 | 1 << 8 | 1 << 16 | 5 << 24 | pair(40, 50)],
        ),
        (
            Command::Target { slot: Slot::Depth, format: Format::Depth, size: [40, 50], samples: 4, is_passing: true },
            vec![2 | 2 << 8 | 4 << 16 | 1 << 24 | pair(40, 50), 252],
        ),
        (Command::Pass(pass), vec![3 | 1 << 8 | 0xff << 16 | 2 << 32 | 2 << 40 | 1 << 48, bits(1., 2.), bits(3., 4.), 0, 0]),
        (Command::End, vec![4]),
        (Command::Pipeline(super::pipelines::Pipeline::Mesh), vec![5 | 5 << 8]),
        (Command::Raster { depth: Depth::Any, cull: Cull::Back, is_biased: true }, vec![6 | 7 << 8 | 2 << 16 | 1 << 24]),
        (Command::Scissor { left: 1, top: 2, width: 3, height: 4 }, vec![7 | pair(1, 2), pair(3, 4)]),
        (
            Command::Buffer { stage: Stage::Fragment, index: 4, offset: 4096, stride: 80, count: 7 },
            vec![8 | (4 | 1 << 4) << 8 | 80 << 16 | 4096 << 32, 7],
        ),
        (Command::Mesh(9), vec![9, 9]),
        (Command::Texture { index: 1, id: 77, is_decoded: true }, vec![10 | 1 << 8 | 1 << 16, 77]),
        (Command::Shown { index: 2, slot: Slot::Shadow }, vec![11 | 2 << 8 | 3 << 16]),
        (Command::Sampler { index: 2, sampler: Sampler::SHADOW }, vec![12 | 2 << 8 | (5 | 1 << 4 | 1 << 8) << 16]),
        (Command::Draw { vertices: 3, instances: 2 }, vec![13 | 3 << 32, 2]),
        (Command::Indexed { count: 36, instances: 5 }, vec![14 | 36 << 32, 5]),
        (Command::Shader(4), vec![16 | 4 << 8]),
        (Command::Uniforms { offset: 320 }, vec![17 | 320 << 32]),
        (Command::Kept { slot: Slot::Scene, key: 77 }, vec![18 | 4 << 8, 77]),
    ];
    for (command, expected) in list {
        assert_eq!(words(&[command]), expected, "{command:?}");
    }
}

fn material() -> Arc<Program> {
    Program::material("glow", "fragment half4 glow() { return 1; }".into()).unwrap()
}

#[test]
fn a_material_and_sprites_of_a_document_are_drawn_with_its_own_shaders() {
    let numbers = std::array::from_fn(|i| i as f32);
    let mut surface = Surface::new(1, 0, 0);
    surface.paint = Some(Arc::new(Paint { program: material(), numbers, inputs: [None, None] }));
    let mut scene = scene(vec![item(&shape(), surface), item(&shape(), Surface::new(1, 0, 0))]);
    let program = Program::sprites("seat", "spark", "seat and spark".into()).unwrap();
    let sprites = |count, is_front| Sprites { program: program.clone(), numbers: [7.; 40], count, is_front };
    scene.detail.sprites = vec![sprites(3, true), sprites(0, false), sprites(5, false)];
    assert!(Draw::describes(&scene));
    let draw = drawn(&scene);
    let commands = draw.commands();
    let steps: Vec<_> = commands.iter().filter_map(|command| match command {
        Command::Program { pipeline, id } => Some((*pipeline as u64, *id)),
        Command::Pipeline(pipeline) => Some((*pipeline as u64, 0)),
        Command::Strip { instances } => Some((99, *instances as u64)),
        Command::Indexed { count, instances } => Some((98, (count * instances) as u64)),
        _ => None,
    }).collect();
    let [own, seat] = [(33, material().id()), (34, program.id())];
    assert_eq!(steps[..3], [seat, (99, 5), own]);
    assert_eq!(steps[3..], [(98, 3), (5, 0), (98, 3), seat, (99, 3)]);
    let paint = commands.iter().find_map(|command| match command {
        Command::Buffer { stage: Stage::Fragment, index: 4, offset, stride: 176, count: 1 } => Some(*offset),
        _ => None,
    }).unwrap();
    assert_eq!(f32::from_bits(word(draw.bytes(), paint + 43 * 4)), 43.);
    assert_eq!(draw.pipelines(), PLAIN);
    assert_eq!(draw.resources().iter().filter(|resource| matches!(resource, Resource::Program(_))).count(), 2);
    let raw = words(commands);
    assert!(raw.windows(2).any(|pair| pair == [15 | 34 << 8, program.id()]));
    assert!(raw.windows(2).any(|pair| pair == [13 | 1 << 8 | 4 << 32, 5]));
}

#[test]
fn a_list_with_a_program_in_the_wrong_place_is_refused() {
    let mut surface = Surface::new(1, 0, 0);
    surface.paint = Some(Arc::new(Paint { program: material(), numbers: [0.; 44], inputs: [None, None] }));
    let draw = drawn(&scene(vec![item(&shape(), surface)]));
    let refused = |change: &dyn Fn(&mut Command)| {
        let mut commands = draw.commands().to_vec();
        commands.iter_mut().for_each(change);
        check(&commands, draw.bytes().len(), draw.resources()).is_err()
    };
    assert!(!refused(&|_| {}));
    assert!(refused(&|command| if let Command::Program { id, .. } = command { *id = u64::MAX }));
    assert!(refused(&|command| if let Command::Program { pipeline, .. } = command { *pipeline = Pipeline::Sprites }));
    assert!(refused(&|command| if let Command::Program { pipeline, .. } = *command { *command = Command::Pipeline(pipeline) }));
    assert!(refused(&|command| if let Command::Indexed { instances, .. } = *command { *command = Command::Strip { instances } }));
    assert!(refused(&|command| if let Command::Buffer { stage: Stage::Fragment, index: 4, stride, .. } = command { *stride = 160 }));
    let known: Vec<_> = draw.resources().iter().filter(|resource| !matches!(resource, Resource::Program(_))).cloned().collect();
    assert!(check(draw.commands(), draw.bytes().len(), &known).is_err());
}

#[test]
fn the_same_shaders_are_one_program_and_a_bad_name_is_none() {
    let first = material();
    assert_eq!(first.id(), material().id());
    assert_ne!(first.id(), Program::material("other", "text".into()).unwrap().id());
    assert_eq!(first.text(|source| source.to_uppercase()).lines().next(), Some("33 loom3dMaterialVertex glow"));
    for name in ["", "a b", "9a", "a\nb", "a;", "\u{e9}"] {
        assert!(Program::material(name, String::new()).is_none(), "{name:?}");
    }
}

#[test]
fn a_material_of_a_document_is_plain_under_letters_and_left_to_the_painter_on_a_model() {
    let mut surface = Surface::new(1, 0, 0);
    surface.paint = Some(Arc::new(Paint { program: material(), numbers: [0.; 44], inputs: [None, None] }));
    assert!(!Draw::describes(&scene(vec![item(&model(), surface.clone())])));
    let mut linear = scene(vec![item(&shape(), surface)]);
    linear.view.linear = true;
    assert!(!drawn(&linear).commands().iter().any(|command| matches!(command, Command::Program { .. })));
}

#[test]
fn a_material_reads_its_picture_and_its_numbers_with_their_own_samplers() {
    let picture = Texture::levelled([([2, 2], vec![9; 16]), ([1, 1], vec![7; 4])].into_iter()).unwrap();
    let numbers = Numbers::new([2, 1], Arc::new([0.25, -3.])).unwrap();
    let bound = |image, wrap, filter| Some(Bound { image, sampler: Sampler::map(wrap, filter) });
    let inputs = [
        bound(Resource::Texture(picture.clone()), WrapMode::Zero, Filter::Trilinear),
        bound(Resource::Numbers(numbers.clone()), WrapMode::Mirror, Filter::Nearest),
    ];
    let mut surface = Surface::default();
    surface.paint = Some(Arc::new(Paint { program: material(), numbers: [0.; 44], inputs }));
    let draw = drawn(&scene(vec![item(&shape(), surface)]));
    let last = |wanted: u8| {
        draw.commands().iter().rev().find_map(|command| match *command {
            Command::Texture { index, id, .. } if index == wanted => Some(id),
            _ => None,
        })
    };
    let sampler = |wanted: u8| {
        draw.commands().iter().rev().find_map(|command| match *command {
            Command::Sampler { index, sampler } if index == wanted => Some(sampler),
            _ => None,
        })
    };
    let ids = [Resource::Texture(picture), Resource::Numbers(numbers)].map(|resource| (resource.id(), resource.upload().unwrap()));
    assert_eq!([last(5), last(6)], [Some(ids[0].0), Some(ids[1].0)]);
    assert_eq!([sampler(4), sampler(5)], [Some(Sampler::map(WrapMode::Zero, Filter::Trilinear)), Some(Sampler::map(WrapMode::Mirror, Filter::Nearest))]);
    assert_eq!((ids[0].1.shape, ids[0].1.bytes.len()), ([70, 2, 2, 1, 2], 20));
    assert_eq!((ids[1].1.shape, &ids[1].1.bytes[4..]), ([55, 2, 1, 1, 1], &(-3f32).to_le_bytes()[..]));
    let mut wrong = draw.commands().to_vec();
    for command in &mut wrong {
        if let Command::Texture { id, is_decoded, .. } = command {
            *is_decoded = *id == ids[1].0;
        }
    }
    assert!(check(draw.commands(), draw.bytes().len(), draw.resources()).is_ok());
    assert!(check(&wrong, draw.bytes().len(), draw.resources()).is_err());
    assert!(Numbers::new([2, 2], Arc::new([1.])).is_err());
    assert!(Texture::levelled([([2, 2], vec![9; 16]), ([2, 1], vec![7; 8])].into_iter()).is_err());
    assert!(Texture::levelled(std::iter::empty()).is_err());
}
