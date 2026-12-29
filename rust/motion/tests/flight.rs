#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_motion::{Point, Rect, Size, modal::*};
fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}
fn s(width: f64, height: f64) -> Size {
    Size { width, height }
}
fn close(x: f64, y: f64, accuracy: f64) {
    assert!((x - y).abs() <= accuracy, "{x} vs {y}")
}
const A: Rect = Rect::new(4., 8., 20., 40.);
const B: Rect = Rect::new(100., 200., 220., 140.);
const C: Rect = Rect::new(10., 20., 40., 30.);
const M: Rect = Rect::new(100., 50., 300., 400.);
const TARGET: Rect = Rect::new(110., 70., 280., 360.);
const SPRINGS: Springs = [Spring::new(20., 1.); 3];
const VIEW: Rect = Rect::new(0., 0., 500., 500.);
fn motion(open: bool) -> ModalMotion {
    ModalMotion::new(C, M, open, None, SPRINGS)
}
fn morph() -> Morph {
    Morph {
        control: C,
        content_size: M.size,
        anchor: p(0.25, 0.5),
        landing: None,
        style: ModalMorphStyle {
            corner_radius: 18.,
            control_corner_radius: 8.,
            control_corners: Corners::mask(15),
            border_width: 2.,
            background_alpha: Some(1.),
            has_control: true,
            shadow_opacity: 0.26,
        },
    }
}
fn channel(spring: Spring) -> Channel {
    Channel { from: 10., to: 50., spring, tolerance: 0.2, initial_velocity: -30. }
}
#[test]
fn testUnderdampedChannelCarriesInitialVelocityAndSettlesAfterOvershoot() {
    let c = channel(Spring::new(20.5, 0.82));
    assert_eq!(c.value(0.), 10.);
    assert_eq!(c.velocity(0.), -30.);
    close(c.value(0.1), 36.84034349331269, 1e-10);
    close(c.velocity(0.1), 251.16694161974942, 1e-10);
    close(c.settling_time(), 43. / 120., 1e-12);
    assert!(c.value(42. / 120.) > 50.2 && c.value(c.settling_time()) < 50.2)
}
#[test]
fn testDampingAtOrAboveOneUsesCriticalResponse() {
    for d in [1., 1.6] {
        let c = channel(Spring::new(22., d));
        close(c.value(0.1), 35.48478625453426, 1e-10);
        close(c.velocity(0.1), 218.50382829052242, 1e-10);
        close(c.settling_time(), 41. / 120., 1e-12)
    }
}
#[test]
fn testPlaybackCapsSlowMotionAndSnapsLastSampleToTarget() {
    let mut sp = springs(true);
    sp[0] = Spring::new(0.1, 1.);
    let m = ModalMotion::new(A, B, true, None, sp);
    assert_eq!(m.duration, 1.5);
    assert_eq!(m.playback(2.), (3., 361));
    assert_eq!(m.playback(0.).1, 2);
    let mut run = ModalMorphRun::new(true, false);
    assert_eq!(run.play_segment(m, 2.), (3., 361));
    assert_eq!(run.play_segment(m, 0.).1, 2);
    assert_eq!(elapsed(4., 3., 2.), 0.5);
    assert_eq!(elapsed(2., 3., 1.), 0.);
    assert_eq!(elapsed(4., 3., 0.), 10000.);
    assert_eq!(m.sample(0.).0, A);
    assert!(m.sample(0.99).0.mid_x() < B.mid_x());
    assert_eq!(m.sample(1.).0, B)
}
#[test]
fn testClosingFromPresentedFrameKeepsControlAsSizeOrigin() {
    let r = Rect::new(50., 80., 70., 115.);
    let m = ModalMotion::new(A, B, false, Some(r), springs(true));
    assert_eq!(m.sample(0.), (r, 0.5));
    assert_eq!(m.sample(1.), (A, 0.));
    let m = ModalMotion::transition(A, B, false, Some(r));
    assert_eq!(m.sample(0.), (r, 0.5));
    assert_eq!(m.sample(1.), (A, 0.))
}
#[test]
fn testSizeFractionIncludesOnePointChangesAndClampsProgress() {
    let f = |h| ModalMotion::new(A, Rect::new(0., 0., 20.5, h), true, None, springs(true));
    let m = f(39.);
    assert_eq!(m.size_fraction(20., 39.75), 0.25);
    assert_eq!(m.size_fraction(20., 38.), 1.);
    assert_eq!(m.size_fraction(20., 41.), 0.);
    assert_eq!(f(39.5).size_fraction(20., 40.), 1.)
}
#[test]
fn testRetargetPreservesAllFourVelocitiesAndSizeProgressUntilSettled() {
    let preset = [Spring::new(20.5, 0.82), Spring::new(22., 0.74), Spring::new(19., 0.76)];
    let m = ModalMotion::new(A, B, true, None, preset);
    let active = ModalMotion::transition(A, B, true, None);
    assert_eq!(active.duration, m.duration);
    assert_eq!(active.sample(0.125), m.sample(0.125));
    let target = Rect::new(-20., 90., 300., 180.);
    assert!(!m.can_retarget(B));
    assert!(!m.can_retarget(Rect::new(0., 0., 0.9, 1.)));
    assert!(!m.can_retarget(Rect::new(0., 0., 1., 0.9)));
    assert!(m.can_retarget(Rect::new(0., 0., 1., 1.)));
    let t = m.duration * 0.125;
    let (r, f) = m.sample(0.125);
    close(r.width(), 96.9512515198134, 1e-9);
    close(r.height(), 70.94645637620977, 1e-9);
    let next = m.retargeted(target, t, springs(true));
    for (a, b) in m.channels().iter().zip(next.channels()) {
        close(b.from, a.value(t), 1e-10);
        close(b.initial_velocity, a.velocity(t), 1e-10);
        close(b.value(0.), a.value(t), 1e-10);
        close(b.velocity(0.), a.velocity(t), 1e-10)
    }
    close(next.sample(0.).1, f, 1e-10);
    assert_eq!(next.sample(1.).0, target);
    let settled = m.retargeted(target, m.duration, springs(true));
    assert_eq!(settled.sample(0.), (B, 1.));
    assert!(settled.channels().iter().all(|c| c.velocity(0.) == 0.))
}
#[test]
fn testSmoothstepClampsAndStepsAtFirstEdgeForNonIncreasingEdges() {
    for (x, y) in [(1., 0.), (3., 0.15625), (7., 1.)] {
        assert_eq!(smoothstep(2., 6., x), y)
    }
    for end in [2., 1.] {
        assert_eq!(smoothstep(2., end, 1.5), 0.);
        assert_eq!(smoothstep(2., end, 2.), 1.)
    }
}
#[test]
fn testEveryOpeningAndClosingFrameKeepsThePictureShape() {
    for opening in [true, false] {
        for mask in 0..16 {
            for viewport in [None, Some(VIEW)] {
                let mut style = morph().style;
                style.control_corners = Corners::mask(mask);
                style.control_corner_radius = 23.25;
                let check = |f: ModalMorphFrame| {
                    assert_eq!(f.control_corner_radius, 23.25);
                    assert_eq!(
                        f.control_corners,
                        Corners {
                            bottom_left: mask & 1 != 0,
                            bottom_right: mask & 2 != 0,
                            top_left: mask & 4 != 0,
                            top_right: mask & 8 != 0
                        }
                    )
                };
                let mut player = ModalMorphPlayer::new(PlayerConfig {
                    opening,
                    control: C,
                    modal: M,
                    starting: None,
                    size: M.size,
                    style,
                    viewport,
                    reduced: false,
                })
                .unwrap();
                check(player.first().unwrap());
                for i in 0..=181 {
                    let tick = player.advance(i as f64 / 120.).unwrap();
                    check(tick.frame);
                    if i == 3 && opening {
                        check(player.retarget(TARGET, TARGET.size, 0.025).unwrap())
                    }
                    if tick.completed {
                        assert_eq!(tick.finish.is_some(), opening || viewport.is_some());
                        break;
                    }
                }
                assert!(player.advance(2.).is_none());
            }
        }
    }
}
#[test]
fn testAnOpeningMorphRunsFromTheControlToTheModal() {
    let frames: Vec<_> = morph().frames(&motion(true), 9).collect();
    assert_eq!(frames.len(), 9);
    let (a, b) = (frames[0], frames[8]);
    assert_eq!((a.fraction, b.fraction, a.rect, b.rect, a.radius, b.radius), (0., 1., C, M, 8., 18.));
    assert_eq!(
        (
            a.control_opacity,
            b.control_opacity,
            b.content_opacity,
            b.content_scale,
            b.content_position,
            b.background_opacity
        ),
        (1., 0., 1., 1., p(75., 200.), 1.)
    );
    assert!(frames.windows(2).all(|f| f[0].fraction < f[1].fraction && f[0].rect.width() <= f[1].rect.width()));
    assert!(frames.iter().all(|f| f.landing_offset.is_none()))
}
#[test]
fn testAClosingMorphRunsBackToTheControl() {
    let f: Vec<_> = morph().frames(&motion(false), 9).collect();
    assert_eq!((f[0].rect, f[8].rect, f[8].radius, f[8].control_opacity), (M, C, 8., 1.))
}
#[test]
fn testLayersAreCentredInTheMovingFrame() {
    let f = morph().frame(&motion(true), 1.);
    assert_eq!(f.position(p(0.5, 0.5)), p(250., 250.));
    assert_eq!(f.position(p(0., 0.)), M.origin);
    assert_eq!(f.position(p(1., 0.25)), p(400., 150.));
    assert_eq!(f.bounds(), Rect::new(0., 0., 300., 400.));
    assert_eq!(f.control_position(), p(150., 200.))
}
#[test]
fn testTheControlNeverGrowsPastItsOwnSizeOrTheFrame() {
    assert_eq!(morph().frame(&motion(true), 1.).control_bounds(), Rect::new(0., 0., 40., 30.));
    let narrow = Rect::new(0., 0., 12., 400.);
    let m = ModalMotion::new(C, narrow, true, None, SPRINGS);
    assert_eq!(
        Morph { content_size: narrow.size, anchor: Point::default(), ..morph() }.frame(&m, 1.).control_size,
        s(12., 30.)
    )
}
#[test]
fn testOnlyTheRoundCornersOfTheControlFollowItsRadius() {
    let mut a = morph();
    let m = motion(true);
    assert_eq!(a.frame(&m, 0.).radii, Corners::mask(15).radii(8., 0.));
    a.style.control_corners = Corners::mask(5);
    assert_ne!(a.style.control_corners, Corners::mask(15));
    assert_eq!(a.frame(&m, 0.).radii, Corners { bottom_left: 8., bottom_right: 0., top_right: 0., top_left: 8. });
    assert_eq!(a.frame(&m, 1.).radii, Corners::mask(15).radii(18., 0.))
}
#[test]
fn testTheShadowFadesWithATransparentBackground() {
    let shadow = |alpha| {
        let mut a = morph();
        a.style.background_alpha = alpha;
        a.frame(&motion(true), 1.).shadow_opacity
    };
    let solid = shadow(Some(1.));
    assert!(solid > 0.);
    close(shadow(Some(0.5)), solid / 2., 0.00001);
    assert_eq!(shadow(None), solid);
    assert_eq!(shadow(Some(0.)), 0.)
}
#[test]
fn testALiveControlTravelsWithTheFrameAndComesToRest() {
    let a = Morph { landing: Some(Landing::new(C, VIEW)), ..morph() };
    let m = motion(false);
    assert_eq!(a.frame(&m, 0.).landing_offset, Some(p(220., 215.)));
    assert_eq!(a.frame(&m, 1.).landing_offset, Some(Point::default()));
    close(a.frame(&m, 1.).dim_opacity, 0., 0.00001)
}
#[test]
fn testTheOffsetIsMeasuredWhereTheLiveControlIs() {
    let a = Morph { landing: Some(Landing::new(C.moved(7., -3.), VIEW)), anchor: Point::default(), ..morph() };
    let f = |t| a.converted_frame(&motion(false), t, |q| p(q.x + 7., q.y - 3.)).landing_offset;
    assert_eq!(f(0.), Some(p(220., 215.)));
    assert_eq!(f(1.), Some(Point::default()))
}
#[test]
fn testCoverageIsTheVisiblePartOfTheLandingPlace() {
    let l = |x| Landing::new(Rect::new(x, 0., 40., 20.), Rect::new(0., 0., 100., 100.));
    for (x, y, z) in [(0., 0., 1.), (80., 0., 0.5), (80., 90., 0.25), (400., 0., 0.)] {
        assert_eq!(l(0.).coverage(p(x, y)), z)
    }
    assert_eq!(l(0.).area, 800.);
    assert_eq!(l(-20.).area, 400.);
    assert_eq!(l(500.).area, 0.);
    assert_eq!(l(-20.).coverage(Point::default()), 1.);
    assert_eq!(l(500.).coverage(p(900., 0.)), 1.)
}
#[test]
fn testContentIsAtLeastOnePointLarge() {
    assert_eq!(content_size(s(0.5, -3.)), s(1., 1.));
    assert_eq!(content_size(s(30., 20.)), s(30., 20.))
}
#[test]
fn testDisplayedBoundsFollowACentredScaleOnly() {
    let b = Rect::new(0., 0., 80., 40.);
    let f = |t, v| displayed_bounds(b, b.size, p(v, v), t);
    assert_eq!(f([0.5, 0., 0., 0.75, 0., 0.], 0.5), Rect::new(20., 5., 40., 30.));
    assert_eq!(f([1.5, 0., 0., 1., 0., 0.], 0.5), Rect::new(-20., 0., 120., 40.));
    assert_eq!(f([0.5, 0., 0., 0.5, 0., 0.], 0.), b);
    assert_eq!(f([0.5, 0., 0., 0.5, 20., 10.], 0.), Rect::new(20., 10., 40., 20.));
    for t in [[-1., 0., 0., 1., 0., 0.], [0.9, 0.2, -0.2, 0.9, 0., 0.], [1., 0., 0., 1., 5., 0.]] {
        assert_eq!(f(t, 0.5), b)
    }
}
#[test]
fn testAMorphNeedsMotionContentAndBothPlaces() {
    let f = ModalMorphRun::can_start;
    assert!(f(false, true, C, M));
    assert!(!f(true, true, C, M));
    assert!(!f(false, false, C, M));
    for (w, h) in [(0.5, 20.), (20., 0.5)] {
        assert!(!f(false, true, Rect::new(0., 0., w, h), M))
    }
    for (w, h) in [(0., 20.), (20., 0.)] {
        assert!(!f(false, true, C, Rect::new(0., 0., w, h)))
    }
}
#[test]
fn testOnlyContentWithAVisiblePointMovesIntoTheMorph() {
    let f = ModalMorphRun::moves_content;
    assert!(f(s(1., 1.)));
    assert!(!f(s(0.5, 40.)));
    assert!(!f(s(40., 0.)))
}
fn finish(shows_modal: bool, removes_bubble: bool) -> Option<Finish> {
    Some(Finish { shows_modal, removes_bubble })
}
#[test]
fn testAnOpeningMorphFinishesOnceAndShowsTheModal() {
    let mut r = ModalMorphRun::new(true, false);
    let g = r.play(motion(true));
    assert!(r.is_opening());
    assert_eq!(r.stopped(g), Stop::Finishes);
    assert_eq!(r.finish(), finish(true, true));
    assert!(!r.is_opening());
    assert_eq!(r.stopped(g), Stop::Finishes);
    assert_eq!(r.finish(), None);
    assert_eq!(r.cancel(), None)
}
#[test]
fn testAClosingMorphKeepsItsLastFrameUntilTheOwnerRemovesIt() {
    let mut r = ModalMorphRun::new(false, false);
    let g = r.play(motion(false));
    assert!(!r.is_opening());
    assert_eq!(r.stopped(g), Stop::Waits);
    assert_eq!(r.cancel(), finish(false, false))
}
#[test]
fn testAMorphOntoALiveControlRemovesTheBubble() {
    let mut r = ModalMorphRun::new(false, true);
    let g = r.play(motion(false));
    assert_eq!(r.stopped(g), Stop::Finishes);
    assert_eq!(r.finish(), finish(false, true))
}
#[test]
fn testAnAnimationReplacedByARetargetDoesNotFinishTheMorph() {
    let mut r = ModalMorphRun::new(true, false);
    let g = r.play(motion(true));
    let n = r.retargeted(TARGET, SPRINGS, || 0.1).unwrap();
    assert_eq!(n.modal, TARGET);
    close(n.sample(0.).0.mid_x(), motion(true).channels()[0].value(0.1), 0.0001);
    let second = r.play(n);
    assert_eq!(r.stopped(g), Stop::Outdated);
    assert_eq!(r.stopped(second), Stop::Finishes)
}
#[test]
fn testACancelledMorphIgnoresItsAnimation() {
    let mut r = ModalMorphRun::new(true, false);
    let g = r.play(motion(true));
    assert_eq!(r.cancel(), finish(true, true));
    assert_eq!(r.stopped(g), Stop::Outdated)
}
#[test]
fn testOnlyARunningOpeningMorphIsRetargeted() {
    let no = |r: &ModalMorphRun, target| assert!(r.retargeted(target, SPRINGS, || unreachable!()).is_none());
    let mut r = ModalMorphRun::new(true, false);
    no(&r, TARGET);
    r.play(motion(true));
    no(&r, M);
    no(&r, Rect::new(0., 0., 0., 9.));
    r.finish();
    no(&r, TARGET);
    let mut r = ModalMorphRun::new(false, false);
    r.play(motion(false));
    no(&r, TARGET)
}
#[test]
fn testCGScreenRectFlipsYAgainstPrimaryHeightOrFallback() {
    let r = Rect::new(120., 200., 80., 40.);
    assert_eq!(cg_screen_rect(r, Some(900.)), Rect::new(120., 660., 80., 40.));
    assert_eq!(cg_screen_rect(r, None), Rect::new(120., 0., 80., 40.))
}
#[test]
fn testSnapshotPixelSizeRoundsAndRejectsZeroDimensions() {
    assert_eq!(snapshot_pixel_size(s(40.4, 20.6), 2.), Some((81, 41)));
    assert_eq!(snapshot_pixel_size(s(0., 20.), 2.), None);
    assert_eq!(snapshot_pixel_size(s(10., 0.1), 2.), None);
    for x in [f64::INFINITY, f64::NAN, f64::MAX, f64::NEG_INFINITY] {
        assert_eq!(snapshot_pixel_size(s(x, 40.), 2.), None)
    }
}
#[test]
fn testIsMostlyBlankChecksAlphaThresholdAcrossStridedRows() {
    let side = BLANK_SAMPLE_SIDE;
    let stride = side * 4 + 8;
    let mut pixels = vec![0; side * stride];
    let check = |p: &[u8]| is_mostly_blank(p, side, side, stride, BLANK_ALPHA_THRESHOLD);
    assert!(check(&pixels));
    pixels[3 * stride + 5 * 4 + 3] = 7;
    assert!(check(&pixels));
    pixels[7 * stride + 7 * 4 + 3] = 8;
    assert!(!check(&pixels));
    assert!(!check(&[0; 16]));
    for n in [0, usize::MAX] {
        assert!(!is_mostly_blank(&pixels, n, n, n, 8));
        assert!(!is_mostly_blank(&pixels, 1, n, usize::MAX, 8))
    }
}
fn node(depth: usize, w: f64, h: f64, layer_radius: f64) -> ShapeNode {
    ShapeNode { depth, size: s(w, h), layer_radius, ..Default::default() }
}
#[test]
fn testControlShapePrefersOverrideProviderAndLargestCoveredChild() {
    let resolve = |a: &[ShapeNode]| control_shape(a, 15, 0.7);
    assert_eq!(resolve(&[node(0, 0., 40., 10.)]), (0., 15));
    let covered = ShapeNode { provided: Some((14., 3)), ..node(1, 36., 36., 0.) };
    assert_eq!(resolve(&[node(0, 40., 40., 6.), node(1, 20., 20., 18.), covered]), (14., 3));
    for (r, x) in [(50., 10.), (-5., 0.)] {
        assert_eq!(resolve(&[ShapeNode { override_radius: Some(r), ..node(0, 30., 20., 0.) }]), (x, 15))
    }
    assert_eq!(resolve(&[ShapeNode { provided: Some((40., 3)), ..node(0, 24., 24., 0.) }]), (12., 3));
}
#[test]
fn testLargestCornerRadiusSkipsLayersThatCoverTooLittle() {
    let mut tree = [
        node(0, 0., 0., 6.),
        node(1, 60., 27., 13.),
        node(2, 40., 40., 20.),
        node(1, 90., 28., 8.),
        node(2, 28., 90., 11.),
    ];
    for (n, x) in [(1, 6.), (3, 6.), (5, 11.)] {
        assert_eq!(largest_corner_radius(&tree[..n], 28.), x)
    }
    tree[0].layer_radius = 12.;
    assert_eq!(largest_corner_radius(&[tree[0], tree[3], tree[4]], 28.), 12.)
}
#[test]
fn deep_and_malformed_trees() {
    let mut nodes: Vec<_> = (0..100000).map(|i| node(i, 40., 40., 1.)).collect();
    nodes[99999].layer_radius = 18.;
    assert_eq!(control_shape(&nodes, 15, 0.7), (18., 15));
    nodes[1].depth = usize::MAX;
    assert_eq!(control_shape(&nodes, 15, 0.7), (1., 15));
    assert_eq!(control_shape(&[], 15, 0.7), (0., 15))
}
#[test]
fn testModalSampleCoverageAndAnchoredContent() {
    let control = Rect::new(10., 20., 40., 40.);
    let modal = Rect::new(0., 0., 300., 400.);
    let mut a = Morph { control, landing: Some(Landing::new(control, Rect::new(110., 110., 100., 100.))), ..morph() };
    a.style.background_alpha = Some(0.5);
    a.style.border_width = 1.;
    let m = ModalMotion::new(control, modal, true, None, SPRINGS);
    let frames: Vec<_> = a.frames(&m, 2).collect();
    assert_eq!(frames.len(), 2);
    assert_eq!((frames[0].rect, frames[1].rect), (control, modal));
    assert_eq!((frames[0].radius, frames[1].radius), (8., 18.));
    close(frames[1].shadow_opacity, 0.13, 0.00001);
    assert_eq!(frames[1].content_position, p(75., 200.));
    let mut live = a;
    live.landing = Some(Landing::new(control, VIEW));
    let first = live.converted_frame(&m, 0., |_| p(900., 900.));
    assert_eq!(first.background_opacity, 1.);
}

#[test]
fn fractional_coordinates_keep_the_native_midpoint_and_covered_extent() {
    let origin = f64::from_bits(0x407360ea5ae26cf0);
    let height = f64::from_bits(0x405d5e2068f3c57b);
    let frame = Rect::new(10., origin, 0.3, height);
    let halfway = if cfg!(target_vendor = "apple") { 0x40770cae6800e59f } else { 0x40770cae6800e5a0 };
    assert_eq!(frame.mid_y().to_bits(), halfway);
    let landing = Landing::new(frame, Rect::new(0., 0., 2048., 2048.));
    let area =
        if cfg!(target_vendor = "apple") { ((10. + 0.3) - 10.) * ((origin + height) - origin) } else { 0.3 * height };
    assert_eq!(landing.area.to_bits(), area.to_bits());
}
