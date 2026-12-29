#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::Mesh as RasterMesh;
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::SlotId,
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Terrain, Trust};
use loom_terrain_particles::terrain::{ColorStop, Grid, GridParams};
use loom_terrain_particles::tiles::{BlockEntry, Tile, TileScratch};
use loom_terrain_particles::{Error, Mesh, Vertex};
use std::collections::BTreeSet;

const AO_LEVELS: [f32; 4] = [0.55, 0.72, 0.87, 1.0];

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % sides
    }
}

fn light(a: bool, b: bool, diagonal: bool) -> usize {
    if a && b {
        0
    } else {
        usize::from(!a) + usize::from(!b) + usize::from(!diagonal)
    }
}

fn cell_by_cell(
    params: GridParams<'_>,
    grid: &Grid<'_>,
    x_range: std::ops::Range<usize>,
    z_range: std::ops::Range<usize>,
) -> Mesh {
    let mut mesh = Mesh::default();
    let origin = params.origin();
    let column = |i: isize, j: isize| -> f32 {
        if i < 0 || j < 0 || i >= params.width as isize || j >= params.depth as isize {
            f32::NEG_INFINITY
        } else {
            grid.sample(i as usize, j as usize).unwrap()
        }
    };
    let push_quad = |mesh: &mut Mesh, corners: [(usize, usize, f32, usize); 4], normal: [f32; 3], h: f32, up: f32| {
        let base_color = grid.color(h, up) & 0xff_ffff;
        let verts = corners.map(|(cx, cz, ch, ao)| {
            let color = base_color | (((AO_LEVELS[ao] * 255.0) as u32) << 24);
            let point = [
                origin[0] + cx as f32 * params.cell,
                ch,
                origin[1] + cz as f32 * params.cell,
            ];
            Vertex::new(point, normal, color)
        });
        mesh.quad_vertices(verts, false).unwrap();
    };
    for j in z_range.clone() {
        for i in x_range.clone() {
            let ii = i as isize;
            let jj = j as isize;
            let h = column(ii, jj);
            for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let low = column(ii + dx, jj + dz);
                if !(low.is_finite() && low < h) {
                    continue;
                }
                let ends: [(usize, usize, usize, usize); 2] = [-1isize, 1].map(|end| {
                    let next = column(ii + dx - end * dz, jj + dz + end * dx);
                    let ex = (ii + (1 + dx - end * dz) / 2) as usize;
                    let ez = (jj + (1 + dz + end * dx) / 2) as usize;
                    let top = light(next >= h, false, next > h);
                    let bottom = light(next > low, true, next >= low);
                    (ex, ez, top, bottom)
                });
                push_quad(
                    &mut mesh,
                    [
                        (ends[0].0, ends[0].1, h, ends[0].2),
                        (ends[1].0, ends[1].1, h, ends[1].2),
                        (ends[1].0, ends[1].1, low, ends[1].3),
                        (ends[0].0, ends[0].1, low, ends[0].3),
                    ],
                    [dx as f32, 0.0, dz as f32],
                    h,
                    0.0,
                );
            }
        }
    }
    let width = x_range.len();
    let height = z_range.len();
    let mut left: Vec<Vec<Option<(usize, f32)>>> = (0..height)
        .map(|dj| {
            (0..width)
                .map(|di| {
                    let i = (di + x_range.start) as isize;
                    let j = (dj + z_range.start) as isize;
                    let h = column(i, j);
                    let lights = [(-1isize, -1isize), (-1, 1), (1, 1), (1, -1)].map(|(dx, dz)| {
                        light(
                            column(i + dx, j) > h,
                            column(i, j + dz) > h,
                            column(i + dx, j + dz) > h,
                        )
                    });
                    let key = lights[0] | (lights[1] << 2) | (lights[2] << 4) | (lights[3] << 6);
                    Some((key, h))
                })
                .collect()
        })
        .collect();
    for dj in 0..height {
        for di in 0..width {
            let Some(first) = left[dj][di] else {
                continue;
            };
            let mut w = 1;
            let mut h = 1;
            while di + w < width && left[dj][di + w] == Some(first) {
                w += 1;
            }
            while dj + h < height
                && left[dj + h][di..di + w]
                    .iter()
                    .all(|&cell| cell == Some(first))
            {
                h += 1;
            }
            for row in &mut left[dj..dj + h] {
                row[di..di + w].fill(None);
            }
            let i = di + x_range.start;
            let j = dj + z_range.start;
            let (key, elevation) = first;
            push_quad(
                &mut mesh,
                [
                    (i, j, elevation, key & 3),
                    (i, j + h, elevation, (key >> 2) & 3),
                    (i + w, j + h, elevation, (key >> 4) & 3),
                    (i + w, j, elevation, (key >> 6) & 3),
                ],
                [0.0, 1.0, 0.0],
                elevation,
                1.0,
            );
        }
    }
    mesh.compute_bounds();
    mesh
}

fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / len, v[1] / len, v[2] / len]
}

fn compile_scene(source: &str) -> Vec<u8> {
    let libs = Libraries::standard();
    let opts = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &libs,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &opts)
        .unwrap()
        .document
        .encoded()
        .unwrap()
}

#[test]
fn block_terrain_matches_the_cell_by_cell_mesh() -> Result<(), Error> {
    let stops = [
        ColorStop {
            height: -1.0,
            color: 0xff33_2211,
        },
        ColorStop {
            height: 0.5,
            color: 0xffcc_ddee,
        },
    ];
    let steep = Some(0xff22_4488);
    let mut dice = Dice(7);
    let mut scratch = TileScratch::default();
    let mut actual = Mesh::default();
    let mut block_mesh = Mesh::default();
    let mut packed = Vec::new();
    for round in 0..40 {
        let width = 1 + dice.roll(if round % 5 == 0 { 40 } else { 9 });
        let depth = 1 + dice.roll(if round % 5 == 1 { 40 } else { 9 });
        let levels = 1 + dice.roll(5);
        let mut heights = Vec::with_capacity((width + 1) * (depth + 1));
        for _ in 0..=depth {
            for _ in 0..=width {
                heights.push((dice.roll(levels * 3) as f64 * 0.17 - 1.0) as f32);
            }
        }
        let params = GridParams {
            width,
            depth,
            cell: 0.3,
            step: 0.5,
            blocks: true,
            stops: &stops,
            steep,
        };
        let grid = Grid::new(params, &heights)?;
        for chunk in 0..grid.chunk_count() {
            let tile = Tile::new(&grid, chunk)?;
            let expected = cell_by_cell(params, &grid, tile.x(), tile.z());
            tile.mesh(&mut scratch, &mut actual)?;
            assert_eq!(actual.vertices, expected.vertices, "{round}: {width}x{depth}, {chunk}");
            assert_eq!(actual.indices, expected.indices, "{round}: {width}x{depth}, {chunk}");
            assert_eq!([actual.lo, actual.hi], [expected.lo, expected.hi], "{round}: {width}x{depth}, {chunk}");
            packed.clear();
            let entry = tile.block_entry(&mut scratch, &mut packed, &mut block_mesh)?;
            match entry {
                BlockEntry::Mesh(meta) => {
                    assert_eq!(meta.triangles, expected.triangles());
                    assert_eq!([meta.lo[1], meta.hi[1]], [expected.lo[1], expected.hi[1]]);
                    assert_eq!(block_mesh.vertices, expected.vertices, "{round}: {chunk}");
                }
                BlockEntry::Packed(meta) => {
                    assert_eq!(meta.triangles, expected.triangles());
                    assert_eq!([meta.lo[1], meta.hi[1]], [expected.lo[1], expected.hi[1]]);
                    let decoded = RasterMesh::block_tile(&packed).unwrap();
                    let decoded_vertices: Vec<Vertex> = decoded
                        .vertices()
                        .iter()
                        .map(|v| Vertex::from_packed(v.position, Vertex::pack_normal(v.normal), v.color))
                        .collect();
                    assert_eq!(decoded_vertices, expected.vertices, "{round}: {chunk}");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn smooth_triangles_bounds_and_normals_match_queries() -> Result<(), Error> {
    let heights = [0.0, 1.0, 3.0, 2.0, 5.0, 2.0, 0.0, 3.0, 4.0];
    let params = GridParams {
        width: 2,
        depth: 2,
        cell: 1.0,
        step: 0.5,
        blocks: false,
        stops: &[],
        steep: None,
    };
    let grid = Grid::new(params, &heights)?;
    let terrain = Terrain::new(params, &heights)?;
    let mut scratch = TileScratch::default();
    let mut mesh = Mesh::default();
    Tile::new(&grid, 0)?.mesh(&mut scratch, &mut mesh)?;
    assert_eq!(mesh.vertices.len(), 9);
    assert_eq!(mesh.triangles(), 8);
    assert_eq!(mesh.lo, [-1.0, 0.0, -1.0]);
    assert_eq!(mesh.hi, [1.0, 5.0, 1.0]);
    for tri in mesh.indices.chunks_exact(3) {
        let a = mesh.vertices[tri[0] as usize].position;
        let b = mesh.vertices[tri[1] as usize].position;
        let c = mesh.vertices[tri[2] as usize].position;
        let p = [
            (a[0] + b[0] + c[0]) / 3.0,
            (a[1] + b[1] + c[1]) / 3.0,
            (a[2] + b[2] + c[2]) / 3.0,
        ];
        let (height, normal) = terrain.surface(p[0], p[2]).unwrap();
        assert!((height - p[1]).abs() <= 1e-5);
        let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        assert!(dist3(normal, normalize3(cross3(ab, ac))) < 1e-5);
        let (distance, _) = terrain
            .ray([p[0] + 0.2, p[1] + 3.0, p[2] - 0.1], [-0.2, -3.0, 0.1])
            .unwrap();
        assert!((distance - 1.0).abs() <= 1e-5);
    }
    assert!(terrain.surface(1.01, 0.0).is_none());
    Ok(())
}

#[test]
fn blocks_merge_top_faces_and_only_expose_lower_neighbours() -> Result<(), Error> {
    let mut scratch = TileScratch::default();
    let mut merged = Mesh::default();
    let plateau_params = GridParams {
        width: 2,
        depth: 2,
        cell: 1.0,
        step: 0.5,
        blocks: true,
        stops: &[],
        steep: None,
    };
    let plateau = Grid::new(plateau_params, &[1.0; 9])?;
    Tile::new(&plateau, 0)?.mesh(&mut scratch, &mut merged)?;
    assert_eq!(merged.triangles(), 2);
    assert_eq!(merged.vertices.len(), 4);

    let heights = [0.0, 1.0, 1.0, 0.0, 1.0, 1.0];
    let params = GridParams {
        width: 2,
        depth: 1,
        cell: 1.0,
        step: 0.5,
        blocks: true,
        stops: &[],
        steep: None,
    };
    let grid = Grid::new(params, &heights)?;
    let terrain = Terrain::new(params, &heights)?;
    let mut m = Mesh::default();
    Tile::new(&grid, 0)?.mesh(&mut scratch, &mut m)?;
    assert_eq!(m.triangles(), 6);
    assert_eq!(m.vertices.len(), 12);
    assert_eq!(m.lo, [-1.0, 0.0, -0.5]);
    assert_eq!(m.hi, [1.0, 1.0, 0.5]);
    let ao_values: BTreeSet<u32> = m.vertices.iter().map(|v| v.color >> 24).collect();
    assert!(ao_values.len() > 1);
    let (distance, normal) = terrain.ray([-2.0, 0.6, 0.0], [1.0, 0.0, 0.0]).unwrap();
    assert!((distance - 2.0).abs() <= 1e-5);
    assert_eq!(normal, [-1.0, 0.0, 0.0]);
    assert_eq!(terrain.surface(0.3, 0.0).map(|s| s.0), Some(1.0));
    Ok(())
}

#[test]
fn invalid_tile_sample_rejects_only_its_own_tile_and_keeps_neighbor() -> Result<(), Error> {
    let mut scratch = TileScratch::default();
    for blocks in [false, true] {
        let params = GridParams {
            width: 64,
            depth: 32,
            cell: 1.0,
            step: 0.5,
            blocks,
            stops: &[],
            steep: None,
        };
        let original = vec![0.0; 65 * 33];
        let mut malformed = original.clone();
        malformed[0] = 1025.0;
        let borrowed = Grid::borrow_samples(params, &malformed)?;
        let terrain = Terrain::borrow_samples(params, &malformed)?;
        let origin = params.origin();
        assert!(terrain.surface(origin[0], origin[1]).is_none());
        assert!(terrain.surface(0.0, 0.0).is_some());

        let expected_grid = Grid::new(params, &original)?;
        if blocks {
            let mut expected_words = Vec::new();
            let mut expected_mesh = Mesh::default();
            let expected = Tile::new(&expected_grid, 1)?.block_entry(
                &mut scratch,
                &mut expected_words,
                &mut expected_mesh,
            )?;
            let mut bad_words = Vec::new();
            let mut bad_mesh = Mesh::default();
            assert_eq!(
                Tile::new(&borrowed, 0)
                    .and_then(|t| t.block_entry(&mut scratch, &mut bad_words, &mut bad_mesh)),
                Err(Error::InvalidData)
            );
            let mut good_words = Vec::new();
            let mut good_mesh = Mesh::default();
            let actual = Tile::new(&borrowed, 1)?.block_entry(
                &mut scratch,
                &mut good_words,
                &mut good_mesh,
            )?;
            assert_eq!(actual, expected);
            assert_eq!(good_words, expected_words);
            assert_eq!(good_mesh, expected_mesh);
        } else {
            let mut expected_words = Vec::new();
            let expected = Tile::new(&expected_grid, 1)?.append_smooth(&mut scratch, &mut expected_words)?;
            let mut bad_words = Vec::new();
            assert_eq!(
                Tile::new(&borrowed, 0)
                    .and_then(|t| t.append_smooth(&mut scratch, &mut bad_words)),
                Err(Error::InvalidData)
            );
            let mut good_words = Vec::new();
            let actual = Tile::new(&borrowed, 1)?.append_smooth(&mut scratch, &mut good_words)?;
            assert_eq!(actual, expected);
            assert_eq!(good_words, expected_words);
        }
    }
    Ok(())
}

#[test]
fn trust_and_non_finite_runtime_values_in_terrain_document() {
    let source = r#"
state dims = [2, 2]
state spacing = 1.0
state step = 0.5
state wavelength = 16.0
state octaves = 4
state amp = 1.0
state seed = 0.0
Scene3D(camera: .perspective(position: [0, 5, 10], target: [0, 0, 0])) {
    Terrain(
        size: dims,
        cell: spacing,
        step: step,
        height: .noise(scale: wavelength, octaves: octaves, amplitude: amp, seed: seed)
    )
}.frame(width: 64, height: 64)
"#;
    let doc = compile_scene(source);
    for (trust, expected_width) in [
        (Trust::Untrusted, 128.0_f32),
        (Trust::User, 256.0_f32),
        (Trust::App, 512.0_f32),
    ] {
        let mut session = Session::open(
            decode(&doc, DecodeProfile::Bundled).unwrap(),
            loom_runtime::model::Trust::App,
        )
        .unwrap();
        session
            .step(&[
                Event::Set(SlotId(0), Input::List(&[Input::Double(1e300), Input::Int(-5)])),
                Event::Set(SlotId(1), Input::Double(f64::NAN)),
                Event::Set(SlotId(2), Input::Double(-1.0)),
                Event::Set(SlotId(3), Input::Double(0.0)),
                Event::Set(SlotId(4), Input::Int(i64::MAX)),
                Event::Set(SlotId(5), Input::Double(f64::INFINITY)),
                Event::Set(SlotId(6), Input::Double(1e300)),
            ])
            .unwrap();
        let root = session
            .instances()
            .iter()
            .position(|e| e.kind == 24)
            .unwrap();
        let mut scene = DocumentScene::new(trust);
        let frame = scene
            .frame_session(&session, 1, root, 0.0, [64.0; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        assert_eq!(frame.picture.instances.len(), 1);
        let bounds = frame
            .snapshot
            .get(frame.snapshot.added[0])
            .unwrap()
            .bounds
            .unwrap();
        assert_eq!(bounds.lo[0], -expected_width * 0.5);
        assert_eq!(bounds.hi[0], expected_width * 0.5);
        assert_eq!(bounds.lo[2], -0.5);
        assert_eq!(bounds.hi[2], 0.5);
        assert!(bounds.lo[1].is_finite() && bounds.hi[1].is_finite());
    }
    let terrain = Terrain::new(
        GridParams {
            width: 1,
            depth: 1,
            cell: 1.0,
            step: 0.01,
            blocks: false,
            stops: &[],
            steep: None,
        },
        &[0.0; 4],
    )
    .unwrap();
    assert!(terrain.surface(f32::INFINITY, f32::NAN).is_none());
}

#[test]
fn ragged_grid_document_fills_missing_samples_and_rounds_block_heights() {
    let source = r#"
state rows = [[0, 0, 0], [0, 0, 0], [0, 0, 0]]
Scene3D(camera: .perspective(position: [0, 5, 10], target: [0, 0, 0])) {
    Terrain(
        size: [2, 2],
        style: "blocks",
        height: .grid(rows)
    )
}.frame(width: 64, height: 64)
"#;
    let doc = compile_scene(source);
    let mut session = Session::open(
        decode(&doc, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    session
        .step(&[Event::Set(
            SlotId(0),
            Input::List(&[
                Input::List(&[
                    Input::Double(-0.25),
                    Input::Double(0.25),
                    Input::Double(1.25),
                    Input::Int(42),
                ]),
                Input::Null,
                Input::List(&[Input::Int(2000)]),
            ]),
        )])
        .unwrap();
    let root = session
        .instances()
        .iter()
        .position(|e| e.kind == 24)
        .unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let frame = scene
        .frame_session(&session, 1, root, 0.0, [64.0; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(frame.picture.instances.len(), 1);
    let bounds = frame
        .snapshot
        .get(frame.snapshot.added[0])
        .unwrap()
        .bounds
        .unwrap();
    assert_eq!(bounds.lo, [-1.0, -0.5, -1.0]);
    assert_eq!(bounds.hi, [1.0, 0.5, 1.0]);
}
