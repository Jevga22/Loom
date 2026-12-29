use loom_render::shader_chain::{Blur, Draw, Kind, Pass, UNIFORM, plan, within};

const SHADER: u32 = 1;
const EXTENDS: u32 = 2;
const LINEAR: u32 = 4;
const WITHIN: u32 = 8;
const INTO_TARGET: u32 = 16;
const VERTICAL: u32 = 32;
const COPY: usize = 1;
const BLUR: usize = 2;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomShaderChainPass {
    pub(crate) scale: [f32; 2],
    pub(crate) radius: [f32; 2],
    pub(crate) within: [f32; 4],
    pub(crate) flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LoomShaderChainDraw {
    pub(crate) scale: f64,
    pub(crate) content_scale: f64,
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) index: usize,
    pub(crate) kind: usize,
    pub(crate) sigma: f32,
    pub(crate) within: [f32; 4],
    pub(crate) flags: u32,
}

fn flag(holds: bool, bit: u32) -> u32 {
    if holds { bit } else { 0 }
}

fn pass(pass: &LoomShaderChainPass) -> Pass {
    Pass {
        shader: pass.flags & SHADER != 0,
        radius: pass.radius,
        scale: pass.scale,
        extends: pass.flags & EXTENDS != 0,
        linear: pass.flags & LINEAR != 0,
        within: (pass.flags & WITHIN != 0).then_some(pass.within),
    }
}

fn draw(draw: &Draw) -> LoomShaderChainDraw {
    let mut out = LoomShaderChainDraw {
        scale: draw.scale,
        content_scale: draw.content_scale,
        width: draw.size[0],
        height: draw.size[1],
        flags: flag(draw.into_target, INTO_TARGET),
        ..LoomShaderChainDraw::default()
    };
    match draw.kind {
        Kind::Shader(index) => out.index = index,
        Kind::Copy => out.kind = COPY,
        Kind::Blur(blur) => {
            out.kind = BLUR;
            out.sigma = blur.sigma;
            out.within = blur.within.unwrap_or_default();
            out.flags |= flag(blur.vertical, VERTICAL)
                | flag(blur.extends, EXTENDS)
                | flag(blur.linear, LINEAR)
                | flag(blur.within.is_some(), WITHIN);
        }
    }
    out
}

pub(crate) fn chain_plan(
    input: &[LoomShaderChainPass],
    target: [usize; 2],
    size: [f64; 2],
    scale: f64,
    output: &mut [LoomShaderChainDraw],
) -> usize {
    let passes: Vec<Pass> = input.iter().map(pass).collect();
    let draws = plan(&passes, target, size, scale);
    if let Some(output) = output.get_mut(..draws.len()) {
        for (slot, made) in output.iter_mut().zip(&draws) {
            *slot = draw(made);
        }
    }
    draws.len()
}

pub(crate) fn chain_uniform(draw: &LoomShaderChainDraw, output: &mut [f32]) -> bool {
    let blur = Blur {
        vertical: draw.flags & VERTICAL != 0,
        sigma: draw.sigma,
        extends: draw.flags & EXTENDS != 0,
        within: (draw.flags & WITHIN != 0).then_some(draw.within),
        linear: draw.flags & LINEAR != 0,
    };
    if draw.kind != BLUR || output.len() != UNIFORM {
        return false;
    }
    output.copy_from_slice(&blur.uniform());
    true
}

pub(crate) fn chain_within(rect: &[f32], size: [f64; 2], output: &mut [f32]) -> bool {
    let (Ok(rect), Ok(output)) = (<[f32; 4]>::try_from(rect), <&mut [f32; 4]>::try_from(output)) else {
        return false;
    };
    let Some(cut) = within(rect, size) else {
        return false;
    };
    *output = cut;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::border::{loom_shader_chain_plan, loom_shader_chain_uniform, loom_shader_chain_within};
    use crate::{DONE, REFUSED};

    fn planned(input: &[LoomShaderChainPass], room: usize) -> (usize, Vec<LoomShaderChainDraw>) {
        let mut output = vec![LoomShaderChainDraw::default(); room];
        let count = loom_shader_chain_plan(input.as_ptr(), input.len(), 100, 60, 100., 60., 1., output.as_mut_ptr(), room);
        (count, output)
    }

    #[test]
    fn a_chain_crosses_the_border_with_its_kinds_and_flags() {
        let tint = LoomShaderChainPass { scale: [0.5, 0.5], flags: SHADER, ..LoomShaderChainPass::default() };
        let blur = LoomShaderChainPass { scale: [1., 1.], radius: [2., 3.], within: [25., 15., 50., 90.], flags: EXTENDS | LINEAR | WITHIN };
        let (count, draws) = planned(&[tint, blur], 4);
        let across = LoomShaderChainDraw { scale: 1., content_scale: 1., width: 50, height: 30, index: 0, kind: BLUR, sigma: 1., within: [0.25, 0.25, 0.75, 1.], flags: EXTENDS | LINEAR | WITHIN };
        assert_eq!(count, 4);
        assert_eq!(draws, [
            LoomShaderChainDraw { scale: 0.5, content_scale: 1., width: 50, height: 30, ..LoomShaderChainDraw::default() },
            across,
            LoomShaderChainDraw { sigma: 1.5, within: [0.; 4], flags: VERTICAL | EXTENDS | LINEAR, ..across },
            LoomShaderChainDraw { scale: 1., content_scale: 1., width: 100, height: 60, kind: COPY, flags: INTO_TARGET, ..LoomShaderChainDraw::default() },
        ]);
    }

    #[test]
    fn a_chain_that_does_not_fit_only_says_how_long_it_is() {
        let blur = LoomShaderChainPass { scale: [1., 1.], radius: [2., 2.], ..LoomShaderChainPass::default() };
        let (count, draws) = planned(&[blur], 1);
        assert_eq!(count, 2);
        assert_eq!(draws, [LoomShaderChainDraw::default()]);
    }

    #[test]
    fn only_a_blur_has_a_uniform_and_only_of_its_own_length() {
        let blur = LoomShaderChainDraw { kind: BLUR, sigma: 40., flags: VERTICAL, ..LoomShaderChainDraw::default() };
        let mut uniform = [0_f32; UNIFORM];
        assert_eq!(loom_shader_chain_uniform(&blur, uniform.as_mut_ptr(), UNIFORM), DONE);
        assert_eq!(uniform[..4], [0., 1., 61., 0.]);
        assert_eq!(loom_shader_chain_uniform(&blur, uniform.as_mut_ptr(), UNIFORM - 1), REFUSED);
        let copy = LoomShaderChainDraw { kind: COPY, ..blur };
        assert_eq!(loom_shader_chain_uniform(&copy, uniform.as_mut_ptr(), UNIFORM), REFUSED);
    }

    #[test]
    fn a_rectangle_crosses_the_border_cut_to_the_picture() {
        let mut cut = [0_f32; 4];
        let rect = [12_f32, 0., 24., 60.];
        assert_eq!(loom_shader_chain_within(rect.as_ptr(), 4, 48., 48., cut.as_mut_ptr(), 4), DONE);
        assert_eq!(cut, [0.25, 0., 0.75, 1.]);
        assert_eq!(loom_shader_chain_within(rect.as_ptr(), 4, 0., 48., cut.as_mut_ptr(), 4), REFUSED);
        assert_eq!(loom_shader_chain_within(rect.as_ptr(), 3, 48., 48., cut.as_mut_ptr(), 4), REFUSED);
    }
}
