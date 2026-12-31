use super::{Fill, Frame, Item, LoomPathPlace, Outline, PathStyleKey, Scene, Shape, Stage, cycle::depth_after, layer::{self, Round}, outline, part::Draw, stage};
use crate::desktop::window::{ask, staged_at};
use gpui::{Bounds, Pixels, Point, hsla};
use loom_render::{drawing::Endless, scene_strokes::placed_points};
use std::{ops::Range, slice};

const LONGEST_CUT: usize = 16;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Pending {
    path: Endless,
    offset: [f64; 2],
    place: LoomPathPlace,
}

#[derive(Clone)]
pub(super) struct Arc {
    pub(super) item: usize,
    key: u64,
    drawn: Pending,
    by: Point<Pixels>,
    style: PathStyleKey,
    fill: Fill,
    is_cut: bool,
    area: Option<Bounds<Pixels>>,
    group: Option<Range<usize>>,
}

impl Arc {
    pub(super) fn same_motion(&self, other: &Self) -> bool {
        self.drawn == other.drawn && self.by == other.by && self.style == other.style && self.fill == other.fill
    }

    pub(super) fn play(&self, time: f64) -> f64 {
        stage(|s| {
            if let Some(shape) = s.arc_shape(self, time) {
                s.push(None, shape);
            }
        });
        Endless::EVERY
    }

    pub(super) fn play_group(&self, time: f64, items: &[Item]) -> Option<Scene> {
        let at = self.item - self.items().start;
        let path = stage(|s| self.at(s, time))?;
        let mut items = items.iter().map(Item::copied).collect::<Option<Vec<_>>>()?;
        items.get_mut(at)?.shape = Shape::Path(path, self.fill);
        Some(Scene::of(Frame { items, ..Default::default() }))
    }

    pub(super) fn is_grouped(&self) -> bool {
        self.group.is_some()
    }

    pub(super) fn items(&self) -> Range<usize> {
        self.group.clone().unwrap_or(self.item..self.item + 1)
    }

    pub(super) fn area(&self) -> Option<Bounds<Pixels>> {
        self.area.map(|bounds| bounds + self.by)
    }

    fn at(&self, s: &mut Stage, time: f64) -> Option<Outline> {
        let path = self.drawn.path.path(time)?;
        self.outline(s, &path.verbs, &path.points)
    }

    pub(super) fn paint(&self, time: f64, window: &mut gpui::Window) {
        if let Some(path) = stage(|s| self.at(s, time)) {
            path.paint(Point::default(), &self.fill, &[], window);
            super::PAINTED.set(super::PAINTED.get() + 1);
        }
    }

    fn outline(&self, s: &mut Stage, verbs: &[u8], points: &[[f64; 2]]) -> Option<Outline> {
        let Pending { offset, place, .. } = self.drawn;
        s.steps.clear();
        s.dash.clear();
        s.name = None;
        s.trace(verbs, &placed_points(points, offset), place);
        let (x, y) = (f32::from(self.by.x), f32::from(self.by.y));
        s.steps.iter_mut().for_each(|step| *step = step.moved(x, y));
        outline(s, self.style)
    }

    pub(super) fn reach(&self, s: &mut Stage) -> Option<Bounds<Pixels>> {
        self.whole(s).and_then(|whole| layer::drawn(&whole))
    }

    fn whole(&self, s: &mut Stage) -> Option<Item> {
        let path = self.drawn.path.whole()?;
        let shape = Shape::Path(self.outline(s, &path.verbs, &path.points)?, self.fill);
        let Item { clip, curve, .. } = *s.frame.items.get(self.item)?;
        Some(Item { clip, shape, curve })
    }
}

impl Stage {
    pub(super) fn begin_arc(&mut self, path: Endless, offset: [f64; 2], place: LoomPathPlace) -> bool {
        let is_seen = self.visible_clip(None).is_some();
        self.arc = is_seen.then_some(Pending { path, offset, place });
        is_seen
    }

    pub(super) fn keep_arc(&mut self, item: usize, key: u64, style: PathStyleKey, fill: Fill) {
        #[cfg(test)]
        if super::cycle::REFUSES.get() {
            return;
        }
        let is_free = !self.parts.is_open() && !self.layers.is_open() && self.blend.is_none() && self.stops.is_empty();
        if is_free && matches!(fill, Fill::Solid(_)) && self.frame.items.len() > item && let Some(drawn) = self.arc.take() {
            self.frame.arcs.push(Arc { item, key, drawn, by: Point::default(), style, fill, is_cut: false, area: None, group: None });
        }
    }

    fn arc_shape(&mut self, arc: &Arc, time: f64) -> Option<Shape> {
        let path = arc.at(self, time)?;
        self.layers.record(self.keeps_steps(&path.area), self.frame.items.len(), &path.contours);
        Some(Shape::Path(path, arc.fill))
    }

    pub(super) fn arc_or_clear(&mut self, arc: &Arc, old: &Outline, by: Point<Pixels>) -> Option<Shape> {
        let arc = Arc { by, ..arc.clone() };
        self.arc_shape(&arc, staged_at()).or_else(|| self.placed_path(old, &Fill::Solid(hsla(0., 0., 0., 0.)), by, &[]))
    }

    pub(super) fn put_arcs(&mut self, scene: &Scene, by: Point<Pixels>) {
        let (first, is_free) = (self.frame.items.len() - scene.items().len(), self.can_play());
        for arc in scene.arcs() {
            let item = first + arc.item;
            let group = arc.group.as_ref().map(|group| first + group.start..first + group.end);
            let items = group.clone().unwrap_or(item..item + 1);
            let clip = self.frame.items[items.start].clip;
            if clip.is_empty() {
                continue;
            }
            if is_free {
                self.add_part(Draw::Arc(Arc { by, item, group, ..arc.clone() }), clip, items, Endless::EVERY);
            } else {
                ask(Endless::EVERY);
            }
        }
    }

    pub(super) fn round_arcs(&mut self, start: usize, round: &Round) {
        for at in 0..self.frame.arcs.len() {
            let arc = self.frame.arcs[at].clone();
            if arc.item >= start && arc.whole(self).is_none_or(|whole| round.cuts(&whole, self.scale)) {
                self.frame.arcs[at].is_cut = true;
            }
        }
    }

    pub(super) fn end_arcs(&mut self) {
        self.arc = None;
        if (0..self.frame.arcs.len()).all(|at| self.arc_plays(at)) {
            return;
        }
        self.frame.arcs.clear();
        self.frame.cycles.clear();
    }

    fn arc_plays(&mut self, at: usize) -> bool {
        let arc = self.frame.arcs[at].clone();
        let items = &self.frame.items;
        let is_there = matches!(items.get(arc.item), Some(Item { shape: Shape::Path(outline, _), .. }) if outline.key == arc.key);
        if !is_there || arc.is_cut { return false; }
        let group = self.group_of(arc.item);
        if group.is_none() && depth_after(&items[..arc.item], 0) != 0 { return false; }
        let Some(whole) = arc.whole(self) else { return false };
        self.frame.arcs[at].group = group;
        let area = layer::drawn(&whole);
        self.frame.arcs[at].area = area;
        area.is_none_or(|area| !self.layers.reads_item(arc.item, &area))
    }
}

impl Stage {
    fn group_of(&self, at: usize) -> Option<Range<usize>> {
        let items = &self.frame.items;
        let (mut start, mut depth) = (0, 0);
        for (index, item) in items[..at].iter().enumerate() {
            let next = depth_after(slice::from_ref(item), depth);
            if depth == 0 && next != 0 { start = index; }
            depth = next;
        }
        if depth == 0 { return None; }
        let end = at + 1 + items[at + 1..].iter().take(LONGEST_CUT).position(|item| {
            depth = depth_after(slice::from_ref(item), depth);
            depth == 0
        })? + 1;
        let is_plain = |item: &Item| matches!(item.shape, Shape::Group(..) | Shape::Image(_) | Shape::Path(_, Fill::Solid(_)) | Shape::Quad(_, _, Fill::Solid(_), ..));
        let is_alone = self.frame.arcs.iter().filter(|arc| (start..end).contains(&arc.item)).count() == 1;
        (is_alone && end - start <= LONGEST_CUT && items[start..end].iter().all(is_plain)).then_some(start..end)
    }
}

impl Scene {
    pub(super) fn arcs(&self) -> &[Arc] {
        self.frame.as_deref().map_or(&[], |frame| frame.arcs.as_slice())
    }
}
