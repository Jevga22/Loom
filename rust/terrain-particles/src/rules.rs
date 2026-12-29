use crate::Error;
use std::ops::{Add, Div, Mul, Sub};

pub const MOST_KEYFRAMES: usize = 64;
pub const MINIMUM_BURST_DURATION: f64 = 0.02;
const SHORTEST_LIFE: f64 = 0.01;
const COORDINATE_LIMIT: f64 = 1e7;

fn min<T: PartialOrd>(first: T, second: T) -> T {
    if second < first { second } else { first }
}

fn max<T: PartialOrd>(first: T, second: T) -> T {
    if first <= second { second } else { first }
}

pub fn seed(id: &[u8]) -> u64 {
    id.iter().fold(0xcbf2_9ce4_8422_2325, |seed, &byte| {
        (seed ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

pub fn coordinate(value: f64) -> Option<f64> {
    (!value.is_nan()).then(|| value.clamp(-COORDINATE_LIMIT, COORDINATE_LIMIT))
}

pub fn radians(degrees: f64) -> f64 {
    degrees * std::f64::consts::PI / 180.0
}

pub fn duration(value: f64) -> Option<f64> {
    (value.is_finite() && value > 0.0).then_some(value)
}

pub fn burst_duration(value: f64, maximum: f64) -> Option<f64> {
    duration(value).map(|value| max(MINIMUM_BURST_DURATION, min(value, maximum)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub center: [f64; 2],
    pub size: [f64; 2],
}

impl Area {
    pub fn new(size: [f64; 2], placement: [Option<f64>; 4]) -> Self {
        let [x, y, width, height] = placement.map(|value| value.and_then(coordinate));
        Self {
            center: [size[0] * x.unwrap_or(0.5), size[1] * y.unwrap_or(0.5)],
            size: [
                size[0] * width.unwrap_or(1.0),
                size[1] * height.unwrap_or(1.0),
            ],
        }
    }

    pub fn circle(self, angle: f64, fraction: f64) -> [f64; 2] {
        let radius = self.size[0] / 2.0 * fraction;
        [
            self.center[0] + angle.cos() * radius,
            self.center[1] + angle.sin() * radius,
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellRates {
    pub birth_rate: f64,
    pub lifetime: f64,
    pub lifetime_range: f64,
}

impl CellRates {
    pub fn clamp(&mut self, max_duration: f64, max_life: Option<f64>) {
        self.birth_rate = max(0.0, self.birth_rate);
        self.lifetime = min(max(0.0, self.lifetime), max_duration);
        self.lifetime_range = min(max(0.0, self.lifetime_range), max_duration);
        if let Some(longest) = max_life {
            self.bound_life(longest);
        }
    }

    pub fn bound_life(&mut self, longest: f64) {
        let longest = longest as f32;
        let life = min(max(self.lifetime as f32, 0.0), longest);
        self.lifetime = f64::from(life);
        self.lifetime_range = f64::from(min(max(self.lifetime_range as f32, 0.0), longest - life));
    }
}

fn rate_scale_for<T>(live: T, limit: T) -> T
where
    T: PartialOrd + Div<Output = T> + From<u8>,
{
    if live > limit {
        limit / live
    } else {
        T::from(1)
    }
}

pub fn sprite_count(count: u64, cap: usize) -> u64 {
    if cap >= 1000 {
        return count;
    }
    let most = cap as u64 * 100;
    if count == 0 { most } else { count.min(most) }
}

pub fn sprite_rate(rate: f64, lifetime: f64, cap: f64) -> f64 {
    rate * rate_scale(rate * lifetime.max(SHORTEST_LIFE), cap)
}

pub fn sprite_strength(value: f64) -> f32 {
    value.clamp(-100., 100.) as f32
}

pub fn sprite_playback(playing: bool, next: bool, count: u64, requested: f64, archived: bool, rate: f64) -> Option<(bool, f64)> {
    (playing != next).then_some((next && count > 0 && (archived || requested > 0.), if next { rate } else { 0. }))
}

#[test]
fn sprite_limits_lower_the_rate_of_long_lives_and_count_of_untrusted_ones() {
    assert_eq!(sprite_rate(20., 2., 5000.), 20.);
    assert!((sprite_rate(1000., 3., 300.) - 100.).abs() < 1e-9);
    assert!((sprite_rate(60000., 0., 300.) - 30000.).abs() < 1e-6);
    assert_eq!(sprite_count(0, 5000), 0);
    assert_eq!(sprite_count(900000, 5000), 900000);
    assert_eq!(sprite_count(0, 300), 30000);
    assert_eq!(sprite_count(20, 300), 20);
    assert_eq!(sprite_count(900000, 300), 30000);
}

#[test]
fn sprite_playback_resets_only_finite_bursts_on_resume() {
    let mut playing = true;
    let mut update = |next, count, requested, archived| {
        let change = sprite_playback(playing, next, count, requested, archived, 150.);
        playing = next;
        change
    };
    assert_eq!(update(true, 30000, 0.5, false), None);
    assert_eq!(update(false, 30000, 0., false), Some((false, 0.)));
    assert_eq!(update(false, 30000, 0., false), None);
    assert_eq!(update(true, 30000, 0.5, false), Some((true, 150.)));
    assert_eq!(update(false, 30000, 0., false), Some((false, 0.)));
    assert_eq!(update(true, 30000, 0., false), Some((false, 150.)));
    assert_eq!(update(false, 30000, 0., true), Some((false, 0.)));
    assert_eq!(update(true, 30000, 0., true), Some((true, 150.)));
    assert_eq!(update(false, 0, 0., true), Some((false, 0.)));
    assert_eq!(update(true, 0, 0., true), Some((false, 150.)));
}

pub fn rate_scale(live: f64, limit: f64) -> f64 {
    rate_scale_for(live, limit)
}

pub fn rate_scale_f32(live: f32, limit: f32) -> f32 {
    rate_scale_for(live, limit)
}

fn rate_scale_from_spans<T>(cells: impl Iterator<Item = (T, T)>, limit: T, shortest_life: T) -> T
where
    T: Copy + PartialOrd + Add<Output = T> + Mul<Output = T> + Div<Output = T> + From<u8>,
{
    let live = cells.fold(T::from(0), |live, (rate, span)| {
        live + rate * max(span, shortest_life)
    });
    rate_scale_for(live, limit)
}

pub fn cell_rate_scale_from_spans(cells: impl Iterator<Item = (f64, f64)>, limit: f64) -> f64 {
    rate_scale_from_spans(cells, limit, SHORTEST_LIFE)
}

pub fn cell_rate_scale_from_spans_f32(cells: impl Iterator<Item = (f32, f32)>, limit: f32) -> f32 {
    rate_scale_from_spans(cells, limit, SHORTEST_LIFE as f32)
}

pub fn cell_rate_scale(
    cells: &[CellRates],
    limit: f64,
    mut span: impl FnMut(&CellRates) -> f64,
) -> f64 {
    cell_rate_scale_from_spans(
        cells.iter().map(|cell| (cell.birth_rate, span(cell))),
        limit,
    )
}

pub fn cell_rate_scale_f32(
    cells: &[CellRates],
    limit: f32,
    mut span: impl FnMut(&CellRates) -> f64,
) -> f32 {
    cell_rate_scale_from_spans_f32(
        cells
            .iter()
            .map(|cell| (cell.birth_rate as f32, span(cell) as f32)),
        limit,
    )
}

pub fn configure_cells(
    cells: &mut [CellRates],
    max_duration: f64,
    max_particles: f64,
    cell_limit: Option<usize>,
    max_life: Option<f64>,
    burst: Option<f64>,
    mut span: impl FnMut(&CellRates) -> f64,
) -> &mut [CellRates] {
    let count = cell_limit.unwrap_or(cells.len()).min(cells.len());
    let (cells, _) = cells.split_at_mut(count);
    for cell in &mut *cells {
        cell.clamp(max_duration, max_life);
    }
    let scale = cell_rate_scale(cells, max_particles, |cell| {
        burst.unwrap_or_else(|| span(cell))
    });
    if scale < 1.0 {
        for cell in &mut *cells {
            cell.birth_rate *= scale;
        }
    }
    cells
}

fn even_time(index: usize, count: usize) -> f64 {
    if count <= 1 {
        0.0
    } else {
        index as f64 / (count - 1) as f64
    }
}

pub fn even_times(times: &mut [f64]) {
    let count = times.len();
    for (index, time) in times.iter_mut().enumerate() {
        *time = even_time(index, count);
    }
}

fn normalize_time(latest: f64, value: f64) -> f64 {
    if value.is_finite() {
        max(latest, min(value, 1.0))
    } else {
        latest
    }
}

fn normalizer() -> impl FnMut(f64) -> f64 {
    let mut latest = 0.0;
    move |time| {
        latest = normalize_time(latest, time);
        latest
    }
}

pub fn normalize_times(times: impl Iterator<Item = f64>) -> impl Iterator<Item = f64> {
    times.map(normalizer())
}

pub fn normalized_times(times: &mut [f64]) {
    let mut normalize = normalizer();
    for time in times {
        *time = normalize(*time);
    }
}

fn sample_fraction_for<T>(start: T, end: T, progress: T) -> T
where
    T: Copy + PartialOrd + Sub<Output = T> + Div<Output = T> + From<u8>,
{
    let span = end - start;
    if span > T::from(0) {
        (progress - start) / span
    } else {
        T::from(1)
    }
}

pub fn sample_fraction(start: f64, end: f64, progress: f64) -> f64 {
    sample_fraction_for(start, end, progress)
}

pub fn sample_fraction_f32(start: f32, end: f32, progress: f32) -> f32 {
    sample_fraction_for(start, end, progress)
}

fn sample_segment_for<T>(
    count: usize,
    progress: T,
    mut time: impl FnMut(usize) -> T,
) -> Option<(usize, usize, T)>
where
    T: Copy + PartialOrd + Sub<Output = T> + Div<Output = T> + From<u8>,
{
    let last = count.checked_sub(1)?;
    let zero = T::from(0);
    if progress <= time(0) {
        return Some((0, 0, zero));
    }
    for index in 1..count {
        let end = time(index);
        if progress <= end {
            let fraction = sample_fraction_for(time(index - 1), end, progress);
            return Some((index - 1, index, fraction));
        }
    }
    Some((last, last, zero))
}

pub fn sample_segment(
    count: usize,
    progress: f64,
    time: impl FnMut(usize) -> f64,
) -> Option<(usize, usize, f64)> {
    sample_segment_for(count, progress, time)
}

pub fn sample_segment_f32(
    count: usize,
    progress: f32,
    time: impl FnMut(usize) -> f32,
) -> Option<(usize, usize, f32)> {
    sample_segment_for(count, progress, time)
}

pub fn segment(times: &[f64], progress: f64) -> Option<(usize, usize, f64)> {
    sample_segment(times.len(), progress, |index| times[index])
}

pub fn segment_f32(times: &[f32], progress: f32) -> Option<(usize, usize, f32)> {
    sample_segment_f32(times.len(), progress, |index| times[index])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorKeyframe {
    pub time: f64,
    pub rgba: [f64; 4],
}

pub fn prepare_keyframes(
    frames: &mut [ColorKeyframe],
    given_times: Option<&[f64]>,
) -> Result<(), Error> {
    let count = frames.len();
    if count == 0 || count > MOST_KEYFRAMES {
        return Err(Error::InvalidDimensions);
    }
    if let Some(times) = given_times.filter(|times| times.len() == count) {
        let mut latest = 0.0;
        for (frame, &time) in frames.iter_mut().zip(times) {
            latest = normalize_time(latest, coordinate(time).unwrap_or(0.0));
            frame.time = latest;
        }
    } else {
        for (index, frame) in frames.iter_mut().enumerate() {
            frame.time = even_time(index, count);
        }
    }
    inherit_clear_colors(frames);
    Ok(())
}

fn inherit_clear_colors(frames: &mut [ColorKeyframe]) {
    let visible = |frame: &ColorKeyframe| frame.rgba[3] > 0.0;
    let Some(first) = frames.iter().position(visible) else {
        return;
    };
    let mut previous = first;
    let mut next = first;
    for index in 0..frames.len() {
        if index == next {
            previous = next;
            let start = index + 1;
            next = frames[start..]
                .iter()
                .position(visible)
                .map_or(frames.len(), |offset| start + offset);
        } else if frames[index].rgba[3] == 0.0 {
            let nearest =
                if next == frames.len() || index.abs_diff(previous) <= index.abs_diff(next) {
                    previous
                } else {
                    next
                };
            let rgba = frames[nearest].rgba;
            frames[index].rgba[..3].copy_from_slice(&rgba[..3]);
        }
    }
}

pub fn fade(
    frames: &[ColorKeyframe],
    lifetime: f64,
) -> Option<(ColorKeyframe, Option<ColorKeyframe>)> {
    fade_frames(frames.iter().copied(), lifetime)
}

pub fn fade_frames(
    mut frames: impl Iterator<Item = ColorKeyframe>,
    lifetime: f64,
) -> Option<(ColorKeyframe, Option<ColorKeyframe>)> {
    let first = frames.next()?;
    let mut last = first;
    let mut peak = first;
    let mut peak_is_last = true;
    for frame in frames {
        peak_is_last = peak.rgba[3] < frame.rgba[3];
        if peak_is_last {
            peak = frame;
        }
        last = frame;
    }
    let start = if peak_is_last { first } else { peak };
    let span = max(last.time - start.time, 0.0) as f32 * max(lifetime as f32, SHORTEST_LIFE as f32);
    let speed = (span > 0.0).then(|| ColorKeyframe {
        time: f64::from(span),
        rgba: std::array::from_fn(|index| {
            f64::from((last.rgba[index] - start.rgba[index]) as f32 / span)
        }),
    });
    Some((start, speed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_uses_original_utf8_bytes() {
        assert_eq!(seed(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(seed(b"particle"), 0x614a_aac8_bd3d_97bf);
        assert_ne!(seed("é".as_bytes()), seed("e\u{301}".as_bytes()));
    }

    #[test]
    fn signed_zero_ties_keep_first_for_min_and_second_for_max() {
        for (first, second) in [(-0.0_f64, 0.0), (0.0, -0.0)] {
            assert_eq!(min(first, second).to_bits(), first.to_bits());
            assert_eq!(max(first, second).to_bits(), second.to_bits());
        }
    }

    #[test]
    fn times_keep_signed_zero_duplicates_and_skip_non_finite() {
        let mut times = [-0.0, f64::NAN, 0.75, 0.5, f64::INFINITY, 2.0];
        normalized_times(&mut times);
        assert_eq!(
            times.map(f64::to_bits),
            [-0.0_f64, -0.0, 0.75, 0.75, 0.75, 1.0].map(f64::to_bits)
        );
        even_times(&mut times[..1]);
        assert_eq!(times[0].to_bits(), 0);
        even_times(&mut times[..4]);
        assert_eq!(times[..4], [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0]);
    }

    #[test]
    fn segment_preserves_comparison_order_and_precision() {
        assert_eq!(segment(&[], 0.0), None);
        assert_eq!(segment(&[0.0], f64::NAN), Some((0, 0, 0.0)));
        assert_eq!(segment(&[0.0, 0.25, 0.25, 1.0], 0.25), Some((0, 1, 1.0)));
        assert_eq!(segment(&[f64::NAN, 1.0], 0.5), Some((0, 1, 1.0)));
        assert_eq!(segment_f32(&[0.0, 0.9], 0.7), Some((0, 1, 0.7_f32 / 0.9)));
    }

    #[test]
    fn callback_segments_produce_fractional_progress_in_both_precisions() {
        assert_eq!(
            sample_segment(2, 5.0, |index| [0.0, 10.0][index]),
            Some((0, 1, 0.5))
        );
        assert_eq!(
            sample_segment_f32(2, 5.0, |index| [0.0, 10.0][index]),
            Some((0, 1, 0.5))
        );
    }

    #[test]
    fn rate_scales_produce_fractional_results_in_both_precisions() {
        assert_eq!(rate_scale(10.0, 5.0), 0.5);
        assert_eq!(rate_scale_f32(10.0, 5.0), 0.5);
        assert_eq!(rate_scale(0.0, -1.0), f64::NEG_INFINITY);
        assert_eq!(rate_scale_f32(0.0, -1.0), f32::NEG_INFINITY);
    }

    #[test]
    fn cells_clamp_in_order_and_scale_only_the_selected_prefix() {
        let mut cells = [
            CellRates {
                birth_rate: 100.0,
                lifetime: 1.512_345_67,
                lifetime_range: 20.0,
            },
            CellRates {
                birth_rate: -1.0,
                lifetime: -5.0,
                lifetime_range: -10.0,
            },
        ];
        let excluded = cells[1];
        let configured =
            configure_cells(&mut cells, 10.0, 40.0, Some(1), Some(2.0), None, |cell| {
                cell.lifetime + cell.lifetime_range
            });
        assert_eq!(
            configured,
            &[CellRates {
                birth_rate: 20.0,
                lifetime: f64::from(1.512_345_7_f32),
                lifetime_range: f64::from(2.0 - 1.512_345_7_f32),
            }]
        );
        assert_eq!(cells[1], excluded);
    }

    #[test]
    fn keyframes_prefer_left_on_ties_and_reject_invalid_counts() -> Result<(), Error> {
        let color = |red, alpha| ColorKeyframe {
            time: 0.0,
            rgba: [red, 0.0, 0.0, alpha],
        };
        let clear = color(0.2, 0.0);
        let mut frames = [clear, color(1.0, 1.0), clear, color(0.0, 1.0), clear];
        prepare_keyframes(
            &mut frames,
            Some(&[0.0, 0.25, f64::NAN, f64::INFINITY, 0.75]),
        )?;
        assert_eq!(frames.map(|frame| frame.rgba[0]), [1.0, 1.0, 1.0, 0.0, 0.0]);
        assert_eq!(frames.map(|frame| frame.time), [0.0, 0.25, 0.25, 1.0, 1.0]);
        assert_eq!(
            prepare_keyframes(&mut [], None),
            Err(Error::InvalidDimensions)
        );
        let mut oversized = [clear; MOST_KEYFRAMES + 1];
        assert_eq!(
            prepare_keyframes(&mut oversized, None),
            Err(Error::InvalidDimensions)
        );
        assert_eq!(oversized, [clear; MOST_KEYFRAMES + 1]);
        Ok(())
    }

    #[test]
    fn fade_takes_first_peak_and_narrows_to_float_before_division() {
        let frame = |time, alpha| ColorKeyframe {
            time,
            rgba: [0.5, 0.0, 1.0, alpha],
        };
        let frames = [frame(0.0, 0.0), frame(0.4, 0.7), frame(1.0, 0.7)];
        let lifetime = 2.123_456_789;
        let span = 0.6_f32 * lifetime as f32;
        assert_eq!(
            fade(&frames, lifetime),
            Some((
                frames[1],
                Some(ColorKeyframe {
                    time: f64::from(span),
                    rgba: [0.0; 4],
                }),
            ))
        );
        assert_eq!(fade(&frames[..1], lifetime), Some((frames[0], None)));
        assert_eq!(fade(&[], lifetime), None);
    }
}
