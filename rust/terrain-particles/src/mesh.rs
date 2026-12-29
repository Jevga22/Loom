use crate::Error;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: u32,
    pub color: u32,
}

impl Vertex {
    pub fn new(position: [f32; 3], normal: [f32; 3], color: u32) -> Self {
        Self::from_packed(position, Self::pack_normal(normal), color)
    }

    pub const fn from_packed(position: [f32; 3], normal: u32, color: u32) -> Self {
        Self {
            position,
            normal,
            color,
        }
    }

    pub fn pack_normal(normal: [f32; 3]) -> u32 {
        let safe = if normal.into_iter().all(f32::is_finite) {
            normal
        } else {
            [0.0, 1.0, 0.0]
        };
        let [x, y, z] = safe.map(|side| {
            let value = side.clamp(-1.0, 1.0) * 127.0;
            let whole = value as i32;
            let remainder = value - whole as f32;
            let correction = i32::from(remainder >= 0.5) - i32::from(remainder <= -0.5);
            (whole + correction) as u32 & 0xff
        });
        x | y << 8 | z << 16
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

impl Mesh {
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn is_valid_for_upload(&self) -> bool {
        !self.vertices.is_empty()
            && !self.indices.is_empty()
            && self.indices.len().is_multiple_of(3)
            && self
                .vertices
                .iter()
                .all(|vertex| vertex.position.into_iter().all(|side| side.abs() <= 1e9))
            && self
                .indices
                .iter()
                .all(|&index| (index as usize) < self.vertices.len())
    }

    pub fn quad(
        &mut self,
        positions: [[f32; 3]; 4],
        normal: [f32; 3],
        colors: [u32; 4],
        flip: bool,
    ) -> Result<(), Error> {
        let normal = Vertex::pack_normal(normal);
        self.quad_vertices(
            std::array::from_fn(|index| {
                Vertex::from_packed(positions[index], normal, colors[index])
            }),
            flip,
        )
    }

    pub fn quad_vertices(&mut self, vertices: [Vertex; 4], flip: bool) -> Result<(), Error> {
        let base = u32::try_from(self.vertices.len()).map_err(|_| Error::IndexOverflow)?;
        let fourth = base.checked_add(3).ok_or(Error::IndexOverflow)?;
        let (first, last) = if flip {
            (base + 1, base)
        } else {
            (base, fourth)
        };
        self.vertices.extend(vertices);
        self.indices
            .extend([first, first + 1, first + 2, first, first + 2, last]);
        Ok(())
    }

    pub fn compute_bounds(&mut self) {
        let Some(first) = self.vertices.first() else {
            return;
        };
        let mut lo = first.position;
        let mut hi = first.position;
        for vertex in &self.vertices {
            for (axis, side) in vertex.position.into_iter().enumerate() {
                if side < lo[axis] {
                    lo[axis] = side;
                }
                hi[axis] = if side < hi[axis] { hi[axis] } else { side };
            }
        }
        self.lo = lo;
        self.hi = hi;
    }
}

#[cfg(test)]
mod tests {
    use super::{Mesh, Vertex};

    #[test]
    fn bounds_keep_first_zero_for_minimum_and_last_zero_for_maximum() {
        let mut mesh = Mesh {
            vertices: vec![
                Vertex::from_packed([-0.0, 0.0, 1.0], 0, 0),
                Vertex::from_packed([0.0, -0.0, -1.0], 0, 0),
            ],
            ..Mesh::default()
        };
        mesh.compute_bounds();
        assert_eq!(
            mesh.lo.map(f32::to_bits),
            [-0.0f32, 0.0, -1.0].map(f32::to_bits)
        );
        assert_eq!(
            mesh.hi.map(f32::to_bits),
            [0.0f32, -0.0, 1.0].map(f32::to_bits)
        );
    }

    #[test]
    fn normal_uses_signed_bytes_and_replaces_non_finite_vectors() {
        assert_eq!(Vertex::pack_normal([0.5, -0.5, -1.5]), 0x0081_c040);
        assert_eq!(Vertex::pack_normal([0.5, f32::NAN, -1.5]), 0x0000_7f00);
    }
}
