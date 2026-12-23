use crate::effects::Packet;
use gpui::{
    Background, ContentMask, FillOptions, FillRule, PaintedPath, PathStyle, ScaledPixels,
    linear_color_stop, linear_gradient, point, px, rgba,
};
use std::f32::consts::{FRAC_PI_2, TAU};
use tiny_skia_path::{
    LineCap, LineJoin, Path, PathBuilder, PathSegment, Point, Stroke, StrokeDash, Transform,
};

fn decode(commands: &[u8]) -> Option<PathBuilder> {
    let mut input = Packet(commands);
    let mut path = PathBuilder::new();
    while !input.0.is_empty() {
        let verb = input.word()?;
        if path.is_empty() && verb != 0 {
            return None;
        }
        let mut coordinate = || input.scalar().filter(|n| n.abs() <= 1e7);
        let (x, y) = (coordinate()?, coordinate()?);
        let (u, v) = (coordinate()?, coordinate()?);
        let (s, t) = (coordinate()?, coordinate()?);
        match verb {
            0 => path.move_to(x, y),
            1 => path.line_to(x, y),
            2 => path.quad_to(x, y, u, v),
            3 => path.cubic_to(x, y, u, v, s, t),
            4 => path.close(),
            _ => return None,
        }
    }
    Some(path)
}

fn lerp(a: Point, b: Point, f: f32) -> Point {
    a + (b - a) * Point::from_xy(f, f)
}

#[derive(Clone, Copy)]
enum Edge {
    Line(Point, Point),
    Cubic(Point, Point, Point, Point),
}

impl Edge {
    fn split(self, t: f32) -> (Self, Self) {
        match self {
            Self::Line(a, b) => {
                let mid = lerp(a, b, t);
                (Self::Line(a, mid), Self::Line(mid, b))
            }
            Self::Cubic(a, b, c, d) => {
                let (ab, bc, cd) = (lerp(a, b, t), lerp(b, c, t), lerp(c, d, t));
                let (p, q) = (lerp(ab, bc, t), lerp(bc, cd, t));
                let mid = lerp(p, q, t);
                (Self::Cubic(a, ab, p, mid), Self::Cubic(mid, q, cd, d))
            }
        }
    }

    fn length(self, depth: u8) -> f32 {
        match self {
            Self::Line(a, b) => a.distance(b),
            Self::Cubic(a, b, c, d) => {
                let chord = a.distance(d);
                let polygon = a.distance(b) + b.distance(c) + c.distance(d);
                if depth == 0 || polygon - chord < 0.01 {
                    return (polygon + chord) * 0.5;
                }
                let (left, right) = self.split(0.5);
                left.length(depth - 1) + right.length(depth - 1)
            }
        }
    }

    fn append(self, out: &mut PathBuilder, moved: bool) {
        if moved || out.is_empty() {
            let (Self::Line(p, _) | Self::Cubic(p, ..)) = self;
            out.move_to(p.x, p.y);
        }
        match self {
            Self::Line(_, p) => out.line_to(p.x, p.y),
            Self::Cubic(_, a, b, p) => out.cubic_to(a.x, a.y, b.x, b.y, p.x, p.y),
        }
    }
}

#[derive(Clone, Copy)]
struct Contour {
    start: f32,
    end: f32,
    closed: bool,
}

fn close_retained(
    out: &mut PathBuilder,
    contour: Option<usize>,
    contours: &[Contour],
    start: f32,
    end: f32,
    tolerance: f32,
) {
    if let Some(index) = contour {
        let contour = contours[index];
        if contour.closed && start <= contour.start + tolerance && end + tolerance >= contour.end {
            out.close();
        }
    }
}

fn trim(path: &Path, from: f32, to: f32) -> Option<Path> {
    let mut edges = Vec::with_capacity(path.len());
    let mut contours = Vec::new();
    let mut total = 0.;
    let mut contour_start = 0.;
    let mut in_contour = false;
    let mut pos = Point::default();
    let mut first = pos;
    for segment in path.segments() {
        if let PathSegment::MoveTo(p) = segment {
            if in_contour {
                contours.push(Contour {
                    start: contour_start,
                    end: total,
                    closed: false,
                });
            }
            in_contour = true;
            contour_start = total;
            first = p;
            pos = p;
            continue;
        }
        if !in_contour {
            in_contour = true;
            contour_start = total;
            first = pos;
        }
        let close = matches!(segment, PathSegment::Close);
        let edge = match segment {
            PathSegment::MoveTo(_) => unreachable!(),
            PathSegment::LineTo(p) => Edge::Line(pos, p),
            PathSegment::QuadTo(c, p) => {
                Edge::Cubic(pos, lerp(pos, c, 2. / 3.), lerp(p, c, 2. / 3.), p)
            }
            PathSegment::CubicTo(a, b, p) => Edge::Cubic(pos, a, b, p),
            PathSegment::Close => Edge::Line(pos, first),
        };
        let (Edge::Line(_, p) | Edge::Cubic(_, _, _, p)) = edge;
        pos = p;
        let length = edge.length(10);
        if length > 0. {
            edges.push((edge, length, contours.len()));
            total += length;
        }
        if close {
            contours.push(Contour {
                start: contour_start,
                end: total,
                closed: true,
            });
            in_contour = false;
        }
    }
    if in_contour {
        contours.push(Contour {
            start: contour_start,
            end: total,
            closed: false,
        });
    }
    let (start, end) = (total * from, total * to);
    let tolerance = total * f32::EPSILON * 2.;
    let mut offset = 0.;
    let mut out = PathBuilder::new();
    let mut output_contour = None;
    for (edge, length, contour) in edges {
        if offset >= end {
            break;
        }
        if offset + length > start {
            let t0 = ((start - offset) / length).max(0.);
            let t1 = ((end - offset) / length).min(1.);
            let part = if t1 < 1. { edge.split(t1).0 } else { edge };
            let part = if t0 > 0. { part.split(t0 / t1).1 } else { part };
            let starts_contour = output_contour != Some(contour);
            if starts_contour {
                close_retained(&mut out, output_contour, &contours, start, end, tolerance);
                output_contour = Some(contour);
            }
            part.append(&mut out, starts_contour);
        }
        offset += length;
    }
    close_retained(&mut out, output_contour, &contours, start, end, tolerance);
    out.finish()
}

fn draw(
    commands: &[u8],
    style: &[u8],
    affine: [f32; 6],
    mask: ContentMask<ScaledPixels>,
) -> Option<Option<PaintedPath>> {
    let mut input = Packet(style);
    let paint = input.word()?;
    let color = input.word()?;
    let width = input.scalar()?;
    let line_cap = match input.word()? {
        0 => LineCap::Butt,
        1 => LineCap::Round,
        2 => LineCap::Square,
        _ => return None,
    };
    let line_join = match input.word()? {
        0 => LineJoin::Miter,
        1 => LineJoin::Round,
        2 => LineJoin::Bevel,
        _ => return None,
    };
    let rule = match input.word()? {
        0 => FillRule::NonZero,
        1 => FillRule::EvenOdd,
        _ => return None,
    };
    let miter_limit = input.scalar()?;
    let from = input.scalar()?.clamp(0., 1.);
    let to = input.scalar()?.clamp(0., 1.);
    let phase = input.scalar()?;
    let count = input.word()? as usize;
    if count > 4096
        || input.0.len() != count * 4
        || paint > 1
        || commands.len() > 262144 * 28
        || !affine.iter().all(|x| x.is_finite())
    {
        return None;
    }
    let dash = if count > 0 {
        let mut lengths = (0..count)
            .map(|_| input.scalar())
            .collect::<Option<Vec<_>>>()?;
        if count % 2 == 1 {
            lengths.extend_from_within(..);
        }
        Some(StrokeDash::new(lengths, phase)?)
    } else {
        None
    };
    let [a, b, c, d, tx, ty] = affine;
    let Some(mut path) = decode(commands)?.finish() else {
        return Some(None);
    };
    let fill_rule = if paint == 1 {
        if width <= 0. || from >= to {
            return Some(None);
        }
        let scale = a.hypot(b).max(c.hypot(d)).clamp(1., 64.);
        if from > 0. || to < 1. {
            let Some(part) = trim(&path, from, to) else {
                return Some(None);
            };
            path = part;
        }
        if let Some(dash) = dash {
            let Some(parts) = path.dash(&dash, scale) else {
                return Some(None);
            };
            path = parts;
        }
        let stroke = Stroke {
            width,
            line_cap,
            line_join,
            miter_limit,
            dash: None,
        };
        let Some(outline) = path.stroke(&stroke, scale) else {
            return Some(None);
        };
        path = outline;
        FillRule::NonZero
    } else {
        rule
    };
    let path = path.transform(Transform::from_row(a, b, c, d, tx, ty))?;
    fill(&path, fill_rule, mask, rgba(color).into()).map(Some)
}

fn fill(
    path: &Path,
    fill_rule: FillRule,
    mask: ContentMask<ScaledPixels>,
    background: Background,
) -> Option<PaintedPath> {
    let mut builder =
        gpui::PathBuilder::fill().with_style(PathStyle::Fill(FillOptions { fill_rule }));
    let at = |p: Point| point(px(p.x), px(p.y));
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => builder.move_to(at(p)),
            PathSegment::LineTo(p) => builder.line_to(at(p)),
            PathSegment::QuadTo(c, p) => builder.curve_to(at(p), at(c)),
            PathSegment::CubicTo(a, b, p) => builder.cubic_bezier_to(at(p), at(a), at(b)),
            PathSegment::Close => builder.close(),
        }
    }
    let clip = ContentMask {
        bounds: mask.bounds.map(|v| px(v.0)),
    };
    Some(PaintedPath::new(builder.build().ok()?, 1., clip, background))
}

/// Builds round-capped arcs of one circle filled with a vertical gradient over
/// the circle's box, or None for an invalid ring.
pub(crate) fn ring(
    ring: &[u8],
    matrix: Transform,
    alpha: f32,
    mask: ContentMask<ScaledPixels>,
) -> Option<Option<PaintedPath>> {
    let mut input = Packet(ring);
    let (x, y) = (input.scalar()?, input.scalar()?);
    let (w, h) = (input.scalar()?, input.scalar()?);
    let (radius, width) = (input.scalar()?, input.scalar()?);
    let (top, bottom) = (input.word()?, input.word()?);
    let count = input.word()?;
    if radius <= 0. || width <= 0. {
        return Some(None);
    }
    let center = Point::from_xy(x + w / 2., y + h / 2.);
    let mut path = PathBuilder::new();
    for _ in 0..count {
        let (start, length) = (input.scalar()?, input.scalar()?.clamp(0., TAU));
        let pieces = (length / FRAC_PI_2).ceil();
        let step = length / pieces.max(1.);
        let reach = radius * 4. / 3. * (step / 4.).tan();
        for i in 0..pieces as u32 {
            let from = start + step * i as f32;
            let ((s0, c0), (s1, c1)) = (from.sin_cos(), (from + step).sin_cos());
            let a = center + Point::from_xy(radius * c0, radius * s0);
            let b = center + Point::from_xy(radius * c1, radius * s1);
            if i == 0 {
                path.move_to(a.x, a.y);
            }
            path.cubic_to(
                a.x - reach * s0,
                a.y + reach * c0,
                b.x + reach * s1,
                b.y - reach * c1,
                b.x,
                b.y,
            );
        }
    }
    let Some(path) = path.finish() else {
        return Some(None);
    };
    let scale = matrix.sx.hypot(matrix.ky).max(matrix.kx.hypot(matrix.sy));
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        ..Default::default()
    };
    let Some(path) = path.stroke(&stroke, scale.clamp(1., 64.)) else {
        return Some(None);
    };
    let path = path.transform(matrix)?;
    let mut ends = [Point::from_xy(x, y), Point::from_xy(x, y + h)];
    matrix.map_points(&mut ends);
    let bounds = path.compute_tight_bounds()?;
    let at = |end: Point| (end.y - bounds.top()) / bounds.height();
    let background = linear_gradient(
        180.,
        linear_color_stop(rgba(top), at(ends[0])),
        linear_color_stop(rgba(bottom), at(ends[1])),
    );
    fill(&path, FillRule::NonZero, mask, background.opacity(alpha)).map(Some)
}

/// Builds the tiles of a path, or None for an invalid one. Nothing to paint
/// is Some(None).
pub(crate) fn build(
    commands: &[u8],
    style: &[u8],
    affine: [f32; 6],
    mask: ContentMask<ScaledPixels>,
) -> Option<Option<PaintedPath>> {
    draw(commands, style, affine, mask)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_crosses_contours_without_joining_them() {
        let mut path = PathBuilder::new();
        for y in [10., 30.] {
            path.move_to(10., y);
            path.line_to(90., y);
        }
        let part = trim(&path.finish().unwrap(), 0.25, 0.875).unwrap();
        assert_eq!(
            part.points(),
            &[
                Point::from_xy(50., 10.),
                Point::from_xy(90., 10.),
                Point::from_xy(10., 30.),
                Point::from_xy(70., 30.)
            ]
        );
    }

    #[test]
    fn trim_cuts_a_cubic_at_its_parameter_like_core_animation() {
        let mut path = PathBuilder::new();
        path.move_to(0., 0.);
        path.cubic_to(0., 0., 0., 0., 100., 0.);
        let part = trim(&path.finish().unwrap(), 0.25, 0.75).unwrap();
        assert!((part.points().first().unwrap().x - 1.5625).abs() < 0.01);
        assert!((part.points().last().unwrap().x - 42.1875).abs() < 0.01);
    }

    #[test]
    fn trim_includes_closing_edge() {
        let path =
            PathBuilder::from_rect(tiny_skia_path::Rect::from_xywh(0., 0., 20., 20.).unwrap());
        let part = trim(&path, 0.75, 1.).unwrap();
        assert_eq!(
            part.points(),
            &[Point::from_xy(0., 20.), Point::from_xy(0., 0.)]
        );
    }

    #[test]
    fn trim_keeps_a_fully_retained_contour_closed() {
        let mut path = PathBuilder::new();
        path.move_to(16., 16.);
        path.line_to(36., 16.);
        path.line_to(36., 36.);
        path.line_to(16., 36.);
        path.close();
        path.move_to(20., 50.);
        path.line_to(100., 50.);
        let part = trim(&path.finish().unwrap(), 0., 0.5).unwrap();
        assert!(
            part.segments()
                .any(|segment| matches!(segment, PathSegment::Close))
        );
    }

    #[test]
    fn trim_keeps_a_complete_middle_contour_closed() {
        let mut path = PathBuilder::new();
        path.move_to(10., 50.);
        path.line_to(90., 50.);
        path.move_to(16., 16.);
        path.line_to(36., 16.);
        path.line_to(36., 36.);
        path.line_to(16., 36.);
        path.close();
        path.move_to(10., 60.);
        path.line_to(90., 60.);
        let part = trim(&path.finish().unwrap(), 1. / 3., 2. / 3.).unwrap();
        assert!(
            part.segments()
                .any(|segment| matches!(segment, PathSegment::Close))
        );
    }

    #[test]
    fn trim_leaves_a_partially_retained_closed_contour_open() {
        let path =
            PathBuilder::from_rect(tiny_skia_path::Rect::from_xywh(0., 0., 20., 20.).unwrap());
        let part = trim(&path, 0., 0.5).unwrap();
        assert!(
            !part
                .segments()
                .any(|segment| matches!(segment, PathSegment::Close))
        );
    }

    #[test]
    fn trim_keeps_explicit_return_to_start_closed_only_when_the_contour_is_closed() {
        let make = |closed| {
            let mut path = PathBuilder::new();
            path.move_to(16., 16.);
            path.line_to(36., 16.);
            path.line_to(36., 36.);
            path.line_to(16., 36.);
            path.line_to(16., 16.);
            if closed {
                path.close();
            }
            path.finish().unwrap()
        };
        let closed = trim(&make(true), 0., 1.).unwrap();
        assert!(
            closed
                .segments()
                .any(|segment| matches!(segment, PathSegment::Close))
        );
        let open = trim(&make(false), 0., 1.).unwrap();
        assert!(
            !open
                .segments()
                .any(|segment| matches!(segment, PathSegment::Close))
        );
    }

    #[test]
    fn raster_of_fully_retained_closed_contour_matches_untrimmed_stroke() {
        use tiny_skia::{FillRule, Paint, Pixmap, Stroke, Transform};
        use tiny_skia_path::{LineCap, LineJoin};

        let mut square = PathBuilder::new();
        square.move_to(16., 16.);
        square.line_to(36., 16.);
        square.line_to(36., 36.);
        square.line_to(16., 36.);
        square.close();
        let original = square.finish().unwrap();
        let mut combined = PathBuilder::new();
        combined.move_to(16., 16.);
        combined.line_to(36., 16.);
        combined.line_to(36., 36.);
        combined.line_to(16., 36.);
        combined.close();
        combined.move_to(20., 50.);
        combined.line_to(100., 50.);
        let trimmed = trim(&combined.finish().unwrap(), 0., 0.5).unwrap();
        let stroke = Stroke {
            width: 8.,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            miter_limit: 4.,
            dash: None,
        };
        let rasterize = |path: &Path| {
            let outline = path.stroke(&stroke, 1.).unwrap();
            let mut pixmap = Pixmap::new(120, 60).unwrap();
            pixmap.fill_path(
                &outline,
                &Paint::default(),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
            pixmap.data().to_vec()
        };
        assert_eq!(rasterize(&trimmed), rasterize(&original));
    }

    #[test]
    fn reject_invalid_commands() {
        let mut bytes = [0; 56];
        bytes[28] = 5;
        assert!(decode(&bytes).is_none());
        bytes[28] = 3;
        assert!(decode(&bytes[..55]).is_none());
        bytes[32..36].copy_from_slice(&f32::INFINITY.to_le_bytes());
        assert!(decode(&bytes).is_none());
    }
}
