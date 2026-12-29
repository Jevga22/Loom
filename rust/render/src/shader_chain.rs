use loom_pixels::taps;

pub const MAX_SIGMA: f32 = 40.;
pub const UNIFORM: usize = 140;
const SMALLEST: f32 = 0.01;
const TAPS: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pass {
    pub shader: bool,
    pub radius: [f32; 2],
    pub scale: [f32; 2],
    pub extends: bool,
    pub linear: bool,
    pub within: Option<[f32; 4]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blur {
    pub vertical: bool,
    pub sigma: f32,
    pub extends: bool,
    pub within: Option<[f32; 4]>,
    pub linear: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Shader(usize),
    Copy,
    Blur(Blur),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draw {
    pub kind: Kind,
    pub size: [usize; 2],
    pub into_target: bool,
    pub scale: f64,
    pub content_scale: f64,
}

fn larger(first: f32, second: f32) -> f32 {
    if second >= first { second } else { first }
}

fn smaller(first: f32, second: f32) -> f32 {
    if second < first { second } else { first }
}

fn side(target: usize, scale: f32) -> usize {
    ((target as f64 * f64::from(scale)).round() as usize).max(1)
}

impl Pass {
    fn shows(&self, scale: f32) -> bool {
        self.shader || larger(self.radius[0], self.radius[1]) * scale > SMALLEST
    }

    fn sigma(&self, current: [usize; 2], target: [usize; 2], scale: f32) -> f32 {
        let across = self.radius[0] * current[0] as f32 / target[0] as f32;
        let down = self.radius[1] * current[1] as f32 / target[1] as f32;
        larger(across, down) * scale
    }
}

impl Blur {
    pub fn uniform(&self) -> [f32; UNIFORM] {
        let taps = taps(self.sigma);
        let mut out = [0.; UNIFORM];
        out[0] = if self.vertical { 0. } else { 1. };
        out[1] = if self.vertical { 1. } else { 0. };
        out[2] = (taps.len() / 2) as f32;
        out[3] = if self.extends { 1. } else { 0. };
        for (slot, tap) in out[4..4 + TAPS].iter_mut().zip(&taps) {
            *slot = *tap;
        }
        if let Some(within) = self.within {
            out[4 + TAPS..8 + TAPS].copy_from_slice(&within);
        }
        out[8 + TAPS] = if self.linear { 1. } else { 0. };
        out
    }
}

pub fn within(rect: [f32; 4], size: [f64; 2]) -> Option<[f32; 4]> {
    if !(size[0] > 0. && size[1] > 0.) {
        return None;
    }
    let [wide, high] = [size[0] as f32, size[1] as f32];
    let left = larger(0., smaller(1., rect[0] / wide));
    let top = larger(0., smaller(1., rect[1] / high));
    let right = larger(left, smaller(1., (rect[0] + rect[2]) / wide));
    let bottom = larger(top, smaller(1., (rect[1] + rect[3]) / high));
    (right > left && bottom > top).then_some([left, top, right, bottom])
}

pub fn plan(passes: &[Pass], target: [usize; 2], size: [f64; 2], scale: f64) -> Vec<Draw> {
    let mut draws = Vec::new();
    let mut current = target;
    let narrow = scale as f32;
    let copy = |size, into_target| Draw { kind: Kind::Copy, size, into_target, scale, content_scale: scale };
    for (index, pass) in passes.iter().enumerate() {
        let last = index == passes.len() - 1;
        let scaled = [side(target[0], pass.scale[0]), side(target[1], pass.scale[1])];
        if pass.shader {
            draws.push(Draw {
                kind: Kind::Shader(index),
                size: scaled,
                into_target: last && scaled == target,
                scale: scale * scaled[0] as f64 / target[0] as f64,
                content_scale: scale * current[0] as f64 / target[0] as f64,
            });
            current = scaled;
            continue;
        }
        if !pass.shows(narrow) {
            continue;
        }
        while pass.sigma(current, target, narrow) > MAX_SIGMA && current[0] > 2 && current[1] > 2 {
            current = [(current[0] / 2).max(1), (current[1] / 2).max(1)];
            draws.push(copy(current, false));
        }
        let output = [current[0].min(scaled[0]), current[1].min(scaled[1])];
        let horizontal = Blur {
            vertical: false,
            sigma: pass.radius[0] * narrow * current[0] as f32 / target[0] as f32,
            extends: pass.extends,
            within: pass.within.and_then(|rect| within(rect, size)),
            linear: pass.linear,
        };
        let vertical = Blur {
            vertical: true,
            sigma: pass.radius[1] * narrow * current[1] as f32 / target[1] as f32,
            extends: pass.extends,
            within: None,
            linear: pass.linear,
        };
        draws.push(Draw { kind: Kind::Blur(horizontal), size: [output[0], current[1]], ..copy(output, false) });
        draws.push(Draw { kind: Kind::Blur(vertical), ..copy(output, last && output == target) });
        current = output;
    }
    if !passes.is_empty() && draws.last().is_none_or(|draw| !draw.into_target) {
        draws.push(copy(target, true));
    }
    draws
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blur(radius: [f32; 2], scale: [f32; 2]) -> Pass {
        Pass { radius, scale, ..Pass::default() }
    }

    fn shader(scale: [f32; 2]) -> Pass {
        Pass { shader: true, scale, ..Pass::default() }
    }

    fn drawn(passes: &[Pass], target: [usize; 2], scale: f64) -> Vec<Draw> {
        plan(passes, target, [target[0] as f64 / scale, target[1] as f64 / scale], scale)
    }

    fn blurs(draws: &[Draw]) -> Vec<Blur> {
        draws.iter().filter_map(|draw| if let Kind::Blur(blur) = draw.kind { Some(blur) } else { None }).collect()
    }

    fn sizes(draws: &[Draw]) -> Vec<[usize; 2]> {
        draws.iter().map(|draw| draw.size).collect()
    }

    fn kinds(draws: &[Draw]) -> Vec<Kind> {
        draws.iter().map(|draw| draw.kind).collect()
    }

    fn targets(draws: &[Draw]) -> Vec<bool> {
        draws.iter().map(|draw| draw.into_target).collect()
    }

    fn sigmas(draws: &[Draw]) -> Vec<f32> {
        blurs(draws).iter().map(|blur| blur.sigma).collect()
    }

    #[test]
    fn no_passes_draw_nothing() {
        assert!(drawn(&[], [100, 60], 1.).is_empty());
    }

    #[test]
    fn a_blur_at_full_size_ends_in_the_target() {
        let pass = Pass { extends: true, linear: true, ..blur([2., 3.], [1., 1.]) };
        let across = Blur { vertical: false, sigma: 4., extends: true, within: None, linear: true };
        let down = Blur { vertical: true, sigma: 6., ..across };
        assert_eq!(drawn(&[pass], [100, 60], 2.), [
            Draw { kind: Kind::Blur(across), size: [100, 60], into_target: false, scale: 2., content_scale: 2. },
            Draw { kind: Kind::Blur(down), size: [100, 60], into_target: true, scale: 2., content_scale: 2. },
        ]);
    }

    #[test]
    fn a_reduced_last_pass_is_copied_into_the_target() {
        assert_eq!(drawn(&[shader([0.5, 0.25])], [100, 60], 2.), [
            Draw { kind: Kind::Shader(0), size: [50, 15], into_target: false, scale: 1., content_scale: 2. },
            Draw { kind: Kind::Copy, size: [100, 60], into_target: true, scale: 2., content_scale: 2. },
        ]);
    }

    #[test]
    fn a_shader_reads_the_previous_pass_at_its_own_scale() {
        assert_eq!(drawn(&[shader([0.5, 0.5]), shader([1., 1.])], [100, 60], 2.), [
            Draw { kind: Kind::Shader(0), size: [50, 30], into_target: false, scale: 1., content_scale: 2. },
            Draw { kind: Kind::Shader(1), size: [100, 60], into_target: true, scale: 2., content_scale: 1. },
        ]);
    }

    #[test]
    fn a_blur_without_radius_is_skipped_and_the_result_still_reaches_the_target() {
        let none = blur([0.004, 0.], [1., 1.]);
        assert_eq!(kinds(&drawn(&[none], [100, 60], 1.)), [Kind::Copy]);
        let draws = drawn(&[shader([1., 1.]), none], [100, 60], 1.);
        assert_eq!(kinds(&draws), [Kind::Shader(0), Kind::Copy]);
        assert_eq!(targets(&draws), [false, true]);
    }

    #[test]
    fn a_wide_blur_halves_the_picture_until_its_sigma_fits() {
        let draws = drawn(&[blur([100., 50.], [1., 1.])], [400, 200], 1.);
        assert_eq!(sizes(&draws), [[200, 100], [100, 50], [100, 50], [100, 50], [400, 200]]);
        assert_eq!(targets(&draws), [false, false, false, false, true]);
        assert_eq!(sigmas(&draws), [25., 12.5]);
    }

    #[test]
    fn halving_stops_at_two_pixels() {
        let draws = drawn(&[blur([100., 100.], [1., 1.])], [400, 5], 1.);
        assert_eq!(draws[0].size, [200, 2]);
        assert_eq!(draws.iter().filter(|draw| draw.kind == Kind::Copy).count(), 2);
        assert_eq!(sigmas(&draws), [50., 40.]);
    }

    #[test]
    fn a_reduced_blur_shrinks_one_axis_per_direction() {
        let draws = drawn(&[blur([4., 4.], [0.5, 0.5]), blur([4., 4.], [1., 1.])], [100, 60], 1.);
        assert_eq!(sizes(&draws), [[50, 60], [50, 30], [50, 30], [50, 30], [100, 60]]);
        assert_eq!(sigmas(&draws), [4., 4., 2., 2.]);
    }

    #[test]
    fn only_the_horizontal_direction_carries_the_rectangle() {
        let pass = Pass { extends: true, within: Some([25., 15., 50., 90.]), ..blur([2., 2.], [1., 1.]) };
        let held: Vec<_> = blurs(&drawn(&[pass], [100, 60], 1.)).iter().map(|blur| blur.within).collect();
        assert_eq!(held, [Some([0.25, 0.25, 0.75, 1.]), None]);
        assert_eq!(within([120., 0., 10., 10.], [100., 60.]), None);
        assert_eq!(within([0., 0., 10., 10.], [0., 0.]), None);
    }

    #[test]
    fn the_uniform_holds_direction_taps_rectangle_and_light() {
        let blur = Blur { vertical: false, sigma: 2., extends: true, within: Some([0.1, 0.2, 0.3, 0.4]), linear: true };
        let taps = taps(2.);
        let uniform = blur.uniform();
        assert_eq!(uniform.len(), 140);
        assert_eq!(uniform[..4], [1., 0., (taps.len() / 2) as f32, 1.]);
        assert_eq!(uniform[4..4 + taps.len()], taps);
        assert_eq!(uniform[132..137], [0.1, 0.2, 0.3, 0.4, 1.]);
        let widest = Blur { vertical: true, sigma: MAX_SIGMA, ..Blur::default() };
        assert_eq!(widest.uniform()[..4], [0., 1., 61., 0.]);
    }

    #[test]
    fn a_rectangle_is_cut_to_the_picture() {
        assert_eq!(within([12., 0., 24., 60.], [48., 48.]), Some([0.25, 0., 0.75, 1.]));
    }
}
