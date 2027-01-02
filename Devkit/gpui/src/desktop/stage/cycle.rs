use super::{Fill, Frame, Group, Item, Outline, Scene, Shape, Stage, Stop, damage, stage, visible_tail};
use crate::desktop::{group::{self, Held}, panes, text::{Letters, ShownLines}, window::staged_at};
use gpui::{AnyElement, App, AppContext, Bounds, Context, Entity, Hsla, IntoElement, Pixels, Render, StyleRefinement, Styled, Window, canvas, rgba};
use std::{cell::{Cell, RefCell}, collections::VecDeque, ops::Range, rc::Rc, sync::Arc};

const LONGEST: usize = 64;
const MAX_SHIFT: usize = 8;
const NEAR: usize = 16;
const MIN_STILL: usize = 4;
const MAX_BUCKET: u32 = 8;
const NONE_U32: u32 = u32::MAX;
const STRIDE: usize = MIN_STILL;
const MAX_SCRATCH_ITEMS: usize = 4096;
const MAX_SCRATCH_SLOTS: usize = 8192;

#[derive(Default)]
struct AnchorScratch {
    sample_hashes: Vec<u64>,
    slots: Vec<Slot>,
    next: Vec<u32>,
    found: Vec<Run>,
}

impl AnchorScratch {
    fn trim(&mut self) {
        if self.sample_hashes.capacity() > MAX_SCRATCH_ITEMS {
            self.sample_hashes = Vec::new();
        }
        if self.slots.capacity() > MAX_SCRATCH_SLOTS {
            self.slots = Vec::new();
        }
        if self.next.capacity() > MAX_SCRATCH_ITEMS {
            self.next = Vec::new();
        }
        if self.found.capacity() > MAX_SCRATCH_ITEMS {
            self.found = Vec::new();
        }
    }
}

thread_local! {
    static ANCHOR_SCRATCH: RefCell<AnchorScratch> = RefCell::default();
}
const MIN_TEXTS: usize = 8;
const TEXT_WORK: usize = 4;
const PIECE_WORK: usize = 64;
const SMALL_PIECE_WORK: usize = 16;
const MAX_CUTS: usize = 16;
const MAX_PIECES: usize = 64;

#[derive(Default)]
struct StepScratch {
    moving: Vec<Range<usize>>,
    places: Vec<Option<Range<usize>>>,
    groups: GroupScratch,
}

#[derive(Default)]
struct GroupScratch {
    open: Vec<usize>,
    pairs: Vec<(usize, usize)>,
    active: Vec<(Range<usize>, usize, usize)>,
}

thread_local! {
    static STEP_SCRATCH: Cell<StepScratch> = Cell::default();
}

impl StepScratch {
    fn recycle(mut self) {
        let Self { moving, places, groups: GroupScratch { open, pairs, active } } = &mut self;
        if [moving.capacity(), places.capacity(), open.capacity(), pairs.capacity(), active.capacity()]
            .into_iter().any(|capacity| capacity > MAX_PIECES * 4)
        {
            return;
        }
        moving.clear();
        places.clear();
        open.clear();
        pairs.clear();
        active.clear();
        STEP_SCRATCH.set(self);
    }
}


#[derive(Clone, Copy, PartialEq)]
pub(super) struct Cycle {
    start: usize,
    len: usize,
    ahead: f64,
    every: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Cycling {
    pub(super) item: usize,
    key: u64,
    pub(super) shown: Bounds<Pixels>,
    cycle: Cycle,
}

impl Cycle {
    fn turn(&self, time: f64) -> f64 {
        ((time + self.ahead) / self.every).floor()
    }

    fn color(&self, colors: &[u32], time: f64) -> u32 {
        colors[self.start..][..self.len][self.turn(time).rem_euclid(self.len as f64) as usize]
    }
}

impl Cycling {
    pub(super) fn items(&self) -> Range<usize> {
        self.item..self.item.saturating_add(1)
    }

    pub(super) fn color(&self, colors: &[u32], time: f64) -> Hsla {
        rgba(self.cycle.color(colors, time)).into()
    }
}

impl Stage {
    pub(super) fn push_path(&mut self, outline: Outline, fill: Fill) {
        let (at, key, area, cycle) = (self.frame.items.len(), outline.key, outline.area, self.cycle.take());
        let style = outline.contours.style;
        self.push(None, Shape::Path(outline, fill));
        self.keep_arc(at, key, style, fill);
        if let Some(cycle) = cycle && let Some(item) = self.frame.items.get(at) {
            self.frame.cycles.push(Cycling { item: at, key, shown: area.intersect(&item.clip), cycle });
        }
    }

    fn plays(&self) -> bool {
        let Frame { items, colors, cycles, .. } = &self.frame;
        let (mut at, mut depth) = (0, 0);
        cycles.iter().all(|cycling| {
            depth = depth_after(items.get(at..cycling.item).unwrap_or_default(), depth);
            at = cycling.item;
            match items.get(at) {
                Some(Item { clip, shape: Shape::Path(outline, Fill::Solid(color)), .. }) => {
                    let is_whole = cycling.shown.intersect(clip) == cycling.shown;
                    depth == 0 && is_whole && outline.key == cycling.key && *color == cycling.color(colors, staged_at()) && !self.layers.reads_item(at, &outline.area)
                }
                _ => false,
            }
        })
    }

    pub(super) fn take_turns(&mut self, is_refused: bool) -> bool {
        if is_refused {
            self.frame.cycles.clear();
            self.frame.arcs.clear();
        }
        !(self.frame.cycles.is_empty() && self.frame.arcs.is_empty())
    }

    pub(super) fn put_cycles(&mut self, scene: &Scene) -> Option<f64> {
        let (first, colors, time) = (self.frame.items.len() - scene.items().len(), self.frame.colors.len(), staged_at());
        let is_free = !self.parts.is_open() && !self.layers.is_open();
        self.frame.colors.extend_from_slice(scene.colors());
        for cycling in scene.cycles() {
            let item = first + cycling.item;
            if let Some(Item { clip, shape: Shape::Path(outline, fill), .. }) = self.frame.items.get_mut(item) {
                let cycle = Cycle { start: colors + cycling.cycle.start, ..cycling.cycle };
                let turned = Cycling { item, key: outline.key, shown: outline.area.intersect(clip), cycle };
                *fill = Fill::Solid(turned.color(&self.frame.colors, time));
                self.frame.cycles.extend(is_free.then_some(turned));
            }
        }
        next_turn(scene.cycles(), scene.colors(), time).filter(|_| !is_free).map(|at| (at - time).max(0.001))
    }

    pub(super) fn end_cycles(&mut self) -> Option<f64> {
        self.cycle = None;
        if self.plays() {
            return None;
        }
        let cycles = self.frame.cycles.iter().filter(|cycle| {
            !self.frame.is_behind(&cycle.items())
                || !matches!(self.frame.items.get(cycle.item), Some(Item { shape: Shape::Path(path, _), .. }) if path.key == cycle.key)
        });
        let next = next_turn(cycles, &self.frame.colors, staged_at());
        self.frame.cycles.clear();
        self.frame.arcs.clear();
        next
    }
}

pub(super) fn depth_after(items: &[Item], depth: usize) -> usize {
    items.iter().fold(depth, |depth, item| match item.shape {
        Shape::Group(Group::Keep { .. }, _) => depth + 1,
        Shape::Group(group, _) => depth.saturating_sub(group.reads()),
        _ => depth,
    })
}

fn next_turn<'a>(cycles: impl IntoIterator<Item = &'a Cycling>, colors: &[u32], time: f64) -> Option<f64> {
    cycles.into_iter().filter_map(|Cycling { cycle, .. }| {
        let turn = cycle.turn(time);
        let at = turn.rem_euclid(cycle.len as f64) as usize;
        let palette = &colors[cycle.start..][..cycle.len];
        let steps = (1..cycle.len).find(|step| palette[(at + step) % cycle.len] != palette[at])?;
        Some((turn + steps as f64) * cycle.every - cycle.ahead)
    }).reduce(f64::min)
}

impl Frame {
    pub(super) fn covered_prefix(&self, parts: &[super::part::Part], scale: f32) -> usize {
        if self.cycles.is_empty() && self.arcs.is_empty() && parts.is_empty() && !damage::SHOWS_DAMAGE.get() {
            return 0;
        }
        let shown = visible_tail(&self.items, self.viewport, scale);
        let start = self.items.len() - shown.len();
        if start == 0 || !shown[0].covers_viewport(self.viewport, scale) || parts.iter().any(|part| part.items.contains(&start)) {
            return 0;
        }
        start
    }
}

impl Scene {
    pub(super) fn now(&self) -> Self {
        let mut scene = self.clone();
        scene.time = staged_at();
        scene
    }

    fn cycles(&self) -> &[Cycling] {
        self.frame.as_deref().map_or(&[], |f| f.cycles.as_slice())
    }

    pub(super) fn colors(&self) -> &[u32] {
        self.frame.as_deref().map_or(&[], |f| f.colors.as_slice())
    }

    pub(super) fn cycles_in(&self, range: &Range<usize>) -> &[Cycling] {
        let at = |item| self.cycles().partition_point(|cycling| cycling.item < item);
        &self.cycles()[at(range.start)..at(range.end)]
    }

    pub(in crate::desktop) fn same_strip(&self, shown: &Self, window: &gpui::Window) -> bool {
        if self.scroll.is_some() || self.keeps_overlays() || shown.keeps_overlays() { return false; }
        let (Some(old), Some(new)) = (&shown.frame, &self.frame) else { return false };
        let (Some(a), Some(b)) = (&old.strip, &new.strip) else { return false };
        if a.viewport != b.viewport || a.items.start != b.items.start || !self.arcs().is_empty() || !shown.arcs().is_empty()
            || !old.software_reads.is_empty() || !new.software_reads.is_empty()
            || !self.cycles_in(&b.items).is_empty() || !shown.cycles_in(&a.items).is_empty()
            || self.parts.iter().any(|part| part.shown.is_some())
            || shown.parts.iter().any(|part| part.shown.as_ref().is_some_and(|view| {
                !a.items.contains(&part.items.start) || part.items.len() != 1 || !matches!(view.items(), [Item { shape: Shape::Image(_), .. }])
            }))
        { return false; }
        let scale = window.scale_factor();
        if let (Some(x), Some(y)) = (shown.indicator_offset(), self.indicator_offset())
            && (x * f64::from(scale)).round() != (y * f64::from(scale)).round() { return false; }
        let diff = Diff::new(shown, self);
        let mut left = a.items.end;
        let mut right = b.items.end;
        let mut by = gpui::Point::default();
        if let Some(scroll) = &shown.scroll {
            if scroll.band.items != a.items || scroll.thumb.is_none() || scroll.range().end != left + scroll.bars() || !a.viewport_images.is_empty()
                || !scroll.sample.finished && !scroll.panels.is_empty() && super::GlassPanel::needed(window.initial_effect_frame_time())
            { return false; }
            by = scroll.translation(scale);
            left += scroll.bars();
            for bar in scroll.shown_bars(shown.time).into_iter().flatten() {
                let Some(next) = diff.new.get(right) else { return false };
                if !bar.same_quad(next, scale) { return false; }
                right += 1;
            }
        }
        if diff.old.len() - left != diff.new.len() - right || !(0..a.items.start).all(|i| diff.eq(i, i)) { return false; }
        let mut before = shown.cycles().iter().peekable();
        let mut after = self.cycles().iter().peekable();
        for (i, j) in (left..diff.old.len()).zip(right..diff.new.len()) {
            match (before.next_if(|c| c.item == i), after.next_if(|c| c.item == j)) {
                (Some(x), Some(y)) => {
                    let (a, b) = (&diff.old[i], &diff.new[j]);
                    if a.curve != b.curve || a.clip != b.clip || !matches!((&a.shape, &b.shape), (Shape::Path(p, _), Shape::Path(q, _)) if p == q)
                        || x.color(shown.colors(), shown.time) != y.color(self.colors(), self.time)
                    { return false; }
                }
                (None, None) if diff.eq(i, j) => {}
                _ => return false,
            }
        }
        if before.next().is_some() || after.next().is_some() { return false; }
        let mut clips = a.clips.iter().peekable();
        let mut parts = shown.parts_in(&a.items).peekable();
        let mut rows = a.items.clone().filter_map(|i| {
            let original = clips.next_if(|(n, _)| a.items.start + n == i);
            let (item, clip) = if let Some((_, part)) = parts.next_if(|(span, _)| span.start == i) {
                (&part.items()[0], part.items()[0].clip)
            } else {
                (&diff.old[i], original.map_or(diff.old[i].clip, |(_, clip)| *clip))
            };
            let clip = if shown.scroll.is_none() { item.clip.intersect(&old.viewport) }
                else if clip == a.viewport { clip } else { (clip + by).intersect(&a.viewport) };
            item.in_strip(clip, by).then_some((item, clip))
        });
        for next in &diff.new[b.items.clone()] {
            if !next.in_strip(next.clip, Default::default()) { continue; }
            let Some((item, clip)) = rows.next() else { return false };
            if clip != next.clip || item.curve != next.curve || !diff.shifted(&item.shape, &next.shape, by) { return false; }
        }
        rows.next().is_none()
    }

    pub(super) fn items_alike(&self, other: &Self) -> bool {
        let (items, others) = (self.items(), other.items());
        if self.cycles().is_empty() {
            return items == others;
        }
        let mut turning = self.cycles().iter().peekable();
        items.len() == others.len()
            && items.iter().zip(others).enumerate().all(|(at, (a, b))| match (&a.shape, &b.shape) {
                (Shape::Path(line, _), Shape::Path(other, _)) if turning.next_if(|cycling| cycling.item == at).is_some() => {
                    a.clip == b.clip && a.curve == b.curve && line == other
                }
                _ => a == b,
            })
    }

    pub(super) fn same_cycle_colors(&self, before: f64) -> bool {
        self.visible_cycles().all(|Cycling { cycle, .. }| cycle.color(self.colors(), self.time) == cycle.color(self.colors(), before))
    }

    pub(super) fn cycles_alike(&self, other: &Self) -> bool {
        self.cycles() == other.cycles()
            && self.colors() == other.colors()
            && self.cycles().iter().all(|Cycling { cycle, .. }| cycle.turn(self.time) == cycle.turn(other.time))
    }

    pub(super) fn hidden(&self) -> usize {
        self.frame.as_deref().map_or(0, |frame| frame.hidden)
    }

    pub(super) fn visible_cycles(&self) -> impl Iterator<Item = &Cycling> {
        self.cycles().iter().filter(|cycling| !self.is_behind(&cycling.items()))
    }

    pub fn is_still(&self) -> bool {
        !self.handing_over() && !self.scrolling() && self.next_thumb().is_none() && self.visible_cycles().next().is_none() && self.arcs().iter().all(|arc| self.is_behind(&(arc.item..arc.item + 1))) && !self.has_parts()
    }

    pub fn next_turn(&self) -> Option<f64> {
        next_turn(self.visible_cycles(), self.colors(), self.time).into_iter().chain(self.next_part(false)).chain(self.next_thumb()).reduce(f64::min)
    }

    pub fn turns_by(&self, time: f64) -> bool {
        self.advancing() || self.scrolling() || self.next_thumb().is_some_and(|due| due <= time) || self.visible_cycles().any(|Cycling { cycle, .. }| cycle.turn(time) > cycle.turn(self.time))
            || [true, false].into_iter().filter_map(|follows| self.next_part(follows)).any(|due| due <= time)
    }

    fn visible_start(&self, scale: f32) -> usize {
        let start = self.frame.as_deref().map_or(0, |frame| frame.items.len() - visible_tail(&frame.items, frame.viewport, scale).len());
        start + usize::from(self.rows_cover_background(start, scale))
    }

    fn turning(&self, scale: f32, moving: &mut Vec<Range<usize>>) {
        moving.extend(self.visible_cycles().map(Cycling::items));
        for part in self.visible_parts() {
            if let Some(at) = part.fade_start() { moving.push(at..at + 1); }
            moving.push(part.items.clone());
        }
        if let Some(scroll) = &self.scroll {
            moving.push(scroll.range());
            moving.extend(scroll.panels.iter().map(|panel| panel.item..panel.item + 1));
        }
        let viewport = self
            .frame
            .as_ref()
            .map(|frame| frame.viewport)
            .unwrap_or_default();
        let cheap = |item: &Item| {
            is_plain(item)
                && !matches!(item.shape, Shape::Text(..))
                && (matches!(item.shape, Shape::Masked(..)) || !is_wide(item, viewport, scale))
        };
        let joins = |end: usize, start: usize| {
            start < end + MIN_STILL
                && self
                    .items()
                    .get(end..start)
                    .is_none_or(|gap| gap.iter().all(cheap))
        };
        moving.sort_by_key(|items| items.start);
        moving.dedup_by(|items, last| {
            if !joins(last.end, items.start) {
                return false;
            }
            last.end = last.end.max(items.end);
            true
        });
    }
}

fn is_plain_shape(shape: &Shape) -> bool {
    match shape {
        Shape::Quad(..) | Shape::Shadow(..) | Shape::Path(..) | Shape::Text(..) | Shape::Image(_) | Shape::Specks(_) | Shape::Turned(_) => true,
        Shape::Glass(_) | Shape::Blend(..) | Shape::Pattern(_) | Shape::Backdrop(_) => true,
        Shape::Masked(inner, _) => is_plain_shape(inner),
        _ => false,
    }
}

fn is_plain(item: &Item) -> bool {
    is_plain_shape(&item.shape)
}

fn has_groups(items: &[Item]) -> bool {
    items.iter().any(|item| matches!(item.shape, Shape::Group(..)))
}

pub(super) fn group_pairs(items: &[Item]) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    append_group_pairs(items, &mut Vec::new(), &mut pairs);
    pairs
}

fn append_group_pairs(items: &[Item], open: &mut Vec<usize>, pairs: &mut Vec<(usize, usize)>) {
    open.clear();
    for (at, item) in items.iter().enumerate() {
        match &item.shape {
            Shape::Group(Group::Keep { .. }, _) => open.push(at),
            Shape::Group(group, _) => {
                let from = open.len().saturating_sub(group.reads());
                pairs.extend(open.drain(from..).map(|open| (open, at)));
            }
            _ => {}
        }
    }
}

fn before_mask(items: &[Item], at: usize) -> usize {
    let start = match items.get(at).map(|item| &item.shape) {
        Some(Shape::Group(Group::Mask, _)) if at >= 2 => at - 2,
        Some(Shape::Quad(..)) if at >= 1 => at - 1,
        _ => return at,
    };
    match items.get(start..start + 3) {
        Some([
            Item { shape: Shape::Group(Group::Keep { clears: true }, kept), .. },
            Item { shape: Shape::Quad(_, _, Fill::Solid(_), ..), clip, .. },
            Item { shape: Shape::Group(Group::Mask, masked), .. },
        ]) if kept == clip && masked == clip => start,
        _ => at,
    }
}

fn is_outer_shadow(item: &Item) -> bool {
    matches!(&item.shape, Shape::Shadow(_, _, shadow) if !shadow.inset)
}

fn is_wide(item: &Item, viewport: Bounds<Pixels>, scale: f32) -> bool {
    let is_large = |bounds: Bounds<Pixels>| f32::from(bounds.size.width) * f32::from(bounds.size.height) * 2. >= f32::from(viewport.size.width) * f32::from(viewport.size.height);
    let may_be_large = match &item.shape {
        Shape::Text(..) | Shape::Group(..) => false,
        Shape::Quad(bounds, ..) => is_large(*bounds),
        _ => is_large(item.clip),
    };
    may_be_large && is_plain(item) && !is_outer_shadow(item) && is_large(damage::covered(item, scale))
}

fn work(item: &Item) -> usize {
    match &item.shape {
        Shape::Text(..) => TEXT_WORK,
        Shape::Row(row, _) => row.len() + row.texts * (TEXT_WORK - 1),
        _ => 1,
    }
}

fn has_many_texts(items: &[Item]) -> bool {
    let mut texts = 0;
    items.iter().any(|item| {
        texts += match &item.shape {
            Shape::Text(..) => 1,
            Shape::Row(row, _) => row.texts,
            _ => 0,
        };
        texts >= MIN_TEXTS
    })
}

pub(super) fn matching_items<'a>(shown: &'a Scene, scene: &'a Scene) -> impl Fn(&Item, &Item) -> bool + Copy + 'a {
    let diff = Diff::new(shown, scene);
    move |a, b| diff.items_eq(a, b)
}

#[derive(Clone, Copy)]
struct Diff<'a> {
    old: &'a [Item],
    old_stops: &'a [Stop],
    new: &'a [Item],
    new_stops: &'a [Stop],
    same_stops: bool,
}

impl Item {
    fn in_strip(&self, clip: Bounds<Pixels>, by: gpui::Point<Pixels>) -> bool {
        if clip.is_empty() { return false; }
        let bounds = match &self.shape {
            Shape::Quad(area, ..) | Shape::Blend(_, area, ..) => *area,
            Shape::Image(image) => image.bounds,
            Shape::Path(path, _) => path.area,
            Shape::Text(id, line, x, y, s, ..) => {
                let Some(area) = super::text::block(*id).and_then(|block| block.area(*line as usize, *x, *y, *s)) else { return true };
                area
            }
            Shape::Turned(t) => t.bounds().dilate(gpui::px(1.)),
            _ => return true,
        };
        (bounds + by).intersects(&clip)
    }
}

impl<'a> Diff<'a> {
    fn new(shown: &'a Scene, scene: &'a Scene) -> Self {
        let (old_stops, new_stops) = (shown.stops(), scene.stops());
        Self { old: shown.items(), old_stops, new: scene.items(), new_stops, same_stops: old_stops == new_stops }
    }

    fn fill_eq(self, a: &Fill, b: &Fill) -> bool {
        match (a, b) {
            (Fill::Gradient { angle: a1, start: s1, len: l1 }, Fill::Gradient { angle: a2, start: s2, len: l2 }) => {
                a1 == a2
                    && l1 == l2
                    && self.old_stops.get(*s1 as usize..*s1 as usize + usize::from(*l1))
                        == self.new_stops.get(*s2 as usize..*s2 as usize + usize::from(*l2))
            }
            _ => a == b,
        }
    }

    fn shifted(self, old: &Shape, new: &Shape, by: gpui::Point<Pixels>) -> bool {
        if by == gpui::Point::default() && self.shape_eq(old, new) { return true; }
        let dy = f32::from(by.y);
        match (old, new) {
            (Shape::Image(a), Shape::Image(b)) => {
                a.bounds + by == b.bounds && a.image + by == b.image && a.radii == b.radii && a.opacity == b.opacity && a.data.id == b.data.id
            }
            (Shape::Text(id, line, x, y, s, z, o, c), Shape::Text(k, m, u, v, t, w, h, d)) => {
                id == k && line == m && x == u && s == t && z == w && o == h && c == d && y + dy == *v
            }
            (Shape::Path(a, f), Shape::Path(b, g)) => {
                let (a, b) = (&a.contours, &b.contours);
                a.style == b.style && a.dash == b.dash && self.fill_eq(f, g)
                    && a.steps.iter().map(|s| s.moved(0., dy)).eq(b.steps.iter().copied())
            }
            (Shape::Turned(a), Shape::Turned(b)) => {
                a.id == b.id && a.place.moved(0., dy) == b.place && a.opacity == b.opacity && Rc::ptr_eq(&a.picture, &b.picture)
                    && a.clips.iter().map(|(area, radii)| (*area + by, *radii)).eq(b.clips.iter().copied())
            }
            (Shape::Quad(..) | Shape::Blend(..) | Shape::Row(..) | Shape::Shadow(..), _) =>
                super::replay::moved(old, by, |i, _| i).is_some_and(|item| self.shape_eq(&item, new)),
            _ => false,
        }
    }

    fn shape_eq(self, a: &Shape, b: &Shape) -> bool {
        match (a, b) {
            (Shape::Quad(b1, r1, f1, e1, c1), Shape::Quad(b2, r2, f2, e2, c2)) => {
                b1 == b2 && r1 == r2 && e1 == e2 && c1 == c2 && self.fill_eq(f1, f2)
            }
            (Shape::Path(o1, f1), Shape::Path(o2, f2)) => o1 == o2 && self.fill_eq(f1, f2),
            (Shape::Blend(m1, b1, r1, f1), Shape::Blend(m2, b2, r2, f2)) => {
                m1 == m2 && b1 == b2 && r1 == r2 && self.fill_eq(f1, f2)
            }
            (Shape::Masked(s1, m1), Shape::Masked(s2, m2)) => m1 == m2 && self.shape_eq(s1, s2),
            _ => a == b,
        }
    }

    fn items_eq(self, a: &Item, b: &Item) -> bool {
        if self.same_stops {
            a == b
        } else {
            a.clip == b.clip && a.curve == b.curve && self.shape_eq(&a.shape, &b.shape)
        }
    }

    fn eq(self, i: usize, j: usize) -> bool {
        self.items_eq(&self.old[i], &self.new[j])
    }

    fn matches_run(self, so: usize, sn: usize, old_end: usize, new_end: usize) -> bool {
        so + MIN_STILL <= old_end
            && sn + MIN_STILL <= new_end
            && (0..MIN_STILL).all(|k| self.eq(so + k, sn + k))
    }

    fn alike(self, old: Range<usize>, new: Range<usize>) -> usize {
        old.zip(new).take_while(|&(i, j)| self.eq(i, j)).count()
    }

    fn find_local_sync(self, old_rem: Range<usize>, new_rem: Range<usize>, allow_from_end: bool) -> Option<(usize, usize)> {
        let from_end = |sn: usize| allow_from_end.then(|| (sn + self.old.len()).checked_sub(self.new.len())).flatten();
        let limit = (new_rem.start + MAX_SHIFT + 1).min(new_rem.end);
        (new_rem.start..limit).find_map(|sn| {
            let step = sn - new_rem.start;
            let base = old_rem.start + step;
            let is_alike = |&so: &usize| {
                old_rem.contains(&so)
                    && !(so > old_rem.start && self.eq(so - 1, sn))
                    && if so == base && step <= MIN_STILL {
                        self.eq(so, sn)
                    } else {
                        self.matches_run(so, sn, old_rem.end, new_rem.end)
                    }
            };
            nearby(base, MAX_SHIFT).chain(from_end(sn)).find(is_alike).map(|so| (so, sn))
        })
    }

    fn fill_local_runs(self, old_rem: Range<usize>, new_rem: Range<usize>, allow_from_end: bool, runs: &mut Vec<Run>) {
        let (mut old, mut new) = (old_rem.start, new_rem.start);
        while old < old_rem.end && new < new_rem.end {
            let Some((so, sn)) = self.find_local_sync(old..old_rem.end, new..new_rem.end, allow_from_end) else {
                break;
            };
            let len = self.alike(so..old_rem.end, sn..new_rem.end);
            if len == 0 {
                break;
            }
            push_run(runs, Run { old: so..so + len, new: sn });
            (old, new) = (so + len, sn + len);
        }
    }

    fn append_anchored_runs(self, old_rem: Range<usize>, new_rem: Range<usize>, pieces: &[Piece], runs: &mut Vec<Run>) {
        let (old_start, old_end) = (old_rem.start, old_rem.end);
        let (new_start, new_end) = (new_rem.start, new_rem.end);
        let (m, n) = (old_end - old_start, new_end - new_start);
        if m < MIN_STILL || n < MIN_STILL || m > u32::MAX as usize {
            return;
        }
        let n_samp = (m - 1) / STRIDE + 1;
        let cap = (n_samp.saturating_mul(2)).next_power_of_two().max(16);
        let mask = cap - 1;
        let mut scratch = ANCHOR_SCRATCH.take();
        scratch.sample_hashes.clear();
        scratch.sample_hashes.extend(
            (0..n_samp).map(|k| hash_item(&self.old[old_start + k * STRIDE], self.old_stops)),
        );
        scratch.slots.clear();
        scratch.slots.resize(cap, Slot::EMPTY);
        scratch.next.clear();
        scratch.next.resize(n_samp, NONE_U32);
        scratch.found.clear();

        let (sample_hashes, slots, next, found) =
            (&scratch.sample_hashes, &mut scratch.slots, &mut scratch.next, &mut scratch.found);
        let mut has_overflow = false;
        for k in (0..n_samp).rev() {
            let h = sample_hashes[k];
            let mut idx = (h as usize) & mask;
            loop {
                let slot = &mut slots[idx];
                if slot.hash == 0 {
                    *slot = Slot { hash: h, head: k as u32, count: 1 };
                    break;
                }
                if slot.hash == h {
                    next[k] = slot.head;
                    slot.head = k as u32;
                    slot.count = slot.count.saturating_add(1);
                    if slot.count == MAX_BUCKET + 1 {
                        has_overflow = true;
                    }
                    break;
                }
                idx = (idx + 1) & mask;
            }
        }
        let lookup = |h: u64| -> Option<Slot> {
            let mut idx = (h as usize) & mask;
            loop {
                let slot = slots[idx];
                if slot.hash == 0 {
                    return None;
                }
                if slot.hash == h {
                    return Some(slot);
                }
                idx = (idx + 1) & mask;
            }
        };
        let overflow_pieces: Vec<(u64, usize)> = if has_overflow {
            let from = pieces.partition_point(|piece| piece.items.start < old_start);
            pieces[from..]
                .iter()
                .take_while(|piece| piece.items.end <= old_end)
                .filter(|piece| piece.items.len() >= MIN_STILL)
                .filter_map(|piece| {
                    let k = (piece.items.start - old_start).div_ceil(STRIDE);
                    let h = *sample_hashes.get(k)?;
                    lookup(h).filter(|slot| slot.count > MAX_BUCKET && slot.head as usize != k).map(|_| (h, old_start + k * STRIDE))
                })
                .collect()
        } else {
            Vec::new()
        };

        let mut overflow_budget = n.saturating_mul(MAX_BUCKET as usize);
        let mut prev_h = 0u64;
        for sn in new_start..new_end {
            let h = hash_item(&self.new[sn], self.new_stops);
            if let Some(slot) = lookup(h) {
                if slot.count <= MAX_BUCKET {
                    let mut cur = slot.head;
                    while cur != NONE_U32 {
                        let k = cur as usize;
                        let so = old_start + k * STRIDE;
                        cur = next[k];
                        if let Some(last) = found.last()
                            && sn < last.shown().end
                            && so >= last.old.start
                            && so - last.old.start == sn - last.new
                        {
                            continue;
                        }
                        if !self.eq(so, sn) {
                            continue;
                        }
                        let mut back = 0usize;
                        while back < STRIDE
                            && so > old_start + back
                            && sn > new_start + back
                            && self.eq(so - 1 - back, sn - 1 - back)
                        {
                            back += 1;
                        }
                        if back == STRIDE {
                            if has_overflow && lookup(sample_hashes[k - 1]).is_some_and(|prev| prev.count > MAX_BUCKET) {
                                let (mut bo, mut bn) = (so - STRIDE, sn - STRIDE);
                                let mut already = false;
                                while bo > old_start && bn > new_start && self.eq(bo - 1, bn - 1) {
                                    bo -= 1;
                                    bn -= 1;
                                    if (bo - old_start).is_multiple_of(STRIDE)
                                        && lookup(sample_hashes[(bo - old_start) / STRIDE]).is_none_or(|prev| prev.count <= MAX_BUCKET)
                                    {
                                        already = true;
                                        break;
                                    }
                                }
                                if !already {
                                    let fwd = self.alike(so + 1..old_end, sn + 1..new_end);
                                    let len = (so - bo) + 1 + fwd;
                                    if len >= MIN_STILL {
                                        found.push(Run { old: bo..bo + len, new: bn });
                                    }
                                }
                            }
                        } else {
                            let fwd = self.alike(so + 1..old_end, sn + 1..new_end);
                            let len = back + 1 + fwd;
                            if len >= MIN_STILL {
                                found.push(Run { old: so - back..so + 1 + fwd, new: sn - back });
                            }
                        }
                    }
                } else if overflow_budget > 0 && (sn == new_start || h != prev_h) {
                    let first_so = old_start + slot.head as usize * STRIDE;
                    let candidates = std::iter::once(first_so)
                        .chain(overflow_pieces.iter().filter_map(|&(ph, pso)| (ph == h).then_some(pso)));
                    for so in candidates {
                        if overflow_budget == 0 {
                            break;
                        }
                        overflow_budget -= 1;
                        if let Some(last) = found.last()
                            && sn < last.shown().end
                            && so >= last.old.start
                            && so - last.old.start == sn - last.new
                        {
                            continue;
                        }
                        if !self.eq(so, sn) {
                            continue;
                        }
                        let mut back = 0usize;
                        while back < STRIDE - 1
                            && so > old_start + back
                            && sn > new_start + back
                            && self.eq(so - 1 - back, sn - 1 - back)
                        {
                            back += 1;
                        }
                        let fwd = self.alike(so + 1..old_end, sn + 1..new_end);
                        let len = back + 1 + fwd;
                        overflow_budget = overflow_budget.saturating_sub(back + fwd);
                        if len >= MIN_STILL {
                            found.push(Run { old: so - back..so + 1 + fwd, new: sn - back });
                        }
                    }
                }
            }
            prev_h = h;
        }
        let chain = if found.is_empty() {
            Vec::new()
        } else {
            select_best_chain(found, old_start, m)
        };
        scratch.trim();
        ANCHOR_SCRATCH.set(scratch);
        if chain.is_empty() {
            return;
        }
        let (mut cur_old, mut cur_new) = (old_start, new_start);
        for run in chain {
            if cur_old < run.old.start && cur_new < run.new
                && (run.old.start - cur_old == run.new - cur_new || run.new - cur_new <= NEAR)
            {
                self.fill_local_runs(cur_old..run.old.start, cur_new..run.new, false, runs);
            }
            cur_old = run.old.end;
            cur_new = run.shown().end;
            push_run(runs, run);
        }
        if cur_old < old_end && cur_new < new_end
            && (old_end - cur_old == new_end - cur_new || new_end - cur_new <= NEAR)
        {
            self.fill_local_runs(cur_old..old_end, cur_new..new_end, false, runs);
        }
    }

    fn runs(self, pieces: &[Piece]) -> Vec<Run> {
        let (old_len, new_len) = (self.old.len(), self.new.len());
        let head = self.alike(0..old_len, 0..new_len);
        let tail = (1..=old_len.min(new_len) - head).take_while(|&k| self.eq(old_len - k, new_len - k)).count();
        let (old_end, new_end) = (old_len - tail, new_len - tail);
        let mut runs = vec![Run { old: 0..head, new: 0 }];
        let (mut old, mut new) = (head, head);
        while old < old_end && new < new_end {
            if let Some((so, sn)) = self.find_local_sync(old..old_end, new..new_end, true) {
                let len = self.alike(so..old_end, sn..new_end);
                if len == 0 {
                    break;
                }
                push_run(&mut runs, Run { old: so..so + len, new: sn });
                (old, new) = (so + len, sn + len);
            } else {
                self.append_anchored_runs(old..old_end, new..new_end, pieces, &mut runs);
                break;
            }
        }
        runs.push(Run { old: old_end..old_len, new: new_end });
        runs
    }
}

#[derive(Clone, Copy)]
struct Slot {
    hash: u64,
    head: u32,
    count: u32,
}

impl Slot {
    const EMPTY: Self = Self { hash: 0, head: NONE_U32, count: 0 };
}

fn push_run(runs: &mut Vec<Run>, run: Run) {
    if run.old.is_empty() {
        return;
    }
    if let Some(last) = runs.last_mut()
        && !last.old.is_empty()
        && last.old.end == run.old.start
        && last.shown().end == run.new
    {
        last.old.end = run.old.end;
    } else {
        runs.push(run);
    }
}

fn select_best_chain(found: &[Run], old_start: usize, old_span: usize) -> Vec<Run> {
    if found.len() <= 1 {
        return found.iter().map(|r| Run { old: r.old.clone(), new: r.new }).collect();
    }
    let k = found.len();
    let mut events: Vec<(usize, u8, u32)> = Vec::with_capacity(k * 2);
    for (idx, run) in found.iter().enumerate() {
        events.push((run.shown().end, 0, idx as u32));
        events.push((run.new, 1, idx as u32));
    }
    events.sort_unstable();
    let mut bit = vec![(0usize, NONE_U32); old_span + 2];
    let mut dp = vec![0usize; k];
    let mut prev = vec![NONE_U32; k];
    let mut trim = vec![0usize; k];
    let mut recent: Vec<u32> = Vec::with_capacity(8);
    let mut best_end = 0usize;
    let mut best_weight = 0usize;

    for (_, kind, idx_u32) in events {
        let j = idx_u32 as usize;
        if kind == 0 {
            let mut i = (found[j].old.end - old_start) + 1;
            let val = (dp[j], idx_u32);
            while i < bit.len() {
                if val.0 > bit[i].0 {
                    bit[i] = val;
                }
                i += 1usize << i.trailing_zeros();
            }
        } else {
            let rj = &found[j];
            let rj_len = rj.old.len();
            let mut i = (rj.old.start - old_start) + 1;
            let mut best = (0usize, NONE_U32);
            while i > 0 {
                if bit[i].0 > best.0 {
                    best = bit[i];
                }
                i -= 1usize << i.trailing_zeros();
            }
            let (mut total, mut pred, mut cut) = (best.0 + rj_len, best.1, 0usize);
            for &pi in &recent {
                let ri = &found[pi as usize];
                if ri.old.start < rj.old.start
                    && ri.new < rj.new
                    && ri.old.end < rj.old.end
                    && ri.shown().end < rj.shown().end
                {
                    let ov = ri.old.end.saturating_sub(rj.old.start).max(ri.shown().end.saturating_sub(rj.new));
                    if ov > 0 && ov < rj_len {
                        let cand = dp[pi as usize] + (rj_len - ov);
                        if cand > total {
                            (total, pred, cut) = (cand, pi, ov);
                        }
                    }
                }
            }
            dp[j] = total;
            prev[j] = pred;
            trim[j] = cut;
            let shift_j = rj.old.start.abs_diff(rj.new);
            let shift_best = found[best_end].old.start.abs_diff(found[best_end].new);
            if total > best_weight || (total == best_weight && shift_j < shift_best) {
                best_weight = total;
                best_end = j;
            }
            if recent.len() == 8 {
                recent.remove(0);
            }
            recent.push(idx_u32);
        }
    }

    let mut chosen = Vec::new();
    let mut cur = best_end as u32;
    while cur != NONE_U32 {
        let idx = cur as usize;
        let cut = trim[idx];
        let run = &found[idx];
        chosen.push(Run { old: run.old.start + cut..run.old.end, new: run.new + cut });
        cur = prev[idx];
    }
    chosen.reverse();
    chosen
}

#[inline]
fn f32_bits(v: f32) -> u32 {
    if v == 0. { 0 } else { v.to_bits() }
}

#[inline]
fn pack2(a: f32, b: f32) -> u64 {
    (u64::from(f32_bits(a)) << 32) | u64::from(f32_bits(b))
}

#[inline]
fn mix64(a: u64, b: u64) -> u64 {
    (a ^ b).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

#[inline]
fn hash_fill(fill: &Fill, stops: &[Stop]) -> u64 {
    match fill {
        Fill::Solid(c) => mix64(pack2(c.h, c.s), pack2(c.l, c.a)),
        Fill::FadeSheet { color: c, children } => mix64(pack2(c.h, c.a), u64::from(*children) ^ 0x2000_0001),
        Fill::Gradient { angle, start, len } => {
            let mut h = mix64(u64::from(f32_bits(*angle)), u64::from(*len) ^ 0x3000_0003);
            if let Some(first) = stops.get(*start as usize) {
                h = mix64(h, pack2(first.0, first.1.h) ^ pack2(first.1.l, first.1.a));
            }
            h
        }
    }
}

#[inline]
fn hash_shape(shape: &Shape, stops: &[Stop]) -> u64 {
    match shape {
        Shape::Row(row, offset) => mix64(
            Rc::as_ptr(row) as usize as u64 ^ 14,
            pack2(f32::from(offset.x), f32::from(offset.y)),
        ),
        Shape::Quad(b, _, fill, _, _) => {
            let p0 = pack2(f32::from(b.origin.x), f32::from(b.origin.y));
            let p1 = pack2(f32::from(b.size.width), f32::from(b.size.height));
            mix64(mix64(p0 ^ 1, p1), hash_fill(fill, stops))
        }
        Shape::Text(id, line, x, y, ..) => {
            mix64((u64::from(*id) << 32) | u64::from(*line), pack2(*x, *y) ^ 2)
        }
        Shape::Path(outline, fill) => mix64(outline.key ^ 3, hash_fill(fill, stops)),
        Shape::Shadow(b, _, s) => {
            let p0 = pack2(f32::from(b.origin.x), f32::from(b.origin.y));
            let p1 = pack2(f32::from(b.size.width), f32::from(b.size.height));
            mix64(mix64(p0 ^ 4, p1), pack2(f32::from(s.blur_radius), s.color.a))
        }
        Shape::Image(d) => {
            let p0 = pack2(f32::from(d.bounds.origin.x), f32::from(d.bounds.origin.y));
            mix64(p0 ^ 5, Arc::as_ptr(&d.data) as usize as u64)
        }
        Shape::Group(g, b) => {
            let p0 = pack2(f32::from(b.origin.x), f32::from(b.origin.y));
            let p1 = pack2(f32::from(b.size.width), f32::from(b.size.height));
            let tag = match *g {
                Group::Keep { clears } => 10 + u64::from(clears),
                Group::Mask => 12,
                Group::Over(o) => 13 ^ (u64::from(f32_bits(o)) << 8),
                Group::Cross(o) => 14 ^ (u64::from(f32_bits(o)) << 8),
                Group::Erase => 15,
                Group::Outside => 16,
                Group::Mix(_, o) => 17 ^ (u64::from(f32_bits(o)) << 8),
                Group::Blur(s) => 18 ^ (u64::from(f32_bits(s)) << 8),
            };
            mix64(mix64(p0 ^ 6, p1), tag)
        }
        Shape::Blend(_, b, _, fill) => {
            let p0 = pack2(f32::from(b.origin.x), f32::from(b.origin.y));
            mix64(p0 ^ 7, hash_fill(fill, stops))
        }
        Shape::Backdrop(bd) => {
            let p0 = pack2(f32::from(bd.bounds.origin.x), f32::from(bd.bounds.origin.y));
            let p1 = pack2(f32::from(bd.bounds.size.width), f32::from(bd.bounds.size.height));
            mix64(p0 ^ 8, p1)
        }
        Shape::Glass(g) => {
            let b = &g.effect.bounds;
            let p0 = pack2(b.origin.x.as_f32(), b.origin.y.as_f32());
            let p1 = pack2(b.size.width.as_f32(), b.size.height.as_f32());
            mix64(p0 ^ 9, p1)
        }
        Shape::Pattern(p) => {
            let p0 = pack2(f32::from(p.bounds.origin.x), f32::from(p.bounds.origin.y));
            mix64(p0 ^ 10, Rc::as_ptr(&p.picture) as usize as u64)
        }
        Shape::Turned(t) => mix64(t.id ^ 11, Rc::as_ptr(&t.picture) as usize as u64),
        Shape::Masked(inner, bands) => mix64(bands.len() as u64 ^ 12, hash_shape(inner, stops)),
        Shape::Specks(s) => {
            let first = s.first().map_or(0, |sp| pack2(sp.x, sp.y) ^ u64::from(sp.color));
            mix64(s.len() as u64 ^ 13, first)
        }
    }
}

#[inline]
fn hash_item(item: &Item, stops: &[Stop]) -> u64 {
    let h = hash_shape(&item.shape, stops);
    let x = h ^ (h >> 32);
    if x == 0 { 1 } else { x }
}

fn nearby(base: usize, most: usize) -> impl Iterator<Item = usize> {
    std::iter::once(base).chain((1..=most).flat_map(move |by| [Some(base + by), base.checked_sub(by)]).flatten())
}

struct Run {
    old: Range<usize>,
    new: usize,
}

impl Run {
    fn place(&self, items: &Range<usize>) -> Option<Range<usize>> {
        let is_inside = items.start >= self.old.start && items.end <= self.old.end;
        is_inside.then(|| self.new + items.start - self.old.start..self.new + items.end - self.old.start)
    }

    fn shown(&self) -> Range<usize> {
        self.new..self.new + self.old.len()
    }
}

struct Still {
    scene: Rc<Scene>,
    items: Range<usize>,
    letters: Rc<RefCell<Letters>>,
    held: Held,
}

impl Render for Still {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (scene, items, letters, held) = (self.scene.clone(), self.items.clone(), self.letters.clone(), self.held.clone());
        canvas(
            |_, _, _| {},
            move |_, _, window, cx| {
                panes::enter(window);
                damage::painted(&items);
                let mut letters = letters.borrow_mut();
                letters.begin_frame();
                group::hold(&held, || scene.paint_items(items, &mut letters, window, cx));
                letters.end_frame();
            },
        )
        .size_full()
    }
}

struct Piece {
    items: Range<usize>,
    hidden: usize,
    view: Option<Entity<Still>>,
    letters: Rc<RefCell<Letters>>,
    held: Held,
    is_kept: bool,
}

impl Piece {
    fn visible(&self) -> Range<usize> {
        self.items.start + self.hidden..self.items.end
    }
}

fn lines_of(pieces: &[Piece]) -> Option<Rc<ShownLines>> {
    Letters::shown(pieces.iter().map(|piece| &*piece.letters))
}

struct Cutter<'a> {
    scene: Rc<Scene>,
    start: usize,
    scale: f32,
    moving: &'a [Range<usize>],
    pieces: Vec<Piece>,
    lines: Option<Rc<ShownLines>>,
    views: VecDeque<Entity<Still>>,
}

impl<'a> Cutter<'a> {
    fn new(scene: &Scene, moving: &'a [Range<usize>], scale: f32) -> Self {
        let mut still = scene.clone();
        still.parts = Default::default();
        Self { scene: Rc::new(still), start: scene.visible_start(scale), scale, moving, pieces: Vec::new(), lines: None, views: VecDeque::new() }
    }

    fn hidden(&self, items: &Range<usize>) -> usize {
        self.start.clamp(items.start, items.end) - items.start
    }

    fn view(&mut self, items: Range<usize>, cx: &mut App) {
        if items.is_empty() || items.end <= self.start {
            return;
        }
        let hidden = self.hidden(&items);
        let letters: Rc<RefCell<_>> = Rc::new(self.lines.clone().map_or_else(Letters::default, Letters::after).into());
        let held = Held::default();
        let still = Still { scene: self.scene.clone(), items: items.start + hidden..items.end, letters: letters.clone(), held: held.clone() };
        let view = match self.views.pop_front() {
            Some(view) => {
                view.update(cx, |shown, cx| {
                    *shown = still;
                    cx.notify();
                });
                view
            }
            None => cx.new(|_| still),
        };
        self.pieces.push(Piece { items, hidden, view: Some(view), letters, held, is_kept: false });
    }

    fn follow(&mut self, gone: &[Piece]) {
        self.lines = lines_of(gone);
        self.views = gone.iter().filter_map(|piece| piece.view.clone()).collect();
    }

    fn keep(&mut self, piece: &Piece, items: Range<usize>, cx: &mut App) {
        let kept = Piece { items, hidden: piece.hidden, view: piece.view.clone(), letters: piece.letters.clone(), held: piece.held.clone(), is_kept: true };
        if let Some(view) = &kept.view {
            view.update(cx, |still, _| (still.scene, still.items) = (self.scene.clone(), kept.visible()));
        }
        self.pieces.push(kept);
    }

    fn split(&mut self, items: Range<usize>, most: usize, cx: &mut App) {
        let scene = self.scene.clone();
        let all = scene.items();
        let most = most.max(all[items.clone()].iter().map(work).sum::<usize>().div_ceil(MAX_CUTS));
        let (mut start, mut held) = (items.start, 0);
        let viewport = scene.frame.as_deref().map(|frame| frame.viewport).unwrap_or_default();
        for at in items.clone() {
            let is_wide = is_wide(&all[at], viewport, self.scale);
            if is_wide && at > start && !is_outer_shadow(&all[at - 1]) && before_mask(all, at) == at {
                self.view(start..at, cx);
                (start, held) = (at, 0);
            }
            held += work(&all[at]);
            if (is_wide || held >= most) && !is_outer_shadow(&all[at]) && before_mask(all, at + 1) == at + 1 {
                self.view(start..at + 1, cx);
                (start, held) = (at + 1, 0);
            }
        }
        self.view(start..items.end, cx);
    }

    fn cut(&mut self, items: Range<usize>, runs: &[Run], cx: &mut App) {
        let mut start = items.start;
        let from_run = runs.partition_point(|run| run.shown().end < items.start);
        for run in runs[from_run..].iter().map(Run::shown).take_while(|run| run.start <= items.end) {
            let mut end = run.end.min(items.end);
            if end > run.start && end < items.end && is_outer_shadow(&self.scene.items()[end - 1]) {
                end -= 1;
            }
            let from = before_mask(self.scene.items(), run.start).max(start);
            let end = before_mask(self.scene.items(), end).max(from);
            self.split(start..from, PIECE_WORK, cx);
            self.split(from..end, SMALL_PIECE_WORK, cx);
            start = end;
        }
        self.split(start..items.end, PIECE_WORK, cx);
    }

    fn fill(&mut self, items: Range<usize>, runs: &[Run], gone: &[Piece], cx: &mut App) {
        self.follow(gone);
        if self.lines.is_none() && has_many_texts(&self.scene.items()[items.clone()]) {
            self.lines = Some(Rc::default());
        }
        let mut start = items.start;
        for moving in self.moving.iter().filter(|moving| moving.start >= items.start && moving.end <= items.end) {
            self.cut(start..moving.start, runs, cx);
            self.pieces.push(Piece { items: moving.clone(), hidden: self.hidden(moving), view: None, letters: Rc::default(), held: Held::default(), is_kept: false });
            start = moving.end;
        }
        self.cut(start..items.end, runs, cx);
    }

    fn join(&mut self, cx: &mut App) {
        let scene = self.scene.clone();
        let is_even = |piece: &Piece| piece.view.is_some() && (!piece.is_kept || !has_groups(&scene.items()[piece.items.clone()]));
        while self.pieces.len() > MAX_PIECES {
            let pairs = self.pieces.windows(2).enumerate().filter(|(_, pair)| pair.iter().all(is_even));
            let size = |pair: &[Piece]| (!pair.iter().all(|piece| piece.is_kept), pair[1].items.end - pair[0].items.start);
            let Some((at, _)) = pairs.min_by_key(|(_, pair)| size(pair)) else { return };
            let items = self.pieces[at].items.start..self.pieces[at + 1].items.end;
            self.lines = lines_of(&self.pieces[at..at + 2]);
            self.views.clear();
            self.view(items, cx);
            let joined = self.pieces.pop();
            self.pieces.splice(at..at + 2, joined);
        }
    }

    fn steps(self, gone: Vec<Held>, left: Vec<Bounds<Pixels>>) -> Steps {
        Steps { pieces: self.pieces, left: left.into(), gone: gone.into(), is_whole: false }
    }
}

fn prune_torn_groups_active(
    shown_pairs: &[(usize, usize)],
    pairs: &[(usize, usize)],
    active: &[(Range<usize>, usize, usize)],
    places: &mut [Option<Range<usize>>],
) {
    if pairs.is_empty() || active.is_empty() {
        return;
    }
    let locate = |places: &[Option<Range<usize>>], at: usize| -> Option<(usize, usize)> {
        let pos = active.partition_point(|(range, _, _)| range.end <= at);
        let (range, old_start, idx) = active.get(pos)?;
        (places[*idx].is_some() && range.contains(&at)).then(|| (*idx, old_start + at - range.start))
    };
    loop {
        let mut changed = false;
        for &(open, close) in pairs {
            let (a, b) = (locate(places, open), locate(places, close));
            let torn = match (a, b) {
                (None, None) => false,
                (Some((_, so)), Some((_, sc))) => shown_pairs.binary_search_by_key(&(sc, so), |&(o, c)| (c, o)).is_err(),
                _ => true,
            };
            if torn {
                if let Some((idx, _)) = a {
                    places[idx] = None;
                    changed = true;
                }
                if let Some((idx, _)) = b {
                    places[idx] = None;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

#[cfg(test)]
fn prune_torn_groups_pairs(
    shown_pairs: &[(usize, usize)],
    pairs: &[(usize, usize)],
    kept_starts: &[usize],
    places: &mut [Option<Range<usize>>],
) {
    let active: Vec<(Range<usize>, usize, usize)> = kept_starts
        .iter()
        .zip(places.iter())
        .enumerate()
        .filter_map(|(idx, (&old_start, place))| Some((place.clone()?, old_start, idx)))
        .collect();
    prune_torn_groups_active(shown_pairs, pairs, &active, places);
}

fn prune_torn_groups(
    shown: &[Item],
    items: &[Item],
    kept_pieces: &[Piece],
    places: &mut [Option<Range<usize>>],
    scratch: &mut GroupScratch,
) {
    if !places.iter().any(Option::is_some) {
        return;
    }
    let GroupScratch { open, pairs, active } = scratch;
    append_group_pairs(items, open, pairs);
    if pairs.is_empty() {
        return;
    }
    let split = pairs.len();
    append_group_pairs(shown, open, pairs);
    let (pairs, shown_pairs) = pairs.split_at(split);
    active.extend(kept_pieces
        .iter()
        .zip(places.iter())
        .enumerate()
        .filter_map(|(idx, (piece, place))| Some((place.clone()?, piece.items.start, idx))));
    prune_torn_groups_active(shown_pairs, pairs, active, places);
}

#[test]
fn group_scans_share_space_but_never_an_unclosed_group() {
    let item = |group| Item { shape: Shape::Group(group, Default::default()), ..Item::blank() };
    let keep = || item(Group::Keep { clears: false });
    let mut open = Vec::new();
    let mut pairs = Vec::new();
    append_group_pairs(&[keep(), keep(), keep(), item(Group::Mask)], &mut open, &mut pairs);
    assert_eq!(pairs, [(1, 3), (2, 3)]);
    append_group_pairs(&[item(Group::Over(1.)), keep(), item(Group::Over(1.))], &mut open, &mut pairs);
    assert_eq!(pairs, [(1, 3), (2, 3), (1, 2)]);
}

#[test]
fn step_scratch_returns_empty_and_does_not_retain_large_frames() {
    let mut scratch = STEP_SCRATCH.take();
    scratch.moving.push(2..4);
    scratch.places.push(Some(2..4));
    scratch.groups.open.push(1);
    scratch.groups.pairs.push((1, 3));
    scratch.groups.active.push((2..4, 0, 1));
    let buffer = scratch.places.as_ptr();
    scratch.recycle();
    let mut next = STEP_SCRATCH.take();
    assert_eq!(next.places.as_ptr(), buffer);
    assert!(next.places.is_empty() && next.moving.is_empty());
    assert!(next.groups.open.is_empty() && next.groups.pairs.is_empty() && next.groups.active.is_empty());
    next.groups.pairs.reserve(MAX_PIECES * 4 + 1);
    next.recycle();
    assert_eq!(STEP_SCRATCH.take().groups.pairs.capacity(), 0);
}

pub struct Steps {
    pieces: Vec<Piece>,
    left: Cell<Vec<Bounds<Pixels>>>,
    gone: Cell<Vec<Held>>,
    is_whole: bool,
}

impl Steps {
    pub fn new(scene: &Scene, scale: f32, cx: &mut App) -> Self {
        Self::refill(scene, None, scale, cx)
    }

    pub fn refill(scene: &Scene, previous: Option<&Self>, scale: f32, cx: &mut App) -> Self {
        let mut scratch = STEP_SCRATCH.take();
        let moving = &mut scratch.moving;
        scene.turning(scale, moving);
        let mut cutter = Cutter::new(scene, moving, scale);
        cutter.fill(0..scene.items().len(), &[], &[], cx);
        let mut steps = cutter.steps(Vec::new(), Vec::new());
        scratch.recycle();
        if let Some(scroll) = &scene.scroll
            && let Some(body) = steps.pieces.iter_mut().find(|p| p.view.is_none() && p.items.contains(&scroll.band.items.start))
        {
            let old = previous.and_then(|s| s.pieces.iter().find(|p| p.view.is_none() && p.letters.borrow().scrolling()));
            if let Some(old) = old {
                body.letters = old.letters.clone();
            } else {
                *body.letters.borrow_mut() = Letters::scroll(scroll.sample.velocity < 0.);
            }
        }
        steps
    }

    pub fn between(shown: &Scene, scene: &Scene, kept: Option<&Self>, scale: f32, cx: &mut App) -> Option<Self> {
        let items = scene.items();
        if items.is_empty() {
            return None;
        }
        let kept_pieces = kept.map_or(&[][..], |kept| &kept.pieces);
        let runs = Diff::new(shown, scene).runs(kept_pieces);
        let mut scratch = STEP_SCRATCH.take();
        let moving = &mut scratch.moving;
        scene.turning(scale, moving);
        let mut cutter = Cutter::new(scene, moving, scale);
        let places = &mut scratch.places;
        {
            let mut runs = runs.iter().peekable();
            places.extend(kept_pieces.iter().map(|piece| {
                while runs.next_if(|run| run.old.end < piece.items.end).is_some() {}
                let place = runs.peek().filter(|_| piece.view.is_some())?.place(&piece.items)?;
                let is_still = moving.iter().all(|moving| moving.end <= place.start || moving.start >= place.end);
                (is_still && cutter.hidden(&place) == piece.hidden
                    && before_mask(items, place.start) == place.start && before_mask(items, place.end) == place.end).then_some(place)
            }));
        }
        prune_torn_groups(shown.items(), items, kept_pieces, places, &mut scratch.groups);
        let gone_pictures = kept_pieces.iter().zip(places.iter()).filter(|(_, place)| place.is_none()).map(|(piece, _)| piece.held.clone()).collect();
        let (mut start, mut gone) = (0, 0);
        for (at, place) in places.drain(..).enumerate() {
            let Some(place) = place else { continue };
            let piece = &kept_pieces[at];
            cutter.fill(start..place.start, &runs, &kept_pieces[gone..at], cx);
            (start, gone) = (place.end, at + 1);
            cutter.keep(piece, place, cx);
        }
        cutter.fill(start..items.len(), &runs, &kept_pieces[gone..], cx);
        cutter.join(cx);
        let mut left = kept.map(|kept| kept.left.take()).unwrap_or_default();
        left.extend(shown.places_outside(runs.iter().map(|run| run.old.clone())));
        let steps = cutter.steps(gone_pictures, left);
        scratch.recycle();
        Some(steps)
    }

    pub fn whole(scene: &Scene, kept: Option<&Self>, scale: f32, cx: &mut App) -> Option<Self> {
        let (items, hidden) = (0..scene.items().len(), scene.visible_start(scale));
        has_many_texts(scene.items()).then(|| {
            let lines = kept.and_then(|kept| lines_of(&kept.pieces)).unwrap_or_default();
            let letters = Rc::new(RefCell::new(Letters::after(lines)));
            let held = Held::default();
            let still = Still { scene: Rc::new(scene.clone()), items: hidden..items.end, letters: letters.clone(), held: held.clone() };
            let piece = Piece { items, hidden, view: Some(cx.new(|_| still)), letters, held, is_kept: false };
            let gone: Vec<_> = kept.iter().flat_map(|kept| &kept.pieces).map(|piece| piece.held.clone()).collect();
            Self { pieces: vec![piece], left: Cell::default(), gone: gone.into(), is_whole: true }
        })
    }

    pub fn is_whole(&self) -> bool {
        self.is_whole
    }

    pub fn plays(&self, scene: &Scene) -> bool {
        scene.visible_parts().all(|part| self.pieces.iter().all(|piece| piece.view.is_none() || piece.items.end <= part.items.start || piece.items.start >= part.items.end))
    }

    #[cfg(test)]
    pub fn shows_like_a_whole_frame(&self, scene: &Scene, scale: f32) -> bool {
        let shown = self.pieces.iter().flat_map(Piece::visible);
        shown.eq(scene.visible_start(scale)..scene.items().len())
    }

    pub fn prepaint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        self.pieces.iter().filter_map(|piece| {
            let mut element = piece.view.clone()?.cached(StyleRefinement::default().size_full()).into_any_element();
            element.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
            Some(element)
        }).collect()
    }

    pub fn paint(&self, scene: &Scene, views: Option<Vec<AnyElement>>, window: &mut Window, cx: &mut App) {
        scene.show_cursor(window);
        group::begin_steps(self.gone.take().into_iter());
        scene.begin_groups(0, window);
        let mut letters = Letters::default();
        let mut views = views.map(Vec::into_iter);
        for piece in &self.pieces {
            match &piece.view {
                Some(_) => match &mut views {
                    Some(views) => views.next().unwrap().paint(window, cx),
                    None => window.replay_canvas_child(),
                },
                None if views.is_some() && piece.letters.borrow().scrolling() => {
                    let mut saved = piece.letters.borrow_mut();
                    saved.begin_frame();
                    group::hold(&piece.held, || scene.paint_items(piece.visible(), &mut saved, window, cx));
                    saved.end_frame();
                }
                None => group::hold(&piece.held, || scene.paint_items(piece.visible(), &mut letters, window, cx)),
            }
        }
        let still = self.pieces.iter().filter(|piece| piece.view.is_some()).map(|piece| piece.visible().len()).sum();
        let moving = self.pieces.iter().filter(|piece| piece.view.is_none()).map(|piece| piece.items.clone());
        scene.mark_parts(still, moving, &self.left, window);
    }
}

#[cfg(all(test, feature = "capture"))]
pub fn path_cycle_at(colors: &[u32], time: f64, every: f64) -> bool {
    cycle_path(colors, time - staged_at(), every).is_some()
}

#[cfg(test)]
thread_local!(pub static REFUSES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

pub(super) fn cycle_path(colors: &[u32], ahead: f64, every: f64) -> Option<u32> {
    #[cfg(test)]
    if REFUSES.get() {
        return None;
    }
    stage(|s| {
        if s.parts.is_open()
            || s.layers.is_open()
            || s.blend.is_some()
            || !s.stops.is_empty()
            || !(1..=LONGEST).contains(&colors.len())
            || !ahead.is_finite()
            || !every.is_finite()
            || !(every > 0.)
        {
            return None;
        }
        if colors.iter().all(|&color| color == colors[0]) {
            s.cycle = None;
            return Some(colors[0]);
        }
        let start = s.frame.colors.len();
        s.frame.colors.extend_from_slice(colors);
        let cycle = Cycle { start, len: colors.len(), ahead, every };
        s.cycle = Some(cycle);
        Some(cycle.color(&s.frame.colors, staged_at()))
    })
}

#[cfg(all(test, feature = "capture"))]
mod covers {
    use super::super::*;
    use crate::desktop::media::tests::exclusive;

    #[test]
    fn non_finite_period_is_rejected() {
        let _guard = exclusive();
        reset();
        begin(rect(0., 0., 120., 90.), 1.);
        loom_path_begin();
        loom_path_move(2., 2.);
        loom_path_line(12., 12.);
        let colors = [0xff0000ff, 0x00ff00ff];
        for every in [f64::NEG_INFINITY, f64::NAN, 0., -1., f64::INFINITY] {
            assert_eq!(super::cycle_path(&colors, 0., every), None);
        }
        loom_path_stroke(colors[0], 2., 1, 1);
        let scene = end();
        assert_eq!(scene.next_turn(), None);
        assert!(scene.is_still());
    }

    fn start() {
        begin(rect(0., 0., 120., 90.), 1.);
        loom_path_begin();
        loom_path_move(2., 2.);
        loom_path_line(12., 12.);
        let colors = [0xff0000ff, 0x00ff00ff, 0x0000ffff];
        assert!(path_cycle_at(&colors, 0., 0.125));
        loom_path_stroke(colors[0], 2., 1, 1);
    }

    fn cover(width: f32, radius: f32, color: u32) {
        loom_quad(0., 0., width, 90., radius, radius, radius, radius, color, 0., 0);
    }

    #[test]
    fn a_cycle_waits_for_a_different_color_even_across_the_end() {
        let colors = [0xffff00ff, 0xffff00ff, 0x0000ffff, 0xffff00ff];
        let cycle = super::Cycle { start: 0, len: colors.len(), ahead: 0., every: 0.125 };
        let path = super::Cycling { item: 0, key: 0, shown: rect(0., 0., 1., 1.), cycle };
        assert_eq!(super::next_turn([&path], &colors, 0.), Some(0.25));
        assert_eq!(super::next_turn([&path], &colors, 0.375), Some(0.75));
    }

    #[test]
    fn a_constant_or_offscreen_cycle_requests_no_display_callback() {
        let _guard = exclusive();
        for (y, colors) in [(3., [0xffff00ff, 0xffff00ff]), (120., [0xff0000ff, 0x0000ffff])] {
            reset();
            begin(rect(0., 0., 120., 90.), 1.);
            loom_path_begin();
            loom_path_move(4., y);
            loom_path_line(14., y + 10.);
            assert!(path_cycle_at(&colors, 0., 0.04));
            loom_path_stroke(colors[0], 2., 1, 1);
            let scene = end();
            assert_eq!((scene.next_turn(), scene.next_look()), (None, None));
            assert!(scene.is_still());
        }
    }

    #[test]
    fn covered_cycle_needs_no_frame() {
        let _guard = exclusive();
        reset();
        start();
        cover(120., 0., 0x203040ff);
        let scene = end();
        assert_eq!(scene.next_turn(), None);
        assert!(scene.is_still());
        assert!(!scene.turns_by(scene.time + 1.));
    }

    extern "C" fn stop(_: u32, _: f64) -> f64 {
        -1.
    }

    #[test]
    fn only_motion_above_the_cover_runs() {
        let _guard = exclusive();
        reset();
        start();
        loom_part_begin();
        cover(20., 0., 0xffffffff);
        assert_ne!(loom_part_end(0., stop), 0);
        cover(120., 0., 0x203040ff);
        loom_part_begin();
        cover(10., 0., 0xffffffff);
        assert_ne!(loom_part_end(1., stop), 0);
        let scene = end();
        assert_eq!(scene.next_look(), None);
        assert_eq!(scene.next_turn(), Some(scene.time + 1.));
        assert!(!scene.turns_by(scene.time + 0.5));
        assert!(scene.step(scene.time + 0.5).is_some());
        assert!(scene.turns_by(scene.time + 1.));
    }

    #[test]
    fn an_uncovered_cycle_uses_the_elapsed_time() {
        let _guard = exclusive();
        reset();
        start();
        cover(120., 0., 0x203040ff);
        let covered = end();
        let later = covered.time + 0.625;
        assert!(!covered.turns_by(later));
        start();
        let shown = end().step(later).unwrap();
        assert_eq!(shown.cycles()[0].color(shown.colors(), later), rgba(0x0000ffff).into());
        assert_eq!(shown.next_turn(), Some(later + 0.125));
    }

    #[test]
    fn a_cover_that_can_show_the_cycle_keeps_it_running() {
        let _guard = exclusive();
        reset();
        for draw in [
            (|| cover(120., 24., 0x203040ff)) as fn(),
            || cover(120., 0., 0x203040aa),
            || cover(114., 0., 0x203040ff),
            || {
                assert!(loom_fade_begin());
                cover(120., 0., 0x203040ff);
                cover(15., 0., 0xffffff88);
                assert!(loom_fade_end(0.5));
            },
            || {
                assert!(loom_group_begin(0., 0., 120., 90., true));
                cover(120., 0., 0x203040ff);
                assert!(loom_group_end(1, 0.5));
            },
            || {
                loom_clip_push(8., 0., 112., 90.);
                cover(120., 0., 0x203040ff);
                loom_clip_pop();
            },
            || {
                assert!(soft::loom_turn_begin());
                cover(120., 0., 0x203040ff);
                assert!(soft::loom_turn_end(1., 0., 0., 1., 8., 0., 1.));
            },
            || {
                loom_part_begin();
                cover(120., 0., 0x203040ff);
                assert_ne!(loom_part_end(1., stop), 0);
            },
        ] {
            start();
            draw();
            let scene = end();
            assert!(scene.turns_by(scene.time + 0.125));
        }
    }

    #[test]
    fn a_removed_item_below_the_cover_leaves_no_mark() {
        let _guard = exclusive();
        reset();
        let old = SHOWS_DAMAGE.replace(true);
        begin(rect(0., 0., 120., 90.), 1.);
        cover(16., 0., 0xabcdefff);
        cover(120., 0., 0x203040ff);
        let scene = end();
        let gone = scene.places_outside(std::iter::once(1..2));
        let visible = scene.places_outside(std::iter::once(0..1));
        SHOWS_DAMAGE.set(old);
        assert!(gone.is_empty());
        assert_eq!(visible.len(), 1);
    }
}

#[cfg(all(test, feature = "capture"))]
mod diff_tests {
    use super::super::*;
    use super::{Diff, Steps, hash_item, prune_torn_groups_pairs};
    use crate::desktop::{group, media::tests::exclusive, stage::soft::{loom_turn_begin, loom_turn_end}};
    use gpui::{AnyWindowHandle, AppContext, Context, Entity, IntoElement, Render, Styled, TestAppContext, Window, canvas, px, size};
    use std::rc::Rc;

    const WIDE: f32 = 120.;
    const HIGH: f32 = 90.;

    #[derive(Clone, Copy)]
    enum Elem {
        Quad([f32; 4], f32, u32),
        Grad([f32; 4], f32, u32, u32, Option<u32>),
        Shadow([f32; 4], u32),
        Line([f32; 4], u32),
        ClipOpen([f32; 4]),
        ClipClose,
        FadeOpen,
        FadeClose(f32),
        GroupOpen([f32; 4]),
        GroupClose(f32),
        RoundOpen,
        RoundClose([f32; 4], f32),
        Turned([f32; 4], f32, u32),
        Speck(f32, f32, u32),
    }

    fn emit(elem: Elem) {
        match elem {
            Elem::Quad([x, y, w, h], r, color) => loom_quad(x, y, w, h, r, r, r, r, color, 0., 0),
            Elem::Grad([x, y, w, h], angle, a, b, mid) => {
                loom_gradient(angle);
                loom_gradient_stop(0., a);
                if let Some(m) = mid {
                    loom_gradient_stop(0.5, m);
                }
                loom_gradient_stop(1., b);
                loom_quad(x, y, w, h, 2., 2., 2., 2., 0, 0., 0);
            }
            Elem::Shadow([x, y, w, h], color) => loom_shadow(x, y, w, h, 4., 4., 4., 4., 0., 2., 6., 0., false, color),
            Elem::Line([x, y, w, h], color) => {
                loom_path_begin();
                loom_path_move(x, y);
                loom_path_line(x + w, y + h);
                loom_path_stroke(color, 2.5, 1, 1);
            }
            Elem::ClipOpen([x, y, w, h]) => loom_clip_push(x, y, w, h),
            Elem::ClipClose => loom_clip_pop(),
            Elem::FadeOpen => assert!(loom_fade_begin()),
            Elem::FadeClose(o) => {
                let _ = loom_fade_end(o);
            }
            Elem::GroupOpen([x, y, w, h]) => assert!(loom_group_begin(x, y, w, h, true)),
            Elem::GroupClose(o) => assert!(loom_group_end(1, o)),
            Elem::RoundOpen => loom_round_begin(),
            Elem::RoundClose(frame, r) => loom_round_end(frame, [r; 4], false),
            Elem::Turned([x, y, w, h], deg, color) => {
                let (sin, cos) = deg.to_radians().sin_cos();
                if loom_turn_begin() {
                    loom_quad(-w / 2., -h / 2., w, h, 0., 0., 0., 0., color, 0., 0);
                    let _ = loom_turn_end(cos, sin, -sin, cos, x + w / 2., y + h / 2., 1.);
                } else {
                    loom_quad(x, y, w, h, 1., 1., 1., 1., color, 0., 0);
                }
            }
            Elem::Speck(x, y, color) => {
                let specks = [LoomSpeck { x, y, w: 3., h: 3., color }, LoomSpeck { x: x + 4., y: y + 2., w: 2., h: 2., color }];
                loom_specks(specks.as_slice().into());
            }
        }
    }

    fn record_scene(elems: &[Elem], scale: f32) -> Scene {
        crate::desktop::glass::set_window_effects(true);
        begin(rect(0., 0., WIDE, HIGH), scale);
        loom_quad(0., 0., WIDE, HIGH, 0., 0., 0., 0., 0x18222dff, 0., 0);
        for &elem in elems {
            emit(elem);
        }
        end()
    }

    fn assert_runs_valid(shown: &Scene, scene: &Scene, runs: &[super::Run]) {
        let diff = Diff::new(shown, scene);
        let (mut prev_old, mut prev_new) = (0usize, 0usize);
        for run in runs {
            assert!(run.old.start >= prev_old, "old overlap: {prev_old} > {}", run.old.start);
            assert!(run.old.end <= shown.items().len(), "old oob");
            assert!(run.new >= prev_new, "new overlap: {prev_new} > {}", run.new);
            assert!(run.shown().end <= scene.items().len(), "new oob");
            for (o, n) in run.old.clone().zip(run.shown()) {
                assert!(diff.eq(o, n), "run mismatch at old={o}, new={n}");
            }
            prev_old = run.old.end;
            prev_new = run.shown().end;
        }
    }

    #[test]
    fn tiny_gaps_between_many_moving_parts_keep_one_piece() {
        extern "C" fn again(_: u32, _: f64) -> f64 {
            0.04
        }

        let _guard = exclusive();
        for masked in [false, true] {
            reset();
            begin(rect(0., 0., WIDE, HIGH), 1.);
            for i in 0..64 {
                let x = (i % 12) as f32 * 10.;
                let y = (i / 12) as f32 * 10.;
                loom_part_begin();
                emit(Elem::Quad([x, y, 5., 5.], 0., 0x0080ffff));
                assert_ne!(loom_part_end(0.04, again), 0);
                if i == 63 {
                    continue;
                }
                if masked {
                    let x = x + 6.;
                    soft::reveal_begin();
                    loom_shadow(
                        x, y, 2., 2., 0., 0., 0., 0., 0., 0., 1., 0., true, 0x203040ff,
                    );
                    assert!(soft::reveal_end([2., 2.], 0., false, false, [1., 0., 0., 1., x, y]));
                } else {
                    emit(Elem::Quad([x + 6., y, 2., 2.], 0., 0x203040ff));
                }
            }
            let scene = end();
            assert_eq!(scene.visible_parts().count(), 64);
            assert_eq!(
                scene
                    .items()
                    .iter()
                    .filter(|item| matches!(item.shape, Shape::Masked(..)))
                    .count(),
                if masked { 63 } else { 0 }
            );
            let stand = Harness::new(scene, 1.);
            let steps = stand.steps.as_ref().unwrap();
            assert_eq!(steps.pieces.len(), 1, "masked = {masked}");
            assert!(steps.pieces[0].view.is_none());
        }
    }

    struct StepsView {
        scene: Scene,
        steps: Option<Rc<Steps>>,
    }

    impl Render for StepsView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (scene, steps) = (self.scene.clone(), self.steps.clone());
            canvas(
                move |bounds, window, cx| steps.map(|steps| (steps.prepaint(bounds, window, cx), steps)),
                move |_, stills, window, cx| match stills {
                    Some((views, steps)) => steps.paint(&scene, Some(views), window, cx),
                    None => scene.paint(window, cx),
                },
            )
            .size_full()
        }
    }

    struct Harness {
        cx: TestAppContext,
        window: AnyWindowHandle,
        view: Entity<StepsView>,
        scale: f32,
        shown: Scene,
        steps: Option<Rc<Steps>>,
    }

    impl Harness {
        fn new(initial: Scene, scale: f32) -> Self {
            group::reset();
            let system = gpui_platform::current_text_system();
            let cx = TestAppContext::builder()
                .with_text_system(system)
                .with_renderer_factory(gpui_platform::current_headless_renderer)
                .build();
            let mut root = None;
            let mut initial_steps = None;
            let scene_clone = initial.clone();
            let window: AnyWindowHandle = cx
                .open_headless_window(size(px(WIDE), px(HIGH)), |_, cx| {
                    let steps = Rc::new(Steps::new(&scene_clone, scale, cx));
                    initial_steps = Some(steps.clone());
                    let view = cx.new(|_| StepsView { scene: scene_clone, steps: Some(steps) });
                    root = Some(view.clone());
                    view
                })
                .unwrap()
                .into();
            cx.platform().window(window).unwrap().simulate_scale_factor_change(scale);
            let mut this = Self { cx, window, view: root.unwrap(), scale, shown: initial, steps: initial_steps };
            this.draw();
            this
        }

        fn draw(&mut self) {
            self.cx
                .update_window(self.window, |_, window, cx| {
                    window.draw(cx).clear(cx);
                })
                .unwrap();
        }

        fn step(&mut self, next: Scene, force_refresh: bool) -> (usize, Vec<u8>) {
            let before = painted_items();
            let runs = Diff::new(&self.shown, &next).runs(self.steps.as_deref().map_or(&[][..], |s| &s.pieces));
            assert_runs_valid(&self.shown, &next, &runs);
            let next_steps = self.cx.update(|cx| {
                let steps = Steps::between(&self.shown, &next, self.steps.as_deref(), self.scale, cx).map(Rc::new);
                if let Some(s) = &steps {
                    assert!(s.shows_like_a_whole_frame(&next, self.scale));
                }
                self.view.update(cx, |v, cx| {
                    v.scene = next.clone();
                    v.steps = steps.clone();
                    cx.notify();
                });
                steps
            });
            self.shown = next;
            self.steps = next_steps;
            self.cx
                .update_window(self.window, |_, window, cx| {
                    if force_refresh {
                        window.refresh();
                    }
                    window.draw(cx).clear(cx);
                })
                .unwrap();
            let painted = painted_items() - before;
            let pixels = self
                .cx
                .update_window(self.window, |_, window, _| window.render_to_image().unwrap().into_bytes())
                .unwrap();
            (painted, pixels)
        }
    }

    #[test]
    fn a_page_background_stays_only_where_packed_rows_can_leave_holes() {
        let _guard = exclusive();
        let record = |scale, gap: f32, radius, alpha: u32, border, clipped, caret| {
            reset();
            begin(rect(0., 0., WIDE, HIGH), scale);
            emit(Elem::Quad([0., 0., WIDE, HIGH], 0., 0x18222dff));
            for i in 0..3 {
                let y = i as f32 * 30.;
                if clipped { loom_clip_push(0., y, WIDE - 1., 30.); }
                loom_quad(0., y, WIDE, 30. - gap, radius, radius, radius, radius, 0x479afe00 | alpha, border, 0x11223380);
                for x in [12., 28., 44.] {
                    emit(Elem::Quad([x, y + 4., 8., 10.], 0., 0xffabcdef));
                }
                if clipped { loom_clip_pop(); }
                stage(|s| {
                    let start = s.frame.items.len() as u32 - 4;
                    s.retain_row(&mut replay::LoomStretch { start, ..Default::default() });
                });
            }
            if caret {
                emit(Elem::Quad([6., 68., 1., 16.], 0., 0x00ffffff));
                stage(|s| s.put_blink(4, loom_render::runtime::HostedBlink { color: 0x00ffffff, elapsed: 0., interval: 0.5 }));
            }
            let scene = end();
            assert_eq!(scene.items().len(), 4 + usize::from(caret));
            scene
        };
        for scale in [1., 1.5, 2.] {
            let whole = record(scale, 0., 0., 255, 0., false, false);
            let mut harness = Harness::new(whole.clone(), scale);
            let count = |h: &mut Harness| h.cx.update_window(h.window, |_, window, _| {
                window.painted_quads().iter().filter(|quad| quad.bounds.size.height.0 == HIGH * scale).count()
            }).unwrap();
            assert_eq!(count(&mut harness), 0);
            assert!(harness.steps.as_ref().unwrap().pieces.iter().all(|piece| !piece.visible().is_empty()));
            harness.step(record(scale, 0., 0., 255, 0., false, true), false);
            assert_eq!(count(&mut harness), 0);
            for shown in [
                record(scale, 1., 0., 255, 0., false, false),
                record(scale, 0., 4., 255, 0., false, false),
                record(scale, 0., 0., 254, 0., false, false),
                record(scale, 0., 0., 255, 1., false, false),
                record(scale, 0., 0., 255, 0., true, false),
            ] {
                harness.step(shown, false);
                assert_eq!(count(&mut harness), 1);
                harness.step(whole.clone(), false);
                assert_eq!(count(&mut harness), 0);
            }
        }
    }

    #[test]
    fn an_offscreen_replacement_keeps_a_refill_quiet_until_it_changes_visible_pixels() {
        let _guard = exclusive();
        use crate::desktop::media::{Draw, tests::dummy_image};
        let view = rect(0., 0., WIDE, HIGH);
        let first = dummy_image(8, 8);
        let second = dummy_image(9, 9);
        for ink in [0xf1f5f8ff, 0x17212bff] {
            let page = |y, image, color| {
                let mut s = Stage { clips: vec![view], ..Stage::default() };
                s.frame.viewport = view;
                let strip = s.begin_strip(-50., f64::from(HIGH) + 50.).unwrap();
                let area = rect(4., y, 10., 10.);
                s.push(Some(area), Shape::Image(Draw::whole(area, image)));
                let bar = rect(20., 0., WIDE - 20., HIGH);
                s.push(Some(bar), Shape::Quad(bar, Default::default(), Fill::Solid(gpui::rgba(color).into()), Default::default(), Default::default()));
                s.end_strip(strip);
                let mut scene = Scene::default();
                scene.frame = Some(Rc::new(s.frame));
                scene
            };
            let mut source = page(-20., first.clone(), ink);
            let mut harness = Harness::new(source.clone(), 2.);
            assert_eq!(source.replace_picture(first.id, &second, [0.; 4]), Some((false, false)));
            let mut same = 0;
            harness.cx.update_window(harness.window, |_, window, _| {
                for next in [page(-25., second.clone(), ink), page(-9., second.clone(), ink), page(-25., second.clone(), ink - 256)] {
                    same += usize::from(next.same_strip(&source, window));
                }
            }).unwrap();
            assert_eq!(same, 1);
            assert_eq!(source.replace_picture(second.id, &first, [0., 11., 0., 0.]), Some((false, true)));
            assert_eq!(source.replace_picture(first.id, &second, [0., -11., 0., 0.]), Some((false, true)));
            for (position, visible) in [(38., true), (50., false)] {
                let mut moving = page(-20., first.clone(), ink);
                let motion = loom_render::presentation::Motion::hold(0., position).unwrap();
                moving.carry(ScrollBand { generation: 1, items: 0..2, viewport: view, prepared: 0. ..=100., origin: 50., motion }, 0.).unwrap();
                assert_eq!(moving.replace_picture(first.id, &second, [0.; 4]), Some((true, visible)));
            }
            let mut covered = page(20., first.clone(), ink);
            Rc::get_mut(covered.frame.as_mut().unwrap()).unwrap().hidden = 1;
            for (old, new) in [(&first, &second), (&second, &first)] {
                assert_eq!(covered.replace_picture(old.id, new, [0.; 4]), Some((false, false)));
            }
        }
    }

    fn verify_whole_frames(scenes: &[Scene], expected_pixels: &[Vec<u8>], scale: f32, label: &str) {
        group::reset();
        let system = gpui_platform::current_text_system();
        let mut cx = TestAppContext::builder()
            .with_text_system(system)
            .with_renderer_factory(gpui_platform::current_headless_renderer)
            .build();
        let mut root = None;
        let first = scenes[0].clone();
        let window: AnyWindowHandle = cx
            .open_headless_window(size(px(WIDE), px(HIGH)), |_, cx| {
                let view = cx.new(|_| StepsView { scene: first, steps: None });
                root = Some(view.clone());
                view
            })
            .unwrap()
            .into();
        let view = root.unwrap();
        cx.platform().window(window).unwrap().simulate_scale_factor_change(scale);
        for (step, (scene, got)) in scenes.iter().zip(expected_pixels).enumerate() {
            cx.update(|cx| {
                view.update(cx, |v, cx| {
                    v.scene = scene.clone();
                    v.steps = None;
                    cx.notify();
                });
            });
            let whole = cx
                .update_window(window, |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                    window.render_to_image().unwrap().into_bytes()
                })
                .unwrap();
            assert!(
                *got == whole,
                "{label} at scale {scale}, frame {step}: pixel diff ({} bytes differ)",
                got.iter().zip(&whole).filter(|(a, b)| a != b).count()
            );
        }
    }

    fn panel_grid(count: usize, y0: f32, salt: u32) -> Vec<Elem> {
        (0..count)
            .map(|i| {
                let x = (i % 15) as f32 * 7.5 + 2.;
                let y = y0 + (i / 15) as f32 * 5.;
                let color = 0x2040_60ff_u32.wrapping_add((i as u32 * 0x05_03_07 + salt) << 8) | 0xc0;
                if i % 11 == 5 {
                    Elem::Grad([x, y, 6., 4.], 90., color, 0x3390_ecff, None)
                } else if i % 13 == 7 {
                    Elem::Line([x, y, 5., 3.], color)
                } else {
                    Elem::Quad([x, y, 6., 4.], 1., color)
                }
            })
            .collect()
    }

    #[test]
    fn hash_item_agrees_with_items_eq_across_all_shapes() {
        let _guard = exclusive();
        reset();
        let build = |neg_zero: bool, extra_grad: bool| {
            let z = if neg_zero { -0.0_f32 } else { 0.0_f32 };
            begin(rect(z, z, WIDE, HIGH), 1.);
            if extra_grad {
                loom_gradient(45.);
                loom_gradient_stop(0., 0x112233ff);
                loom_gradient_stop(1., 0x445566ff);
                loom_quad(1., 1., 4., 4., 0., 0., 0., 0., 0, 0., 0);
            }
            loom_quad(10., z, 20., 12., z, 2., z, 2., 0x3390ecff, z, 0);
            loom_gradient(z);
            loom_gradient_stop(z, 0xff0000ff);
            loom_gradient_stop(0.5, 0x00ff00ff);
            loom_gradient_stop(1., 0x0000ffff);
            loom_quad(12., 14., 24., 16., 2., 2., 2., 2., 0, 0., 0);
            loom_shadow(8., 8., 30., 20., 4., 4., 4., 4., z, 2., 4., z, false, 0x00000080);
            loom_path_begin();
            loom_path_move(0., 4.);
            loom_path_line(20., 24.);
            loom_path_stroke(0xffaa00ff, 2., 1, 1);
            loom_blend(1, false);
            loom_quad(14., 14., 10., 10., z, z, z, z, 0x80ff80ff, 0., 0);
            assert!(loom_fade_begin());
            loom_quad(20., 20., 16., 12., 2., 2., 2., 2., 0x208020ff, 0., 0);
            loom_quad(24., 22., 16., 12., 2., 2., 2., 2., 0x802020ff, 0., 0);
            assert!(loom_fade_end(0.5));
            assert!(loom_group_begin(z, z, 60., 50., true));
            loom_quad(4., 4., 20., 20., 2., 2., 2., 2., 0x406080ff, 0., 0);
            assert!(loom_group_end(1, 0.75));
            let specks = [LoomSpeck { x: z, y: 2., w: 2., h: 2., color: 0xffffffff }];
            loom_specks(specks.as_slice().into());
            end()
        };
        let a = build(false, false);
        let b = build(true, true);
        let diff = Diff::new(&a, &b);
        assert!(!diff.same_stops);
        assert_eq!(a.items().len() + 1, b.items().len());
        for i in 0..a.items().len() {
            assert!(diff.eq(i, i + 1), "item {i} should match");
            assert_eq!(
                hash_item(&a.items()[i], a.stops()),
                hash_item(&b.items()[i + 1], b.stops()),
                "hash mismatch for equal item {i}"
            );
        }
        reset();
    }

    #[test]
    fn torn_group_fast_loop_matches_naive_reference() {
        let mut seed = 0x9e37_79b9_u32;
        let mut next = |most: usize| -> usize {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % most
        };
        let make_pairs = |n: usize, next: &mut dyn FnMut(usize) -> usize| -> Vec<(usize, usize)> {
            let mut open = Vec::new();
            let mut pairs = Vec::new();
            for at in 0..n {
                match next(5) {
                    0 | 1 => open.push(at),
                    2 if !open.is_empty() => {
                        let reads = if next(4) == 0 { 2 } else { 1 };
                        let from = open.len().saturating_sub(reads);
                        pairs.extend(open.drain(from..).map(|o| (o, at)));
                    }
                    _ => {}
                }
            }
            pairs
        };
        for case in 0..500 {
            let old_len = 20 + next(80);
            let new_len = 20 + next(80);
            let shown_pairs = make_pairs(old_len, &mut next);
            let pairs = make_pairs(new_len, &mut next);
            assert!(shown_pairs.windows(2).all(|w| (w[0].1, w[0].0) < (w[1].1, w[1].0)));
            let mut kept_starts = Vec::new();
            let mut places = Vec::new();
            let (mut o, mut n) = (0, 0);
            while o + 4 <= old_len && n + 4 <= new_len {
                let len = 1 + next(8).min(old_len - o).min(new_len - n);
                kept_starts.push(o);
                if next(3) != 0 {
                    places.push(Some(n..n + len));
                    n += len + next(4);
                } else {
                    places.push(None);
                    n += next(3);
                }
                o += len + next(3);
            }
            let mut expected = places.clone();
            loop {
                let shown_at = |at: usize| {
                    kept_starts
                        .iter()
                        .zip(&expected)
                        .find_map(|(&start, place)| place.as_ref().filter(|p| p.contains(&at)).map(|p| start + at - p.start))
                };
                let is_torn = |&&(open, close): &&(usize, usize)| match (shown_at(open), shown_at(close)) {
                    (None, None) => false,
                    (Some(o), Some(c)) => !shown_pairs.contains(&(o, c)),
                    _ => true,
                };
                let torn: Vec<usize> = pairs.iter().filter(is_torn).flat_map(|&(o, c)| [o, c]).collect();
                if torn.is_empty() {
                    break;
                }
                for place in &mut expected {
                    place.take_if(|p| torn.iter().any(|at| p.contains(at)));
                }
            }
            let mut actual = places;
            prune_torn_groups_pairs(&shown_pairs, &pairs, &kept_starts, &mut actual);
            assert_eq!(actual, expected, "case {case}");
        }
    }

    #[test]
    fn menu_or_banner_shift_with_concurrent_caret_keeps_interior_pieces() {
        let _guard = exclusive();
        reset();
        let header = panel_grid(40, 2., 1);
        let middle = panel_grid(240, 14., 77);
        let footer = panel_grid(36, 72., 200);
        let build = |menu_rows: usize, menu_step: u32, caret: bool| {
            let mut elems = header.clone();
            if menu_rows > 0 {
                elems.push(Elem::GroupOpen([10., 10., 60., 50.]));
                for r in 0..menu_rows {
                    elems.push(Elem::Quad([12., 12. + r as f32 * 2., 50., 1.8], 1., 0xee44_00ff_u32.wrapping_add((menu_step * 9 + r as u32) << 8) | 0xff));
                }
                elems.push(Elem::GroupClose(0.85));
            }
            elems.extend_from_slice(&middle);
            if caret {
                elems.push(Elem::Quad([100., 76., 2., 10.], 0., 0xff3b30ff));
            }
            elems.extend_from_slice(&footer);
            elems
        };
        let steps = [
            (0, 0, false),
            (22, 1, true),
            (24, 2, false),
            (26, 3, true),
            (18, 4, false),
            (0, 5, true),
            (24, 6, true),
            (0, 7, false),
        ];
        for scale in [1., 1.5, 2.] {
            let scenes: Vec<Scene> = steps.iter().map(|&(m, s, c)| record_scene(&build(m, s, c), scale)).collect();
            let mut harness = Harness::new(scenes[0].clone(), scale);
            let mut pixels = vec![harness.cx.update_window(harness.window, |_, w, _| w.render_to_image().unwrap().into_bytes()).unwrap()];
            let mut counts = Vec::new();
            for scene in &scenes[1..] {
                let (painted, img) = harness.step(scene.clone(), false);
                counts.push(painted);
                pixels.push(img);
            }
            drop(harness);
            verify_whole_frames(&scenes, &pixels, scale, "menu_with_caret");
            assert!(
                counts[0] < 160 && counts[1..].iter().all(|&c| c <= 35),
                "expected middle 240 items kept across shift > MAX_SHIFT + caret blink at {scale}, got {counts:?}"
            );
        }
        reset();
    }

    #[test]
    fn compensating_dual_edits_keep_shifted_middle() {
        let _guard = exclusive();
        reset();
        let prefix = panel_grid(32, 2., 3);
        let middle = panel_grid(220, 16., 55);
        let suffix = panel_grid(32, 74., 99);
        let make_box = |x: f32, n: usize, salt: u32| -> Vec<Elem> {
            (0..n).map(|i| Elem::Quad([x, 6. + i as f32 * 2., 18., 1.8], 0., 0x34c7_59ff_u32.wrapping_add((i as u32 + salt) << 8) | 0xff)).collect()
        };
        let build = |left_n: usize, right_n: usize, salt: u32| {
            let mut elems = prefix.clone();
            elems.extend(make_box(4., left_n, salt));
            elems.extend_from_slice(&middle);
            elems.extend(make_box(94., right_n, salt + 100));
            elems.extend_from_slice(&suffix);
            elems
        };
        let specs = [(20, 0, 1), (0, 20, 2), (20, 0, 3), (4, 16, 4), (16, 4, 5), (0, 20, 6)];
        for scale in [1., 2.] {
            let scenes: Vec<Scene> = specs.iter().map(|&(l, r, s)| record_scene(&build(l, r, s), scale)).collect();
            let mut harness = Harness::new(scenes[0].clone(), scale);
            let mut pixels = vec![harness.cx.update_window(harness.window, |_, w, _| w.render_to_image().unwrap().into_bytes()).unwrap()];
            let mut counts = Vec::new();
            for scene in &scenes[1..] {
                let (painted, img) = harness.step(scene.clone(), false);
                counts.push(painted);
                pixels.push(img);
            }
            drop(harness);
            verify_whole_frames(&scenes, &pixels, scale, "compensating_dual_edits");
            assert!(
                counts[1..].iter().all(|&c| c <= 65),
                "expected 220-item middle kept under compensating ±20 shifts at {scale}, got {counts:?}"
            );
        }
        reset();
    }

    #[test]
    fn long_scrolling_region_with_shift_and_second_edit_keeps_static_panels() {
        let _guard = exclusive();
        reset();
        let static_panel = panel_grid(180, 42., 31);
        let build = |scroll_n: usize, offset: f32, caret: bool| {
            let mut elems = Vec::new();
            for i in 0..scroll_n {
                elems.push(Elem::Quad([4. + (i % 8) as f32 * 12., 4. + (i / 8) as f32 * 6. + offset, 10., 4.], 1., 0x4488_ccff + ((i as u32) << 8)));
            }
            elems.push(Elem::FadeOpen);
            elems.extend_from_slice(&static_panel);
            elems.push(Elem::FadeClose(0.9));
            if caret {
                elems.push(Elem::Quad([108., 78., 2., 10.], 0., 0xffcc00ff));
            }
            elems
        };
        let specs = [(36, 0., false), (39, 1.5, true), (42, 3., false), (34, 4.5, true), (48, 6., false)];
        let scenes: Vec<Scene> = specs.iter().map(|&(n, o, c)| record_scene(&build(n, o, c), 1.5)).collect();
        let mut harness = Harness::new(scenes[0].clone(), 1.5);
        let mut pixels = vec![harness.cx.update_window(harness.window, |_, w, _| w.render_to_image().unwrap().into_bytes()).unwrap()];
        let mut counts = Vec::new();
        for scene in &scenes[1..] {
            let (painted, img) = harness.step(scene.clone(), false);
            counts.push(painted);
            pixels.push(img);
        }
        drop(harness);
        verify_whole_frames(&scenes, &pixels, 1.5, "long_scroll_with_shift");
        assert!(
            counts[1..].iter().all(|&c| c <= 65),
            "expected 180-item static panel kept behind >NEAR scrolling region + shift + caret: {counts:?}"
        );
        reset();
    }

    #[test]
    fn duplicate_widget_at_opposite_end_does_not_skip_large_middle() {
        let _guard = exclusive();
        reset();
        let widget: Vec<Elem> = (0..6)
            .map(|i| Elem::Quad([80. + i as f32 * 5., 76., 4., 6.], 1., 0xff3b_30ff - ((i as u32) << 8)))
            .collect();
        let middle = panel_grid(180, 10., 17);
        let build = |front: bool, caret: bool| {
            let mut elems = Vec::new();
            if front {
                elems.extend_from_slice(&widget);
            }
            elems.extend_from_slice(&middle);
            elems.extend_from_slice(&widget);
            if caret {
                elems.push(Elem::Quad([2., 82., 2., 6.], 0., 0x00ff00ff));
            }
            elems
        };
        let specs = [(false, true), (true, false), (false, true), (true, true), (false, false)];
        let scenes: Vec<Scene> = specs.iter().map(|&(f, c)| record_scene(&build(f, c), 1.)).collect();
        let mut harness = Harness::new(scenes[0].clone(), 1.);
        let mut pixels = vec![harness.cx.update_window(harness.window, |_, w, _| w.render_to_image().unwrap().into_bytes()).unwrap()];
        let mut counts = Vec::new();
        for scene in &scenes[1..] {
            let (painted, img) = harness.step(scene.clone(), false);
            counts.push(painted);
            pixels.push(img);
        }
        drop(harness);
        verify_whole_frames(&scenes, &pixels, 1., "duplicate_widget");
        assert!(
            counts[1..].iter().all(|&c| c <= 30),
            "duplicate widget should not skip 180-item middle: {counts:?}"
        );
        reset();
    }

    #[test]
    fn alternating_repeated_items_bound_the_total_length_of_overflow_matches() {
        let _guard = exclusive();
        reset();
        let pair = [
            Elem::Quad([10., 20., 40., 4.], 1., 0x3390ec80),
            Elem::Quad([20., 30., 40., 4.], 1., 0x1133aa80),
        ];
        let middle = pair.repeat(512);
        let mut shifted = panel_grid(24, 2., 22);
        shifted.extend_from_slice(&middle);
        shifted.push(Elem::Quad([100., 70., 3., 4.], 0., 0xff0000ff));
        let old = record_scene(&middle, 1.);
        let new = record_scene(&shifted, 1.);
        let runs = Diff::new(&old, &new).runs(&[]);
        assert_runs_valid(&old, &new, &runs);
        assert!(runs.iter().any(|run| run.old.len() == middle.len()));
        let scanned = super::ANCHOR_SCRATCH.with_borrow(|scratch| scratch.found.iter().map(|run| run.old.len()).sum::<usize>());
        assert!(scanned >= middle.len() && scanned <= new.items().len() * (super::MAX_BUCKET as usize + 1));
        reset();
    }

    #[test]
    fn repetitive_items_and_overflow_buckets_stay_exact_and_keep_runs() {
        let _guard = exclusive();
        reset();
        let repeated = vec![Elem::Quad([10., 20., 40., 4.], 1., 0x3390ec80); 60];
        let unique_tail = panel_grid(20, 40., 91);
        let build = |prefix_n: usize, caret: bool| {
            let mut elems = panel_grid(prefix_n, 2., 12);
            elems.extend_from_slice(&repeated);
            elems.extend_from_slice(&unique_tail);
            if caret {
                elems.push(Elem::Quad([100., 80., 3., 6.], 0., 0xff0000ff));
            }
            elems
        };
        let specs = [(0, false), (20, true), (0, true), (16, false), (20, false)];
        let scenes: Vec<Scene> = specs.iter().map(|&(p, c)| record_scene(&build(p, c), 1.)).collect();
        let mut harness = Harness::new(scenes[0].clone(), 1.);
        let mut pixels = vec![harness.cx.update_window(harness.window, |_, w, _| w.render_to_image().unwrap().into_bytes()).unwrap()];
        let mut counts = Vec::new();
        for scene in &scenes[1..] {
            let (painted, img) = harness.step(scene.clone(), false);
            counts.push(painted);
            pixels.push(img);
        }
        drop(harness);
        verify_whole_frames(&scenes, &pixels, 1., "repetitive_overflow");
        assert!(
            counts[1..].iter().all(|&c| c <= 45),
            "overflowed repeated run + suffix should stay cached: {counts:?}"
        );
        reset();
    }

    #[test]
    fn gradient_table_shift_with_large_offset_keeps_gradient_pieces() {
        let _guard = exclusive();
        reset();
        let middle: Vec<Elem> = (0..180)
            .map(|i| {
                let x = (i % 12) as f32 * 9. + 4.;
                let y = 16. + (i / 12) as f32 * 4.5;
                if i % 3 == 0 {
                    Elem::Grad([x, y, 7., 3.5], 90., 0xff5500ff + ((i as u32) << 8), 0x0055ffff, Some(0x88cc44ff))
                } else {
                    Elem::Quad([x, y, 7., 3.5], 1., 0x224466ff + ((i as u32) << 8))
                }
            })
            .collect();
        let build = |extra_grads: usize, caret: bool| {
            let mut elems = Vec::new();
            for i in 0..extra_grads {
                elems.push(Elem::Grad([2. + i as f32 * 4., 2., 3.5, 10.], 0., 0x102030ff + ((i as u32) << 16), 0xf0e0d0ff, None));
            }
            elems.extend_from_slice(&middle);
            if caret {
                elems.push(Elem::Quad([110., 80., 2., 8.], 0., 0xffffffff));
            }
            elems
        };
        let specs = [(0, false), (20, true), (12, false), (24, true), (0, false)];
        let scenes: Vec<Scene> = specs.iter().map(|&(g, c)| record_scene(&build(g, c), 2.)).collect();
        let mut harness = Harness::new(scenes[0].clone(), 2.);
        let mut pixels = vec![harness.cx.update_window(harness.window, |_, w, _| w.render_to_image().unwrap().into_bytes()).unwrap()];
        let mut counts = Vec::new();
        for scene in &scenes[1..] {
            let (painted, img) = harness.step(scene.clone(), false);
            counts.push(painted);
            pixels.push(img);
        }
        drop(harness);
        verify_whole_frames(&scenes, &pixels, 2., "gradient_shift");
        assert!(
            counts[1..].iter().all(|&c| c <= 55),
            "shifted gradient pieces under !same_stops should stay cached: {counts:?}"
        );
        reset();
    }

    #[test]
    fn a_wide_round_mask_stays_in_one_piece_across_edits() {
        let _guard = exclusive();
        reset();
        let record = |count: usize, color| {
            let mut elems = vec![Elem::RoundOpen];
            elems.extend((0..count).map(|i| Elem::Quad([(i % 12) as f32 * 10., (i / 12) as f32 * 10., 10., 10.], 0., color)));
            elems.push(Elem::Line([5., 5., 18., 18.], color));
            elems.push(Elem::RoundClose([6., 6., 108., 78.], 8.));
            record_scene(&elems, 1.)
        };
        let mut harness = Harness::new(record(61, 0xd23a57cb), 1.);
        let mask_is_whole = |scene: &Scene, steps: &Steps| {
            let items = scene.items();
            let close = items.iter().position(|item| matches!(item.shape, Shape::Group(Group::Mask, _))).unwrap();
            assert!(steps.pieces.iter().any(|piece| piece.visible().contains(&(close - 2)) && piece.visible().contains(&close)));
        };
        mask_is_whole(&harness.shown, harness.steps.as_ref().unwrap());
        let mut scenes = Vec::new();
        let mut pixels = Vec::new();
        for count in [62, 63, 64, 65, 94, 95, 96, 61] {
            let scene = record(count, 0x3181ffd0);
            let (_, image) = harness.step(scene.clone(), false);
            mask_is_whole(&scene, harness.steps.as_ref().unwrap());
            scenes.push(scene);
            pixels.push(image);
        }
        drop(harness);
        verify_whole_frames(&scenes, &pixels, 1., "wide_mask");
        reset();
    }

    #[test]
    fn randomized_1200_frames_large_shifts_groups_gradients_pixel_parity() {
        let _guard = exclusive();
        reset();
        let mut seed = 0x6a09_e667_u32;
        let mut next = |most: u32| -> u32 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % most
        };
        let make_block = |next: &mut dyn FnMut(u32) -> u32| -> Elem {
            let x = next(96) as f32;
            let y = next(68) as f32;
            let w = 4. + next(22) as f32;
            let h = 4. + next(18) as f32;
            let c1 = (next(0xffffff) << 8) | [0xff, 0xff, 0xc0, 0x80][next(4) as usize];
            let c2 = (next(0xffffff) << 8) | 0xff;
            match next(8) {
                0 => Elem::Grad([x, y, w, h], [0., 90., 180.][next(3) as usize], c1, c2, (next(2) == 0).then_some(0x4080c0ff)),
                1 => Elem::Shadow([x, y, w, h], 0x00000080),
                2 => Elem::Line([x, y, w, h], c1),
                3 => Elem::Turned([x, y, w.min(16.), h.min(14.)], [15., 30., 45.][next(3) as usize], c1),
                4 => Elem::Speck(x, y, c1),
                _ => Elem::Quad([x, y, w, h], [0., 2., 5.][next(3) as usize], c1),
            }
        };
        let make_group = |kind: u32, body: Vec<Elem>| -> Vec<Elem> {
            let mut out = Vec::with_capacity(body.len() + 2);
            match kind {
                0 => {
                    out.push(Elem::FadeOpen);
                    out.extend(body);
                    out.push(Elem::FadeClose(0.65));
                }
                1 => {
                    out.push(Elem::GroupOpen([4., 4., 112., 82.]));
                    out.extend(body);
                    out.push(Elem::GroupClose(0.8));
                }
                2 => {
                    out.push(Elem::RoundOpen);
                    out.extend(body);
                    out.push(Elem::RoundClose([6., 6., 108., 78.], 8.));
                }
                _ => {
                    out.push(Elem::ClipOpen([6., 6., 108., 78.]));
                    out.extend(body);
                    out.push(Elem::ClipClose);
                }
            }
            out
        };

        let mut total_frames = 0usize;
        let mut kept_frames = 0usize;
        for scale in [1., 1.25, 1.5, 2.] {
            let mut left_panel: Vec<Elem> = (0..45).map(|_| make_block(&mut next)).collect();
            let mut mid_panel: Vec<Elem> = (0..90).map(|_| make_block(&mut next)).collect();
            let mut right_panel: Vec<Elem> = (0..45).map(|_| make_block(&mut next)).collect();
            let mut banner: Vec<Elem> = Vec::new();
            let mut popup: Vec<Elem> = Vec::new();
            let mut mid_group = 0u32;
            let mut caret = false;

            let assemble = |left: &[Elem], ban: &[Elem], mid: &[Elem], mid_g: u32, pop: &[Elem], right: &[Elem], caret: bool| -> Vec<Elem> {
                let mut all = Vec::with_capacity(left.len() + ban.len() + mid.len() + pop.len() + right.len() + 8);
                all.extend_from_slice(left);
                if !ban.is_empty() {
                    all.extend(make_group(1, ban.to_vec()));
                }
                all.extend(make_group(mid_g, mid.to_vec()));
                if !pop.is_empty() {
                    all.extend(make_group(0, pop.to_vec()));
                }
                all.extend_from_slice(right);
                if caret {
                    all.push(Elem::Quad([104., 76., 2., 10.], 0., 0xff3b30ff));
                }
                all
            };

            let init_scene = record_scene(&assemble(&left_panel, &banner, &mid_panel, mid_group, &popup, &right_panel, caret), scale);
            let mut harness = Harness::new(init_scene.clone(), scale);
            let mut scenes = Vec::with_capacity(300);
            let mut pixels = Vec::with_capacity(300);

            for step in 0..300 {
                match next(10) {
                    0 | 1 => {
                        let n = if banner.is_empty() { 14 + next(24) as usize } else { 0 };
                        banner = (0..n).map(|_| make_block(&mut next)).collect();
                        caret = !caret;
                    }
                    2 | 3 => {
                        let k = 12 + next(16) as usize;
                        if step % 2 == 0 {
                            banner = (0..k).map(|_| make_block(&mut next)).collect();
                            popup.clear();
                        } else {
                            banner.clear();
                            popup = (0..k).map(|_| make_block(&mut next)).collect();
                        }
                    }
                    4 => {
                        let len = 20 + next(24) as usize;
                        left_panel = (0..len).map(|_| make_block(&mut next)).collect();
                        caret = !caret;
                    }
                    5 => {
                        let dup = right_panel[..6.min(right_panel.len())].to_vec();
                        banner = dup;
                        caret = !caret;
                    }
                    6 => {
                        let item = make_block(&mut next);
                        banner = vec![item; 16 + next(16) as usize];
                        popup = (0..next(8) as usize).map(|_| make_block(&mut next)).collect();
                    }
                    7 => {
                        mid_group = next(4);
                        caret = !caret;
                    }
                    8 => {
                        if !left_panel.is_empty() {
                            let idx = next(left_panel.len() as u32) as usize;
                            left_panel[idx] = make_block(&mut next);
                        }
                        if !right_panel.is_empty() {
                            let idx = next(right_panel.len() as u32) as usize;
                            right_panel[idx] = make_block(&mut next);
                        }
                    }
                    _ => {
                        if !mid_panel.is_empty() {
                            let idx = next(mid_panel.len() as u32) as usize;
                            mid_panel[idx] = make_block(&mut next);
                        }
                        caret = !caret;
                    }
                }
                let elems = assemble(&left_panel, &banner, &mid_panel, mid_group, &popup, &right_panel, caret);
                let scene = record_scene(&elems, scale);
                let total_items = scene.items().len();
                let force = step % 47 == 0;
                let (painted, img) = harness.step(scene.clone(), force);
                if !force && painted * 2 < total_items {
                    kept_frames += 1;
                }
                total_frames += 1;
                scenes.push(scene);
                pixels.push(img);
            }
            drop(harness);
            verify_whole_frames(&scenes, &pixels, scale, "randomized_1200");
        }
        assert_eq!(total_frames, 1200);
        assert!(kept_frames > 750, "expected strong cache retention across 1200 frames, got {kept_frames}/{total_frames}");
        reset();
    }
}
