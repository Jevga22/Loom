#![forbid(unsafe_code)]

use loom_terrain_particles::Error;
use loom_terrain_particles::particles::{Batch, Card, Frame, Grid, HEIGHT_COUNT, Spec, System};

const EYE: [f32; 3] = [0.0, 0.0, 20.0];
const RIGHT: [f32; 3] = [1.0, 0.0, 0.0];
const UP: [f32; 3] = [0.0, 1.0, 0.0];

fn shader_hash(x: u32, y: u32) -> u32 {
    let mut h = x.wrapping_mul(2_376_512_323).wrapping_add(y.wrapping_mul(3_625_334_849));
    h = (h ^ (h >> 15)).wrapping_mul(739_982_445);
    h = (h ^ (h >> 12)).wrapping_mul(695_872_825);
    h ^ (h >> 15)
}

fn shader_random(h: u32, salt: u32) -> f64 {
    let mut x = h ^ salt.wrapping_mul(2_654_435_769);
    x = (x ^ (x >> 16)).wrapping_mul(2_146_121_005);
    x = (x ^ (x >> 15)).wrapping_mul(2_221_713_035);
    f64::from((x ^ (x >> 16)) & 16_777_215) / 16_777_216.0
}

fn length3(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn assert_near(a: [f32; 3], b: [f64; 3], accuracy: f64, note: &str) {
    for axis in 0..3 {
        assert!(
            (f64::from(a[axis]) - b[axis]).abs() <= accuracy,
            "{note} axis={axis} actual={} expected={}",
            a[axis],
            b[axis]
        );
    }
}

fn frame(time: f64) -> Frame {
    Frame {
        time,
        eye: EYE,
        right: RIGHT,
        up: UP,
        ..Frame::default()
    }
}

fn cards_for(batch: &Batch<'_>, index: usize) -> Result<Vec<Card>, Error> {
    let mut found = Vec::new();
    batch.step_range(index..index + 1, &mut found)?;
    Ok(found)
}

#[test]
fn places_sizes_colors_and_lives_follow_the_shader_formulas() -> Result<(), Error> {
    let spec = Spec {
        count: 200,
        seed: 7,
        area: [4.0, 6.0, 8.0],
        velocity_low: [-1.0, -2.0, -3.0],
        velocity_high: [1.0, 2.0, 3.0],
        gravity: [0.0, -2.0, 1.0],
        life: [1.0, 3.0],
        cycle: [2.0, 5.0],
        size: [0.4, 0.1],
        color_start: 0xff00_00ff,
        color_end: 0xffff_0000,
        ..Spec::default()
    };
    let systems = [System::prepare(&spec, [1.0, 2.0, 3.0], [0.0; 3], None)?];
    for time in [0.0, 0.7, 12.3] {
        let f = frame(time);
        let batch = Batch::new(&systems, &f, None)?;
        let mut living = 0;
        for index in 0..200 {
            let h = shader_hash(index as u32, 7);
            let r: [f64; 10] = std::array::from_fn(|k| shader_random(h, (k + 1) as u32));
            let life = 1.0 + 2.0 * r[0];
            let cycle = life.max(2.0 + 3.0 * r[1]);
            let turns = time / cycle + r[2];
            let age = (turns - turns.floor()) * cycle;
            let found = cards_for(&batch, index)?;
            if (age - life).abs() <= 1e-3 || age <= 1e-3 {
                continue;
            }
            assert_eq!(found.len(), usize::from(age < life));
            let Some(card) = found.first() else {
                continue;
            };
            living += 1;
            let start = [
                1.0 + (r[3] - 0.5) * 4.0,
                2.0 + (r[4] - 0.5) * 6.0,
                3.0 + (r[5] - 0.5) * 8.0,
            ];
            let velocity = [-1.0 + 2.0 * r[6], -2.0 + 4.0 * r[7], -3.0 + 6.0 * r[8]];
            let gravity = [0.0, -2.0, 1.0];
            let expected = std::array::from_fn(|i| {
                start[i] + velocity[i] * age + gravity[i] * (age * age / 2.0)
            });
            assert_near(card.centre, expected, 2e-3, &format!("{index} at {time}"));
            let expected_size = 0.4 - 0.3 * age / life;
            assert!((f64::from(length3(card.across)) - expected_size).abs() <= 1e-3);
            assert!((f64::from(length3(card.along)) - expected_size).abs() <= 1e-3);
            assert_near(card.color, [1.0 - age / life, 0.0, age / life], 1e-3, "color");
            assert_eq!(card.code, 42);
        }
        assert!(living > 50);
    }
    Ok(())
}

#[test]
fn drag_wander_and_wind_follow_the_shader_formulas() -> Result<(), Error> {
    let spec = Spec {
        count: 40,
        area: [1.0; 3],
        velocity_low: [3.0, 0.0, 0.0],
        velocity_high: [3.0, 0.0, 0.0],
        gravity: [0.0, -4.0, 0.0],
        drag: 0.5,
        wander: 0.7,
        wind: 2.0,
        life: [6.0; 2],
        ..Spec::default()
    };
    let time = 2.5;
    let systems = [System::prepare(&spec, [0.0; 3], [0.0, 0.0, 1.5], None)?];
    let f = frame(time);
    let batch = Batch::new(&systems, &f, None)?;
    for index in 0..40 {
        let h = shader_hash(index as u32, 1);
        let r: [f64; 10] = std::array::from_fn(|k| shader_random(h, (k + 1) as u32));
        let turns = time / 6.0 + r[2];
        let age = (turns - turns.floor()) * 6.0;
        let phase = r[9] * 6.2831;
        let start = [r[3] - 0.5, r[4] - 0.5, r[5] - 0.5];
        let velocity = [3.0, 0.0, 3.0];
        let pull = [0.0, -8.0, 0.0];
        let sway = [
            (age * 1.7 + phase).sin() * 0.7,
            (age * 1.3 + phase * 1.9).sin() * 0.6 * 0.7,
            (age * 1.1 + phase * 2.7).sin() * 0.7,
        ];
        if age <= 1e-2 || age >= 5.99 {
            continue;
        }
        let reach = (1.0 - (-0.5 * age).exp()) / 0.5;
        let expected = std::array::from_fn(|i| {
            start[i] + pull[i] * age + (velocity[i] - pull[i]) * reach + sway[i]
        });
        let found = cards_for(&batch, index)?;
        assert_near(found[0].centre, expected, 3e-3, &format!("{index}"));
    }
    Ok(())
}

#[test]
fn clouds_around_the_camera_wrap_with_it() -> Result<(), Error> {
    let spec = Spec {
        count: 100,
        follow_camera: true,
        area: [10.0, 4.0, 6.0],
        velocity_low: [5.0, 0.0, -3.0],
        velocity_high: [5.0, 0.0, -3.0],
        life: [4.0; 2],
        ..Spec::default()
    };
    let near_systems = [System::prepare(&spec, [0.0; 3], [0.0; 3], None)?];
    let far_systems = [System::prepare(&spec, [25.0, 0.0, -40.0], [0.0; 3], None)?];
    let f = frame(3.0);
    let near_batch = Batch::new(&near_systems, &f, None)?;
    let far_batch = Batch::new(&far_systems, &f, None)?;
    for index in 0..100 {
        let near = cards_for(&near_batch, index)?[0].centre;
        let far = cards_for(&far_batch, index)?[0].centre;
        assert!(near[0].abs() <= 5.001);
        assert!(near[2].abs() <= 5.001);
        for moved in [(far[0] - near[0]) / 10.0, (far[2] - near[2]) / 10.0] {
            assert!((moved - moved.round()).abs() <= 1e-3);
        }
    }
    Ok(())
}

#[test]
fn the_clock_stays_continuous_when_it_wraps() -> Result<(), Error> {
    let spec = Spec {
        count: 60,
        velocity_low: [0.0, -1.0, 0.0],
        velocity_high: [0.0, -1.0, 0.0],
        life: [2.0, 3.0],
        cycle: [3.0, 4.0],
        ..Spec::default()
    };
    let systems = [System::prepare(&spec, [0.0; 3], [0.0; 3], None)?];
    let f_before = frame(4095.999);
    let f_after = frame(4096.001);
    let before = Batch::new(&systems, &f_before, None)?;
    let after = Batch::new(&systems, &f_after, None)?;
    let mut compared = 0;
    for index in 0..60 {
        let a = cards_for(&before, index)?;
        let b = cards_for(&after, index)?;
        let (Some(a), Some(b)) = (a.first(), b.first()) else {
            continue;
        };
        if before.state(index)?.age >= after.state(index)?.age {
            continue;
        }
        compared += 1;
        assert!((a.centre[1] - b.centre[1]).abs() <= 0.01);
    }
    assert!(compared > 20);
    Ok(())
}

#[test]
fn streaks_point_along_their_motion_and_shorten_far_away() -> Result<(), Error> {
    let spec = Spec {
        count: 30,
        area: [1.0; 3],
        velocity_low: [0.0, -10.0, 0.0],
        velocity_high: [0.0, -10.0, 0.0],
        life: [1.0; 2],
        size: [0.1; 2],
        stretch: 0.05,
        far_fade: 1.0,
        ..Spec::default()
    };
    let systems = [System::prepare(&spec, [0.0; 3], [0.0; 3], None)?];
    let f = frame(0.4);
    let batch = Batch::new(&systems, &f, None)?;
    for index in 0..30 {
        let found = cards_for(&batch, index)?;
        let card = found.first().ok_or(Error::InvalidData)?;
        let diff = std::array::from_fn(|i| EYE[i] - card.centre[i]);
        let distance = length3(diff);
        let far = ((distance - 3.0) / 25.0).clamp(0.0, 1.0);
        assert!((card.along[1] - -(0.1 + 0.5 * (1.0 - 0.6 * far))).abs() <= 1e-3);
        assert!((length3(card.across) - 0.1).abs() <= 1e-4);
        assert!((card.color[0] - (1.0 - 0.65 * far)).abs() <= 1e-3);
        assert!(card.is_narrow);
    }
    Ok(())
}

#[test]
fn drops_land_on_the_ground_bounce_and_splash() -> Result<(), Error> {
    let grid = Grid::centered([0.0; 2], 0.5)?;
    let heights = [0.0; HEIGHT_COUNT];
    let spec = Spec {
        count: 200,
        area: [4.0, 0.1, 4.0],
        velocity_low: [0.0, -2.0, 0.0],
        velocity_high: [0.0, -2.0, 0.0],
        life: [3.0; 2],
        collide: true,
        splash_glyphs: b".",
        splash_count: 2,
        splash_size: 0.2,
        splash_life: 0.5,
        ..Spec::default()
    };
    let systems = [System::prepare(&spec, [0.0, 2.0, 0.0], [0.0; 3], Some(grid))?];
    let f = frame(5.0);
    let batch = Batch::new(&systems, &f, Some(&heights))?;
    let mut falling = 0;
    let mut splashing = 0;
    let mut gone = 0;
    let mut first_centres = Vec::with_capacity(200);
    for index in 0..200 {
        let drop = batch.state(index)?;
        let landing = drop.landing.ok_or(Error::InvalidData)?;
        let found = cards_for(&batch, index)?;
        first_centres.push(found.iter().map(|c| c.centre).collect::<Vec<_>>());
        let since = drop.age - landing;
        assert!((landing - drop.start[1] / 2.0).abs() <= 0.004);
        if since.abs() <= 1e-3 || (since - 0.5).abs() <= 1e-3 {
            continue;
        }
        if since < 0.0 {
            falling += 1;
            let codes: Vec<u8> = found.iter().map(|c| c.code).collect();
            assert_eq!(codes, [42]);
            assert!(found[0].centre[1] > 0.0);
        } else if since < 0.5 {
            splashing += 1;
            let codes: Vec<u8> = found.iter().map(|c| c.code).collect();
            assert_eq!(codes, [46, 46]);
            assert!((found[0].centre[1] - (0.02 + since / 0.5 * 0.04)).abs() <= 1e-3);
            assert!((length3(found[0].across) - 0.2 * (0.6 + 0.6 * since / 0.5)).abs() <= 1e-3);
            assert!((found[0].color[0] - (1.0 - since / 0.5 * 0.6)).abs() <= 1e-3);
        } else {
            gone += 1;
            assert!(found.is_empty());
        }
    }
    assert!(falling.min(splashing).min(gone) > 5);
    let repeat_systems = [System::prepare(&spec, [0.0, 2.0, 0.0], [0.0; 3], Some(grid))?];
    let repeat_batch = Batch::new(&repeat_systems, &f, Some(&heights))?;
    let second_centres: Vec<Vec<[f32; 3]>> = (0..200)
        .map(|index| {
            Ok(cards_for(&repeat_batch, index)?
                .into_iter()
                .map(|c| c.centre)
                .collect())
        })
        .collect::<Result<_, Error>>()?;
    assert_eq!(first_centres, second_centres);

    let bouncy = Spec {
        splash_glyphs: b"",
        splash_count: 0,
        bounce: 0.8,
        ..spec
    };
    let hop_systems = [System::prepare(&bouncy, [0.0, 2.0, 0.0], [0.0; 3], Some(grid))?];
    let hopping = Batch::new(&hop_systems, &f, Some(&heights))?;
    let mut hops = 0;
    for index in 0..200 {
        let drop = hopping.state(index)?;
        let since = drop.age - drop.landing.unwrap_or(0.0);
        if since <= 1e-3 || since >= 0.349 {
            continue;
        }
        hops += 1;
        let found = cards_for(&hopping, index)?;
        let expected_y = 0.4 * (3.14159 * since / 0.35).sin();
        assert!((found[0].centre[1] - expected_y).abs() <= 0.006);
    }
    assert!(hops > 5);
    Ok(())
}
