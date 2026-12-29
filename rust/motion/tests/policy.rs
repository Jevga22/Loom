#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_motion::{Point, Rect, Size, policy::*, scheduler::*, transforms::Matrix};
use std::cell::RefCell;
fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}
fn s(width: f64, height: f64) -> Size {
    Size { width, height }
}
#[test]
fn testRepeatsForeverAndStalledAnimationRules() {
    for (n, t) in [(f32::INFINITY, 0.), (0., f64::INFINITY), (1000., 0.)] {
        assert!(repeats_forever(n, t))
    }
    assert!(!repeats_forever(999., 10.));
    assert!(!stalled(true, true, "appear.1"));
    assert!(stalled(false, true, "opacity"));
    assert!(stalled(false, false, "appear.fade"));
    assert!(stalled(false, false, "retire.row"));
    assert!(!stalled(false, false, "custom"))
}
#[test]
fn testSpeedBeginTimeAndMarkWrap() {
    assert_eq!([None, Some(0.), Some(2.5)].map(restored_speed), [1., 1., 2.5]);
    assert_eq!(resumed(100., 20., 2.), 90.);
    assert_eq!([0, 41, u32::MAX].map(next_mark), [1, 42, 1])
}
#[test]
fn testEventKindTableAndUnknownFallback() {
    assert_eq!([1, 6, 22, 34, 999].map(kind_code), [0, 1, 12, 21, 20]);
    assert_eq!(event_types(&[0, 12, 17]).collect::<Vec<_>>(), [1, 22, 10])
}
#[test]
fn testSharedKeysAndVertices() {
    assert_eq!(
        [MATRIX_KEY, MASK_KEY, MASK_NAME, MARKER, SERIAL_KEY, START_KEY],
        ["loom.kf.matrix", "loom.kf.maskRect", "loom.kf.mask", MATRIX_KEY, "loom.kf.serial", "loom.kf.start"]
    );
    assert_eq!(VERTICES, 12)
}
#[test]
fn testMaskGeometryAndPoseSelection() {
    assert_eq!(mask_anchor(Rect::new(10., 20., 100., 40.), p(0.25, 0.5)), p(35., 40.));
    assert!(uses_pose_matrices(2, 2) && !uses_pose_matrices(2, 3))
}
#[test]
fn testTranslationOffsetDistinguishesZeroAndNonzero() {
    assert_eq!(translation_offset(&[0.], &[0.], 0), None);
    assert_eq!(translation_offset(&[3.], &[], 0), Some(p(3., 0.)));
    assert_eq!(translation_offset(&[], &[-2.], 0), Some(p(0., -2.)));
    assert_eq!(translation_offset(&[1.], &[], usize::MAX), None)
}
#[test]
fn testConjugationReuseAndFlipParameters() {
    assert_eq!(z_row(2., 3., 4., s(0., 2.), p(5., 6.)).x, 22.);
    assert_eq!(z_row(2., 3., 4., s(2., 0.), p(5., 6.)).y, 27.);
    let size = s(10., 20.);
    for v in [Some(7), Some(8), None] {
        assert_eq!(reuse_mask(Some(7), v, size, size), v == Some(7))
    }
    assert_eq!(flip(false, 40.).0[3], 1.);
    assert_eq!(flip(true, 40.).0, [1., 0., 0., -1., 0., 40.])
}
#[test]
fn testAnimationBeginTimePlanBranches() {
    assert_eq!(animation_begin(3., Some(5.)), (Some(3.), false));
    assert_eq!(animation_begin(0., Some(5.)), (Some(5.), true));
    assert_eq!(animation_begin(0., None), (None, false))
}
fn target(
    carrier: &'static str,
    layer: Option<&'static str>,
    flipped_parent: bool,
    holds_last_frame: bool,
) -> PlaybackTarget<'static, &'static str> {
    PlaybackTarget { carrier, layer, flipped_parent, holds_last_frame }
}
#[test]
fn testRejectedEventCallsCompletionWithoutMirroringOrForgetting() {
    let events = RefCell::new(vec![]);
    assert!(!play(
        &[target("a", Some("layerA"), true, false)],
        Some(|| events.borrow_mut().push("done")),
        || {
            events.borrow_mut().push("handle");
            false
        },
        |_, _, _| unreachable!(),
        || unreachable!()
    ));
    assert_eq!(*events.borrow(), ["handle", "done"])
}
#[test]
fn testFirstMirroredTargetClaimsCompletionAndNilLayersAreSkipped() {
    let e = RefCell::new(Vec::<String>::new());
    let mut captured = None;
    let done = || e.borrow_mut().push("done".into());
    let t = [
        target("nilLayer", None, true, false),
        target("first", Some("layer1"), false, false),
        target("second", Some("layer2"), true, true),
    ];
    assert!(play(
        &t,
        Some(done),
        || {
            e.borrow_mut().push("handle".into());
            true
        },
        |t, l, c| {
            e.borrow_mut().push(format!(
                "mirror:{}:{}:{}:{}:{}",
                t.carrier,
                l,
                t.flipped_parent,
                t.holds_last_frame,
                c.is_some()
            ));
            if let Some(c) = c {
                captured = Some(*c)
            }
            true
        },
        || e.borrow_mut().push("forget".into())
    ));
    assert_eq!(
        *e.borrow(),
        ["handle", "mirror:first:layer1:false:false:true", "mirror:second:layer2:true:true:false", "forget"]
    );
    captured.unwrap()();
    assert_eq!(e.borrow().last().unwrap(), "done")
}
#[test]
fn testUnplayedAndEmptyTargetsRunCompletionAfterForgetMirrors() {
    let t = [target("a", Some("layerA"), true, false), target("b", Some("layerB"), true, true)];
    for n in [2, 0] {
        let e = RefCell::new(Vec::<String>::new());
        assert!(!play(
            &t[..n],
            Some(|| e.borrow_mut().push("done".into())),
            || true,
            |t, _, c| {
                e.borrow_mut().push(format!("mirror:{}:{}", t.carrier, c.is_some()));
                false
            },
            || e.borrow_mut().push("forget".into())
        ));
        assert_eq!(*e.borrow(), ["mirror:a:true", "mirror:b:true", "forget", "done"][2 - n..])
    }
}
fn pointer(field: bool, field_scrolls: bool, presses: bool, releases: bool, blocks_scroll: bool) -> SlotPointer {
    SlotPointer { field, field_scrolls, presses, releases, blocks_scroll }
}
#[test]
fn testAFieldTakesThePointerBeforeTheSlot() {
    use Receiver::*;
    for (a, x, y) in [
        (pointer(true, false, true, true, false), Field, Field),
        (pointer(false, false, true, false, false), Slot, Next),
        (pointer(false, false, false, true, false), Next, Slot),
    ] {
        assert_eq!((a.press(), a.release()), (x, y))
    }
}
#[test]
fn testAModalStopsTheScrollBeforeItsField() {
    use Receiver::*;
    for (a, b, c, v) in [
        (true, true, true, Nobody),
        (true, true, false, Field),
        (true, false, false, Next),
        (false, false, false, Next),
    ] {
        assert_eq!(pointer(a, b, false, false, c).scroll(), v)
    }
}
fn rule(ignored: bool, takes_hits: bool, passes_background: bool) -> SlotHit {
    SlotHit { ignored, takes_hits, passes_background }
}
#[test]
fn testHitsGoThroughTheRulesInOrder() {
    let q = p(5., 5.);
    let hit = |r: SlotHit, a: Option<&dyn Fn(Point) -> bool>, route: Option<&dyn Fn(i32, Point) -> Option<i32>>, b| {
        r.target(0, q, a, route, |_| b)
    };
    let normal = || rule(false, true, false);
    let pass = || rule(false, true, true);
    assert_eq!(hit(rule(true, true, false), Some(&|_| true), None, Some(1)), None);
    assert_eq!(hit(rule(false, false, false), Some(&|v| v == q), None, Some(1)), Some(0));
    assert_eq!(hit(normal(), Some(&|_| false), None, Some(1)), None);
    assert_eq!(hit(rule(false, false, false), None, None, Some(1)), None);
    assert_eq!(hit(normal(), None, None, None), None);
    assert_eq!(hit(pass(), None, None, Some(1)), Some(1));
    assert_eq!(hit(pass(), None, None, Some(0)), None);
    assert_eq!(hit(normal(), None, None, Some(0)), Some(0));
    assert_eq!(hit(pass(), None, Some(&|v, x| (v == 0 && x == q).then_some(2)), Some(0)), Some(2));
    assert_eq!(hit(normal(), None, Some(&|_, _| None), Some(1)), None)
}
#[test]
fn testASlotIsNotSearchedWhenItsRuleDecidesAlone() {
    for ignore in [true, false] {
        rule(ignore, true, false).target(0, Point::default(), (!ignore).then_some(&|_| true), None, |_| unreachable!());
    }
}
#[test]
fn testASlotIsKeptWhileItIsInAWindow() {
    let a = Some(1);
    let b = Some(2);
    assert_eq!(kept(true, a, true), a);
    assert_eq!(kept(false, a, true), None);
    assert_eq!(kept(true, a, false), None);
    assert_eq!(mounted(b, false, a, true), None);
    assert_eq!(mounted(b, true, a, true), a);
    assert_eq!(mounted(b, true, a, false), b)
}
#[test]
fn testAMirrorTurnsAroundTheMiddle() {
    let size = s(200., 80.);
    assert_eq!(mirror(1., 1., size, Point::default()), Matrix::IDENTITY);
    for a in [Point::default(), p(0.5, 0.5), p(1., 0.25)] {
        let place = |x, y, sx, sy| {
            let m = mirror(sx, sy, size, a).0;
            p((x - 200. * a.x) * m[0] + m[12] + 200. * a.x, (y - 80. * a.y) * m[5] + m[13] + 80. * a.y)
        };
        assert_eq!(place(0., 10., -1., 1.), p(200., 10.));
        assert_eq!(place(30., 10., 1., -1.), p(30., 70.));
        assert_eq!(place(100., 40., -1., -1.), p(100., 40.))
    }
}
#[test]
fn testNestedBatchingAndDrainScheduling() {
    let mut a = Scheduler::default();
    assert!(!a.defers() && !a.pending() && !a.deliver(false, ()) && !a.defer(()));
    a.begin_frames();
    a.begin_frames();
    assert!(a.defers() && a.deliver(true, ()) && a.pending());
    let i = a.end_frames();
    assert!(!i.release_retired && !i.schedule_drain && i.timed.is_empty());
    let o = a.end_frames();
    assert!(o.release_retired && o.schedule_drain && !a.defers());
    assert!(a.deliver(false, ()) && a.finish_scheduled_drain());
    assert_eq!(a.take_deliveries(), (vec![(), ()], true));
    assert!(!a.pending() && !a.deliver(false, ()));
    assert_eq!(a.take_deliveries(), (vec![], false))
}
#[test]
fn testStagedIntraDrainHandoff() {
    let mut a = Scheduler::default();
    a.begin_frames();
    let mut order = vec![];
    assert!(a.schedule(1., "due"));
    for v in a.take_due(1.) {
        order.push(v);
        assert!(a.defer("frame"))
    }
    for v in a.take_frame() {
        order.push(v);
        assert!(a.enqueue_host(true, "host"))
    }
    for v in a.take_host() {
        order.push(v);
        assert!(a.deliver(true, "delivery"))
    }
    let (d, r) = a.take_deliveries();
    assert!(r);
    order.extend(d);
    assert_eq!(order, ["due", "frame", "host", "delivery"]);
    assert!(!a.pending())
}
#[test]
fn testHostWorkQueueingAndNestedFrameDecisions() {
    let mut a = Scheduler::default();
    assert!(!a.queues_host(true) && !a.enqueue_host(true, ()));
    a.begin_frames();
    assert!(!a.queues_host(false) && a.queues_host(true) && a.enqueue_host(true, ()));
    assert_eq!(a.enter(false, true), FrameDecision::TopLevel(true));
    assert!(a.queues_host(true));
    assert_eq!(a.enter(true, true), FrameDecision::Nested);
    a.exit();
    a.exit();
    a.take_host();
    assert!(!a.pending());
    assert_eq!(a.enter(false, true), FrameDecision::TopLevel(false));
    a.exit()
}
#[test]
fn testAnimationsEndWithTheirLastTrack() {
    let a = TimingTrack {
        repeat_count: 0.,
        repeat_duration: 0.,
        autoreverses: false,
        speed: 1.,
        start: Some(10.),
        duration: 0.5,
    };
    assert_eq!(end(&[], 10.), Some(10.));
    assert_eq!(
        end(&[TimingTrack { speed: 2., duration: 1., ..a }, TimingTrack { start: None, duration: 0.25, ..a }], 10.),
        Some(10.5)
    );
    for b in [
        TimingTrack { repeat_count: 1., ..a },
        TimingTrack { repeat_duration: 2., ..a },
        TimingTrack { autoreverses: true, ..a },
        TimingTrack { speed: 0., ..a },
    ] {
        assert_eq!(end(&[a, b], 10.), None)
    }
}
#[test]
fn testTimedWorkRunsInTheOrderItIsDue() {
    let mut a = Scheduler::default();
    assert!(!a.schedule(1., ""));
    a.begin_frames();
    assert!(a.schedule(10.5, "after") && a.schedule(10.1, "next"));
    assert_eq!(a.timed_count(), 2);
    let mut v = a.take_due(10.2);
    assert_eq!(v, ["next"]);
    assert_eq!(a.timed_count(), 1);
    let t = a.end_frames().timed;
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].due, 10.5);
    v.push(t[0].work);
    assert_eq!(v, ["next", "after"])
}
#[test]
fn equal_deadlines_stay_ordered_across_a_restored_prefix() {
    let mut scheduler = Scheduler::default();
    scheduler.begin_frames();
    scheduler.restore(vec![Timed { due: 7., work: 0 }, Timed { due: 3., work: 1 }]);
    for (work, due) in [(2, 2.), (3, 3.), (4, 9.), (5, 1.)] {
        assert!(scheduler.schedule(due, work));
    }
    assert_eq!(scheduler.take_due(3.), [5, 2, 1, 3]);
    assert_eq!(scheduler.timed_count(), 2);
    assert!(scheduler.take_due(6.).is_empty());
    let pending = scheduler.end_frames().timed;
    assert_eq!(pending, [Timed { due: 7., work: 0 }, Timed { due: 9., work: 4 }]);
    scheduler.begin_frames();
    assert!(scheduler.schedule(6., 6));
    assert_eq!(scheduler.take_due(6.), [6]);
}
#[test]
fn testTickBracketingLatch() {
    let mut a = Scheduler::default();
    assert!(!a.should_bracket_tick(false));
    a.finish_tick();
    assert!(a.should_bracket_tick(true));
    a.enter(true, true);
    a.exit();
    a.finish_tick();
    a.begin_frames();
    assert!(a.deliver(false, ()));
    assert!(a.should_bracket_tick(false));
    a.enter(true, true);
    a.exit();
    a.finish_tick();
    assert!(a.should_bracket_tick(false));
    a.finish_tick()
}
#[test]
fn testAnItemLeavesOnTheSecondFrameAfterItsRemoval() {
    let mut a = Retirement::default();
    assert!(a.turn(1., 1.).is_empty());
    a.retire(10);
    assert!(a.turn(2., 2.).is_empty());
    a.retire(20);
    assert_eq!(a.turn(3., 3.), [10]);
    assert_eq!(a.turn(4., 4.), [20]);
    assert!(a.is_empty() && a.turn(5., 5.).is_empty())
}
#[test]
fn testSeveralClocksTurnOneFrameOnce() {
    let mut a = Retirement::default();
    a.retire(10);
    assert!(a.turn(1., 1.).is_empty() && a.turn(1., 1.001).is_empty() && !a.is_empty());
    assert_eq!(a.turn(2., 1.008), [10])
}
#[test]
fn testStepsTurnItOnlyWhenNoClockDoes() {
    let mut a = Retirement::default();
    a.turn(1., 1.);
    a.retire(10);
    for t in [1.05, 1.2, 1.25] {
        assert!(a.turn_if_stalled(t, 0.1).is_empty())
    }
    assert_eq!(a.turn_if_stalled(1.4, 0.1), [10]);
    assert!(a.turn_if_stalled(2., 0.1).is_empty())
}
#[test]
fn testTakeAllEmptiesBothGenerationsInOrder() {
    let mut a = Retirement::default();
    a.retire(1);
    a.turn(1., 1.);
    a.retire(2);
    assert_eq!(a.take_all(), [1, 2]);
    assert!(a.is_empty() && a.take_all().is_empty())
}
