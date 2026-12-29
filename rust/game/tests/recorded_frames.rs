#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use loom_game::{
    CameraRig, CastHit, FixedClock, PixelArt, PlatformerInput, PlatformerState, PlatformerTuning, PlatformerWorld,
    Point, SpriteAnimator, SpriteClip, SpriteEvent, SpriteSheet,
};
use std::{
    array::from_fn,
    cell::{Cell, RefCell},
};

thread_local!(static SAID: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) });

macro_rules! say {
    ($($part:tt)*) => {
        SAID.with_borrow_mut(|said| {
            said.push_str(&format!($($part)*));
            said.push('\n');
        })
    };
}

const NEVER: usize = 1 << 40;

const FLOATS: [f32; 10] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30, 1e-30, 1e7, 0.0, -0.0, f32::MAX];

const DOUBLES: [f64; 16] = [
    f64::NAN,
    f64::INFINITY,
    f64::NEG_INFINITY,
    0.0,
    -0.0,
    -1.0,
    1e-300,
    1e-9,
    0.1,
    1.0,
    10.0,
    1e9,
    1e18,
    9.3e18,
    1e300,
    f64::MAX,
];

const INTEGERS: [i64; 11] =
    [0, -1, 1, 999, 1000, 1001, i32::MAX as i64, i32::MIN as i64, i64::MAX, i64::MIN, i64::MAX / 2];

#[derive(Clone)]
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * (self.below(1_000_000) as f32 / 1_000_000.0)
    }

    fn value(&mut self, low: f32, high: f32, odds: usize) -> f32 {
        if self.below(odds) == 0 { FLOATS[self.below(FLOATS.len())] } else { self.between(low, high) }
    }

    fn point<const N: usize>(&mut self, low: f32, high: f32, odds: usize) -> [f32; N] {
        from_fn(|_| self.value(low, high, odds))
    }

    fn seconds(&mut self, odds: usize) -> f64 {
        if self.below(odds) == 0 {
            DOUBLES[self.below(DOUBLES.len())]
        } else {
            1.0 / [24.0, 30.0, 50.0, 60.0, 75.0, 90.0, 120.0, 144.0, 165.0, 240.0][self.below(10)]
        }
    }

    fn integer(&mut self) -> i64 {
        if self.below(10) < 6 { self.below(221) as i64 - 20 } else { INTEGERS[self.below(INTEGERS.len())] }
    }
}

struct Hash {
    value: u64,
    nans: usize,
}

impl Hash {
    fn new() -> Self {
        Self { value: 0xCBF2_9CE4_8422_2325, nans: 0 }
    }

    fn add(&mut self, word: u64) {
        self.value = (self.value ^ word).wrapping_mul(0x100_0000_01B3);
    }

    fn text(&mut self, text: &str) {
        text.bytes().for_each(|byte| self.add(byte.into()));
    }

    fn number(&mut self, number: f32) {
        self.nans += usize::from(number.is_nan());
        self.add(if number.is_nan() { 1 } else { number.to_bits().into() });
    }

    fn double(&mut self, number: f64) {
        self.nans += usize::from(number.is_nan());
        self.add(if number.is_nan() { 1 } else { number.to_bits() });
    }

    fn point(&mut self, point: &[f32]) {
        point.iter().for_each(|&number| self.number(number));
    }
}

fn added<const N: usize>(a: [f32; N], b: [f32; N]) -> [f32; N] {
    from_fn(|axis| a[axis] + b[axis])
}

fn camera(random: &mut Random) {
    let (mut rig, mut hash) = (CameraRig::default(), Hash::new());
    let (mut settled, mut shaken, mut place) = (0, 0, [0.0; 3]);
    let odds = if random.below(3) == 0 { 40 } else { NEVER };
    if random.below(4) > 0 {
        rig.smoothing = random.value(-0.02, 0.5, odds);
    }
    if random.below(2) == 0 {
        rig.dead_zone = random.point(-1.0, 60.0, odds);
    }
    if random.below(2) == 0 {
        rig.look_ahead = random.point(-0.2, 0.8, odds);
    }
    if random.below(2) == 0 {
        rig.look_ahead_smoothing = random.value(-0.05, 0.6, odds);
    }
    if random.below(2) == 0 {
        let low = random.point(-300.0, 0.0, odds);
        rig.bounds_min = Some(low);
        rig.bounds_max = Some(added(low, random.point(0.0, 500.0, odds)));
    }
    if random.below(3) == 0 {
        rig.view_half = random.point(0.0, 150.0, odds);
    }
    if random.below(3) == 0 {
        rig.shake_amplitude = random.point(0.0, 20.0, odds);
    }
    if random.below(4) == 0 {
        rig.shake_frequency = random.value(0.0, 40.0, odds);
    }
    if random.below(4) == 0 {
        rig.shake_decay = random.value(0.0, 4.0, odds);
    }
    if random.below(2) == 0 {
        rig.seed(random.0);
    }
    for frame in 0..160 {
        let action = random.below(60);
        if action < 8 {
            place = random.point(-400.0, 400.0, odds);
        } else if action < 40 {
            place = added(place, random.point(-4.0, 4.0, odds));
        }
        let velocity = if random.below(3) == 0 { random.point(-200.0, 200.0, odds) } else { [0.0; 3] };
        let dt = if random.below(30) == 0 {
            FLOATS[random.below(FLOATS.len())]
        } else {
            1.0 / [30.0, 60.0, 120.0][random.below(3)]
        };
        let amount = random.value(-0.2, 1.0, odds);
        let half = random.point(0.0, 200.0, odds);
        let alpha = random.value(-0.2, 1.2, odds);
        if action == 41 {
            rig.shake(amount);
        }
        match action {
            42 => rig.fit(half),
            43 => rig.reset(place),
            44 => rig.aim(place),
            _ => {}
        }
        if action == 45 {
            rig.step_shake(dt);
        } else {
            rig.step(place, velocity, dt);
        }
        for point in [
            rig.position(),
            rig.previous(),
            rig.shake_offset(),
            rig.previous_shake(),
            rig.anchor(),
            rig.lead(),
            rig.goal(),
            rig.interpolated(alpha),
            rig.clamp(place),
        ] {
            hash.point(&if cfg!(target_vendor = "apple") { point } else { added(point, [0.0; 3]) });
        }
        hash.number(rig.trauma());
        hash.add(rig.settled().into());
        hash.add(rig.started().into());
        settled += usize::from(rig.settled());
        shaken += usize::from(rig.trauma() > 0.0);
        if frame % 40 == 39 {
            say!("camera {settled} {shaken} {} {}", hash.nans, hash.value);
        }
    }
}

fn clock(random: &mut Random) {
    let hz = random.integer();
    let most = if random.below(3) == 0 { random.integer() } else { 1 + random.below(8) as i64 };
    let (mut clock, mut hash) = (FixedClock::new(hz, most), Hash::new());
    let rate = random.seconds(20);
    for _ in 0..160 {
        match random.below(120) {
            0 => clock.set_hz(random.integer()),
            1 => clock.set_time_scale(random.seconds(3) * 100.0),
            2 => clock.set_max_steps(random.integer()),
            3 => clock.reset(),
            4 => clock.paused = !clock.paused,
            _ => {}
        }
        let frame = if random.below(9) == 0 { random.seconds(3) } else { rate };
        hash.add(clock.advance(frame) as u64);
        for number in [clock.hz(), clock.max_steps(), clock.pending(), clock.steps(), clock.dropped()] {
            hash.add(number as u64);
        }
        for number in [clock.dt(), clock.time(), clock.time_scale(), clock.alpha().into()] {
            hash.double(number);
        }
    }
    hash.add(FixedClock::ticks_every(random.integer(), random.seconds(2)) as u64);
    say!("clock {} {} {} {}", clock.steps(), clock.dropped(), hash.nans, hash.value);
}

fn sprites(random: &mut Random) {
    let hash = RefCell::new(Hash::new());
    let (mut changes, mut events, mut ends) = (0, 0, 0);
    let names = ["idle", "run", "caf\u{E9}", "cafe\u{301}", "land"];
    let mut clips = Vec::new();
    for _ in 0..random.below(5) {
        let name = names[random.below(5)];
        let frames: Vec<i32> = (0..random.below(7)).map(|_| random.below(40) as i32 - 2).collect();
        let fps = random.value(0.0, 60.0, 12);
        let count = if random.below(3) > 0 {
            0
        } else if random.below(8) == 0 {
            random.below(7)
        } else {
            frames.len().max(1)
        };
        let mut hold = |_| match random.below(60) {
            0 => DOUBLES[random.below(DOUBLES.len())],
            _ => (1 + random.below(40)) as f64 / 100.0,
        };
        let holds: Vec<f64> = (0..count).map(&mut hold).collect();
        let repeats = random.below(3) > 0;
        let next = (random.below(2) == 0).then(|| names[random.below(5)].to_string());
        let mut events = Vec::new();
        for _ in 0..random.below(4) {
            events.push(SpriteEvent { frame: random.below(8) as i32 - 1, name: names[random.below(5)].into() });
        }
        clips.push(SpriteClip { repeats, next, events, ..SpriteClip::new(name, &frames, fps).with_holds(&holds) });
    }
    let [width, height, columns, margin, spacing] = [0; 5].map(|_| random.integer());
    let mut sheet = SpriteSheet::new("", [width, height], columns, clips).with_gaps(margin, spacing);
    let mut animator = SpriteAnimator::new(random.below(6) as i64 - 1);
    let rate = random.seconds(20);
    let mut heard = |clip: i64, name: &str| {
        events += 1;
        hash.borrow_mut().add(clip as u64);
        hash.borrow_mut().text(name);
    };
    for _ in 0..160 {
        let (action, number) = (random.below(200), random.below(7) as i64 - 1);
        match action {
            0 => animator.play(number, random.below(2) == 0),
            1 | 2 => {
                let far = random.below(3) == 0;
                let place = if far { random.seconds(2) } else { random.below(4000) as f64 / 1000.0 };
                animator.seek(place, &sheet);
            }
            3 => animator.speed = random.value(-0.5, 4.0, 5),
            4 => animator.start(&sheet, |clip, name| {
                hash.borrow_mut().add(clip as u64);
                hash.borrow_mut().text(name);
            }),
            5 => {
                if let Some(clip) = sheet.clips.last_mut() {
                    clip.fps = random.value(-1.0, 60.0, 4);
                }
            }
            6 => {
                if let Some(clip) = sheet.clips.last_mut() {
                    clip.holds = [0.1, 0.25].into();
                }
            }
            _ => {}
        }
        let dt = if random.below(20) == 0 { random.seconds(2) } else { rate };
        let changed = animator.advance(dt, &sheet, &mut heard, |clip| {
            ends += 1;
            hash.borrow_mut().add(clip as u64);
        });
        changes += usize::from(changed);
        let mut hash = hash.borrow_mut();
        hash.add(changed.into());
        hash.add(animator.finished().into());
        for number in [animator.clip(), animator.index() as i64, animator.frame(&sheet).into()] {
            hash.add(number as u64);
        }
        hash.double(animator.time());
    }
    let frame = sheet.source_rect(random.integer() as i32);
    let mut hash = hash.into_inner();
    [frame.x, frame.y, frame.width, frame.height].iter().for_each(|&side| hash.add(side as u64));
    say!("sprites {changes} {events} {ends} {} {}", hash.nans, hash.value);
}

fn bytes(bytes: Option<&[u8]>) -> String {
    let Some(bytes) = bytes else { return "none".into() };
    let mut hash = Hash::new();
    bytes.iter().for_each(|&byte| hash.add(byte.into()));
    format!("{} {}", bytes.len(), hash.value)
}

fn characters(text: &str) -> Vec<&str> {
    let mut ends = Vec::new();
    let mut previous = ' ';
    for (start, character) in text.char_indices() {
        let joins = matches!(character, '\u{1F3FD}' | '\u{301}') || (previous, character) == ('\r', '\n');
        if start > 0 && !joins {
            ends.push(start);
        }
        previous = character;
    }
    ends.push(text.len());
    let mut start = 0;
    let slice = |end| &text[std::mem::replace(&mut start, end)..end];
    ends.into_iter().map(slice).filter(|character| !character.is_empty()).collect()
}

fn pixels(random: &mut Random) {
    let kinds =
        ["a", "b", ".", " ", "K", "\n", "#", "\u{e9}", "e\u{301}", "\r\n", "\u{2003}", "\u{1F44D}\u{1F3FD}", "~"];
    let used = [4, 7, 7, 13][random.below(4)];
    let most = if random.below(20) == 0 { 520 } else { 9 };
    let (mut width, mut height) = (1 + random.below(most), 1 + random.below(9));
    if random.below(60) == 0 {
        width = 0;
    }
    if random.below(60) == 0 {
        height = 513;
    }
    let mut keys = match random.below(12) {
        0 => kinds.to_vec(),
        1..4 => vec!["\u{e9}", "\u{1F44D}\u{1F3FD}", "~"],
        _ => Vec::new(),
    };
    for index in 0..keys.len() {
        let other = random.below(keys.len());
        keys.swap(index, other);
    }
    keys.extend(["a", "b", "K", "#"].into_iter().filter(|_| random.below(12) > 0));
    let mut palette = Vec::new();
    for (index, key) in keys.into_iter().enumerate() {
        palette.push((key, (random.below(1 << 32) as u32).wrapping_add(index as u32)));
    }
    let mut left = (width * height) as i64;
    if random.below(5) == 0 {
        left += random.below(3) as i64 - 1;
    }
    let mut data = String::new();
    while left > 0 {
        let character = kinds[random.below(used)];
        data.push_str(character);
        left -= i64::from(!character.starts_with(char::is_whitespace));
    }
    match PixelArt::parse(&data, width, height, &palette, characters) {
        Ok(art) => {
            say!("parse {} {} {} {}", art.width, art.height, art.palette.len(), bytes(Some(&art.indices)));
            say!("encode {}", bytes(Some(art.encoded().as_bytes())));
            say!("rgba {}", bytes(Some(&art.premultiplied_rgba())));
        }
        Err(message) => {
            let mut hash = Hash::new();
            hash.text(&message);
            say!("parse refused {}", hash.value);
        }
    }
    let mut color = random.below(9) as u8;
    let mut indices = Vec::new();
    for _ in 0..width * height {
        if random.below(6) == 0 {
            let most = if random.below(200) == 0 { 191 } else { 9 };
            color = random.below(most) as u8;
        }
        indices.push(color);
    }
    let palette = (0..random.below(300)).map(|_| random.below(1 << 32) as u32).collect();
    let art = PixelArt { width, height, palette, indices };
    say!("rgba {}", bytes(Some(&art.premultiplied_rgba())));
    let mut text = art.encoded();
    say!("encode {}", bytes(Some(text.as_bytes())));
    if random.below(3) == 0 && !text.is_empty() {
        let mut letters: Vec<char> = text.chars().collect();
        let place = random.below(letters.len());
        letters[place] = ['0', '1', '9', 'A', 'C', 'z', ' ', '\u{e9}'][random.below(8)];
        text = letters.into_iter().collect();
    }
    let colors = if random.below(9) == 0 { random.below(63) } else { 61 };
    say!("decode {}", bytes(PixelArt::decode(&text, width, height, colors).as_deref()));
    let digits = ['0', '7', '9', 'a', 'F', 'c', '#', '+', 'g', '\u{ff11}'];
    let mut tint = String::from(if random.below(2) == 0 { "#" } else { "" });
    let lengths = [3, 4, 6, 8, random.below(10)];
    for _ in 0..lengths[random.below(5)] {
        let most = if random.below(8) == 0 { 10 } else { 6 };
        tint.push(digits[random.below(most)]);
    }
    say!("color {}", PixelArt::color(&tint).map_or("none".into(), |color| color.to_string()));
}

struct Block {
    low: Point,
    high: Point,
    one_way: bool,
    velocity: Point,
}

struct World {
    boxes: Vec<Block>,
    ramps: Vec<(Point, f32)>,
    wild: RefCell<Option<Random>>,
    hash: RefCell<Hash>,
    casts: Cell<usize>,
    keeps: bool,
}

impl World {
    fn wild(random: &mut Random) -> Option<CastHit> {
        if random.below(3) == 0 {
            return None;
        }
        let normals = [[0.0, -1.0], [1.0, 0.0], [-1.0, 0.0], [0.6, -0.8], [-0.8, -0.6], [0.0, 1.0]];
        let normal = if random.below(20) == 0 { random.point(-1.0, 1.0, 4) } else { normals[random.below(6)] };
        let fraction = random.value(0.0, 1.0, 60);
        let velocity = random.point(-3.0, 3.0, 60);
        let body = random.below(9) as i32;
        Some(CastHit { fraction, normal, body, velocity, one_way: random.below(3) == 0 })
    }
}

impl PlatformerWorld for World {
    fn cast(&self, half: Point, from: Point, way: Point, one_way: bool) -> Option<CastHit> {
        if self.keeps {
            self.casts.set(self.casts.get() + 1);
            let mut hash = self.hash.borrow_mut();
            hash.point(&from);
            hash.point(&way);
            hash.add(one_way.into());
            if let Some(random) = self.wild.borrow_mut().as_mut() {
                return Self::wild(random);
            }
        }
        let mut best: Option<CastHit> = None;
        for (index, block) in self.boxes.iter().enumerate().filter(|(_, block)| !block.one_way || one_way) {
            let low = [block.low[0] - half[0], block.low[1] - half[1]];
            let high = added(block.high, half);
            if from[0] > low[0] && from[0] < high[0] && from[1] > low[1] && from[1] < high[1] {
                if block.one_way {
                    continue;
                }
                return Some(CastHit::new(0.0, [0.0, if way[1] > 0.0 { -1.0 } else { 1.0 }], index as i32));
            }
            let (mut enter, mut leave, mut normal, mut misses) = (f32::NEG_INFINITY, f32::INFINITY, [0.0; 2], false);
            for axis in 0..2 {
                if way[axis].abs() < 1e-12 {
                    misses |= from[axis] <= low[axis] || from[axis] >= high[axis];
                    continue;
                }
                let (first, second) = ((low[axis] - from[axis]) / way[axis], (high[axis] - from[axis]) / way[axis]);
                let (near, far) = if first > second { (second, first) } else { (first, second) };
                if near > enter {
                    enter = near;
                    normal = [0.0; 2];
                    normal[axis] = if first > second { 1.0 } else { -1.0 };
                }
                if far < leave {
                    leave = far;
                }
            }
            if misses || enter > leave || !(0.0..=1.0).contains(&enter) || block.one_way && normal[1] > -0.5 {
                continue;
            }
            if best.is_none_or(|best| enter < best.fraction) {
                let (body, velocity, one_way) = (index as i32, block.velocity, block.one_way);
                best = Some(CastHit { fraction: enter, normal, body, velocity, one_way });
            }
        }
        for (index, &(normal, distance)) in self.ramps.iter().enumerate() {
            let closing = -(normal[0] * way[0] + normal[1] * way[1]);
            if closing.is_nan() || closing <= 1e-6 {
                continue;
            }
            let corner = [if normal[0] < 0.0 { from[0] + half[0] } else { from[0] - half[0] }, from[1] + half[1]];
            let distance = distance + normal[0] * corner[0] + normal[1] * corner[1];
            let nearer = best.is_none_or(|best| distance / closing < best.fraction);
            if distance >= 0.0 && distance <= closing && nearer {
                best = Some(CastHit::new(distance / closing, normal, 100 + index as i32));
            }
        }
        best
    }
}

fn level(random: &mut Random, count: usize) -> World {
    let floor = Block { low: [-60.0, 10.0], high: [60.0, 12.0], one_way: false, velocity: [0.0; 2] };
    let mut boxes = vec![floor];
    for _ in 0..count {
        let [x, y] = [random.between(-20.0, 20.0), random.between(2.0, 10.0)];
        let wide = random.between(0.2, 6.0);
        let one_way = random.below(2) == 0;
        let velocity = if random.below(3) == 0 { random.point(-2.0, 2.0, NEVER) } else { [0.0; 2] };
        let high = [x + wide, y + if one_way { 0.1 } else { random.between(0.2, 3.0) }];
        boxes.push(Block { low: [x, y], high, one_way, velocity });
    }
    let mut ramps = Vec::new();
    for _ in 0..random.below(3) {
        let normal = [[-0.6, -0.8], [0.6, -0.8], [-0.8, -0.6], [0.28, -0.96]][random.below(4)];
        ramps.push((normal, random.between(4.0, 14.0)));
    }
    World { boxes, ramps, wild: RefCell::new(None), hash: RefCell::new(Hash::new()), casts: Cell::new(0), keeps: true }
}

fn platformer(random: &mut Random) {
    let count = random.below(14);
    let mut world = level(random, count);
    if random.below(5) == 0 {
        world.wild = RefCell::new(Some(Random(random.0 | 1)));
    }
    let odds = if random.below(4) == 0 { 60 } else { NEVER };
    let mut tuning = PlatformerTuning::default();
    if random.below(2) == 0 {
        tuning.speed = random.value(0.0, 12.0, odds);
        tuning.acceleration = random.value(0.0, 100.0, odds);
        tuning.air_acceleration = random.value(0.0, 60.0, odds);
        tuning.jump_speed = random.value(0.0, 20.0, odds);
        tuning.coyote_time = random.value(-0.05, 0.2, odds);
        tuning.jump_buffer = random.value(-0.05, 0.2, odds);
        tuning.set_slope_degrees(random.value(-5.0, 95.0, odds));
        tuning.snap = random.value(0.0, 0.4, odds);
        tuning.air_jumps = random.below(4) as i64 - 1;
        let skins = [0.0, 0.01, 0.001, random.value(0.0, 0.05, odds)];
        tuning.skin = skins[random.below(4)];
        tuning.drop_time = random.value(0.0, 0.4, odds);
        tuning.max_fall_speed = random.value(5.0, 40.0, odds);
    }
    world.hash.get_mut().number(tuning.slope_cos);
    world.hash.get_mut().number(tuning.slope_degrees());
    let half = [random.value(0.1, 0.6, odds), random.value(0.1, 0.9, odds)];
    let dt = 1.0 / [30.0, 60.0, 120.0, 240.0][random.below(4)];
    let gravity = random.value(5.0, 50.0, odds);
    let (mut state, mut input) = (PlatformerState::new(random.point(-15.0, 8.0, odds)), PlatformerInput::default());
    let (mut grounded, mut jumps, mut landings, mut walls, mut drops) = (0, 0, 0, 0, 0);
    for frame in 0..240 {
        if random.below(20) == 0 {
            let walks = [0.0, 1.0, -1.0, 0.5, random.value(-1.5, 1.5, 9)];
            input.walk = walks[random.below(5)];
        }
        input.jump ^= random.below(9) == 0;
        input.down ^= random.below(40) == 0;
        let step = if random.below(200) == 0 { FLOATS[random.below(FLOATS.len())] } else { dt };
        state.step(input, &tuning, gravity, half, step, &world);
        for block in &mut world.boxes {
            let moved = block.velocity.map(|speed| speed * dt);
            (block.low, block.high) = (added(block.low, moved), added(block.high, moved));
        }
        let hash = world.hash.get_mut();
        for point in [state.position, state.velocity, state.ground_normal, state.ground_velocity] {
            hash.point(&point);
        }
        hash.point(&[state.coyote, state.buffer, state.drop, state.facing, state.wall, state.landing_speed]);
        for flag in [state.grounded, state.ground_one_way, state.jump_held, state.rising, state.landed, state.jumped] {
            hash.add(flag.into());
        }
        for number in [state.ground_body.into(), state.air_jumps, state.mode as i64] {
            hash.add(number as u64);
        }
        grounded += usize::from(state.grounded);
        jumps += usize::from(state.jumped);
        landings += usize::from(state.landed);
        walls += usize::from(state.wall != 0.0);
        drops += usize::from(state.drop > 0.0);
        if frame % 60 == 59 {
            let casts = world.casts.get();
            say!("platformer {casts} {grounded} {jumps} {landings} {walls} {drops} {} {}", hash.nans, hash.value);
        }
    }
}

fn answers(count: usize, seed: u64) {
    let mut random = Random(seed);
    for _ in 0..count {
        random.below(2);
        camera(&mut random.clone());
        clock(&mut random);
        sprites(&mut random);
        pixels(&mut random);
        platformer(&mut random);
    }
}

#[test]
fn camera_clock_sprites_pixel_art_and_platformer_answer_as_swift_did() {
    answers(100, 1);
    let said = SAID.take();
    let rust: Vec<&str> = said.lines().collect();
    let mut place = 0;
    for swift in include_str!("recorded/frames.txt").lines() {
        if let Some(unsure) = swift.strip_prefix("camera unsure ") {
            place += 4 - unsure.split(' ').next().and_then(|told| told.parse::<usize>().ok()).expect("lines told");
            continue;
        }
        assert_eq!(rust.get(place).copied(), Some(swift), "line {}", place + 1);
        place += 1;
    }
    assert_eq!(place, rust.len());
}
