use crate::border::{Number, guard, lend, lend_written, overlaps};
use loom_motion::{ContentPose, RollingDigit, TimingCurve};
use std::cell::RefCell;

#[derive(Clone, Copy)]
#[repr(C)]
struct Range {
    start: isize,
    end: isize,
}

impl Number for Range {}

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Digit {
    byte: usize,
    unit: usize,
    value: isize,
    steps: isize,
}

impl Number for Digit {}

#[derive(Default)]
#[repr(C)]
struct Visible {
    first: usize,
    last: usize,
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Pose {
    offset: f64,
    scale: f64,
    opacity: f32,
}

impl Number for Pose {}

impl From<ContentPose> for Pose {
    fn from(value: ContentPose) -> Self {
        Self {
            offset: value.offset,
            scale: value.scale,
            opacity: value.opacity as f32,
        }
    }
}

fn plan(
    text: &str,
    bytes: &[Range],
    units: &[Range],
    turns: isize,
    output: &mut [Digit],
) -> Option<usize> {
    let contains = |list: &[Range], at: usize| {
        list.iter()
            .any(|r| (r.start..r.end).contains(&(at as isize)))
    };
    let mut count = 0;
    let length = RollingDigit::visit(
        text,
        |byte, unit| contains(bytes, byte) || contains(units, unit),
        turns as i64,
        |byte, unit, value, steps| {
            let Some(out) = output.get_mut(count) else {
                return false;
            };
            *out = Digit {
                byte,
                unit,
                value: isize::from(value),
                steps: steps as isize,
            };
            count += 1;
            true
        },
    )?;
    *output.get_mut(count)? = Digit {
        byte: text.len(),
        unit: length,
        ..Digit::default()
    };
    Some(count)
}

#[derive(Default, Clone, Copy)]
#[repr(C)]
struct Window {
    y: f64,
    height: f64,
    baseline: f64,
}

#[derive(Default)]
#[repr(C)]
struct Column {
    x: f64,
    width: f64,
    anchor_x: f64,
    anchor_y: f64,
}

struct Progress {
    points: [u64; 4],
    values: Box<[f64]>,
}

thread_local! {
    static RECENT: RefCell<Vec<Progress>> = const { RefCell::new(Vec::new()) };
}

fn sample(points: [f64; 4], values: &mut [f64]) {
    let curve = TimingCurve::new(points);
    let steps = (values.len() - 1) as f64;
    let draw = |values: &mut [f64]| {
        for (i, slot) in values.iter_mut().enumerate() {
            *slot = curve.value(i as f64 / steps);
        }
    };
    if values.len() > RollingDigit::samples(1.) + 1
        || (points[0] == points[1] && points[2] == points[3])
    {
        return draw(values);
    }
    let points = points.map(f64::to_bits);
    RECENT.with_borrow_mut(|recent| {
        if let Some(hit) = recent
            .iter()
            .find(|entry| entry.points == points && entry.values.len() == values.len())
        {
            values.copy_from_slice(&hit.values);
            return;
        }
        draw(values);
        if recent.len() == 4 {
            recent.remove(0);
        }
        recent.push(Progress {
            points,
            values: Box::from(values),
        });
    });
}

control_calls! {
    fn loom_roll_window(height:f64,origin:f64) -> Window = Window::default(),
        Window { y: -3., height: height + 6., baseline: origin + 3. };
    fn loom_roll_column(window:Window,pen:f64,start:f64,end:f64,cap:f64,advances:*mut f64,count:usize) -> Column = Column::default(), {
        lend_written(advances, count, |advances| {
            let advances = advances?;
            let final_advance = end - start;
            let widest = advances.iter().copied().fold(final_advance, f64::max);
            let glyph = pen + start;
            let center = glyph + final_advance / 2.;
            let x = (center - widest / 2.).floor() - 2.;
            let width = (center + widest / 2.).ceil() + 2. - x;
            for value in advances {
                *value = glyph - x + (final_advance - *value) / 2.;
            }
            Some(Column {
                x, width,
                anchor_x: (center - x) / width,
                anchor_y: (window.baseline - cap / 2.) / window.height,
            })
        }).unwrap_or_default()
    };
    fn loom_roll_digits(text:*const u8,length:usize,ranges:*const Range,bytes:usize,units:usize,turns:isize,output:*mut Digit,capacity:usize) -> usize = 0, {
        let Some(n) = bytes.checked_add(units) else { return 0 };
        if overlaps(text, length, output, capacity) || overlaps(ranges, n, output, capacity) { return 0 }
        lend(text, length, |text| lend(ranges, n, |ranges| lend_written(output, capacity, |out| {
            let ranges = if n == 0 { &[] } else { ranges? };
            let (bytes, units) = ranges.split_at(bytes);
            let text = std::str::from_utf8(text?).ok()?;
            let room = text.len().min(RollingDigit::LIMIT) + 1;
            plan(text, bytes, units, turns, out?.get_mut(..room)?)
        }))).unwrap_or_default()
    };
    fn loom_roll_visible(steps:usize,progress:f64) -> Visible = Visible::default(), {
        let (first, last) = RollingDigit::visible(steps, progress);
        Visible { first, last }
    };
    fn loom_roll_samples(duration:f64) -> usize = 2, RollingDigit::samples(duration);
    fn loom_roll_progress(a:f64,b:f64,c:f64,d:f64,values:*mut f64,count:usize) -> () = (), {
        if count < 2 { return }
        lend_written(values, count, |values| {
            if let Some(values) = values { sample([a,b,c,d], values); }
        })
    };
    fn loom_roll_pose(distance:f64,height:f64) -> Pose = Pose::default(), RollingDigit::morph(distance, height).into();
    fn loom_roll_frames(step:usize,steps:usize,height:f64,progress:*const f64,count:usize,output:*mut Pose) -> bool = false, {
        if overlaps(progress, count, output, count) { return false }
        lend(progress, count, |input| lend_written(output, count, |out| {
            let mut visible = false;
            for (&time, pose) in input?.iter().zip(out?) {
                *pose = RollingDigit::morph(step as f64 - time * steps as f64, height).into();
                visible |= pose.opacity > 0.;
            }
            Some(visible)
        })).unwrap_or(false)
    };
}

#[test]
fn roll_plan_skips_picture_and_keycap_runs_and_checks_output_room() {
    let text = "👋7$1\u{fe0f}\u{20e3}23!";
    let mut output = [Digit::default(); 3];
    let units = [Range { start: 2, end: 3 }];
    assert_eq!(plan(text, &[], &units, 2, &mut output), Some(2));
    assert_eq!(
        output.map(|d| (d.byte, d.unit, d.steps)),
        [(13, 7, 2), (14, 8, 23), (16, 10, 0)]
    );
    assert_eq!(plan(text, &[], &units, 1, &mut output), Some(2));
    assert_eq!(output[1].steps, 13);
    assert_eq!(plan(text, &[], &[], 2, &mut output), None);
    let bytes = [Range { start: 4, end: 5 }];
    assert_eq!(plan(text, &bytes, &[], 0, &mut output), Some(2));
    assert_eq!(output[1].steps, 3);
}

#[test]
fn roll_tracks_match_individual_poses_and_ignore_hidden_steps() {
    let mut progress = [0.; 5];
    let mut output = [Pose::default(); 5];
    loom_roll_progress(0., 0., 1., 1., progress.as_mut_ptr(), progress.len());
    assert_eq!(progress, [0., 0.25, 0.5, 0.75, 1.]);
    let frames = |step, out: &mut [Pose]| {
        loom_roll_frames(
            step,
            10,
            12.,
            progress.as_ptr(),
            progress.len(),
            out.as_mut_ptr(),
        )
    };
    assert!(!frames(1, &mut output));
    assert!(frames(2, &mut output));
    for (time, pose) in progress.into_iter().zip(output) {
        let single = loom_roll_pose(2. - time * 10., 12.);
        assert_eq!(
            (pose.offset, pose.scale, pose.opacity),
            (single.offset, single.scale, single.opacity)
        );
    }
    assert_eq!(loom_roll_samples(f64::INFINITY), 2);
    assert_eq!(loom_roll_samples(120.), 1200);
}

#[test]
fn roll_column_centers_every_variant_in_the_widest_slot() {
    let window = loom_roll_window(24., 13.);
    let mut widths = [4., 10., 8.];
    let c = loom_roll_column(window, 2., 4., 12., 12., widths.as_mut_ptr(), widths.len());
    assert_eq!((window.y, window.height, window.baseline), (-3., 30., 16.));
    assert_eq!(
        (c.x, c.width, c.anchor_x, c.anchor_y),
        (3., 14., 0.5, 1. / 3.)
    );
    assert_eq!(widths, [5., 2., 3.]);
}

#[test]
fn roll_progress_matches_the_curve_across_reuse_size_changes_and_eviction() {
    for i in [0, 0, 1, 2, 3, 4, 5, 0] {
        let points = [0.25, 0., 0.2 + f64::from(i) / 10., 1.];
        let curve = TimingCurve::new(points);
        for steps in [50, 60, 50, 1200] {
            let mut values = vec![0.; steps + 1];
            sample(points, &mut values);
            for (n, value) in values.into_iter().enumerate() {
                assert_eq!(value, curve.value(n as f64 / steps as f64));
            }
        }
    }
    RECENT.with_borrow(|recent| {
        assert_eq!(recent.len(), 4);
        assert!(recent.iter().all(|entry| entry.values.len() <= 121));
    });
}

#[test]
fn roll_plan_finds_only_separate_digits_with_their_bytes_and_units() {
    fn found(text: &str, bytes: &[Range]) -> Vec<[isize; 3]> {
        let mut output = vec![Digit::default(); text.len() + 1];
        let count = plan(text, bytes, &[], 0, &mut output).unwrap();
        output[..count]
            .iter()
            .map(|d| [d.value, d.byte as isize, d.unit as isize])
            .collect()
    }
    assert_eq!(found("$1,2", &[]), [[1, 1, 1], [2, 3, 3]]);
    assert_eq!(found("👋 7", &[]), [[7, 5, 3]]);
    assert_eq!(found("1\u{fe0f}\u{20e3}3", &[]), [[3, 7, 3]]);
    assert_eq!(found("45", &[Range { start: 0, end: 1 }]), [[5, 1, 1]]);
    assert!(found("٣ x", &[]).is_empty());
}

#[test]
fn roll_steps_of_later_digits_add_whole_turns() {
    let mut prefix = 0;
    let steps = [1, 2, 3].map(|value| RollingDigit::advance(&mut prefix, value, 2));
    assert_eq!(steps, [1, 12, 23]);
}

#[test]
fn roll_digits_stop_at_the_limit_inside_the_call() {
    let header = include_str!("../../../include/loom_frame_clock.h");
    let limit = format!("#define LOOM_ROLL_DIGIT_LIMIT {}", RollingDigit::LIMIT);
    assert!(header.lines().any(|line| line == limit));
    let digits = |count: usize| {
        let text = "7".repeat(count);
        let mut output = vec![Digit::default(); count + 1];
        loom_roll_digits(text.as_ptr(), count, std::ptr::null(), 0, 0, 5, output.as_mut_ptr(), output.len())
    };
    assert_eq!(digits(RollingDigit::LIMIT), RollingDigit::LIMIT);
    assert_eq!(digits(RollingDigit::LIMIT + 1), 0);
}

#[test]
fn a_long_label_needs_only_one_slot_past_the_digit_limit() {
    let mut text = "x".repeat(65_536);
    text.push_str(&"7".repeat(RollingDigit::LIMIT));
    let mut output = [Digit::default(); RollingDigit::LIMIT + 1];
    let count = loom_roll_digits(
        text.as_ptr(),
        text.len(),
        std::ptr::null(),
        0,
        0,
        1,
        output.as_mut_ptr(),
        output.len(),
    );
    assert_eq!(count, RollingDigit::LIMIT);
    assert_eq!(output[0].byte, 65_536);
    assert_eq!(output[count].byte, text.len());
    assert_eq!(output[count].unit, text.len());
}
