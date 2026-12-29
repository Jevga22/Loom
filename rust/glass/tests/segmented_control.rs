use loom_glass::lens::{InputTime, LensState, SegmentedLens};
use loom_glass::segments::{SegmentSize, SegmentedLayout};
use loom_glass::spring::{Spring, SpringValue};

struct Watched {
    lens: SegmentedLens,
    picked: Vec<usize>,
}

impl Watched {
    fn advance(&mut self, time: f64) -> InputTime {
        self.lens.advance(time);
        self.picked.extend(self.lens.take_selection_changes().pop());
        loop {
            self.lens.advance_pending(time);
            let Some(change) = self.lens.take_selection_changes().pop() else {
                break;
            };
            self.picked.push(change);
        }
        InputTime {
            time,
            advanced: true,
        }
    }

    fn down(&mut self, x: f64, time: f64) {
        let input = self.advance(time);
        if let Some(release) = self.lens.release_time() {
            self.advance(release);
        }
        self.lens.mouse_down(x, 0.0, input);
        drop(self.lens.take_selection_changes());
    }

    fn up(&mut self, x: f64, time: f64) {
        let input = self.advance(time);
        self.lens.mouse_up(x, 0.0, input);
        drop(self.lens.take_selection_changes());
    }

    fn state(&mut self, time: f64) -> LensState {
        let input = self.advance(time);
        let state = self.lens.state(input);
        drop(self.lens.take_selection_changes());
        state
    }
}

#[test]
fn a_spring_settles_and_retargets_from_its_velocity() {
    let mut v = SpringValue::new(0.0, Spring::DROP);
    v.retarget(1.0, Spring::MOVE, 0.0, 0.0);
    assert_eq!(v.value(0.0), 0.0);
    assert!(v.velocity(0.05) > 0.0);
    assert!((v.value(2.0) - 1.0).abs() <= 1e-6);
    let mid = v.value(0.1);
    let velocity = v.velocity(0.1);
    v.retarget(0.0, Spring::DROP, 0.1, 0.0);
    assert!((v.value(0.1) - mid).abs() <= 1e-12);
    assert!((v.velocity(0.1) - velocity).abs() <= 1e-9);
    let mut u = SpringValue::new(1.0, Spring::DROP);
    u.retarget(0.0, Spring::FLEX_PRESS, 0.0, 0.0);
    let lowest = (0..200)
        .map(|i| u.value(f64::from(i) / 400.0))
        .fold(f64::INFINITY, f64::min);
    assert!(lowest < 0.0);
}

#[test]
fn a_segmented_layout_follows_the_native_rules() {
    let l = SegmentedLayout::new(&[8.6, 49.4, 117.2], SegmentSize::ExtraLarge);
    assert_eq!(l.pill_frames[0].width, 28.0);
    assert_eq!(l.text_widths[1], 51.5);
    assert_eq!(l.pill_frames[1].x, 4.0 + 28.0 + 5.0);
    assert_eq!(l.control_size.height, 36.0);
    assert_eq!(l.pressed_frame(0, 1).x, l.pill_frames[0].x - 1.0);
    let last = l.pill_frames[2];
    let pressed = l.pressed_frame(2, 1);
    assert_eq!(pressed.x + pressed.width, last.x + last.width + 2.0);
    assert!((l.lifted(l.pill_frames[1]).height - (28.0 * 1.5 + 2.0)).abs() <= 1e-12);
    assert_eq!(SegmentSize::from_name("large"), Some(SegmentSize::Large));
    assert_eq!(SegmentSize::from_name("huge"), None);
}

#[test]
fn a_click_lifts_moves_and_selects_on_release() {
    let l = SegmentedLayout::new(&[24.0, 25.0, 36.0], SegmentSize::ExtraLarge);
    let third = l.pill_frames[2];
    let x = third.x + third.width / 2.0;
    let mut m = Watched {
        lens: SegmentedLens::new(l, 0),
        picked: Vec::new(),
    };
    m.down(x, 10.0);
    assert_eq!(m.state(10.01).p, 0.0);
    assert!(m.state(10.2).p > 0.5);
    assert!(m.state(10.2).lifted);
    m.up(x, 10.3);
    assert_eq!(m.lens.released_selection(), Some(2));
    assert_eq!(m.state(10.303).selected, 0);
    let end = m.state(12.0);
    assert_eq!(end.selected, 2);
    assert_eq!(m.picked, [2]);
    assert_eq!(end.p, 0.0);
    assert!(!end.lifted);
    assert!(!end.animating);
    assert_eq!(end.rect, third);
}
