#![forbid(unsafe_code)]

use loom_terrain_particles::primitives::Primitive;
use loom_terrain_particles::terrain::{
    Brush, ColorStop, Grid, GridParams, MAX_CELLS, Noise, sculpt,
};
use loom_terrain_particles::tiles::{
    BlockEntry, FULL_INDICES, SMOOTH_WORD_COUNT, STRIP_INDICES, Tile, TileScratch,
    append_smooth_page,
};
use loom_terrain_particles::{Error, Mesh, Vertex};
use std::collections::{BTreeMap, BTreeSet};

const AO_LEVELS: [f32; 4] = [0.55, 0.72, 0.87, 1.0];

fn ao_level(grid: &Grid<'_>, width: usize, depth: usize, i: usize, j: usize, dx: isize, dz: isize) -> u32 {
    let here = grid.sample(i, j).unwrap();
    let is_higher = |x: isize, z: isize| {
        if x < 0 || z < 0 || x >= width as isize || z >= depth as isize {
            return false;
        }
        grid.sample(x as usize, z as usize).unwrap() > here
    };
    let a = is_higher(i as isize + dx, j as isize);
    let b = is_higher(i as isize, j as isize + dz);
    let d = is_higher(i as isize + dx, j as isize + dz);
    let index = if a && b {
        0
    } else {
        3 - usize::from(a) - usize::from(b) - usize::from(d)
    };
    (AO_LEVELS[index] * 255.0) as u32
}

#[test]
fn every_block_has_one_top_and_a_wall_to_each_lower_neighbour() -> Result<(), Error> {
    let mut scratch = TileScratch::default();
    let mut mesh = Mesh::default();
    let mut packed = Vec::new();
    for (width, depth) in [(1usize, 1usize), (5, 9), (32, 32), (37, 33)] {
        let seed = width;
        let mut heights = Vec::with_capacity((width + 1) * (depth + 1));
        for j in 0..=depth {
            for i in 0..=width {
                let h = ((i / 3 * 7 + j / 2 * 5 + seed + (i * j % 4) / 3) % 4) as f32;
                heights.push(h);
            }
        }
        let params = GridParams {
            width,
            depth,
            cell: 1.0,
            step: 0.5,
            blocks: true,
            stops: &[],
            steep: None,
        };
        let grid = Grid::new(params, &heights)?;
        let origin = params.origin();
        let mut tops = vec![0usize; width * depth];
        let mut walls: BTreeMap<(isize, isize, isize, isize, u32, u32), usize> = BTreeMap::new();
        for chunk in 0..grid.chunk_count() {
            let tile = Tile::new(&grid, chunk)?;
            tile.mesh(&mut scratch, &mut mesh)?;
            packed.clear();
            let mut block_mesh = Mesh::default();
            let entry = tile.block_entry(&mut scratch, &mut packed, &mut block_mesh)?;
            let entry_triangles = match entry {
                BlockEntry::Mesh(e) | BlockEntry::Packed(e) => e.triangles,
            };
            assert_eq!(entry_triangles, mesh.triangles());
            for corners in mesh.vertices.chunks_exact(4) {
                let left = (corners
                    .iter()
                    .map(|v| v.position[0])
                    .fold(f32::INFINITY, f32::min)
                    - origin[0]) as isize;
                let right = (corners
                    .iter()
                    .map(|v| v.position[0])
                    .fold(f32::NEG_INFINITY, f32::max)
                    - origin[0]) as isize;
                let back = (corners
                    .iter()
                    .map(|v| v.position[2])
                    .fold(f32::INFINITY, f32::min)
                    - origin[1]) as isize;
                let front = (corners
                    .iter()
                    .map(|v| v.position[2])
                    .fold(f32::NEG_INFINITY, f32::max)
                    - origin[1]) as isize;
                let low = corners
                    .iter()
                    .map(|v| v.position[1])
                    .fold(f32::INFINITY, f32::min);
                let high = corners
                    .iter()
                    .map(|v| v.position[1])
                    .fold(f32::NEG_INFINITY, f32::max);
                if left >= right || back >= front {
                    *walls
                        .entry((left, right, back, front, low.to_bits(), high.to_bits()))
                        .or_insert(0) += 1;
                    continue;
                }
                let shades: Vec<u32> = corners.iter().map(|v| v.color >> 24).collect();
                for j in back as usize..front as usize {
                    for i in left as usize..right as usize {
                        tops[j * width + i] += 1;
                        assert_eq!(grid.sample(i, j), Some(high));
                        assert_eq!(
                            shades,
                            [
                                ao_level(&grid, width, depth, i, j, -1, -1),
                                ao_level(&grid, width, depth, i, j, -1, 1),
                                ao_level(&grid, width, depth, i, j, 1, 1),
                                ao_level(&grid, width, depth, i, j, 1, -1),
                            ]
                        );
                    }
                }
            }
        }
        assert_eq!(tops, vec![1; width * depth]);
        let mut expected: BTreeMap<(isize, isize, isize, isize, u32, u32), usize> = BTreeMap::new();
        for j in 0..depth {
            for i in 0..width {
                let high = grid.sample(i, j).unwrap();
                let ii = i as isize;
                let jj = j as isize;
                for (x, z, edge) in [
                    (ii - 1, jj, (ii, ii, jj, jj + 1)),
                    (ii + 1, jj, (ii + 1, ii + 1, jj, jj + 1)),
                    (ii, jj - 1, (ii, ii + 1, jj, jj)),
                    (ii, jj + 1, (ii, ii + 1, jj + 1, jj + 1)),
                ] {
                    if x >= 0 && z >= 0 && (x as usize) < width && (z as usize) < depth {
                        let low = grid.sample(x as usize, z as usize).unwrap();
                        if low < high {
                            *expected
                                .entry((edge.0, edge.1, edge.2, edge.3, low.to_bits(), high.to_bits()))
                                .or_insert(0) += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(walls, expected);
    }
    Ok(())
}

#[test]
fn block_heights_round_to_step_and_surface_clamps_to_edge() -> Result<(), Error> {
    let heights = [-0.25, 0.25, 1.25, 0.0, 0.0, 0.0, 1024.0, 0.0, 0.0];
    let grid = Grid::new(
        GridParams {
            width: 2,
            depth: 2,
            cell: 1.0,
            step: 0.5,
            blocks: true,
            stops: &[],
            steep: None,
        },
        &heights,
    )?;
    let g = &grid;
    let samples: Vec<f32> = (0..=2)
        .flat_map(|z| (0..=2).map(move |x| g.sample(x, z).unwrap()))
        .collect();
    assert_eq!(samples, [-0.5, 0.5, 1.5, 0.0, 0.0, 0.0, 1024.0, 0.0, 0.0]);
    assert_eq!(grid.surface(1.0, -1.0).map(|s| s.height), Some(0.5));
    assert_eq!(grid.surface(1.0_f32.next_up().next_up(), -1.0), None);
    Ok(())
}

#[test]
fn card_grid_keeps_the_order_of_its_corners_and_triangles() -> Result<(), Error> {
    let mut mesh = Mesh::default();
    Primitive::CardGrid { cells: 2 }.build(&mut mesh)?;
    let corners = [
        [-0.5, -0.5, 0.0],
        [0.0, -0.5, 0.0],
        [-0.5, 0.0, 0.0],
        [0.0, 0.0, 0.0],
    ];
    let expected_positions: Vec<[f32; 3]> = corners
        .into_iter()
        .flat_map(|p| {
            [
                p,
                [p[0] + 0.5, p[1], p[2]],
                [p[0] + 0.5, p[1] + 0.5, p[2]],
                [p[0], p[1] + 0.5, p[2]],
            ]
        })
        .collect();
    let actual_positions: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.position).collect();
    assert_eq!(actual_positions, expected_positions);
    assert_eq!(
        mesh.indices,
        [
            0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7, 8, 9, 10, 8, 10, 11, 12, 13, 14, 12, 14, 15
        ]
    );
    let normals: BTreeSet<u32> = mesh.vertices.iter().map(|v| v.normal).collect();
    assert_eq!(normals, BTreeSet::from([0x007f_0000]));
    let colors: BTreeSet<u32> = mesh.vertices.iter().map(|v| v.color).collect();
    assert_eq!(colors, BTreeSet::from([0xffff_ffff]));
    assert_eq!([mesh.lo, mesh.hi], [[-0.5, -0.5, 0.0], [0.5, 0.5, 0.0]]);

    let mut min_grid = Mesh::default();
    let mut card = Mesh::default();
    Primitive::CardGrid { cells: isize::MIN }.build(&mut min_grid)?;
    Primitive::Card.build(&mut card)?;
    assert_eq!(min_grid.vertices, card.vertices);

    let mut max_grid = Mesh::default();
    Primitive::CardGrid { cells: isize::MAX }.build(&mut max_grid)?;
    assert_eq!(max_grid.triangles(), 128 * 128 * 2);
    Ok(())
}

#[test]
fn round_primitives_keep_their_seams_and_caps() -> Result<(), Error> {
    let mut sphere = Mesh::default();
    let mut cylinder = Mesh::default();
    Primitive::Sphere {
        segments: 4,
        rings: 2,
    }
    .build(&mut sphere)?;
    Primitive::Cylinder { segments: 4 }.build(&mut cylinder)?;
    assert_eq!(sphere.vertices.len(), 15);
    assert_eq!(sphere.triangles(), 16);
    assert_eq!(&sphere.indices[..6], &[0, 1, 5, 1, 6, 5]);
    assert_eq!(cylinder.vertices.len(), 22);
    assert_eq!(cylinder.triangles(), 16);
    assert_eq!(&cylinder.indices[24..27], &[10, 12, 11]);
    assert_eq!(&cylinder.indices[36..39], &[16, 17, 18]);
    assert_eq!(cylinder.vertices[10].normal, 0x7f00);
    assert_eq!(cylinder.vertices[16].normal, 0x8100);
    let dist = |a: [f32; 3], b: [f32; 3]| {
        let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    };
    assert!(dist(sphere.vertices[5].position, sphere.vertices[9].position) < 1e-6);
    assert!(dist(cylinder.vertices[0].position, cylinder.vertices[8].position) < 1e-6);
    for invalid in [
        Primitive::Sphere {
            segments: 257,
            rings: 12,
        },
        Primitive::Sphere {
            segments: 24,
            rings: 1,
        },
        Primitive::Cylinder { segments: 2 },
    ] {
        let mut out = Mesh::default();
        invalid.build(&mut out)?;
        assert!(!out.is_valid_for_upload());
    }
    Ok(())
}

#[test]
fn smooth_terrain_keeps_every_vertex_in_its_words() -> Result<(), Error> {
    let stops: Vec<ColorStop> = [-1i32, 0, 2, 5]
        .into_iter()
        .map(|h| {
            let n = 0x0f1e2d_u32 * (h + 2) as u32;
            ColorStop {
                height: h as f32,
                color: ((n >> 16) & 255) | (n & 0xff00) | ((n & 255) << 16) | 0xff00_0000,
            }
        })
        .collect();
    let steep = Some(0xff00_aaff);
    let noise = Noise {
        seed: 93,
        amplitude: 9.0,
        scale: 5.0,
        octaves: 4,
    };
    let mut scratch = TileScratch::default();
    let mut mesh = Mesh::default();
    for (width, depth) in [(32usize, 32usize), (5, 4), (1, 33)] {
        let mut heights = vec![0.0; (width + 1) * (depth + 1)];
        noise.heights(width, depth, 0.7, &mut heights)?;
        let params = GridParams {
            width,
            depth,
            cell: 0.7,
            step: 0.5,
            blocks: false,
            stops: &stops,
            steep,
        };
        let origin = params.origin();
        let grid = Grid::new(params, &heights)?;
        for chunk in 0..grid.chunk_count() {
            let tile = Tile::new(&grid, chunk)?;
            tile.mesh(&mut scratch, &mut mesh)?;
            let row = tile.x().len() + 1;
            let mut words = Vec::new();
            let entry = tile.append_smooth(&mut scratch, &mut words)?;
            let min_y = mesh
                .vertices
                .iter()
                .map(|v| v.position[1])
                .fold(f32::INFINITY, f32::min);
            let max_y = mesh
                .vertices
                .iter()
                .map(|v| v.position[1])
                .fold(f32::NEG_INFINITY, f32::max);
            assert_eq!(entry.lo[1], min_y);
            assert_eq!(entry.hi[1], max_y);
            let header = tile.x().len() + tile.z().len() + 2;
            let pairs = &words[header..];
            assert_eq!(pairs.len(), mesh.vertices.len().div_ceil(2) * 5);
            for (index, vertex) in mesh.vertices.iter().enumerate() {
                let i = index % row + tile.x().start;
                let j = index / row + tile.z().start;
                let h = grid.sample(i, j).unwrap();
                let slope = |low: f32, high: f32, cells: usize| (low - high) / (0.7 * cells as f32);
                let sx = slope(
                    grid.sample(i.saturating_sub(1), j).unwrap(),
                    grid.sample((i + 1).min(width), j).unwrap(),
                    if i == 0 || i == width { 1 } else { 2 },
                );
                let sz = slope(
                    grid.sample(i, j.saturating_sub(1)).unwrap(),
                    grid.sample(i, (j + 1).min(depth)).unwrap(),
                    if j == 0 || j == depth { 1 } else { 2 },
                );
                let len = (sx * sx + 1.0 + sz * sz).sqrt();
                let normal = [sx / len, 1.0 / len, sz / len];
                let point = [origin[0] + i as f32 * 0.7, h, origin[1] + j as f32 * 0.7];
                let expected = Vertex::new(point, normal, grid.color(h, normal[1]));
                assert_eq!(*vertex, expected);
                let p = &pairs[index / 2 * 5..index / 2 * 5 + 5];
                let pair = [
                    u64::from(p[0]),
                    u64::from(p[1]),
                    u64::from(p[2]),
                    u64::from(p[3]),
                    u64::from(p[4]),
                ];
                let first = [
                    pair[0],
                    pair[1] & 0xff_ffff,
                    (pair[1] >> 24) | ((pair[2] & 0xffff) << 8),
                ];
                let second = [
                    (pair[2] >> 16) | ((pair[3] & 0xffff) << 16),
                    (pair[3] >> 16) | ((pair[4] & 0xff) << 16),
                    pair[4] >> 8,
                ];
                let unpacked = if index % 2 == 0 { first } else { second };
                assert_eq!(
                    unpacked,
                    [
                        u64::from(vertex.position[1].to_bits()),
                        u64::from(vertex.normal),
                        u64::from(vertex.color & 0xff_ffff),
                    ]
                );
            }
        }
    }
    Ok(())
}

#[test]
fn stops_blend_between_their_heights() -> Result<(), Error> {
    let stops = [
        ColorStop {
            height: 0.0,
            color: 0xff00_0000,
        },
        ColorStop {
            height: 2.0,
            color: 0xff64_6464,
        },
        ColorStop {
            height: 3.0,
            color: 0xff00_00c8,
        },
    ];
    let grid = Grid::new(
        GridParams {
            width: 1,
            depth: 1,
            cell: 1.0,
            step: 0.5,
            blocks: false,
            stops: &stops,
            steep: None,
        },
        &[0.0; 4],
    )?;
    let red: Vec<u32> = [-1.0, 0.0, 0.5, 1.0, 2.0, 2.5, 3.0, 9.0]
        .into_iter()
        .map(|h| grid.color(h, 1.0) & 255)
        .collect();
    assert_eq!(red, [0, 0, 25, 50, 100, 150, 200, 200]);
    let green: Vec<u32> = [2.0, 2.5, 3.0]
        .into_iter()
        .map(|h| (grid.color(h, 1.0) >> 8) & 255)
        .collect();
    assert_eq!(green, [100, 50, 0]);
    Ok(())
}

#[test]
fn normals_round_to_the_nearest_step() {
    let mut values: Vec<f32> = (0..128)
        .flat_map(|step| {
            let half = (step as f32 + 0.5) / 127.0;
            [half.next_down(), half, half.next_up()]
        })
        .collect();
    values.extend((0..=4000).map(|i| i as f32 / 3000.0));
    values.extend([f32::MAX, f32::from_bits(1)]);
    for value in values {
        for side in [value, -value] {
            let step = u32::from((side.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8);
            assert_eq!(Vertex::new([0.0; 3], [side, 0.0, 0.0], 0).normal, step);
            assert_eq!(
                Vertex::new([0.0; 3], [0.0, side, side], 0).normal,
                (step << 8) | (step << 16)
            );
        }
    }
    assert_eq!(Vertex::new([0.0; 3], [f32::NAN, 0.0, 1.0], 0).normal, 127 << 8);
}

#[test]
fn noise_bit_patterns() -> Result<(), Error> {
    let noise = Noise {
        seed: 7,
        amplitude: 6.0,
        scale: 24.0,
        octaves: 4,
    };
    let bits: Vec<u32> = [(0.0, 0.0), (0.5, 1.0), (7.0, 11.0), (34.5, 16.0)]
        .into_iter()
        .map(|(x, z)| Ok(noise.height(x, z)?.to_bits()))
        .collect::<Result<_, Error>>()?;
    assert_eq!(bits, [0x405e_d172, 0x4060_a9ed, 0x4060_54b5, 0x3fe2_214a]);
    Ok(())
}

#[test]
fn noise_rejects_invalid_dimensions_and_non_finite_inputs() {
    let noise = Noise {
        seed: 7,
        amplitude: 6.0,
        scale: 24.0,
        octaves: 4,
    };
    assert_eq!(
        noise.heights(usize::MAX, 1, 1.0, &mut []),
        Err(Error::InvalidDimensions)
    );
    assert_eq!(
        noise.heights(1, MAX_CELLS + 1, 1.0, &mut []),
        Err(Error::InvalidDimensions)
    );
    assert_eq!(noise.height(f32::INFINITY, 0.0), Err(Error::InvalidData));
    assert_eq!(noise.height(0.0, f32::MAX), Err(Error::InvalidData));
    let mut heights = vec![0.0; 257 * 257];
    assert_eq!(
        noise.heights(256, 256, f32::NAN, &mut heights),
        Err(Error::InvalidData)
    );
    assert!(heights.iter().all(|&h| h == 0.0));
}

#[test]
fn noise_rows_match_point_evaluation() -> Result<(), Error> {
    let mut heights = vec![0.0; 68 * 34];
    for cell in [0.01_f32, 0.0625, 0.31, 100.0] {
        for scale in [0.01_f32, 8.0, 19.7, 65536.0] {
            let noise = Noise {
                seed: 0xdead_beef,
                amplitude: 13.0,
                scale,
                octaves: 8,
            };
            noise.heights(67, 33, cell, &mut heights)?;
            for z in 0..=33 {
                for x in 0..=67 {
                    assert_eq!(
                        heights[z * 68 + x].to_bits(),
                        noise.height(x as f32 * cell, z as f32 * cell)?.to_bits()
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn shared_strip_has_every_original_triangle_with_its_winding() {
    let key = |a: u32, b: u32, c: u32| -> u64 {
        let vertices = [a, b, c];
        let min = vertices.into_iter().min().unwrap();
        let first = vertices.into_iter().position(|v| v == min).unwrap();
        (u64::from(vertices[first]) << 32)
            | (u64::from(vertices[(first + 1) % 3]) << 16)
            | u64::from(vertices[(first + 2) % 3])
    };
    let expected: Vec<u64> = FULL_INDICES
        .chunks_exact(3)
        .map(|tri| key(tri[0], tri[1], tri[2]))
        .collect();
    let mut actual = Vec::new();
    for strip in STRIP_INDICES.split(|&v| v == u16::MAX) {
        let vertices: Vec<u32> = strip.iter().copied().map(u32::from).collect();
        for i in 2..vertices.len() {
            if i % 2 == 0 {
                actual.push(key(vertices[i - 2], vertices[i - 1], vertices[i]));
            } else {
                actual.push(key(vertices[i - 1], vertices[i - 2], vertices[i]));
            }
        }
    }
    assert_eq!(actual.len(), expected.len());
    for (primitive, face) in actual.into_iter().enumerate() {
        let x = primitive / 512 * 8 + (primitive % 16) / 2;
        let z = (primitive / 16) % 32;
        assert_eq!(face, expected[(z * 32 + x) * 2 + primitive % 2]);
        let ids = [
            (face >> 32) as usize,
            ((face >> 16) & 0xffff) as usize,
            (face & 0xffff) as usize,
        ];
        let corners: BTreeSet<usize> = ids.into_iter().map(|id| (id % 33 + 2 * (id / 33)) % 3).collect();
        assert_eq!(corners, BTreeSet::from([0, 1, 2]));
    }
}

#[test]
fn edited_rows_reconstruct_full_pages_across_a_chunk_seam() -> Result<(), Error> {
    let stops = [
        ColorStop {
            height: 0.0,
            color: 0xff11_1111,
        },
        ColorStop {
            height: 1.0,
            color: 0xffee_eeee,
        },
    ];
    let params = GridParams {
        width: 64,
        depth: 32,
        cell: 0.5,
        step: 0.5,
        blocks: false,
        stops: &stops,
        steep: None,
    };
    let mut heights = vec![0.0; 65 * 33];
    Noise {
        seed: 93,
        amplitude: 1.0,
        scale: 16.0,
        octaves: 4,
    }
    .heights(64, 32, 0.5, &mut heights)?;
    let original = heights.clone();
    let grid_before = Grid::new(params, &original)?;
    let mut scratch = TileScratch::default();
    let before: Vec<Vec<u32>> = [0, 1]
        .into_iter()
        .map(|chunk| {
            let mut words = Vec::new();
            Tile::new(&grid_before, chunk)?.append_smooth(&mut scratch, &mut words)?;
            Ok(words)
        })
        .collect::<Result<_, Error>>()?;
    let mut dirty = Vec::new();
    for center in [0.0_f32, 0.5, -1.5] {
        sculpt(
            params,
            &mut heights,
            Brush {
                center: [center, 7.0],
                radius: 2.0,
                amount: 0.1,
                scale_y: 1.0,
                local_min: [center - 2.0, 5.0],
                local_max: [center + 2.0, 9.0],
                world_x: [1.0, 0.0, 0.0, 0.0],
                world_z: [0.0, 0.0, 1.0, 0.0],
            },
            &mut dirty,
        )?;
    }
    let grid_after = Grid::new(params, &heights)?;
    let base_offset = 9u32;
    let sources = [base_offset, base_offset + SMOOTH_WORD_COUNT as u32];
    let mut patch = Vec::new();
    let mut offsets = Vec::new();
    for index in 0..2 {
        let tile = Tile::new(&grid_after, index)?;
        let mut expected = Vec::new();
        tile.append_smooth(&mut scratch, &mut expected)?;
        let offset = patch.len();
        offsets.push(offset);
        tile.append_edit(&original, sources[index], &expected, 0, &mut patch)?;
        assert_eq!(patch[offset], sources[index]);
        let vertex = |words: &[u32], start: usize, idx: usize| -> [u32; 3] {
            let pair = start + idx / 2 * 5;
            let first = words[pair + 1];
            let second = words[pair + 2];
            let middle = words[pair + 3];
            let last = words[pair + 4];
            let normal = if idx % 2 == 0 {
                first & 0x00ff_ffff
            } else {
                (middle >> 16) | ((last & 255) << 16)
            };
            let color = if idx % 2 == 0 {
                (first >> 24) | (second << 8)
            } else {
                last >> 8
            };
            let height = if idx % 2 == 0 {
                words[pair]
            } else {
                (second >> 16) | (middle << 16)
            };
            [height, normal, color | 0xff00_0000]
        };
        let mut changed = 0usize;
        for z in 0..33 {
            let header = patch[offset + 1 + z];
            let first = (header & 63) as usize;
            let end = ((header >> 6) & 63) as usize;
            let row = offset + (header >> 12) as usize;
            for x in 0..33 {
                let i = z * 33 + x;
                let value = if x >= first && x < end {
                    changed += 1;
                    vertex(&patch, row, i - ((z * 33 + first) / 2) * 2)
                } else {
                    vertex(&before[index], 66, i)
                };
                assert_eq!(value, vertex(&expected, 66, i));
            }
        }
        assert!(changed > 0);
        assert!(changed < 33 * 33 / 4);
    }
    Ok(())
}

#[test]
fn chunk_edges_share_identical_vertices_and_colors() -> Result<(), Error> {
    let stops = [
        ColorStop {
            height: 0.0,
            color: 0xff11_1111,
        },
        ColorStop {
            height: 1.0,
            color: 0xffee_eeee,
        },
    ];
    let mut heights = vec![0.0; 65 * 33];
    Noise {
        seed: 93,
        amplitude: 1.0,
        scale: 16.0,
        octaves: 4,
    }
    .heights(64, 32, 1.0, &mut heights)?;
    let grid = Grid::new(
        GridParams {
            width: 64,
            depth: 32,
            cell: 1.0,
            step: 0.5,
            blocks: false,
            stops: &stops,
            steep: Some(0xff00_aaff),
        },
        &heights,
    )?;
    let mut scratch = TileScratch::default();
    let mut left = Mesh::default();
    let mut right = Mesh::default();
    Tile::new(&grid, 0)?.mesh(&mut scratch, &mut left)?;
    Tile::new(&grid, 1)?.mesh(&mut scratch, &mut right)?;
    for j in 0..=32 {
        assert_eq!(left.vertices[j * 33 + 32], right.vertices[j * 33]);
    }
    Ok(())
}

#[test]
fn appending_packed_tiles_preserves_existing_words_and_matches_page() -> Result<(), Error> {
    let mut heights = vec![0.0; 65 * 33];
    Noise {
        seed: 93,
        amplitude: 1.0,
        scale: 16.0,
        octaves: 4,
    }
    .heights(64, 32, 1.0, &mut heights)?;
    let grid = Grid::new(
        GridParams {
            width: 64,
            depth: 32,
            cell: 1.0,
            step: 0.5,
            blocks: false,
            stops: &[],
            steep: None,
        },
        &heights,
    )?;
    let mut scratch = TileScratch::default();
    let mut appended = vec![101u32, 201];
    let first = Tile::new(&grid, 1)?.append_smooth(&mut scratch, &mut appended)?;
    let second = Tile::new(&grid, 0)?.append_smooth(&mut scratch, &mut appended)?;
    let mut page_words = Vec::new();
    let mut page_entries = Vec::new();
    append_smooth_page(&grid, 0..2, &mut scratch, &mut page_words, &mut page_entries)?;
    let mut expected = vec![101u32, 201];
    expected.extend_from_slice(&page_words[SMOOTH_WORD_COUNT..]);
    expected.extend_from_slice(&page_words[..SMOOTH_WORD_COUNT]);
    assert_eq!(appended, expected);
    assert_eq!(
        page_entries.iter().map(|e| e.offset).collect::<Vec<_>>(),
        [0, SMOOTH_WORD_COUNT as u32]
    );
    assert_eq!(
        page_entries.iter().map(|e| e.lo).collect::<Vec<_>>(),
        [second.lo, first.lo]
    );
    assert_eq!(
        page_entries.iter().map(|e| e.hi).collect::<Vec<_>>(),
        [second.hi, first.hi]
    );
    Ok(())
}

#[test]
fn smooth_tile_halo_clamps_at_every_edge_of_thin_terrain() -> Result<(), Error> {
    for (width, depth) in [(1usize, 37usize), (37, 1)] {
        let mut heights = vec![0.0; (width + 1) * (depth + 1)];
        Noise {
            seed: 93,
            amplitude: 1.0,
            scale: 16.0,
            octaves: 4,
        }
        .heights(width, depth, 1.0, &mut heights)?;
        let grid = Grid::new(
            GridParams {
                width,
                depth,
                cell: 1.0,
                step: 0.5,
                blocks: false,
                stops: &[],
                steep: None,
            },
            &heights,
        )?;
        for index in 0..grid.chunk_count() {
            let tile = Tile::new(&grid, index)?;
            for j in tile.z().start as i32 - 1..=tile.z().end as i32 + 1 {
                for i in tile.x().start as i32 - 1..=tile.x().end as i32 + 1 {
                    let corner = grid
                        .sample(
                            i.clamp(0, width as i32) as usize,
                            j.clamp(0, depth as i32) as usize,
                        )
                        .unwrap();
                    assert_eq!(tile.halo_height(i, j).unwrap().to_bits(), corner.to_bits());
                }
            }
        }
    }
    Ok(())
}
