use std::rc::Rc;

use crate::attributes::{Attributes, Name};
use crate::build::Builder;
use crate::geometry::{Rect, Transform, max};
use crate::path::PathSink;
use crate::style::{Style, is_inherit, keyword, resolve_font_size};
use crate::transform::{aspect, fit};
use crate::vector::{Clip, Node, Paint, Verb};
use crate::walk::{Group, Masked, Task, Visit};
use crate::xml::Element;
use crate::{Error, error, numbers, text};

const IGNORED: [&str; 14] = [
    "title",
    "desc",
    "metadata",
    "defs",
    "linearGradient",
    "radialGradient",
    "clipPath",
    "filter",
    "marker",
    "mask",
    "pattern",
    "symbol",
    "stop",
    "style",
];
const DRAWABLE: [&str; 12] = [
    "g", "svg", "a", "switch", "use", "path", "rect", "circle", "ellipse", "line", "polyline",
    "polygon",
];

pub(crate) fn is_shape(name: &str) -> bool {
    matches!(
        name,
        "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon"
    )
}

fn unsupported(name: &str) -> Option<&'static str> {
    Some(match name {
        "script" => "scripts are never run and are ignored",
        "foreignObject" => "foreignObject is not supported and is ignored",
        "image" => "images are not supported and are ignored",
        "text" => "text is not supported; convert it to paths",
        "animate" | "animateTransform" | "animateMotion" | "set" => {
            "SVG animations are ignored; animate with Loom modifiers"
        }
        "iframe" => "iframe is not supported and is ignored",
        "video" => "video is not supported and is ignored",
        "audio" => "audio is not supported and is ignored",
        _ => return None,
    })
}

impl<'a> Builder<'a> {
    fn switch_choice(&self, e: usize) -> Vec<usize> {
        if let Some(known) = self.tree[e].choice.get() {
            return known.into_iter().collect();
        }
        let chosen = self.chosen(e);
        self.tree[e].choice.set(Some(chosen));
        chosen.into_iter().collect()
    }

    fn chosen(&self, e: usize) -> Option<usize> {
        let mut eligible = self.tree[e].children.iter().copied().filter(|&c| {
            let child = &self.tree[c];
            child.passes_conditions() && !IGNORED.contains(&child.name.as_ref())
        });
        let first = eligible.clone().next();
        eligible
            .find(|&c| DRAWABLE.contains(&self.tree[c].name.as_ref()))
            .or(first)
    }

    pub fn visit(
        &mut self,
        e: usize,
        root: bool,
        parent: &Style,
        pending: Transform,
        extra: Transform,
    ) -> Result<(), Error> {
        self.spend_visit(1)?;
        let name = self.tree[e].name.clone();
        if IGNORED.contains(&name.as_ref()) || !self.tree[e].passes_conditions() {
            return Ok(());
        }
        if let Some(message) = unsupported(&name) {
            self.warn(message);
            return Ok(());
        }
        let mut p = self.props(e);
        let attrs = self.tree[e].attrs.clone();
        self.scan_unsafe(&attrs);
        if p.get(Name::Display)
            .is_some_and(|v| text::trimmed(v).eq_ignore_ascii_case("none"))
        {
            return Ok(());
        }
        let font_size = self.font_size;
        let style = self.inherit(parent, &p, root);
        if style.font_size != font_size {
            self.work.push(Task::Font(font_size));
        }
        self.font_size = style.font_size;
        self.styled(e, &name, &mut p, root, parent, style, pending, extra)
    }

    #[allow(clippy::too_many_arguments)]
    fn styled(
        &mut self,
        e: usize,
        name: &str,
        p: &mut Rc<Attributes<'a>>,
        root: bool,
        parent: &Style,
        mut style: Style,
        pending: Transform,
        extra: Transform,
    ) -> Result<(), Error> {
        if !p.others.is_empty() {
            self.warn_about_style(p, root);
        }
        let filtered = self.filtered == Some(e);
        if filtered {
            self.filtered = None;
            if name == "use" {
                without_position(p);
            }
        }
        let local = if filtered {
            Transform::IDENTITY
        } else {
            let own = if root {
                self.root_transform(p)
            } else {
                self.transform(p)
            };
            own.then(extra)
        };
        if !filtered
            && self.masked != Some(e)
            && let Some(target) = p.get(Name::Mask).and_then(|mask| self.mask_reference(mask))
        {
            self.work.push(Task::Masked(Box::new(Masked {
                e,
                target,
                space: local.then(pending),
                previous: self.masked,
                start: self.c.nodes.len(),
            })));
            self.masked = Some(e);
            self.work.push(Task::Visit(Box::new(Visit {
                e,
                root,
                parent: Rc::new(parent.clone()),
                pending,
                extra,
            })));
            return Ok(());
        }
        let opacity = if filtered { 1.0 } else { style.opacity };
        if let Some(value) = self.tree[e].use_opacity_for_children {
            style.opacity = value;
        }
        let clip = if filtered {
            -1
        } else {
            self.clip_reference(p.get(Name::ClipPath))?
        };
        let outer = self.outer_clips.get(&clip).cloned().unwrap_or_default();
        let boxed = outer
            .iter()
            .chain([&clip])
            .any(|&c| c >= 0 && !self.c.clips[c as usize].user_space);
        if boxed {
            self.box_clip_depth += 1;
            self.work.push(Task::Boxed);
        }
        self.clipped(
            e, name, p, root, parent, style, pending, local, filtered, opacity, clip, &outer,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn clipped(
        &mut self,
        e: usize,
        name: &str,
        p: &mut Rc<Attributes<'a>>,
        root: bool,
        parent: &Style,
        style: Style,
        mut pending: Transform,
        mut local: Transform,
        filtered: bool,
        opacity: f32,
        clip: i32,
        outer: &[i32],
    ) -> Result<(), Error> {
        if !filtered
            && let Some(filters) = p
                .get(Name::Filter)
                .and_then(|raw| self.usable_filters(raw, style.color))
        {
            let place = if name == "use" {
                self.use_placement(p).then(local)
            } else {
                local
            }
            .then(pending);
            let clips: Vec<i32> = outer.iter().copied().chain([clip]).collect();
            return self.draw_filtered(e, filters, root, parent, place, opacity, &clips);
        }
        let viewport = self.viewport;
        let mut visible = None;
        if name == "svg" && !root {
            let Some((fit, shown)) = self.nested_viewport(e, p) else {
                self.viewport = viewport;
                return Ok(());
            };
            local = fit.then(local);
            visible = shown;
        } else if name == "use" && !outer.is_empty() {
            local = self.use_placement(p).then(local);
            without_position(p);
        }
        let mut groups = Vec::new();
        let opened = self.open_clip_groups(outer, &mut local, &mut pending, &mut groups);
        if !groups.is_empty() || self.viewport != viewport {
            self.work.push(Task::Closing { groups, viewport });
        }
        opened?;
        self.drawn(e, name, p, style, pending, local, visible, opacity, clip)
    }

    fn open_clip_groups(
        &mut self,
        outer: &[i32],
        local: &mut Transform,
        pending: &mut Transform,
        groups: &mut Vec<usize>,
    ) -> Result<(), Error> {
        for &clip in outer {
            self.spend()?;
            let mut n = Node::group();
            n.transform = self.add_transform(local.then(*pending));
            n.clip = clip;
            groups.push(self.c.nodes.len());
            self.c.nodes.push(n);
            (*local, *pending) = (Transform::IDENTITY, Transform::IDENTITY);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn drawn(
        &mut self,
        e: usize,
        name: &str,
        p: &Attributes<'a>,
        style: Style,
        pending: Transform,
        local: Transform,
        visible: Option<Rect>,
        opacity: f32,
        clip: i32,
    ) -> Result<(), Error> {
        match name {
            "g" | "svg" | "a" | "switch" => {
                if name == "a" {
                    self.warn("links are not followed; <a> draws as a group");
                }
                let start = self.c.nodes.len();
                let children = if name == "switch" {
                    self.switch_choice(e)
                } else {
                    self.tree[e].children.clone()
                };
                let placed = local.then(pending);
                let (index, inner) = if opacity < 1.0 || clip >= 0 {
                    self.spend()?;
                    let index = self.c.nodes.len();
                    let mut n = Node::group();
                    n.transform = self.add_transform(placed);
                    n.opacity = opacity;
                    n.clip = clip;
                    self.c.nodes.push(n);
                    (Some(index), Transform::IDENTITY)
                } else {
                    (None, placed)
                };
                self.groups.push(Group {
                    index,
                    start,
                    visible: visible.map(|visible| (visible, placed)),
                    children,
                    next: 0,
                    style: Rc::new(style),
                    pending: inner,
                });
                self.work.push(Task::Group);
                Ok(())
            }
            "use" => self.use_element(e, p, &style, local, pending, opacity, clip),
            _ if is_shape(name) => {
                self.draw_shape(e, p, &style, local.then(pending), opacity, clip)
            }
            _ => {
                if !name.contains(':') {
                    self.warn(format!("<{name}> is not supported and is ignored"));
                }
                Ok(())
            }
        }
    }

    fn draw_shape(
        &mut self,
        e: usize,
        p: &Attributes<'a>,
        style: &Style,
        placement: Transform,
        opacity: f32,
        clip: i32,
    ) -> Result<(), Error> {
        if !style.visible && self.box_clip_depth == 0 {
            return Ok(());
        }
        let tiled = if style.visible {
            self.pattern(&style.fill)
        } else {
            None
        };
        let mut fill = if style.visible && tiled.is_none() {
            self.resolve(&style.fill, style.color)?
        } else {
            Paint::None
        };
        let has_markers = style.visible && !style.markers.is_empty();
        let marked = has_markers && self.box_clip_depth == 0;
        if has_markers && !marked {
            self.warn("markers under an objectBoundingBox clip are ignored");
        }
        let mut stroke = if style.visible && (style.stroke_width > 0.0 || marked) {
            self.resolve(&style.stroke, style.color)?
        } else {
            Paint::None
        };
        if fill.is_none()
            && stroke.is_none()
            && !marked
            && self.box_clip_depth == 0
            && tiled.is_none()
        {
            return Ok(());
        }
        let (verb_start, point_start) = (self.c.verbs.len(), self.c.points.len());
        let joins = self.shape(e, p, marked);
        let verb_count = self.c.verbs.len() - verb_start;
        if verb_count == 0 {
            return Ok(());
        }
        if (self.is_box_gradient(fill) || self.is_box_gradient(stroke)) && self.is_flat(point_start)
        {
            fill = self.without_box(fill, &style.fill, style.color);
            stroke = self.without_box(stroke, &style.stroke, style.color);
        }
        let mut n = Node {
            transform: self.add_transform(placement),
            opacity,
            clip,
            verb_start: verb_start as i32,
            verb_count: verb_count as i32,
            point_start: point_start as i32,
            fill,
            fill_opacity: style.fill_opacity,
            even_odd: style.even_odd,
            stroke,
            stroke_opacity: style.stroke_opacity,
            stroke_width: style.stroke_width,
            cap: style.cap,
            join: style.join,
            miter: style.miter,
            ..Node::default()
        };
        if !style.dash.is_empty() && !n.stroke.is_none() {
            let (dash, offset) = self.scaled_dashes(e, &n, style);
            if !dash.is_empty() {
                n.dash_start = self.c.dashes.len() as i32;
                n.dash_count = dash.len() as i32;
                self.c.dashes.extend_from_slice(&dash);
                n.dash_offset = offset;
            }
        }
        if let Some(target) = tiled {
            self.draw_patterned(n, target, style, marked, &joins)
        } else if marked || (style.stroke_first && !n.fill.is_none() && !n.stroke.is_none()) {
            self.append_layers(n, style, marked, &joins)
        } else {
            self.append_shape(n)
        }
    }

    pub fn close_group(&mut self, index: usize) {
        self.c.nodes[index].end = self.c.nodes.len() as i32;
        if self.c.nodes.len() == index + 1 {
            self.c.nodes.pop();
        }
    }

    pub fn append_shape(&mut self, shape: Node) -> Result<(), Error> {
        self.spend()?;
        let mut node = shape;
        if node.stroke.is_none() {
            (
                node.stroke_opacity,
                node.stroke_width,
                node.cap,
                node.join,
                node.miter,
            ) = (1.0, 1.0, 0, 0, 4.0);
            (node.dash_start, node.dash_count, node.dash_offset) = (0, 0, 0.0);
        }
        node.end = self.c.nodes.len() as i32 + 1;
        self.c.nodes.push(node);
        Ok(())
    }

    fn scaled_dashes(&self, e: usize, n: &Node, style: &Style) -> (Vec<f32>, f32) {
        let plain = || (style.dash.to_vec(), style.dash_offset);
        let Some(authored) = self.tree[e]
            .attrs
            .get(Name::PathLength)
            .and_then(|v| text::double(text::trimmed(v)))
            .filter(|&v| v >= 0.0)
        else {
            return plain();
        };
        let length = self.c.outline_length(n);
        if authored == 0.0 {
            let dot = style.dash[0] == 0.0 && style.dash[1] > 0.0;
            let dash = if dot && length < 1e6 {
                vec![0.0, length as f32 + 1.0]
            } else {
                Vec::new()
            };
            return (dash, 0.0);
        }
        let scale = (length / authored) as f32;
        let offset = style.dash_offset.abs();
        let longest = style
            .dash
            .iter()
            .copied()
            .chain([offset])
            .fold(style.dash[0], max);
        if !(scale > 0.0 && longest * scale < 1e7) {
            return plain();
        }
        (
            style.dash.iter().map(|v| v * scale).collect(),
            style.dash_offset * scale,
        )
    }

    pub fn nested_viewport(
        &mut self,
        e: usize,
        p: &Attributes,
    ) -> Option<(Transform, Option<Rect>)> {
        let x = p
            .get(Name::X)
            .and_then(|v| self.length(v, 0))
            .unwrap_or(0.0);
        let y = p
            .get(Name::Y)
            .and_then(|v| self.length(v, 1))
            .unwrap_or(0.0);
        let attrs = self.tree[e].attrs.clone();
        let view = numbers::list(attrs.get(Name::ViewBox).unwrap_or(""));
        let vw = p
            .get(Name::Width)
            .and_then(|v| self.length(v, 0))
            .unwrap_or(self.viewport.0);
        let vh = p
            .get(Name::Height)
            .and_then(|v| self.length(v, 1))
            .unwrap_or(self.viewport.1);
        if !(vw > 0.0 && vh > 0.0) {
            return None;
        }
        self.viewport = (vw, vh);
        let mut t = Transform::translation(x, y);
        if view.len() == 4 && view[2] > 0.0 && view[3] > 0.0 {
            let (align, slice) = aspect(attrs.get(Name::PreserveAspectRatio));
            t = fit(
                Rect::new(view[0], view[1], view[2], view[3]),
                (vw, vh),
                align,
                slice,
            )
            .then(t);
            self.viewport = (view[2], view[3]);
        }
        if !self.clips_overflow(e) {
            return Some((t, None));
        }
        Some((t, Some(t.inverted().rect(Rect::new(x, y, vw, vh)))))
    }

    pub fn clips_overflow(&mut self, e: usize) -> bool {
        let mut element = e;
        loop {
            let p = self.props(element);
            let Some(value) = p.get(Name::Overflow) else {
                break;
            };
            if is_inherit(value) {
                let Some(parent) = self.tree[element].parent else {
                    return false;
                };
                element = parent;
                continue;
            }
            match keyword(value).as_str() {
                "visible" | "auto" | "initial" | "unset" => return false,
                "hidden" | "scroll" | "clip" => return true,
                _ => break,
            }
        }
        let name = self.tree[element].name.as_ref();
        matches!(name, "marker" | "symbol" | "pattern")
            || (name == "svg" && self.tree[element].parent.is_some())
    }

    pub fn reaches_outside(&self, visible: Rect, start: usize, to_viewport: Transform) -> bool {
        let slack = max(visible.width(), visible.height()) / 10_000.0;
        let mut groups: Vec<(usize, Transform)> = Vec::new();
        for (index, n) in self.c.nodes.iter().enumerate().skip(start) {
            while groups.last().is_some_and(|&(end, _)| end <= index) {
                groups.pop();
            }
            let t = self
                .c
                .transform(n.transform)
                .then(groups.last().map_or(to_viewport, |g| g.1));
            if n.group {
                if n.effect >= 0 {
                    return true;
                }
                groups.push((n.end as usize, t));
                continue;
            }
            let edge = if n.stroke.is_none() {
                0.0
            } else {
                f64::from(n.stroke_width) / 2.0
            };
            let mut point = n.point_start as usize;
            for &verb in &self.c.verbs[n.verbs()] {
                for _ in 0..Verb::from_byte(verb).map_or(0, Verb::point_count) {
                    let around = Rect::new(
                        f64::from(self.c.points[point]) - edge,
                        f64::from(self.c.points[point + 1]) - edge,
                        edge * 2.0,
                        edge * 2.0,
                    );
                    let b = t.rect(around);
                    if !(b.min_x() >= visible.min_x() - slack
                        && b.min_y() >= visible.min_y() - slack
                        && b.max_x() <= visible.max_x() + slack
                        && b.max_y() <= visible.max_y() + slack)
                    {
                        return true;
                    }
                    point += 2;
                }
            }
        }
        false
    }

    pub fn clip_contents(
        &mut self,
        start: usize,
        visible: Rect,
        t: Transform,
    ) -> Result<(), Error> {
        if !self.reaches_outside(visible, start, t.inverted()) {
            return Ok(());
        }
        self.spend()?;
        let transform = self.add_transform(t);
        let clip = self.rectangle_clip(visible, transform)?;
        self.wrap(
            start,
            Node {
                clip,
                ..Node::group()
            },
        );
        Ok(())
    }

    pub fn wrap(&mut self, start: usize, mut group: Node) {
        for node in &mut self.c.nodes[start..] {
            node.end += 1;
        }
        group.group = true;
        group.end = self.c.nodes.len() as i32 + 1;
        self.c.nodes.insert(start, group);
    }

    pub fn rectangle_clip(&mut self, bounds: Rect, transform: i32) -> Result<i32, Error> {
        self.spend()?;
        let mut rectangle = PathSink {
            points: Vec::new(),
            verbs: Vec::new(),
            joins: None,
        };
        rectangle.rect(
            bounds.min_x(),
            bounds.min_y(),
            bounds.width(),
            bounds.height(),
            0.0,
            0.0,
        );
        let start = self.c.clip_nodes.len() as i32;
        let shape = Node {
            end: start + 1,
            verb_start: self.c.verbs.len() as i32,
            verb_count: rectangle.verbs.len() as i32,
            point_start: self.c.points.len() as i32,
            ..Node::default()
        };
        self.c.points.extend_from_slice(&rectangle.points);
        self.c.verbs.extend_from_slice(&rectangle.verbs);
        self.c.clip_nodes.push(shape);
        self.add_clip(Clip {
            user_space: true,
            transform,
            start,
            end: start + 1,
        })
    }

    pub fn use_placement(&self, p: &Attributes) -> Transform {
        let x = p
            .get(Name::X)
            .and_then(|v| self.length(v, 0))
            .unwrap_or(0.0);
        let y = p
            .get(Name::Y)
            .and_then(|v| self.length(v, 1))
            .unwrap_or(0.0);
        Transform::translation(x, y)
    }

    #[allow(clippy::too_many_arguments)]
    fn use_element(
        &mut self,
        e: usize,
        p: &Attributes<'a>,
        style: &Style,
        local: Transform,
        pending: Transform,
        opacity: f32,
        clip: i32,
    ) -> Result<(), Error> {
        let attrs = self.tree[e].attrs.clone();
        let Some(href) = attrs.get(Name::Href).or_else(|| attrs.get(Name::XlinkHref)) else {
            return Ok(());
        };
        if !text::starts_with(href, "#") {
            self.warn("external references are ignored");
            return Ok(());
        }
        let Some(&target) = self.ids.get(text::drop_first(href, 1)) else {
            return Ok(());
        };
        if self.expanding.contains(&target) {
            self.warn("a <use> cycle is ignored");
            return Ok(());
        }
        if self.use_depth >= self.limits.max_use_depth {
            return error(format!(
                "<use> nested deeper than {}",
                self.limits.max_use_depth
            ));
        }
        self.expanding.insert(target);
        self.use_depth += 1;
        let outer = (self.viewport, self.context_paints.take());
        self.context_paints = Some((
            style.fill.painted(style.color),
            style.stroke.painted(style.color),
        ));
        let kept = self.tree.len();
        let result = self.used(target, p, style, local, pending, opacity, clip);
        self.tree.truncate(kept);
        (self.viewport, self.context_paints) = outer;
        self.expanding.remove(&target);
        self.use_depth -= 1;
        result
    }

    fn synthetic(
        &mut self,
        attrs: Rc<Attributes<'a>>,
        children: Vec<usize>,
        english: Option<bool>,
    ) -> usize {
        let mut g = Element::new("g".into(), Attributes::default());
        g.attrs = attrs;
        g.children = children;
        g.english.set(english);
        self.tree.push(g);
        self.tree.len() - 1
    }

    #[allow(clippy::too_many_arguments)]
    fn used(
        &mut self,
        target: usize,
        p: &Attributes<'a>,
        style: &Style,
        local: Transform,
        pending: Transform,
        opacity: f32,
        clip: i32,
    ) -> Result<(), Error> {
        let placement = self.use_placement(p).then(local);
        let mut content = Transform::IDENTITY;
        let mut visible = None;
        let start = self.c.nodes.len();
        let name = self.tree[target].name.clone();
        let g = if name == "symbol" || name == "svg" {
            let own = self.props(target);
            let mut geometry = Attributes::default();
            for (key, value) in [
                (Name::X, own.text(Name::X)),
                (Name::Y, own.text(Name::Y)),
                (
                    Name::Width,
                    p.text(Name::Width).or_else(|| own.text(Name::Width)),
                ),
                (
                    Name::Height,
                    p.text(Name::Height).or_else(|| own.text(Name::Height)),
                ),
            ] {
                if let Some(value) = value {
                    geometry.set(key, value.clone());
                }
            }
            let parent_viewport = self.viewport;
            let Some((fit, shown)) = self.nested_viewport(target, &geometry) else {
                return Ok(());
            };
            let turn = own.get(Name::Transform).map(|_| {
                let saved = self.font_size;
                self.font_size = own
                    .get(Name::FontSize)
                    .and_then(|v| resolve_font_size(v, style.font_size, self.root_font_size))
                    .unwrap_or(style.font_size);
                let turn = self.transform_in_viewport(&own, parent_viewport);
                self.font_size = saved;
                turn
            });
            content = turn.map_or(fit, |turn| fit.then(turn));
            visible = shown;
            let children = self.tree[target].children.clone();
            let mut attrs = if turn.is_some() {
                let mut attrs = (*own).clone();
                attrs.remove(Name::Style);
                attrs
            } else {
                (*self.tree[target].attrs).clone()
            };
            attrs.remove(Name::Transform);
            attrs.remove(Name::ViewBox);
            if name == "symbol" {
                let style = format!(
                    "{};display:inline !important",
                    attrs.get(Name::Style).unwrap_or("")
                );
                attrs.set(Name::Style, style);
            }
            let english = self.tree[target].is_for_english();
            self.synthetic(Rc::new(attrs), children, Some(english))
        } else {
            let group = self.synthetic(Rc::default(), vec![target], None);
            self.tree[group].use_opacity_for_children = Some(style.opacity);
            group
        };
        let mut shown = g;
        if opacity < 1.0 {
            if self.props(g).get(Name::Opacity).is_some() {
                shown = self.synthetic(Rc::default(), vec![g], None);
                self.tree[shown].use_opacity_for_children = Some(style.opacity);
            } else if name == "symbol" || name == "svg" {
                // The merged group draws the use's opacity, but its children inherit
                // from the referenced viewport, whose own opacity defaults to one.
                self.tree[g].use_opacity_for_children = Some(1.0);
            }
            Rc::make_mut(&mut self.tree[shown].attrs).set(Name::Opacity, described(opacity));
        }
        if clip >= 0 {
            self.spend()?;
            let index = self.c.nodes.len();
            let mut n = Node::group();
            n.transform = self.add_transform(placement.then(pending));
            n.clip = clip;
            self.c.nodes.push(n);
            self.element(shown, false, style, Transform::IDENTITY, content)?;
            self.c.nodes[index].end = self.c.nodes.len() as i32;
        } else {
            self.element(shown, false, style, pending, content.then(placement))?;
        }
        if let Some(visible) = visible {
            self.clip_contents(start, visible, content.then(placement).then(pending))?;
        }
        Ok(())
    }

    pub fn shape(
        &mut self,
        e: usize,
        p: &Attributes,
        marked: bool,
    ) -> std::collections::HashSet<usize> {
        let mut path = PathSink {
            points: std::mem::take(&mut self.c.points),
            verbs: std::mem::take(&mut self.c.verbs),
            joins: marked.then(Default::default),
        };
        let length = |name, axis| p.get(name).and_then(|v| self.length(v, axis));
        let radius = |name, axis| length(name, axis).filter(|&v| v >= 0.0);
        let element = &self.tree[e];
        let most = self.limits.max_points * 2;
        let mut broken = false;
        match element.name.as_ref() {
            "path" => {
                let data = match (p.get(Name::D), element.raw_d) {
                    (Some(d), _) => Some(d.as_bytes()),
                    (None, Some((from, to))) => Some(&self.source.as_bytes()[from..to]),
                    (None, None) => None,
                };
                if let Some(data) = data {
                    let room = most as i64 - path.points.len() as i64;
                    broken = !path.parse(data, room);
                }
            }
            "rect" => {
                let (x, y) = (
                    length(Name::X, 0).unwrap_or(0.0),
                    length(Name::Y, 1).unwrap_or(0.0),
                );
                if let (Some(w), Some(h)) = (length(Name::Width, 0), length(Name::Height, 1))
                    && w > 0.0
                    && h > 0.0
                {
                    let (rx, ry) = (radius(Name::Rx, 0), radius(Name::Ry, 1));
                    let rx = rx.or(ry).unwrap_or(0.0);
                    let ry = ry.unwrap_or(rx);
                    path.rect(
                        x,
                        y,
                        w,
                        h,
                        crate::geometry::min(rx, w / 2.0),
                        crate::geometry::min(ry, h / 2.0),
                    );
                }
            }
            "circle" => {
                if let Some(r) = length(Name::R, 2).filter(|&r| r > 0.0) {
                    path.ellipse(
                        length(Name::Cx, 0).unwrap_or(0.0),
                        length(Name::Cy, 1).unwrap_or(0.0),
                        r,
                        r,
                    );
                }
            }
            "ellipse" => {
                let (rx, ry) = (radius(Name::Rx, 0), radius(Name::Ry, 1));
                if let (Some(a), Some(b)) = (rx.or(ry), ry.or(rx))
                    && a > 0.0
                    && b > 0.0
                {
                    path.ellipse(
                        length(Name::Cx, 0).unwrap_or(0.0),
                        length(Name::Cy, 1).unwrap_or(0.0),
                        a,
                        b,
                    );
                }
            }
            "line" => {
                path.move_to(
                    length(Name::X1, 0).unwrap_or(0.0),
                    length(Name::Y1, 1).unwrap_or(0.0),
                );
                path.line_to(
                    length(Name::X2, 0).unwrap_or(0.0),
                    length(Name::Y2, 1).unwrap_or(0.0),
                );
            }
            name @ ("polyline" | "polygon") => {
                let n = numbers::list(p.get(Name::Points).unwrap_or(""));
                let mut k = 0;
                while k + 1 < n.len() && path.points.len() < most {
                    if k == 0 {
                        path.move_to(n[k], n[k + 1]);
                    } else {
                        path.line_to(n[k], n[k + 1]);
                    }
                    k += 2;
                }
                if name == "polygon" && k > 0 {
                    path.close();
                }
            }
            _ => {}
        }
        let PathSink {
            points,
            verbs,
            joins,
        } = path;
        (self.c.points, self.c.verbs) = (points, verbs);
        if broken {
            self.warn("path data has an error; drawn up to it");
        }
        joins.unwrap_or_default()
    }

    pub fn add_transform(&mut self, t: Transform) -> i32 {
        if t.is_identity() {
            return -1;
        }
        let values = [t.a, t.b, t.c, t.d, t.tx, t.ty].map(|v| v as f32);
        if !values.iter().all(|v| v.is_finite() && v.abs() < 1e7) {
            return -1;
        }
        self.c.transforms.extend_from_slice(&values);
        (self.c.transforms.len() / 6 - 1) as i32
    }
}

fn without_position(p: &mut Rc<Attributes>) {
    let p = Rc::make_mut(p);
    p.remove(Name::X);
    p.remove(Name::Y);
}

fn described(opacity: f32) -> String {
    if opacity == 0.0 {
        return if opacity.is_sign_negative() {
            "-0.0".into()
        } else {
            "0.0".into()
        };
    }
    if opacity >= 1e-4 {
        return opacity.to_string();
    }
    let exact = format!("{opacity:e}");
    match exact.split_once("e-") {
        Some((digits, power)) => format!("{digits}e-{power:0>2}"),
        None => exact,
    }
}
