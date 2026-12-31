use super::*;

const LINES: &str = r#"[["id": "a", "name": "Joined", "values": [1, 2, 3, 10]], ["id": "b", "name": "Left", "values": [4, 3, 2, 1]]]"#;

const TEN: &str = r#"[["id": "a", "values": [10, 20, 30, 40, 50, 60, 70, 80, 90, 100]], ["id": "b", "values": [5, 10, 15, 20, 25, 30, 35, 40, 45, 50]]]"#;

fn opened(
    [width, height]: [f64; 2],
    kind: &str,
    [x, lines]: [&str; 2],
    dual: bool,
    more: &str,
) -> Charts {
    Charts::open(
        width,
        height,
        &format!(
            r#"state range = [0, 1]
state visible = ["a", "b"]
state lines = {lines}
state x = {x}
state dual = {dual}
state loading = false
state kind = "{kind}"
Chart(type: kind, x: x, series: lines, range: range, visible: visible, dualAxis: dual, loading: loading{more})"#
        ),
    )
}

fn moving(kind: &str, more: &str) -> Charts {
    let mut charts = opened([400., 275.], kind, ["[1, 2, 3, 4]", LINES], false, more);
    charts.wait(1.);
    charts
}

fn ten(kind: &str) -> Charts {
    opened(
        [332., 275.],
        kind,
        ["[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]", TEN],
        false,
        "",
    )
}

fn fill(charts: &mut Charts, count: usize, top: f64) {
    let values = |part: f64| -> Vec<_> {
        let days = (1..=count).map(|day| day as f64 * top / (count as f64 * part));
        days.map(Input::Double).collect()
    };
    let x: Vec<_> = (0..count).map(|day| Input::Double(day as f64)).collect();
    let (a, b) = (values(1.), values(2.));
    let rows = [("a", &a), ("b", &b)]
        .map(|(id, values)| [("id", Input::Text(id)), ("values", Input::List(values))]);
    let lines = rows.each_ref().map(|row| Input::Record(row));
    let events = [
        Event::Set(SlotId(3), Input::List(&x)),
        Event::Set(SlotId(2), Input::List(&lines)),
    ];
    let step = charts.page.step(&events, &[], charts.surface, &mut Room);
    step.unwrap();
}

#[derive(Clone, Debug, PartialEq)]
struct Look {
    range: [f64; 2],
    weights: Vec<f64>,
    pops: Vec<f64>,
    left: [f64; 2],
    right: Option<[f64; 2]>,
}

fn look(charts: &Charts) -> Look {
    charts.part(0, |source, _, _| {
        let motion = source.motion.unwrap();
        let (left, right) = source.axes().unwrap();
        Look {
            range: [motion.range.lower, motion.range.upper],
            weights: motion.weights.clone(),
            pops: motion.pops.clone(),
            left: [left.lower, left.upper],
            right: right.map(|right| [right.lower, right.upper]),
        }
    })
}

fn choose(charts: &mut Charts, lower: f64, upper: f64) {
    charts.set(
        0,
        Input::List(&[Input::Double(lower), Input::Double(upper)]),
    );
}

fn moves(charts: &Charts) -> bool {
    charts.page.snapshot().unwrap().moves_on
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-12
}

fn chart_with_bound_range() -> Charts {
    chart_with_range(true)
}

fn chart_with_range(bound: bool) -> Charts {
    let binds = if bound { ", range: $range, visible: $visible" } else { "" };
    let legend = if bound { ", visible: $visible" } else { "" };
    let numbers = |value: fn(i64) -> i64| {
        (0..11)
            .map(|index| format!("{}.0", value(index)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let dates = numbers(|day| 1_704_067_200 + day * 86_400);
    let joined = numbers(|day| 100 * (day + 1));
    let left = numbers(|day| 10 * (day + 1));
    let surface = Surface {
        viewport: Size { width: 400., height: 340. },
        grid: Grid { backing: 2., ..Grid::default() },
        ..Surface::default()
    };
    Charts::open_on(surface, &format!(
        r##"state days = [{dates}]
state series = [
    ["id": "y0", "name": "Joined", "color": "#34C759", "values": [{joined}]],
    ["id": "y1", "name": "Left", "color": "#34C759", "values": [{left}]]
]
state range = [0.0, 1.0]
state visible = ["y0", "y1"]
on narrow() {{ range = [0.0, 0.5] }}
on widen() {{ range = [0.0, 1.0] }}
on trim() {{ range = [0.0, 0.99995] }}
on raise() {{ series[1].values = [90.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0, 110.0] }}
VStack(spacing: 0) {{
    Chart(type: .line, series: series, x: days{binds}).height(250).fillWidth()
    ChartPreview(type: .line, series: series, x: days{binds}).height(48).fillWidth()
    ChartLegend(series: series{legend}).fillWidth()
}}"##
    ))
}

fn change_range_at_next_frame(charts: &mut Charts, handler: &str) {
    charts.surface.now += 1. / 60.;
    charts.page.step(
        &[Event::Handler(handler, &[])],
        &[],
        charts.surface,
        &mut Room,
    ).unwrap();
}

#[test]
fn a_hidden_series_fades_while_the_scale_moves() {
    let mut charts = chart_with_bound_range();
    let marks = |charts: &Charts| plot(charts, 0).vertical.into_iter().map(|(_, label, ..)| label).collect::<Vec<_>>();
    let (before, labels) = (look(&charts), marks(&charts));
    charts.surface.now += 1. / 60.;
    charts.set(3, Input::List(&[Input::Text("y1")]));
    for _ in 0..3 {
        charts.wait(1. / 60.);
    }
    let middle = look(&charts);
    assert!(near(middle.weights[0], 0.40656965974059917) && middle.weights[1] == 1., "{middle:?}");
    assert!((middle.left[1] - 684.0332821433237).abs() < 1e-10 && middle.left[1] < before.left[1], "{middle:?}");
    assert_ne!(marks(&charts), labels);
    for _ in 0..90 {
        charts.wait(1. / 60.);
    }
    let after = look(&charts);
    assert_eq!(after.weights, [0., 1.]);
    assert!(after.left[1] < middle.left[1] && after.left[1] < 200., "{after:?}");
}

#[test]
fn a_drag_on_the_preview_follows_the_pointer_at_once_with_and_without_a_bound_range() {
    for bound in [true, false] {
        let mut charts = chart_with_range(bound);
        charts.down(at(384., 274.));
        charts.drag(at(200., 274.));
        charts.wait(1. / 60.);
        let dragged = look(&charts);
        assert_eq!((dragged.range, moves(&charts)), ([0., 0.5], false), "{bound}");
        charts.touch(Touch::Release { point: at(200., 274.), window_local: None, cancelled: false });
        for _ in 0..30 {
            charts.wait(1. / 60.);
        }
        assert_eq!(look(&charts).left, dragged.left, "{bound}");
    }
}

#[test]
fn a_page_range_slides_to_its_target() {
    let mut charts = chart_with_bound_range();
    change_range_at_next_frame(&mut charts, "narrow");
    assert_eq!(look(&charts).range, [0., 1.]);
    for _ in 0..3 {
        charts.wait(1. / 60.);
    }
    let shown = look(&charts);
    assert!(near(shown.range[1], 0.7032848298702995), "{shown:?}");
    assert!((shown.left[1] - 1054.9272448054494).abs() < 1e-10, "{shown:?}");
    let target = charts.part(0, |source, _, _| source.target_range().unwrap());
    assert_eq!([target.lower, target.upper], [0., 0.5]);
    for _ in 0..60 {
        charts.wait(1. / 60.);
    }
    assert_eq!(look(&charts).range, [0., 0.5]);
    assert!(!moves(&charts));
}

#[test]
fn a_small_page_range_change_arrives_at_once() {
    let mut charts = chart_with_bound_range();
    change_range_at_next_frame(&mut charts, "trim");
    assert_eq!(look(&charts).range, [0., 0.99995]);
    assert!(!moves(&charts));
}

#[test]
fn retargeting_reverses_the_shown_range_until_motion_is_reduced() {
    let mut charts = chart_with_bound_range();
    change_range_at_next_frame(&mut charts, "narrow");
    for _ in 0..3 {
        charts.wait(1. / 60.);
    }
    let middle = look(&charts).range[1];
    assert!((0.5..1.).contains(&middle));
    change_range_at_next_frame(&mut charts, "widen");
    let returning = look(&charts).range[1];
    assert!(returning > middle && returning < 1., "{middle} -> {returning}");
    charts.surface.reduces_motion = true;
    charts.wait(1. / 60.);
    assert_eq!(look(&charts).range, [0., 1.]);
    assert!(!moves(&charts));
}

#[test]
fn a_chart_that_stands_has_the_values_of_the_page() {
    for dual in [false, true] {
        let mut charts = opened([400., 275.], "line", ["[1, 2, 3, 4]", LINES], dual, "");
        let still = Look {
            range: [0., 1.],
            weights: vec![1., 1.],
            pops: vec![0., 0.],
            left: [0., 10.],
            right: dual.then_some([1., 5.]),
        };
        for _ in 0..3 {
            assert_eq!(look(&charts), still);
            assert!(!moves(&charts), "{dual}");
            charts.wait(0.02);
        }
    }
}

#[test]
fn the_first_picture_stands_still_and_later_ones_move() {
    let mut charts = ten("line");
    let scale = |charts: &Charts| -> Vec<_> {
        let marks = plot(charts, 0).vertical.into_iter();
        marks.map(|(_, label, ..)| label).collect()
    };
    let (first, marks) = (look(&charts), scale(&charts));
    assert_eq!(
        (&first.weights[..], first.left),
        (&[1., 1.][..], [0., 100.])
    );
    fill(&mut charts, 10, 100.);
    assert!(!moves(&charts));
    assert_eq!(
        (look(&charts), scale(&charts)),
        (first.clone(), marks.clone())
    );
    fill(&mut charts, 10, 1000.);
    assert!(moves(&charts));
    assert_eq!(look(&charts), first);
    assert_ne!(scale(&charts), marks);
    charts.settle();
    assert_eq!(look(&charts).left, [0., 1000.]);
    charts.surface.reduces_motion = true;
    fill(&mut charts, 10, 100.);
    assert!(!moves(&charts));
    assert_eq!((look(&charts), scale(&charts)), (first, marks));
}

#[test]
fn every_value_goes_a_part_of_its_way_that_depends_on_the_time() {
    let part = 1. - (-0.36_f64).exp();
    let mut charts = moving("line", "");
    give(
        &mut charts,
        &[("a", &[2, 10, 10, 20]), ("b", &[4, 3, 2, 2])],
    );
    choose(&mut charts, 0., 0.5);
    charts.settle();
    let start = Look {
        range: [0., 0.5],
        weights: vec![1., 1.],
        pops: vec![0., 0.],
        left: [0., 10.],
        right: None,
    };
    assert_eq!(look(&charts), start);
    choose(&mut charts, 0., 1.);
    charts.set(1, Input::List(&[Input::Text("a")]));
    assert_eq!((look(&charts), moves(&charts)), (start, true));
    charts.wait(0.);
    charts.wait(0.02);
    let shown = look(&charts);
    assert!(near(shown.range[1], 0.5 + 0.5 * part), "{shown:?}");
    assert!(near(shown.weights[1], 1. - part), "{shown:?}");
    assert!(near(shown.left[1], 10. + 10. * part), "{shown:?}");
    assert_eq!(
        (shown.range[0], shown.weights[0], shown.left[0]),
        (0., 1., 0.)
    );
    assert!(moves(&charts));
    let end = Look {
        range: [0., 1.],
        weights: vec![1., 0.],
        pops: vec![0., 0.],
        left: [0., 20.],
        right: None,
    };
    assert_eq!(arrive(&mut charts), end);
}

fn arrive(charts: &mut Charts) -> Look {
    let mut frames = 0;
    while moves(charts) {
        charts.wait(1. / 60.);
        frames += 1;
        assert!(frames < 60);
    }
    assert!(frames > 1);
    look(charts)
}

#[test]
fn a_part_of_two_axes_reaches_the_whole_chart_of_one_series() {
    let mut charts = opened([400., 275.], "line", ["[1, 2, 3, 4]", LINES], true, "");
    choose(&mut charts, 0.2, 0.4);
    charts.settle();
    let start = look(&charts);
    choose(&mut charts, 0., 1.);
    charts.set(1, Input::List(&[Input::Text("b")]));
    let end = Look {
        range: [0., 1.],
        weights: vec![0., 1.],
        pops: vec![0., 0.],
        left: [0., 7.5],
        right: Some([1., 4.]),
    };
    assert!(start.left != end.left && start.right != end.right);
    assert_eq!(arrive(&mut charts), end);
}

#[test]
fn a_long_pause_moves_a_chart_as_far_as_a_slow_frame() {
    let after = |time: f64| {
        let mut charts = moving("line", "");
        choose(&mut charts, 0., 0.5);
        charts.wait(0.);
        charts.wait(time);
        look(&charts)
    };
    assert_eq!(after(3.), after(0.05));
    assert_eq!(after(0.0001), after(0.001));
    assert_ne!(after(0.02), after(0.05));
}

#[test]
fn the_right_scale_appears_in_place_and_leaves_at_once() {
    let far = [("a", &[1, 2, 3, 4][..]), ("b", &[400, 300, 200, 100])];
    let mut charts = moving("line", "");
    give(&mut charts, &far);
    charts.settle();
    charts.set(4, Input::Bool(true));
    charts.wait(0.);
    charts.wait(0.016);
    assert!(moves(&charts));
    let shown = look(&charts);
    assert!(shown.left[1] > 4. && shown.left[1] < 400.);
    assert_eq!(shown.right, Some([100., 400.]));
    charts.set(4, Input::Bool(false));
    charts.wait(0.);
    charts.wait(0.016);
    assert!(moves(&charts));
    assert_eq!(look(&charts).right, None);
}

fn give(charts: &mut Charts, rows: &[(&str, &[i64])]) {
    let values: Vec<Vec<_>> = rows
        .iter()
        .map(|row| row.1.iter().copied().map(Input::Int).collect())
        .collect();
    let rows: Vec<_> = rows
        .iter()
        .zip(&values)
        .map(|(row, values)| [("id", Input::Text(row.0)), ("values", Input::List(values))])
        .collect();
    charts.set(
        2,
        Input::List(
            &rows
                .iter()
                .map(|row| Input::Record(row))
                .collect::<Vec<_>>(),
        ),
    );
}

#[test]
fn another_number_of_series_is_shown_at_once() {
    let mut charts = moving("line", "");
    charts.set(1, Input::List(&[Input::Text("a"), Input::Text("c")]));
    charts.settle();
    give(
        &mut charts,
        &[
            ("a", &[1, 2, 3, 4]),
            ("b", &[1, 2, 3, 4]),
            ("c", &[1, 2, 3, 4]),
        ],
    );
    assert_eq!(look(&charts).weights, [1., 0., 1.]);
    charts.settle();
    assert_eq!(look(&charts).weights, [1., 0., 1.]);
}

#[test]
fn a_new_range_slides_and_with_new_data_it_is_shown_at_once() {
    let values = [9, 8, 7, 6].map(Input::Int);
    let line = [("id", Input::Text("a")), ("values", Input::List(&values))];
    let other = [("id", Input::Text("b")), ("values", Input::List(&values))];
    let lines = [Input::Record(&line), Input::Record(&other)];
    let half = [Input::Double(0.), Input::Double(0.5)];
    for (data, shown) in [
        (None, [0., 1.]),
        (Some((2, Input::List(&lines))), [0., 0.5]),
        (Some((2, Input::List(&lines[..1]))), [0., 0.5]),
        (Some((6, Input::Text("step"))), [0., 0.5]),
    ] {
        let mut charts = moving("line", "");
        let events = [Some((0, Input::List(&half))), data];
        let events = events.into_iter().flatten();
        let events: Vec<_> = events
            .map(|(slot, value)| Event::Set(SlotId(slot), value))
            .collect();
        charts
            .page
            .step(&events, &[], charts.surface, &mut Room)
            .unwrap();
        let start = look(&charts);
        assert_eq!((start.range, start.left), (shown, [0., 10.]), "{data:?}");
        charts.wait(0.);
        charts.wait(0.02);
        assert_eq!(look(&charts).range == [0., 0.5], data.is_some());
        assert_ne!(look(&charts).left, start.left);
        let end = arrive(&mut charts);
        assert_eq!(end.range, [0., 0.5]);
        assert_ne!(end.left, start.left);
    }
}

#[test]
fn a_chart_goes_on_from_what_it_showed_before_it_was_loading() {
    let part = 1. - (-0.36_f64).exp();
    let changes: [(fn(&mut Charts), [f64; 2]); 2] = [
        (|charts| choose(charts, 0., 0.5), [0., 0.5]),
        (
            |charts| {
                give(
                    charts,
                    &[("a", &[10, 20, 30, 100]), ("b", &[40, 30, 20, 10])],
                )
            },
            [0., 1.],
        ),
    ];
    for (change, range) in changes {
        let mut charts = moving("line", "");
        let start = look(&charts);
        charts.set(5, Input::Bool(true));
        charts.settle_for(0.5);
        change(&mut charts);
        charts.settle_for(0.5);
        charts.set(5, Input::Bool(false));
        assert_eq!(look(&charts), start);
        assert!(moves(&charts));
        charts.wait(0.02);
        let next = look(&charts);
        let end = arrive(&mut charts);
        assert_eq!(end.range, range);
        assert_ne!(end.left, start.left);
        let reached = |from: f64, to: f64| from + (to - from) * part;
        assert!(near(next.range[1], reached(start.range[1], range[1])));
        assert!((next.left[1] - reached(start.left[1], end.left[1])).abs() < 1e-9);
    }
}

#[test]
fn a_motion_that_has_begun_goes_on_after_loading() {
    let mut charts = moving("line", "");
    choose(&mut charts, 0., 0.5);
    charts.wait(0.);
    charts.wait(0.02);
    let start = look(&charts).range[1];
    assert!(start < 1. && start > 0.5);
    charts.set(5, Input::Bool(true));
    charts.settle_for(0.5);
    charts.set(5, Input::Bool(false));
    let next = look(&charts).range[1];
    assert!(near(next, start + (0.5 - start) * (1. - (-0.9_f64).exp())));
    assert_eq!(arrive(&mut charts).range, [0., 0.5]);
}

#[test]
fn a_chart_moves_from_no_data_to_its_first_data_and_back() {
    let mut charts = opened([332., 275.], "line", ["[]", "[]"], false, "");
    charts.wait(1.);
    let empty = look(&charts);
    assert_eq!((empty.left, empty.weights.len()), ([0., 1.], 0));
    fill(&mut charts, 10, 100.);
    let first = look(&charts);
    assert_eq!((first.left, first.weights), ([0., 1.], vec![1., 1.]));
    let full = arrive(&mut charts);
    assert!(full.left[1] >= 100.);
    fill(&mut charts, 0, 100.);
    assert_eq!(look(&charts).left, full.left);
    assert_eq!(arrive(&mut charts).left, empty.left);
}

#[test]
fn a_slice_keeps_its_place_and_another_number_of_slices_is_shown_at_once() {
    let part = 1. - (-0.36_f64).exp();
    let mut charts = moving("pie", "");
    charts.set(1, Input::List(&["a", "b", "c"].map(Input::Text)));
    give(
        &mut charts,
        &[("a", &[1; 4]), ("b", &[1; 4]), ("c", &[1; 4])],
    );
    charts.settle();
    assert_eq!(look(&charts).pops, [0., 0., 0.]);
    charts.hover(148., 110.);
    charts.wait(0.);
    charts.wait(0.02);
    let pops = look(&charts).pops;
    assert!(near(pops[1], part) && moves(&charts), "{pops:?}");
    assert_eq!((pops[0], pops[2]), (0., 0.));
    give(
        &mut charts,
        &[("a", &[2; 4]), ("b", &[2; 4]), ("c", &[2; 4])],
    );
    assert_eq!(look(&charts).pops, pops);
    give(&mut charts, &[("a", &[1; 4]), ("b", &[1; 4])]);
    assert_eq!(look(&charts).pops, [1., 0.]);
}

#[test]
fn a_slice_stays_out_while_the_rest_settles_and_returns_without_a_pointer() {
    let mut charts = moving("pie", "");
    charts.hover(260., 150.);
    charts.settle();
    choose(&mut charts, 0., 0.9);
    let mut frames = 0;
    while moves(&charts) {
        charts.wait(1. / 60.);
        frames += 1;
        assert!(frames < 60);
        assert_eq!(look(&charts).pops, [0., 1.]);
    }
    assert!(frames > 1);
    charts.touch(Touch::Leave);
    assert!(moves(&charts));
    charts.settle();
    assert_eq!(look(&charts).pops, [0., 0.]);
}

#[test]
fn a_slice_under_the_pointer_moves_out_and_back() {
    let part = 1. - (-0.36_f64).exp();
    let mut charts = moving("pie", "");
    assert_eq!(look(&charts).pops, [0., 0.]);
    charts.hover(260., 150.);
    charts.wait(0.);
    charts.wait(0.02);
    assert!(
        near(look(&charts).pops[1], part) && moves(&charts),
        "{:?}",
        look(&charts)
    );
    charts.settle();
    assert_eq!(look(&charts).pops, [0., 1.]);
    charts.hover(20., 45.);
    charts.wait(0.);
    charts.wait(0.02);
    let back = look(&charts).pops[1];
    assert!(back > 0. && back < 1.);
    charts.settle();
    assert_eq!(look(&charts).pops, [0., 0.]);
}

#[test]
fn a_still_chart_and_reduced_motion_show_the_end_at_once() {
    for (kind, more, reduces) in [
        ("line", ", animated: false", false),
        ("line", "", true),
        ("line", ", animated: false", true),
        ("pie", ", animated: false", false),
        ("pie", "", true),
        ("pie", ", animated: false", true),
    ] {
        let mut charts = moving(kind, more);
        charts.surface.reduces_motion = reduces;
        charts.wait(0.);
        if kind == "pie" {
            charts.hover(260., 150.);
            charts.wait(0.);
            assert_eq!(look(&charts).pops, [0., 1.], "{more} {reduces}");
            charts.hover(20., 45.);
            charts.wait(0.);
            assert_eq!(look(&charts).pops, [0., 0.], "{more} {reduces}");
        } else {
            choose(&mut charts, 0., 0.5);
            charts.set(1, Input::List(&[Input::Text("b")]));
            charts.wait(0.);
            let shown = look(&charts);
            assert_eq!(
                (shown.range, &shown.weights[..]),
                ([0., 0.5], &[0., 1.][..]),
                "{more} {reduces}"
            );
        }
        assert!(!moves(&charts), "{kind} {more} {reduces}");
    }
}

fn day(charts: &Charts) -> Option<Vec<String>> {
    charts.part(0, |source, _, frame| {
        let tooltip = source
            .stroke_chart(frame, 1., false)
            .unwrap()?
            .overlay?
            .tooltip?;
        Some(
            tooltip
                .tooltip
                .rows
                .into_iter()
                .map(|row| row.label + " " + &row.value)
                .collect(),
        )
    })
}

const MIDDLE: Point = Point { x: 166., y: 140. };

#[test]
fn a_resting_pointer_names_what_lies_under_it_now() {
    let mut charts = moving("line", "");
    charts.hover(16., 200.);
    assert_eq!(day(&charts).unwrap(), ["Joined 1", "Left 4"]);
    charts.set(6, Input::Text("pie"));
    charts.settle();
    assert_eq!(day(&charts), None);
    charts.hover(260., 200.);
    assert_eq!(day(&charts).unwrap().len(), 1);
    charts.set(6, Input::Text("line"));
    charts.settle();
    assert_eq!(day(&charts).unwrap().len(), 2);
}

#[test]
fn a_new_range_under_a_resting_pointer_names_another_day() {
    for reduces in [true, false] {
        let mut charts = ten("line");
        charts.surface.reduces_motion = reduces;
        charts.hover(MIDDLE.x, MIDDLE.y);
        assert_eq!(day(&charts).unwrap(), ["a 50", "b 25"]);
        choose(&mut charts, 0.5, 0.9);
        assert_eq!(moves(&charts), !reduces);
        if !reduces {
            arrive(&mut charts);
        }
        assert_eq!(day(&charts).unwrap(), ["a 70", "b 35"], "{reduces}");
        let strip = charts.part(0, |source, _, frame| {
            source.stroke_preview(frame, 1., false).unwrap().unwrap()
        });
        assert_eq!((strip.lower, strip.upper), (0.5, 0.9));
        assert_eq!(look(&charts).range, [0.5, 0.9]);
    }
}

fn mark(charts: &Charts) -> f64 {
    charts.part(0, |source, _, frame| {
        let chart = source.stroke_chart(frame, 1., false).unwrap().unwrap();
        chart.overlay.unwrap().tooltip.unwrap().anchor_x - 16.
    })
}

#[test]
fn new_data_under_a_resting_pointer_names_its_own_day() {
    let mut charts = ten("line");
    charts.hover(MIDDLE.x, MIDDLE.y);
    assert!(near(mark(&charts), 300. * 4. / 9.));
    fill(&mut charts, 20, 100.);
    for _ in 0..2 {
        assert_eq!(day(&charts).unwrap(), ["a 50", "b 25"]);
        assert!(near(mark(&charts), 300. * 9. / 19.));
        charts.settle();
    }
    fill(&mut charts, 20, 200.);
    assert_eq!(day(&charts).unwrap(), ["a 100", "b 50"]);
    charts.touch(Touch::Leave);
    assert_eq!(day(&charts), None);
    fill(&mut charts, 20, 100.);
    charts.settle();
    assert_eq!(day(&charts), None);
}

#[test]
fn a_chart_that_gets_its_data_under_a_resting_pointer_shows_the_tooltip() {
    let mut charts = opened([332., 275.], "line", ["[]", "[]"], false, "");
    charts.hover(MIDDLE.x, MIDDLE.y);
    assert_eq!(day(&charts), None);
    fill(&mut charts, 10, 100.);
    assert_eq!(day(&charts).unwrap(), ["a 50", "b 25"]);
    let mut charts = ten("line");
    charts.set(5, Input::Bool(true));
    charts.hover(MIDDLE.x, MIDDLE.y);
    assert_eq!(shine(&charts).len(), 18);
    charts.set(5, Input::Bool(false));
    assert_eq!(day(&charts).unwrap(), ["a 50", "b 25"]);
}

#[test]
fn a_pointer_names_the_day_of_the_range_on_screen() {
    let five = [
        "[0, 10, 20, 30, 40]",
        r#"[["id": "a", "values": [1, 2, 3, 4, 5]]]"#,
    ];
    for (kind, range, named) in [
        ("line", [0.5, 1.], "a 4"),
        ("bars", [0., 1.], "a 3"),
        ("stackedBars", [0., 1.], "a 3"),
    ] {
        let mut charts = opened([132., 135.], kind, five, false, "");
        choose(&mut charts, range[0], range[1]);
        charts.settle();
        for _ in 0..2 {
            charts.hover(66., 70.);
            assert_eq!(day(&charts).unwrap()[0], named, "{kind}");
        }
        charts.hover(7., 70.);
        assert_eq!(day(&charts), None, "{kind}");
        charts.touch(Touch::Leave);
        assert_eq!(day(&charts), None, "{kind}");
    }
}

#[test]
fn a_pointer_on_a_moving_line_names_the_day_that_passes_under_it() {
    let mut charts = ten("line");
    choose(&mut charts, 0., 0.5);
    charts.settle();
    choose(&mut charts, 0.5, 1.);
    charts.hover(16., 140.);
    assert_eq!(day(&charts).unwrap(), ["a 10", "b 5"]);
    charts.wait(0.);
    charts.wait(0.05);
    assert_eq!(day(&charts).unwrap(), ["a 40", "b 20"]);
    arrive(&mut charts);
    charts.hover(316., 140.);
    assert_eq!(day(&charts).unwrap(), ["a 100", "b 50"]);
    for _ in 0..2 {
        charts.touch(Touch::Leave);
        assert_eq!(day(&charts), None);
    }
}

struct Stop {
    at: f64,
    x: f64,
    light: f64,
}

fn shine(charts: &Charts) -> Vec<Vec<Stop>> {
    let shown = charts.page.snapshot().unwrap();
    let scene = shown.display.drawing().unwrap();
    let shades = scene
        .commands
        .iter()
        .filter_map(|command| match &command.step {
            Step::Shade { shell, gradient } => Some((shell.frame, *gradient)),
            _ => None,
        });
    let bones = shades.map(|(bone, gradient)| {
        let stops = scene.gradients[gradient as usize]
            .stops
            .slice(&scene.stops)
            .unwrap();
        stops
            .iter()
            .map(|&(at, color)| Stop {
                at,
                x: bone.x + bone.width * at,
                light: (color[3] - 0.06) / 0.06,
            })
            .collect()
    });
    bones.collect()
}

fn sweep(charts: &Charts, size: (f64, f64)) -> f64 {
    let shown = charts.page.snapshot().unwrap();
    let mut commands = shown.display.drawing().unwrap().commands.iter();
    let first = commands.find_map(|command| match &command.step {
        Step::Shade { shell, .. } => Some((command.element, shell.frame)),
        _ => None,
    });
    let (element, bone) = first.unwrap();
    let sweep = shown.layout.chart_sweep(element, bone, size).unwrap();
    assert_eq!((sweep.channel, sweep.base, sweep.shine), (0., 0.06, 0.12));
    sweep.duration
}

fn loading(size: [f64; 2], reduces: bool, more: &str) -> Charts {
    let surface = Surface {
        viewport: Size {
            width: size[0],
            height: size[1],
        },
        reduces_motion: reduces,
        ..Surface::default()
    };
    let source =
        format!("Chart(type: .line, x: [1, 2, 3, 4], series: {LINES}, loading: true{more})");
    Charts::open_on(surface, &source)
}

#[test]
fn the_shine_crosses_the_loading_picture_once_in_its_time() {
    let mut charts = loading([400., 275.], false, "");
    assert_eq!(sweep(&charts, (400., 275.)), 1.35);
    let mut shown = 0.;
    for (time, middle) in [
        (0., -0.5),
        (0.0675, -0.4),
        (0.3375, 0.),
        (0.50625, 0.25),
        (0.675, 0.5),
        (1.0125, 1.),
        (1.2825, 1.4),
        (1.35, -0.5),
        (1.4175, -0.4),
        (14.175, 0.5),
    ] {
        charts.wait(time - shown);
        shown = time;
        assert_eq!(shine(&charts).len(), 18, "{time}");
        lit(&charts, 400., middle);
    }
}

fn lit(charts: &Charts, width: f64, middle: f64) {
    for stops in shine(charts) {
        let (left, right) = (stops[0].x, stops[stops.len() - 1].x);
        let bends = [-0.5, 0., 0.5]
            .map(|side| (middle + side) * width)
            .into_iter()
            .filter(|x| *x > left + 1e-9 && *x < right - 1e-9);
        let wanted: Vec<_> = [left].into_iter().chain(bends).chain([right]).collect();
        assert_eq!(stops.len(), wanted.len(), "{middle} {wanted:?}");
        for (stop, x) in stops.iter().zip(wanted) {
            let light = (1. - (x / width - middle).abs() * 2.).max(0.);
            assert!((stop.x - x).abs() < 1e-9, "{middle} {} {x}", stop.x);
            assert!(
                (stop.light - light).abs() < 1e-9,
                "{middle} {x} {} {light}",
                stop.light
            );
        }
    }
}

#[test]
fn the_shine_bends_where_it_enters_a_shape_and_leaves_it() {
    for (width, time, wanted) in [
        (140., 0., &[(0., 0.), (1., 0.)][..]),
        (140., 0.675, &[(0., 0.), (0.5, 1.), (1., 0.)]),
        (
            140.,
            0.50625,
            &[(0., 0.5), (0.25, 1.), (0.75, 0.), (1., 0.)],
        ),
        (140., 1.35, &[(0., 0.), (1., 0.)]),
        (
            100.,
            0.675,
            &[(0., 0.), (1. / 7., 0.), (0.5, 1.), (6. / 7., 0.), (1., 0.)],
        ),
        (1., 0.675, &[]),
    ] {
        let mut charts = loading([width, 275.], false, "");
        charts.wait(time);
        let bones = shine(&charts);
        let stops = bones.first().map_or(&[][..], |stops| &stops[..]);
        assert_eq!(stops.len(), wanted.len(), "{width} {time}");
        for (stop, &(at, light)) in stops.iter().zip(wanted) {
            assert!(
                near(stop.at, at) && near(stop.light, light),
                "{width} {time} {} {}",
                stop.at,
                stop.light
            );
        }
    }
}

#[test]
fn the_loading_picture_stands_still_without_motion() {
    for (more, reduces) in [("", false), ("", true), (", animated: false", false)] {
        let mut charts = loading([301., 338.], reduces, &format!(", skeletonSeries: 3{more}"));
        let stops = |charts: &Charts| -> Vec<Vec<_>> {
            let bones = shine(charts).into_iter();
            bones
                .map(|stops| stops.iter().map(|stop| (stop.at, stop.light)).collect())
                .collect()
        };
        let first = stops(&charts);
        assert_eq!(first.len(), 21, "{more} {reduces}");
        let stands = !more.is_empty() || reduces;
        let duration = if stands { 0. } else { 1.35 };
        assert_eq!(sweep(&charts, (301., 338.)), duration, "{more} {reduces}");
        charts.wait(0.4);
        assert_eq!(
            (stops(&charts) == first, moves(&charts)),
            (stands, !stands),
            "{more} {reduces}"
        );
        if stands {
            lit(&charts, 301., 0.5);
        } else {
            for reduced in [true, false] {
                charts.surface.reduces_motion = reduced;
                charts.wait(0.1);
                assert_eq!(moves(&charts), !reduced);
            }
        }
    }
}

#[test]
fn the_plot_fades_in_over_the_loading_picture_and_keeps_the_picked_series() {
    for (more, reduces) in [("", false), ("", true), (", animated: false", false)] {
        let mut charts = moving("line", more);
        charts.set(5, Input::Bool(true));
        charts.surface.reduces_motion = reduces;
        charts.settle_for(0.5);
        charts.set(1, Input::List(&[Input::Text("b")]));
        charts.set(5, Input::Bool(false));
        assert_eq!(charts.visible(0), [false, true]);
        let fades = |charts: &Charts| {
            let shown = charts.page.snapshot().unwrap();
            let commands = &shown.display.drawing().unwrap().commands;
            let element = commands
                .iter()
                .find(|command| matches!(command.step, Step::Control { .. }))
                .unwrap()
                .element;
            shown.layout.chart_placeholder(element).2
        };
        charts.wait(0.);
        assert_eq!(
            fades(&charts),
            (more.is_empty() && !reduces).then_some(0.),
            "{more} {reduces}"
        );
        if more.is_empty() && !reduces {
            charts.wait(0.05);
            assert!(fades(&charts).unwrap() > 0.05 / 0.22);
            charts.wait(0.2);
            assert_eq!(fades(&charts), None);
        }
    }
}

type Drawn = ([f64; 2], Option<[f64; 2]>, Vec<String>, Vec<Vec<[f64; 2]>>);

fn drawn(charts: &Charts) -> Drawn {
    let shown = look(charts);
    let right = plot(charts, 0).vertical.into_iter().filter(|tick| tick.2).map(|tick| tick.1).collect();
    let paths = charts.part(0, |source, _, frame| {
        let chart = source.stroke_chart(frame, 2., false).unwrap().unwrap();
        chart.strokes.iter().map(|(_, points)| points.iter().map(|p| [p.x, p.y]).collect()).collect()
    });
    (shown.left, shown.right, right, paths)
}

#[test]
fn changing_only_the_right_axis_replots_the_second_series_at_once() {
    let screen = |dual: bool| {
        let source = format!(
            r##"state dual = {dual}
state series = [["id": "a", "values": [0.0, 500.0, 1000.0]], ["id": "b", "values": [0.0, 100.0, 50.0]]]
on flip() {{ dual = !dual }}
VStack {{ Chart(type: .line, series: series, x: [1.0, 2.0, 3.0], dualAxis: dual).height(250).fillWidth() }}"##
        );
        let surface = Surface { viewport: Size { width: 400., height: 340. }, grid: Grid { backing: 2., ..Grid::default() }, ..Surface::default() };
        Charts::open_on(surface, &source)
    };
    for dual in [false, true] {
        let mut current = screen(dual);
        let (before, expected) = (drawn(&current), drawn(&screen(!dual)));
        assert_eq!(before.0, expected.0, "{dual}");
        assert_ne!(before.1, expected.1, "{dual}");
        assert_ne!(before.3.last(), expected.3.last(), "{dual}");
        change_range_at_next_frame(&mut current, "flip");
        let changed = drawn(&current);
        assert_eq!((changed.1, changed.2, changed.3), (expected.1, expected.2, expected.3), "{dual}");
        assert!(!moves(&current), "{dual}");
    }
}

#[test]
fn changed_values_are_drawn_at_once_within_the_same_scale() {
    let mut charts = chart_with_bound_range();
    let before = drawn(&charts).3;
    change_range_at_next_frame(&mut charts, "raise");
    assert_ne!(drawn(&charts).3, before);
    assert!(!moves(&charts));
}

#[test]
fn the_tooltip_of_a_chart_stands_on_device_pixels() {
    for (scale, x) in [(1., 60.), (1.25, 60.8), (1.5, 91. / 1.5), (2., 60.5)] {
        let mut charts = chart_with_bound_range();
        charts.surface.grid.backing = scale;
        charts.hover(53., 120.);
        charts.wait(1.);
        let left = charts.part(0, |source, _, frame| {
            let chart = source.stroke_chart(frame, scale, false).unwrap().unwrap();
            chart.overlay.unwrap().tooltip.unwrap().plan(frame.width, scale, |label, _| super::width(label)).x
        });
        assert!((left - x).abs() < 1e-9, "{scale}: {left}");
    }
}

fn share() -> Charts {
    let values = (1..=10).map(|value| format!("{value}.0")).collect::<Vec<_>>().join(", ");
    let days = (0..10).map(|day| format!("{}.0", 1_704_067_200 + day * 86_400)).collect::<Vec<_>>().join(", ");
    Charts::open(400., 250., &format!(
        r#"state days = [{days}]
state series = [["id": "y0", "name": "Joined", "values": [{values}]], ["id": "y1", "name": "Left", "values": [{values}]]]
state loading = false
state title = ""
on load() {{ loading = true }}
on ready() {{ loading = false }}
on rename() {{ title = "Views" }}
Chart(type: .percent, series: series, x: days, zoomToPie: true, loading: loading, title: title).height(250).fillWidth()"#
    ))
}

type Face = (bool, Vec<f64>);

fn faces(charts: &Charts) -> (Face, Option<(Option<Face>, f64)>, bool) {
    charts.part(0, |source, shown, frame| {
        let face = |source: &ChartSource<'_>| {
            let chart = source.stroke_chart(frame, 1., false).unwrap().unwrap();
            (source.shows_pie(), chart.sectors.iter().map(|sector| sector.slice.fraction).collect())
        };
        let element = shown.display.drawing().unwrap().commands.iter()
            .find(|command| matches!(command.step, Step::Control { .. }))
            .unwrap().element;
        let leaving = match shown.layout.chart_placeholder(element).2 {
            Some(progress) => Some((None, progress)),
            None => source.previous(shown.layout, element).map(|(old, progress)| (Some(face(&old)), progress)),
        };
        (face(source), leaving, source.zoomed_to_pie())
    })
}

#[test]
fn a_chart_fades_into_its_pie_and_back() {
    let mut charts = share();
    assert_eq!(faces(&charts).1, None);
    charts.click(at(200., 100.));
    assert!(faces(&charts).2);
    charts.wait(1.);
    charts.wait(0.1);
    let (current, leaving, _) = faces(&charts);
    let (old, progress) = leaving.unwrap();
    assert!(!old.unwrap().0 && current.0 && progress > 0. && progress < 1., "{progress}");
    charts.wait(0.9);
    let (pie, leaving, _) = faces(&charts);
    assert!(leaving.is_none() && !pie.1.is_empty());
    charts.click(at(24., 20.));
    assert!(!faces(&charts).2);
    charts.wait(1.);
    let (current, leaving, _) = faces(&charts);
    assert_eq!(leaving.unwrap().0, Some(pie));
    assert!(current.1.is_empty());
}

#[test]
fn the_chart_under_a_fade_takes_the_clicks() {
    let mut charts = share();
    charts.click(at(200., 100.));
    charts.wait(1.);
    charts.wait(0.1);
    charts.click(at(24., 20.));
    assert!(!faces(&charts).2);
}

#[test]
fn a_chart_fades_in_once_its_data_is_there_and_not_for_a_new_title_or_a_load() {
    let mut charts = share();
    charts.surface.now = 1.;
    charts.page.step(&[Event::Handler("rename", &[])], &[], charts.surface, &mut Room).unwrap();
    assert_eq!(faces(&charts).1, None);
    charts.surface.now = 2.;
    charts.page.step(&[Event::Handler("load", &[])], &[], charts.surface, &mut Room).unwrap();
    let shown = charts.page.snapshot().unwrap();
    let element = shown.layout.element(0).unwrap();
    let (loading, _, reveal) = shown.layout.chart_placeholder(element);
    assert_eq!((loading, reveal), (true, None));
    charts.surface.now = 3.;
    charts.page.step(&[Event::Handler("ready", &[])], &[], charts.surface, &mut Room).unwrap();
    charts.wait(0.1);
    assert!(matches!(faces(&charts).1, Some((None, _))));
    charts.wait(0.2);
    assert_eq!(faces(&charts).1, None);
}

#[test]
fn still_charts_and_reduced_motion_open_a_pie_at_once() {
    let mut still = Charts::open(400., 250., r#"Chart(type: .percent, series: [["values": [1, 2]], ["values": [2, 1]]], x: [1, 2], zoomToPie: true, animated: false).height(250).fillWidth()"#);
    still.click(at(200., 100.));
    still.wait(1.);
    assert_eq!(faces(&still).1, None);
    let mut reduced = share();
    reduced.surface.reduces_motion = true;
    reduced.wait(0.);
    reduced.click(at(200., 100.));
    reduced.wait(1.);
    let (_, leaving, zoomed) = faces(&reduced);
    assert!(zoomed && leaving.is_none());
}
