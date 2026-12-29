use super::{Fill, Frame, Item, Scene, Shape, Stage, damage, hidden::inside, layer::SMOOTH_REACH, part::Part};
use crate::desktop::{group::Group, media};
use gpui::{Bounds, CornerCurve, Corners, Edges, Pixels, point};
use std::ops::Range;

struct Moving {
    items: Range<usize>,
    source: Source,
    covers: usize,
    readers: usize,
}

enum Source {
    Known(Bounds<Pixels>),
    Arc(usize),
    Part(usize),
}

impl Item {
    fn solid(&self, scale: f32) -> impl Iterator<Item = Bounds<Pixels>> {
        let card = match &self.shape {
            Shape::Quad(bounds, radii, Fill::Solid(color), Edges { top, right, bottom, left }, _) if color.a >= 1. => {
                Some((bounds.dilate(-(*top).max(*right).max(*bottom).max(*left)), *radii))
            }
            Shape::Image(draw) if draw.opacity >= 1. && media::is_opaque(&draw.data) => Some((draw.bounds.intersect(&draw.image), draw.radii)),
            _ => None,
        };
        card.into_iter().flat_map(move |(bounds, radii)| {
            let radius = radii.top_left.max(radii.top_right).max(radii.bottom_right).max(radii.bottom_left);
            let corner = if self.curve == CornerCurve::Circular { radius } else { radius * SMOOTH_REACH };
            let square = |bounds: Bounds<Pixels>| inside(&bounds, &Corners::default(), self.curve, &self.clip, scale);
            let across = |x: Pixels, y: Pixels| Bounds::from_corners(bounds.origin + point(x, y), bounds.bottom_right() - point(x, y));
            let middle = (corner > Pixels::ZERO).then(|| inside(&bounds, &radii, self.curve, &self.clip, scale)).flatten();
            [middle, square(across(Pixels::ZERO, corner)), square(across(corner, Pixels::ZERO))].into_iter().flatten()
        })
    }
}

impl Frame {
    pub(super) fn is_behind(&self, items: &Range<usize>) -> bool {
        self.hidden > 0 && items.end <= self.hidden
            || self.behind.binary_search_by_key(&(items.end, items.start), |range| (range.end, range.start)).is_ok()
    }

    pub(super) fn cover_patterns(&mut self, parts: &[Part], scale: f32) {
        for at in 0..self.items.len() {
            let (below, above) = self.items.split_at_mut(at + 1);
            let Shape::Pattern(pattern) = &mut below[at].shape else { continue };
            let next = above.iter().zip(at + 1..).find(|(item, at)| {
                reads_frame(&item.shape) || item.covers_viewport(pattern.bounds, scale) && !parts.iter().any(|part| part.items.contains(at))
            });
            pattern.is_covered = next.is_some_and(|(item, _)| !reads_frame(&item.shape));
        }
    }
}

fn reads_frame(shape: &Shape) -> bool {
    match shape {
        Shape::Glass(_) | Shape::Blend(..) | Shape::Pattern(_) | Shape::Backdrop(_) | Shape::Group(..) => true,
        Shape::Masked(inner, _) => reads_frame(inner),
        _ => false,
    }
}

impl Scene {
    pub(super) fn is_behind(&self, items: &Range<usize>) -> bool {
        self.frame.as_deref().is_some_and(|frame| frame.is_behind(items))
    }
}

impl Stage {
    pub(super) fn find_behind(&mut self, parts: &[Part]) {
        let Frame { items, cycles, arcs, hidden, .. } = &self.frame;
        let cycles = cycles.iter().map(|cycling| (cycling.items(), Source::Known(cycling.shown)));
        let arcs = arcs.iter().enumerate().map(|(at, arc)| (arc.item..arc.item + 1, Source::Arc(at)));
        let parts_moving = parts.iter().enumerate().map(|(at, part)| (part.items.clone(), Source::Part(at)));
        let mut moving: Vec<_> = cycles.chain(arcs).chain(parts_moving).filter(|(range, _)| range.end > *hidden && range.end <= items.len())
            .map(|(items, source)| Moving { items, source, covers: 0, readers: 0 }).collect();
        if moving.is_empty() {
            return;
        }
        moving.sort_by_key(|moving| (moving.items.end, moving.items.start));
        let (covers, readers) = above(items, &mut moving, parts, self.scale);
        for group in moving.chunk_by(|a, b| a.items == b.items) {
            let items = &group[0].items;
            let is_behind = group.iter().all(|motion| {
                if motion.covers == 0 {
                    return false;
                }
                let area = match motion.source {
                    Source::Known(area) => Some(area),
                    Source::Arc(at) => self.frame.arcs[at].clone().reach(self),
                    Source::Part(at) => parts[at].reach(self),
                };
                area.is_some_and(|area| {
                    covers[..motion.covers].iter().any(|cover| area.is_contained_within(cover))
                        && !readers[..motion.readers].iter().any(|read| read.intersects(&area))
                        && !self.layers.reads_item(items.start, &area)
                })
            });
            if is_behind {
                self.frame.behind.push(items.clone());
            }
        }
    }
}

fn above(items: &[Item], moving: &mut [Moving], parts: &[Part], scale: f32) -> (Vec<Bounds<Pixels>>, Vec<Bounds<Pixels>>) {
    let (mut covers, mut readers, mut open) = (Vec::new(), Vec::new(), Vec::new());
    let mut left = moving.len();
    for (at, item) in items.iter().enumerate().rev() {
        while let Some(next) = left.checked_sub(1).filter(|next| moving[*next].items.end == at + 1) {
            left = next;
            if open.iter().all(|stays| *stays) {
                (moving[next].covers, moving[next].readers) = (covers.len(), readers.len());
            }
        }
        if left == 0 {
            break;
        }
        match &item.shape {
            Shape::Backdrop(backdrop) => readers.push(backdrop.read()),
            Shape::Glass(_) | Shape::Blend(..) => readers.push(damage::covered(item, scale)),
            Shape::Group(Group::Keep { .. }, _) => {
                if open.pop().is_none() {
                    break;
                }
            }
            Shape::Group(group, bounds) => {
                let stays = matches!(group, Group::Mask | Group::Over(_) | Group::Cross(_));
                if !stays {
                    readers.push(*bounds);
                }
                open.extend(std::iter::repeat_n(stays, group.reads()));
            }
            _ if open.is_empty() && !parts.iter().any(|part| part.items.contains(&at)) => covers.extend(item.solid(scale)),
            _ => {}
        }
    }
    (covers, readers)
}

#[cfg(all(test, feature = "capture"))]
mod tests {
    use super::super::*;
    use crate::desktop::{backdrop::{LoomBackdrop, loom_backdrop}, media::tests::exclusive};
    use gpui::{EffectContents, EffectFormat, EffectImage, EffectTexture, hsla};

    const SOLID: u32 = 0x203040ff;

    extern "C" fn stop(_: u32, _: f64) -> f64 {
        -1.
    }

    fn turning(at: f32) {
        loom_path_begin();
        loom_path_move(at + 2., at + 2.);
        loom_path_line(at + 12., at + 12.);
        let colors = [0xff0000ff, 0x00ff00ff, 0x0000ffff];
        assert!(loom_path_cycle(colors.as_slice().into(), 0., 0.125));
        loom_path_stroke(colors[0], 2., 1, 1);
    }

    fn start() {
        reset();
        begin(rect(0., 0., 120., 90.), 1.);
        turning(40.);
    }

    fn card(x: f32, y: f32, w: f32, h: f32, radius: f32, color: u32) {
        loom_quad(x, y, w, h, radius, radius, radius, radius, color, 0., 0);
    }

    fn part(clip: [f32; 4]) {
        let [x, y, w, h] = clip;
        loom_clip_push(x, y, w, h);
        loom_part_begin();
        card(x + 1., y + 1., 4., 4., 0., SOLID);
        assert_ne!(loom_part_end(0.25, stop), 0);
        loom_clip_pop();
    }

    use super::super::part::{loom_part_begin, loom_part_end};

    #[test]
    fn motion_behind_a_rounded_card_needs_no_frame() {
        let _guard = exclusive();
        for scale in [1., 1.25, 1.5, 2.] {
            reset();
            begin(rect(0., 0., 120., 90.), scale);
            turning(40.);
            part([50., 40., 10., 10.]);
            card(20., 20., 80., 60., 10., SOLID);
            let scene = end();
            assert!(scene.is_still(), "{scale}");
            assert_eq!((scene.next_turn(), scene.next_look()), (None, None));
            assert!(!scene.turns_by(scene.time + 1.));
        }
        reset();
    }

    #[test]
    fn a_card_stops_only_what_lies_wholly_behind_it() {
        let _guard = exclusive();
        start();
        turning(0.);
        card(20., 20., 80., 60., 10., SOLID);
        turning(60.);
        let scene = end();
        let running: Vec<_> = scene.visible_cycles().map(|cycling| cycling.item).collect();
        assert_eq!(running, [1, 3]);
        reset();
    }

    #[test]
    fn beside_a_corner_a_card_hides_up_to_its_edge() {
        let _guard = exclusive();
        for (smooth, x, y, runs) in [(false, 34., -5., false), (false, 34., 28., true), (false, 37., -5., true), (true, 34., -5., false), (true, 34., 14., true)] {
            start();
            loom_smooth_corners(smooth);
            card(x, y, 80., 100., 20., SOLID);
            let scene = end();
            assert_eq!(scene.turns_by(scene.time + 0.125), runs, "{smooth} {x} {y}");
        }
        reset();
    }

    #[test]
    fn a_cycle_that_lost_its_line_leaves_the_others_behind_the_card() {
        let _guard = exclusive();
        start();
        turning(44.);
        stage(|s| s.frame.cycles[1].item = usize::MAX);
        card(20., 20., 80., 60., 10., SOLID);
        stage(|s| s.find_behind(&[]));
        assert_eq!(stage(|s| s.frame.behind.clone()), [0..1]);
        reset();
    }

    fn covered(over: &dyn Fn(), scale: f32) -> Vec<bool> {
        reset();
        begin(rect(0., 0., 120., 90.), scale);
        card(0., 0., 120., 90., 0., SOLID);
        wallpaper();
        over();
        end().items().iter().filter_map(|item| if let Shape::Pattern(pattern) = &item.shape { Some(pattern.is_covered) } else { None }).collect()
    }

    fn wallpaper() {
        let texture = EffectTexture { size: [1, 1], format: EffectFormat::Rgba8Unorm, mip_levels: 1 };
        let picture = Rc::new(EffectImage { texture, contents: EffectContents::Pixels(vec![0, 0, 0, 255]) });
        let (blend, bounds) = (Blend::new(8, false).unwrap(), rect(10.3, 0., 100.4, 80.7));
        assert!(super::super::pattern(Pattern { blend, bounds, radii: Corners::default(), tile: bounds, columns: 1, opacity: 1., id: 1, picture, is_covered: false }));
    }

    #[test]
    fn a_pattern_wholly_under_an_opaque_view_is_not_painted() {
        let _guard = exclusive();
        let whole = |color| card(10.3, 0., 100.4, 80.7, 0., color);
        let grouped = |finish: u32| {
            assert!(loom_group_begin(0., 0., 120., 90., true));
            whole(SOLID);
            assert!(loom_group_end(finish, 0.5));
        };
        let cases: [(&dyn Fn(), &[bool]); 14] = [
            (&|| whole(SOLID), &[true]),
            (&|| card(0., 0., 120., 85., 0., SOLID), &[true]),
            (&|| { card(20., 20., 9., 9., 4., 0xffffff80); turning(40.); whole(SOLID); wallpaper() }, &[true, false]),
            (&|| { wallpaper(); whole(SOLID) }, &[false, true]),
            (&|| {}, &[false]),
            (&|| whole(0x203040fe), &[false]),
            (&|| card(10.3, 0., 99.4, 80.7, 0., SOLID), &[false]),
            (&|| card(10.3, 0., 100.4, 80.7, 8., SOLID), &[false]),
            (&|| loom_quad(10.3, 0., 100.4, 80.7, 0., 0., 0., 0., SOLID, 1., 0xffffff40), &[false]),
            (&|| { loom_clip_push(12., 0., 108., 90.); whole(SOLID); loom_clip_pop() }, &[false]),
            (&|| { loom_gradient(60.); loom_gradient_stop(0., SOLID); loom_gradient_stop(1., 0x20304000); whole(SOLID) }, &[false]),
            (&|| { loom_blend(1, false); card(0., 0., 9., 9., 0., SOLID); whole(SOLID) }, &[false]),
            (&|| grouped(1), &[false]),
            (&|| { loom_part_begin(); whole(SOLID); assert_ne!(loom_part_end(-0.0, stop), 0) }, &[false]),
        ];
        for scale in [1., 1.5, 2.625] {
            for (at, (over, expected)) in cases.iter().enumerate() {
                assert_eq!(covered(over, scale), *expected, "{at} at {scale}");
            }
        }
        reset();
    }

    #[test]
    fn motion_starts_again_when_the_card_goes() {
        let _guard = exclusive();
        start();
        card(20., 20., 80., 60., 10., SOLID);
        assert!(end().is_still());
        begin(rect(0., 0., 120., 90.), 1.);
        turning(40.);
        let shown = end();
        assert!(!shown.is_still() && shown.turns_by(shown.time + 0.125));
        reset();
    }

    #[test]
    fn motion_goes_on_where_it_can_be_seen() {
        let _guard = exclusive();
        let covers: [fn(); 9] = [
            || card(20., 20., 80., 60., 10., 0x203040fe),
            || card(45., 20., 55., 60., 0., SOLID),
            || card(38., 38., 40., 40., 20., SOLID),
            || loom_quad(38., 38., 40., 40., 0., 0., 0., 0., SOLID, 6., 0xffffff40),
            || {
                loom_clip_push(48., 0., 72., 90.);
                card(20., 20., 80., 60., 0., SOLID);
                loom_clip_pop();
            },
            || {
                assert!(loom_group_begin(0., 0., 120., 90., true));
                card(20., 20., 80., 60., 0., SOLID);
                assert!(loom_group_end(1, 0.5));
            },
            || {
                loom_part_begin();
                card(20., 20., 80., 60., 0., SOLID);
                assert_ne!(loom_part_end(-0.0, stop), 0);
            },
            || {
                loom_gradient(60.);
                loom_gradient_stop(0., SOLID);
                loom_gradient_stop(1., 0x20304000);
                card(20., 20., 80., 60., 0., SOLID);
            },
            || {},
        ];
        for (at, cover) in covers.into_iter().enumerate() {
            start();
            cover();
            let scene = end();
            assert!(scene.turns_by(scene.time + 0.125), "{at}");
        }
        reset();
    }

    #[test]
    fn empty_parts_at_the_same_position_can_paint_in_different_places() {
        let _guard = exclusive();
        reset();
        begin(rect(0., 0., 120., 90.), 1.);
        card(0., 0., 8., 8., 0., SOLID);
        for x in [40., 104.] {
            loom_clip_push(x, 40., 8., 8.);
            loom_part_begin();
            assert_ne!(loom_part_end(0.25, stop), 0);
            loom_clip_pop();
        }
        card(20., 20., 80., 60., 0., SOLID);
        assert!(end().has_parts());
        reset();
    }

    #[test]
    fn a_part_that_may_paint_beside_the_card_goes_on() {
        let _guard = exclusive();
        for (clip, runs) in [([40., 30., 20., 20.], false), ([40., 30., 70., 20.], true)] {
            reset();
            begin(rect(0., 0., 120., 90.), 1.);
            part(clip);
            card(20., 20., 80., 60., 10., SOLID);
            assert_eq!(end().has_parts(), runs);
        }
        reset();
    }

    #[test]
    fn a_blur_beside_the_card_keeps_the_motion_it_reaches() {
        let _guard = exclusive();
        for (blur, runs) in [(2., false), (16., true)] {
            start();
            let look = LoomBackdrop { blur, saturation: 1., opacity: 1., ..Default::default() };
            assert!(loom_backdrop(90., 0., 30., 90., 0., 0., 0., 0., look, [].as_slice().into()));
            card(20., 20., 80., 60., 0., SOLID);
            assert_eq!(end().is_still(), !runs, "{blur}");
        }
        reset();
    }

    #[test]
    fn what_blurs_the_motion_keeps_it_going() {
        let _guard = exclusive();
        let (cover, area) = (rect(20., 20., 80., 60.), rect(40., 40., 16., 16.));
        let quad = |bounds: Bounds<Pixels>, alpha: f32| Item {
            clip: rect(0., 0., 120., 90.),
            shape: Shape::Quad(bounds, Corners::default(), Fill::Solid(hsla(0., 0., 0., alpha)), Edges::default(), hsla(0., 0., 0., 0.)),
            curve: CornerCurve::Circular,
        };
        let group = |group, bounds| Item { shape: Shape::Group(group, bounds), ..quad(bounds, 1.) };
        for (reader, stays) in [(rect(50., 0., 10., 90.), false), (rect(0., 0., 10., 10.), true)] {
            let items = [quad(area, 1.), group(Group::Keep { clears: false }, reader), group(Group::Outside, reader), quad(cover, 1.)];
            let mut moving = [super::Moving { items: 0..1, source: super::Source::Known(area), covers: 0, readers: 0 }];
            let (covers, readers) = super::above(&items, &mut moving, &[], 1.);
            assert_eq!((covers.len(), moving[0].covers, moving[0].readers), (2, 2, 1));
            assert_eq!(!readers[0].intersects(&area), stays);
        }
        let whole = rect(0., 0., 120., 90.);
        for (kind, covers) in [(Group::Over(0.5), 2), (Group::Blur(4.), 0), (Group::Outside, 0)] {
            let items = [group(Group::Keep { clears: true }, whole), quad(area, 1.), group(kind, whole), quad(cover, 1.)];
            let mut moving = [super::Moving { items: 1..2, source: super::Source::Known(area), covers: 0, readers: 0 }];
            super::above(&items, &mut moving, &[], 1.);
            assert_eq!(moving[0].covers, covers, "{kind:?}");
        }
    }
}
