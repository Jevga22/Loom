use image::{Rgba, RgbaImage};

type Point = (f32, f32);
type Stroke = Vec<Point>;

const FILL: [f32; 3] = [229., 57., 53.];
const CHARACTERS: usize = 3;
const STEPS: usize = 24;

fn arc(center: Point, radius: Point, from: f32, to: f32) -> Stroke {
    (0..=STEPS)
        .map(|step| {
            let angle = (from + (to - from) * step as f32 / STEPS as f32).to_radians();
            (center.0 + radius.0 * angle.cos(), center.1 + radius.1 * angle.sin())
        })
        .collect()
}

fn joined(parts: [Stroke; 2]) -> Stroke {
    parts.concat()
}

fn six() -> Vec<Stroke> {
    vec![arc((0.5, 0.68), (0.5, 0.32), 0., 360.), joined([arc((0.95, 0.68), (0.95, 0.68), 180., 255.), Vec::new()])]
}

fn glyph(character: char) -> Option<Vec<Stroke>> {
    Some(match character {
        '0' => vec![arc((0.5, 0.5), (0.5, 0.5), 0., 360.)],
        '1' => vec![vec![(0.1, 0.25), (0.6, 0.), (0.6, 1.)]],
        '2' => vec![joined([arc((0.5, 0.3), (0.5, 0.3), -170., 35.), vec![(0., 1.), (1., 1.)]])],
        '3' => vec![arc((0.45, 0.24), (0.48, 0.24), -160., 90.), arc((0.45, 0.74), (0.55, 0.26), -90., 160.)],
        '4' => vec![vec![(0.75, 1.), (0.75, 0.), (0., 0.7), (1., 0.7)]],
        '5' => vec![joined([vec![(0.92, 0.), (0.14, 0.), (0.08, 0.45)], arc((0.46, 0.68), (0.54, 0.32), -135., 150.)])],
        '6' => six(),
        '7' => vec![vec![(0., 0.), (1., 0.), (0.35, 1.)]],
        '8' => vec![arc((0.5, 0.24), (0.43, 0.24), 0., 360.), arc((0.5, 0.74), (0.5, 0.26), 0., 360.)],
        '9' => six().into_iter().map(|stroke| stroke.into_iter().map(|(x, y)| (1. - x, 1. - y)).collect()).collect(),
        '+' => vec![vec![(0., 0.55), (1., 0.55)], vec![(0.5, 0.25), (0.5, 0.85)]],
        _ => return None,
    })
}

fn distance(point: Point, from: Point, to: Point) -> f32 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let (px, py) = (point.0 - from.0, point.1 - from.1);
    let length = dx * dx + dy * dy;
    let along = if length == 0. { 0. } else { ((px * dx + py * dy) / length).clamp(0., 1.) };
    (px - dx * along).hypot(py - dy * along)
}

fn strokes(text: &str, side: f32) -> Option<(Vec<Stroke>, f32)> {
    let glyphs = text.chars().map(glyph).collect::<Option<Vec<_>>>()?;
    if glyphs.is_empty() || glyphs.len() > CHARACTERS {
        return None;
    }
    let count = glyphs.len() as f32;
    let pen = side * if glyphs.len() == CHARACTERS { 0.085 } else { 0.11 };
    let height = side * 0.62 - pen;
    let gap = pen * 1.8;
    let width = (height * 0.62).min((side * 0.84 - pen - gap * (count - 1.)) / count);
    let left = (side - width * count - gap * (count - 1.)) / 2.;
    let top = (side - height) / 2.;
    let placed = glyphs.into_iter().enumerate().flat_map(|(index, glyph)| {
        let start = left + index as f32 * (width + gap);
        glyph.into_iter().map(move |stroke| stroke.into_iter().map(|(x, y)| (start + x * width, top + y * height)).collect())
    });
    Some((placed.collect(), pen))
}

pub fn draw(text: &str, side: u32) -> Option<RgbaImage> {
    let extent = side as f32;
    let (strokes, pen) = strokes(text, extent)?;
    let (half, radius) = (extent / 2., extent * 0.42);
    Some(RgbaImage::from_fn(side, side, |x, y| {
        let point = (x as f32 + 0.5, y as f32 + 0.5);
        let corner = ((point.0 - half).abs() - half + radius, (point.1 - half).abs() - half + radius);
        let edge = corner.0.max(0.).hypot(corner.1.max(0.)) + corner.0.max(corner.1).min(0.) - radius;
        let shape = (0.5 - edge).clamp(0., 1.);
        let nearest = strokes.iter().flat_map(|stroke| stroke.windows(2)).map(|ends| distance(point, ends[0], ends[1])).fold(f32::MAX, f32::min);
        let ink = (pen / 2. - nearest + 0.5).clamp(0., 1.);
        let [red, green, blue] = FILL.map(|channel| (channel + (255. - channel) * ink).round() as u8);
        Rgba([red, green, blue, (shape * 255.).round() as u8])
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(image: &RgbaImage) -> usize {
        image.pixels().filter(|pixel| pixel[1] > 200 && pixel[3] > 200).count()
    }

    #[test]
    fn every_count_is_drawn_inside_the_badge() {
        for side in [16, 20, 24, 32, 48] {
            for text in (1..100).map(|count: u32| count.to_string()).chain(["99+".into()]) {
                let image = draw(&text, side).unwrap();
                assert_eq!(image.dimensions(), (side, side));
                assert!(ink(&image) >= side as usize / 4, "{text} at {side}");
                assert_eq!(image.get_pixel(0, 0)[3], 0);
                assert_eq!(image.get_pixel(side / 2, 0)[3], 255);
                assert!((0..side).all(|y| image.get_pixel(0, y)[1] < 120), "{text} at {side} touches the edge");
            }
        }
    }

    #[test]
    fn digits_differ_from_each_other() {
        let images: Vec<_> = "0123456789+".chars().map(|character| draw(&character.to_string(), 16).unwrap()).collect();
        for (index, image) in images.iter().enumerate() {
            assert!(images[index + 1..].iter().all(|other| other != image));
        }
    }

    #[test]
    fn other_text_has_no_badge() {
        for text in ["", "new", "1000", "-1"] {
            assert!(draw(text, 16).is_none(), "{text}");
        }
    }
}
