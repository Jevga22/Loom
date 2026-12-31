use super::{Draw, Pixmap, STORE, hosted, stage};
use crate::desktop::{glass, turn::{self, Placement, Turned}};
use gpui::{App, Bounds, Corners, EffectBinding, EffectBlend, EffectContents, EffectFormat, EffectImage, EffectProgram, EffectState, EffectStep, EffectTarget, EffectTexture, ImageId, Pixels, Point, RenderImage, Window};
use loom_render::scene_pictures::FillProgram;
use std::{cell::{OnceCell, RefCell}, collections::HashMap, rc::Rc, sync::{Arc, Weak}};
use tiny_skia::Transform;

const MOST_PROGRAMS: usize = 64;
const PROBE: [f32; 48] = [1.; 48];

struct Held {
    program: Arc<EffectProgram>,
    state: EffectState,
}

thread_local! {
    static PROGRAMS: RefCell<Vec<Held>> = const { RefCell::new(Vec::new()) };
    static FILLS: RefCell<HashMap<ImageId, Fill>> = RefCell::new(HashMap::new());
}

struct Fill {
    stand: Weak<RenderImage>,
    picture: Rc<EffectImage>,
    program: Arc<FillProgram>,
    still: OnceCell<Arc<RenderImage>>,
}

fn picture(program: &Arc<EffectProgram>, uniforms: &[f32], sides: [usize; 2]) -> EffectImage {
    let step = EffectStep::Program {
        program: Arc::clone(program),
        vertex: "loom_vertex",
        fragment: "loom_fragment",
        bindings: vec![EffectBinding::Uniform(uniforms.into())],
        target: EffectTarget::Image,
        blend: EffectBlend::Replace,
        vertices: 0..4,
        instances: 0..1,
        area: None,
    };
    let texture = EffectTexture { size: sides.map(|side| side as u32), format: EffectFormat::Rgba8Unorm, mip_levels: 1 };
    EffectImage { texture, contents: EffectContents::Steps { textures: Vec::new(), steps: vec![step] } }
}

pub fn is_ready(source: &str) -> bool {
    glass::loom_glass_supported() && !glass::loom_renderer_is_software() && PROGRAMS.with_borrow_mut(|held| {
        if let Some(found) = held.iter().find(|held| held.program.source == source) {
            return found.state == EffectState::Ready;
        }
        if held.len() >= MOST_PROGRAMS {
            held.retain(|held| held.state != EffectState::Ready || Arc::strong_count(&held.program) > 1);
        }
        if held.len() < MOST_PROGRAMS {
            let program = EffectProgram { label: "fill".into(), source: source.to_owned() };
            held.push(Held { program: Arc::new(program), state: EffectState::Building });
        }
        false
    })
}

pub fn prepare(window: &Window, cx: &App) {
    PROGRAMS.with_borrow_mut(|held| {
        for held in held.iter_mut().filter(|held| held.state == EffectState::Building) {
            let probe = turn::effect(Bounds::default(), Vec::new(), Rc::new(picture(&held.program, &PROBE, [1; 2])));
            held.state = window.prepare_backdrop_effect(&probe, cx);
            if let EffectState::Failed(reason) = &held.state && held.state != EffectState::unsupported() {
                eprintln!("Loom fill: {reason}");
            }
        }
    });
}

pub fn keep(id: u32, program: &Arc<FillProgram>) -> bool {
    let built = PROGRAMS.with_borrow(|held| held.iter().find(|held| *held.program.source == *program.source).map(|held| Arc::clone(&held.program)));
    let Some((built, stand)) = built.zip(Pixmap::from_bgra(1, 1, vec![0; 4])) else { return false };
    let [width, height] = program.sides().map(|side| side as u32);
    let picture = Rc::new(picture(&built, &program.uniforms, program.sides()));
    let fill = Fill { stand: Arc::downgrade(&stand.image), picture, program: Arc::clone(program), still: OnceCell::new() };
    FILLS.with_borrow_mut(|fills| fills.insert(stand.image.id, fill));
    hosted::install(id, Pixmap { width, height, ..stand }) && STORE.with_borrow_mut(|s| {
        let media = &mut s.items[id as usize - 1];
        media.content = media.stamp;
        true
    })
}

pub fn still(data: &Arc<RenderImage>) -> Arc<RenderImage> {
    FILLS.with_borrow(|fills| {
        let Some(fill) = fills.get(&data.id) else { return Arc::clone(data) };
        let draw = || fill.program.draw().and_then(|image| Pixmap::from_rgba(image.width as u32, image.height as u32, image.pixels.to_vec()));
        Arc::clone(fill.still.get_or_init(|| draw().map_or_else(|| Arc::clone(data), |pixels| pixels.image)))
    })
}

pub(super) fn paint(draw: &Draw, [by, image_by]: [Point<Pixels>; 2], window: &mut Window) -> bool {
    FILLS.with_borrow(|fills| {
        let Some(fill) = fills.get(&draw.data.id).filter(|_| window.supports_backdrop_effects()) else { return false };
        let scale = window.scale_factor();
        let [bounds, image] = [draw.bounds + by, draw.image + image_by].map(|area| stage::as_painted(area, scale));
        let [across, down] = fill.picture.texture.size.map(|side| side as f32);
        let [width, height] = [image.size.width, image.size.height].map(f32::from);
        let flat = Transform::from_row(width / across, 0., 0., height / down, image.origin.x.into(), image.origin.y.into());
        let clips = if draw.radii != Corners::default() || bounds != image { vec![(bounds, stage::soft::sides(&draw.radii))] } else { Vec::new() };
        Turned::new(0, Placement { flat, depth: [0., 0., 1.] }, Rc::clone(&fill.picture), clips, draw.opacity, bounds).paint_at(Point::default(), window);
        true
    })
}

pub(super) fn sweep() -> Vec<Arc<RenderImage>> {
    FILLS.with_borrow_mut(|fills| fills.extract_if(|_, fill| fill.stand.strong_count() == 0).filter_map(|(_, fill)| fill.still.into_inner()).collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn forget() {
        PROGRAMS.take();
    }

    pub(crate) fn fail() {
        PROGRAMS.with_borrow_mut(|held| held.iter_mut().for_each(|held| held.state = EffectState::Failed("a test".into())));
    }

    pub(crate) fn states() -> Vec<EffectState> {
        PROGRAMS.with_borrow(|held| held.iter().map(|held| held.state.clone()).collect())
    }

    pub(crate) fn kept() -> usize {
        sweep();
        FILLS.with_borrow(|fills| fills.len())
    }
}
