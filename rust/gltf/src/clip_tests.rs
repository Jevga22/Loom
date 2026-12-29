use super::checks::{assert_limited, floats, model, read};
use super::robot;
use super::testing::{Writer, payload, standard};

const GROWN: [f32; 6] = [1., 1., 1., 2., 2., 2.];

struct Channel<'a> {
    times: usize,
    values: usize,
    mode: &'a str,
    node: usize,
    path: &'a str,
}

fn animate(w: &mut Writer, name: &str, channels: &[Channel<'_>]) {
    let mut samplers = Vec::new();
    let mut targets = Vec::new();
    for (i, c) in channels.iter().enumerate() {
        samplers.push(format!(
            r#"{{"input":{},"output":{},"interpolation":"{}"}}"#,
            c.times, c.values, c.mode
        ));
        targets.push(format!(
            r#"{{"sampler":{i},"target":{{"node":{},"path":"{}"}}}}"#,
            c.node, c.path
        ));
    }
    w.animations.push(format!(
        r#"{{"name":"{name}","samplers":[{}],"channels":[{}]}}"#,
        samplers.join(","),
        targets.join(",")
    ));
}

fn moved(times: usize, values: usize, mode: &str) -> Channel<'_> {
    Channel {
        times,
        values,
        mode,
        node: 0,
        path: "translation",
    }
}

fn scaled(times: usize, values: usize, mode: &str) -> Channel<'_> {
    Channel {
        path: "scale",
        ..moved(times, values, mode)
    }
}

fn close(a: f32, b: f32, accuracy: f32) -> bool {
    (a - b).abs() <= accuracy
}

#[test]
fn a_cubic_spline_between_two_keys_keeps_its_easing() {
    let mut w = Writer::triangle(true);
    let input = w.bounded(&[0., 2.], "SCALAR");
    let mut eased = [0.; 18];
    eased[12] = 10.;
    let straight = [
        0., 0., 0., 1., 1., 1., 1., 1., 1., 1., 1., 1., 3., 3., 3., 0., 0., 0.,
    ];
    let eased = w.floats(&eased, "VEC3");
    let straight = w.floats(&straight, "VEC3");
    animate(&mut w, "a", &[moved(input, eased, "CUBICSPLINE")]);
    animate(&mut w, "b", &[scaled(input, straight, "CUBICSPLINE")]);
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    let track = &model.clips()[0].tracks[0];
    let times = floats(track.times);
    let moves = floats(track.translations);
    for step in 0..=16u8 {
        let time = f32::from(step) / 8.;
        let upper = times.iter().position(|&t| t >= time).unwrap();
        let lower = upper.saturating_sub(1);
        let span = times[upper] - times[lower];
        let share = if span > 0. {
            (time - times[lower]) / span
        } else {
            0.
        };
        let found = moves[lower * 3] + (moves[upper * 3] - moves[lower * 3]) * share;
        let u = time / 2.;
        assert!(close(found, 10. * u * u * (3. - 2. * u), 0.11), "{time}");
    }
    assert_eq!(floats(model.clips()[1].tracks[0].times), [0., 1., 2.]);
}

#[test]
fn shared_samples_keep_joint_paths_and_key_limits() {
    let mut w = Writer::triangle(true);
    w.nodes = vec![r#"{"mesh":0}"#.into(); 3];
    w.scene_nodes = vec![0, 1, 2];
    let input = w.floats(&[0., 1.], "SCALAR");
    let output = w.floats(&GROWN, "VEC3");
    w.animations = vec![format!(
        r#"{{"samplers":[{{"input":{input},"output":{output}}}],"channels":[{{"sampler":0,"target":{{"node":0,"path":"translation"}}}},{{"sampler":0,"target":{{"node":1,"path":"scale"}}}},{{"sampler":0,"target":{{"node":2,"path":"translation"}}}}]}}"#
    )];
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    let values: Vec<_> = model.clips()[0]
        .tracks
        .iter()
        .map(|t| {
            assert_eq!(floats(t.times), [0., 1.]);
            (t.joint, floats(t.translations), floats(t.scales))
        })
        .collect();
    let grown = GROWN.to_vec();
    assert_eq!(
        values,
        [
            (0, grown.clone(), vec![]),
            (1, vec![], grown.clone()),
            (2, grown, vec![])
        ]
    );
    let mut options = standard();
    options.limits.total_keys = 5;
    assert_limited(&w.glb(), options, "more than 5 keyframes");
}

#[test]
fn a_step_at_a_late_time_keeps_its_hold_key() {
    let mut w = Writer::triangle(true);
    let input = w.bounded(&[0., 3000.], "SCALAR");
    let held = w.floats(&[0., 0., 0., 1., 0., 0.], "VEC3");
    animate(&mut w, "a", &[moved(input, held, "STEP")]);
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    let track = &model.clips()[0].tracks[0];
    assert_eq!(floats(track.times), [0., 3000f32.next_down(), 3000.]);
    assert_eq!(
        floats(track.translations),
        [0., 0., 0., 0., 0., 0., 1., 0., 0.]
    );
}

#[test]
fn a_step_right_after_a_linear_key_keeps_its_value() {
    let key = 31f32 / 30.;
    let step = key.next_up();
    let mut w = Writer::triangle(true);
    let moves = w.floats(&[0., key, 3.], "SCALAR");
    let steps = w.floats(&[0., step], "SCALAR");
    let line = w.floats(&[0., 0., 0., 1., 0., 0., 2., 0., 0.], "VEC3");
    let held = w.floats(&[1., 1., 1., 3., 3., 3.], "VEC3");
    animate(
        &mut w,
        "a",
        &[moved(moves, line, "LINEAR"), scaled(steps, held, "STEP")],
    );
    let mut options = standard();
    options.limits.total_keys = 4;
    let bytes = read(&w.glb(), options).unwrap();
    let model = model(&bytes);
    let track = &model.clips()[0].tracks[0];
    assert_eq!(floats(track.times), [0., step - 1e-4, step, 3.]);
    assert_eq!(
        floats(track.scales),
        [1., 1., 1., 1., 1., 1., 3., 3., 3., 3., 3., 3.]
    );
    assert!(close(floats(track.translations)[6], 1., 1e-6));
}

#[test]
fn a_capped_track_skips_source_keys() {
    let mut w = Writer::triangle(true);
    let seconds: Vec<f32> = (0..=12u8).map(f32::from).collect();
    let line: Vec<f32> = seconds.iter().flat_map(|&t| [t, 0., 0.]).collect();
    let input = w.floats(&seconds, "SCALAR");
    let steps = w.floats(&[2., 6., 10.], "SCALAR");
    let line = w.floats(&line, "VEC3");
    let held = w.floats(&[1., 1., 1., 2., 2., 2., 3., 3., 3.], "VEC3");
    animate(
        &mut w,
        "a",
        &[moved(input, line, "LINEAR"), scaled(steps, held, "STEP")],
    );
    let mut options = standard();
    options.limits.keys_per_track = 4;
    let bytes = read(&w.glb(), options).unwrap();
    let model = model(&bytes);
    let track = &model.clips()[0].tracks[0];
    assert_eq!(floats(track.times), [0., 4., 8., 12.]);
    assert_eq!(
        floats(track.translations),
        [0., 0., 0., 4., 0., 0., 8., 0., 0., 12., 0., 0.]
    );
    assert_eq!(
        floats(track.scales),
        [1., 1., 1., 1., 1., 1., 2., 2., 2., 3., 3., 3.]
    );
}

#[test]
fn step_and_cubic_clips_of_the_robot_are_resampled() {
    let bytes = payload(&robot(true)).unwrap();
    let model = model(&bytes);
    let track = |name: &str| {
        let clip = model.clips().iter().find(|c| c.name == name).unwrap();
        &clip.tracks[0]
    };
    assert_eq!(track("dance").times.len(), 9 + 8);
    let wave = track("wave");
    assert_eq!(wave.times.len(), 9);
    let length = floats(wave.rotations)[4..8]
        .iter()
        .map(|v| v * v)
        .sum::<f32>();
    assert!(close(length.sqrt(), 1., 1e-4));
}

#[test]
fn tracks_on_one_clock_keep_their_own_keys() {
    let mut w = Writer::triangle(false);
    w.nodes = vec![r#"{"mesh":0}"#.into(); 5];
    w.scene_nodes = (0..5).collect();
    let clock = w.floats(&[0., 1., 2.], "SCALAR");
    let late = w.floats(&[0.5, 1., 2.], "SCALAR");
    let line = [1., 0., 0., 2., 0., 0., 3., 0., 0.];
    let curve: Vec<f32> = line
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|key| [[0.; 3], *key, [0.; 3]].concat())
        .collect();
    let line = w.floats(&line, "VEC3");
    let curve = w.floats(&curve, "VEC3");
    let channels = [
        moved(clock, line, "LINEAR"),
        moved(clock, line, "STEP"),
        moved(clock, curve, "CUBICSPLINE"),
        moved(late, line, "LINEAR"),
        scaled(clock, line, "LINEAR"),
    ];
    let channels: Vec<_> = channels
        .into_iter()
        .enumerate()
        .map(|(node, c)| Channel { node, ..c })
        .collect();
    animate(&mut w, "a", &channels);
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    let tracks = &model.clips()[0].tracks;
    let times = |i: usize| floats(tracks[i].times);
    assert_eq!(
        tracks.iter().map(|t| t.joint).collect::<Vec<_>>(),
        [0, 1, 2, 3, 4]
    );
    assert_eq!(times(0), [0., 1., 2.]);
    assert_eq!(times(1), [0., 1. - 1e-4, 1., 2. - 1e-4, 2.]);
    assert_eq!(
        floats(tracks[1].translations),
        [1., 0., 0., 1., 0., 0., 2., 0., 0., 2., 0., 0., 3., 0., 0.]
    );
    assert!(times(2).len() > 5);
    assert_eq!(times(3), [0.5, 1., 2.]);
    assert_eq!(times(4), times(0));
    assert_eq!(floats(tracks[4].scales), floats(tracks[0].translations));
}

#[test]
fn long_clip_names_that_repeat_stay_distinct_in_any_script() {
    for (letter, limit) in [
        ("a", 128),
        ("é", 128),
        ("Я", 256),
        ("動", 128),
        ("🙂", 128),
        ("e\u{301}", 128),
    ] {
        let mut w = Writer::triangle(true);
        let input = w.floats(&[0., 1.], "SCALAR");
        let output = w.floats(&GROWN, "VEC3");
        for _ in 0..12 {
            let name = letter.repeat(limit);
            animate(&mut w, &name, &[moved(input, output, "LINEAR")]);
        }
        let mut options = standard();
        options.limits.name_bytes = limit;
        let bytes = read(&w.glb(), options).unwrap();
        let model = model(&bytes);
        let names: Vec<_> = model.clips().iter().map(|c| c.name).collect();
        let distinct: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(distinct.len(), 12, "{letter}");
        assert!(names.iter().all(|n| n.len() <= limit), "{letter}");
        assert!(names[11].ends_with("_12"), "{}", names[11]);
    }
}
