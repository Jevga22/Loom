use crate::bounds::{Bounds, Ext, high, higher, low, lower};
use crate::clip::MorphTrack;
use crate::player::Mode;
use loom_model_payload as payload;
use loom_scene_3d::Submesh;
use loom_terrain_particles::rig_math::{Vec3, add, length, scale};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
}

const MORPH_TILE: usize = 256;

#[derive(Debug)]
pub struct Target {
    count: usize,
    vertices: Vec<u32>,
    rows: Rows,
}

#[cfg(target_arch = "aarch64")]
#[derive(Debug, Default)]
struct Rows {
    mx: Vec<f32>,
    my: Vec<f32>,
    mz: Vec<f32>,
    tx: Vec<f32>,
    ty: Vec<f32>,
    tz: Vec<f32>,
}

#[cfg(not(target_arch = "aarch64"))]
#[derive(Debug, Default)]
struct Rows {
    moves: Vec<Vec3>,
    turns: Vec<Vec3>,
}

#[derive(Debug)]
pub struct Morph {
    rest: Vec<f32>,
    targets: Vec<Arc<Target>>,
    touched: Vec<u32>,
    dense: bool,
    count: usize,
}

impl Target {
    fn new(target: &payload::Target<'_>, mesh: &payload::Mesh<'_>) -> Self {
        let vector =
            |rows: &[[[u8; 4]; 3]], i: usize| rows.get(i).map(|v| v.map(f32::from_le_bytes));
        let rows = target
            .positions
            .rows::<3>()
            .len()
            .max(target.normals.rows::<3>().len());
        Self::collect(mesh.positions.rows::<3>().len(), rows, |i| {
            (
                vector(target.positions.rows(), i),
                vector(target.normals.rows(), i),
                vector(mesh.normals.rows(), i),
            )
        })
    }

    pub fn from_deltas(
        count: usize,
        positions: &[Vec3],
        normals: &[Vec3],
        base: &[Vec3],
    ) -> Option<Self> {
        if count > u32::MAX as usize
            || (!positions.is_empty() && positions.len() != count)
            || (!normals.is_empty() && (normals.len() != count || base.len() != count))
        {
            return None;
        }
        Some(Self::collect(
            count,
            positions.len().max(normals.len()),
            |i| {
                (
                    positions.get(i).copied(),
                    normals.get(i).copied(),
                    base.get(i).copied(),
                )
            },
        ))
    }

    fn collect(
        count: usize,
        rows: usize,
        get: impl Fn(usize) -> (Option<Vec3>, Option<Vec3>, Option<Vec3>),
    ) -> Self {
        let mut result = Self {
            count,
            vertices: Vec::new(),
            rows: Rows::default(),
        };
        for i in 0..rows {
            let (shift, turn, normal) = get(i);
            let shift = shift.unwrap_or_default();
            let turn = turn.map(|turn| {
                let long = normal.map_or(0.0, length);
                if long > 1e-6 {
                    turn.map(|v| v / long)
                } else {
                    [0.0; 3]
                }
            });
            if shift != [0.0; 3] || turn.is_some_and(|turn| turn != [0.0; 3]) {
                result.vertices.push(i as u32);
                result.rows.push(shift, turn);
            }
        }
        if result.vertices.len() == count {
            result.vertices = Vec::new();
        }
        result
    }

    pub fn deltas(&self) -> impl ExactSizeIterator<Item = (u32, Vec3, Vec3)> + '_ {
        (0..self.rows.len()).map(|i| {
            let (shift, turn) = self.rows.get(i);
            (
                self.vertices.get(i).copied().unwrap_or(i as u32),
                shift,
                turn,
            )
        })
    }
}

pub trait MorphVertex: Copy {
    fn position(&mut self) -> &mut Vec3;
    fn normal(&mut self) -> &mut Vec3;
}

impl MorphVertex for Vertex {
    fn position(&mut self) -> &mut Vec3 {
        &mut self.position
    }
    fn normal(&mut self) -> &mut Vec3 {
        &mut self.normal
    }
}

#[cfg(target_arch = "aarch64")]
impl Rows {
    fn push(&mut self, shift: Vec3, turn: Option<Vec3>) {
        self.mx.push(shift[0]);
        self.my.push(shift[1]);
        self.mz.push(shift[2]);
        if let Some(turn) = turn {
            self.tx.push(turn[0]);
            self.ty.push(turn[1]);
            self.tz.push(turn[2]);
        }
    }

    fn len(&self) -> usize {
        self.mx.len()
    }

    fn turned(&self) -> bool {
        !self.tx.is_empty()
    }

    fn get(&self, i: usize) -> (Vec3, Vec3) {
        (
            [self.mx[i], self.my[i], self.mz[i]],
            if i < self.tx.len() {
                [self.tx[i], self.ty[i], self.tz[i]]
            } else {
                [0.0; 3]
            },
        )
    }

    fn add_tile(
        &self,
        rows: Range<usize>,
        change: f32,
        [px, py, pz]: [&mut [f32]; 3],
        [nx, ny, nz]: [&mut [f32]; 3],
    ) {
        let (mx, my, mz) = (
            &self.mx[rows.clone()],
            &self.my[rows.clone()],
            &self.mz[rows.clone()],
        );
        for k in 0..rows.len() {
            px[k] += mx[k] * change;
            py[k] += my[k] * change;
            pz[k] += mz[k] * change;
        }
        if !self.tx.is_empty() {
            let (tx, ty, tz) = (
                &self.tx[rows.clone()],
                &self.ty[rows.clone()],
                &self.tz[rows.clone()],
            );
            for k in 0..rows.len() {
                nx[k] += tx[k] * change;
                ny[k] += ty[k] * change;
                nz[k] += tz[k] * change;
            }
        }
    }

    fn add<V: MorphVertex>(&self, vertices: &[u32], change: f32, out: &mut [V]) -> bool {
        let shift = |vertex: &mut V, delta: Vec3| {
            let p = vertex.position();
            *p = add(*p, scale(delta, change));
        };
        let update = |vertex: &mut V, delta: Vec3, turn: Vec3| {
            shift(vertex, delta);
            let n = vertex.normal();
            *n = add(*n, scale(turn, change));
        };
        if vertices.is_empty() {
            if self.tx.is_empty() {
                for (i, vertex) in out.iter_mut().enumerate() {
                    shift(vertex, [self.mx[i], self.my[i], self.mz[i]]);
                }
            } else {
                for (i, vertex) in out.iter_mut().enumerate() {
                    update(
                        vertex,
                        [self.mx[i], self.my[i], self.mz[i]],
                        [self.tx[i], self.ty[i], self.tz[i]],
                    );
                }
                return true;
            }
        } else if self.tx.is_empty() {
            for (i, &v) in vertices.iter().enumerate() {
                shift(&mut out[v as usize], [self.mx[i], self.my[i], self.mz[i]]);
            }
        } else {
            for (i, &v) in vertices.iter().enumerate() {
                update(
                    &mut out[v as usize],
                    [self.mx[i], self.my[i], self.mz[i]],
                    [self.tx[i], self.ty[i], self.tz[i]],
                );
            }
        }
        false
    }
}

#[cfg(not(target_arch = "aarch64"))]
impl Rows {
    fn push(&mut self, shift: Vec3, turn: Option<Vec3>) {
        self.moves.push(shift);
        self.turns.extend(turn);
    }

    fn len(&self) -> usize {
        self.moves.len()
    }

    fn turned(&self) -> bool {
        !self.turns.is_empty()
    }

    fn get(&self, i: usize) -> (Vec3, Vec3) {
        (
            self.moves[i],
            self.turns.get(i).copied().unwrap_or_default(),
        )
    }

    fn add_tile(
        &self,
        rows: Range<usize>,
        change: f32,
        [px, py, pz]: [&mut [f32]; 3],
        [nx, ny, nz]: [&mut [f32]; 3],
    ) {
        for (((x, y), z), delta) in px.iter_mut().zip(py).zip(pz).zip(&self.moves[rows.clone()]) {
            *x += delta[0] * change;
            *y += delta[1] * change;
            *z += delta[2] * change;
        }
        if !self.turns.is_empty() {
            for (((x, y), z), turn) in nx.iter_mut().zip(ny).zip(nz).zip(&self.turns[rows]) {
                *x += turn[0] * change;
                *y += turn[1] * change;
                *z += turn[2] * change;
            }
        }
    }

    fn add<V: MorphVertex>(&self, vertices: &[u32], change: f32, out: &mut [V]) -> bool {
        let shift = |vertex: &mut V, delta| {
            let p = vertex.position();
            *p = add(*p, scale(delta, change));
        };
        let update = |vertex: &mut V, (&delta, &turn): (&Vec3, &Vec3)| {
            shift(vertex, delta);
            let n = vertex.normal();
            *n = add(*n, scale(turn, change));
        };
        let pairs = self.moves.iter().zip(&self.turns);
        if vertices.is_empty() {
            if self.turns.is_empty() {
                for (vertex, &delta) in out.iter_mut().zip(&self.moves) {
                    shift(vertex, delta);
                }
            } else {
                for (vertex, pair) in out.iter_mut().zip(pairs) {
                    update(vertex, pair);
                }
                return true;
            }
        } else if self.turns.is_empty() {
            for (&v, &delta) in vertices.iter().zip(&self.moves) {
                shift(&mut out[v as usize], delta);
            }
        } else {
            for (&v, pair) in vertices.iter().zip(pairs) {
                update(&mut out[v as usize], pair);
            }
        }
        false
    }
}

impl Morph {
    pub(crate) fn new(mesh: &payload::Mesh<'_>) -> Option<Self> {
        if mesh.targets.is_empty() {
            return None;
        }
        let targets = mesh
            .targets
            .iter()
            .map(|target| Arc::new(Target::new(target, mesh)))
            .collect();
        Self::from_targets(mesh.morph_weights.floats().collect(), targets)
    }

    pub fn from_targets(rest: Vec<f32>, targets: Vec<Arc<Target>>) -> Option<Self> {
        let count = targets.first()?.count;
        if rest.len() != targets.len() || targets.iter().any(|target| target.count != count) {
            return None;
        }
        let dense = targets
            .iter()
            .any(|t| t.vertices.is_empty() && t.rows.len() > 0);
        let mut touched = Vec::new();
        if !dense && targets.iter().any(|t| !t.vertices.is_empty()) {
            let mut marks = vec![false; count];
            for target in &targets {
                for &v in &target.vertices {
                    marks[v as usize] = true;
                }
            }
            touched.extend((0..count).filter(|&i| marks[i]).map(|i| i as u32));
        }
        Some(Self {
            rest,
            targets,
            touched,
            dense,
            count,
        })
    }

    pub fn touched_count(&self) -> usize {
        if self.dense {
            self.count
        } else {
            self.touched.len()
        }
    }

    fn active(&self, weights: &[f32]) -> impl Iterator<Item = (&Target, f32)> {
        self.targets
            .iter()
            .zip(weights.iter().zip(&self.rest))
            .map(|(target, (weight, rest))| (target.as_ref(), weight - rest))
            .filter(|(target, change)| *change != 0.0 && target.rows.len() > 0)
    }

    pub fn moves(&self, weights: &[f32]) -> bool {
        weights.len() == self.rest.len() && self.active(weights).next().is_some()
    }

    pub fn apply(&self, weights: &[f32], base: &Submesh<'_>, out: &mut Vec<Vertex>) -> bool {
        if base.positions.len() != self.count
            || base.normals.len() != self.count
            || !self.moves(weights)
        {
            return false;
        }
        if self.dense && self.active(weights).all(|(t, _)| t.vertices.is_empty()) {
            self.apply_dense_soa(weights, &base.positions, &base.normals, out);
            return true;
        }
        let source = |i: usize| Vertex {
            position: base.positions[i],
            normal: base.normals[i],
        };
        if !self.dense && out.len() == base.positions.len() {
            for &v in &self.touched {
                out[v as usize] = source(v as usize);
            }
        } else {
            out.clear();
            out.extend((0..base.positions.len()).map(source));
        }
        self.deform(weights, out, |i| base.normals[i]);
        true
    }

    fn apply_dense_soa(
        &self,
        weights: &[f32],
        positions: &[Vec3],
        normals: &[Vec3],
        out: &mut Vec<Vertex>,
    ) {
        let count = self.count;
        if out.len() != count {
            out.resize(count, Vertex::default());
        }
        let mut px = [0.0f32; MORPH_TILE];
        let mut py = [0.0f32; MORPH_TILE];
        let mut pz = [0.0f32; MORPH_TILE];
        let mut nx = [0.0f32; MORPH_TILE];
        let mut ny = [0.0f32; MORPH_TILE];
        let mut nz = [0.0f32; MORPH_TILE];
        let mut bx = [0.0f32; MORPH_TILE];
        let mut by = [0.0f32; MORPH_TILE];
        let mut bz = [0.0f32; MORPH_TILE];
        let mut dense_passes = 0usize;
        for (target, _) in self.active(weights) {
            if target.rows.turned() {
                dense_passes += 1;
            }
        }
        let mut start = 0usize;
        while start < count {
            let len = (count - start).min(MORPH_TILE);
            let end = start + len;
            let pos = &positions[start..end];
            let norm = &normals[start..end];
            for k in 0..len {
                let p = pos[k];
                let n = norm[k];
                px[k] = p[0];
                py[k] = p[1];
                pz[k] = p[2];
                nx[k] = n[0];
                ny[k] = n[1];
                nz[k] = n[2];
                bx[k] = n[0];
                by[k] = n[1];
                bz[k] = n[2];
            }
            for (target, change) in self.active(weights) {
                target.rows.add_tile(
                    start..end,
                    change,
                    [&mut px[..len], &mut py[..len], &mut pz[..len]],
                    [&mut nx[..len], &mut ny[..len], &mut nz[..len]],
                );
            }
            if dense_passes > 0 {
                for k in 0..len {
                    let (x, y, z) = (nx[k], ny[k], nz[k]);
                    let long = ((x * x + y * y) + z * z).sqrt();
                    let ok = (long > 1e-6) & long.is_finite();
                    let m = 0u32.wrapping_sub(u32::from(ok));
                    let safe = f32::from_bits((long.to_bits() & m) | (0x3f80_0000 & !m));
                    nx[k] = f32::from_bits(((x / safe).to_bits() & m) | (bx[k].to_bits() & !m));
                    ny[k] = f32::from_bits(((y / safe).to_bits() & m) | (by[k].to_bits() & !m));
                    nz[k] = f32::from_bits(((z / safe).to_bits() & m) | (bz[k].to_bits() & !m));
                }
                if dense_passes > 1 {
                    let mut ls = [0.0f32; MORPH_TILE];
                    for k in 0..len {
                        let (x, y, z) = (nx[k], ny[k], nz[k]);
                        ls[k] = ((x * x + y * y) + z * z).sqrt();
                    }
                    for k in 0..len {
                        let mut long = ls[k];
                        if long == 1.0 {
                            continue;
                        }
                        let (mut x, mut y, mut z) = (nx[k], ny[k], nz[k]);
                        for pass in 1..dense_passes {
                            if pass > 1 {
                                long = ((x * x + y * y) + z * z).sqrt();
                                if long == 1.0 {
                                    break;
                                }
                            }
                            if long > 1e-6 && long.is_finite() {
                                x /= long;
                                y /= long;
                                z /= long;
                            } else {
                                (x, y, z) = (bx[k], by[k], bz[k]);
                            }
                        }
                        nx[k] = x;
                        ny[k] = y;
                        nz[k] = z;
                    }
                }
            }
            let dst = &mut out[start..end];
            for k in 0..len {
                dst[k] = Vertex {
                    position: [px[k], py[k], pz[k]],
                    normal: [nx[k], ny[k], nz[k]],
                };
            }
            start = end;
        }
    }

    pub fn apply_into<V: MorphVertex>(&self, weights: &[f32], base: &[V], out: &mut [V]) -> bool {
        if base.len() != self.count || out.len() != self.count || !self.moves(weights) {
            return false;
        }
        if self.dense {
            out.copy_from_slice(base);
        } else {
            for &i in &self.touched {
                out[i as usize] = base[i as usize];
            }
        }
        self.deform(weights, out, |i| {
            let mut v = base[i];
            *v.normal()
        });
        true
    }

    fn deform<V: MorphVertex>(
        &self,
        weights: &[f32],
        out: &mut [V],
        base_normal: impl Fn(usize) -> Vec3,
    ) {
        let mut dense_passes = 0;
        for (target, change) in self.active(weights) {
            if target.rows.add(&target.vertices, change, out) {
                dense_passes += 1;
            }
        }
        let normalize = |v: &mut V, i: usize, passes: usize| {
            let normal = v.normal();
            for _ in 0..passes {
                let long = length(*normal);
                if passes > 1 && long == 1.0 {
                    break;
                }
                *normal = if long > 1e-6 && long.is_finite() {
                    normal.map(|n| n / long)
                } else {
                    base_normal(i)
                };
            }
        };
        for (target, _) in self
            .active(weights)
            .filter(|(target, _)| target.rows.turned())
        {
            for &v in &target.vertices {
                normalize(&mut out[v as usize], v as usize, 1);
            }
        }
        if dense_passes <= 4 {
            for _ in 0..dense_passes {
                for (i, vertex) in out.iter_mut().enumerate() {
                    normalize(vertex, i, 1);
                }
            }
        } else {
            for (i, vertex) in out.iter_mut().enumerate() {
                normalize(vertex, i, dense_passes);
            }
        }
    }
}

pub struct Reach(Vec<Bounds>);

fn include_weights(ranges: &mut [[f32; 2]], weights: impl Iterator<Item = f32>) {
    let targets = ranges.len();
    for (i, weight) in weights.enumerate() {
        let [lo, hi] = ranges[i % targets];
        ranges[i % targets] = [lower(lo, weight), higher(hi, weight)];
    }
}

fn extend_reach(reach: &mut Bounds, shift: Vec3, from: f32, to: f32) {
    let (a, b) = (scale(shift, from), scale(shift, to));
    reach.lo = add(reach.lo, low(a, b));
    reach.hi = add(reach.hi, high(a, b));
}

impl Morph {
    pub fn vertex_count(&self) -> usize {
        self.count
    }
    pub fn reach(&self, weights: &[f32]) -> Option<Reach> {
        if self.rest.is_empty() || weights.is_empty() {
            return None;
        }
        let mut ranges: Vec<_> = self.rest.iter().map(|&w| [w, w]).collect();
        include_weights(&mut ranges, weights.iter().copied());
        if ranges.iter().all(|[lo, hi]| lo == hi) {
            return None;
        }
        let mut reach = vec![Bounds::ZERO; self.count];
        for ((target, range), rest) in self.targets.iter().zip(ranges).zip(&self.rest) {
            let [from, to] = range.map(|v| v - rest);
            if from != to {
                for (i, shift, _) in target.deltas() {
                    extend_reach(&mut reach[i as usize], shift, from, to);
                }
            }
        }
        Some(Reach(reach))
    }
}

impl Reach {
    pub fn all(model: &payload::Model<'_>) -> Vec<Option<Self>> {
        let mut ranges: Vec<Vec<[f32; 2]>> = model
            .meshes()
            .iter()
            .map(|mesh| mesh.morph_weights.floats().map(|w| [w, w]).collect())
            .collect();
        for track in model.morph_clips().iter().flat_map(|clip| &clip.tracks) {
            let ranges = &mut ranges[track.mesh as usize];
            include_weights(ranges, track.weights.floats());
        }
        model
            .meshes()
            .iter()
            .zip(ranges)
            .map(|(mesh, ranges)| Self::new(mesh, &ranges))
            .collect()
    }

    fn new(mesh: &payload::Mesh<'_>, ranges: &[[f32; 2]]) -> Option<Self> {
        if ranges.iter().all(|[lo, hi]| lo == hi) {
            return None;
        }
        let mut reach = vec![Bounds::ZERO; mesh.positions.rows::<3>().len()];
        for ((target, range), rest) in mesh
            .targets
            .iter()
            .zip(ranges)
            .zip(mesh.morph_weights.floats())
        {
            let [from, to] = range.map(|v| v - rest);
            if from == to {
                continue;
            }
            for (reach, shift) in reach.iter_mut().zip(target.positions.rows()) {
                let shift = shift.map(f32::from_le_bytes);
                extend_reach(reach, shift, from, to);
            }
        }
        Some(Self(reach))
    }

    pub fn around(&self, vertex: usize, position: Vec3) -> Bounds {
        Bounds {
            lo: add(position, self.0[vertex].lo),
            hi: add(position, self.0[vertex].hi),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Layout {
    pub(crate) starts: Vec<usize>,
    pub(crate) rest: Vec<f32>,
    joints: Vec<Option<usize>>,
}

impl Layout {
    pub(crate) fn new(meshes: &[payload::Mesh<'_>], joint_count: usize) -> Self {
        let mut layout = Self::empty();
        for mesh in meshes {
            let indices = mesh.joint_indices.iter().map(|j| u16::from_le_bytes(*j));
            layout.push(
                mesh.morph_weights.floats(),
                joint_count,
                indices.zip(mesh.joint_weights.floats()),
            );
        }
        layout
    }

    pub fn empty() -> Self {
        Self {
            starts: vec![0],
            rest: Vec::new(),
            joints: Vec::new(),
        }
    }

    fn push(
        &mut self,
        rest: impl Iterator<Item = f32>,
        count: usize,
        pairs: impl Iterator<Item = (u16, f32)>,
    ) {
        let start = self.rest.len();
        self.rest.extend(rest);
        self.starts.push(self.rest.len());
        self.joints.push(if self.rest.len() == start {
            None
        } else {
            heaviest_joint(pairs, count)
        });
    }

    pub fn fade(weights: &mut [f32], from: &[f32], share: f32) {
        for (weight, from) in weights.iter_mut().zip(from) {
            *weight = from + (*weight - from) * share;
        }
    }

    pub fn mix(
        &self,
        tracks: &[MorphTrack],
        time: f32,
        w: f32,
        mode: Mode,
        within: impl Fn(Option<usize>) -> bool,
        weights: &mut [f32],
    ) {
        for track in tracks.iter().filter(|track| within(self.joint(track))) {
            let weights = &mut weights[self.starts[track.submesh]..];
            for ((weight, value), first) in weights.iter_mut().zip(track.at(time)).zip(track.key(0))
            {
                *weight = match mode {
                    Mode::Add => *weight + (value - first) * w,
                    _ if w >= 1.0 => value,
                    _ => *weight + (value - *weight) * w,
                };
            }
        }
    }

    pub fn pose(&self, tracks: &[MorphTrack], time: f32, weights: &mut [f32]) {
        weights.copy_from_slice(&self.rest);
        for track in tracks {
            for (weight, value) in weights[self.starts[track.submesh]..]
                .iter_mut()
                .zip(track.at(time))
            {
                *weight = value;
            }
        }
    }

    pub fn joint(&self, track: &MorphTrack) -> Option<usize> {
        self.joints[track.submesh]
    }
}

pub struct MorphAnimation {
    layout: Layout,
    tracks: std::collections::BTreeMap<usize, Vec<MorphTrack>>,
}

impl Default for MorphAnimation {
    fn default() -> Self {
        Self {
            layout: Layout::empty(),
            tracks: Default::default(),
        }
    }
}

impl MorphAnimation {
    pub fn push(&mut self, morph: Option<&Morph>, count: usize, joints: &[u16], weights: &[f32]) {
        let rest = morph.map_or(&[][..], |m| m.rest.as_slice());
        self.layout.push(
            rest.iter().copied(),
            count,
            joints.iter().copied().zip(weights.iter().copied()),
        );
    }

    pub fn offsets(&self) -> &[usize] {
        &self.layout.starts
    }

    pub fn rest(&self) -> &[f32] {
        &self.layout.rest
    }

    pub fn track(
        &mut self,
        clip: usize,
        submesh: usize,
        times: &[f32],
        weights: &[f32],
    ) -> Option<()> {
        let [start, end, ..] = self.layout.starts.get(submesh..)? else {
            return None;
        };
        if start == end
            || times.is_empty()
            || times.len().checked_mul(end - start)? != weights.len()
            || !times.iter().chain(weights).all(|f| f.is_finite())
            || times.windows(2).any(|w| w[0] > w[1])
        {
            return None;
        }
        self.tracks.entry(clip).or_default().push(MorphTrack {
            submesh,
            times: times.to_vec(),
            weights: weights.to_vec(),
        });
        Some(())
    }

    fn tracks(&self, clip: usize) -> &[MorphTrack] {
        self.tracks.get(&clip).map_or(&[], Vec::as_slice)
    }

    pub fn pose(&self, clip: usize, time: f32, weights: &mut [f32]) -> Option<()> {
        if weights.len() != self.rest().len() {
            return None;
        }
        self.layout.pose(self.tracks(clip), time, weights);
        Some(())
    }

    pub fn layer(
        &self,
        sample: crate::Sample,
        mask: impl Fn(usize) -> bool,
        snapshot: &[f32],
        weights: &mut [f32],
        scratch: &mut Vec<f32>,
    ) -> Option<()> {
        if weights.len() != self.rest().len() {
            return None;
        }
        if sample.mode == Mode::From {
            let origin = if let Some(clip) = sample.clip {
                scratch.resize(weights.len(), 0.);
                self.layout.pose(self.tracks(clip), sample.time, scratch);
                &scratch[..]
            } else if snapshot.len() == weights.len() {
                snapshot
            } else {
                return None;
            };
            Layout::fade(weights, origin, sample.weight);
        } else if sample.weight > 0. {
            self.layout.mix(
                self.tracks(sample.clip?),
                sample.time,
                sample.weight,
                sample.mode,
                |j| sample.joint.is_none() || j.is_some_and(&mask),
                weights,
            );
        }
        Some(())
    }
}

fn heaviest_joint(pairs: impl Iterator<Item = (u16, f32)>, count: usize) -> Option<usize> {
    let mut totals = vec![0.0; count];
    for (joint, weight) in pairs {
        *totals.get_mut(usize::from(joint))? += weight;
    }
    let mut best = None;
    for (joint, &total) in totals.iter().enumerate() {
        if total > best.map_or(0.0, |best: usize| totals[best]) {
            best = Some(joint);
        }
    }
    best
}

#[test]
fn morph_layers_keep_masks_snapshots_and_mesh_offsets() {
    use crate::Sample;

    let target = Arc::new(Target::from_deltas(1, &[[1., 0., 0.]], &[], &[]).unwrap());
    let morph = Morph::from_targets(vec![0.25], vec![target]).unwrap();
    let mut animation = MorphAnimation::default();
    animation.push(None, 2, &[], &[]);
    animation.push(Some(&morph), 2, &[1, 0], &[0.5, 0.5]);
    animation.push(Some(&morph), 2, &[0, 1], &[0.4, 0.6]);
    assert_eq!(animation.offsets(), [0, 0, 1, 2]);
    assert!(animation.track(0, 0, &[0.], &[0.]).is_none());
    assert!(animation.track(0, 1, &[0., 1.], &[1.]).is_none());
    assert!(animation.track(0, 2, &[1., 0.], &[1., 2.]).is_none());
    for index in 1..=2 {
        animation.track(0, index, &[0., 1.], &[1., 2.]).unwrap();
    }
    let mut weights = [0.; 2];
    let mut scratch = Vec::new();
    animation.pose(0, 0.5, &mut weights).unwrap();
    assert_eq!(weights, [1.5, 1.5]);
    let layer = Sample {
        clip: Some(0),
        time: 0.5,
        weight: 0.5,
        joint: Some(0),
        mode: Mode::Add,
    };
    animation
        .layer(layer, |j| j == 0, &[], &mut weights, &mut scratch)
        .unwrap();
    assert_eq!(weights, [1.75, 1.5]);
    let from = || Sample {
        clip: None,
        joint: None,
        mode: Mode::From,
        weight: 0.5,
        time: 0.5,
    };
    assert!(
        animation
            .layer(from(), |_| true, &[], &mut weights, &mut scratch)
            .is_none()
    );
    animation
        .layer(from(), |_| true, &[0.25, 0.5], &mut weights, &mut scratch)
        .unwrap();
    assert_eq!(weights, [1., 1.]);
    animation
        .layer(
            Sample {
                clip: Some(0),
                ..from()
            },
            |_| true,
            &[],
            &mut weights,
            &mut scratch,
        )
        .unwrap();
    assert_eq!(weights, [1.25, 1.25]);
    assert!(animation.pose(0, 0., &mut weights[..1]).is_none());
    animation.pose(9, 0., &mut weights).unwrap();
    assert_eq!(weights, animation.rest());
}
