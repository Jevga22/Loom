use crate::{LoomBridgeAnswer, find, keep, scroll::ControlRect};
use loom_motion::{
    Insets, Point, Rect, Size,
    split::{Accessory, Docked, Drag, Host, Mode, Proportion, Request, Split, Step, Tokens, TrailingHost},
};
use std::sync::Mutex;

#[repr(C)]
#[derive(Default)]
pub struct LoomSplitStep {
    pane: u64,
    kind: u32,
    animated: bool,
    leaves: bool,
    silent: bool,
}

impl From<Step> for LoomSplitStep {
    fn from(step: Step) -> Self {
        let make = |kind, pane, animated| Self { pane, kind, animated, ..Self::default() };
        match step {
            Step::Notice => make(1, 0, false),
            Step::Layout => make(2, 0, false),
            Step::Move => make(3, 0, false),
            Step::Shift => make(4, 0, false),
            Step::Run => make(5, 0, false),
            Step::Rest => make(6, 0, false),
            Step::BeginResize => make(7, 0, false),
            Step::EndResize => make(8, 0, false),
            Step::Own(pane) => make(9, pane, false),
            Step::WillAppear(pane, animated) => make(10, pane, animated),
            Step::DidAppear(pane, animated) => make(11, pane, animated),
            Step::WillDisappear(pane, animated) => make(12, pane, animated),
            Step::DidDisappear(pane, animated) => make(13, pane, animated),
            Step::Detach(pane) => Self { silent: true, ..make(14, pane, false) },
            Step::Remove { pane, leaves, animated } => Self { leaves, ..make(14, pane, animated) },
            Step::Raise(pane) => make(15, pane, false),
            Step::Resume => make(16, 0, false),
        }
    }
}

#[repr(C)]
pub struct LoomSplitHost {
    width: f64,
    height: f64,
    now: f64,
    folds: bool,
    changes: bool,
    hides_list: bool,
    list_trails: bool,
    right_to_left: bool,
    resizes: bool,
    reduces_motion: bool,
    has_window: bool,
    is_shown: bool,
    awaits_layout: bool,
}

impl From<LoomSplitHost> for Host {
    fn from(host: LoomSplitHost) -> Self {
        Self {
            size: Size { width: host.width, height: host.height },
            now: host.now,
            folds: host.folds,
            changes: host.changes,
            hides_list: host.hides_list,
            list_trails: host.list_trails,
            right_to_left: host.right_to_left,
            resizes: host.resizes,
            reduces_motion: host.reduces_motion,
            has_window: host.has_window,
            is_shown: host.is_shown,
            awaits_layout: host.awaits_layout,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomSplitInsets {
    top: f64,
    leading: f64,
    bottom: f64,
    trailing: f64,
    is_live: bool,
}

impl From<LoomSplitInsets> for Insets {
    fn from(insets: LoomSplitInsets) -> Self {
        let LoomSplitInsets { top, leading, bottom, trailing, .. } = insets;
        Self { top, leading, bottom, trailing }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct LoomSplitPlace {
    frame: ControlRect,
    leading: f64,
    trailing: f64,
    has_slot: bool,
}

#[repr(C)]
#[derive(Default)]
pub struct LoomSplitRequest {
    pane: u64,
    width: f64,
    content_minimum: f64,
    animated: bool,
    floats: bool,
    is_pop: bool,
}

#[repr(C)]
pub struct LoomSplitDocked {
    is_covered: bool,
    has_current: bool,
    sees_current: bool,
    has_requested: bool,
}

#[repr(C)]
#[derive(Default)]
pub struct LoomSplitDragged {
    x: f64,
    y: f64,
    is_held: bool,
    resizes: bool,
}

#[repr(C)]
#[derive(Default)]
pub struct LoomSplitDrawing {
    handle: ControlRect,
    backdrop: f64,
    dim: f64,
    changed: bool,
    has_handle: bool,
    has_backdrop: bool,
    docks: bool,
}

#[repr(C)]
#[derive(Default)]
pub struct LoomSplitPlan {
    handle: ControlRect,
    slot: ControlRect,
    backdrop: ControlRect,
    fixed_width: f64,
    reserved: f64,
    corner: f64,
    resize_x: f64,
    resize_y: f64,
    fixed_count: usize,
    pane: u64,
    current: u64,
    docked: u64,
    mode: i64,
    is_automatic: bool,
    is_folding: bool,
    is_animating: bool,
    has_handle: bool,
    has_content: bool,
    has_slot: bool,
    has_backdrop: bool,
    reserves: bool,
    is_suspended: bool,
    overlays: bool,
    list_on_right: bool,
}

const MODES: [Mode; 5] = [Mode::None, Mode::Single, Mode::Dual, Mode::Triple, Mode::Minimized];

fn mode(number: i64) -> Mode {
    number.checked_add(1).and_then(|index| MODES.get(usize::try_from(index).ok()?)).copied().unwrap_or_default()
}

fn rect(frame: Rect) -> ControlRect {
    ControlRect { x: frame.origin.x, y: frame.origin.y, width: frame.size.width, height: frame.size.height }
}

pub fn new() -> LoomBridgeAnswer {
    keep(|_| 0, || Some(Mutex::new(Split::default())))
}

pub fn with<R: Default>(id: u64, work: impl FnOnce(&mut Split) -> R) -> R {
    let split = find::<Mutex<Split>>(id);
    split.and_then(|split| split.lock().ok().map(|mut split| work(&mut split))).unwrap_or_default()
}

pub fn set_mode(id: u64, number: i64) {
    with(id, |split| split.set_mode(mode(number)));
}

pub fn set_range(id: u64, number: i64, min: f64, max: f64) {
    with(id, |split| split.set_range(mode(number), Proportion { min, max }));
}

pub fn set_tokens(id: u64, names: Option<&[u8]>, sizes: Option<&[usize]>, values: Option<&[f64]>) {
    with(id, |split| {
        let tokens = split.tokens_mut();
        *tokens = Tokens::default();
        let mut rest = names.unwrap_or_default();
        for (&size, &value) in sizes.unwrap_or_default().iter().zip(values.unwrap_or_default()) {
            let Some((name, after)) = rest.split_at_checked(size) else {
                return;
            };
            rest = after;
            if let Ok(name) = str::from_utf8(name) {
                tokens.set(name, value);
            }
        }
    });
}

pub fn insert(id: u64, index: isize, min: f64, max: f64, frame: ControlRect) -> u64 {
    let frame = Rect::new(frame.x, frame.y, frame.width, frame.height);
    with(id, |split| split.insert(usize::try_from(index).unwrap_or(0), Proportion { min, max }, frame))
}

pub fn set_proportion(id: u64, pane: u64, min: f64, max: f64) {
    with(id, |split| split.set_proportion(pane, Proportion { min, max }));
}

pub fn set_accessory(id: u64, pane: u64, trails: bool, width: f64, collapsed_width: f64) {
    with(id, |split| split.set_accessory(Accessory { pane, trails, collapsed_width }, width));
}

pub fn arrange(id: u64, insets: Option<&[LoomSplitInsets]>) {
    let insets: Vec<_> = insets.unwrap_or_default().iter().map(|&item| item.is_live.then(|| item.into())).collect();
    with(id, |split| split.arrange(&insets));
}

pub fn place(id: u64, index: usize) -> LoomSplitPlace {
    with(id, |split| {
        let place = split.place(index);
        LoomSplitPlace {
            frame: rect(place.frame),
            leading: place.leading,
            trailing: place.trailing,
            has_slot: place.has_slot,
        }
    })
}

pub fn draw(id: u64) -> LoomSplitDrawing {
    with(id, |split| {
        split.draw().map_or_else(LoomSplitDrawing::default, |drawing| LoomSplitDrawing {
            handle: drawing.handle.map(rect).unwrap_or_default(),
            backdrop: drawing.backdrop.map_or(0., |(x, _)| x),
            dim: drawing.backdrop.map_or(0., |(_, dim)| dim),
            changed: true,
            has_handle: drawing.handle.is_some(),
            has_backdrop: drawing.backdrop.is_some(),
            docks: drawing.docks,
        })
    })
}

pub fn drag(id: u64, begins: bool, grab: [f64; 2], moved: [f64; 2], allowed: bool) -> LoomSplitDragged {
    let point = |[x, y]: [f64; 2]| Point { x, y };
    with(id, |split| {
        let dragged = split.drag(Drag { begins, grab: point(grab), moved: point(moved) }, allowed);
        LoomSplitDragged { x: dragged.point.x, y: dragged.point.y, is_held: dragged.is_held, resizes: dragged.resizes }
    })
}

pub fn folds_at(id: u64, x: f64) -> i8 {
    with(id, |split| split.folds_at(x).map_or(0, |folds| if folds { 1 } else { -1 }))
}

pub fn request(id: u64, request: LoomSplitRequest, docked: LoomSplitDocked) {
    let request = Request {
        pane: (request.pane != 0).then_some(request.pane),
        width: request.width,
        content_minimum: request.content_minimum,
        animated: request.animated,
        floats: request.floats,
        is_pop: request.is_pop,
    };
    let docked = Docked {
        is_covered: docked.is_covered,
        has_current: docked.has_current,
        sees_current: docked.sees_current,
        has_requested: docked.has_requested,
    };
    with(id, |split| split.request(request, docked));
}

pub fn queued(id: u64) -> LoomSplitRequest {
    with(id, Split::take_queued).map_or_else(LoomSplitRequest::default, |request| LoomSplitRequest {
        pane: request.pane.unwrap_or(0),
        width: request.width,
        content_minimum: request.content_minimum,
        animated: request.animated,
        floats: request.floats,
        is_pop: request.is_pop,
    })
}

pub fn dock(id: u64, width: f64, height: f64, top: f64, insets: LoomSplitInsets, is_split: bool) -> ControlRect {
    let size = Size { width, height };
    with(id, |split| rect(split.dock(TrailingHost { size, top, insets: insets.into(), is_split })))
}

pub fn plan(id: u64) -> LoomSplitPlan {
    with(id, |split| {
        let (trailing, slot, backdrop) = (split.trailing(), split.slot(), split.backdrop());
        let handle = rect(split.handle());
        let resize = split.resize_point(Point { x: handle.x + handle.width / 2., y: handle.y + handle.height / 2. });
        LoomSplitPlan {
            handle,
            slot: slot.map(rect).unwrap_or_default(),
            backdrop: backdrop.map(rect).unwrap_or_default(),
            fixed_width: split.fixed_leading_width(),
            reserved: trailing.reserved.unwrap_or(0.),
            corner: split.tokens().corner,
            resize_x: resize.x,
            resize_y: resize.y,
            fixed_count: split.fixed_count(),
            pane: trailing.pane.unwrap_or(0),
            current: split.current().unwrap_or(0),
            docked: split.docked().unwrap_or(0),
            mode: split.mode() as i64 - 1,
            is_automatic: split.is_automatic(),
            is_folding: split.is_folding(),
            is_animating: split.is_animating(),
            has_handle: split.mode().has_handle(),
            has_content: split.has_content(),
            has_slot: slot.is_some(),
            has_backdrop: backdrop.is_some(),
            reserves: trailing.reserved.is_some(),
            is_suspended: trailing.is_suspended,
            overlays: trailing.overlays,
            list_on_right: split.list_on_right(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(id: u64) -> Tokens {
        with(id, |split| *split.tokens())
    }

    #[test]
    fn the_tokens_of_a_theme_arrive_in_one_call() {
        let id = new().id;
        let names = b"navigationCornerRadiussplitHandleWidth";
        set_tokens(id, Some(names), Some(&[22, 16]), Some(&[16., 12.]));
        assert_eq!(tokens(id), Tokens { corner: 16., handle_width: 12., ..Tokens::default() });
        set_tokens(id, Some(b"splitDim"), Some(&[8]), Some(&[50.]));
        assert_eq!(tokens(id), Tokens { dim: 0.5, ..Tokens::default() }, "a new list replaces the old one");
        set_tokens(id, Some(b"\xffsplitDim"), Some(&[1, 8]), Some(&[1., 40.]));
        assert_eq!(tokens(id), Tokens { dim: 0.4, ..Tokens::default() }, "a broken name is passed over");
        set_tokens(id, Some(b"splitDimsplitSlide"), Some(&[8, 99]), Some(&[30., 7.]));
        assert_eq!(tokens(id), Tokens { dim: 0.3, ..Tokens::default() }, "a size past the end stops the list");
        set_tokens(id, Some(b"splitDim"), Some(&[8]), None);
        assert_eq!(tokens(id), Tokens::default());
        set_tokens(id, None, None, None);
        assert_eq!(tokens(id), Tokens::default());
    }

    fn host(list_trails: bool) -> Host {
        LoomSplitHost {
            width: 1000.,
            height: 300.,
            now: 0.,
            folds: false,
            changes: true,
            hides_list: false,
            list_trails,
            right_to_left: false,
            resizes: false,
            reduces_motion: false,
            has_window: true,
            is_shown: true,
            awaits_layout: false,
        }
        .into()
    }

    #[test]
    fn the_plan_tells_the_resize_point_of_its_handle() {
        let id = new().id;
        with(id, |split| split.set_host(host(false)));
        insert(id, 0, 300., 300., ControlRect { x: 0., y: 0., width: 300., height: 300. });
        insert(id, 1, 0., 0., ControlRect { x: 300., y: 0., width: 700., height: 300. });
        let insets = LoomSplitInsets { top: 0., leading: 0., bottom: 0., trailing: 0., is_live: true };
        arrange(id, Some(&[insets, insets]));
        let left = plan(id);
        let middle = Point { x: left.handle.x + left.handle.width / 2., y: left.handle.y + left.handle.height / 2. };
        assert_eq!([left.resize_x, left.resize_y], [middle.x, middle.y]);
        with(id, |split| split.set_host(host(true)));
        let right = plan(id);
        let middle = Point { x: right.handle.x + right.handle.width / 2., y: right.handle.y + right.handle.height / 2. };
        let told = with(id, |split| split.resize_point(middle));
        assert_eq!([right.resize_x, right.resize_y], [told.x, told.y]);
        assert_eq!(right.resize_x, 1000. - middle.x);
    }
}
