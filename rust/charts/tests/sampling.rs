use std::ops::Range;

use loom_charts::{
    BarBucket, ChartData, ChartKind, PlotInput, PlotLayout, Point, Series, Shape, Size, Span, decimate_bars,
    decimate_stacked, y_range,
};

fn timeline(count: usize) -> Vec<f64> {
    (0..count).map(|i| i as f64).collect()
}

fn chart(x: &[f64], rows: &[&[f64]]) -> ChartData {
    ChartData::new(x.to_vec(), rows.iter().map(|row| Series::new("", row.to_vec())).collect())
}

fn bounds(row: &[f64]) -> (f64, f64) {
    (row.iter().copied().reduce(f64::min).unwrap(), row.iter().copied().reduce(f64::max).unwrap())
}

#[test]
fn weighted_envelope_matches_visible_scale_and_keeps_source_columns() {
    let x: Vec<_> = (0..410).map(|i| f64::from(i * i)).collect();
    let (mut a, mut b, mut hidden) = (vec![8.0; x.len()], vec![4.0; x.len()], vec![0.0; x.len()]);
    a[3] = 900.0;
    (a[13], b[13]) = (20.0, 12.0);
    (a[17], b[17]) = (-1.0, 1.0);
    hidden[19] = 1000.0;
    b[405] = 900.0;
    let data = chart(&x, &[&a, &hidden, &b]);
    let weights = [0.5, 0.001, 1.0];
    let (left, _) = y_range(&data, ChartKind::StackedArea, &[], Some(&weights), 4..405, false).unwrap();
    let result = decimate_stacked(&data, &weights, 4..405, 16, false).unwrap();
    let bands: Vec<_> = result.bands().collect();
    assert_eq!(bounds(bands.last().unwrap()), (1.0, left.upper));
    assert_eq!(result.xs.first(), Some(&x[4]));
    assert_eq!(result.xs.last(), Some(&x[404]));
    assert_eq!(bands[0], bands[1]);
    for (column, coordinate) in result.xs.iter().enumerate() {
        let i = x.iter().position(|v| v == coordinate).unwrap();
        assert_eq!(bands[0][column], a[i].max(0.0) * 0.5);
        assert_eq!(bands[2][column], a[i].max(0.0) * 0.5 + b[i]);
    }
}

#[test]
fn percent_tracks_interior_boundary_not_largest_raw_total() {
    let x = timeline(401);
    let (mut a, mut b, mut c) = (vec![4.0; x.len()], vec![3.0; x.len()], vec![5.0; x.len()]);
    (b[9], c[9], b[13], c[13]) = (8.0, 0.0, 0.0, 8.0);
    (a[17], b[17], c[17]) = (400.0, 300.0, 500.0);
    let data = chart(&x, &[&a, &b, &c]);
    let result = decimate_stacked(&data, &[0.5], 0..x.len(), 17, true).unwrap();
    let peaks: Vec<_> = result.xs.iter().copied().filter(|&v| v == 9.0 || v == 13.0).collect();
    assert_eq!(peaks, [9.0, 13.0]);
    let bands: Vec<_> = result.bands().collect();
    assert_eq!(bounds(bands[1]), (20.0, 100.0));
    assert_eq!(bands[2], [100.0; 17]);
}

#[test]
fn single_series_preserves_zero_gap_and_spike_at_repeated_times() {
    let x = vec![8.0; 301];
    let mut values = vec![3.0; x.len()];
    (values[11], values[14]) = (90.0, -1.0);
    let data = chart(&x, &[&values]);
    for normalized in [false, true] {
        let result = decimate_stacked(&data, &[], 0..x.len(), 16, normalized).unwrap();
        let band = result.bands().next().unwrap();
        assert_eq!(bounds(band), (0.0, if normalized { 100.0 } else { 90.0 }));
        if !normalized {
            assert_eq!(band[..3], [3.0, 90.0, 0.0]);
        }
    }
}

#[test]
fn flat_stack_still_shows_changes_in_composition() {
    let x = timeline(401);
    let mut a = vec![5.0; x.len()];
    (a[19], a[22]) = (1.0, 9.0);
    let b: Vec<_> = a.iter().map(|v| 10.0 - v).collect();
    let result = decimate_stacked(&chart(&x, &[&a, &b]), &[], 0..x.len(), 16, false).unwrap();
    let bands: Vec<_> = result.bands().collect();
    assert_eq!(bounds(bands[0]), (1.0, 9.0));
    assert_eq!(bands[1], [10.0; 16]);
}

#[test]
fn every_interior_sample_can_set_the_envelope() {
    let x = timeline(137);
    for budget in [16, 17, 26, 73] {
        for i in 1..x.len() - 1 {
            let mut values = vec![4.0; x.len()];
            values[i] = if i % 2 == 0 { 0.0 } else { 11.0 };
            let result = decimate_stacked(&chart(&x, &[&values]), &[0.5], 0..x.len(), budget, false).unwrap();
            assert!(result.xs.contains(&x[i]), "missing sample {i} with budget {budget}");
        }
    }
}

#[test]
fn budgets_preserve_order_and_exact_sparse_output() {
    let x = timeline(135);
    let row: Vec<_> = x.iter().map(|v| v % 7.0).collect();
    let data = chart(&x, &[&row, &x]);
    for count in [1, 15, 16, 17, 18, 19, 34, 128] {
        let window = 3..count + 3;
        for budget in (0..=18).chain([31, 32, isize::MAX as usize, usize::MAX]) {
            let result = decimate_stacked(&data, &[], window.clone(), budget, false).unwrap();
            let expected = count.min(budget.max(16));
            assert_eq!(result.xs.len(), expected);
            assert_eq!(result.xs.first(), Some(&x[3]));
            assert_eq!(result.xs.last(), Some(&x[count + 2]));
            assert!(result.xs.windows(2).all(|pair| pair[0] < pair[1]));
            assert!(result.bands().all(|band| band.len() == result.xs.len()));
            if count == expected {
                assert_eq!(result.xs, x[window.clone()]);
            }
        }
    }
}

fn noisy(count: usize, mut state: u64) -> Vec<f64> {
    (0..count)
        .map(|_| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 58) as f64 - 9.0
        })
        .collect()
}

fn plain_samples(
    rows: &[&[f64]],
    weights: &[f64],
    window: Range<usize>,
    budget: usize,
    normalized: bool,
) -> Vec<usize> {
    if window.len() <= budget {
        return window.collect();
    }
    let pairs = (budget - 2) / 2;
    let interior = window.len() - 2 - budget % 2;
    let mut indices = vec![window.start];
    let mut start = window.start + 1;
    for pair in 0..pairs {
        let end = start + interior / pairs + usize::from(pair < interior % pairs);
        let mut boundaries = vec![Vec::new(); rows.len()];
        for i in start..end {
            let mut height = 0.0;
            for ((row, weight), boundary) in rows.iter().zip(weights).zip(&mut boundaries) {
                height += row[i].max(0.0) * weight;
                boundary.push(height);
            }
            if normalized && height > 0.0 {
                for boundary in &mut boundaries {
                    *boundary.last_mut().unwrap() /= height;
                }
            }
        }
        let spread = |boundary: &[f64]| {
            let (low, high) = bounds(boundary);
            high - low
        };
        let mut widest = boundaries.last().unwrap();
        if normalized || spread(widest) == 0.0 {
            for boundary in &boundaries {
                if spread(boundary) > spread(widest) {
                    widest = boundary;
                }
            }
        }
        if end - start > 2 && spread(widest) > 0.0 {
            let first = |value| start + widest.iter().position(|&v| v == value).unwrap();
            let (low, high) = bounds(widest);
            let (a, b) = (first(low), first(high));
            indices.extend([a.min(b), a.max(b)]);
        } else {
            indices.extend([start, end - 1]);
        }
        start = end;
    }
    indices.extend(start..window.end);
    indices
}

#[test]
fn long_stacks_keep_the_samples_of_a_plain_search() {
    let x = timeline(4400);
    let rows = [3, 4, 5, 6].map(|seed| noisy(x.len(), seed));
    let flat: Vec<_> = rows[0].iter().map(|v| v.max(0.0)).collect();
    let rest: Vec<_> = flat.iter().map(|v| 60.0 - v).collect();
    let cases: [(&[&[f64]], &[f64]); 3] = [
        (&[&rows[0], &rows[1], &rows[2], &rows[3]], &[1.0, 0.25, 0.5, 1.0]),
        (&[&flat, &rest], &[1.0, 1.0]),
        (&[&rows[1]], &[0.75]),
    ];
    for (values, weights) in cases {
        let data = chart(&x, values);
        for (window, budget) in [(0..4400, 16), (0..2600, 60), (7..2590, 901), (511..1537, 512), (900..1000, 200)] {
            for normalized in [false, true] {
                let result = decimate_stacked(&data, weights, window.clone(), budget, normalized).unwrap();
                let samples = plain_samples(values, weights, window.clone(), budget, normalized);
                let expected: Vec<_> = samples.iter().map(|&i| x[i]).collect();
                assert_eq!(
                    result.xs,
                    expected,
                    "{} rows, {window:?}, {budget} columns, normalized: {normalized}",
                    values.len()
                );
                let tops: Vec<f64> = samples
                    .iter()
                    .map(|&i| values.iter().zip(weights).map(|(row, weight)| row[i].max(0.0) * weight).sum())
                    .collect();
                let last = result.bands().last().unwrap();
                if normalized {
                    assert_eq!(last.len(), tops.len());
                    for (top, share) in tops.iter().zip(last) {
                        let expected = if *top > 0.0 { 100.0 } else { 0.0 };
                        assert!((share - expected).abs() <= 1e-9, "{share} != {expected}");
                    }
                } else {
                    assert_eq!(last, tops);
                }
            }
        }
    }
}

#[test]
fn bars_over_long_windows_keep_the_first_tallest_sample() {
    let x = timeline(4400);
    let rows = [11, 12, 13].map(|seed| noisy(x.len(), seed));
    let data = chart(&x, &[&rows[0], &rows[1], &rows[2]]);
    let totals: Vec<_> = (0..x.len()).map(|i| rows[0][i].max(0.0) + rows[2][i].max(0.0) * 0.5).collect();
    for (window, buckets) in [(0..4400, 8), (5..2597, 200), (100..2600, 2000)] {
        let bars = decimate_bars(&data, &[1.0, 0.001, 0.5], window.clone(), buckets, 1.0).unwrap();
        assert_eq!(bars.len(), buckets);
        let mut start = window.start;
        for bar in bars {
            let end = bar.x as usize + 1;
            let mut tallest = start;
            for i in start..end {
                if totals[i] > totals[tallest] {
                    tallest = i;
                }
            }
            assert_eq!(bar.index, tallest);
            assert_eq!(bar.values, [rows[0][bar.index].max(0.0), 0.0, rows[2][bar.index].max(0.0) * 0.5]);
            start = end;
        }
        assert_eq!(start, window.end);
    }
}

#[test]
fn stacked_range_finds_the_tallest_sum_in_every_block() {
    let alone = chart(&[0.0, 1.0], &[&[12.0, 12.0]]);
    for peak in [0_usize, 1, 62, 63, 64, 65, 127, 128, 190, 299] {
        let (mut a, mut b) = (vec![3.0; 300], vec![-4.0; 300]);
        (a[peak], b[peak]) = (6.0, 9.0);
        let data = chart(&timeline(300), &[&a, &b]);
        for window in [0..300, peak..peak + 1, peak.saturating_sub(1)..300] {
            let range = y_range(&data, ChartKind::StackedBars, &[], Some(&[0.5, 1.0]), window.clone(), false).unwrap();
            let reference = y_range(&alone, ChartKind::StackedBars, &[], None, 0..2, false).unwrap();
            assert_eq!(range.0, reference.0, "peak at {peak} in {window:?}");
        }
    }
}

#[test]
fn final_peak_survives_fractional_stride() {
    let mut values = vec![1.0; 15];
    values[14] = 90.0;
    let data = ChartData::new(timeline(15), vec![Series::new("A", values)]);
    let bars = decimate_bars(&data, &[0.5], 0..15, 11, 1.0).unwrap();
    assert_eq!(bars.len(), 11);
    assert_eq!(bars.last().unwrap(), &BarBucket { x: 14.0, width: 2.0, index: 14, values: vec![45.0] });
}

#[test]
fn offset_window_stops_before_larger_offscreen_peak() {
    let x = (0..19).map(|i| f64::from(i * 2)).collect();
    let mut values = vec![1.0; 19];
    (values[16], values[17]) = (20.0, 100.0);
    let data = ChartData::new(x, vec![Series::new("A", values)]);
    let bars = decimate_bars(&data, &[1.0], 2..17, 11, 2.0).unwrap();
    assert_eq!(bars.last().unwrap(), &BarBucket { x: 32.0, width: 4.0, index: 16, values: vec![20.0] });
}

fn assert_step_paths(columns: &[[f64; 4]]) {
    let column_x = [50.0, 50.2, 50.6, 50.9];
    let mut x = vec![1.0, 2.0];
    x.extend(column_x);
    x.extend((0..=100).map(|i| 60.0 + f64::from(i) * 0.4));
    let series = columns
        .iter()
        .map(|values| {
            let mut row = vec![8.0, 7.0];
            row.extend(values);
            row.resize(x.len(), 4.0);
            Series::new("", row)
        })
        .collect();
    let data = ChartData::new(x, series);
    let input = PlotInput {
        data: &data,
        kind: ChartKind::Step,
        size: Size { width: 100.0, height: 100.0 },
        scale: 1.0,
        range: Span::new(0.0, 1.0),
        left: Span::new(0.0, 10.0),
        right: None,
        weights: &vec![1.0; columns.len()],
        hovered: None,
        preview: false,
    };
    let mut order = Vec::new();
    PlotLayout::default()
        .paths(&input, |path| {
            order.push(path.series);
            let Shape::Line { points, stroke, .. } = path.shape else { panic!("expected a step line") };
            let starts = [0.0, 1.0, 2.0].into_iter().chain(column_x);
            let ends = [1.0, 2.0].into_iter().chain(column_x).chain([60.0]);
            let values = [8.0, 7.0].into_iter().chain(columns[path.series]).chain([4.0]);
            let expected: Vec<_> = starts
                .zip(ends)
                .zip(values)
                .flat_map(|((start, end), value)| {
                    let y = 100.0 - 10.0 * value;
                    [Point { x: start, y }, Point { x: end, y }]
                })
                .collect();
            assert!(stroke);
            assert!(points.len() < 2 * data.len());
            assert_eq!(points[..expected.len()], expected);
            assert_eq!(points.last(), Some(&Point { x: 100.0, y: 60.0 }));
        })
        .unwrap();
    assert_eq!(order, (0..columns.len()).collect::<Vec<_>>());
}

#[test]
fn single_series_preserves_step_across_sparse_gap_and_dense_column() {
    assert_step_paths(&[[3.0, 0.0, 5.0, 2.0]]);
}

#[test]
fn shared_columns_preserve_steps_and_each_series_extrema() {
    assert_step_paths(&[[3.0, 0.0, 5.0, 2.0], [4.0, 9.0, 1.0, 6.0]]);
}
