use super::{mesh_words, to_bytes};
use crate::{LoomBridgeAnswer, REFUSED_ANSWER};
use loom_terrain_particles::Mesh;
pub(crate) use loom_terrain_particles::primitives::Primitive;
use loom_terrain_particles::primitives::VoxelModel;

pub(crate) fn mesh(primitive: Primitive) -> LoomBridgeAnswer {
    crate::bytes(|| {
        let mut mesh = Mesh::default();
        primitive.build(&mut mesh).ok()?;
        to_bytes(mesh_words(&mesh)?)
    })
}

pub(crate) fn raster_mesh_data(id: u64) -> LoomBridgeAnswer {
    crate::bytes(|| {
        let mesh = crate::find::<loom_raster_3d::Mesh>(id)?;
        let mut data = loom_terrain_particles::Mesh {
            vertices: mesh
                .vertices()
                .iter()
                .map(|v| loom_terrain_particles::Vertex::new(v.position, v.normal, v.color))
                .collect(),
            indices: mesh.indices().to_vec(),
            ..Default::default()
        };
        data.compute_bounds();
        to_bytes(mesh_words(&data)?)
    })
}

#[repr(C)]
pub(crate) struct LoomVoxelSurface {
    pub(crate) data: LoomBridgeAnswer,
    lo: [f32; 3],
    hi: [f32; 3],
}

impl LoomVoxelSurface {
    pub(crate) const fn empty(data: LoomBridgeAnswer) -> Self {
        Self { data, lo: [0.; 3], hi: [0.; 3] }
    }
}

pub(crate) fn voxel_mesh(
    size: [usize; 3],
    scale: f32,
    palette: &[u32],
    cells: &[u8],
    shaded: bool,
) -> LoomVoxelSurface {
    let Some(surface) = loom_render::scene_pictures::voxel_quads(size, cells, palette, scale, shaded) else {
        return LoomVoxelSurface::empty(REFUSED_ANSWER);
    };
    LoomVoxelSurface {
        lo: surface.lo,
        hi: surface.hi,
        data: crate::keep(|q: &loom_render::scene_pictures::VoxelQuads| q.count(), || Some(surface)),
    }
}

#[repr(C)]
pub(crate) struct LoomVoxelModelAnswer {
    pub(crate) data: LoomBridgeAnswer,
    pub(crate) scale: f32,
}

impl LoomVoxelModelAnswer {
    pub(crate) const fn empty(data: LoomBridgeAnswer) -> Self {
        Self { data, scale: 0.0 }
    }
}

pub(crate) fn voxel_model(
    size: [usize; 3],
    scale: f32,
    palette: &[u32],
    grid: &[u8],
) -> LoomVoxelModelAnswer {
    let Some(model) = VoxelModel::decode(size, palette, grid, scale) else {
        return LoomVoxelModelAnswer::empty(REFUSED_ANSWER);
    };
    let data = crate::bytes(|| {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(size_of_val(model.palette()) + model.cells().len())
            .ok()?;
        for color in model.palette() {
            bytes.extend_from_slice(&color.to_le_bytes());
        }
        bytes.extend_from_slice(model.cells());
        Some(bytes)
    });
    LoomVoxelModelAnswer {
        data,
        scale: model.scale(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Mesh, Primitive, mesh, mesh_words, to_bytes, voxel_model};
    use crate::{DONE, REFUSED_ANSWER, find, free};

    #[test]
    fn primitives_match_the_mesh_wire_format() {
        for primitive in [
            Primitive::Box,
            Primitive::Card,
            Primitive::CardGrid { cells: 0 },
            Primitive::Plane,
            Primitive::Sphere {
                segments: 4,
                rings: 2,
            },
            Primitive::Cylinder { segments: 256 },
            Primitive::Cylinder { segments: 2 },
        ] {
            let mut expected = Mesh::default();
            primitive.build(&mut expected).expect("primitive mesh");
            let expected =
                to_bytes(mesh_words(&expected).expect("mesh words")).expect("mesh bytes");
            let answer = mesh(primitive);
            assert_eq!(answer.state, DONE);
            assert_eq!(*find::<Vec<u8>>(answer.id).expect("mesh output"), expected);
            assert!(free(answer.id));
        }
    }

    #[test]
    fn primitives_voxel_model_preserves_palette_scale_and_raw_cells() {
        let palette = [0, 0x8912_3456, 0x0080_0201];
        let size = [5, 1, 1];
        let answer = voxel_model(size, f32::NAN, &palette, b"A2BCB2");
        assert_eq!(answer.data.state, DONE);
        assert_eq!(answer.scale.to_bits(), (1.0_f32 / 16.0).to_bits());
        assert_eq!(
            *find::<Vec<u8>>(answer.data.id).expect("voxel output"),
            [
                0, 0, 0, 0xff, 0x12, 0x34, 0x56, 0xff, 0x80, 2, 1, 0xff, 0, 1, 1, 2, 1,
            ]
        );
        assert!(free(answer.data.id));
        for grid in [b"5D", b"6B", b"4B"] {
            assert_eq!(
                voxel_model(size, f32::NAN, &palette, grid).data,
                REFUSED_ANSWER
            );
        }
        assert_eq!(voxel_model(size, 1.0, &[], b"5A").data, REFUSED_ANSWER);
    }
}
