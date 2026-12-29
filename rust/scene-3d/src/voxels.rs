use loom_terrain_particles::{Mesh, Vertex};

struct Quad {
    face: u8,
    slice: u8,
    i: u8,
    j: u8,
    width: u8,
    height: u8,
    key: u16,
}

pub struct VoxelQuads {
    quads: Vec<Quad>,
    palette: [u32; 64],
    size: [usize; 3],
    scale: f32,
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

impl VoxelQuads {
    pub fn count(&self) -> usize {
        self.quads.len()
    }

    pub fn write(&self, vertices: &mut [Vertex], indices: &mut [u32]) -> bool {
        if vertices.len() != self.count() * 4 || indices.len() != self.count() * 6 {
            return false;
        }
        let [sx, _, sz] = self.size;
        let origin = [-(sx as f32) / 2., 0., -(sz as f32) / 2.];
        let [xs, ys, zs] = origin.map(|start| {
            std::array::from_fn::<_, 65, _>(|i| (start + i as f32) * self.scale)
        });
        let normal = [127, 129, 127 << 8, 129 << 8, 127 << 16, 129 << 16];
        let shades = [140, 183, 221, 255];
        for (index, ((q, v), t)) in self.quads.iter().zip(vertices.as_chunks_mut::<4>().0)
            .zip(indices.as_chunks_mut::<6>().0).enumerate()
        {
            let color = self.palette[(q.key & 63) as usize] & 0xff_ffff;
            let packed = normal[q.face as usize];
            let slice = q.slice as usize;
            let (i, j) = (q.i as usize, q.j as usize);
            let (end_i, end_j) = (i + q.width as usize, j + q.height as usize);
            let points = match q.face / 2 {
                0 => {
                    let x = xs[slice];
                    [[x, ys[i], zs[j]], [x, ys[end_i], zs[j]], [x, ys[end_i], zs[end_j]], [x, ys[i], zs[end_j]]]
                }
                1 => {
                    let y = ys[slice];
                    [[xs[j], y, zs[i]], [xs[j], y, zs[end_i]], [xs[end_j], y, zs[end_i]], [xs[end_j], y, zs[i]]]
                }
                _ => {
                    let z = zs[slice];
                    [[xs[i], ys[j], z], [xs[end_i], ys[j], z], [xs[end_i], ys[end_j], z], [xs[i], ys[end_j], z]]
                }
            };
            let levels = [8, 10, 12, 14].map(|k| ((q.key >> k) & 3) as usize);
            *v = std::array::from_fn(|k| Vertex::from_packed(points[k], packed, color | shades[levels[k]] << 24));
            if q.face & 1 != 0 {
                v.swap(1, 3);
            }
            let base = index as u32 * 4;
            *t = if levels[0] + levels[2] < levels[1] + levels[3] {
                [base + 1, base + 2, base + 3, base + 1, base + 3, base]
            } else {
                [base, base + 1, base + 2, base, base + 2, base + 3]
            };
        }
        true
    }
}

fn transpose(rows: &mut [u64; 64]) {
    fn swap<const N: usize>(rows: &mut [u64; 64], mask: u64) {
        for block in rows.chunks_exact_mut(2 * N) {
            let (a, b) = block.split_at_mut(N);
            for (lo, hi) in a.iter_mut().zip(b) {
                let bits = ((*lo >> N) ^ *hi) & mask;
                *lo ^= bits << N;
                *hi ^= bits;
            }
        }
    }
    swap::<32>(rows, 0xffff_ffff);
    swap::<16>(rows, 0x0000_ffff_0000_ffff);
    swap::<8>(rows, 0x00ff_00ff_00ff_00ff);
    swap::<4>(rows, 0x0f0f_0f0f_0f0f_0f0f);
    swap::<2>(rows, 0x3333_3333_3333_3333);
    swap::<1>(rows, 0x5555_5555_5555_5555);
}

fn occupied_row(cells: &[u8]) -> u64 {
    let (groups, tail) = cells.as_chunks::<8>();
    let mut bits = 0;
    for (index, group) in groups.iter().enumerate() {
        let low = 0x7f7f_7f7f_7f7f_7f7f;
        let nonzero = (u64::from_le_bytes(*group) + low) & !low;
        let mask = nonzero.wrapping_mul(0x0002_0408_1020_4081) >> 56;
        bits |= mask << (index * 8);
    }
    for (i, &value) in tail.iter().enumerate() {
        bits |= u64::from(value != 0) << (groups.len() * 8 + i);
    }
    bits
}

pub fn voxel_mesh(size: [usize; 3], cells: &[u8], palette: &[u32], scale: f32, ao: bool) -> Mesh {
    let Some(surface) = voxel_quads(size, cells, palette, scale, ao) else {
        return Mesh::default();
    };
    let mut mesh = Mesh {
        vertices: vec![Vertex::from_packed([0.; 3], 0, 0); surface.count() * 4],
        indices: vec![0; surface.count() * 6],
        lo: surface.lo,
        hi: surface.hi,
    };
    surface.write(&mut mesh.vertices, &mut mesh.indices);
    mesh
}

pub fn voxel_quads(size: [usize; 3], cells: &[u8], palette: &[u32], scale: f32, ao: bool) -> Option<VoxelQuads> {
    if !size.iter().all(|n| (1..=64).contains(n))
        || cells.len() != size.iter().product::<usize>()
        || !(1..=64).contains(&palette.len())
        || cells.iter().copied().max()? as usize >= palette.len()
    {
        return None;
    }
    let scale = if scale > 0. && scale <= 100. { scale } else { 1. / 16. };
    let mut mesh = VoxelQuads {
        quads: Vec::new(),
        palette: [0; 64],
        size,
        scale,
        lo: [0.; 3],
        hi: [0.; 3],
    };
    mesh.palette[..palette.len()].copy_from_slice(palette);
    let [sx, sy, sz] = size;
    let origin = [-(sx as f32) / 2., 0., -(sz as f32) / 2.];
    let stride = [1, sx * sz, sx];
    let mut solids = [vec![0u64; sx * sz], vec![0u64; sy * sx], vec![0u64; sz * sy]];
    let mut occupied = [0u64; 3];
    for (y, plane) in cells.chunks_exact(sx * sz).enumerate() {
        let mut rows = [0; 64];
        for (z, row) in plane.chunks_exact(sx).enumerate() {
            let bits = occupied_row(row);
            rows[z] = bits;
            solids[2][z * sy + y] = bits;
            occupied[0] |= bits;
            occupied[1] |= u64::from(bits != 0) << y;
            occupied[2] |= u64::from(bits != 0) << z;
        }
        transpose(&mut rows);
        solids[1][y * sx..][..sx].copy_from_slice(&rows[..sx]);
    }
    for z in 0..sz {
        let mut rows = [0; 64];
        rows[..sy].copy_from_slice(&solids[2][z * sy..][..sy]);
        transpose(&mut rows);
        for (column, &bits) in solids[0].chunks_exact_mut(sz).zip(&rows) {
            column[z] = bits;
        }
    }
    let mut keys = vec![0u16; (sx * sy).max(sx * sz).max(sy * sz)];
    let mut open = [0u64; 64];
    for (axis, solid) in solids.iter().enumerate() {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let (w, h) = (size[u], size[v]);
        let used = occupied[axis];
        if used == 0 {
            return Some(mesh);
        }
        let lo = used.trailing_zeros() as usize;
        let hi = 64 - used.leading_zeros() as usize;
        mesh.lo[axis] = (origin[axis] + lo as f32) * scale;
        mesh.hi[axis] = (origin[axis] + hi as f32) * scale;
        for positive in [true, false] {
            let mut slices = used;
            while slices != 0 {
                let s = slices.trailing_zeros() as usize;
                slices &= slices - 1;
                let next = if positive {
                    Some(s + 1)
                } else {
                    s.checked_sub(1)
                };
                let faces = next
                    .filter(|&k| k < size[axis])
                    .map(|k| &solid[k * h..k * h + h])
                    .unwrap_or(&[]);
                for j in 0..h {
                    let row = faces.get(j).copied().unwrap_or(0);
                    let mut bits = solid[s * h + j] & !row;
                    open[j] = bits;
                    if bits == 0 {
                        continue;
                    }
                    let below = faces.get(j.wrapping_sub(1)).copied().unwrap_or(0);
                    let above = faces.get(j + 1).copied().unwrap_or(0);
                    let corners = [
                        (row << 1, below, below << 1),
                        (row >> 1, below, below >> 1),
                        (row >> 1, above, above >> 1),
                        (row << 1, above, above << 1),
                    ]
                    .map(|(a, b, c)| (!(a | b | c) | (a ^ b) & c, !(a & b | (a | b) & c)));
                    while bits != 0 {
                        let i = bits.trailing_zeros() as usize;
                        bits &= bits - 1;
                        let mut key =
                            cells[s * stride[axis] + i * stride[u] + j * stride[v]] as u16;
                        if ao {
                            for (k, (a, b)) in corners.iter().enumerate() {
                                key |= (((a >> i) & 1 | ((b >> i) & 1) << 1) as u16) << (8 + 2 * k)
                            }
                        } else {
                            key |= 0xff00
                        }
                        keys[j * w + i] = key
                    }
                }
                for j in 0..h {
                    while open[j] != 0 {
                        let i = open[j].trailing_zeros() as usize;
                        let start = j * w + i;
                        let key = keys[start];
                        let mut width = 1;
                        let mut height = 1;
                        let length = (open[j] >> i).trailing_ones() as usize;
                        while width < length && keys[start + width] == key {
                            width += 1
                        }
                        let run = (u64::MAX >> (64 - width)) << i;
                        open[j] &= !run;
                        while j + height < h && open[j + height] & run == run {
                            let p = start + height * w;
                            if !keys[p..p + width].iter().all(|&x| x == key) {
                                break;
                            }
                            open[j + height] &= !run;
                            height += 1
                        }
                        mesh.quads.push(Quad {
                            face: (axis * 2 + usize::from(!positive)) as u8,
                            slice: (s + positive as usize) as u8,
                            i: i as u8,
                            j: j as u8,
                            width: width as u8,
                            height: height as u8,
                            key,
                        });
                    }
                }
            }
        }
    }
    Some(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occupancy_keeps_each_palette_slot_and_bit_order() {
        for bits in 0..=255 {
            for index in 1..64 {
                let cells = std::array::from_fn::<_, 8, _>(|i| if bits & (1 << i) != 0 { index } else { 0 });
                assert_eq!(occupied_row(&cells), bits);
            }
        }
    }
}
