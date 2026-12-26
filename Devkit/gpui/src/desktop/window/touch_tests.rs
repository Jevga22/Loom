use super::*;
use crate::desktop::{field, idle::loom_input_observe, media, touch::loom_host_on_finger};
use Got::{Finger, Glide, Lift, Mouse, Scroll, Start};
use gpui::TouchPhase::{Cancelled, Ended, Moved, Started};
use gpui::{AnyWindowHandle, InputHandler, PlatformInput, TestAppContext, TouchEvent, TouchId, TouchPhase};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Got {
    Finger(u32, f32),
    Mouse(u32),
    Start,
    Scroll(f32),
    Lift,
    Glide(f32),
}

const AT_ONCE: f32 = 100.;
const AFTER_HOLD: f32 = 200.;

thread_local! {
    static GOT: RefCell<Vec<Got>> = RefCell::default();
    static LIFT_IS_TAKEN: Cell<bool> = const { Cell::new(false) };
    static NOTICED: Cell<usize> = const { Cell::new(0) };
}

fn got(event: Got) {
    GOT.with_borrow_mut(|got| got.push(event));
}

extern "C" fn frame(_: f32, _: f32, _: f32, _: f64) {}
extern "C" fn key(_: u32, _: u32, _: u32) {}
extern "C" fn mouse(kind: u32, _: f32, _: f32, _: u32, _: u32, _: u32) {
    got(Mouse(kind));
}
extern "C" fn scroll(_: f32, _: f32, _: f32, dy: f32, _: bool) {
    got(Scroll(dy));
}
extern "C" fn started() {
    got(Start);
}
extern "C" fn lifted() -> bool {
    got(Lift);
    LIFT_IS_TAKEN.get()
}
extern "C" fn glided(_: f32, _: f32, _: f32, dy: f32) -> bool {
    got(Glide(dy));
    if dy != 0. {
        loom_host_redraw();
    }
    dy != 0.
}
extern "C" fn finger(kind: u32, x: f32, _: f32) -> bool {
    got(Finger(kind, x));
    match kind {
        0 => x < AT_ONCE,
        1 => x < AFTER_HOLD,
        kind => kind == 2,
    }
}
extern "C" fn noticed() {
    NOTICED.set(NOTICED.get() + 1);
}
extern "C" fn unnoticed() {}
extern "C" fn nothing(_: u32, _: f32, _: f32) -> bool {
    false
}

struct Screen {
    cx: TestAppContext,
    handle: AnyWindowHandle,
    time: f64,
}

impl Screen {
    fn open() -> Self {
        install_hooks(frame, mouse, scroll, key);
        loom_host_on_scroll_start(started);
        loom_host_on_lift(lifted);
        loom_host_on_glide(glided);
        loom_host_on_finger(finger);
        loom_input_observe(noticed);
        TEST_TIME.set(Some(1.));
        let mut cx = TestAppContext::builder().with_text_system(gpui_platform::current_text_system()).build();
        let handle = cx.open_window(size(px(480.), px(320.)), screen_view).into();
        cx.update_window(handle, |_, window, cx| window.draw(cx).clear(cx)).unwrap();
        cx.run_until_parked();
        GOT.take();
        Self { cx, handle, time: 1. }
    }

    fn touch(&mut self, phase: TouchPhase, x: f32, y: f32) -> Vec<Got> {
        let event = TouchEvent { id: TouchId(1), phase, position: gpui::point(px(x), px(y)), ..Default::default() };
        self.cx.update_window(self.handle, |_, window, cx| window.dispatch_event(PlatformInput::Touch(event), cx)).unwrap();
        GOT.take()
    }

    fn wait(&mut self, milliseconds: u64) -> Vec<Got> {
        self.time += milliseconds as f64 / 1000.;
        TEST_TIME.set(Some(self.time));
        self.cx.advance_clock(Duration::from_millis(milliseconds));
        self.cx.run_until_parked();
        GOT.take()
    }

    fn frame(&mut self) -> Vec<Got> {
        self.wait(16);
        self.cx.update_window(self.handle, |_, window, cx| window.run_next_frame_callbacks(cx)).unwrap();
        GOT.take()
    }

    fn flick(&mut self, pause: u64) -> Vec<Got> {
        let mut seen = self.touch(Started, 300., 300.);
        for y in [280., 260., 240., 220.] {
            self.wait(10);
            seen.extend(self.touch(Moved, 300., y));
        }
        self.wait(pause);
        seen.extend(self.touch(Ended, 300., 220.));
        seen
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        loom_host_on_finger(nothing);
        loom_input_observe(unnoticed);
        SCROLL_START.set(None);
        LIFT.set(None);
        STEP.set(None);
        TEST_TIME.set(None);
        LIFT_IS_TAKEN.set(false);
        forget();
    }
}

#[test]
fn a_finger_drags_what_the_screen_claims_and_scrolls_the_rest() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    NOTICED.set(0);
    assert_eq!(screen.touch(Started, 50., 50.), [Finger(0, 50.)]);
    assert_eq!(screen.touch(Moved, 80., 90.), [Finger(2, 80.)]);
    assert_eq!(NOTICED.get(), 2);
    assert_eq!(screen.wait(600), []);
    assert_eq!(screen.touch(Ended, 90., 90.), [Finger(3, 90.)]);

    assert_eq!(screen.touch(Started, 50., 50.), [Finger(0, 50.)]);
    assert_eq!(screen.touch(Cancelled, 50., 50.), [Finger(4, 50.)]);

    assert_eq!(screen.touch(Started, 150., 50.), [Finger(0, 150.)]);
    assert_eq!(screen.wait(500), [Finger(1, 150.)]);
    assert_eq!(screen.touch(Moved, 150., 90.), [Finger(2, 150.)]);
    assert_eq!(screen.touch(Ended, 150., 90.), [Finger(3, 150.)]);

    assert_eq!(screen.touch(Started, 150., 50.), [Finger(0, 150.)]);
    assert_eq!(screen.touch(Moved, 150., 90.), [Start, Scroll(32.)]);
    assert_eq!(screen.touch(Ended, 150., 90.), [Lift]);

    assert_eq!(screen.touch(Started, 300., 50.), [Finger(0, 300.)]);
    assert_eq!(screen.touch(Ended, 300., 50.), [Mouse(1), Mouse(2)]);
    assert_eq!(screen.touch(Started, 300., 50.), [Finger(0, 300.)]);
    assert_eq!(screen.wait(500), [Finger(1, 300.)]);
    assert_eq!(screen.touch(Ended, 300., 50.), [Mouse(1), Mouse(2)]);
}

#[test]
fn a_finger_turns_the_input_method_of_an_offered_field_off() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    let accepts = |screen: &mut Screen| screen.cx.update_window(screen.handle, |_, window, cx| field::Session(7).accepts_text_input(window, cx)).unwrap();
    field::loom_host_offer_field(7);
    assert!(accepts(&mut screen));
    screen.touch(Started, 300., 50.);
    screen.touch(Ended, 300., 50.);
    assert!(!accepts(&mut screen));
    field::loom_host_field(7, c"a".into(), false, 1, 1, u32::MAX, u32::MAX, 0., 0., 1., 16.);
    assert!(accepts(&mut screen), "the field took the keyboard");
    field::loom_host_offer_field(7);
    let moved = MouseMoveEvent { position: gpui::point(px(20.), px(20.)), pressed_button: None, modifiers: Modifiers::default() };
    screen.cx.update_window(screen.handle, |_, window, cx| window.dispatch_event(PlatformInput::MouseMove(moved), cx)).unwrap();
    assert!(accepts(&mut screen), "a mouse came");
    field::reset();
}

#[cfg(not(target_os = "linux"))]
#[test]
fn a_flick_of_a_finger_glides_once() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    let pan = [Finger(0, 300.), Start, Scroll(-12.), Scroll(-20.), Scroll(-20.), Scroll(-20.), Lift];
    assert_eq!(screen.flick(0), pan);
    let mut travelled = 0.;
    let mut rests = false;
    for _ in 0..600 {
        match screen.frame()[..] {
            [Glide(dy)] if dy < 0. => travelled += dy,
            [Glide(last), Glide(0.)] if last < 0. => rests = true,
            [Glide(0.)] => rests = true,
            [] if rests => break,
            ref other => panic!("{other:?} after {travelled}"),
        }
    }
    assert!(rests);
    assert!(travelled < -300., "{travelled}");
}

#[test]
fn a_finger_that_rested_before_it_left_does_not_glide() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    assert_eq!(screen.flick(45).last(), Some(&Lift));
    for _ in 0..4 {
        assert_eq!(screen.frame(), []);
    }
}

#[cfg(not(target_os = "linux"))]
#[test]
fn a_finger_that_catches_a_glide_ends_it() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    screen.flick(0);
    assert!(matches!(screen.frame()[..], [Glide(dy)] if dy < 0.));
    assert_eq!(screen.touch(Started, 50., 50.), [Glide(0.), Start]);
    assert_eq!(screen.frame(), []);
    assert_eq!(screen.touch(Moved, 50., 60.), [Scroll(10.)]);
    assert_eq!(screen.touch(Ended, 50., 60.), [Lift]);
}

#[test]
fn a_flick_that_the_screen_carries_on_gets_no_glide_of_gpui() {
    let _guard = media::tests::exclusive();
    let mut screen = Screen::open();
    LIFT_IS_TAKEN.set(cfg!(not(target_os = "linux")));
    assert_eq!(screen.flick(0).last(), Some(&Lift));
    for _ in 0..600 {
        assert_eq!(screen.frame(), []);
    }
}
