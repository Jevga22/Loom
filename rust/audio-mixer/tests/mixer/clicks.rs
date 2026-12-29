use crate::Scene;
use loom_audio_mixer::{Clip, Kind, Player, RAMP_FRAMES};
use std::f64::consts::PI;
use std::sync::Arc;

fn fresh() -> Scene {
    let mut scene = Scene::new();
    scene.control.detach(scene.graph);
    scene
}

fn wave(frame: usize, rate: u32) -> f32 {
    let turns = 100.0 * frame as f64 / f64::from(rate);
    (0.5 * (turns * 2.0 * PI).sin()) as f32
}

fn tone(frames: usize, rate: u32) -> Arc<Clip> {
    let samples = (0..frames).map(|frame| wave(frame, rate)).collect();
    Arc::new(Clip::new(samples, 1, rate).unwrap())
}

fn flat(value: f32, frames: usize, rate: u32) -> Arc<Clip> {
    Arc::new(Clip::new(vec![value; frames], 1, rate).unwrap())
}

fn render(scene: &mut Scene, frames: usize, block: usize) -> Vec<f32> {
    let mut heard = Vec::new();
    while heard.len() < frames {
        let frame = scene.render(block.min(frames - heard.len()));
        heard.extend(frame.iter().map(|frame| frame[0]));
        scene.control.collect();
    }
    heard
}

fn step(samples: &[f32]) -> f32 {
    let steps = samples.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    steps.fold(0.0, f32::max)
}

fn after(last: f32, rest: &[f32]) -> Vec<f32> {
    [&[last], rest].concat()
}

fn player(
    scene: &mut Scene,
    kind: Kind,
    clip: &Arc<Clip>,
    is_binaural: bool,
    loops: bool,
    pitch: f32,
) -> Player {
    scene.control.attach(scene.graph);
    let player = scene.player(kind);
    if is_binaural {
        scene.control.set_binaural(player, true);
    }
    scene.control.set_rate(player, pitch);
    scene.start(player, clip, loops);
    player
}

fn usual(scene: &mut Scene) -> Player {
    player(scene, Kind::Stereo, &tone(48_000, 48_000), false, true, 1.0)
}

fn end(scene: &mut Scene, player: Player, way: usize, next: &Arc<Clip>, loops: bool) {
    match way {
        0 => scene.control.pause(player),
        1 => scene.control.stop(player),
        _ => scene.control.load(player, next, loops, 0.0),
    }
}

#[test]
fn a_pause_a_stop_and_a_new_clip_do_not_click_at_any_rate_or_block() {
    let mut scene = fresh();
    let next = tone(48_000, 48_000);
    let kinds = [
        (Kind::Stereo, false),
        (Kind::Music, false),
        (Kind::Spatial, false),
        (Kind::Spatial, true),
    ];
    for (kind, is_binaural) in kinds {
        for rate in [48_000, 44_100] {
            for block in [1, 100, 480, 1_000] {
                for way in 0..3 {
                    let clip = tone(48_000, rate);
                    let player = player(&mut scene, kind, &clip, is_binaural, true, 1.0);
                    let sound = render(&mut scene, 600, block);
                    assert!(sound[599].abs() > 0.3);
                    end(&mut scene, player, way, &next, true);
                    let rest = render(&mut scene, 600, block);
                    assert!(
                        step(&after(sound[599], &rest)) < 0.012,
                        "{kind:?}, way {way}, {rate} Hz, blocks of {block}"
                    );
                    assert!(rest[RAMP_FRAMES..].iter().all(|value| *value == 0.0));
                    scene.control.detach(scene.graph);
                }
            }
        }
    }
}

#[test]
fn a_pause_a_stop_and_a_new_clip_near_the_end_fade_in_the_frames_left() {
    let mut scene = fresh();
    let (clip, silence) = (flat(0.5, 258, 48_000), flat(0.0, 10, 48_000));
    for way in 0..3 {
        let player = player(&mut scene, Kind::Stereo, &clip, false, false, 1.0);
        render(&mut scene, 256, 480);
        end(&mut scene, player, way, &silence, false);
        assert_eq!(render(&mut scene, 4, 480), [0.25, 0.0, 0.0, 0.0]);
        scene.control.detach(scene.graph);
    }
}

#[test]
fn every_kind_of_voice_fades_before_its_clip_ends() {
    let mut scene = fresh();
    let kinds = [
        (Kind::Stereo, false),
        (Kind::Spatial, false),
        (Kind::Spatial, true),
    ];
    for (kind, is_binaural) in kinds {
        for (rate, pitch) in [
            (48_000, 1.0f32),
            (44_100, 1.0),
            (96_000, 1.0),
            (48_000, 1.5),
        ] {
            for left in [20usize, 100, 200, 300] {
                let pace = if kind == Kind::Spatial { pitch } else { 1.0 };
                let step_of_clip = f64::from(rate) / 48_000.0 * f64::from(pace);
                let frames = ((600 + left) as f64 * step_of_clip) as usize;
                let clip = flat(0.5, frames, rate);
                let player = player(&mut scene, kind, &clip, is_binaural, false, pitch);
                let before = render(&mut scene, 600, 480)[599];
                scene.control.stop(player);
                let rest = render(&mut scene, 600, 480);
                let most = before / (left.min(RAMP_FRAMES) - 1) as f32;
                assert!(
                    step(&after(before, &rest)) < most * 1.3,
                    "{kind:?}, {rate} Hz, {left} frames left"
                );
                let quiet = &rest[(left + 2).min(RAMP_FRAMES)..];
                assert!(quiet.iter().all(|value| *value == 0.0));
                scene.control.detach(scene.graph);
            }
        }
    }
}

#[test]
fn a_fade_goes_on_over_the_seam_of_a_loop() {
    let mut scene = fresh();
    for rate in [48_000u32, 44_100] {
        let clip = tone(rate as usize / 50, rate);
        let player = player(&mut scene, Kind::Stereo, &clip, false, true, 1.0);
        render(&mut scene, 900, 480);
        scene.control.stop(player);
        for (index, sample) in render(&mut scene, RAMP_FRAMES, 480).iter().enumerate() {
            let volume = (RAMP_FRAMES - 1 - index) as f32 / RAMP_FRAMES as f32;
            let wanted = wave(900 + index, 48_000) * volume;
            assert!((sample - wanted).abs() <= 2e-3, "{rate} {index}");
        }
        scene.control.detach(scene.graph);
    }
}

#[test]
fn many_pauses_do_not_move_a_converted_clip() {
    let mut scene = fresh();
    for (kind, gain) in [(Kind::Stereo, 1.0), (Kind::Spatial, 0.5f32.sqrt())] {
        let player = player(&mut scene, kind, &tone(48_000, 44_100), false, true, 1.0);
        for turn in 0..30 {
            let sound = render(&mut scene, 601, 601);
            for (index, sample) in sound.iter().enumerate().skip(RAMP_FRAMES) {
                let wanted = wave(601 * turn + index, 48_000) * gain;
                assert!((sample - wanted).abs() <= 1e-4, "{turn} {index}");
            }
            scene.control.pause(player);
            if turn % 2 == 0 {
                render(&mut scene, 700, 480);
            }
            scene.control.play(player);
        }
        scene.control.detach(scene.graph);
    }
}

#[test]
fn an_ended_voice_keeps_its_memory_until_the_end_is_rendered() {
    let mut scene = fresh();
    let clip = tone(48_000, 44_100);
    let player = player(&mut scene, Kind::Spatial, &clip, true, true, 1.0);
    render(&mut scene, 600, 480);
    let sounds = scene.control.sounds(player);
    scene.control.stop(player);
    assert_eq!(scene.control.sounds(player), sounds);
    render(&mut scene, 600, 480);
    assert_eq!(scene.control.sounds(player), 0);
}

#[test]
fn an_end_that_is_still_heard_is_freed_later() {
    let mut scene = fresh();
    let player = usual(&mut scene);
    render(&mut scene, 600, 480);
    scene.control.stop(player);
    render(&mut scene, 4, 4);
    assert!(scene.control.sounds(player) > 0);
    render(&mut scene, 480, 480);
    assert_eq!(scene.control.sounds(player), 0);
}

#[test]
fn resuming_goes_on_at_the_same_place_without_a_jump() {
    let mut scene = fresh();
    let player = usual(&mut scene);
    render(&mut scene, 600, 480);
    scene.control.pause(player);
    let quiet = render(&mut scene, 1_000, 480);
    scene.control.play(player);
    let sound = render(&mut scene, 1_000, 480);
    assert!(step(&after(quiet[999], &sound)) < 0.012);
    for (index, sample) in sound.iter().enumerate().skip(RAMP_FRAMES) {
        assert!((sample - wave(600 + index, 48_000)).abs() <= 1e-5);
    }
}

#[test]
fn a_pause_that_ends_at_once_leaves_a_converted_tone_whole() {
    let mut scene = fresh();
    let clip = tone(48_000, 44_100);
    let player = player(&mut scene, Kind::Stereo, &clip, false, true, 1.0);
    render(&mut scene, 600, 480);
    scene.control.pause(player);
    scene.control.play(player);
    for (index, sample) in render(&mut scene, 1_000, 480).iter().enumerate() {
        assert!((sample - wave(600 + index, 48_000)).abs() <= 1e-4);
    }
}

#[test]
fn a_new_clip_starts_at_once_over_the_end_of_the_old_one() {
    let mut scene = fresh();
    let player = usual(&mut scene);
    render(&mut scene, 600, 480);
    scene.start(player, &flat(0.25, 2_000, 48_000), false);
    let sound = render(&mut scene, 600, 480);
    assert!(sound[0] > 0.7);
    assert_eq!(sound[RAMP_FRAMES], 0.25);
}

#[test]
fn many_new_clips_in_a_row_keep_their_ends() {
    let mut scene = fresh();
    let player = usual(&mut scene);
    let mut sound = render(&mut scene, 600, 480);
    for _ in 0..20 {
        scene.start(player, &tone(48_000, 48_000), true);
        sound.extend(render(&mut scene, 37, 37));
    }
    scene.control.stop(player);
    sound.extend(render(&mut scene, 600, 480));
    assert!(step(&sound) < 0.03);
    assert_eq!(sound.last(), Some(&0.0));
}
