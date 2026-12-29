use crate::block::Block;
use crate::brush::{Brush, Tray};
use crate::math::*;
use crate::*;

impl Pass<'_> {
    fn plain(&self, id: u32, x: usize, y: usize) -> [u32; 2] {
        const EMPTY: u32 = u32::from_le_bytes([255, 0, 0, 128]);
        if id == 0 {
            return [self.clear, EMPTY];
        }
        let t = &self.triangles[id as usize - 1];
        if let Some(color) = t.even {
            return [color, EMPTY];
        }
        let v = t.corners(self);
        let weight = t.weight_at(x, y);
        let w = shares(weight);
        let world = interpolate(v.map(|p| p.world), w);
        if let Some(flat) = t.fog_base {
            return [pack(self.light.fogged(self.eye, flat, world)), EMPTY];
        }
        let surface = &self.surfaces[t.surface as usize];
        let albedo = interpolate(v.map(|p| p.color), w);
        let mut base = xyz(albedo);
        let mut normal = interpolate(v.map(|p| p.normal), w);
        let coords = v.map(|p| p.uv);
        let uv = interpolate(coords, w);
        let relief = Relief::new(v.map(|p| p.world), v.map(|p| p.normal), coords, self.linear);
        let side = if t.turned { -1. } else { 1. };
        if self.linear {
            let sum = weight[0] + weight[1] + weight[2];
            let slopes = [t.weight_x, t.weight_y].map(|step| {
                let bent = sub(interpolate(coords, step), scale(uv, step[0] + step[1] + step[2]));
                if sum > 0. { bent.map(|x| x / sum) } else { [0.; 2] }
            });
            let flipped = [uv[0], 1. - uv[1]];
            if let (Some(gloss), Some(map)) = (&surface.linear, &surface.normal_map)
                && gloss.lit
            {
                normal = relief.normal(normal, xyz(map.sample(flipped, Wrap::default())), surface.normal_scale);
            }
            let finish = surface.finish_map.as_ref().map_or([1.; 4], |map| map.sample(flipped, Wrap::default()));
            let normal = scale(unit(normal), side);
            return [plain_gloss(self, surface, base, (uv, slopes), (world, normal), finish), EMPTY];
        }
        let distance = dot(sub(self.eye, world), sub(self.eye, world)).sqrt();
        let upright = normal.map(|x| x / dot(normal, normal).max(1e-8).sqrt());
        let [far, facing] = [distance / (distance + 8.), dot(upright, [0.36, 0.8, 0.48]) * 0.5 + 0.5]
            .map(|x| (x.clamp(0., 1.) * 255.).round_ties_even() as u8);
        let info = [far, surface.ascii_style, surface.ascii_set, facing];
        let alpha = surface.coverage != Coverage::Opaque;
        let mut open = if alpha { 1. } else { albedo[3] };
        if let Some(map) = &surface.texture {
            let texel = if alpha { map.color(uv, surface.wrap) } else { map.sample(uv, surface.wrap) };
            base = mul(base, xyz(texel));
        }
        if let Some(map) = &surface.normal_map {
            normal = relief.normal(normal, xyz(map.sample(uv, surface.wrap)), surface.normal_scale);
        }
        let mut finished = surface.clone();
        if let Some(map) = &surface.finish_map {
            let [ao, rough, metal, _] = map.sample(uv, surface.wrap);
            open *= ao;
            finished.metalness = metal * surface.metalness;
            finished.gloss = 1. - rough * (1. - surface.gloss);
            finished.shininess = (10. * finished.gloss + 1.).exp2();
            finished.highlight_edge = (-20. / finished.shininess).exp2();
        }
        let normal = scale(normal, side);
        let mut lit = self.light.color(self.eye, &finished, base, open, world, normal, self.shadow_map());
        if surface.emission != [0.; 3] {
            let map = surface.emission_texture.as_ref();
            let glow = map.map_or([1.; 3], |map| xyz(map.sample(uv, surface.emission_wrap)));
            lit = add(lit, mul(surface.emission, glow));
        }
        [pack(self.light.fogged(self.eye, lit, world)), u32::from_le_bytes(info)]
    }
}

type Pair<const N: usize> = ([f32; N], [[f32; 2]; 2]);

fn plain_gloss(
    pass: &Pass<'_>,
    surface: &Surface,
    mut albedo: [f32; 3],
    (uv, slopes): Pair<2>,
    (world, normal): ([f32; 3], [f32; 3]),
    [open, rough, metal, _]: [f32; 4],
) -> u32 {
    let Some(gloss) = &surface.linear else {
        return gloss::bytes(albedo);
    };
    let sample = |map: &GlossMap, decodes: bool| {
        let [u, v, x, y] = map.transform;
        let [across, down] = slopes.map(|slope| mul(slope, [u, v]));
        map.texture.filtered(add(mul(uv, [u, v]), [x, y]), across, down, map.wrap, map.filter, decodes)
    };
    let own = [uv[0], 1. - uv[1]];
    if let Some(map) = &gloss.texture {
        albedo = mul(albedo, xyz(sample(map, true)));
    } else if let Some(map) = &surface.texture {
        let texel = map.filtered(own, [0.; 2], [0.; 2], WrapMode::Repeat, Filter::Linear, true);
        albedo = mul(albedo, xyz(texel));
    }
    let glow = gloss.glow.as_ref().map(|map| sample(map, false)).filter(|sample| sample[3] > 0.).map_or([0.; 3], |s| {
        let straight = xyz(s).map(|v| v / s[3].max(1e-4));
        scale(straight.map(gloss::linear), s[3] * gloss.emission)
    });
    if !gloss.lit {
        return gloss::bytes(add(albedo, glow));
    }
    let spread = |roughness: f32| roughness.max(0.089) * roughness.max(0.089);
    let fresnel = |facing: f32| {
        let squared = (1. - facing) * (1. - facing);
        squared * squared * (1. - facing)
    };
    let peak = |facing: f32, spread: f32| {
        let part = facing * facing * (spread * spread - 1.) + 1.;
        spread * spread / (part * part)
    };
    let metalness = metal * gloss.metalness;
    let (rough, coat) = (spread(rough * gloss.roughness), spread(gloss.coat_roughness));
    let towards_eye = unit(sub(pass.eye, world));
    let mirror = mix([0.04; 3], albedo, metalness);
    let facing = dot(normal, towards_eye);
    let eyed = facing.max(1e-4);
    let (mut diffuse, mut specular) = ([0.; 3], [0.; 3]);
    let light = &pass.light;
    let mut lamps = vec![(light.towards_sun, light.sun)];
    for point in light.points.iter().take(4) {
        let offset = sub(point.position, world);
        let squared = dot(offset, offset).max(1e-4);
        let share = squared / (point.range * point.range);
        if share < 1. {
            let window = 1. - share * share;
            let distance = squared.sqrt();
            lamps.push((offset.map(|v| v / distance), scale(point.color, window * window / squared)));
        }
    }
    for (towards, power) in lamps {
        let lit = dot(normal, towards);
        if lit <= 0. || power == [0.; 3] {
            continue;
        }
        let half = unit(add(towards, towards_eye));
        let tilt = dot(normal, half).clamp(0., 1.);
        let turn = dot(towards, half).clamp(0., 1.);
        let squared = rough * rough;
        let away = (eyed * eyed * (1. - squared) + squared).sqrt();
        let back = (lit * lit * (1. - squared) + squared).sqrt();
        let shade = 0.5 / (lit * away + eyed * back);
        let mut reflected = scale(mix(mirror, [1.; 3], fresnel(turn)), peak(tilt, rough) * shade);
        if gloss.clearcoat > 0. {
            let layer = (0.04 + 0.96 * fresnel(turn)) * gloss.clearcoat;
            let shine = layer * peak(tilt, coat) * 0.25 / (turn * turn).max(1e-4);
            reflected = add(scale(reflected, (1. - layer) * (1. - layer)), [shine; 3]);
        }
        let given = scale(power, lit);
        diffuse = add(diffuse, given);
        specular = add(specular, mul(given, reflected));
    }
    let matte = scale(albedo, 1. - metalness);
    let direct = add(mul(matte, diffuse), specular);
    let mut color = add(add(direct, scale(mul(albedo, light.ambient), open)), glow);
    if gloss.fill > 0. {
        let bounced = mul(matte, add([1. - 0.2772 * rough; 3], scale(matte, 0.3631 * rough)));
        let level = 1. - fresnel(facing.clamp(0., 1.)) * (1. - 1.1 * rough);
        color = add(color, scale(bounced, level * gloss.fill * open));
    }
    gloss::bytes(color)
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, count: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 24) % count
    }
    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.below(1 << 16) as f32 / 65536.
    }
    fn some<T>(&mut self, share: f32, make: impl FnOnce(&mut Self) -> T) -> Option<T> {
        (self.range(0., 1.) < share).then(|| make(self))
    }
    fn part(&mut self, wild: bool) -> f32 {
        const ODD: [f32; 8] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e9, -0., 1., 0.5];
        if wild && self.below(8) == 0 { ODD[self.below(8) as usize] } else { self.range(-2., 3.) }
    }
    fn texture(&mut self) -> Texture {
        let (width, height) = (1 + self.below(9) as usize, 1 + self.below(9) as usize);
        let pixels = (0..width * height).flat_map(|_| {
            let alpha = [0, 255, self.below(256) as u8][self.below(3) as usize];
            [self.below(256) as u8, self.below(256) as u8, self.below(256) as u8, 255].map(|v| v.min(alpha))
        });
        Texture::new(width, height, pixels.collect()).expect("texture")
    }
    fn mode(&mut self) -> WrapMode {
        [WrapMode::Repeat, WrapMode::Clamp, WrapMode::Mirror, WrapMode::Zero][self.below(4) as usize]
    }
    fn map(&mut self) -> GlossMap {
        GlossMap {
            texture: self.texture(),
            transform: std::array::from_fn(|_| self.range(-2., 2.)),
            wrap: self.mode(),
            filter: [Filter::Nearest, Filter::Linear, Filter::Trilinear][self.below(3) as usize],
        }
    }
    fn surface(&mut self) -> Surface {
        let mut surface = Surface::new(self.below(3) as u8, self.below(256) as u8, self.below(256) as u8);
        surface.receives = self.below(4) > 0;
        surface.ascii_style = self.below(8) as u8;
        surface.coverage = [Coverage::Opaque, Coverage::Mask(0.5)][self.below(2) as usize];
        surface.texture = self.some(0.6, Self::texture);
        surface.normal_map = self.some(0.4, Self::texture);
        surface.normal_scale = self.range(-1., 2.);
        surface.finish_map = self.some(0.4, Self::texture);
        surface.wrap = Wrap { u: self.mode(), v: self.mode() };
        surface.emission = self.some(0.3, |dice| [dice.range(0., 1.), 0.2, 0.]).unwrap_or_default();
        surface.emission_texture = self.some(0.5, Self::texture);
        surface.linear = self.some(0.8, |dice| Gloss {
            texture: dice.some(0.4, Self::map),
            glow: dice.some(0.3, Self::map),
            emission: dice.range(0., 2.),
            metalness: dice.range(0., 1.),
            roughness: dice.range(0., 1.),
            clearcoat: dice.range(-1., 1.).max(0.),
            coat_roughness: dice.range(0., 1.),
            fill: dice.range(-1., 1.).max(0.),
            lit: dice.below(5) > 0,
        });
        surface
    }
    fn mesh(&mut self, wild: bool) -> Mesh {
        let vertex = |_| Vertex {
            position: std::array::from_fn(|axis| if axis == 2 { self.range(0., 0.9) } else { self.range(-1.4, 1.4) }),
            normal: self.some(0.9, |dice| std::array::from_fn(|_| dice.range(-1., 1.))).unwrap_or_default(),
            color: self.below(1 << 32) as u32,
            uv: [self.part(wild), self.part(wild)],
        };
        let vertices = (0..24).map(vertex).collect();
        Mesh::new(vertices, (0..24).collect()).expect("mesh")
    }
    fn light(&mut self) -> Light {
        let sun = self.some(0.8, |dice| [dice.range(0.1, 2.), 0.5, 0.7]).unwrap_or_default();
        let mut light = Light { sun, ..Light::default() };
        light.towards_sun = unit([self.range(-1., 1.), self.range(-1., 1.), self.range(0.1, 1.)]);
        light.projection = self.some(0.7, |dice| {
            let mut matrix = IDENTITY;
            (matrix[0][0], matrix[1][1]) = (0.1, 0.1);
            matrix[2] = [dice.range(-0.04, 0.04), dice.range(-0.04, 0.04), 1., 0.];
            ShadowProjection { matrix, texel: 20. / 1024., bias: 0.001 }
        });
        light.shadow_ambient = self.range(0., 1.);
        light.fog = self.some(0.4, |dice| [dice.range(0., 1.), dice.range(0., 4.)]);
        light.mist = self.range(-1., 1.).max(0.);
        light.clouds = self.some(0.4, |dice| Clouds::new([0.5, dice.range(0.3, 4.), 0.5, 0.6], [1.5, 0.3]));
        for _ in 0..self.below(6) {
            let position = [self.range(-1., 1.), self.range(-1., 1.), self.range(-1., 2.)];
            light.points.push(PointLight { position, range: self.range(0.2, 3.), color: [0.9, 0.6, 0.3] });
        }
        for _ in 0..self.below(6) / 2 {
            let foot = [self.range(-1., 1.), self.range(-1., 1.), self.range(0., 1.)];
            light.contacts.push(Contact::new(foot, add(foot, [0., 0.4, 0.]), self.range(0.05, 0.5)));
        }
        light
    }
}

#[test]
fn rows_of_pixels_get_the_colors_of_single_pixels() {
    let mut dice = Dice(4154);
    let mut colors = std::collections::HashSet::new();
    let mut tray = Tray::default();
    for round in 0..120 {
        let mut scene = Scene::default();
        scene.view.eye = [dice.range(-1., 1.), dice.range(-1., 1.), 3.];
        scene.view.light = dice.light();
        scene.view.linear = round % 3 == 0;
        scene.view.ascii = round % 5 == 1;
        for _ in 0..3 {
            let (mesh, surface) = (dice.mesh(round % 4 == 3), dice.surface());
            scene.instances.push(Instance { mesh, transform: IDENTITY, color: u32::MAX, surface });
        }
        let (width, height) = (97, 8);
        let mut renderer = Renderer::default();
        renderer.set_lanes(1);
        renderer.draw(&scene, width, height).expect("random scene");
        let pass = Pass { frame: &renderer.frame, scene: &scene };
        for y in 0..height {
            let mut owners = Vec::new();
            while owners.len() < width {
                let x = owners.len();
                let mut pick = || {
                    let id = dice.below(pass.triangles.len() as u64 + 1) as u32;
                    let t = pass.triangles.get((id as usize).wrapping_sub(1))?;
                    ((t.min_x..=t.max_x).contains(&x) && (t.min_y..=t.max_y).contains(&y)).then_some((id, t.max_x + 1))
                };
                let picks: [Option<(u32, usize)>; 4] = std::array::from_fn(|_| pick());
                let ids = picks.map(|pick| pick.map_or(0, |(id, _)| id));
                let end = picks.into_iter().flatten().map(|(_, end)| end).min().unwrap_or(x + 1).min(width);
                let ids = if dice.below(3) > 0 { [ids[0]; 4] } else { ids };
                owners.resize((x + 1 + dice.below(80) as usize).min(end), ids);
            }
            let mut line = vec![[0; 4]; width];
            Brush::new(&pass, y, &mut line, &mut tray).row(&owners, 0);
            for (x, ids) in owners.iter().enumerate() {
                let expected = ids.map(|id| pass.plain(id, x, y)[0]);
                let mixed = tray.mixed.iter().find(|mixed| mixed.x == x);
                let found = mixed.map_or([u32::from_le_bytes(line[x]); 4], |mixed| mixed.colors);
                assert_eq!(found, expected, "round {round}, pixel {x} of row {y}");
                colors.extend(expected);
            }
            let mut info = vec![[255, 0, 0, 128]; width];
            let mut brush = Brush::new(&pass, y, &mut line, &mut tray).marking(&mut info);
            (0..width).for_each(|x| brush.run(owners[x][0], x..x + 1));
            brush.finish();
            for (x, ids) in owners.iter().enumerate().filter(|_| pass.ascii) {
                assert_eq!([line[x], info[x]].map(u32::from_le_bytes), pass.plain(ids[0], x, y));
            }
        }
    }
    assert!(colors.len() > 20_000, "{}", colors.len());
}

#[test]
fn shares_of_the_sun_match_sixteen_plain_comparisons() {
    let mut dice = Dice(882);
    let mut map = ShadowMap::default();
    map.begin(ShadowProjection { matrix: IDENTITY, texel: 0., bias: 0.001 }).expect("map");
    for _ in 0..3000 {
        let center = [dice.range(-1.1, 1.1), dice.range(-1.1, 1.1)];
        let corner = |dice: &mut Dice| {
            [center[0] + dice.range(-0.05, 0.05), center[1] + dice.range(-0.05, 0.05), dice.range(0.1, 0.9)]
        };
        map.cast(std::array::from_fn(|_| corner(&mut dice)), false, None);
    }
    let mut block = Block::default();
    let mut seen = [0; 3];
    for _ in 0..300 {
        block.count = 1 + dice.below(64) as usize;
        for i in 0..block.length() {
            let odd = [f32::NAN, f32::INFINITY, -1e30, 1., -1.][dice.below(5) as usize];
            let place = [dice.range(-1.02, 1.02), dice.range(-1.02, 1.02), dice.range(0., 1.02)];
            let wild = dice.below(40) == 0;
            (0..3).for_each(|axis| block.world[axis][i] = if wild { odd } else { place[axis] });
            block.sun[i] = dice.range(-0.1, 1.).max(0.);
        }
        map.show_rows(&mut block);
        for i in 0..block.count {
            let world = block::at(&block.world, i);
            let expected = if block.sun[i] > 0. { map.plain_visibility(world) } else { 1. };
            assert_eq!(block.shown[i].to_bits(), expected.to_bits(), "{world:?}");
            assert_eq!(map.visibility(world, [0.; 3]).to_bits(), map.plain_visibility(world).to_bits(), "{world:?}");
            seen[if expected == 1. {
                0
            } else if expected == 0. {
                1
            } else {
                2
            }] += 1;
        }
    }
    assert!(seen.iter().all(|&count| count > 500), "{seen:?}");
}

#[test]
fn quick_floors_and_bytes_match_the_library() {
    let whole = [0., -0., 0.5, 1.5, 8_388_607.5, 8_388_608., 1e30, f32::INFINITY, f32::MIN_POSITIVE, 1. - 6e-8];
    let mut dice = Dice(4169);
    let quiet = |x: f32| if x.is_nan() { f32::NAN } else { x };
    let random = (0..200_000).map(|_| quiet(f32::from_bits(dice.below(1 << 32) as u32))).collect::<Vec<_>>();
    for x in whole.into_iter().flat_map(|x| [x, -x]).chain([f32::NAN]).chain(random) {
        let (found, expected) = (floor(x), x.floor());
        assert!(found.to_bits() == expected.to_bits() || (x.is_nan() && found.is_nan()), "{x}");
        assert_eq!(packed([x, x / 1e9, x * 1e9]), pack([x, x / 1e9, x * 1e9]), "{x}");
        assert_eq!(at_least(x, 0.), x.max(0.));
        assert_eq!(at_most(x, 1.), x.min(1.));
    }
    for step in 0..=1 << 20 {
        let x = step as f32 / (1 << 20) as f32;
        assert_eq!(packed([x; 3]), pack([x; 3]));
    }
}

#[test]
fn four_samples_are_averaged_by_channel() {
    let mut state = 7_u32;
    let mut byte = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        match state >> 28 {
            0 => 255,
            1 => 0,
            _ => (state >> 20) as u8,
        }
    };
    for i in 0..4000 {
        let mut samples: [[u8; 4]; 4] = std::array::from_fn(|_| std::array::from_fn(|_| byte()));
        (1..4).filter(|s| i >> s & 1 == 1).for_each(|s| samples[s] = samples[s - 1]);
        let expected = std::array::from_fn(|channel| {
            ((samples.iter().map(|sample| u32::from(sample[channel])).sum::<u32>() + 2) / 4) as u8
        });
        assert_eq!(lane::average(samples.map(u32::from_le_bytes)).to_le_bytes(), expected);
    }
}
