#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_scene_2d::*;

fn close(x: f32, y: f32, err: f32) {
    assert!((x - y).abs() <= err, "{x} != {y}")
}
fn sequence(values: &[f32]) -> impl FnMut() -> f32 + '_ {
    let mut v = values.iter().cycle();
    move || v.next().copied().unwrap_or_default()
}
fn spawn(p: &mut Particles, count: usize, limit: usize, color: u32, random: f32, base: [f32; 4]) {
    p.spawn(count, limit, &[color], &mut || random, |i, _| {
        [base[0] + i as f32, base[1], base[2], base[3]]
    });
}
#[test]
fn testSpawnHonorsTheLimitAndCountsRandomCalls() {
    let mut p = Particles::default();
    let calls = std::cell::Cell::new(0);
    let mut r = || {
        calls.set(calls.get() + 1);
        0.25
    };
    assert!(p.items().is_empty());
    p.spawn(3, 5, &[0xff0000], &mut r, |i, _| {
        [i as f32 * 10., i as f32 * 20., i as f32, -(i as f32)]
    });
    assert_eq!((p.items().len(), calls.get()), (3, 24));
    p.spawn(4, 5, &[0xff00], &mut r, |i, _| {
        [100. + i as f32, 200., 1., 2.]
    });
    assert_eq!((p.items().len(), calls.get()), (5, 40));
    p.spawn(2, 5, &[255], &mut r, |_, _| [9.; 4]);
    assert_eq!((p.items().len(), calls.get()), (5, 40));
    assert_eq!(
        [0, 2, 3, 4].map(|i| p.items()[i].p[0]),
        [0., 20., 100., 101.]
    );
    p.spawn(0, 5, &[], &mut r, |_, _| [1.; 4]);
    assert_eq!((p.items().len(), calls.get()), (5, 40));
}
#[test]
fn testSpawnUsesTheDefaultOrProvidedPalette() {
    let mut p = Particles::default();
    p.spawn(1, 2, &[], &mut || 0., |_, _| [0.; 4]);
    assert_eq!(p.items()[0].color(), 0xff303bff);
    p.spawn(
        1,
        2,
        &[0x112233, 0x445566],
        &mut sequence(&[0., 0., 0., 0., 0., 0., 0., 0.75]),
        |_, _| [0.; 4],
    );
    assert_eq!(p.items()[1].color(), 0xff665544);
}
#[test]
fn testSpawnDerivesTheInitialInstanceFromRandomValues() {
    let mut p = Particles::default();
    p.spawn(
        1,
        1,
        &[],
        &mut sequence(&[0., 0.5, 0., 0., 0., 0.75, 0.5, 0.75]),
        |_, _| [12., 34., 5., -6.],
    );
    let z = p.items()[0];
    let s = z.sample();
    assert_eq!(s.p, [12., 34.]);
    for (x, y) in [
        (z.life, 2.4),
        (z.max_life, 2.4),
        (z.spin, 0.),
        (z.flip_speed, 6.),
        (z.half[0], 3.6),
        (z.half[1], 3.),
    ] {
        close(x, y, 1e-5)
    }
    for (x, y) in s.axes.into_iter().zip([3.6, 0., 0., 3.]) {
        close(x, y, 1e-5)
    }
    assert_eq!(s.shape, 1);
    assert_eq!(z.color(), 0xff552dff);
}
#[test]
fn testSpawnChoosesShapeAndAspectFromKind() {
    for (k, shape, w, h) in [(0.25, 0, 3.6, 6.), (0.5, 0, 2.1, 6.), (0.75, 1, 3.6, 3.)] {
        let mut p = Particles::default();
        p.spawn(
            1,
            1,
            &[],
            &mut sequence(&[0., 0., 0., 0., 0., k, 0.5, 0.]),
            |_, _| [0.; 4],
        );
        let z = p.items()[0];
        let t = z.sample();
        assert_eq!(t.shape, shape);
        close(t.axes[0], w, 1e-5);
        close(t.axes[3], h, 1e-5);
        assert_eq!(z.color(), 0xff303bff);
    }
}
#[test]
fn testStepUpdatesPositionVelocityPhaseAndTransform() {
    let mut p = Particles::default();
    spawn(&mut p, 1, 1, 0xff0000, 0., [10., 20., 3., -4.]);
    let dt = 0.1;
    p.step(dt, [0., 10.], None);
    let z = p.items()[0];
    let t = z.sample();
    let phase = 6. * dt;
    let damp = 1. / (1. + 2.6 * dt);
    let vx = 3. * damp + (phase * 0.5).sin() * 120. * dt;
    let vy = (-4. + 10. * dt) * damp;
    let a = -8. * dt;
    for (x, y) in [
        (z.v[0], vx),
        (z.v[1], vy),
        (z.angle, a),
        (z.phase, phase),
        (z.life, 2.4 - dt),
        (t.p[0], 10. + vx * dt),
        (t.p[1], 20. + vy * dt),
    ] {
        close(x, y, 1e-4)
    }
    for (x, y) in t.axes.into_iter().zip([
        a.cos() * 2.4,
        a.sin() * 2.4,
        -a.sin() * 4. * phase.cos(),
        a.cos() * 4. * phase.cos(),
    ]) {
        close(x, y, 1e-4)
    }
}
#[test]
fn testStepBouncesAtTheFloorAndDampensMotion() {
    let mut p = Particles::default();
    spawn(&mut p, 1, 1, 0xff0000, 0., [10., 99., 100., 50.]);
    let dt = 0.1;
    p.step(dt, [0.; 2], Some(100.));
    let z = p.items()[0];
    let phase = 6. * dt;
    let damp = 1. / (1. + 2.6 * dt);
    let vx = 100. * damp + (phase * 0.5).sin() * 120. * dt;
    let vy = 50. * damp;
    close(z.p[0], 10. + vx * dt, 1e-4);
    close(z.p[1], 96., 1e-5);
    for (x, y) in [
        (z.v[0], vx * 0.5),
        (z.v[1], -vy.abs() * 0.15),
        (z.spin, -4.),
        (z.flip_speed, 3.6),
        (z.angle, -0.8),
        (z.phase, phase),
    ] {
        close(x, y, 1e-4)
    }
}
#[test]
fn testFadeAndLifetimeRemoveParticlesBySwappingTheLastSlot() {
    let mut p = Particles::default();
    spawn(&mut p, 1, 4, 0xff0000, 0., [10., 20., 0., 0.]);
    spawn(&mut p, 1, 4, 255, 0.5, [200., 30., 0., 0.]);
    assert_eq!(p.items().len(), 2);
    assert_eq!(p.items()[0].color(), 0xff0000ff);
    assert_eq!(p.items()[1].color(), 0xffff0000);
    p.step(2.1, [0.; 2], None);
    assert_eq!(p.items().len(), 2);
    let [r, g, b, a] = p.items()[0].color().to_le_bytes();
    assert!((126..=128).contains(&a) && r.abs_diff(a) <= 1);
    assert_eq!([g, b], [0, 0]);
    assert_eq!(p.items()[1].color(), 0xffff0000);
    p.step(0.4, [0.; 2], None);
    assert_eq!(p.items().len(), 1);
    let z = p.items()[0];
    assert_eq!(z.color(), 0xffff0000);
    assert_eq!(z.shape, 0);
    assert_ne!(z.p[0], 200.);
    close(z.life, 0.7, 1e-4);
}
#[test]
fn testClearRemovesParticlesAndAllowsSpawnToReuseSlots() {
    let mut p = Particles::default();
    spawn(&mut p, 3, 4, 0xff0000, 0.5, [0.; 4]);
    assert_eq!(p.items().len(), 3);
    p.clear();
    assert!(p.items().is_empty());
    spawn(&mut p, 1, 4, 255, 0.5, [42., 43., 0., 0.]);
    assert_eq!(p.items().len(), 1);
    assert_eq!(p.items()[0].p, [42., 43.]);
    assert_eq!(p.items()[0].color(), 0xffff0000);
}
#[test]
fn testParticleGrowthPreservesEarlierSlotsAndHonorsTheLimit() {
    let mut p = Particles::default();
    spawn(&mut p, 64, 128, 0xff0000, 0.1, [0., 7., 1., 2.]);
    spawn(&mut p, 1, 128, 255, 0.5, [70., 8., 3., 4.]);
    assert_eq!(p.capacity(), 128);
    for i in 0..4 {
        if i == 1 || i == 3 {
            p.step(1. / 60., [0.; 2], None)
        }
        if i == 2 {
            spawn(&mut p, 127, 128, 0xff0000, 0.1, [0., 7., 1., 2.]);
            assert_eq!(p.items()[65].color(), 0xff0000ff);
        }
        assert_eq!(p.items().len(), if i < 2 { 65 } else { 128 });
        assert_eq!(p.items()[0].color(), 0xff0000ff);
        assert_eq!(p.items()[64].color(), 0xffff0000);
    }
}
#[test]
fn testGrowthPreservesLiveParticleStateAcrossRepeatedGrowth() {
    let mut p = Particles::default();
    spawn(&mut p, 64, 300, 0xff0000, 0.1, [0., 7., 1., 2.]);
    assert_eq!(p.capacity(), 64);
    spawn(&mut p, 1, 300, 255, 0.5, [70., 8., 3., 4.]);
    assert_eq!((p.capacity(), p.items().len()), (128, 65));
    for (i, z) in p.items()[..64].iter().enumerate() {
        assert_eq!(z.p, [i as f32, 7.]);
        assert_eq!(z.v, [1., 2.]);
        assert_eq!(z.color(), 0xff0000ff);
        assert_eq!(z.shape, 0);
        for (x, y) in [
            (z.life, 2.56),
            (z.max_life, 2.56),
            (z.angle, 0.1 * 2. * f32::from_bits(0x40490fda)),
            (z.phase, z.angle),
            (z.spin, -6.4),
            (z.flip_speed, 7.),
            (z.half[0], 2.64),
            (z.half[1], 4.4),
        ] {
            close(x, y, 1e-5)
        }
    }
    let z = p.items()[64];
    assert_eq!(z.p, [70., 8.]);
    assert_eq!(z.v, [3., 4.]);
    assert_eq!(z.color(), 0xffff0000);
    for (x, y) in [
        (z.life, 3.2),
        (z.max_life, 3.2),
        (z.half[0], 2.1),
        (z.half[1], 6.),
    ] {
        close(x, y, 1e-5)
    }
    p.step(0.1, [0.; 2], None);
    let saved = p.items().to_vec();
    assert_eq!(saved.len(), 65);
    close(saved[0].life, 2.46, 1e-5);
    close(saved[64].life, 3.1, 1e-5);
    spawn(&mut p, 64, 300, 0xff00, 0.25, [100., 9., 5., 6.]);
    assert_eq!((p.capacity(), p.items().len()), (256, 129));
    assert_eq!(saved[..], p.items()[..65]);
    assert_eq!(p.items()[65].p, [100., 9.]);
    assert_eq!(p.items()[65].color(), 0xff00ff00);
    close(p.items()[65].life, 2.8, 1e-5);
    p.step(0.1, [0.; 2], None);
    assert_eq!(p.items().len(), 129);
    for (i, life) in [(0, saved[0].life), (64, saved[64].life), (65, 2.8)] {
        close(p.items()[i].life, life - 0.1, 1e-5)
    }
}
#[test]
fn testGrowthPreservesNormalExpiryAndSwapRemoval() {
    let mut p = Particles::default();
    spawn(&mut p, 64, 128, 0xff0000, 0., [0.; 4]);
    spawn(&mut p, 1, 128, 255, 0.5, [64., 0., 0., 0.]);
    assert_eq!(p.capacity(), 128);
    for (dt, a, b) in [(0., 2.4, 3.2), (2., 0.4, 1.2)] {
        p.step(dt, [0.; 2], None);
        assert_eq!(p.items().len(), 65);
        close(p.items()[0].life, a, 1e-5);
        close(p.items()[64].life, b, 1e-5);
    }
    p.step(0.5, [0.; 2], None);
    assert_eq!(p.items().len(), 1);
    assert_eq!(p.items()[0].color(), 0xffff0000);
    close(p.items()[0].life, 0.7, 1e-5);
}

#[test]
fn seeded_emissions_share_the_simulation_and_the_next_random_draw() {
    let mut rng = 1;
    let mut seeded = rng;
    let mut live = Particles::default();
    let mut replay = Particles::default();
    let palette = [0x00ff12, 0xff3400, 0x770055];
    let mut n = 0;
    for blast in [false, true] {
        let start = |draw: &mut dyn FnMut() -> f32| {
            let mut next = || draw();
            if blast {
                burst(375., 120., 900., &mut next)
            } else {
                confetti(375., &mut next)
            }
        };
        let mut draw = || particle_random(&mut rng);
        let seeds: Vec<(_, [f32; 8])> = (0..37)
            .map(|_| (start(&mut draw), std::array::from_fn(|_| draw())))
            .collect();
        live.spawn(37, 300, &palette, &mut || particle_random(&mut seeded), |_, draw| start(draw));
        assert_eq!(seeded, rng);
        let mut draws = seeds.iter().flat_map(|s| s.1);
        replay.spawn(37, 300, &palette, &mut || draws.next().unwrap(), |i, _| seeds[i].0);
        assert!(draws.next().is_none());
        n += 37;
        assert_eq!(live.items().len(), n);
        assert_eq!(replay.items().len(), n);
    }
    for _ in 0..144 {
        for batch in [&mut live, &mut replay] {
            batch.step(1. / 60., [2., 980.], Some(250.));
            assert_eq!(batch.items().len(), n);
        }
        for (piece, other) in live.items().iter().zip(replay.items()) {
            assert_eq!(piece.sample(), other.sample());
            assert_eq!(piece.sample().color(), other.color());
        }
    }
    live.clear();
    assert!(live.items().is_empty());
}

#[test]
fn particle_limits_follow_trust_and_budget() {
    for (trust, cap) in [(Trust::Untrusted, 300), (Trust::User, 2000), (Trust::App, 6000)] {
        assert_eq!(particle_limit(trust, None), cap);
        assert_eq!(particle_limit(trust, Some(300)), 300);
        assert_eq!(particle_limit(trust, Some(12)), 12);
    }
}
