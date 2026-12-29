const UNIFORMS: usize = 8 + 1024 / 4;
const INSTANCE: usize = 20;
const DESCRIPTOR: usize = 8;
const BATCH: usize = 4096 / (INSTANCE * 4);

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct LoomSceneDraw {
    mesh: u64,
    color: u64,
    relief: u64,
    finish: u64,
    light: u64,
    vertices: usize,
    indices: usize,
    stride: usize,
    group: usize,
    coverage: u32,
    sampler: u32,
    light_sampler: u32,
    red: f32,
    green: f32,
    blue: f32,
    threshold: f32,
    normal: f32,
    glyph: bool,
    cull: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct LoomSceneFrame {
    generation: u64,
    bones: usize,
    descriptors: usize,
    alpha: usize,
    glow: usize,
    tilt: usize,
    gloss: usize,
    table: usize,
    sets: usize,
    rects: usize,
    level: usize,
    style: usize,
    entries: usize,
    scalars: usize,
    shadow: usize,
    triangles: usize,
    ascii: bool,
    linear: bool,
    mapped: bool,
    blends: bool,
    emission: bool,
    shifted: bool,
    glyphs: bool,
    vignette: bool,
    valid: bool,
}

impl super::Number for LoomSceneDraw {}

fn id(words: &[u32], at: usize) -> u64 {
    u64::from(words[at]) | (u64::from(words[at + 1]) << 32)
}

pub(super) fn plan(words: &[u32], draws: &mut [LoomSceneDraw]) -> Option<LoomSceneFrame> {
    let n = draws.len();
    if !(UNIFORMS..=1 << 26).contains(&words.len())
        || words[5] & !127 != 0
        || words[6] as usize != n
        || n > words.len() / (INSTANCE + DESCRIPTOR)
        || words[7] as usize > words.len() / 16
    {
        return None;
    }
    let flags = words[5];
    let mut frame = LoomSceneFrame {
        generation: id(words, 0),
        ascii: flags & 1 != 0,
        linear: flags & 2 != 0,
        mapped: flags & 4 != 0,
        blends: flags & 8 != 0,
        emission: flags & 16 != 0,
        shifted: flags & 32 != 0,
        glyphs: flags & 64 != 0,
        ..Default::default()
    };
    let joints = words[7] as usize;
    frame.bones = UNIFORMS + n * INSTANCE;
    frame.descriptors = frame.bones + joints * 16;
    let maps = frame.descriptors + n * DESCRIPTOR;
    frame.alpha = maps + if frame.mapped { n * 8 } else { 0 };
    let mut glow = frame.alpha;
    if frame.blends {
        glow = glow
            .checked_add(*words.get(glow)? as usize)?
            .checked_add(1)?;
    }
    if glow > words.len() {
        return None;
    }
    frame.glow = glow;
    frame.tilt = glow + if frame.emission { n * 8 } else { 0 };
    frame.gloss = frame.tilt + if frame.shifted { 4 } else { 0 };
    frame.table = frame.gloss + if frame.linear { n * 40 } else { 0 };
    if frame.linear && (frame.shifted || frame.glyphs) {
        return None;
    }
    let table = words.get(frame.table..)?;
    if frame.ascii {
        if frame.linear
            || frame.shifted
            || frame.glyphs
            || table.len() < 37
            || !table[..6].iter().all(|v| (1..=16384).contains(v))
        {
            return None;
        }
        let header = table[8] as usize;
        frame.sets = header & 255;
        frame.rects = header >> 8 & 255;
        frame.level = header >> 16;
        frame.style = frame.table + 9 + 4 * (frame.rects + 2 * frame.sets);
        if frame.sets > 8
            || frame.rects > 32
            || !(2..=4).contains(&frame.level)
            || frame.style > words.len()
        {
            return None;
        }
    } else if frame.glyphs {
        if table.len() < 2 || !(1..=128).contains(&table[0]) || table[1] > 64 {
            return None;
        }
        frame.entries = table[0] as usize;
        frame.scalars = frame.table + 2 + frame.entries * 20;
        if words.len() != frame.scalars + table[1] as usize {
            return None;
        }
    } else if !table.is_empty() {
        return None;
    }
    if !frame.linear && f32::from_bits(words[47]) > 0.5 {
        let side = f32::from_bits(words[63]);
        if !(1.0..=4096.0).contains(&side) {
            return None;
        }
        frame.shadow = side as usize;
    }
    frame.vignette = !frame.linear && f32::from_bits(words[97]) > 0.;
    let mut start = 0;
    for i in 0..n {
        let d = frame.descriptors + i * DESCRIPTOR;
        let instance = UNIFORMS + i * INSTANCE;
        let params = words[instance + 17];
        let flags = words[d + 5];
        let coverage = flags & 3;
        let stride = words[d + 2] as usize;
        let vertices = words[d + 3] as usize;
        let indices = words[d + 4] as usize;
        let glyph = params & 3 == 3;
        if (stride != 20 && (frame.ascii || stride != 64))
            || coverage == 3
            || (stride != 64 && coverage != 0)
            || (glyph && (stride != 20 || ((params >> 8) & 127) as usize >= frame.entries))
            || (words[instance + 18] as usize).checked_add(words[instance + 19] as usize)? > joints
            || vertices == 0
            || indices == 0
            || !indices.is_multiple_of(3)
        {
            return None;
        }
        let mut draw = LoomSceneDraw {
            mesh: id(words, d),
            vertices,
            indices,
            stride,
            coverage,
            glyph,
            cull: flags & 12 == 4,
            threshold: match coverage {
                1 => f32::from_bits(words[d + 6]) - 0.001,
                2 => 0.999,
                _ => -1.,
            },
            normal: f32::from_bits(words[d + 7]),
            group: 1,
            ..Default::default()
        };
        if frame.mapped {
            let base = maps + i * 8;
            draw.color = id(words, base);
            draw.relief = id(words, base + 2);
            draw.finish = id(words, base + 4);
            draw.sampler = words[base + 6];
        } else {
            let key = (1 + 3 * i) as u64;
            if params & 16 != 0 {
                draw.color = key
            }
            if params & (1 << 24) != 0 {
                draw.relief = key + 1
            }
            if params & (1 << 25) != 0 {
                draw.finish = key + 2
            }
        }
        if frame.emission {
            let e = glow + i * 8;
            draw.light = id(words, e);
            draw.red = f32::from_bits(words[e + 2]);
            draw.green = f32::from_bits(words[e + 3]);
            draw.blue = f32::from_bits(words[e + 4]);
            draw.light_sampler = words[e + 5];
        }
        if i > 0
            && !frame.linear
            && !frame.glyphs
            && stride == 20
            && i - start < BATCH
            && draws[start].stride == 20
            && draws[start].mesh == draw.mesh
            && words[frame.descriptors + start * DESCRIPTOR + 5] == flags
        {
            draws[start].group += 1;
        } else {
            start = i;
        }
        draws[i] = draw;
        frame.triangles = frame.triangles.checked_add(indices / 3)?;
    }
    if frame.blends && !frame.linear {
        for &index in &words[frame.alpha + 1..glow] {
            if draws.get(index as usize)?.coverage != 2 {
                return None;
            }
        }
    }
    frame.valid = true;
    Some(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(n: usize) -> Vec<u32> {
        let mut frame = vec![0; UNIFORMS + n * (INSTANCE + DESCRIPTOR)];
        frame[6] = n as u32;
        for d in frame[UNIFORMS + n * INSTANCE..].chunks_exact_mut(DESCRIPTOR) {
            d[..5].copy_from_slice(&[42, 0, 20, 3, 3]);
        }
        frame
    }

    #[test]
    fn instances_share_an_upload_only_up_to_the_inline_limit() {
        let mut frame = scene(BATCH + 3);
        let mut draws = [LoomSceneDraw::default(); BATCH + 3];
        let last = frame.len() - DESCRIPTOR;
        frame[last + 5] = 4;
        let plan = plan(&frame, &mut draws).unwrap();
        assert_eq!(plan.triangles, draws.len());
        assert_eq!(draws[0].group, BATCH);
        assert_eq!(draws[BATCH].group, 2);
        assert!(draws[BATCH + 2].cull);
    }

    #[test]
    fn reads_maps_emission_and_blends_only_when_complete() {
        let mut frame = scene(1);
        frame[5] = 4 | 8 | 16;
        frame[UNIFORMS + INSTANCE + 2] = 64;
        frame[UNIFORMS + INSTANCE + 5] = 2;
        frame.extend([4, 1, 5, 0, 6, 0, 7, 0]);
        frame.extend([1, 0]);
        frame.extend([8, 0, 1f32.to_bits(), 0, 0, 9, 0, 0]);
        let mut draws = [LoomSceneDraw::default()];
        for end in 0..frame.len() {
            assert!(plan(&frame[..end], &mut draws).is_none());
        }
        let info = plan(&frame, &mut draws).unwrap();
        let item = draws[0];
        assert_eq!(item.color, 1 << 32 | 4);
        assert_eq!((item.relief, item.finish, item.light), (5, 6, 8));
        assert_eq!((item.sampler, item.light_sampler), (7, 9));
        assert_eq!(item.red, 1.);
        assert_eq!(item.threshold, 0.999);
        frame[info.alpha + 1] = 1;
        assert!(plan(&frame, &mut draws).is_none());
        frame[info.alpha] = u32::MAX;
        assert!(plan(&frame, &mut draws).is_none());
    }

    #[test]
    fn rejects_invalid_bone_glyph_and_ascii_ranges() {
        let mut frame = scene(1);
        let mut draws = [LoomSceneDraw::default()];
        frame[UNIFORMS + 19] = 1;
        assert!(plan(&frame, &mut draws).is_none());
        frame[UNIFORMS + 19] = 0;
        frame[UNIFORMS + 17] = 3;
        assert!(plan(&frame, &mut draws).is_none());
        frame[5] = 64;
        frame.extend([1, 0]);
        frame.extend([0; 20]);
        assert!(plan(&frame, &mut draws).is_some());
        frame[UNIFORMS + 17] |= 1 << 8;
        assert!(plan(&frame, &mut draws).is_none());
        let mut frame = scene(0);
        frame[5] = 1;
        frame.extend([1; 37]);
        frame[UNIFORMS + 8] = 3 << 16;
        assert!(plan(&frame, &mut []).is_some());
        frame[UNIFORMS + 8] += 33 << 8;
        assert!(plan(&frame, &mut []).is_none());
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Target {
    width: usize,
    height: usize,
    scale: f64,
    bytes: usize,
}

pub(super) fn grid_budget(size: [usize; 2], cap: isize, shadow: usize, frames: usize) -> usize {
    let area = size[0].saturating_mul(size[1]);
    let pixels = area
        .saturating_mul(frames)
        .saturating_add(shadow.saturating_mul(shadow));
    (cap.max(0) as usize)
        .saturating_sub(pixels.saturating_mul(4))
        .max(1 << 20)
}

pub(super) fn target(
    [width, height]: [f64; 2],
    scale: f64,
    cap: isize,
    shadow: usize,
    frames: usize,
    samples: usize,
    ascii: bool,
    memoryless: bool,
    tilt: bool,
) -> Target {
    let valid = 1.0..=16384.0;
    if !valid.contains(&width) || !valid.contains(&height) {
        return Target::default();
    }
    let mut scale = if scale.is_finite() {
        scale.clamp(1., 8.)
    } else {
        1.
    };
    let attachments = if ascii {
        3.
    } else if memoryless {
        0.
    } else {
        8. * samples as f64
    };
    let per_pixel = frames as f64 * 4. + attachments + if tilt { 4. / 3. } else { 0. };
    let bytes = width * height * per_pixel;
    let budget = grid_budget([0, 0], cap, shadow, frames) as f64;
    if bytes * (scale * scale) > budget {
        scale = (budget / bytes).sqrt();
    }
    let side = |v: f64| (v * scale).floor().clamp(1., 16384.) as usize;
    let (width, height) = (side(width), side(height));
    let draw = ((width * height) as f64 * per_pixel) as usize;
    let shadow_bytes = shadow.saturating_mul(shadow).saturating_mul(4);
    Target {
        width,
        height,
        scale,
        bytes: draw.saturating_add(shadow_bytes),
    }
}

#[test]
fn texture_budget_includes_the_depth_map_and_the_resolve_pass() {
    let main = target([200., 120.], 2., 1 << 26, 512, 3, 4, false, false, false);
    assert_eq!(
        (main.width, main.height, main.bytes),
        (400, 240, 400 * 240 * 44 + 512 * 512 * 4)
    );
    let cells = target(
        [200., 120.],
        f64::NAN,
        1 << 26,
        512,
        3,
        4,
        true,
        false,
        false,
    );
    assert_eq!(cells.bytes, 200 * 120 * 15 + 512 * 512 * 4);
    assert_eq!(
        grid_budget([200, 120], 1 << 26, 512, 3),
        (1 << 26) - 512 * 512 * 4 - 200 * 120 * 12
    );
    let small = target([8192., 4096.], 4., 0, 0, 3, 4, false, true, true);
    assert!(small.bytes <= 1 << 20 && small.scale < 1.);
    assert_eq!(
        target([0., 30.], 1., 0, 0, 3, 4, false, false, false).width,
        0
    );
}
