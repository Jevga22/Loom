use super::*;

fn item(id: &str, count: i64, color: i32) -> PieItem<i32> {
    PieItem { id: id.into(), count, look: color }
}

fn layout(width: f64, height: f64, stroke_width: f64) -> PieLayout {
    PieLayout { size: Size { width, height }, stroke_width }
}

fn close(actual: f64, expected: f64, accuracy: f64) {
    assert!((actual - expected).abs() <= accuracy, "{actual} differs from {expected} by more than {accuracy}");
}

#[test]
fn ease_in_out_endpoints_and_snap() {
    close(ease_in_out(0.), 0., 0.0001);
    close(ease_in_out(0.5), 0.5, 0.01);
    close(ease_in_out(0.99), 1., 0.0001);
    close(ease_in_out(1.), 1., 0.0001);
}

#[test]
fn simulation_advances_selection_and_radius() {
    let (selection, radius, count) = simulate(vec![0., 0.], vec![0., 0.], Some(0), 0.5);
    assert!(count > 1);
    assert_eq!(selection[0], 0.);
    close(selection[2], 0.5, 0.0001);
    close(radius[3], 0.5, 0.0001);
    let last = (count - 1) * 2;
    close(selection[last], 1., 0.0001);
    close(selection[last + 1], 0., 0.0001);
    close(radius[last], 0., 0.0001);
    close(radius[last + 1], 1., 0.0001);
}

#[test]
fn counts_start_at_the_mean_and_retarget_from_the_shown_value() {
    let items = [item("a", 10, 1), item("b", 30, 2)];
    let mut counts = CountUp::default();
    let shown = |items: &[PieItem<i32>], counts: &CountUp| {
        let (sectors, _) = layout(300., 200., 1.).sectors(items, counts.counts(), |_| 0.);
        sectors[0].count
    };
    counts.retarget(&items, &[]);
    assert_eq!(shown(&items, &counts), 20);
    counts.step(&items, 1).unwrap();
    assert_eq!(counts.counts()["a"].value, 19);
    assert_eq!(counts.counts()["b"].value, 21);
    let next = [item("b", 20, 2)];
    counts.retarget(&next, &items);
    assert_eq!(counts.counts(), &HashMap::from([("b".into(), PieCount { value: 21, time: 0. })]));
    counts.step(&next, 1).unwrap();
    counts.step(&next, 1).unwrap();
    assert!(counts.counts().is_empty());
    assert_eq!(shown(&next, &counts), 20);
}

#[test]
fn hit_and_tooltip_use_the_visible_slice_in_rectangular_bounds() {
    let layout = layout(300., 200., 1.);
    let edges = [0., PI / 4., 3. * PI / 4., 2. * PI];
    let slices =
        [0, 1, 2].map(|index| Sector { index, count: 1, start: edges[index], end: edges[index + 1], radius: 91. });
    let origin = layout.tooltip_origin(&slices[1]);
    assert_eq!(origin, Point { x: 150., y: 172. });
    assert_eq!(layout.sector_at(origin, &slices), Some(slices[1]));
    assert_eq!(layout.sector_at(Point { x: 150., y: 100. }, &slices), None);
    assert_eq!(layout.sector_at(origin, &[]), None);
}

#[test]
fn a_hit_is_inside_the_ring_and_finds_a_slice_past_a_full_turn() {
    let layout = layout(200., 200., 10.);
    let slices = [
        Sector { index: 0, count: 1, start: PI, end: 2. * PI, radius: 82. },
        Sector { index: 1, count: 1, start: 2. * PI, end: 3. * PI, radius: 82. },
    ];
    let hit = |y| layout.sector_at(Point { x: 100., y }, &slices).map(|s| s.index);
    for y in [100., 139., 183., 199.] {
        assert_eq!(hit(y), None, "{y}");
    }
    for y in [141., 160., 181.] {
        assert_eq!(hit(y), Some(1), "{y}");
    }
    assert_eq!(hit(40.), Some(0));
}

#[test]
fn radius_and_percentage_labels() {
    let layout = layout(300., 200., 1.);
    assert_eq!(layout.radius(1., 2), 86.);
    let radius = layout.radius(1., 1);
    assert_eq!(radius, 91.);
    let (font, point) = PieLayout::label(0., radius);
    assert_eq!(font, 11.);
    close(point.x, 167.228, 0.001);
    assert_eq!(point.y, 100.);
    assert_eq!(PieLayout::percentage(3, 100.), None);
    assert_eq!(PieLayout::percentage(4, 100.), Some(4));
    assert_eq!(PieLayout::percentage(1, 3.), Some(33));
    assert_eq!(PieLayout::percentage(3, 3.), None);
}

#[test]
fn the_total_sits_in_the_middle_of_the_hole() {
    assert_eq!(layout(100., 200., 1.).total_limit(), 40.);
    let frame = layout(100., 140., 1.).total_frame(Size { width: 31., height: 19. });
    assert_eq!(frame, Rect { x: 35., y: 61., width: 31., height: 19. });
}

#[test]
fn both_edges_of_the_ring_are_darker() {
    assert_eq!(SHADE_BRIGHTNESS, 0.96);
    assert_eq!(SHADE_STOPS.map(|s| s.0), [0.5, 0.65, 0.75, 0.85, 1.]);
    assert_eq!(SHADE_STOPS.map(|s| s.1), [1., 0., 0., 0., 1.]);
    for (place, amount) in
        [(0.2, 1.), (0.5, 1.), (0.575, 0.5), (0.65, 0.), (0.7, 0.), (0.85, 0.), (0.925, 0.5), (1., 1.), (1.2, 1.)]
    {
        assert!((shade_amount(place) - amount).abs() <= 1e-9, "{place}");
    }
}

#[test]
fn sectors_follow_each_other_and_skip_empty_items() {
    let items = [item("a", 1, 1), item("none", 0, 2), item("b", 3, 3)];
    let layout = layout(300., 200., 1.);
    let (sectors, total) = layout.sectors(&items, &HashMap::new(), |i| if i == 2 { 1. } else { 0. });
    assert_eq!(total, 4.);
    assert_eq!(sectors.iter().map(|s| s.index).collect::<Vec<_>>(), [0, 2]);
    assert_eq!(sectors.iter().map(|s| s.radius).collect::<Vec<_>>(), [91., 86.]);
    assert_eq!(sectors[0].start, PI / 3.);
    close(sectors[0].end, PI / 3. + PI / 2., 1e-9);
    assert_eq!(sectors[1].start, sectors[0].end);
    close(sectors[1].end, PI / 3. + 2. * PI, 1e-9);
    close(sectors[1].middle(), PI / 3. + 1.25 * PI, 1e-9);
    let counts = HashMap::from([("a".into(), PieCount { value: 3, time: 0. })]);
    assert_eq!(layout.sectors(&items, &counts, |_| 0.).1, 6.);
    assert!(layout.sectors::<i32>(&[], &HashMap::new(), |_| 0.).0.is_empty());
}

#[test]
fn the_count_up_runs_at_its_own_rate_and_lands() {
    let items = [item("a", 100, 1), item("b", 300, 2)];
    let (mut fast, mut slow) = (CountUp::default(), CountUp::default());
    fast.begin(&items, &[], 5.).unwrap();
    slow.begin(&items, &[], 5.).unwrap();
    assert!(fast.is_running());
    assert!(!fast.advance(&items, 5.001).unwrap());
    for frame in 1..=30 {
        fast.advance(&items, 5. + f64::from(frame) / 120.).unwrap();
    }
    assert!(slow.advance(&items, 5.25).unwrap());
    assert_eq!(fast.counts(), slow.counts());
    assert_eq!(fast.steps(), 16);
    assert!(slow.advance(&items, 60.).unwrap());
    assert!(!slow.is_running());
    assert!(!slow.advance(&items, 61.).unwrap());
}

#[test]
fn hover_shrinks_the_others_and_continues_from_the_shown_frame() {
    let mut hover = Hover::default();
    let ids = || vec!["a".into(), "b".into()];
    hover.retarget(ids(), None, 0.);
    assert!(!hover.is_running(0.));
    hover.retarget(ids(), Some("a"), 1.);
    assert!(hover.is_running(1.));
    assert_eq!(hover.frames(), 17);
    assert_eq!(hover.shrink(1, hover.frame(1.)), 0.);
    let middle = hover.shrink(1, hover.frame(1.05));
    assert!(middle > 0. && middle < 1.);
    assert_eq!(hover.shrink(0, hover.frame(9.)), 0.);
    assert_eq!(hover.shrink(1, hover.frame(9.)), 1.);
    let mut released = hover.clone();
    released.retarget(ids(), None, 9.);
    assert_eq!(released.frames(), 32);
    hover.retarget(vec!["b".into(), "c".into()], None, 1.05);
    assert_eq!(hover.shrink(0, 0), middle);
    assert_eq!(hover.shrink(1, 0), 0.);
    assert_eq!(hover.shrink(5, 0), 0.);
    hover.finish(1.05);
    assert!(!hover.is_running(1.05));
    assert_eq!(hover.frame(1.05), hover.frames() - 1);
}

#[test]
fn a_particle_is_where_its_key_frames_put_it() {
    let track = tracks().last().unwrap();
    let mut time = 0.;
    for life in &track.cycle {
        let start = track.at(time + 1e-6);
        let middle = track.at(time + life.duration() / 2.);
        close(start.1, 42., 0.001);
        close(middle.1, 76., 0.001);
        assert_eq!(middle.0.alpha, life.alpha);
        time += life.duration();
    }
    close(track.at(time + 0.5).1, track.at(0.5).1, 0.001);
    close(track.at(-0.5).1, track.at(time - 0.5).1, 0.001);
}
