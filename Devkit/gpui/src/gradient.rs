pub(crate) struct Stop {
    pub location: f32,
    pub color: [f32; 4],
}

pub(crate) fn interpolate(stops: &[Stop], t: f32) -> [f32; 4] {
    let upper = stops.partition_point(|s| s.location <= t);
    let lo = &stops[upper.saturating_sub(1)];
    let hi = &stops[upper.min(stops.len() - 1)];
    let f = if hi.location > lo.location {
        (t - lo.location) / (hi.location - lo.location)
    } else {
        0.
    };
    std::array::from_fn(|i| lo.color[i] + f * (hi.color[i] - lo.color[i]))
}
