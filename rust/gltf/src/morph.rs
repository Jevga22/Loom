use super::{animation::*, math::*, *};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Clone, Default)]
pub(super) struct Targets {
    pub weights: Vec<f32>,
    pub deltas: Vec<[Vec<f32>; 2]>,
}
fn check(values: &[f32], what: &str) -> Result<()> {
    if values.iter().all(|v| v.abs() <= 1000.) {
        Ok(())
    } else {
        Err(LimitExceeded(format!(
            "{what} morph weights are beyond ±1000.0"
        )))
    }
}
fn spend(room: &mut usize, count: usize, copies: usize) -> Result<()> {
    *room = count
        .checked_mul(copies)
        .and_then(|n| n.checked_mul(4))
        .and_then(|n| room.checked_sub(n))
        .ok_or_else(|| LimitExceeded("morph data is larger than the limit".into()))?;
    Ok(())
}
impl Targets {
    pub fn keep(
        &mut self,
        store: &mut Store<'_>,
        list: &[json::Value<'_>],
        counts: [usize; 2],
        copies: usize,
        room: &mut usize,
        what: &str,
    ) -> Result<()> {
        self.weights.resize(list.len(), 0.);
        check(&self.weights, what)?;
        for (k, raw) in list.iter().enumerate() {
            let target = raw
                .object()
                .ok_or_else(|| Malformed(format!("{what} morph target is not an object")))?;
            let label = format!("{what} target {k}");
            let mut deltas = [Vec::new(), Vec::new()];
            for (j, key) in ["POSITION", "NORMAL"].iter().enumerate() {
                if counts[j] == 0 {
                    continue;
                }
                let Some(i) = target.optional(key, store.accessors().len(), &label)? else {
                    continue;
                };
                if store.accessors()[i].count() != counts[j] / 3 {
                    return Err(Malformed(format!("{label} count differs from POSITION")));
                }
                let values = store.floats(i, &["VEC3"], &format!("{label} {key}"))?;
                if values.iter().any(|v| v.abs() > 1e9) {
                    return Err(LimitExceeded(format!("{label} {key} is beyond ±1e+09")));
                }
                if values.iter().any(|&v| v != 0.) {
                    spend(room, values.len(), copies)?;
                    deltas[j] = values.to_vec()
                }
            }
            self.deltas.push(deltas);
        }
        Ok(())
    }
    pub fn bake(&mut self, m: &Matrix, normals: &[f32]) {
        if self.deltas.is_empty() {
            return;
        }
        let [x, y, z, _] = m.map(|v| xyz(v).map(f64::from));
        let length = |v| dot64(v, v).sqrt();
        let sign = if is_mirrored(m) { -1. } else { 1. };
        let [a, b, c] = [cross64(y, z), cross64(z, x), cross64(x, y)].map(|v| v.map(|n| n * sign));
        let map = |v: [f32; 3]| {
            let [x, y, z] = v.map(f64::from);
            std::array::from_fn(|i| a[i] * x + b[i] * y + c[i] * z)
        };
        for [p, n] in &mut self.deltas {
            for v in p.as_chunks_mut::<3>().0 {
                *v = std::array::from_fn(|i| m[0][i] * v[0] + m[1][i] * v[1] + m[2][i] * v[2]);
            }
            for (d, base) in n
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(normals.as_chunks::<3>().0)
            {
                let len = length(map(*base));
                *d = if len > 0. && len.is_finite() {
                    let v = map(*d).map(|n| n / len);
                    let reach = length(v);
                    if !reach.is_finite() {
                        [0.; 3]
                    } else if reach > 1e6 {
                        v.map(|n| (n * (1e6 / reach)) as f32)
                    } else {
                        v.map(|n| n as f32)
                    }
                } else {
                    [0.; 3]
                }
            }
        }
    }
}
#[derive(Default)]
pub(super) struct Bindings(HashMap<usize, (usize, Vec<usize>)>);
impl Bindings {
    pub fn bind(&mut self, node: usize, targets: usize, mesh: usize, what: &str) -> Result<()> {
        if targets != 0 {
            let (count, meshes) = self.0.entry(node).or_insert_with(|| (targets, Vec::new()));
            if targets != *count {
                return Err(Malformed(format!(
                    "{what} morph target count differs from the other primitives"
                )));
            }
            meshes.push(mesh)
        }
        Ok(())
    }
    pub fn clips(
        &self,
        animations: &Animations,
        joints: &[Clip],
        store: &mut Store<'_>,
        limits: Limits,
        room: &mut usize,
    ) -> Result<Vec<MorphClip>> {
        let mut clips = Vec::new();
        let mut names: HashSet<_> = joints.iter().map(|c| c.name.clone()).collect();
        let mut left = limits.total_keys;
        for (ai, a) in animations.entries.iter().enumerate() {
            let mut tracks = Vec::new();
            let mut duration = 0f32;
            for (&node, &index) in &a.weights {
                let Some(&(components, ref meshes)) = self.0.get(&node) else {
                    continue;
                };
                let what = format!("animation {ai} sampler {index}");
                let s = a.samplers[index];
                let times = s.times(store, limits, &what)?;
                let values = store.floats(s.output, &["SCALAR"], &format!("{what} output"))?;
                if times
                    .len()
                    .checked_mul(components)
                    .and_then(|n| n.checked_mul(if s.mode == Mode::Cubic { 3 } else { 1 }))
                    != Some(values.len())
                {
                    return Err(Malformed(format!(
                        "{what} output count does not match its input and morph targets"
                    )));
                }
                let data = Data {
                    times,
                    values,
                    components,
                    mode: s.mode,
                };
                let times = track_times(&merge(&[&data]).into(), &[&data], limits.keys_per_track)?;
                let Some(&end) = times.last() else { continue };
                duration = duration.max(end);
                left = times
                    .len()
                    .checked_mul(meshes.len())
                    .and_then(|n| left.checked_sub(n))
                    .ok_or_else(|| {
                        LimitExceeded(format!("more than {} morph keyframes", limits.total_keys))
                    })?;
                spend(
                    room,
                    times.len().saturating_mul(components + 1),
                    meshes.len(),
                )?;
                let weights = resample(&data, &times)?;
                check(&weights, &what)?;
                let track = Arc::new(MorphTrack { times, weights });
                tracks.extend(meshes.iter().map(|&m| (m, track.clone())));
            }
            if tracks.is_empty() {
                continue;
            }
            check_duration(ai, duration, limits.duration)?;
            if clips.len() >= limits.clips {
                return Err(LimitExceeded(format!(
                    "more than {} animations",
                    limits.clips
                )));
            }
            let name = joints
                .iter()
                .find(|c| c.index == ai)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| unique(&a.name, ai, &mut names, limits));
            tracks.sort_unstable_by_key(|t| t.0);
            clips.push(MorphClip {
                name,
                duration,
                tracks,
            })
        }
        Ok(clips)
    }
}
pub(super) struct MorphClip {
    pub name: String,
    pub duration: f32,
    pub tracks: Vec<(usize, Arc<MorphTrack>)>,
}
pub(super) struct MorphTrack {
    pub times: Arc<[f32]>,
    pub weights: Vec<f32>,
}
fn resample(d: &Data, times: &[f32]) -> Result<Vec<f32>> {
    let c = d.components;
    let mut out = Vec::with_capacity(
        times
            .len()
            .checked_mul(c)
            .ok_or_else(|| LimitExceeded("morph data is larger than the limit".into()))?,
    );
    let last = d.times.len() - 1;
    let key = |k| {
        if d.mode == Mode::Cubic {
            (k * 3 + 1) * c
        } else {
            k * c
        }
    };
    let mut lo = 0;
    for &t in times {
        if t <= d.times[0] || t >= d.times[last] {
            let a = key(if t <= d.times[0] { 0 } else { last });
            out.extend_from_slice(&d.values[a..a + c]);
            continue;
        }
        while d.times[lo + 1] <= t {
            lo += 1
        }
        let span = d.times[lo + 1] - d.times[lo];
        let u = if span > 1e-9 {
            ((t - d.times[lo]) / span).clamp(0., 1.)
        } else {
            0.
        };
        let v = &d.values[key(lo)..];
        match d.mode {
            Mode::Step => out.extend_from_slice(&v[..c]),
            Mode::Linear => out.extend((0..c).map(|i| v[i] + (v[i + c] - v[i]) * u)),
            Mode::Cubic => {
                let u2 = u * u;
                let u3 = u2 * u;
                let a = 2. * u3 - 3. * u2 + 1.;
                let b = (u3 - 2. * u2 + u) * span;
                let e = 3. * u2 - 2. * u3;
                let f = (u3 - u2) * span;
                out.extend(
                    (0..c).map(|i| a * v[i] + b * v[i + c] + e * v[i + 3 * c] + f * v[i + 2 * c]),
                );
            }
        }
    }
    Ok(out)
}
