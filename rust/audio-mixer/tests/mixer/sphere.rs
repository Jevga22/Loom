use crate::{Ramp, Scene, power};
use loom_audio_mixer::{Clip, Kind, Listener, Player};
use std::f64::consts::PI;
use std::sync::Arc;

const TURN: f32 = f32::from_bits(0x4049_0fda);
const GLIDE_FRAMES: usize = 2_048;

type Ears = (Vec<f32>, Vec<f32>);
type Change = fn(&mut Stage);

struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 ^ (self.0 >> 32)
    }

    fn below_short(&mut self, bound: u32) -> u32 {
        let mut product = u64::from(self.next() as u32) * u64::from(bound);
        if (product as u32) < bound {
            let least = bound.wrapping_neg() % bound;
            while (product as u32) < least {
                product = u64::from(self.next() as u32) * u64::from(bound);
            }
        }
        (product >> 32) as u32
    }

    fn below(&mut self, bound: u64) -> u64 {
        let mut product = u128::from(self.next()) * u128::from(bound);
        if (product as u64) < bound {
            let least = bound.wrapping_neg() % bound;
            while (product as u64) < least {
                product = u128::from(self.next()) * u128::from(bound);
            }
        }
        (product >> 64) as u64
    }

    fn within(&mut self, low: f32, high: f32) -> f32 {
        let most = 1 << 24;
        let drawn = self.below_short(most + 1);
        if drawn == most {
            return high;
        }
        (high - low) * (drawn as f32 * (f32::EPSILON / 2.0)) + low
    }
}

#[derive(Clone, Copy)]
struct Phasor {
    real: f64,
    imaginary: f64,
}

impl Phasor {
    const fn new(real: f64, imaginary: f64) -> Self {
        Self { real, imaginary }
    }

    fn size(self) -> f64 {
        (self.real * self.real + self.imaginary * self.imaginary).sqrt()
    }

    fn angle(self) -> f64 {
        self.imaginary.atan2(self.real)
    }

    fn over(self, b: Self) -> Self {
        let scale = b.real * b.real + b.imaginary * b.imaginary;
        let real = self.real * b.real + self.imaginary * b.imaginary;
        let imaginary = self.imaginary * b.real - self.real * b.imaginary;
        Self::new(real / scale, imaginary / scale)
    }
}

fn pressure(hertz: f64, incidence: f64) -> Phasor {
    let size = 2.0 * PI * hertz * 0.0875 / 343.0;
    let (sine, cosine) = (size.sin() / size, size.cos() / size);
    let mut bessel = vec![sine, sine / size - cosine];
    let mut neumann = vec![-cosine, -cosine / size - sine];
    let mut legendre = vec![1.0, incidence.cos()];
    let orders = size as usize + 25;
    for order in 1..=orders {
        let odd = (2 * order + 1) as f64;
        bessel.push(odd / size * bessel[order] - bessel[order - 1]);
        neumann.push(odd / size * neumann[order] - neumann[order - 1]);
        let next = odd * incidence.cos() * legendre[order] - order as f64 * legendre[order - 1];
        legendre.push(next / (order + 1) as f64);
    }
    let mut sum = Phasor::new(0.0, 0.0);
    for order in 0..=orders {
        let fall = order as f64 / size;
        let slope = Phasor::new(
            fall * bessel[order] - bessel[order + 1],
            fall * neumann[order] - neumann[order + 1],
        );
        let turns = [(1.0, 0.0), (0.0, -1.0), (-1.0, 0.0), (0.0, 1.0)];
        let (real, imaginary) = turns[order % 4];
        let term = Phasor::new(real, imaginary).over(slope);
        let weight = (2 * order + 1) as f64 * legendre[order] / (size * size);
        sum.real += term.real * weight;
        sum.imaginary += term.imaginary * weight;
    }
    sum
}

struct Stage {
    scene: Scene,
    player: Player,
}

impl Stage {
    fn new(is_binaural: bool, position: [f32; 3]) -> Self {
        let mut scene = Scene::new();
        let player = scene.player(Kind::Spatial);
        if is_binaural {
            scene.control.set_binaural(player, true);
        }
        scene.control.set_position(player, position);
        Self { scene, player }
    }

    fn play(&mut self, clip: &Arc<Clip>, loops: bool) {
        self.scene.start(self.player, clip, loops);
    }

    fn render(&mut self, frames: usize) -> Ears {
        let sound = self.scene.render(frames);
        self.scene.control.collect();
        (
            sound.iter().map(|frame| frame[0]).collect(),
            sound.iter().map(|frame| frame[1]).collect(),
        )
    }

    fn binaural(&mut self, is_binaural: bool) {
        self.scene.control.set_binaural(self.player, is_binaural);
    }

    fn put(&mut self, position: [f32; 3]) {
        self.scene.control.set_position(self.player, position);
    }

    fn listen(&mut self, forward: [f32; 3], up: [f32; 3], position: [f32; 3]) {
        let listener = Listener {
            position,
            forward,
            up,
        };
        self.scene.control.set_listener(self.scene.graph, listener);
    }
}

const UP: [f32; 3] = [0.0, 1.0, 0.0];
const AHEAD: [f32; 3] = [0.0, 0.0, -1.0];

fn place(degrees: f32, distance: f32) -> [f32; 3] {
    let angle = degrees * TURN / 180.0;
    [
        angle.sin() * distance,
        0.0 * distance,
        -angle.cos() * distance,
    ]
}

fn mono(samples: Vec<f32>) -> Arc<Clip> {
    Arc::new(Clip::new(samples, 1, 48_000).unwrap())
}

fn tone(hertz: f64, seconds: f64, rate: u32, channels: usize) -> Arc<Clip> {
    let frames = (seconds * f64::from(rate)) as usize;
    let wave = |index: usize| {
        let angle = 2.0 * PI * hertz * index as f64 / f64::from(rate);
        0.3 * (angle.sin() as f32)
    };
    let samples: Vec<f32> = (0..frames).map(wave).collect();
    Arc::new(Clip::new(samples.repeat(channels), channels, rate).unwrap())
}

fn second(hertz: f64) -> Arc<Clip> {
    tone(hertz, 1.0, 48_000, 1)
}

fn noise_samples(frames: usize, seed: u64) -> Vec<f32> {
    let mut random = Seeded(seed);
    (0..frames).map(|_| random.within(-0.4, 0.4)).collect()
}

fn noise(frames: usize) -> Arc<Clip> {
    mono(noise_samples(frames, 5))
}

fn phasor(samples: &[f32], hertz: f64) -> Phasor {
    let mut sum = Phasor::new(0.0, 0.0);
    for (index, sample) in samples.iter().enumerate() {
        let angle = 2.0 * PI * hertz * index as f64 / 48_000.0;
        sum.real += f64::from(*sample) * angle.cos();
        sum.imaginary += f64::from(*sample) * angle.sin();
    }
    sum
}

fn decibels(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

fn steady(hertz: f64, position: [f32; 3], is_binaural: bool) -> (Phasor, Phasor) {
    let mut stage = Stage::new(is_binaural, position);
    stage.play(&second(hertz), false);
    stage.render(4_800);
    let sound = stage.render(4_800);
    (phasor(&sound.0, hertz), phasor(&sound.1, hertz))
}

fn loudest(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |most, value| most.max(value.abs()))
}

fn sharpest(sound: &Ears, hertz: f64) -> f64 {
    let bend = (2.0 * (PI * hertz / 48_000.0).sin()).powi(2);
    let ear = |ear: &[f32]| {
        let changes = ear
            .windows(3)
            .map(|three| (three[2] - 2.0 * three[1] + three[0]).abs());
        f64::from(changes.fold(0.0, f32::max)) / (f64::from(loudest(ear)) * bend)
    };
    ear(&sound.0).max(ear(&sound.1))
}

fn across(before: &Ears, after: &Ears) -> Ears {
    let join = |before: &[f32], after: &[f32]| [&before[before.len() - 2..], after].concat();
    (join(&before.0, &after.0), join(&before.1, &after.1))
}

fn close(found: &[f32], wanted: &[f32], accuracy: f32) {
    assert_eq!(found.len(), wanted.len());
    let gaps = found.iter().zip(wanted).map(|(a, b)| (a - b).abs());
    let worst = gaps.fold(0.0, f32::max);
    assert!(worst <= accuracy, "{worst}");
    assert!(power(found) > 0.001);
}

fn both_close(found: &Ears, wanted: &Ears, accuracy: f32) {
    close(&found.0, &wanted.0, accuracy);
    close(&found.1, &wanted.1, accuracy);
}

#[test]
fn both_ears_match_a_plane_wave_around_a_rigid_sphere() {
    let quiet = steady(100.0, place(0.0, 1.0), true).1.size();
    for degrees in [0.0f32, 30.0, 45.0, 60.0, 90.0, -30.0, -60.0] {
        let side = f64::from(degrees) * PI / 180.0;
        let is_aside = degrees.abs() == 90.0;
        for hertz in [250.0, 500.0, 1_000.0, 2_000.0, 4_000.0] {
            let (heard_left, heard_right) = steady(hertz, place(degrees, 1.0), true);
            let right = pressure(hertz, PI / 2.0 - side);
            let left = pressure(hertz, PI / 2.0 + side);
            let most = match (hertz == 4_000.0, is_aside) {
                (true, true) => 9.5,
                (true, false) => 7.0,
                (false, true) => 6.0,
                (false, false) => 4.2,
            };
            for (heard, wanted) in [(heard_right, right), (heard_left, left)] {
                let gap = decibels(heard.size() / quiet) - decibels(wanted.size());
                assert!(gap.abs() <= most, "{degrees} degrees, {hertz} Hz: {gap} dB");
            }
            let turn = heard_right.over(heard_left).angle() - right.over(left).angle();
            let microseconds = turn.sin().atan2(turn.cos()) / (2.0 * PI * hertz) * 1e6;
            let allowed = if is_aside { 85.0 } else { 50.0 };
            assert!(
                microseconds.abs() <= allowed,
                "{degrees} degrees, {hertz} Hz: {microseconds} us"
            );
        }
    }
}

#[test]
fn a_sound_behind_is_darker_than_in_front() {
    let bounds = [
        (200.0, -0.3, 0.0),
        (4_000.0, -4.5, -1.5),
        (12_000.0, -6.5, -4.5),
    ];
    for (hertz, least, most) in bounds {
        let front = steady(hertz, place(0.0, 1.0), true);
        let back = steady(hertz, place(180.0, 1.0), true);
        assert!((front.0.size() - front.1.size()).abs() <= front.0.size() * 1e-3);
        assert!((back.0.size() - back.1.size()).abs() <= back.0.size() * 1e-3);
        let loss = decibels(back.0.size() / front.0.size());
        assert!(loss >= least && loss <= most, "{hertz}: {loss}");
    }
    let front = steady(300.0, place(0.0, 1.0), true).0.size();
    let panned = steady(300.0, place(0.0, 1.0), false).0.size();
    assert!((front - panned).abs() <= panned * 0.02);
}

#[test]
fn a_turned_listener_hears_the_same_as_a_moved_sound() {
    let clip = noise(9_600);
    let mut reference = Stage::new(true, place(70.0, 1.0));
    reference.play(&clip, false);
    let wanted = reference.render(9_600);
    let offset = [3.0, 4.0, 5.0];
    let moved = place(110.0, 1.0);
    let mut turned = Stage::new(true, [0, 1, 2].map(|axis| offset[axis] + moved[axis]));
    let angle = TURN * 40.0 / 180.0;
    turned.listen([2.0 * angle.sin(), 0.0, -2.0 * angle.cos()], UP, offset);
    turned.play(&clip, false);
    both_close(&turned.render(9_600), &wanted, 1e-4);
    let mut upside_down = Stage::new(true, place(-70.0, 1.0));
    upside_down.listen(AHEAD, [0.0, -1.0, 0.0], [0.0; 3]);
    upside_down.play(&clip, false);
    both_close(&upside_down.render(9_600), &wanted, 1e-4);
    let angle = TURN * 70.0 / 180.0;
    let mut looking_up = Stage::new(true, [angle.sin(), angle.cos(), 0.0]);
    looking_up.listen([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]);
    looking_up.play(&clip, false);
    both_close(&looking_up.render(9_600), &wanted, 1e-4);
}

#[test]
fn distance_changes_only_the_level_and_as_panning_does() {
    let clip = noise(4_800);
    for (maximum, rolloff) in [(60.0f32, 1.0f32), (10.0, 2.0)] {
        let render = |distance: f32, is_binaural: bool| {
            let mut stage = Stage::new(is_binaural, place(40.0, distance));
            let graph = stage.scene.graph;
            stage.scene.control.set_distance(graph, maximum, rolloff);
            stage.play(&clip, false);
            stage.render(4_800)
        };
        let near = render(1.0, true);
        let flat = power(&render(1.0, false).1);
        for distance in [0.2, 2.0, 4.0, 30.0, 500.0, 1e30] {
            let far = render(distance, true);
            let scale = if distance == 1e30 {
                1.0 / (1.0 + rolloff * (maximum - 1.0))
            } else {
                power(&render(distance, false).1) / flat
            };
            for (found, wanted) in [(&far.0, &near.0), (&far.1, &near.1)] {
                let gaps = found.iter().zip(wanted).map(|(a, b)| (a - b * scale).abs());
                let worst = gaps.fold(0.0, f32::max);
                assert!(worst < 1e-4 * scale.max(0.01), "{distance}");
            }
        }
    }
}

#[test]
fn clips_at_every_rate_sound_the_same_through_both_ears() {
    for channels in [1, 2] {
        let mut levels = Vec::new();
        for rate in [22_050, 44_100, 48_000, 96_000] {
            let mut stage = Stage::new(true, place(60.0, 1.0));
            stage.play(&tone(1_000.0, 0.5, rate, channels), false);
            stage.render(2_400);
            let sound = stage.render(19_200);
            levels.push([power(&sound.0), power(&sound.1)]);
            stage.render(2_600);
            assert!(power(&stage.render(480).0) <= 1e-9);
        }
        let [left, right] = levels[2];
        for found in &levels {
            assert!((found[0] - left).abs() <= left * 0.02);
            assert!((found[1] - right).abs() <= right * 0.02);
            assert!(found[1] > found[0] * 1.5);
        }
    }
}

#[test]
fn a_jump_a_turn_and_a_change_of_mode_do_not_click() {
    let mut stage = Stage::new(true, place(90.0, 1.0));
    let long = tone(1_000.0, 3.0, 48_000, 1);
    stage.play(&long, true);
    stage.render(4_800);
    let calm = sharpest(&stage.render(4_800), 1_000.0);
    assert!((calm - 1.0).abs() <= 0.02, "{calm}");
    let changes: [(&str, Change); 5] = [
        ("jump", |stage| stage.put(place(-90.0, 1.0))),
        ("front to back", |stage| stage.put(place(0.0, 1.0))),
        ("turn", |stage| stage.listen([0.0, 0.0, 1.0], UP, [0.0; 3])),
        ("panning", |stage| stage.binaural(false)),
        ("binaural", |stage| stage.binaural(true)),
    ];
    for (name, change) in changes {
        let before = stage.render(4_837);
        change(&mut stage);
        let joined = across(&before, &stage.render(9_600));
        assert!(sharpest(&joined, 1_000.0) < 1.3, "{name}");
    }
    let mut modes = [(true, 90.0), (true, -90.0), (false, 90.0)]
        .map(|(is_binaural, degrees)| Stage::new(is_binaural, place(degrees, 1.0)));
    for mode in &mut modes {
        mode.play(&long, true);
    }
    let before: Vec<Ears> = modes.iter_mut().map(|mode| mode.render(4_837)).collect();
    let after: Vec<Ears> = modes.iter_mut().map(|mode| mode.render(9_600)).collect();
    for (from, to) in [(0, 1), (0, 2), (2, 0)] {
        let joined = across(&before[from], &after[to]);
        assert!(
            sharpest(&joined, 1_000.0) > 4.0,
            "an instant change must be noticed"
        );
    }
    let mut hiss = Stage::new(true, place(90.0, 1.0));
    hiss.play(&noise(48_000), true);
    hiss.render(4_800);
    hiss.put(place(-90.0, 1.0));
    hiss.render(GLIDE_FRAMES + loom_audio_mixer::BLOCK_FRAMES);
    let settled = hiss.render(4_800);
    let mut fresh = Stage::new(true, place(-90.0, 1.0));
    fresh.play(&noise(48_000), true);
    fresh.render(4_800 + GLIDE_FRAMES + loom_audio_mixer::BLOCK_FRAMES);
    both_close(&settled, &fresh.render(4_800), 1e-4);
}

#[test]
fn leaving_binaural_and_coming_back_keeps_every_sample() {
    let clip = noise(48_000);
    let mut changed = Stage::new(true, place(25.0, 1.0));
    let mut plain = Stage::new(false, place(25.0, 1.0));
    changed.play(&clip, false);
    plain.play(&clip, false);
    changed.render(3_000);
    plain.render(3_000);
    changed.binaural(false);
    changed.render(3_000);
    plain.render(3_000);
    assert_eq!(changed.render(3_000), plain.render(3_000));
    changed.binaural(true);
    changed.render(100);
    changed.binaural(false);
    changed.binaural(true);
    changed.render(3_000);
    let mut whole = Stage::new(true, place(25.0, 1.0));
    whole.play(&clip, false);
    whole.render(12_100);
    both_close(&changed.render(3_000), &whole.render(3_000), 1e-4);
}

#[test]
fn blocks_of_random_sizes_give_the_same_sound() {
    let clip = noise(5_000);
    let mut whole = Stage::new(true, place(50.0, 1.0));
    let mut parts = Stage::new(true, place(50.0, 1.0));
    whole.play(&clip, true);
    parts.play(&clip, true);
    let wanted = whole.render(12_000);
    let mut found: Ears = (Vec::new(), Vec::new());
    let mut random = Seeded(3);
    while found.0.len() < 12_000 {
        let sizes = [1, 7, 63, 64, 65, 512, 1_000];
        let count = sizes[random.below(7) as usize].min(12_000 - found.0.len());
        let part = parts.render(count);
        found.0.extend(part.0);
        found.1.extend(part.1);
    }
    both_close(&found, &wanted, 1e-6);
}

#[test]
fn changes_start_on_the_same_frame_in_blocks_of_any_size() {
    let clip = noise(7_000);
    let changes: [(usize, Change); 10] = [
        (300, |stage| stage.binaural(true)),
        (1_500, |stage| stage.put(place(-80.0, 1.0))),
        (4_000, |stage| stage.put(place(170.0, 3.0))),
        (256, |stage| stage.binaural(false)),
        (90, |stage| stage.binaural(true)),
        (90, |stage| stage.binaural(false)),
        (600, |stage| stage.binaural(true)),
        (5_000, |stage| stage.listen([1.0, 0.0, 0.0], UP, [0.0; 3])),
        (90, |stage| {
            stage.binaural(false);
            stage.put(place(20.0, 1.0));
        }),
        (3_000, |stage| {
            stage.binaural(true);
            stage.put(place(-130.0, 2.0));
        }),
    ];
    let render = |size: usize| {
        let mut stage = Stage::new(false, place(50.0, 1.0));
        stage.play(&clip, true);
        let mut found: Ears = (Vec::new(), Vec::new());
        for (frames, change) in changes {
            change(&mut stage);
            let mut left = frames;
            while left > 0 {
                let part = stage.render(size.min(left));
                found.0.extend(part.0);
                found.1.extend(part.1);
                left = left.saturating_sub(size);
            }
        }
        found
    };
    let whole = render(512);
    for size in [64, 77, 1, 5_000] {
        assert_eq!(render(size), whole, "{size}");
    }
}

#[test]
fn a_click_heard_through_both_ears_leaves_no_subnormal_numbers() {
    for degrees in [0.0, 37.0, 90.0, 180.0] {
        let mut stage = Stage::new(true, place(degrees, 1.0));
        let mut samples = vec![0.0; 9_600];
        samples[0] = 0.5;
        stage.play(&mono(samples), false);
        let sound = stage.render(9_600);
        for ear in [&sound.0, &sound.1] {
            assert!(!ear.iter().any(|value| value.is_subnormal()), "{degrees}");
        }
        assert!(loudest(&sound.0[1_000..]) < 1e-14);
    }
}

#[test]
fn pause_loop_end_and_reuse_keep_the_sound_whole() {
    const FADE: usize = loom_audio_mixer::RAMP_FRAMES;
    let samples = noise_samples(3_000, 5);
    let clip = mono(samples.clone());
    let mut looped = Stage::new(true, place(80.0, 1.0));
    let mut unrolled = Stage::new(true, place(80.0, 1.0));
    looped.play(&clip, true);
    unrolled.play(&mono(samples.repeat(4)), false);
    let first = looped.render(5_000);
    looped.scene.control.pause(looped.player);
    assert_eq!(power(&looped.render(700).1[FADE..]), 0.0);
    looped.scene.control.play(looped.player);
    let second = looped.render(5_000);
    let whole = unrolled.render(10_000);
    close(&first.0, &whole.0[..5_000], 1e-6);
    close(&first.1, &whole.1[..5_000], 1e-6);
    close(&second.0[FADE..], &whole.0[5_000 + FADE..], 1e-6);
    close(&second.1[FADE..], &whole.1[5_000 + FADE..], 1e-6);
    looped.scene.control.stop(looped.player);
    assert_eq!(power(&looped.render(700).1[FADE..]), 0.0);

    looped.put(place(-20.0, 1.0));
    looped.play(&clip, false);
    let reused = looped.render(4_000);
    let mut new = Stage::new(true, place(-20.0, 1.0));
    new.play(&clip, false);
    assert_eq!(reused, new.render(4_000));

    let mut click = Stage::new(true, place(90.0, 1.0));
    let mut late = vec![0.0; 100];
    late[99] = 0.5;
    click.play(&mono(late), false);
    let tail = click.render(400);
    for ear in [&tail.0, &tail.1] {
        let sum: f32 = ear.iter().sum();
        assert!((sum - 0.5 * (TURN / 4.0).cos()).abs() <= 1e-3, "{sum}");
    }
    assert!(power(&tail.0[230..]) <= 1e-6);
}

#[test]
fn broken_positions_and_listeners_stay_finite_and_recover() {
    let clip = noise(4_800);
    let mut clean = Stage::new(true, place(30.0, 1.0));
    let mut hurt = Stage::new(true, place(30.0, 1.0));
    clean.play(&clip, true);
    hurt.play(&clip, true);
    let bad = [
        [f32::NAN, 0.0, 0.0],
        [f32::INFINITY, 0.0, 0.0],
        [0.0, f32::NEG_INFINITY, f32::NAN],
        [f32::MAX; 3],
        [0.0; 3],
    ];
    let is_finite = |sound: &Ears| sound.0.iter().chain(&sound.1).all(|v| v.is_finite());
    for position in bad {
        hurt.put(position);
        assert!(is_finite(&hurt.render(4_800)), "{position:?}");
        hurt.put(place(30.0, 1.0));
        hurt.listen(position, position, position);
        assert!(is_finite(&hurt.render(4_800)), "{position:?}");
        hurt.listen(AHEAD, UP, [0.0; 3]);
        hurt.render(9_600);
    }
    clean.render(4_800 * 4 * bad.len());
    both_close(&hurt.render(4_800), &clean.render(4_800), 1e-4);
}

#[test]
fn panning_keeps_every_sample_while_everything_moves() {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let mut random = Seeded(11);
    for round in 0..20 {
        let mut stage = Stage::new(false, AHEAD);
        let samples = noise_samples(6_000, round);
        stage.play(&mono(samples.clone()), false);
        let graph = stage.scene.graph;
        stage.scene.control.set_distance(graph, 20.0, 1.5);
        let mut ramps: Option<[Ramp; 2]> = None;
        for block in 0..10 {
            let mut vector = |size: f32| [(); 3].map(|()| random.within(-size, size));
            let (position, eye) = (vector(12.0), vector(3.0));
            let drawn = vector(1.0);
            let length = dot(drawn, drawn).sqrt();
            let forward = drawn.map(|value| value / length);
            let volume = random.within(0.0, 1.0);
            stage.put(position);
            stage.scene.control.set_volume(stage.player, volume);
            stage.listen(forward, UP, eye);
            let offset = [0, 1, 2].map(|axis| position[axis] - eye[axis]);
            let distance = dot(offset, offset).sqrt();
            let right = [
                forward[1] * UP[2] - forward[2] * UP[1],
                forward[2] * UP[0] - forward[0] * UP[2],
                forward[0] * UP[1] - forward[1] * UP[0],
            ];
            let side = dot(offset, right) / (distance * dot(right, right).sqrt());
            let angle = (side.clamp(-1.0, 1.0) + 1.0) * TURN / 4.0;
            let falloff = 1.0 + 1.5 * (distance.clamp(1.0, 20.0) - 1.0);
            let gain = [angle.cos(), angle.sin()].map(|side| side / falloff * volume);
            let ramps = ramps.get_or_insert_with(|| gain.map(Ramp::new));
            for (ramp, gain) in ramps.iter_mut().zip(gain) {
                ramp.aim(gain);
            }
            let sound = stage.render(400);
            for index in 0..400 {
                let sample = samples[block * 400 + index];
                assert_eq!(sound.0[index], sample * ramps[0].next());
                assert_eq!(sound.1[index], sample * ramps[1].next());
            }
        }
    }
}
