#![forbid(unsafe_code)]

use loom_motion::effects;

pub(crate) fn blur_stops(output: &mut [f64]) -> bool {
    write(output, effects::GRADIENT_STOPS.iter().flat_map(|&(at, alpha)| [at, alpha]))
}

fn write(output: &mut [f64], values: impl Iterator<Item = f64>) -> bool {
    let mut written = 0;
    for value in values {
        let Some(slot) = output.get_mut(written) else { return false };
        *slot = value;
        written += 1;
    }
    written == output.len()
}
