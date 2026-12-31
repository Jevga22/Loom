use std::f64::consts::PI;

use crate::attributes::{Attributes, Name};
use crate::build::Builder;
use crate::geometry::{Rect, Transform};
use crate::numbers::{self, Scanner};
use crate::text;

pub(crate) const LENGTH_UNITS: [(&str, f64); 10] = [
    ("px", 1.0),
    ("pt", 4.0 / 3.0),
    ("pc", 16.0),
    ("q", 96.0 / 101.6),
    ("mm", 96.0 / 25.4),
    ("cm", 96.0 / 2.54),
    ("in", 96.0),
    ("rem", 16.0),
    ("em", 16.0),
    ("ex", 8.0),
];

pub(crate) const ANGLE_UNITS: [(&str, f64); 4] = [
    ("deg", 1.0),
    ("grad", 0.9),
    ("rad", 180.0 / PI),
    ("turn", 360.0),
];

fn length_unit(scanner: &mut Scanner, font_size: f64, root_font_size: f64) -> f64 {
    let length_units = [
        ("px", 1.0),
        ("pt", 4.0 / 3.0),
        ("pc", 16.0),
        ("q", 96.0 / 101.6),
        ("mm", 96.0 / 25.4),
        ("cm", 96.0 / 2.54),
        ("in", 96.0),
        ("rem", root_font_size),
        ("em", font_size),
        ("ex", font_size * 0.5),
    ];
    scanner.unit(&length_units)
}

#[cfg(test)]
fn parse(raw: &str) -> Option<Transform> {
    parse_with_font(raw, 16.0, 16.0)
}

pub(crate) fn uses_font_units(raw: &str) -> bool {
    raw.as_bytes().windows(2).any(|w| {
        w[0].eq_ignore_ascii_case(&b'e')
            && (w[1].eq_ignore_ascii_case(&b'm') || w[1].eq_ignore_ascii_case(&b'x'))
    })
}

pub(crate) fn parse_with_font(raw: &str, font_size: f64, root_font_size: f64) -> Option<Transform> {
    parse_with_context(raw, font_size, root_font_size, None)
}

fn parse_with_context(
    raw: &str,
    font_size: f64,
    root_font_size: f64,
    viewport: Option<(f64, f64)>,
) -> Option<Transform> {
    let mut scanner = Scanner::new(raw);
    let mut result = Transform::IDENTITY;
    scanner.skip_space();
    while !scanner.at_end() {
        let start = scanner.at;
        while scanner.current().is_some_and(|b| b.is_ascii_alphabetic()) {
            scanner.at += 1;
        }
        let name = &scanner.bytes[start..scanner.at];
        if name.is_empty() {
            return None;
        }
        scanner.skip_space();
        if !scanner.consume(b'(') {
            return None;
        }
        let unitless = matches!(name, b"scale" | b"scaleX" | b"scaleY" | b"matrix");
        let mut v = [0.0; 6];
        let mut count = 0;
        scanner.skip_space();
        if !scanner.consume(b')') {
            loop {
                let value = scanner.number_here()?;
                let value = if unitless {
                    value
                } else if matches!(name, b"skewX" | b"skewY") || (name == b"rotate" && count == 0) {
                    value * scanner.unit(&ANGLE_UNITS)
                } else if scanner.consume(b'%') {
                    let (width, height) = viewport?;
                    let extent = match (name, count) {
                        (b"translate" | b"translateX", 0) => width,
                        (b"translate", 1) | (b"translateY", 0) => height,
                        _ => return None,
                    };
                    value / 100.0 * extent
                } else {
                    value * length_unit(&mut scanner, font_size, root_font_size)
                };
                if count < v.len() {
                    v[count] = value;
                }
                count += 1;
                scanner.skip_space();
                if scanner.consume(b')') {
                    break;
                }
                if scanner.consume(b',') {
                    scanner.skip_space();
                }
            }
        }
        let t = match (name, count) {
            (b"matrix", 6) => Transform::new(v[0], v[1], v[2], v[3], v[4], v[5]),
            (b"translate", 1 | 2) => Transform::translation(v[0], v[1]),
            (b"scale", 1 | 2) => Transform::scale(v[0], if count > 1 { v[1] } else { v[0] }),
            (b"translateX", 1) => Transform::translation(v[0], 0.0),
            (b"translateY", 1) => Transform::translation(0.0, v[0]),
            (b"scaleX", 1) => Transform::scale(v[0], 1.0),
            (b"scaleY", 1) => Transform::scale(1.0, v[0]),
            (b"rotate", 1 | 3) => {
                let turn = Transform::rotation(v[0] * PI / 180.0);
                if count == 3 {
                    Transform::translation(-v[1], -v[2])
                        .then(turn)
                        .then(Transform::translation(v[1], v[2]))
                } else {
                    turn
                }
            }
            (b"skewX", 1) => Transform::new(1.0, 0.0, (v[0] * PI / 180.0).tan(), 1.0, 0.0, 0.0),
            (b"skewY", 1) => Transform::new(1.0, (v[0] * PI / 180.0).tan(), 0.0, 1.0, 0.0, 0.0),
            _ => return None,
        };
        result = t.then(result);
        scanner.skip_space();
        if scanner.consume(b',') {
            scanner.skip_space();
            if scanner.at_end() {
                return None;
            }
        }
    }
    Some(result)
}

pub(crate) fn fit(view_box: Rect, size: (f64, f64), align: u8, slice: bool) -> Transform {
    let (mut sx, mut sy) = (size.0 / view_box.width(), size.1 / view_box.height());
    let (mut tx, mut ty) = (0.0, 0.0);
    if align != 0 {
        let k = if slice {
            crate::geometry::max(sx, sy)
        } else {
            crate::geometry::min(sx, sy)
        };
        (sx, sy) = (k, k);
        tx = (size.0 - view_box.width() * k) * f64::from((i32::from(align) - 1) % 3) / 2.0;
        ty = (size.1 - view_box.height() * k) * f64::from((i32::from(align) - 1) / 3) / 2.0;
    }
    Transform::new(
        sx,
        0.0,
        0.0,
        sy,
        tx - view_box.min_x() * sx,
        ty - view_box.min_y() * sy,
    )
}

pub(crate) fn aspect(raw: Option<&str>) -> (u8, bool) {
    let Some(raw) = raw else { return (5, false) };
    let mut tokens = raw
        .as_bytes()
        .split(|&b| numbers::is_space(b))
        .filter(|t| !t.is_empty() && *t != b"defer");
    let Some(a) = tokens.next().and_then(|t| std::str::from_utf8(t).ok()) else {
        return (5, false);
    };
    let slice = tokens.next() == Some(b"slice");
    if a == "none" {
        return (0, false);
    }
    if text::count(a) != 8 {
        return (5, slice);
    }
    let x = match text::prefix(a, 4) {
        "xMin" => 0,
        "xMid" => 1,
        "xMax" => 2,
        _ => return (5, slice),
    };
    let y = match text::drop_first(a, 4) {
        "YMin" => 0,
        "YMid" => 1,
        "YMax" => 2,
        _ => return (5, slice),
    };
    (1 + x + 3 * y, slice)
}

impl<'a> Builder<'a> {
    pub fn transform(&mut self, p: &Attributes<'a>) -> Transform {
        self.transform_in_viewport(p, self.viewport)
    }

    pub fn transform_in_viewport(&mut self, p: &Attributes<'a>, size: (f64, f64)) -> Transform {
        let t = p
            .get(Name::Transform)
            .and_then(|raw| {
                let viewport = p
                    .get(Name::TransformBox)
                    .is_none_or(|v| text::trimmed(v).eq_ignore_ascii_case("view-box"))
                    .then_some(size);
                parse_with_context(raw, self.font_size, self.root_font_size, viewport)
            })
            .unwrap_or(Transform::IDENTITY);
        self.around_origin(t, p)
    }

    pub fn around_origin(&mut self, t: Transform, p: &Attributes<'a>) -> Transform {
        if t.is_identity() {
            return t;
        }
        let Some(origin) = p
            .get(Name::TransformOrigin)
            .and_then(|raw| self.transform_origin(raw))
        else {
            return t;
        };
        if let Some(value) = p
            .get(Name::TransformBox)
            .map(|v| text::lowercased(text::trimmed(v)))
            && value != "view-box"
        {
            self.warn(format!(
                "transform-origin is ignored with transform-box {}",
                text::prefix(&value, 32)
            ));
            return t;
        }
        Transform::translation(-origin.0, -origin.1)
            .then(t)
            .then(Transform::translation(origin.0, origin.1))
    }

    pub fn root_transform(&mut self, p: &Attributes<'a>) -> Transform {
        if p.get(Name::Transform).is_none() {
            return Transform::IDENTITY;
        }
        let mut centered = p.clone();
        if p.get(Name::TransformOrigin).is_none() {
            centered.set(Name::TransformOrigin, "center");
        }
        let size = (f64::from(self.c.width), f64::from(self.c.height));
        let b = self.c.view_box.map(f64::from);
        let inner = self.viewport;
        self.viewport = size;
        let fit = fit(
            Rect::new(b[0], b[1], b[2], b[3]),
            size,
            self.c.align,
            self.c.slice,
        );
        let result = fit.then(self.transform(&centered)).then(fit.inverted());
        self.viewport = inner;
        result
    }

    fn transform_origin(&self, raw: &str) -> Option<(f64, f64)> {
        let lower = text::lowercased(raw);
        let words = text::words(&lower);
        let mut parts = match words.len() {
            1 => [words[0], "center"],
            2 | 3 => [words[0], words[1]],
            _ => return None,
        };
        if ["top", "bottom"].contains(&parts[0]) || ["left", "right"].contains(&parts[1]) {
            parts.swap(0, 1);
        }
        let position = |part: &str, axis: usize, low: &str, high: &str| {
            let part = if part == low {
                "0%"
            } else if part == "center" {
                "50%"
            } else if part == high {
                "100%"
            } else {
                part
            };
            self.length(part, axis)
        };
        let x = position(parts[0], 0, "left", "right")?;
        let y = position(parts[1], 1, "top", "bottom")?;
        Some((x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn scale_rejects_length_units() {
        assert!(parse("scale(2px)").is_none());
        assert!(parse("scaleX(2px)").is_none());
        assert!(parse("scaleY(2px)").is_none());
        assert!(parse("matrix(1px, 0, 0, 1, 0, 0)").is_none());
        assert!(parse("scale(2)").is_some());
    }

    #[test]
    fn translation_uses_element_font_size() {
        let svg = "<svg viewBox='0 0 100 100'><rect width='5' height='5' style='font-size:30px;transform:translate(1em)'/></svg>";
        let v = crate::compile(svg, &crate::Limits::APP).unwrap().vector;
        assert_eq!(v.transforms[4], 30.0);
    }

    #[test]
    fn gradient_and_pattern_transforms_use_server_font_size() {
        let gradient = "<svg viewBox='0 0 100 100' font-size='20'><defs font-size='30'><linearGradient id='g' gradientUnits='userSpaceOnUse' gradientTransform='translate(1em, 1rem)'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient></defs><rect width='40' height='40' font-size='10' fill='url(#g)'/></svg>";
        let v = crate::compile(gradient, &crate::Limits::APP).unwrap().vector;
        let gt = v.transform(v.gradients[0].transform);
        assert_eq!((gt.tx, gt.ty), (30.0, 20.0));

        let gradient_origin = "<svg viewBox='0 0 100 100' font-size='20'><defs><linearGradient id='g' font-size='24' gradientUnits='userSpaceOnUse' gradientTransform='scale(2)' transform-origin='1em 1rem'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient></defs><rect width='40' height='40' font-size='10' fill='url(#g)'/></svg>";
        let v = crate::compile(gradient_origin, &crate::Limits::APP).unwrap().vector;
        let gt = v.transform(v.gradients[0].transform);
        assert_eq!((gt.tx, gt.ty), (-24.0, -20.0));

        let radial = "<svg viewBox='0 0 100 100' font-size='20'><defs><radialGradient id='g' font-size='26' gradientUnits='userSpaceOnUse' gradientTransform='translate(2ex, 1rem)'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></radialGradient></defs><rect width='40' height='40' font-size='10' fill='url(#g)'/></svg>";
        let v = crate::compile(radial, &crate::Limits::APP).unwrap().vector;
        let gt = v.transform(v.gradients[0].transform);
        assert_eq!((gt.tx, gt.ty), (26.0, 20.0));

        let chained = "<svg viewBox='0 0 100 100' font-size='20'><defs><linearGradient id='base' font-size='32' gradientTransform='translate(1em, 1rem)'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient><linearGradient id='derived' font-size='12' href='#base' gradientUnits='userSpaceOnUse'/></defs><rect width='40' height='40' font-size='8' fill='url(#derived)'/></svg>";
        let v = crate::compile(chained, &crate::Limits::APP).unwrap().vector;
        let gt = v.transform(v.gradients[0].transform);
        assert_eq!((gt.tx, gt.ty), (32.0, 20.0));

        let pattern = "<svg viewBox='0 0 100 100' font-size='20'><defs font-size='30'><pattern id='p' patternUnits='userSpaceOnUse' width='10' height='10' patternTransform='translate(1em, 1rem)'><rect width='5' height='5' fill='red'/></pattern></defs><rect width='100' height='100' font-size='10' fill='url(#p)'/></svg>";
        let v = crate::compile(pattern, &crate::Limits::APP).unwrap().vector;
        let first_tile = v
            .nodes
            .iter()
            .filter(|n| n.group && n.transform >= 0)
            .map(|n| v.transform(n.transform))
            .next()
            .unwrap();
        let rem_x = ((first_tile.tx - 30.0) / 10.0).round() * 10.0;
        let rem_y = ((first_tile.ty - 20.0) / 10.0).round() * 10.0;
        assert_eq!((first_tile.tx - rem_x, first_tile.ty - rem_y), (30.0, 20.0));

        let pattern_origin = "<svg viewBox='0 0 100 100' font-size='20'><defs><pattern id='p' font-size='24' patternUnits='userSpaceOnUse' width='10' height='10' patternTransform='scale(2)' transform-origin='1em 1rem'><rect width='5' height='5' fill='red'/></pattern></defs><rect width='40' height='40' font-size='10' fill='url(#p)'/></svg>";
        let v = crate::compile(pattern_origin, &crate::Limits::APP).unwrap().vector;
        let expected_pattern_origin = "<svg viewBox='0 0 100 100' font-size='20'><defs><pattern id='p' patternUnits='userSpaceOnUse' width='10' height='10' patternTransform='scale(2)' transform-origin='24 20'><rect width='5' height='5' fill='red'/></pattern></defs><rect width='40' height='40' font-size='10' fill='url(#p)'/></svg>";
        let expected = crate::compile(expected_pattern_origin, &crate::Limits::APP).unwrap().vector;
        assert_eq!(v.encoded(), expected.encoded());
    }

    fn rect_transforms(attributes: &str) -> Vec<f32> {
        let svg =
            format!("<svg viewBox='0 0 120 80'><rect width='5' height='5' {attributes}/></svg>");
        crate::compile(&svg, &crate::Limits::APP)
            .unwrap()
            .vector
            .transforms
    }

    #[test]
    fn inline_css_transform_function_names_are_case_insensitive() {
        let translation = rect_transforms("style='transform:translateX(30px)'");
        assert_eq!(translation, [1., 0., 0., 1., 30., 0.]);
        assert_eq!(
            rect_transforms("style='transform:translatex(25%)'"),
            translation
        );

        let chain = rect_transforms(
            "style='transform:translateX(25%) translateY(10px) scaleX(2) scaleY(3)'",
        );
        assert_eq!(chain, [2., 0., 0., 3., 30., 10.]);
        assert_eq!(
            rect_transforms(
                "transform='translate(99)' style='transform:TrAnSlAtEx(25%) /* keep */ TRANSLATEY(10px) ScAlEx(2) scaley(3)!important;transform:translate(7px)'"
            ),
            chain
        );
        assert_eq!(
            rect_transforms("style='transform:TRANSLATEX(30px) unknown(2)'"),
            rect_transforms("")
        );
    }

    #[test]
    fn xml_transform_function_names_remain_case_sensitive() {
        assert_eq!(
            rect_transforms("transform='translate(30)'"),
            [1., 0., 0., 1., 30., 0.]
        );
        assert_eq!(
            rect_transforms("transform='TRANSLATE(30)'"),
            rect_transforms("")
        );
    }

    #[test]
    fn percentage_translations_use_the_current_view_box() {
        let drawing = |transform: &str, nested: bool| {
            let rect = format!(
                "<rect x='10' y='12' width='5' height='5' style='transform:{transform}'/>"
            );
            let content = if nested {
                format!("<svg width='80' height='40' viewBox='0 0 40 20'>{rect}</svg>")
            } else {
                rect
            };
            let svg = format!("<svg viewBox='0 0 120 80'>{content}</svg>");
            crate::compile(&svg, &crate::Limits::APP)
                .unwrap()
                .vector
                .encoded()
        };
        let mut wrong = Vec::new();
        for (percent, absolute, nested) in [
            ("translate(25%, 50%)", "translate(30px, 40px)", false),
            ("translateX(50%)", "translateX(60px)", false),
            ("translateY(-10%)", "translateY(-8px)", false),
            (
                "translate(25%, 2px) scale(2)",
                "translate(30px, 2px) scale(2)",
                false,
            ),
            ("translate(25%, 50%)", "translate(10px, 10px)", true),
        ] {
            let expected = drawing(absolute, nested);
            assert_ne!(expected, drawing("none", nested));
            if drawing(percent, nested) != expected {
                wrong.push((percent, nested));
            }
        }
        assert!(parse("translate(25%)").is_none());
        for invalid in ["rotate(45, 50%, 50%)", "translateX(50%);transform-box:fill-box"] {
            assert_eq!(drawing(invalid, false), drawing("none", false));
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn viewport_translations_use_the_parent_size_before_fitting_children() {
        let drawing = |kind: &str, referenced: bool, translation: &str| {
            let target = format!(
                "<{kind} id='tile' width='80' height='40' viewBox='0 0 40 20' style='transform:translate({translation})'><rect width='5' height='5' transform='translate(25%, 50%)'/></{kind}>"
            );
            let content = if referenced {
                format!("<defs>{target}</defs><use href='#tile' width='80' height='40'/>")
            } else {
                target
            };
            let svg = format!("<svg viewBox='0 0 120 80'>{content}</svg>");
            crate::compile(&svg, &crate::Limits::APP).unwrap().vector
        };
        let mut wrong = Vec::new();
        for (kind, referenced) in [("svg", false), ("svg", true), ("symbol", true)] {
            let actual = drawing(kind, referenced, "25%, 50%");
            let expected = drawing(kind, referenced, "30px, 40px");
            assert_eq!(expected.transforms, [2.0, 0.0, 0.0, 2.0, 50.0, 60.0]);
            if actual != expected {
                wrong.push((kind, referenced, actual.transforms));
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn rotate_rejects_length_unit() {
        assert!(parse("rotate(90px)").is_none());
        assert!(parse("rotate(90deg)").is_some());
    }

    #[test]
    fn skew_and_translation_reject_mismatched_units() {
        assert!(parse("skewX(10px)").is_none());
        assert!(parse("skewY(2em)").is_none());
        assert!(parse("translate(10deg)").is_none());
        assert!(parse("translateX(1rad)").is_none());
        assert!(parse("translateY(1turn)").is_none());
        assert!(parse("rotate(90, 10deg, 20rad)").is_none());
        assert!(parse("skewX(20deg)").is_some());
        assert!(parse("translate(1em)").is_some());
    }
}
