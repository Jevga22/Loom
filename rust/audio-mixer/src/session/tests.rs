use super::{Pause, Place, Session, Settings, Song, Sound, Voice, Volumes};
use crate::{Card, Clip, Engine, Kind, Listener, RAMP_FRAMES, Renderer, SAMPLE_RATE};
use std::array;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const PAGE: u64 = 7;
const CHUNK: usize = 1024;

struct Stage {
    engine: Engine,
    renderer: Arc<Mutex<Renderer>>,
}

#[derive(Default)]
struct SlowCard {
    is_rendering: Arc<AtomicBool>,
}

struct NoCard;

#[derive(Clone)]
struct Lanes(Arc<Mutex<Vec<bool>>>);

impl Card for SlowCard {
    fn start(&mut self) -> bool {
        true
    }

    fn pause(&mut self) {}

    fn is_rendering(&self) -> bool {
        self.is_rendering.load(Ordering::Relaxed)
    }
}

impl Card for NoCard {
    fn start(&mut self) -> bool {
        false
    }

    fn pause(&mut self) {}

    fn is_rendering(&self) -> bool {
        false
    }
}

impl Card for Lanes {
    fn start(&mut self) -> bool {
        true
    }

    fn pause(&mut self) {}

    fn is_rendering(&self) -> bool {
        true
    }

    fn lanes(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    fn is_lane_rendering(&self, lane: usize) -> bool {
        self.0.lock().unwrap()[lane]
    }
}

struct Heard {
    left: Vec<f32>,
    right: Vec<f32>,
}

impl Stage {
    fn new() -> Self {
        Self::with(None)
    }

    fn with(card: Option<Box<dyn Card>>) -> Self {
        let mut renderer = None;
        let engine = Engine::new(|made| {
            renderer = Some(made.clone());
            card
        });
        let renderer = renderer.unwrap();
        Self { engine, renderer }
    }

    fn waiting() -> (Self, Arc<AtomicBool>) {
        let card = SlowCard::default();
        let is_rendering = card.is_rendering.clone();
        (Self::with(Some(Box::new(card))), is_rendering)
    }

    fn binaural(lanes: &[bool]) -> (Self, Lanes) {
        let card = Lanes(Arc::new(Mutex::new(lanes.to_vec())));
        let mut stage = Self::with(Some(Box::new(card.clone())));
        stage.page().update(Settings {
            is_binaural: true,
            ..Settings::default()
        });
        stage.page().set_listener(Listener::default());
        (stage, card)
    }

    fn pull(&self, lane: Option<usize>) -> Vec<f32> {
        let mut block = vec![f32::NAN; 9_600];
        let mut renderer = self.renderer.lock().unwrap();
        match lane {
            Some(lane) => {
                let is_heard = renderer.render_lane(lane, &mut block);
                assert_eq!(is_heard, peak(&block) > 0.0);
            }
            None => renderer.render(&mut block),
        }
        block
    }

    fn directions(&self) -> Vec<[f32; 3]> {
        let mut places = [[f32::NAN; 3]; 4];
        let count = self.engine.sources(&mut places);
        places[..count.saturating_sub(1)].to_vec()
    }

    fn page(&mut self) -> Session<'_> {
        self.engine.session(PAGE)
    }

    fn pump(&mut self, frames: usize) -> Heard {
        let mut heard = Heard {
            left: Vec::new(),
            right: Vec::new(),
        };
        for &[left, right] in self.engine.render(frames).as_chunks().0 {
            heard.left.push(left);
            heard.right.push(right);
        }
        heard
    }

    fn render(&mut self, seconds: f64) -> Heard {
        let mut heard = self.pump(0);
        let mut rest = (seconds * SAMPLE_RATE) as usize;
        while rest > 0 {
            let part = self.pump(rest.min(CHUNK));
            rest -= part.left.len();
            heard.left.extend(part.left);
            heard.right.extend(part.right);
            self.engine.turn(self.engine.now());
        }
        heard
    }

    fn pass(&mut self, seconds: f64) {
        let end = self.engine.now() + seconds;
        while let Some(next) = self.engine.turn(self.engine.now()).filter(|at| *at < end) {
            assert!(next > self.engine.now(), "the engine asks for {next} again");
            self.engine.turn(next);
        }
        self.engine.turn(end);
    }

    fn playing(&mut self) -> Vec<String> {
        let page = self.page();
        let voices = page.state.voices.iter();
        let voices = voices.filter(|voice| voice.is_active() && voice.wait.is_none());
        let mut names: Vec<_> = voices.map(|voice| voice.sound.name.clone()).collect();
        let song = page.state.tracks.get(page.state.deck());
        if song.is_some_and(|track| track.clip.is_some() && track.wait.is_none()) {
            names.push("song".into());
        }
        names
    }
}

impl Session<'_> {
    fn voice(&self, key: &str) -> &Voice {
        let mut voices = self.state.voices.iter();
        voices.find(|voice| voice.is_called(key)).unwrap()
    }

    fn has_active_deck(&self) -> bool {
        self.state.decks.decks.iter().any(|deck| deck.active)
    }

    fn needs_frames(&self) -> bool {
        self.state.decks.fading || self.state.voices.iter().any(|voice| voice.fade.is_some())
    }
}

fn wave(hertz: f64, seconds: f64, rate: u32, height: f32) -> Arc<Clip> {
    let turn = 2.0 * PI * hertz / f64::from(rate);
    let frames = (seconds * f64::from(rate)) as usize;
    let samples = (0..frames).map(|frame| height * (turn * frame as f64).sin() as f32);
    Arc::new(Clip::new(samples.collect(), 1, rate).unwrap())
}

fn tone(hertz: f64, seconds: f64) -> Arc<Clip> {
    wave(hertz, seconds, 48_000, 0.5)
}

fn flat(seconds: f64) -> Arc<Clip> {
    let frames = (seconds * SAMPLE_RATE) as usize;
    Arc::new(Clip::new(vec![0.5; frames], 1, 48_000).unwrap())
}

fn noise(frames: usize, seed: u64) -> Arc<Clip> {
    let mut state = seed;
    let samples = (0..frames).map(|_| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 40) as f32 / (1u64 << 23) as f32 - 1.0) * 0.4
    });
    Arc::new(Clip::new(samples.collect(), 1, 48_000).unwrap())
}

fn sound(name: &str) -> Sound {
    Sound {
        name: name.into(),
        ..Sound::default()
    }
}

fn keyed(key: &str, loops: bool) -> Sound {
    Sound {
        key: key.into(),
        loops,
        ..sound(key)
    }
}

fn at(key: &str, x: f32) -> Sound {
    Sound {
        place: Some(Place::Space([x, 0.0, 0.0])),
        ..keyed(key, true)
    }
}

fn song(name: &str, fade: f64, loops: bool) -> Song {
    Song {
        name: name.into(),
        fade,
        volume: 1.0,
        loops,
    }
}

fn level(samples: &[f32]) -> f32 {
    let sum: f32 = samples.iter().map(|value| value * value).sum();
    (sum / samples.len().max(1) as f32).sqrt()
}

fn peak(samples: &[f32]) -> f32 {
    samples
        .iter()
        .fold(0.0, |peak, value| peak.max(value.abs()))
}

fn crossings(samples: &[f32]) -> usize {
    let pairs = samples.windows(2);
    pairs.filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count()
}

fn steepest(samples: &[f32]) -> f32 {
    let pairs = samples.windows(2);
    let steps = pairs.map(|pair| (pair[1] - pair[0]).abs());
    steps.fold(0.0, f32::max)
}

#[track_caller]
fn assert_near(value: f32, wanted: f32, accuracy: f32) {
    let gap = (value - wanted).abs();
    assert!(gap <= accuracy, "{value} is not {wanted}");
}

#[test]
fn a_sound_plays_on_both_sides_and_ends() {
    let mut stage = Stage::new();
    assert!(stage.page().play(&tone(440.0, 0.5), sound("tone")));
    let heard = stage.render(0.5);
    assert_near(level(&heard.left), 0.354, 0.01);
    assert_eq!(heard.left, heard.right);
    assert_near(level(&stage.render(0.2).left), 0.0, 0.001);
    assert_eq!(stage.page().active_voices(), 0);
}

#[test]
fn a_clip_at_another_rate_keeps_its_pitch_and_length() {
    let mut stage = Stage::new();
    let clip = wave(1000.0, 1.0, 22_050, 0.5);
    stage.page().play(&clip, sound("tone"));
    let heard = stage.render(1.1).left;
    assert!(crossings(&heard).abs_diff(1000) <= 2);
    assert_near(level(&heard[4_800..43_200]), 0.354, 0.01);
    assert_near(level(&heard[48_100..]), 0.0, 0.001);
}

#[test]
fn pitch_changes_the_frequency_and_the_length() {
    let mut stage = Stage::new();
    let twice = Sound {
        pitch: 2.0,
        is_pitched: true,
        ..sound("tone")
    };
    stage.page().play(&tone(500.0, 1.0), twice);
    let heard = stage.render(1.0).left;
    assert!(crossings(&heard[..24_000]).abs_diff(500) <= 2);
    assert_near(level(&heard[24_100..]), 0.0, 0.001);
}

#[test]
fn pan_moves_a_sound_to_one_side() {
    let mut stage = Stage::new();
    let right = Sound {
        pan: 1.0,
        ..sound("tone")
    };
    stage.page().play(&tone(440.0, 1.0), right);
    let heard = stage.render(0.2);
    assert_near(level(&heard.left), 0.0, 0.001);
    assert_near(level(&heard.right), 0.354, 0.01);
}

#[test]
fn a_placed_sound_follows_the_listener() {
    let mut stage = Stage::new();
    stage.page().set_listener(Listener::default());
    let near = Sound {
        place: Some(Place::Space([1.0, 0.0, 0.0])),
        ..sound("near")
    };
    stage.page().play(&tone(440.0, 2.0), near);
    let heard = stage.render(0.2);
    assert!(level(&heard.right) > 0.3);
    assert!(level(&heard.left) < 0.01);
    stage.page().set_listener(Listener {
        position: [5.0, 0.0, 0.0],
        ..Listener::default()
    });
    stage.render(0.05);
    let heard = stage.render(0.2);
    assert!(level(&heard.right) < 0.01);
    assert_near(level(&heard.left), 0.354 / 4.0, 0.01);
}

#[test]
fn starting_a_loop_replaces_only_the_same_key_not_a_matching_clip_name() {
    let mut stage = Stage::new();
    let clip = flat(1.0);
    for (key, name) in [("left", "engine"), ("engine", "hum"), ("engine", "wind")] {
        stage.page().expect(Sound {
            name: name.into(),
            ..keyed(key, true)
        });
        stage.page().arrived(name, Some(&clip));
    }
    assert!(stage.page().is_playing("left"));
    assert!(!stage.page().is_playing("hum"));
    assert!(stage.page().is_playing("wind"));
    assert_eq!(stage.page().active_voices(), 2);
}

#[test]
fn a_loop_has_no_gap_or_click() {
    let mut stage = Stage::new();
    stage.page().play(&tone(480.0, 0.1), keyed("loop", true));
    let heard = stage.render(1.0).left;
    let steepest = steepest(&heard);
    assert!(steepest < (0.5 * 2.0 * PI * 480.0 / 48_000.0 * 1.05) as f32);
    assert_near(level(&heard), 0.354, 0.005);
    stage.page().stop("loop", 0.1);
    stage.render(0.2);
    assert_eq!(level(&stage.render(0.1).left), 0.0);
    assert!(!stage.page().is_playing("loop"));
}

fn hear_it_move(clip: &Arc<Clip>, is_3d: bool, pitch: f32) -> [f32; 2] {
    let mut stage = Stage::new();
    stage.page().update(Settings {
        range: if is_3d { 30.0 } else { 600.0 },
        ..Settings::default()
    });
    if is_3d {
        let far = (6f32 * 6.0 + 12.0 * 12.0).sqrt();
        stage.page().set_listener(Listener {
            position: [0.0, 6.0, 12.0],
            forward: [0.0, -6.0 / far, -12.0 / far],
            up: [0.0, 1.0, 0.0],
        });
    }
    let place = |frame: usize| {
        let time = frame as f32 / 60.0;
        let turn = if is_3d { 40.0 / 180.0 } else { 2.0 / 3.0 };
        let (sine, cosine) = (time * turn * std::f32::consts::PI).sin_cos();
        if is_3d {
            Place::Space([5.0 * cosine, 0.4, -5.0 * sine])
        } else {
            Place::Flat([205.0 * cosine, 115.0 * sine])
        }
    };
    let moving = Sound {
        target: Some(1),
        place: Some(place(0)),
        volume: if is_3d { 0.8 } else { 0.6 },
        pitch,
        is_pitched: true,
        ..keyed("engine", true)
    };
    assert!(stage.page().play(clip, moving));
    let mut sides = [Vec::new(), Vec::new()];
    for frame in 0..9 * 60 {
        stage.page().follow(1, place(frame));
        stage.engine.turn(stage.engine.now());
        let heard = stage.pump(800);
        if frame >= 15 {
            sides[0].extend(heard.left);
            sides[1].extend(heard.right);
        }
    }
    let steps = sides.iter().flat_map(|side| side.windows(2));
    let jump = steps.map(|pair| (pair[1] - pair[0]).abs());
    let loudest = sides.iter().map(|side| peak(side));
    [loudest.fold(0.0, f32::max), jump.fold(0.0, f32::max)]
}

#[test]
fn a_loop_that_moves_does_not_click() {
    let engine = Arc::new(crate::synth::make("engine").unwrap());
    for (is_3d, pitch) in [(false, 1.4), (true, 1.1)] {
        let [loudest, jump] = hear_it_move(&engine, is_3d, pitch);
        assert!(loudest > 0.01 && jump < 0.02, "{is_3d} {loudest} {jump}");
        let [loudest, jump] = hear_it_move(&tone(30.0, 1.0), is_3d, pitch);
        let steepest = loudest * 2.0 * std::f32::consts::PI * 30.0 * pitch / 48_000.0;
        assert!(jump < steepest * 1.2, "{is_3d} {jump} {steepest}");
    }
}

#[test]
fn songs_crossfade() {
    let mut stage = Stage::new();
    let clip = tone(300.0, 4.0);
    stage.page().play_song(&clip, &song("first", 0.0, true));
    assert_near(level(&stage.render(0.2).left), 0.354, 0.01);
    let clip = tone(900.0, 4.0);
    stage.page().play_song(&clip, &song("second", 0.5, true));
    stage.render(0.6);
    let after = stage.render(0.5).left;
    assert!(crossings(&after).abs_diff(450) <= 2);
    assert_near(level(&after), 0.354, 0.01);
    assert_eq!(stage.page().song(), "second");
}

#[test]
fn a_pause_keeps_the_place_of_a_sound() {
    let mut stage = Stage::new();
    stage.page().play(&tone(440.0, 0.4), sound("tone"));
    stage.render(0.2);
    stage.page().pause(Pause::User, true);
    assert_eq!(level(&stage.render(1.0).left[RAMP_FRAMES..]), 0.0);
    stage.page().pause(Pause::User, false);
    assert!(level(&stage.render(0.15).left) > 0.3);
    stage.render(0.1);
    assert_near(level(&stage.render(0.1).left), 0.0, 0.001);
}

#[test]
fn many_sounds_stay_in_range() {
    let mut stage = Stage::new();
    for index in 0..16 {
        let clip = wave(440.0, 1.0, 48_000, 0.9);
        let loud = Sound {
            limit: 16,
            ..sound(&format!("t{index}"))
        };
        assert!(stage.page().play(&clip, loud));
    }
    assert!(peak(&stage.render(0.2).left) <= 1.0);
    stage.engine.close(PAGE);
    assert_eq!(level(&stage.render(0.1).left), 0.0);
}

#[test]
fn a_closed_page_is_silent_and_another_one_plays() {
    let mut stage = Stage::new();
    let clip = tone(440.0, 1.0);
    let effect = Sound {
        loops: true,
        ..sound("effect")
    };
    assert!(stage.page().play(&tone(440.0, 1.0), effect));
    stage.page().play_song(&clip, &song("song", 1.0, true));
    assert!(stage.page().is_heard());
    assert!(stage.page().needs_frames());
    assert!(level(&stage.render(0.1).left) > 0.1);
    stage.engine.close(PAGE);
    assert!(!stage.engine.has_session(PAGE));
    assert_eq!(level(&stage.render(0.1).left), 0.0);
    assert!(!stage.page().is_playing("song"));
    assert!(!stage.page().is_playing("effect"));
    assert_eq!(stage.page().song(), "");
    assert_eq!(stage.page().active_voices(), 0);
    assert!(!stage.page().is_heard());
    assert!(!stage.page().needs_frames());
    stage.page().play_song(&clip, &song("song", 0.0, true));
    assert_eq!(stage.page().song(), "song");
    assert!(level(&stage.render(0.1).left) > 0.3);
}

#[test]
fn only_sounds_in_a_scene_turn_binaural() {
    let render = |is_binaural, is_in_scene| {
        let mut stage = Stage::new();
        let settings = Settings {
            is_binaural,
            range: 100.0,
            ..Settings::default()
        };
        stage.page().update(settings);
        let place = if is_in_scene {
            Place::Space([2.0, 0.0, 0.0])
        } else {
            Place::Flat([2.0, 0.0])
        };
        let placed = Sound {
            pitch: 1.2,
            is_pitched: true,
            place: Some(place),
            ..sound("noise")
        };
        let aside = Sound {
            pan: 0.3,
            ..sound("noise")
        };
        stage.page().play(&noise(4_000, 5), placed);
        stage.page().play(&noise(4_000, 9), aside);
        let clip = noise(4_000, 10);
        stage.page().play_song(&clip, &song("noise", 0.0, true));
        let heard = stage.pump(512);
        [heard.left, heard.right]
    };
    assert_eq!(render(true, false), render(false, false));
    assert_ne!(render(true, true), render(false, true));
}

#[test]
fn a_stolen_voice_is_free_at_once() {
    let mut stage = Stage::new();
    let clip = tone(100.0, 1.0);
    for _ in 0..4 {
        let old = Sound {
            key: "old".into(),
            ..sound("tone")
        };
        assert!(stage.page().play(&clip, old));
    }
    stage.pump(600);
    let made = stage.page().state.voices.len();
    let new = Sound {
        key: "new".into(),
        ..sound("tone")
    };
    assert!(stage.page().play(&clip, new));
    assert_eq!(stage.page().state.voices.len(), made);
    assert_eq!(stage.page().active_voices(), 4);
    stage.page().stop("old", 0.0);
    assert!(!stage.page().is_playing("old"));
    assert!(stage.page().is_playing("new"));
    assert_eq!(stage.page().active_voices(), 1);
}

#[test]
fn a_song_changes_its_loop_without_a_jump() {
    let mut stage = Stage::new();
    let clip = tone(100.0, 1.0);
    stage.page().play_song(&clip, &song("song", 0.0, true));
    let mut heard = stage.pump(600).left;
    stage.page().set_song_loops(false);
    heard.extend(stage.pump(1_000).left);
    assert!(steepest(&heard) < 0.012);
}

#[test]
fn a_paused_page_keeps_its_clock_and_its_end() {
    let mut stage = Stage::new();
    stage.page().play(&tone(100.0, 0.1), sound("tone"));
    stage.pump(2_400);
    stage.page().pause(Pause::User, true);
    stage.pump(48_000);
    stage.page().pause(Pause::User, false);
    assert_eq!(stage.page().active_voices(), 1);
    stage.pump(2_400);
    assert_eq!(stage.page().active_voices(), 1);
    stage.pump(2_400);
    assert_eq!(stage.page().active_voices(), 0);
}

#[test]
fn a_card_that_starts_again_does_not_play_an_old_end() {
    struct Eager {
        renderer: Arc<Mutex<Option<Arc<Mutex<Renderer>>>>>,
        heard: Arc<Mutex<Vec<f32>>>,
    }

    impl Card for Eager {
        fn start(&mut self) -> bool {
            if let Some(renderer) = &*self.renderer.lock().unwrap() {
                let mut block = vec![f32::NAN; 1_200];
                renderer.lock().unwrap().render(&mut block);
                *self.heard.lock().unwrap() = block;
            }
            true
        }

        fn pause(&mut self) {}

        fn is_rendering(&self) -> bool {
            true
        }
    }

    for renders_at_once in [false, true] {
        let (renderer, heard) = (Arc::default(), Arc::<Mutex<Vec<f32>>>::default());
        let card = Eager {
            renderer: Arc::clone(&renderer),
            heard: heard.clone(),
        };
        let mut stage = Stage::with(Some(Box::new(card)));
        stage.page().play(&tone(100.0, 1.0), keyed("tone", true));
        let mut block = vec![f32::NAN; 1_200];
        stage.renderer.lock().unwrap().render(&mut block);
        assert!(peak(&block) > 0.1);
        stage.page().stop("tone", 0.0);
        stage.pass(6.0);
        assert!(!stage.engine.is_running());
        if renders_at_once {
            *renderer.lock().unwrap() = Some(stage.renderer.clone());
        }
        assert!(stage.page().output.run());
        if !renders_at_once {
            stage.renderer.lock().unwrap().render(&mut block);
            heard.lock().unwrap().clone_from(&block);
        }
        assert_eq!(*heard.lock().unwrap(), [0.0; 1_200]);
    }
}

#[test]
fn a_live_card_frees_an_end_that_was_still_heard() {
    let (mut stage, is_rendering) = Stage::waiting();
    is_rendering.store(true, Ordering::Relaxed);
    stage.page().play(&tone(100.0, 1.0), keyed("tone", true));
    let (mut block, mut short) = (vec![0.0; 960], vec![0.0; 8]);
    let player = stage.page().voice("tone").player;
    let sounds = |stage: &mut Stage| stage.page().output.control.sounds(player);
    stage.renderer.lock().unwrap().render(&mut block);
    stage.page().stop("tone", 0.0);
    stage.renderer.lock().unwrap().render(&mut short);
    stage.pass(0.35);
    assert_eq!(sounds(&mut stage), 1);
    stage.renderer.lock().unwrap().render(&mut block);
    stage.pass(0.25);
    assert_eq!(sounds(&mut stage), 0);
}

#[test]
fn sounds_that_wait_for_a_slow_card_play_whole() {
    let (mut stage, is_rendering) = Stage::waiting();
    assert!(stage.page().play(&tone(440.0, 0.3), sound("shot")));
    let clip = tone(440.0, 0.3);
    stage.page().play_song(&clip, &song("song", 0.0, false));
    stage.pass(0.6);
    assert_eq!(stage.playing(), [""; 0]);
    is_rendering.store(true, Ordering::Relaxed);
    stage.pass(0.01);
    assert_eq!(stage.playing(), ["shot", "song"]);
    let now = stage.engine.now();
    let began = stage.page().state.decks.decks[0].began;
    assert!((began - now).abs() < 0.02);
    stage.pass(0.3);
    assert_eq!(stage.playing(), ["shot", "song"]);
    stage.pass(0.1);
    assert_eq!(stage.playing(), [""; 0]);
    assert!(!stage.page().is_heard());
}

#[test]
fn a_pause_during_the_wait_counts_once() {
    let (mut stage, is_rendering) = Stage::waiting();
    stage.page().play(&tone(440.0, 2.0), sound("shot"));
    stage.pass(0.3);
    stage.page().pause(Pause::User, true);
    stage.pass(0.6);
    stage.page().pause(Pause::User, false);
    stage.pass(0.3);
    is_rendering.store(true, Ordering::Relaxed);
    stage.pass(0.01);
    assert_eq!(stage.playing(), ["shot"]);
    let rest = stage.page().voice("shot").ends - stage.engine.now();
    assert!((rest - 2.05).abs() < 0.02);
}

#[test]
fn a_loop_stopped_during_the_wait_ends_without_the_card() {
    let (mut stage, is_rendering) = Stage::waiting();
    stage.page().play(&tone(440.0, 1.0), keyed("engine", true));
    stage.pass(0.05);
    stage.page().stop("engine", 0.1);
    stage.pass(0.3);
    assert!(!stage.page().is_heard());
    is_rendering.store(true, Ordering::Relaxed);
    stage.pass(0.1);
    assert_eq!(stage.playing(), [""; 0]);
}

#[test]
fn a_short_sound_is_dropped_when_the_card_stays_silent() {
    let (mut stage, _) = Stage::waiting();
    stage.page().play(&tone(440.0, 0.1), sound("shot"));
    stage.pass(1.9);
    assert_eq!(stage.engine.dropped_starts(), 0);
    stage.pass(0.2);
    assert_eq!(stage.engine.dropped_starts(), 1);
    stage.pass(0.2);
    assert!(!stage.page().is_heard());
}

#[test]
fn a_lost_card_keeps_a_short_sound_only_while_it_waits() {
    let (mut stage, is_rendering) = Stage::waiting();
    stage.page().play(&tone(440.0, 0.5), sound("shot"));
    stage.page().play(&tone(440.0, 1.0), keyed("engine", true));
    let clip = tone(440.0, 1.0);
    stage.page().play_song(&clip, &song("song", 0.0, true));
    stage.pass(0.3);
    stage.engine.card_lost();
    is_rendering.store(true, Ordering::Relaxed);
    stage.pass(0.01);
    assert_eq!(stage.playing(), ["shot", "engine", "song"]);
    stage.engine.card_lost();
    stage.pass(0.1);
    assert_eq!(stage.playing(), ["engine", "song"]);
}

#[test]
fn a_lost_card_does_not_extend_the_wait_of_a_short_sound() {
    let (mut stage, _) = Stage::waiting();
    stage.page().play(&tone(440.0, 0.1), sound("shot"));
    stage.pass(1.2);
    stage.engine.card_lost();
    assert_eq!(stage.page().active_voices(), 1);
    stage.pass(1.0);
    assert_eq!(stage.engine.dropped_starts(), 1);
}

#[test]
fn a_paused_or_closed_page_keeps_no_short_sound_when_the_card_is_lost() {
    for closes in [false, true] {
        let (mut stage, is_rendering) = Stage::waiting();
        stage.page().play(&tone(440.0, 0.5), sound("shot"));
        stage.pass(0.1);
        if closes {
            stage.engine.close(PAGE);
        } else {
            stage.page().pause(Pause::User, true);
        }
        stage.engine.card_lost();
        stage.page().pause(Pause::User, false);
        is_rendering.store(true, Ordering::Relaxed);
        stage.pass(0.2);
        assert_eq!(stage.playing(), [""; 0]);
        assert_eq!(stage.page().active_voices(), 0);
    }
}

#[test]
fn without_a_card_nothing_plays() {
    let mut stage = Stage::with(Some(Box::new(NoCard)));
    assert!(!stage.page().play(&tone(440.0, 1.0), sound("tone")));
    assert!(!stage.engine.is_running());
}

#[test]
fn an_idle_card_rests_after_four_seconds() {
    let (mut stage, is_rendering) = Stage::waiting();
    is_rendering.store(true, Ordering::Relaxed);
    stage.page().play(&tone(440.0, 0.1), sound("tone"));
    stage.pass(4.0);
    assert!(stage.engine.is_running());
    stage.pass(0.2);
    assert!(!stage.engine.is_running());
    stage.page().play(&tone(440.0, 1.0), keyed("loop", true));
    stage.pass(10.0);
    assert!(stage.engine.is_running());
    stage.page().pause(Pause::Hidden, true);
    stage.pass(4.1);
    assert!(!stage.engine.is_running());
    stage.page().pause(Pause::Hidden, false);
    assert!(stage.engine.is_running());
    assert_eq!(stage.playing(), ["loop"]);
}

#[test]
fn a_song_that_fades_out_stops_at_once() {
    let mut stage = Stage::new();
    stage.page().play_song(&flat(1.0), &song("clip", 0.0, true));
    stage.render(0.2);
    stage.page().stop_song(10.0);
    assert!(peak(&stage.render(0.1).left) > 0.4);
    stage.page().stop_song(0.0);
    assert_eq!(stage.page().song_volumes(), [0.0, 0.0]);
    stage.render(0.1);
    assert_eq!(peak(&stage.render(0.1).left), 0.0);
}

#[test]
fn a_song_that_fades_out_takes_a_shorter_fade() {
    let mut stage = Stage::new();
    stage.page().play_song(&flat(1.0), &song("clip", 0.0, true));
    stage.page().stop_song(10.0);
    stage.render(0.1);
    stage.page().stop_song(0.2);
    stage.render(0.4);
    assert_eq!(peak(&stage.render(0.1).left), 0.0);
}

#[test]
fn repeated_stops_do_not_prolong_the_fade_of_a_song() {
    let mut stage = Stage::new();
    stage.page().play_song(&flat(1.0), &song("clip", 0.0, true));
    for _ in 0..10 {
        stage.page().stop_song(0.5);
        stage.render(0.1);
    }
    assert_eq!(peak(&stage.render(0.1).left), 0.0);
}

#[test]
fn a_pause_after_a_sound_ended_keeps_it_ended() {
    let mut stage = Stage::new();
    stage.page().play(&flat(0.1), sound("clip"));
    stage.render(0.5);
    assert!(!stage.page().is_playing("clip"));
    stage.page().pause(Pause::User, true);
    assert!(!stage.page().is_playing("clip"));
    assert_eq!(stage.page().active_voices(), 0);
}

#[test]
fn a_song_that_ended_before_a_pause_plays_again() {
    let mut stage = Stage::new();
    let (clip, once) = (flat(0.1), song("music", 0.0, false));
    stage.page().play_song(&clip, &once);
    stage.pump(24_000);
    stage.page().pause(Pause::User, true);
    stage.page().play_song(&clip, &once);
    stage.page().pause(Pause::User, false);
    assert!(peak(&stage.render(0.05).left) > 0.4);
    assert_eq!(stage.page().song(), "music");
}

#[test]
fn a_long_fade_ends_with_the_sound() {
    let mut stage = Stage::new();
    stage.page().play(&flat(0.1), sound("clip"));
    stage.render(0.02);
    stage.page().stop("clip", 5.0);
    stage.render(1.0);
    assert!(!stage.page().is_playing("clip"));
    assert!(!stage.page().state.voices.iter().any(Voice::is_active));
    assert!(!stage.page().needs_frames());
}

#[test]
fn a_song_that_ended_during_its_fade_stays_ended_after_a_pause() {
    let mut stage = Stage::new();
    stage
        .page()
        .play_song(&flat(0.1), &song("clip", 0.0, false));
    stage.page().stop_song(5.0);
    stage.pump(24_000);
    stage.page().pause(Pause::User, true);
    assert!(!stage.page().has_active_deck());
    stage.page().pause(Pause::User, false);
    assert_eq!(peak(&stage.render(0.1).left), 0.0);
}

#[test]
fn a_song_that_ended_during_its_fade_reaches_silence() {
    let mut stage = Stage::new();
    stage
        .page()
        .play_song(&flat(0.1), &song("clip", 0.0, false));
    stage.page().stop_song(1.0);
    stage.render(1.2);
    assert_eq!(stage.page().song_volumes(), [0.0, 0.0]);
    assert!(!stage.page().needs_frames());
}

#[test]
fn a_second_longer_fade_keeps_the_sound() {
    let mut stage = Stage::new();
    stage.page().play(&flat(2.0), keyed("loop", true));
    stage.render(0.1);
    stage.page().stop("loop", 0.2);
    stage.render(0.05);
    stage.page().stop("loop", 2.0);
    stage.render(0.5);
    assert!(peak(&stage.render(0.1).left) > 0.1);
    assert!(stage.page().is_playing("loop"));
    stage.render(2.0);
    assert_eq!(stage.page().active_voices(), 0);
}

#[test]
fn repeated_stops_do_not_prolong_the_fade_of_a_sound() {
    for loops in [true, false] {
        let mut stage = Stage::new();
        stage.page().play(&flat(4.0), keyed("engine", loops));
        stage.render(0.1);
        for is_playing in [true, false] {
            for _ in 0..18 {
                stage.page().stop("engine", 0.5);
                stage.render(1.0 / 60.0);
            }
            assert_eq!(stage.page().is_playing("engine"), is_playing);
        }
        assert_eq!(peak(&stage.render(0.1).left), 0.0);
        assert!(!stage.page().needs_frames());
    }
}

#[test]
fn a_shorter_stop_near_the_end_of_a_fade_keeps_its_end() {
    let mut stage = Stage::new();
    stage.page().play(&flat(4.0), keyed("engine", true));
    stage.page().stop("engine", 1.0);
    stage.render(0.9);
    stage.page().stop("engine", 0.5);
    stage.render(0.2);
    assert!(!stage.page().is_playing("engine"));
    assert_eq!(peak(&stage.render(0.1).left), 0.0);
}

#[test]
fn a_new_pitch_during_a_fade_moves_the_end() {
    let mut stage = Stage::new();
    let low = Sound {
        is_pitched: true,
        ..keyed("low", false)
    };
    stage.page().play(&flat(0.4), low);
    stage.render(0.1);
    stage.page().stop("low", 2.0);
    stage.page().set("low", None, Some(0.5));
    stage.render(0.35);
    assert!(stage.page().is_playing("low"));
    assert!(peak(&stage.render(0.05).left) > 0.1);
}

#[test]
fn a_song_that_ended_during_its_fade_in_leaves_nothing_to_do() {
    let mut stage = Stage::new();
    let clip = flat(0.1);
    stage.page().play_song(&clip, &song("clip", 10.0, false));
    stage.pump(24_000);
    stage.page().pause(Pause::User, true);
    stage.page().stop_song(0.0);
    stage.page().pause(Pause::User, false);
    assert!(!stage.page().needs_frames());
    assert!(!stage.page().needs_output());
}

#[test]
fn a_song_whose_fade_ended_before_a_pause_stays_silent() {
    let mut stage = Stage::new();
    stage.page().play_song(&flat(1.0), &song("clip", 0.0, true));
    stage.page().stop_song(0.1);
    stage.pump(9_600);
    stage.page().pause(Pause::User, true);
    stage.page().pause(Pause::User, false);
    assert!(!stage.page().has_active_deck());
    let heard = stage.pump(480);
    assert_eq!(peak(&heard.left[RAMP_FRAMES..]), 0.0);
    assert_eq!(peak(&heard.right[RAMP_FRAMES..]), 0.0);
}

#[test]
fn an_old_song_that_ended_before_a_pause_stays_ended() {
    let mut stage = Stage::new();
    let clip = flat(0.1);
    stage.page().play_song(&clip, &song("short", 0.0, false));
    stage.page().play_song(&flat(1.0), &song("long", 2.0, true));
    stage.render(0.5);
    stage.page().pause(Pause::User, true);
    stage.page().pause(Pause::User, false);
    let page = stage.page();
    let is_active: [bool; 2] = array::from_fn(|deck| page.state.decks.decks[deck].active);
    assert_eq!(is_active, [false, true]);
    assert_eq!(stage.page().song(), "long");
}

#[test]
fn new_pitches_do_not_prolong_a_sound() {
    let mut stage = Stage::new();
    let tone = Sound {
        is_pitched: true,
        ..keyed("tone", false)
    };
    stage.page().play(&flat(0.1), tone);
    for step in 0..20 {
        let pitch = if step % 2 == 0 { 1.01 } else { 1.0 };
        stage.page().set("tone", None, Some(pitch));
        stage.render(0.02);
    }
    assert!(!stage.page().is_playing("tone"));
}

#[test]
fn a_longer_stop_during_a_pause_keeps_the_running_fade() {
    let mut stage = Stage::new();
    stage.page().play_song(&flat(1.0), &song("clip", 0.0, true));
    stage.page().stop_song(1.0);
    stage.render(0.2);
    stage.page().pause(Pause::User, true);
    stage.render(0.5);
    stage.page().stop_song(5.0);
    stage.page().pause(Pause::User, false);
    assert!(peak(&stage.render(0.1).left) > 0.3);
    stage.render(0.8);
    assert_eq!(peak(&stage.render(0.1).left), 0.0);
}

#[test]
fn a_sound_of_a_fixed_pitch_plays_to_its_end() {
    let mut stage = Stage::new();
    let fixed = Sound {
        pitch: 2.0,
        ..sound("clip")
    };
    stage.page().play(&flat(0.4), fixed);
    stage.render(0.3);
    assert!(stage.page().is_playing("clip"));
    assert!(peak(&stage.render(0.05).left) > 0.4);
}

fn while_both_wait(act: impl FnOnce(&mut Stage)) {
    let (mut stage, is_rendering) = Stage::waiting();
    stage.page().play(&flat(0.1), sound("shot"));
    stage
        .page()
        .play_song(&flat(0.1), &song("song", 0.0, false));
    act(&mut stage);
    is_rendering.store(true, Ordering::Relaxed);
    stage.pass(0.01);
    assert_eq!(stage.playing(), ["shot", "song"]);
}

#[test]
fn a_pause_keeps_sounds_that_still_wait_for_the_card() {
    while_both_wait(|stage| {
        stage.engine.turn(0.3);
        stage.page().pause(Pause::User, true);
        stage.page().pause(Pause::User, false);
    });
}

#[test]
fn a_fade_keeps_sounds_that_still_wait_for_the_card() {
    while_both_wait(|stage| {
        stage.page().stop("shot", 5.0);
        stage.page().stop_song(5.0);
        stage.engine.turn(0.3);
    });
}

#[test]
fn a_lost_card_keeps_fading_sounds_that_still_wait() {
    while_both_wait(|stage| {
        stage.page().stop("shot", 5.0);
        stage.engine.turn(0.3);
        stage.engine.card_lost();
    });
}

#[test]
fn a_new_pitch_during_the_wait_covers_the_whole_sound() {
    while_both_wait(|stage| {
        let tone = Sound {
            is_pitched: true,
            ..keyed("tone", false)
        };
        stage.page().play(&flat(0.4), tone);
        stage.page().stop("tone", 5.0);
        stage.engine.turn(0.3);
        stage.page().set("tone", None, Some(0.5));
        let rest = stage.page().voice("tone").ends - stage.engine.now();
        assert!((rest - 0.85).abs() < 0.001);
        stage.page().stop("tone", 0.0);
    });
}

#[test]
fn a_song_that_ended_is_not_reported_before_a_turn() {
    let mut stage = Stage::new();
    stage
        .page()
        .play_song(&flat(0.1), &song("song", 0.0, false));
    assert!(stage.page().is_playing("song"));
    assert!(stage.page().is_heard());
    assert_eq!(stage.page().song(), "song");
    stage.pump(12_000);
    assert!(!stage.page().is_playing("song"));
    assert!(!stage.page().is_heard());
    assert_eq!(stage.page().song(), "");
}

#[test]
fn a_song_that_ended_does_not_start_again_when_the_card_is_lost() {
    let mut stage = Stage::new();
    stage
        .page()
        .play_song(&flat(0.1), &song("song", 0.0, false));
    stage.pump(12_000);
    stage.engine.card_lost();
    assert_eq!(stage.page().song(), "");
    assert!(!stage.page().is_playing("song"));
    assert_eq!(peak(&stage.render(0.1).left), 0.0);
}

#[test]
fn a_page_keeps_to_its_voices() {
    let mut stage = Stage::new();
    let two = Settings {
        voices: 2,
        ..Settings::default()
    };
    stage.page().update(two);
    let clips = [(); 3].map(|()| tone(100.0, 1.0));
    let kinds = |stage: &mut Stage| -> Vec<_> {
        let page = stage.page();
        let active = page.state.voices.iter().filter(|voice| voice.is_active());
        active
            .map(|voice| (voice.sound.name.clone(), voice.kind))
            .collect()
    };
    assert!(stage.page().play(&clips[0], sound("first")));
    assert!(stage.page().play(&clips[1], sound("second")));
    let third = Sound {
        is_pitched: true,
        ..sound("third")
    };
    assert!(stage.page().play(&clips[2], third));
    let kept = [("second", Kind::Stereo), ("third", Kind::Spatial)];
    assert_eq!(
        kinds(&mut stage),
        kept.map(|(name, kind)| (name.to_owned(), kind))
    );
    for key in ["one", "two"] {
        assert!(stage.page().play(&clips[0], keyed(key, true)));
    }
    assert!(!stage.page().play(&clips[1], sound("late")));
    assert_eq!(stage.page().active_voices(), 2);
}

#[test]
fn a_lane_holds_one_binaural_sound_without_its_direction() {
    let (mut stage, _) = Stage::binaural(&[true; 2]);
    stage.page().play(&tone(440.0, 1.0), at("near", 4.0));
    stage.page().play(&tone(440.0, 1.0), sound("flat"));
    assert_eq!(stage.directions(), [[1.0, 0.0, 0.0]]);
    let mixed = stage.pull(None);
    assert_near(level(&mixed), 0.354, 0.01);
    stage.page().stop("flat", 0.0);
    stage.pull(None);
    assert_eq!(peak(&stage.pull(None)), 0.0);
    stage.pull(Some(0));
    assert_near(level(&stage.pull(Some(0))), 0.354 / 4.0, 0.005);
    assert_eq!(peak(&stage.pull(Some(1))), 0.0);
    stage.page().set_listener(Listener {
        position: [6.0, 0.0, 0.0],
        ..Listener::default()
    });
    assert_eq!(stage.directions(), [[-1.0, 0.0, 0.0]]);
    let settings = Settings {
        volumes: Volumes {
            master: 0.5,
            effects: 0.5,
            ..Volumes::default()
        },
        is_binaural: true,
        ..Settings::default()
    };
    stage.page().update(settings);
    stage.pull(Some(0));
    assert_near(level(&stage.pull(Some(0))), 0.354 / 8.0, 0.005);
    stage.page().pause(Pause::User, true);
    stage.pull(Some(0));
    assert_eq!(peak(&stage.pull(Some(0))), 0.0);
}

#[test]
fn a_direction_is_told_in_the_frame_of_the_listener() {
    let turned = Listener {
        position: [1.0, 2.0, 3.0],
        forward: [1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
    };
    let ahead = |[x, y, z]: [f32; 3]| [1.0 + x, 2.0 + y, 3.0 + z];
    for (offset, direction) in [
        ([5.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        ([0.0, 0.0, 2.0], [1.0, 0.0, 0.0]),
        ([0.0, 9.0, 0.0], [0.0, 1.0, 0.0]),
        ([-3.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0; 3], [0.0; 3]),
    ] {
        let told = turned.direction(ahead(offset));
        for (told, wanted) in told.into_iter().zip(direction) {
            assert_near(told, wanted, 1e-6);
        }
    }
}

#[test]
fn sounds_beyond_the_lanes_keep_the_own_filter() {
    let (mut stage, _) = Stage::binaural(&[true; 2]);
    let lanes = |stage: &mut Stage| ["one", "two", "three"].map(|key| stage.page().voice(key).lane);
    for (key, x) in [("one", 2.0), ("two", -2.0), ("three", 3.0)] {
        stage.page().play(&tone(440.0, 1.0), at(key, x));
    }
    assert_eq!(lanes(&mut stage), [Some(0), Some(1), None]);
    assert_eq!(stage.directions(), [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]]);
    assert!(peak(&stage.pull(None)) > 0.05);
    stage.page().stop("one", 0.0);
    stage.page().play(&tone(440.0, 1.0), at("three", 5.0));
    let page = stage.page();
    let mut taken = page.state.voices.iter().filter(|voice| voice.is_active());
    assert!(taken.any(|voice| voice.is_called("three") && voice.lane == Some(0)));
}

#[test]
fn a_binaural_sound_waits_until_its_lane_is_pulled() {
    let (mut stage, card) = Stage::binaural(&[false]);
    let shot = Sound {
        place: Some(Place::Space([1.0, 0.0, 0.0])),
        ..sound("shot")
    };
    stage.page().play(&tone(440.0, 0.1), shot);
    stage.pass(0.5);
    assert_eq!(stage.playing(), [""; 0]);
    assert_eq!(peak(&stage.pull(Some(0))), 0.0);
    card.0.lock().unwrap()[0] = true;
    stage.pass(0.01);
    assert_eq!(stage.playing(), ["shot"]);
    let heard = stage.pull(Some(0));
    assert_near(level(&heard[..4_800]), 0.354, 0.01);
    assert_eq!(peak(&heard[4_900..]), 0.0);
}

#[test]
fn a_closed_page_frees_its_lanes() {
    let (mut stage, _) = Stage::binaural(&[true]);
    stage.page().play(&tone(440.0, 1.0), at("old", 1.0));
    stage.engine.close(PAGE);
    assert_eq!(stage.directions(), [[0.0; 3]; 0]);
    stage.page().update(Settings {
        is_binaural: true,
        ..Settings::default()
    });
    stage.page().play(&tone(440.0, 1.0), at("new", 1.0));
    assert_eq!(stage.page().voice("new").lane, Some(0));
}

#[test]
fn a_card_is_called_once_for_each_start_and_each_lane() {
    let (mut stage, _) = Stage::binaural(&[true; 2]);
    assert!(!stage.engine.take_call());
    let steps: [(Sound, bool); 4] = [
        (sound("flat"), true),
        (sound("flat"), false),
        (at("one", 1.0), true),
        (at("two", 1.0), true),
    ];
    for (sound, is_called) in steps {
        stage.page().play(&tone(440.0, 0.1), sound);
        assert_eq!(stage.engine.take_call(), is_called);
    }
    stage.page().stop_all(0.0);
    stage.pass(5.0);
    assert_eq!(stage.engine.sources(&mut []), 0);
    stage.page().play(&tone(440.0, 0.1), sound("flat"));
    assert!(stage.engine.take_call());
    assert!(!stage.engine.take_call());
}
