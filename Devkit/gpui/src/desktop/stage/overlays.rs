use super::{Scene, Shape, cover::reads_frame, damage, group, layer, navigation, text, visible_tail};
use gpui::{App, BackdropEffect, Bounds, EffectImage, Pixels, Window, px};
use std::{cell::Cell, ops::Range, rc::Rc};

struct Sheet {
    display: Rc<BackdropEffect>,
    image: Rc<EffectImage>,
    still: Vec<Range<usize>>,
    overlays: Range<usize>,
}

#[derive(PartialEq)]
struct Moving {
    items: Range<usize>,
    part: Option<usize>,
}

pub(super) struct Page {
    sheets: Vec<Sheet>,
    moving: Vec<Moving>,
    direct: bool,
    saved: Cell<bool>,
    left: Cell<Vec<Bounds<Pixels>>>,
}

impl Scene {
    pub(in crate::desktop) fn resume_overlays(&mut self, shown: &Self) {
        let Some(page) = &self.overlays else { return };
        if !page.moving.iter().any(|entry| entry.part.is_none_or(|i| self.parts[i].is_loop())) { return; }
        let Some(old) = &shown.overlays else { return };
        let same = old.saved.get() && page.direct == old.direct && page.moving == old.moving && page.sheets.len() == old.sheets.len()
            && self.stops() == shown.stops() && self.parts_alike(shown)
            && page.sheets.iter().zip(&old.sheets).all(|(a, b)| {
                a.still == b.still && a.display.bounds == b.display.bounds && a.still.iter().all(|range| {
                    super::retained::same_layer(&self.items()[range.clone()], &shown.items()[range.clone()], PartialEq::eq)
                })
            });
        self.overlays = same.then(|| old.clone());
    }

    pub(in crate::desktop) fn reuse_overlay_layers(&mut self, shown: &Self) {
        let Some(old) = &shown.overlays else { return };
        let Some(page) = self.overlays.as_mut().and_then(Rc::get_mut) else { return };
        if old.moving != page.moving || old.sheets.len() != page.sheets.len() { return; }
        for i in page.moving.iter().filter_map(|entry| entry.part) {
            let part = &mut self.parts.edit()[i];
            part.due = part.due.min(shown.parts[i].due);
            part.sampled = shown.parts[i].sampled;
        }
        if old.saved.get() && old.sheets.iter().zip(&page.sheets).all(|(a, b)| {
            a.still == b.still && a.display.bounds == b.display.bounds
        }) {
            for (a, b) in old.sheets.iter().zip(&mut page.sheets) {
                b.display = a.display.clone();
                b.image = a.image.clone();
            }
            page.saved.set(true);
        }
    }
}

impl Page {
    pub(super) fn new(scene: &Scene, scale: f32, playing: bool) -> Option<Self> {
        let cycles = scene.visible_cycles().next().is_some();
        if !scene.arcs().is_empty() || cycles && !playing || !cycles && scene.parts.is_empty() {
            return None;
        }
        let frame = scene.frame.as_ref()?;
        let viewport = frame.viewport;
        let items = scene.items();
        let mut has_effect_pass = false;
        for (at, item) in items.iter().enumerate() {
            match &item.shape {
                Shape::Glass(glass) if glass.opening() => return None,
                Shape::Masked(inner, _) if reads_frame(inner) => return None,
                Shape::Group(group::Group::Keep { .. }, _)
                | Shape::Glass(_)
                | Shape::Backdrop(_) => {
                    has_effect_pass |= at >= scene.hidden() && item.clip.intersects(&viewport);
                }
                _ => {}
            }
        }
        let mut start = 0;
        let mut gaps = Vec::new();
        let mut moving: Vec<Moving> = Vec::new();
        let mut reaches = Vec::new();
        for cycle in scene.visible_cycles() {
            if let Some(previous) = moving.last_mut().filter(|entry| entry.items.end == cycle.item) {
                previous.items.end += 1;
            } else {
                if moving.len() == 64 { return None; }
                moving.push(Moving { items: cycle.items(), part: None });
            }
        }
        let mut inline = false;
        let mut blocks_inline = false;
        for (i, part) in scene.parts.iter().enumerate() {
            if !scene.shows_part(part) { continue; }
            if part.due == f64::INFINITY {
                if let Some(shown) = &part.shown {
                    if part.items.is_empty() && !shown.items().is_empty() { return None; }
                    blocks_inline |= part.inline().is_some();
                }
                continue;
            }
            if part.inline().is_some() {
                if !has_effect_pass || part.shown.is_none() { return None; }
                inline = true;
            }
            if moving.len() == 64 || part.is_loop() && !playing { return None; }
            moving.push(Moving { items: part.items.clone(), part: Some(i) });
        }
        if inline && (blocks_inline || moving.len() != 1) { return None; }
        if cycles { moving.sort_unstable_by_key(|entry| entry.items.start); }
        let mut direct = true;
        let mut needs_clear_space = false;
        for entry in &moving {
            if entry.items.start < start { return None; }
            let bounds = if let Some(index) = entry.part {
                let part = &scene.parts[index];
                needs_clear_space |= part.is_loop();
                direct &= part.can_paint_direct(scene);
                if let Some((at, _)) = part.inline() {
                    layer::drawn(&items[at])?
                } else {
                    part.overlay_area().or_else(|| part.picture_area(frame))?
                }
            } else {
                needs_clear_space = true;
                scene.cycles_in(&entry.items).iter().map(|cycle| cycle.shown).reduce(|a, b| a.union(&b))?
            };
            gaps.push(start..entry.items.start);
            start = entry.items.end;
            reaches.push(layer::whole_pixels(bounds.dilate(px(1. / scale)), scale));
        }
        let first = moving.first()?;
        gaps[0].start = items.len() - visible_tail(items, viewport, scale).len();
        if gaps[0].start > first.items.start { return None; }
        gaps.push(start..items.len());
        let mut pixels = 0u64;
        let mut sheets = Vec::new();
        let mut groups = vec![(0, viewport)];
        for (i, gap) in gaps.iter().enumerate().skip(1) {
            let mut area: Option<Bounds<Pixels>> = None;
            let mut separate = false;
            let mut reads = false;
            let changed = scene.parts_in(gap).flat_map(|(_, shown)| shown.items());
            for item in items[gap.clone()].iter().chain(changed) {
                let drawn = match &item.shape {
                    Shape::Row(row, by) => (row.ink + *by).intersect(&item.clip),
                    Shape::Backdrop(backdrop) => backdrop.read().union(&backdrop.bounds),
                    Shape::Group(_, area) => *area,
                    _ => damage::covered(item, scale),
                };
                if drawn.is_empty() { continue; }
                let drawn = drawn.dilate(px(2.)).intersect(&viewport);
                let current = groups.last().unwrap().0;
                separate |= reaches[current..i].iter().any(|reach| drawn.intersects(reach));
                reads |= reads_frame(&item.shape);
                area = Some(area.map_or(drawn, |bounds| bounds.union(&drawn)));
            }
            if reads && (separate || groups.len() > 1) { return None; }
            if inline && (separate || reads) || needs_clear_space && separate { return None; }
            if separate {
                groups.push((i, area?));
            } else if groups.len() > 1 && let Some(area) = area {
                let last = groups.last_mut().unwrap();
                last.1 = last.1.union(&area);
            }
        }
        for (i, &(from, bounds)) in groups.iter().enumerate() {
            let end = groups.get(i + 1).map_or(gaps.len(), |next| next.0);
            let area = group::area(bounds, scale)?;
            let size = [area.size.width, area.size.height].map(|side| side.as_f32() as u32);
            if size.iter().any(|side| *side == 0 || *side > 8192) { return None; }
            pixels += u64::from(size[0]) * u64::from(size[1]);
            if pixels > 12 << 20 { return None; }
            let image = navigation::texture(size);
            let offset = [area.left().as_f32(), area.top().as_f32()];
            let display = Rc::new(group::page_effect(image.clone(), offset, 1., area, i == 0));
            sheets.push(Sheet { display, image, still: gaps[from..end].to_vec(), overlays: from..end.min(moving.len()) });
        }
        Some(Self { sheets, moving, direct, saved: Cell::new(false), left: Cell::default() })
    }

    pub(super) fn moves(&self, index: usize) -> bool { self.moving.iter().any(|entry| entry.part == Some(index)) }

    pub(super) fn direct(&self) -> bool { self.direct && !damage::SHOWS_DAMAGE.get() }

    pub(super) fn paint(&self, scene: &Scene, window: &mut Window, cx: &mut App) {
        let mut letters = text::Letters::default();
        if !self.saved.replace(true) {
            group::begin_frame();
            for sheet in &self.sheets {
                for range in &sheet.still {
                    scene.paint_items(range.clone(), &mut letters, window, cx);
                }
                group::capture(sheet.image.clone(), sheet.display.bounds, window);
            }
        }
        for sheet in &self.sheets {
            window.paint_backdrop_effect(sheet.display.clone());
            for p in sheet.overlays.clone() {
                let entry = &self.moving[p];
                let Some(index) = entry.part else {
                    scene.paint_run(entry.items.clone(), &mut letters, window, cx);
                    continue;
                };
                let part = &scene.parts[index];
                if self.direct() {
                    part.paint_direct(scene, window);
                } else if let Some(shown) = &part.shown {
                    shown.paint_run(0..shown.items().len(), &mut letters, window, cx);
                } else {
                    scene.paint_run(part.items.clone(), &mut letters, window, cx);
                }
            }
        }
        scene.mark_parts(0, self.moving.iter().map(|entry| entry.items.clone()), &self.left, window);
    }
}
