use crate::{Frame, geometry::Edges};
use loom_runtime::display::MaskBand;

const STEPS: i32 = 12;

pub fn cut(band: MaskBand, area: Edges, scale: f64, placement: [f64; 2]) -> Vec<(Frame, f64)> {
    let mut result = Vec::new();
    visit(band, area, scale, placement, |edges, alpha| {
        result.push((edges.points(1.), alpha));
    });
    result
}

pub fn visit(band: MaskBand, area: Edges, scale: f64, [by, from]: [f64; 2], mut draw: impl FnMut(Edges, f64)) {
    if !area.positive() {
        return;
    }
    let mut left = area.left;
    for step in 0..=2 * STEPS {
        let at = band.center + band.reach * (f64::from(step) / f64::from(STEPS) - 1.);
        let right = ((at * by + from) * scale).round() / scale;
        if right > left && right < area.right {
            draw(Edges { left, right, ..area }, band.alpha(((left + right) / 2. - from) / by));
            left = right;
        }
    }
    draw(Edges { left, ..area }, band.alpha(((left + area.right) / 2. - from) / by));
}
