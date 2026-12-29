use super::CornerClip;
use crate::{
    Frame,
    geometry::{Affine, Edges},
};

const LIMIT: usize = 32;

pub struct Layer {
    pub frame: Frame,
    pub anchor: [f64; 2],
    pub transform: Affine,
    pub motion: Option<(Frame, Frame)>,
    pub scroll: [f64; 2],
    pub children: std::ops::Range<usize>,
    pub mask: Option<usize>,
    pub opacity: f32,
    pub hidden: bool,
    pub protected: bool,
    pub clips: bool,
    pub hard: bool,
    pub radius: f64,
    pub corners: [bool; 4],
    pub fill: Option<[f32; 4]>,
    pub border: Option<[f32; 4]>,
    pub width: f64,
    pub gradient: bool,
    pub path: Option<Frame>,
    pub picture: Option<Frame>,
    pub page: Option<Frame>,
    pub previous: Option<(Frame, f32)>,
}

#[derive(Clone, Copy)]
pub enum Content {
    Gradient(CornerClip),
    Path,
    Page(Frame, f64),
    Picture(Frame, Option<CornerClip>, f64),
    Previous(Frame),
}

pub trait Surface {
    fn layer(&self, index: usize, measuring: bool) -> Layer;
    fn fill(&self, transform: Affine, outer: CornerClip, hole: Option<CornerClip>, color: [f32; 4]);
    fn paint(&self, index: usize, transform: Affine, content: Content);
    fn begin(&self) -> bool;
    fn end(&self, operation: Blend);
    fn clip(&self, transform: Affine, clip: CornerClip);
}

pub enum Blend {
    Over(f32),
    Mask,
    Cross(f32),
}

fn translate(x: f64, y: f64) -> Affine {
    Affine {
        tx: x,
        ty: y,
        ..Affine::IDENTITY
    }
}

fn transformed(frame: Frame, anchor: [f64; 2], t: Affine) -> Frame {
    if t == Affine::IDENTITY {
        return frame;
    }
    let [ax, ay] = anchor;
    let (w, h) = (frame.width, frame.height);
    let (x, y) = t.apply((0.5 - ax) * w, (0.5 - ay) * h);
    let width = w * t.a.hypot(t.b);
    let height = h * t.c.hypot(t.d);
    Frame {
        x: frame.x + ax * w + x - width / 2.,
        y: frame.y + ay * h + y - height / 2.,
        width,
        height,
    }
}

pub fn motion(
    frame: Frame,
    anchor: [f64; 2],
    t: Affine,
    slide: [f64; 2],
    played: Frame,
) -> (Frame, Frame) {
    let rest = transformed(frame, anchor, t);
    let origin = Frame {
        x: rest.x + slide[0],
        y: rest.y + slide[1],
        ..rest
    };
    if played.x == 0. && played.y == 0. && played.width == 1. && played.height == 1. {
        return (rest, origin);
    }
    let width = rest.width * played.width;
    let height = rest.height * played.height;
    (
        rest,
        Frame {
            x: origin.x + origin.width / 2. + played.x - width / 2.,
            y: origin.y + origin.height / 2. + played.y - height / 2.,
            width,
            height,
        },
    )
}

pub struct HostPose {
    pub own: Frame,
    pub frame: Frame,
    pub anchor: [f64; 2],
    pub transform: Affine,
    pub transforms: bool,
    pub played: Frame,
    pub pressed: Frame,
    pub slot: Option<Affine>,
}

impl HostPose {
    pub fn offset_and_scale(self) -> Frame {
        let Self {
            own,
            frame,
            anchor,
            transform: t,
            transforms,
            played,
            pressed,
            slot,
        } = self;
        let moved = transformed(frame, if transforms { anchor } else { [0.; 2] }, t);
        let (cx, cy) = (own.x + own.width / 2., own.y + own.height / 2.);
        let mut x = moved.x + moved.width / 2. - cx + played.x + pressed.x;
        let mut y = moved.y + moved.height / 2. - cy + played.y + pressed.y;
        let mut width = if transforms {
            t.a.hypot(t.b) * played.width
        } else {
            played.width
        } * pressed.width;
        let mut height = if transforms {
            t.c.hypot(t.d) * played.height
        } else {
            played.height
        } * pressed.height;
        if let Some(slot) = slot {
            let center = slot.apply(cx + x, cy + y);
            x = center.0 - cx;
            y = center.1 - cy;
            width *= slot.a.abs();
            height *= slot.d.abs();
        }
        Frame {
            x,
            y,
            width,
            height,
        }
    }
}

fn placement(l: &Layer) -> Affine {
    let f = l.frame;
    let [x, y] = [f.width * l.anchor[0], f.height * l.anchor[1]];
    let t = translate(-x, -y)
        .then(l.transform)
        .then(translate(f.x + x, f.y + y));
    if let Some((start, end)) = l.motion
        && start != end
        && start.width > 0.
        && start.height > 0.
    {
        return t
            .then(translate(
                -start.x - start.width / 2.,
                -start.y - start.height / 2.,
            ))
            .then(Affine {
                a: end.width / start.width,
                d: end.height / start.height,
                ..Affine::IDENTITY
            })
            .then(translate(end.x + end.width / 2., end.y + end.height / 2.));
    }
    t
}

fn bounds(layer: &Layer) -> Frame {
    Frame {
        width: layer.frame.width,
        height: layer.frame.height,
        ..Frame::default()
    }
}

pub fn scale(asked: f64, width: f64, height: f64) -> Option<f64> {
    let side = width.max(height);
    let area = width * height;
    if !(asked > 0. && area.is_finite() && side > 0. && side <= 65536.) {
        return None;
    }
    let edge = 8190. / side;
    let limit = if area > 0. {
        ((16 << 20) as f64 / area).sqrt() * 0.99
    } else {
        edge
    };
    Some(asked.min(edge).min(limit))
}

fn extent(
    surface: &impl Surface,
    index: usize,
    depth: usize,
    local: bool,
    pages: &mut bool,
) -> Option<Edges> {
    if depth >= LIMIT {
        return None;
    }
    let l = surface.layer(index, true);
    *pages |= l.page.is_some();
    if l.hidden {
        return None;
    }
    let own = Edges::frame(bounds(&l));
    let mut area = (l.fill.is_some() || l.width > 0. || l.gradient).then_some(own);
    let add = |area: &mut Option<Edges>, r| *area = Some(area.map_or(r, |a| a.union(r)));
    for frame in [l.path, l.picture, l.page].into_iter().flatten() {
        add(&mut area, Edges::frame(frame));
    }
    for child in l.children.clone() {
        if let Some(r) = extent(surface, child, depth + 1, false, pages) {
            add(&mut area, r);
        }
    }
    if l.clips {
        area = area.map(|r| r.intersect(own)).filter(|r| r.positive())
    }
    if let Some((old, _)) = l.previous {
        add(&mut area, Edges::frame(old));
    }
    let mut area = area?;
    if let Some(mask) = l.mask {
        area = area.intersect(extent(surface, mask, depth + 1, false, pages)?);
        if !area.positive() {
            return None;
        }
    }
    Some(if local {
        area
    } else {
        Edges::frame(placement(&l).bounds(area.points(1.)))
    })
}

pub fn area(
    surface: &impl Surface,
    visible: Option<Frame>,
    requested: f64,
) -> Option<(Frame, bool)> {
    let mut page = false;
    let total = extent(surface, 0, 0, visible.is_none(), &mut page)?;
    let all = total.points(1.);
    let Some(view) = visible else {
        return Some((all, page));
    };
    let part = total.intersect(Edges::frame(view));
    if !part.positive() {
        return None;
    }
    let near = all.width <= view.width * 2. && all.height <= view.height * 2.;
    let fits = scale(requested, all.width, all.height) == Some(requested);
    Some((if near && fits { all } else { part.points(1.) }, page))
}

pub fn fitted(kind: u32, picture: [f64; 2], bounds: [f64; 2]) -> Frame {
    let [w, h] = picture;
    let [width, height] = bounds;
    if !(w > 0. && h > 0.) || kind == 0 {
        return Frame {
            width,
            height,
            ..Frame::default()
        };
    }
    let scale = match kind {
        1 => 1.,
        2 => (width / w).min(height / h),
        _ => (width / w).max(height / h),
    };
    Frame {
        x: (width - w * scale) / 2.,
        y: (height - h * scale) / 2.,
        width: w * scale,
        height: h * scale,
    }
}

pub fn whole(frame: Frame, scale: f64) -> Frame {
    let edge = |v: f64| (v * scale - 1. / 256.).round() / scale;
    let x = edge(frame.x);
    let y = edge(frame.y);
    Frame {
        x,
        y,
        width: edge(frame.x + frame.width) - x,
        height: edge(frame.y + frame.height) - y,
    }
}

pub fn draw(
    surface: &impl Surface,
    transform: Affine,
    opacity: f32,
    capture: bool,
    snapshot: bool,
) {
    let root = surface.layer(0, false);
    if snapshot {
        content(surface, &root, 0, transform, capture, 0);
    } else {
        render(surface, &root, 0, transform, opacity, capture, 0);
    }
}

fn render(
    surface: &impl Surface,
    l: &Layer,
    index: usize,
    parent: Affine,
    opacity: f32,
    capture: bool,
    depth: usize,
) {
    let alpha = opacity * l.opacity.clamp(0., 1.);
    if l.hidden || !(alpha > 0.) || (capture && l.protected) {
        return;
    }
    let transform = placement(l).then(parent);
    let previous = if capture { None } else { l.previous };
    let group = alpha != 1. || l.mask.is_some() || previous.is_some();
    if group && !surface.begin() {
        return;
    }
    content(surface, l, index, transform, capture, depth);
    if let Some((frame, part)) = previous
        && surface.begin()
    {
        surface.paint(index, transform, Content::Previous(frame));
        surface.end(Blend::Cross(part.clamp(0., 1.)));
    }
    if let Some(id) = l.mask
        && surface.begin()
    {
        if depth + 1 < LIMIT {
            let mask = surface.layer(id, false);
            render(surface, &mask, id, transform, 1., capture, depth + 1);
        }
        surface.end(Blend::Mask);
    }
    if group {
        surface.end(Blend::Over(alpha))
    }
}

fn content(
    surface: &impl Surface,
    l: &Layer,
    index: usize,
    t: Affine,
    capture: bool,
    depth: usize,
) {
    let hard = l.hard && !l.gradient && t.b == 0. && t.c == 0. && t.a > 0. && t.d > 0.;
    let transform = if hard { Affine::IDENTITY } else { t };
    let place = |r| if hard { whole(t.bounds(r), 1.) } else { r };
    let unit = if hard { t.magnitude() } else { 1. };
    let frame = place(bounds(l));
    let radius = l.radius * unit;
    let round = CornerClip {
        frame,
        radius,
        corners: l.corners,
        smooth: false,
    };
    if let Some(color) = l.fill {
        surface.fill(transform, round, None, color)
    }
    if l.gradient {
        surface.paint(index, t, Content::Gradient(round));
    } else if l.path.is_some() {
        surface.paint(
            index,
            translate(l.scroll[0], l.scroll[1]).then(t),
            Content::Path,
        );
    } else if let Some(page) = l.page {
        surface.paint(index, t, Content::Page(page, t.magnitude().max(1.)));
    } else if let Some(picture) = l.picture {
        let clip = (l.clips || radius > 0.).then_some(round);
        surface.paint(
            index,
            transform,
            Content::Picture(place(picture), clip, picture.width * t.a.hypot(t.b)),
        );
    }
    if depth + 1 < LIMIT && !l.children.is_empty() && (!l.clips || surface.begin()) {
        for i in l.children.clone() {
            let child = surface.layer(i, false);
            render(surface, &child, i, t, 1., capture, depth + 1);
        }
        if l.clips {
            surface.clip(transform, round);
            surface.end(Blend::Over(1.));
        }
    }
    let width = l.width * unit;
    if let Some(color) = l.border
        && width > 0.
    {
        surface.fill(transform, round, inside(round, width), color);
    }
}

pub fn inside(round: CornerClip, width: f64) -> Option<CornerClip> {
    let frame = round.frame;
    let radius = round.radius;
    let inner = Frame {
        x: frame.x + width,
        y: frame.y + width,
        width: frame.width - 2. * width,
        height: frame.height - 2. * width,
    };
    (inner.width > 0. && inner.height > 0.).then_some(CornerClip {
        frame: inner,
        radius: (radius - width).max(0.),
        ..round
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Tree {
        events: RefCell<Vec<(usize, f64)>>,
        recursive: bool,
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Frame {
        Frame {
            x,
            y,
            width,
            height,
        }
    }

    impl Surface for Tree {
        fn layer(&self, i: usize, _: bool) -> Layer {
            let root = i == 0;
            Layer {
                frame: if root {
                    rect(20., 5., 20., 20.)
                } else {
                    rect(2., 3., 10., 10.)
                },
                anchor: [0.5, 0.5],
                transform: Affine::IDENTITY,
                motion: None,
                scroll: [0.; 2],
                children: if self.recursive {
                    0..1
                } else if root {
                    1..2
                } else {
                    0..0
                },
                mask: (!self.recursive && root).then_some(2),
                opacity: if root { 0.5 } else { 1. },
                hidden: false,
                protected: i == 1,
                clips: root && !self.recursive,
                hard: false,
                radius: 0.,
                corners: [true; 4],
                fill: None,
                border: None,
                width: 0.,
                gradient: false,
                path: Some(rect(0., 0., 10., 10.)),
                picture: None,
                page: (i == 1).then_some(rect(0., 0., 10., 10.)),
                previous: (!self.recursive && root).then_some((rect(0., 0., 20., 20.), 0.75)),
            }
        }
        fn fill(&self, _: Affine, _: CornerClip, _: Option<CornerClip>, _: [f32; 4]) {
            unreachable!()
        }
        fn paint(&self, i: usize, t: Affine, c: Content) {
            self.events.borrow_mut().push((
                if matches!(c, Content::Previous(_)) {
                    3
                } else {
                    i
                },
                t.tx,
            ));
        }
        fn begin(&self) -> bool {
            true
        }
        fn end(&self, op: Blend) {
            self.events.borrow_mut().push(match op {
                Blend::Over(opacity) => (4, f64::from(opacity)),
                Blend::Mask => (5, 0.),
                Blend::Cross(part) => (6, f64::from(part)),
            })
        }
        fn clip(&self, t: Affine, _: CornerClip) {
            self.events.borrow_mut().push((7, t.tx))
        }
    }

    #[test]
    fn clip_fade_mask_and_capture_use_the_same_host_placement() {
        let tree = Tree::default();
        let visible = rect(0., 0., 100., 100.);
        assert_eq!(
            area(&tree, Some(visible), 1.),
            Some((rect(22., 8., 10., 10.), true))
        );
        assert_eq!(area(&tree, None, 1.), Some((rect(2., 3., 10., 10.), true)));
        draw(&tree, Affine::IDENTITY, 1., false, false);
        assert_eq!(
            tree.events.take(),
            [
                (0, 20.),
                (1, 22.),
                (7, 20.),
                (4, 1.),
                (3, 20.),
                (6, 0.75),
                (2, 22.),
                (5, 0.),
                (4, 0.5)
            ]
        );
        draw(&tree, Affine::IDENTITY, 1., true, false);
        assert_eq!(
            tree.events.take(),
            [(0, 20.), (7, 20.), (4, 1.), (2, 22.), (5, 0.), (4, 0.5)]
        );
        draw(&tree, Affine::IDENTITY, 1., false, true);
        assert_eq!(tree.events.take(), [(0, 0.), (1, 2.), (7, 0.), (4, 1.)]);
    }

    #[test]
    fn cycles_stop_at_the_host_limit() {
        let tree = Tree {
            recursive: true,
            ..Tree::default()
        };
        assert!(area(&tree, None, 1.).is_some());
        draw(&tree, Affine::IDENTITY, 1., false, false);
        assert_eq!(
            tree.events
                .borrow()
                .iter()
                .filter(|(kind, _)| *kind == 0)
                .count(),
            LIMIT
        );
    }
}
