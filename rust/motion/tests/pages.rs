#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_motion::{Phase, Rect, pages::*};
fn stage() -> StageGeometry {
    StageGeometry { leading: 120., trailing: 30., ..StageGeometry::new(600.) }
}
fn metric(keep_left: f64, inset_left: f64, full_slide: bool) -> PageMetrics {
    PageMetrics { keep_left, inset_left, full_slide, ..Default::default() }
}
fn plan(a: PageMetrics, shift: Option<f64>) -> SwipeBackPlan {
    SwipeBackPlan::new(stage(), a, metric(0., 12., false), shift)
}
#[test]
fn testInsetSlotShiftAndInteractivePop() {
    let g = stage();
    assert_eq!(g.slot_width(), 450.);
    assert!((g.scaled(0.5) - 0.6).abs() <= 0.00001);
    let d = PageMetrics::default();
    assert_eq!(g.transition(true, d, d, 0., None, Some(80.)).outgoing_to, -80.);
    assert_eq!(
        g.transition(false, metric(0., 8., false), d, 90., Some(-50.), None),
        TransitionPlan { incoming_from: -50., incoming_to: 8., outgoing_from: 90., outgoing_to: 600. }
    );
    assert_eq!(g.page_x(8., 450., true), 142.)
}
#[test]
fn testSwipeUsesTheSameDepthAsRetreat() {
    let g = stage();
    let start = g.retreat(false, None);
    assert_eq!(start, -150.);
    let f = g.swipe(90., 8., start, false);
    assert_eq!((f.active_x, f.previous_x), (98., -120.));
    assert!((f.active_opacity - 0.7).abs() <= 0.00001)
}
#[test]
fn testCancelledSwipeReturnsBothPagesToWhereTheSwipeStarted() {
    for m in [
        PageMetrics::default(),
        metric(0., 8., false),
        metric(200., 4., false),
        metric(0., 0., true),
        metric(600., 0., false),
    ] {
        for shift in [None, Some(80.)] {
            let a = plan(m, shift);
            let f = a.frame(0.);
            assert_eq!(
                f,
                SwipeFrame {
                    active_x: a.active_rest_x,
                    previous_x: a.previous_rest_x(),
                    active_opacity: 1.,
                    travelled: 0.
                }
            );
            assert_eq!(a.frame(-40.), f)
        }
    }
}
#[test]
fn testPreviousPageStartsBehindTheActiveOneByDepthShiftOrItsWholeWidth() {
    let d = PageMetrics::default();
    assert_eq!(plan(d, None).previous_rest_x(), -138.);
    assert_eq!(plan(d, Some(80.)).previous_rest_x(), -68.);
    assert_eq!(plan(metric(0., 0., true), Some(80.)).previous_rest_x(), -438.)
}
#[test]
fn testPageThatKeepsItsLeftColumnLeavesThePreviousPageInPlace() {
    let a = plan(metric(200., 4., false), Some(80.));
    assert!(!a.covers_previous);
    assert_eq!(
        (a.active_rest_x, a.previous_rest_x(), a.frame(90.).previous_x, a.frame(90.).active_x),
        (204., 12., 12., 294.)
    );
    let b = SwipeBackPlan::new(stage(), metric(600., 4., false), PageMetrics::default(), None);
    assert!(b.covers_previous);
    assert_eq!(b.active_rest_x, 4.)
}
#[test]
fn testTravelStopsAtTheEdgeOfTheStage() {
    let a = plan(metric(0., 8., false), None);
    let f = a.frame(90.);
    assert_eq!((f.active_x, f.previous_x, f.travelled), (98., -108., 90.));
    assert!((f.active_opacity - 0.7).abs() <= 0.00001);
    assert_eq!(a.frame(900.), SwipeFrame { active_x: 600., previous_x: 12., active_opacity: 0., travelled: 592. })
}
#[test]
fn testAPushFadesTheIncomingBackdropInAndAPopFadesTheOutgoingOneOut() {
    for (push, d, page, opacity) in [(true, 0.3, Page::Incoming, 1.), (false, 0.6, Page::Outgoing, 0.)] {
        let s = Staging::new(push, false, d);
        assert_eq!(
            (s.incoming_backdrop, s.outgoing_backdrop, s.fade.0, s.fade.1),
            (Some(1. - opacity), Some(1.), page, opacity)
        );
        assert!((s.fade.2 - if push { 0.1 } else { 0.2 }).abs() <= 0.00001)
    }
}
#[test]
fn testAnInteractiveTurnLeavesTheBackdropsWhereTheFingerPutThem() {
    for push in [true, false] {
        let a = Staging::new(push, true, 0.3);
        assert_eq!(
            (a.incoming_backdrop, a.outgoing_backdrop, a.fade.0),
            (None, None, if push { Page::Incoming } else { Page::Outgoing })
        )
    }
}
#[test]
fn testOnlyANewPushedPageIsParkedBeforeItIsAttached() {
    let push = Staging::new(true, false, 1.);
    assert!(push.parks_before_attach(false));
    assert!(!push.parks_before_attach(true));
    assert!(!Staging::new(false, false, 1.).parks_before_attach(false))
}
#[test]
fn testAPageFrameIsKeptPlacedOrAnimated() {
    let a = Rect::new(0., 40., 100., 200.);
    let b = Rect::new(0., 80., 100., 160.);
    assert_eq!(frame_step(a, a, true, true), Step::Keep);
    assert_eq!(frame_step(a, b, true, true), Step::Animate);
    assert_eq!(frame_step(a, b, true, false), Step::Place);
    assert_eq!(frame_step(a, b, false, true), Step::Place)
}
#[test]
fn testAHeaderChangeAnimatesOnlyWhatDiffersFromTheShownPage() {
    let b = Rect::new(0., 0., 100., 200.);
    assert_eq!(frame_change(10., b, 30., Rect::new(0., 0., 100., 240.)), (Some(10.), Some(b)));
    assert_eq!(frame_change(30., b.moved(0., 9.), 30., b), (None, None))
}
fn scroll(phase: Phase, x: f64, time: f64) -> Scroll {
    Scroll { phase, x, y: 0., time }
}
#[test]
fn testASwipeStartsOnlyWithAHorizontalFirstEvent() {
    for e in
        [scroll(Phase::CHANGED, 5., 0.), Scroll { y: 1., ..scroll(Phase::BEGAN, 5., 0.) }, scroll(Phase(5), 5., 0.)]
    {
        assert!(SwipeTracker::begin(e, true, false).is_none())
    }
    let e = scroll(Phase::BEGAN, 5., 0.);
    assert_eq!(SwipeTracker::begin(e, true, false).unwrap().direction, Direction::Back);
    assert_eq!(SwipeTracker::begin(e, true, true).unwrap().direction, Direction::Forward)
}
#[test]
fn testEachPhaseMovesEndsOrIgnoresTheSwipe() {
    let start = SwipeTracker::begin(scroll(Phase::BEGAN, 5., 0.), true, false).unwrap();
    let next = |s: SwipeTracker, e| s.advanced(e, true, false, 100., false);
    let a = next(start, Some(scroll(Phase::CHANGED, 10., 0.01))).unwrap();
    assert_eq!((a.phase, a.distance), (SwipePhase::Changed, 0.));
    let b = next(a, Some(scroll(Phase::CHANGED, 40., 0.02))).unwrap();
    assert_eq!(b.distance, 40.);
    let end = Some(scroll(Phase::ENDED, 0., 0.03));
    assert_eq!(next(b, end).unwrap().phase, SwipePhase::Committed);
    assert_eq!(next(a, end).unwrap().phase, SwipePhase::Cancelled);
    assert_eq!(
        b.advanced(Some(scroll(Phase::CANCELLED, 0., 0.03)), true, false, 100., true).unwrap().phase,
        SwipePhase::Cancelled
    );
    assert_eq!(next(b, None), Some(b.aborted()));
    assert_eq!(b.aborted().distance, 40.);
    for e in [scroll(Phase::STATIONARY, 0., 0.), scroll(Phase::BEGAN, 5., 0.), scroll(Phase::NONE, 5., 0.)] {
        assert!(next(b, Some(e)).is_none())
    }
}
#[test]
fn testHorizontalGestureDirectionUsesLayoutAndScrollInversion() {
    for (inv, rtl, expected) in [(true, false, 5.), (false, false, -5.), (true, true, -5.), (false, true, 5.)] {
        let x = SwipeTracker::finger_delta(5., inv, rtl);
        assert_eq!(x, expected);
        assert_eq!(SwipeTracker::new(x, 0.).direction, if expected > 0. { Direction::Back } else { Direction::Forward })
    }
    assert!(!SwipeTracker::begins(5., 1.));
    assert!(!SwipeTracker::begins(0., 0.));
    assert!(SwipeTracker::begins(-5., 0.))
}
#[test]
fn testHorizontalOwnershipReachesTheFirstActiveAncestor() {
    let consumed = |parent, x| SwipeTracker::is_consumed([false, parent], |active| active && x > 0.);
    assert!(!consumed(false, 5.));
    assert!(consumed(true, 5.));
    assert!(!consumed(true, 0.))
}
#[test]
fn testCancellationAndCompletedStatesPreserveMeasuredDistance() {
    let mut a = SwipeTracker::new(6., 0.);
    a.track(6., 0.02);
    assert!(a.moved());
    assert_eq!(a.distance, 0.);
    a.track(140., 0.04);
    let b = a.ending(400., 0.05, false, true);
    assert_eq!(b.phase, SwipePhase::Committed);
    let mut c = a.ending(400., 0.05, true, true);
    assert_eq!(c.phase, SwipePhase::Cancelled);
    assert_eq!(c, a.aborted());
    c.track(40., 0.06);
    c.settle(0.);
    assert_eq!(c.distance, 140.);
    assert_eq!(b.distance, c.distance)
}
#[test]
fn testShortFlingRequiresRecentVelocityInTheRequestedDirection() {
    for sign in [-1., 1.] {
        let mut s = SwipeTracker::new(5. * sign, 0.);
        s.track(5. * sign, 0.008);
        s.track(30. * sign, 0.016);
        s.track(30. * sign, 0.024);
        assert_eq!(s.distance, 60.);
        assert!(s.should_commit(800., 0.03, false, true));
        assert!(!s.should_commit(800., 0.2, false, true));
        assert!(!s.should_commit(800., 0.03, false, false))
    }
}
#[test]
fn testRunningChangeContinuesFromWhatIsOnScreen() {
    for (model, running, shown, start) in [
        (30., false, None, 30.),
        (30., false, Some(50.), 30.),
        (30., true, Some(50.), 50.),
        (30., true, None, 30.),
        (80., true, Some(50.), 50.),
    ] {
        assert_eq!(change(model, 80., running, || shown, 0.4, true), StageChange::Run(start, 80., 0.4))
    }
}
#[test]
fn testRestingValueIsNotReadFromTheScreen() {
    let mut reads = 0;
    for running in [false, true] {
        change(
            30.,
            80.,
            running,
            || {
                reads += 1;
                Some(50.)
            },
            1.,
            true,
        );
        assert_eq!(reads, i32::from(running))
    }
}
#[test]
fn testImmediateChangeStopsOnlyARunningOne() {
    for (d, a) in [(0.4, false), (0., true), (-1., true), (f64::NAN, true), (f64::INFINITY, true)] {
        assert_eq!(change(30., 80., false, || None, d, a), StageChange::Keep);
        for v in [30., 80.] {
            assert_eq!(change(v, 80., true, || Some(50.), d, a), StageChange::Stop)
        }
    }
}
#[test]
fn testChangeThatAlreadyShowsItsTargetStopsUnlessItWasHeadingThere() {
    assert_eq!(change(30., 80., true, || Some(80.), 0.4, true), StageChange::Stop);
    for run in [true, false] {
        assert_eq!(change(80., 80., run, || Some(80.), 0.4, true), StageChange::Keep)
    }
}
#[test]
fn testHeadersStackBelowWhatTheyReserveAndWhatTheyCover() {
    let mut h = HeaderRows::default();
    assert_eq!(h.overflow(), 0.);
    for (a, b, y, o) in [(40., 52., 0., 12.), (30., 10., 52., 0.), (20., 26., 70., 6.)] {
        assert_eq!(h.add(a, b), y);
        assert_eq!(h.overflow(), o)
    }
}
#[test]
fn testDismissedHeaderTravelsAboveTheStage() {
    for (y, v) in [(10., Some(50.)), (-10., Some(30.)), (-40., None), (-41., Some(-1.))] {
        assert_eq!(HeaderRows::dismissal(y, 40.), v)
    }
}
#[test]
fn testMovingAnExistingScreenAndReplacingAboveRoot() {
    let mut a = ScreenNavigation::new(0);
    assert_eq!(a.pop(), None);
    a.insert(1, 1);
    a.insert(2, 2);
    a.insert(1, 3);
    assert_eq!(a.screens(), &[0, 2, 1]);
    assert_eq!(a.replace(1, 0), [2]);
    assert!(!a.remove(2));
    assert_eq!(a.truncate(1), [1]);
    assert_eq!(a.screens(), &[0])
}
#[test]
fn testATurnLocksUntilItsScreenArrives() {
    let mut n = ScreenNavigation::new(0);
    assert_eq!(n.previous(), None);
    n.insert(1, 1);
    assert_eq!(n.previous(), Some(0));
    assert_eq!(n.displayed, 0);
    let t = n.begin(1);
    assert!(n.locked && !n.has_left(t) && !n.is_current(t));
    n.show(t);
    assert_eq!(n.displayed, 1);
    assert!(n.has_left(t) && n.is_current(t));
    n.unlock(t);
    assert!(!n.locked)
}
#[test]
fn testAnOlderTurnNeitherArrivesNorUnlocks() {
    let mut n = ScreenNavigation::new(0);
    let a = n.begin(1);
    n.show(a);
    let b = n.begin(2);
    assert!(!n.is_current(a));
    n.unlock(a);
    assert!(n.locked);
    n.show(b);
    assert!(n.is_current(b));
    let c = n.begin(1);
    n.show(c);
    assert!(!n.is_current(a) && n.is_current(c))
}
#[test]
fn testAReturnToTheSameScreenHasNotLeftIt() {
    let mut n = ScreenNavigation::new(0);
    let t = n.begin(0);
    n.show(t);
    assert!(!n.has_left(t) && n.is_current(t))
}
#[test]
fn testSectionsKeepSelectionByIdentity() {
    let mut s = SectionStack::default();
    s.insert(0, 0);
    s.insert(1, 1);
    s.select(1);
    s.insert(2, 0);
    assert_eq!(s.selected(), 2);
    s.move_item(2, 1);
    assert_eq!(s.items()[s.selected()], 1);
    assert_eq!(s.remove(1), Some(1));
    assert_eq!(s.items()[s.selected()], 0);
    s.remove(1);
    assert_eq!(s.selected(), 0);
}
#[test]
fn testSelectionFollowsAReplacementUntilTheStackIsEmptied() {
    let mut s = SectionStack::default();
    for i in 0..3 {
        s.insert(i, i)
    }
    s.select(1);
    s.replace(1, 9);
    s.select(usize::MAX);
    s.select(s.items().len());
    assert_eq!(s.items()[s.selected()], 9);
    s.remove(0);
    assert_eq!(s.selected(), 0);
    assert_eq!(s.items()[s.selected()], 9);
    s.remove(1);
    s.remove(0);
    assert_eq!(s.selected(), 0);
    s.insert(5, 0);
    assert_eq!(s.items()[s.selected()], 5)
}

#[test]
fn testAnImmediateFadeStopsAtTheTargetEvenIfItWasAlreadyHeadingThere() {
    for (duration, animated) in [(0., true), (-1., true), (1., false), (f64::NAN, true), (f64::INFINITY, true)] {
        assert_eq!(fade(1., 0., true, false, || None, 1., true), Fade::Animate { from: 1., to: 0., duration: 1. });
        assert_eq!(fade(0., 0., true, true, || Some(1.), duration, animated), Fade::Set { opacity: 0., stop: true })
    }
}
#[test]
fn testAnImmediateFadeChangesTheOpacityAtRest() {
    assert_eq!(fade(1., 0.5, true, false, || None, 0., true), Fade::Set { opacity: 0.5, stop: false })
}
#[test]
fn testAnAnimatedRequestKeepsAFadeAlreadyShowingItsTarget() {
    assert_eq!(fade(0., 0., true, true, || Some(0.), 1., true), Fade::Ignore)
}
#[test]
fn testAHeaderLeavesUpwardsUnlessItReturns() {
    let mut h = HeaderDepartures::default();
    assert_eq!(h.dismiss(5, 0., 40., true, 0.2, true), Departure::Slide { travel: 40., turn: 1 });
    assert!(h.keep(5));
    assert!(!h.completed(5, 1));
    h.dismiss(5, 0., 40., true, 0.2, true);
    assert!(h.completed(5, 2))
}
#[test]
fn testAnImmediateHeaderDismissalCancelsAnInFlightDeparture() {
    let mut h = HeaderDepartures::default();
    h.dismiss(5, 0., 40., true, 0.2, true);
    assert_eq!(h.dismiss(5, -40., 40., false, 0.2, true), Departure::Remove { stop: true });
    assert!(!h.completed(5, 1));
    assert!(!h.keep(5))
}
#[test]
fn testMoveWithNonFiniteTargetCallsCompletionWithFalse() {
    assert!(slide(24., f64::NAN, true, true, || unreachable!(), 0.5, true).is_none())
}
