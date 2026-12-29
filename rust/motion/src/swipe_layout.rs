use crate::geometry::{Rect, Size};
use crate::number::{max, min, unit};
use crate::swipe::{Reveal, SwipeButton, SwipeMotion, SwipeParameters};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipeIcon {
    pub size: Size,
    pub offset: f64,
    pub fits: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonLabel {
    pub title: Size,
    pub icon: Option<SwipeIcon>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct SwipeMetrics {
    pub scale: f64,
    pub shape: Size,
    pub slot_width: f64,
    pub title_width: f64,
    pub icon_side: f64,
    pub corner_radius: f64,
    pub expanded_icon_inset: f64,
    pub spacing: f64,
    pub edge_inset: f64,
}

impl SwipeMetrics {
    pub fn title_spacing(&self) -> f64 {
        4.0 * self.scale
    }

    pub fn title_gap(&self) -> f64 {
        6.0 * self.scale
    }

    pub fn title_padding(&self) -> f64 {
        8.0 * self.scale
    }

    pub fn new(height: f64, has_icons: bool, scale: f64, title_line_height: f64) -> Self {
        let side = 50.0 * scale;
        let (shape, [slot_width, icon_side, corner_radius, inset]) =
            if height < side + 4.0 * scale + title_line_height || !has_icons {
                (Size { width: 60.0 * scale, height: 32.0 * scale }, [70.0, 24.0, 16.0, 16.0])
            } else {
                (Size { width: side, height: side }, [60.0, 40.0, 25.0, 20.0])
            };
        Self {
            scale,
            shape,
            slot_width: slot_width * scale,
            title_width: slot_width * scale,
            icon_side: icon_side * scale,
            corner_radius: corner_radius * scale,
            expanded_icon_inset: inset * scale,
            spacing: 10.0 * scale,
            edge_inset: 10.0 * scale,
        }
    }

    pub fn fitting(height: f64, buttons: &[ButtonLabel], pills: bool, title_line_height: f64) -> Self {
        Self::fit_titles(height, buttons.iter().map(|b| (b.title.width, b.icon.is_some())), pills, title_line_height)
    }

    pub fn fit_titles(
        height: f64,
        titles: impl Iterator<Item = (f64, bool)> + Clone,
        pills: bool,
        title_line_height: f64,
    ) -> Self {
        let has_icons = titles.clone().any(|(_, icon)| icon);
        let base = Self::new(height, has_icons, 0.8, title_line_height);
        if has_icons && !pills {
            return base.with_titles(titles.map(|(width, _)| width));
        }
        base.with_group_title(titles.fold(0.0, |widest, (width, icon)| {
            max(widest, width + if icon { 0.0 } else { 8.0 * 0.8 })
        }))
    }

    pub fn with_titles(mut self, mut widths: impl Iterator<Item = f64>) -> Self {
        let Some(first) = widths.next() else { return self };
        let gap = self.title_gap();
        let mut last = first;
        let mut stride = self.shape.width + self.spacing;
        for width in widths {
            stride = max(stride, ((last + width) / 2.0 + gap).ceil());
            last = width;
        }
        self.spacing = stride - self.shape.width;
        self.edge_inset = max(self.edge_inset, ((max(first, last) - self.shape.width) / 2.0 + gap / 2.0).ceil());
        self
    }

    pub fn with_group_title(mut self, widest: f64) -> Self {
        let padding = self.title_padding();
        if widest <= self.shape.width - padding {
            return self;
        }
        let width = (widest + padding).ceil();
        self.slot_width = width + (self.slot_width - self.shape.width);
        self.title_width = max(self.title_width, width - padding);
        self.shape.width = width;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ButtonFrame {
    pub slot: Rect,
    pub opacity: f64,
    pub scale: f64,
    pub background: Rect,
    pub radius: f64,
    pub icon: Rect,
    pub title: Rect,
    pub title_opacity: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipeHeader {
    pub offset: f64,
    pub strip: Rect,
    pub distance: f64,
    pub surface_opacity: f64,
}

#[derive(Clone, Debug)]
pub struct SwipeLayout {
    pub metrics: SwipeMetrics,
    pub buttons: Vec<ButtonLabel>,
    pub direction: f64,
    pub size: Size,
    pub scale: f64,
}

struct Shown {
    slot: Rect,
    is_primary: bool,
    is_stretched: bool,
    expanded: f64,
    scale: f64,
    opacity: f64,
}

impl SwipeLayout {
    pub fn parameters(&self, is_destructive: bool) -> SwipeParameters {
        SwipeParameters {
            width: self.size.width,
            button_width: self.metrics.shape.width,
            spacing: self.metrics.spacing,
            edge_inset: self.metrics.edge_inset,
            side_inset: 0.0,
            count: self.buttons.len(),
            is_destructive,
            display_scale: self.scale,
        }
    }

    pub fn header(&self, motion: &SwipeMotion) -> SwipeHeader {
        let value = self.pixel(motion.body().value);
        let distance = max(0.0, value);
        let x = if self.direction > 0.0 { 0.0 } else { self.size.width - distance };
        SwipeHeader {
            offset: self.direction * value,
            strip: Rect::new(x, 0.0, distance, self.size.height),
            distance,
            surface_opacity: unit(motion.surface_opacity().value),
        }
    }

    pub fn button_frame(&self, motion: &SwipeMotion, index: usize, distance: f64) -> ButtonFrame {
        let reveal = Reveal::new(motion.body().value, motion.expansion().value, motion.parameters());
        self.frame_in(motion, index, distance, &reveal)
    }

    pub(crate) fn button_frames<'a>(
        &'a self,
        motion: &'a SwipeMotion,
        distance: f64,
    ) -> impl Iterator<Item = ButtonFrame> + 'a {
        let reveal = Reveal::new(motion.body().value, motion.expansion().value, motion.parameters());
        (0..self.buttons.len()).map(move |index| self.frame_in(motion, index, distance, &reveal))
    }

    fn frame_in(&self, motion: &SwipeMotion, index: usize, distance: f64, reveal: &Reveal<'_>) -> ButtonFrame {
        let is_left = self.direction > 0.;
        let Some((order, button)) =
            self.shown_button(motion, index).filter(|(order, _)| *order < motion.parameters().count)
        else {
            return ButtonFrame::default();
        };
        let expansion = motion.expansion().value;
        let geometry = reveal.button(order);
        let is_primary = order == 0;
        let is_stretched = is_primary && geometry.width > self.metrics.shape.width + 0.001;
        let center = if is_left { geometry.center } else { distance - geometry.center };
        let width = self.pixel(if is_stretched { geometry.width } else { self.metrics.slot_width });
        let shown = Shown {
            slot: Rect::new(self.pixel(center - width / 2.0), 0.0, width, self.size.height),
            is_primary,
            is_stretched,
            expanded: if is_primary { unit(expansion) } else { 0.0 },
            scale: button.scale.value,
            opacity: button.opacity.value,
        };
        self.place(&self.buttons[index], &shown)
    }

    pub fn frame(&self, motion: &SwipeMotion, frames: &mut Vec<ButtonFrame>) -> SwipeHeader {
        let header = self.header(motion);
        frames.clear();
        frames.extend(self.button_frames(motion, header.distance));
        header
    }

    fn shown_button<'a>(&self, motion: &'a SwipeMotion, index: usize) -> Option<(usize, &'a SwipeButton)> {
        let mirrored = self.buttons.len().checked_sub(index)?.checked_sub(1)?;
        let order = if self.direction > 0.0 { index } else { mirrored };
        motion.buttons().get(order).map(|button| (order, button))
    }

    fn pixel(&self, value: f64) -> f64 {
        (value * self.scale).round() / self.scale
    }

    fn lower_pixel(&self, value: f64) -> f64 {
        (value * self.scale).floor() / self.scale
    }

    fn place(&self, label: &ButtonLabel, shown: &Shown) -> ButtonFrame {
        let (metrics, title) = (&self.metrics, label.title);
        let (pill, is_left) = (metrics.shape, self.direction > 0.0);
        let (width, height) = (shown.slot.width(), shown.slot.height());
        let content =
            if label.icon.is_some() { pill.height + metrics.title_spacing() + title.height } else { pill.height };
        let shape_y = self.lower_pixel((height - content) / 2.0);
        let shape_x = match (shown.is_stretched, is_left) {
            (true, true) => 0.0,
            (true, false) => width - pill.width,
            _ => self.lower_pixel((metrics.slot_width - pill.width) / 2.0),
        };
        let shape = Rect::new(shape_x, shape_y, pill.width, pill.height);
        let background = if shown.is_stretched { Rect::new(0.0, shape_y, width, pill.height) } else { shape };
        let centered = if shown.is_primary { background.mid_x() } else { shape.mid_x() };
        let toward_edge = |center: f64, inset: f64| {
            if !(shown.is_primary && shown.expanded > 0.0) {
                return center;
            }
            let edge = if is_left { background.max_x() - inset } else { background.min_x() + inset };
            center + (edge - center) * shown.expanded
        };
        let icon_x = toward_edge(centered, metrics.corner_radius);
        let (icon, title_x, title_y) = match label.icon {
            Some(art) => (
                self.icon(&art, icon_x, &background),
                icon_x,
                self.lower_pixel(shape.max_y() + metrics.title_spacing()),
            ),
            None => {
                let inset = max(metrics.expanded_icon_inset, title.width / 2.0 + metrics.title_padding());
                let title_y = self.lower_pixel(background.mid_y() - title.height / 2.0);
                (Rect::ZERO, toward_edge(background.mid_x(), inset), title_y)
            }
        };
        ButtonFrame {
            slot: shown.slot,
            opacity: max(0.0, min(1.0, shown.opacity)),
            scale: max(0.0001, shown.scale),
            background,
            radius: metrics.corner_radius,
            icon,
            title: Rect::new(self.lower_pixel(title_x - title.width / 2.0), title_y, title.width, title.height),
            title_opacity: if shown.is_primary && label.icon.is_some() { 1.0 - shown.expanded } else { 1.0 },
        }
    }

    fn icon(&self, art: &SwipeIcon, center: f64, background: &Rect) -> Rect {
        let Size { mut width, mut height } = art.size;
        let side = max(width, height);
        if art.fits && side > self.metrics.icon_side {
            let share = self.metrics.icon_side / side;
            width = self.lower_pixel(width * share);
            height = self.lower_pixel(height * share);
        }
        let y = self.lower_pixel(background.mid_y() - height / 2.0) + art.offset;
        Rect::new(self.lower_pixel(center - width / 2.0), y, width, height)
            .moved(-background.min_x(), -background.min_y())
    }
}

pub fn icon_plays(scale: f64, opacity: f64, playing: bool) -> bool {
    min(scale, opacity) >= 0.1 || playing && scale > 0.01
}

pub fn icon_plays_in(motion: &SwipeMotion, index: usize, layout: &SwipeLayout, playing: bool) -> bool {
    layout
        .shown_button(motion, index)
        .is_some_and(|(_, button)| icon_plays(button.scale.value, button.opacity.value, playing))
}
