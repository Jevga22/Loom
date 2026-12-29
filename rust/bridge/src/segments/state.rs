use super::{Look, point};
use crate::{scroll::ControlRect, vectors::LoomVectorPoint};
use loom_runtime::{
    controls::{
        segments::{Change, Layout, Press, Segments, Transition},
        widgets::SegmentSelection,
    },
    model::Frame,
};
use std::cell::RefCell;

thread_local! {
    static STRIP: RefCell<(Layout, Vec<Frame>)> = RefCell::default();
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Record {
    index: isize,
    followed: f64,
    offset: f64,
    position: f64,
    settles: f64,
    viewport: f64,
    start: LoomVectorPoint,
    pressed: isize,
    origin: f64,
    drag: f64,
    selected: bool,
    follows: bool,
    shown: bool,
    lifted: bool,
    fitted: bool,
    held: bool,
    scrolls: bool,
    moved: bool,
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Step {
    state: Record,
    value: f64,
    kind: i8,
    flag: bool,
    answer: bool,
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Picked {
    step: Step,
    index: isize,
    picked: bool,
    changed: bool,
}

pub fn whole(value: isize, present: bool) -> Option<usize> {
    usize::try_from(value).ok().filter(|_| present)
}

fn count(value: isize) -> usize {
    usize::try_from(value).unwrap_or_default()
}

impl Record {
    fn machine(self, layout: Layout, titles: usize, pressed_slots: Vec<Frame>) -> Segments {
        Segments {
            layout,
            choice: SegmentSelection {
                index: whole(self.index, self.selected),
                requested_id: None,
                followed_position: self.follows.then_some(self.followed),
            },
            lifted: self.lifted,
            scroll_offset: self.offset,
            position: self.shown.then_some(self.position),
            highlighted: None,
            settles_at: self.settles,
            viewport: if self.fitted { self.viewport } else { -1. },
            tracking: whole(self.pressed, self.held).map(|index| Press {
                start: point(self.start),
                index,
                title_count: titles,
                offset: self.origin,
                can_scroll: self.scrolls,
                position: self.drag,
                moved: self.moved,
            }),
            pressed_slots,
            options: None,
        }
    }

    fn read(machine: &Segments) -> Self {
        let press = machine.tracking.as_ref();
        Self {
            index: machine.choice.index.map_or(0, |index| index as isize),
            followed: machine.choice.followed_position.unwrap_or_default(),
            offset: machine.scroll_offset,
            position: machine.position.unwrap_or_default(),
            settles: machine.settles_at,
            viewport: machine.viewport,
            start: press.map_or(LoomVectorPoint::default(), |press| LoomVectorPoint {
                x: press.start.x,
                y: press.start.y,
            }),
            pressed: press.map_or(0, |press| press.index as isize),
            origin: press.map_or(0., |press| press.offset),
            drag: press.map_or(0., |press| press.position),
            selected: machine.choice.index.is_some(),
            follows: machine.choice.followed_position.is_some(),
            shown: machine.position.is_some(),
            lifted: machine.lifted,
            fitted: machine.viewport != -1.,
            held: press.is_some(),
            scrolls: press.is_some_and(|press| press.can_scroll),
            moved: press.is_some_and(|press| press.moved),
        }
    }

    fn step(machine: &Segments, change: Change) -> Step {
        let state = Self::read(machine);
        match change {
            Change::None => Step {
                state,
                ..Step::default()
            },
            Change::Layout => Step {
                state,
                kind: 1,
                ..Step::default()
            },
            Change::Selection(value, flag) => Step {
                state,
                value,
                kind: 2,
                flag,
                answer: false,
            },
        }
    }

    pub fn rejected(self) -> Step {
        Step {
            state: self,
            ..Step::default()
        }
    }

    pub fn unpicked(self) -> Picked {
        Picked {
            step: self.rejected(),
            ..Picked::default()
        }
    }

    fn run<R>(
        self,
        look: Look,
        labels: &[f64],
        slots: &[ControlRect],
        work: impl FnOnce(&mut Segments) -> R,
    ) -> R {
        let (mut layout, mut pressed) = STRIP.take();
        layout.set(look.style(), labels);
        pressed.clear();
        pressed.extend(slots.iter().map(|&slot| Frame::from(slot)));
        let mut machine = self.machine(layout, labels.len(), pressed);
        let result = work(&mut machine);
        STRIP.set((machine.layout, machine.pressed_slots));
        result
    }

    pub fn follow(
        self,
        changed: bool,
        overlapping: bool,
        index: Option<usize>,
        titles: isize,
        shown: isize,
    ) -> Step {
        let mut machine = self.machine(Layout::default(), count(shown), Vec::new());
        machine.options = changed.then_some(1);
        let (restarts, change) = machine.follow(None, overlapping, index, count(titles));
        Step {
            answer: restarts,
            ..Self::step(&machine, change)
        }
    }

    pub fn apply(
        self,
        look: Look,
        labels: &[f64],
        index: Option<usize>,
        position: Option<f64>,
        titles: isize,
        resets: bool,
        clears: bool,
    ) -> Step {
        let position = position.filter(|position| position.is_finite());
        self.run(look, labels, &[], |machine| {
            let change = machine.apply(index, position, count(titles), resets, clears);
            Self::step(machine, change)
        })
    }

    pub fn reveal(self, look: Look, labels: &[f64], position: f64) -> Step {
        self.run(look, labels, &[], |machine| {
            machine.reveal(position);
            Self::step(machine, Change::None)
        })
    }

    pub fn scroll(self, look: Look, labels: &[f64], offset: f64) -> Step {
        self.run(look, labels, &[], |machine| {
            let change = machine.scroll(offset);
            Self::step(machine, change)
        })
    }

    pub fn viewport(self, look: Look, labels: &[f64]) -> Step {
        self.run(look, labels, &[], |machine| {
            let value = machine.fit_viewport();
            Step {
                value,
                ..Self::step(machine, Change::None)
            }
        })
    }

    pub fn select(
        self,
        look: Look,
        spring: f64,
        position: f64,
        animated: bool,
        now: f64,
        reduce_motion: bool,
    ) -> Step {
        let mut machine = self.machine(look.layout(&[]), 0, Vec::new());
        if let Some(custom) = &mut machine.layout.style.custom {
            custom.spring = spring;
        }
        let movement = machine.select(position, animated, now, reduce_motion);
        let (kind, value) = match movement.transition {
            Transition::Immediate => (0, 0.),
            Transition::Spring(duration) => (1, duration),
            Transition::EaseOut(duration) => (2, duration),
        };
        Step {
            state: Self::read(&machine),
            value,
            kind,
            flag: movement.fades_labels,
            answer: false,
        }
    }

    pub fn press(
        self,
        look: Look,
        labels: &[f64],
        p: LoomVectorPoint,
        slots: &mut [ControlRect],
    ) -> Step {
        self.run(look, labels, &[], |machine| {
            if slots.len() < labels.len() || !machine.press(point(p)) {
                return self.rejected();
            }
            for (slot, frame) in slots.iter_mut().zip(&machine.pressed_slots) {
                *slot = (*frame).into();
            }
            Step {
                answer: true,
                ..Self::step(machine, Change::None)
            }
        })
    }

    pub fn lift(self, permitted: bool) -> Step {
        let mut machine = self.machine(Layout::default(), 0, Vec::new());
        let change = machine.lift(permitted);
        Self::step(&machine, change)
    }

    pub fn drag(
        self,
        look: Look,
        labels: &[f64],
        slots: &[ControlRect],
        p: LoomVectorPoint,
    ) -> Step {
        self.run(look, labels, slots, |machine| {
            let change = machine.drag(point(p));
            Self::step(machine, change)
        })
    }

    pub fn release(
        self,
        look: Look,
        labels: &[f64],
        slots: &[ControlRect],
        p: LoomVectorPoint,
    ) -> Picked {
        self.run(look, labels, slots, |machine| {
            let (pick, change) = machine.release(point(p));
            Picked {
                step: Self::step(machine, change),
                index: pick.map_or(0, |pick| pick.index as isize),
                picked: pick.is_some(),
                changed: pick.is_some_and(|pick| pick.changed),
            }
        })
    }

    pub fn cancel(self) -> Step {
        let mut machine = self.machine(Layout::default(), 0, Vec::new());
        let change = machine.cancel();
        Self::step(&machine, change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABELS: [f64; 3] = [20., 30., 40.];

    fn look() -> Look {
        Look {
            width: 306.,
            height: 40.,
            ..Look::default()
        }
    }

    fn at(x: f64) -> LoomVectorPoint {
        LoomVectorPoint { x, y: 20. }
    }

    fn pressed(x: f64) -> (Record, [ControlRect; 3]) {
        let mut slots = [ControlRect::default(); 3];
        let step = Record::default().press(look(), &LABELS, at(x), &mut slots);
        assert!(step.answer && step.state.held);
        (step.state, slots)
    }

    #[test]
    fn a_press_drag_and_release_cross_the_border_as_one_gesture() {
        let (state, slots) = pressed(50.);
        assert_eq!(slots.map(|slot| slot.x), [3., 103., 203.]);
        let lifted = state.lift(false);
        assert_eq!((lifted.kind, lifted.value, lifted.flag), (2, 0., true));
        let dragged = lifted.state.drag(look(), &LABELS, &slots, at(250.));
        assert_eq!((dragged.kind, dragged.value, dragged.flag), (2, 2., false));
        assert!(dragged.state.moved);
        let released = dragged.state.release(look(), &LABELS, &slots, at(250.));
        assert!(released.picked && released.changed);
        assert_eq!((released.index, released.step.state.index), (2, 2));
        assert!(released.step.state.selected && !released.step.state.held);
        assert_eq!((released.step.kind, released.step.value), (2, 2.));
    }

    #[test]
    fn a_press_outside_a_short_slot_buffer_changes_nothing() {
        let mut short = [ControlRect::default(); 2];
        let step = Record::default().press(look(), &LABELS, at(50.), &mut short);
        assert!(!step.answer && !step.state.held);
        let none = Record::default().press(look(), &[], at(50.), &mut []);
        assert!(!none.answer && !none.state.held);
    }

    #[test]
    fn a_cancelled_press_returns_to_the_selected_slot() {
        let (state, _) = pressed(150.);
        let chosen = Record {
            selected: true,
            index: 2,
            ..state
        };
        let cancelled = chosen.cancel();
        assert_eq!((cancelled.kind, cancelled.value), (2, 2.));
        assert!(!cancelled.state.held && !cancelled.state.lifted);
        let idle = Record::default().cancel();
        assert_eq!(idle.kind, 0);
    }

    #[test]
    fn a_restart_keeps_the_way_the_selection_returns() {
        let (state, _) = pressed(150.);
        let restarted = state.follow(true, true, None, 3, 3);
        assert!(restarted.answer && !restarted.state.held);
        assert_eq!((restarted.kind, restarted.flag), (1, false));
        let chosen = Record {
            selected: true,
            ..state
        };
        let fewer = chosen.follow(false, false, Some(0), 2, 3);
        assert!(!fewer.answer && !fewer.state.held);
        assert_eq!((fewer.kind, fewer.value, fewer.flag), (2, 0., true));
        let kept = chosen.follow(false, false, Some(0), 3, 3);
        assert_eq!((kept.kind, kept.answer, kept.state.held), (0, false, true));
    }

    #[test]
    fn scroll_offsets_stay_inside_the_strip() {
        let state = Record::default();
        for offset in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300] {
            assert_eq!(state.scroll(look(), &LABELS, offset).state.offset, 0.);
        }
        let narrow = Look {
            width: 100.,
            ..look()
        };
        let wide = [200., 200., 200.];
        let limit = state.viewport(narrow, &wide);
        assert!(limit.value > 0. && limit.state.fitted);
        let far = state.scroll(narrow, &wide, f64::INFINITY);
        assert_eq!((far.kind, far.state.offset), (1, limit.value));
        assert_eq!(far.state.scroll(narrow, &wide, f64::NAN).state.offset, 0.);
        assert_eq!(far.state.scroll(narrow, &wide, -1e300).state.offset, 0.);
    }

    #[test]
    fn indexes_and_positions_that_name_no_slot_are_dropped() {
        assert_eq!(whole(-1, true), None);
        assert_eq!(whole(isize::MIN, true), None);
        assert_eq!(whole(4, false), None);
        assert_eq!(whole(4, true), Some(4));
        let (state, slots) = pressed(50.);
        for drag in [f64::NAN, f64::INFINITY, -1., 3.] {
            let stray = Record { drag, ..state };
            let released = stray.release(look(), &LABELS, &slots, at(50.));
            assert!(!released.picked && !released.step.state.held);
        }
        let outside = Record {
            pressed: 9,
            moved: true,
            ..state
        };
        assert_eq!(outside.drag(look(), &LABELS, &slots, at(90.)).kind, 0);
        let negative = Record {
            pressed: -7,
            ..state
        };
        assert_eq!(negative.drag(look(), &LABELS, &slots, at(90.)).kind, 0);
        let applied =
            Record::default().apply(look(), &LABELS, Some(1), Some(f64::NAN), 3, false, false);
        assert_eq!((applied.kind, applied.value, applied.flag), (2, 1., false));
        assert!(applied.state.selected && !applied.state.follows);
        let followed = Record::default().follow(false, true, Some(usize::MAX), -5, isize::MIN);
        assert_eq!((followed.kind, followed.answer), (0, false));
    }

    #[test]
    fn the_kept_layout_follows_every_change_of_the_strip() {
        let state = Record::default();
        let narrow = Look {
            width: 100.,
            ..look()
        };
        let wide = [200., 200., 200.];
        let limit = state.viewport(narrow, &wide).value;
        assert!(limit > 0.);
        assert_eq!(state.viewport(look(), &wide).value, limit - 206.);
        assert_eq!(state.viewport(look(), &LABELS).value, 0.);
        assert_eq!(state.viewport(narrow, &wide).value, limit);
        assert_eq!(state.viewport(narrow, &[]).value, 0.);
        let (held, slots) = pressed(50.);
        let dragged = held.drag(look(), &LABELS, &slots[..1], at(250.));
        assert_eq!((dragged.kind, dragged.value), (2, 0.));
        let again = held.drag(look(), &LABELS, &slots, at(250.));
        assert_eq!((again.kind, again.value), (2, 2.));
    }

    #[test]
    fn a_spring_is_remembered_until_it_settles() {
        let state = Record::default();
        let sprung = state.select(look(), 0.4, 1., true, 10., false);
        assert_eq!((sprung.kind, sprung.value, sprung.flag), (1, 0.4, true));
        assert_eq!(sprung.state.settles, 10.4);
        assert!(sprung.state.shown && sprung.state.position == 1.);
        let still = sprung.state.select(look(), 0.4, 2., false, 10.1, false);
        assert_eq!((still.kind, still.flag), (0, false));
        assert_eq!(still.state.position, 2.);
    }

    const TITLES: [&str; 3] = ["One", "Two", "Three"];
    const NONE: (i8, f64, bool) = (0, 0., false);
    const LAYOUT: (i8, f64, bool) = (1, 0., false);

    fn selection(position: f64, animated: bool) -> (i8, f64, bool) {
        (2, position, animated)
    }

    fn change(step: Step) -> (i8, f64, bool) {
        (step.kind, step.value, step.flag)
    }

    #[derive(Default)]
    struct Strip {
        state: Record,
        look: Look,
        labels: Vec<f64>,
        titles: Option<Vec<&'static str>>,
        pressed: Vec<ControlRect>,
    }

    impl Strip {
        fn new(width: f64, label: f64, overlapping: bool) -> Self {
            Self {
                look: Look {
                    width,
                    height: 40.,
                    overlapping,
                    ..Look::default()
                },
                labels: vec![label; 3],
                ..Self::default()
            }
        }

        fn held(overlapping: bool, selected: usize, position: Option<f64>) -> Self {
            let mut strip = Self::new(306., 40., overlapping);
            strip.follow(&TITLES, overlapping, selected);
            strip.apply(Some(selected), position, 3, false, false);
            assert!(strip.press(strip.middle()));
            strip.lift(true);
            strip
        }

        fn follow(
            &mut self,
            titles: &[&'static str],
            overlapping: bool,
            index: usize,
        ) -> (bool, (i8, f64, bool)) {
            let next = overlapping.then(|| titles.to_vec());
            let changed = self.titles != next;
            self.titles = next;
            let step = self.state.follow(
                changed,
                overlapping,
                Some(index),
                titles.len().cast_signed(),
                self.labels.len().cast_signed(),
            );
            self.state = step.state;
            (step.answer, change(step))
        }

        fn apply(
            &mut self,
            index: Option<usize>,
            position: Option<f64>,
            titles: isize,
            resets: bool,
            clears: bool,
        ) -> (i8, f64, bool) {
            let step = self
                .state
                .apply(self.look, &self.labels, index, position, titles, resets, clears);
            self.state = step.state;
            change(step)
        }

        fn middle(&self) -> LoomVectorPoint {
            let mut slots = vec![ControlRect::default(); self.labels.len()];
            self.look.slots(&self.labels, self.state.offset, &mut slots);
            at(slots[1].x + slots[1].width / 2.)
        }

        fn press(&mut self, point: LoomVectorPoint) -> bool {
            let mut slots = vec![ControlRect::default(); self.labels.len()];
            let step = self.state.press(self.look, &self.labels, point, &mut slots);
            if step.answer {
                self.state = step.state;
                self.pressed = slots;
            }
            step.answer
        }

        fn lift(&mut self, permitted: bool) {
            self.state = self.state.lift(permitted).state;
        }

        fn show(&mut self, position: f64) {
            self.state = self.state.select(self.look, 0.4, position, false, 0., true).state;
        }

        fn release(&mut self, point: LoomVectorPoint) -> (Option<(isize, bool)>, (i8, f64, bool)) {
            let picked = self.state.release(self.look, &self.labels, &self.pressed, point);
            self.state = picked.step.state;
            let pick = picked.picked.then_some((picked.index, picked.changed));
            (pick, change(picked.step))
        }

        fn selected(&self) -> Option<usize> {
            whole(self.state.index, self.state.selected)
        }

        fn position(&self) -> Option<f64> {
            self.state.shown.then_some(self.state.position)
        }
    }

    #[test]
    fn overlapping_titles_respect_a_document_selection_while_pressed() {
        for (overlaps, next, holds) in [(true, 2, false), (true, 0, true), (false, 2, true)] {
            let mut strip = Strip::new(240., 30., overlaps);
            strip.follow(&TITLES, overlaps, 0);
            strip.apply(Some(0), None, 3, false, true);
            let middle = strip.middle();
            assert!(strip.press(middle));
            strip.lift(true);
            strip.follow(&TITLES, overlaps, next);
            strip.apply(Some(next), None, 3, false, true);
            assert_eq!(strip.state.held, holds);
            if !holds {
                assert!(!strip.state.lifted);
                assert_eq!(strip.selected(), Some(next));
            }
            let pick = strip.release(middle).0;
            assert_eq!(pick.map(|pick| pick.0), holds.then_some(1));
        }
    }

    #[test]
    fn a_press_goes_on_until_its_titles_change_or_go_away() {
        let renamed = ["One", "Two", "New"];
        let more = ["One", "Two", "Three", "Four"];
        let fewer = ["One", "Two"];
        let cases: [(bool, &[&'static str], usize, bool, bool); 9] = [
            (false, &TITLES, 0, true, false),
            (false, &TITLES, 2, true, false),
            (false, &renamed, 0, true, false),
            (false, &more, 0, true, false),
            (false, &fewer, 0, false, false),
            (true, &TITLES, 0, true, false),
            (true, &TITLES, 2, false, true),
            (true, &renamed, 0, false, true),
            (true, &fewer, 0, false, true),
        ];
        for (overlapping, next, index, holds, restarts) in cases {
            let case = format!("{overlapping} {next:?} {index}");
            let mut strip = Strip::held(overlapping, 0, None);
            let first = strip.follow(next, overlapping, index);
            assert_eq!(first.0, restarts, "{case}");
            let expected = if holds { NONE } else { selection(0., true) };
            assert_eq!(first.1, expected, "{case}");
            assert_eq!([strip.state.held, strip.state.lifted], [holds, holds], "{case}");
            let second = strip.follow(next, overlapping, index);
            assert!(!second.0, "{case}");
            assert_eq!(second.1, NONE, "{case}");
            let pick = strip.release(strip.middle()).0;
            assert_eq!(pick.map(|pick| pick.0), holds.then_some(1), "{case}");
        }
    }

    #[test]
    fn overlapping_titles_start_once_per_state() {
        let mut strip = Strip::default();
        let twice = [1, 2].map(|_| strip.follow(&TITLES, true, 0).0);
        assert_eq!(twice, [true, false]);
        strip = Strip::default();
        assert!(strip.follow(&TITLES, true, 0).0);
        assert!(strip.follow(&TITLES, false, 0).0);
    }

    #[test]
    fn fewer_titles_give_the_pill_back_to_the_position_of_the_document() {
        for (overlapping, expected) in [(false, selection(0.5, false)), (true, selection(0., true))] {
            let mut strip = Strip::held(overlapping, 0, Some(0.5));
            let (restarts, end) = strip.follow(&["One", "Two"], overlapping, 0);
            assert_eq!(end, selection(0., true));
            assert_eq!(strip.apply(Some(0), Some(0.5), 2, restarts, false), expected);
        }
    }

    #[test]
    fn a_release_is_judged_by_the_value_that_the_document_has_then() {
        for (selected, next, changed) in [(0, 1, false), (1, 2, true)] {
            let mut strip = Strip::held(false, selected, None);
            assert_eq!(strip.apply(Some(next), None, 3, false, false), LAYOUT);
            assert_eq!(strip.release(strip.middle()).0, Some((1, changed)));
        }
        for (next, expected) in [(Some(2), selection(2., true)), (None, LAYOUT)] {
            let mut strip = Strip::held(false, 0, None);
            strip.show(1.);
            strip.apply(next, None, 3, false, next.is_none());
            let outside = LoomVectorPoint { x: 153., y: 90. };
            assert_eq!(strip.release(outside).1, expected);
            assert_eq!(strip.position(), next.map(|_| 1.));
        }
        let mut missing = Strip::held(false, 0, None);
        missing.apply(None, None, 3, false, false);
        assert_eq!(missing.selected(), Some(0));
    }

    #[test]
    fn a_position_that_comes_during_a_press_still_moves_the_pill_after_it() {
        let mut strip = Strip::held(false, 0, Some(0.));
        strip.apply(Some(1), Some(0.6), 3, false, false);
        assert_eq!(strip.release(strip.middle()).1, selection(1., true));
        let later = strip.apply(Some(1), Some(0.6), 3, false, false);
        assert_eq!(later, selection(0.6, false));
    }
}
