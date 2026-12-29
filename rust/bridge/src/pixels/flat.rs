use crate::scroll::ControlRect;
use loom_motion::placement::TextFillTracker;
use loom_runtime::layout::tree::Kind;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Layer {
    pub frame: ControlRect,
    pub level: usize,
}

pub fn overlaps(a: ControlRect, b: ControlRect) -> bool {
    TextFillTracker::intersects(a.menu_rect(), b.menu_rect())
}

pub fn level(layers: &[Layer], frame: ControlRect) -> usize {
    let mut lifted = 0;
    let mut highest = 0;
    for layer in layers {
        let level = if layer.level == 0 {
            lifted += 1;
            lifted
        } else {
            layer.level
        };
        if level > highest && overlaps(layer.frame, frame) {
            highest = level;
        }
    }
    highest
}

fn can_flatten(kind: Kind, movable: bool) -> bool {
    use Kind::*;
    match kind {
        ForEach => !movable,
        GlassWave | Toggle | Slider | StepSlider | Segments | Media | TextField | Spinner
        | Scroll | HScroll | List | HList | Progress | RadialProgress | InfiniteProgress
        | VoiceBlob | PieChart | SearchField | TokenField | FireTimer | TimePicker
        | ColorPicker | CodeField | KeyEntry | Chart | ChartPreview | ChartLegend => false,
        _ => true,
    }
}

pub fn flattenable(kind: u8, movable: bool) -> bool {
    Kind::from_code(kind).is_some_and(|kind| can_flatten(kind, movable))
}

pub fn box_kind(kind: u8) -> bool {
    Kind::from_code(kind).is_some_and(|k| {
        !k.transparent() && !matches!(k, Kind::Text | Kind::Circle | Kind::Image | Kind::Svg)
    })
}

pub fn blends_as_group(
    kind: u8,
    children: bool,
    opacity: f64,
    clip: bool,
    background: bool,
    border: f64,
) -> bool {
    children && (opacity != 1. || clip)
        || Kind::from_code(kind) == Some(Kind::Image)
            && opacity != 1.
            && (background || border > 0.)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, width: f64) -> ControlRect {
        ControlRect {
            x,
            y: 0.,
            width,
            height: 10.,
        }
    }

    fn stack() -> Vec<Layer> {
        [0., 20.]
            .map(|x| Layer {
                frame: rect(x, 10.),
                level: 0,
            })
            .to_vec()
    }

    fn put(layers: &mut Vec<Layer>, x: f64, width: f64) -> usize {
        let frame = rect(x, width);
        let level = level(layers, frame);
        if level > 0 {
            layers.push(Layer { frame, level });
        }
        level
    }

    #[test]
    fn a_picture_goes_above_the_highest_view_it_overlaps() {
        let mut layers = stack();
        assert_eq!(put(&mut layers, 12., 5.), 0);
        assert_eq!(put(&mut layers, 5., 10.), 1);
        assert_eq!(put(&mut layers, 25., 10.), 2);
        assert_eq!(put(&mut layers, 5., 20.), 2);
    }

    #[test]
    fn a_picture_stays_above_what_is_already_raised() {
        let mut layers = stack();
        assert_eq!(put(&mut layers, 35., 10.), 0);
        assert_eq!(put(&mut layers, 25., 20.), 2);
        assert_eq!(put(&mut layers, 35., 10.), 2);
        assert_eq!(put(&mut layers, 8., 4.), 1);
        assert_eq!(put(&mut layers, 11., 5.), 1);
        assert_eq!(put(&mut layers, 50., 10.), 0);
        layers.push(Layer {
            frame: rect(40., 4.),
            level: 0,
        });
        assert_eq!(put(&mut layers, 42., 6.), 3);
        assert_eq!(put(&mut layers, 47., 1.), 3);
    }

    #[test]
    fn touching_edges_and_empty_frames_do_not_overlap() {
        let a = rect(0., 10.);
        assert!(overlaps(a, rect(9., 10.)));
        assert!(!overlaps(a, rect(10., 10.)));
        assert!(!overlaps(a, rect(30., 10.)));
        assert!(!overlaps(a, rect(5., 0.)));
        assert!(!overlaps(a, ControlRect { y: 10., ..a }));
    }

    #[test]
    fn a_movable_loop_and_live_controls_keep_their_layers() {
        let excluded = [
            8, 9, 10, 11, 12, 13, 21, 22, 23, 26, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 41, 42,
            43, 44, 45, 47, 48,
        ];
        for code in 0..=u8::MAX {
            let plain = Kind::from_code(code).is_some() && !excluded.contains(&code);
            assert_eq!(flattenable(code, false), plain, "{code}");
            assert_eq!(flattenable(code, true), plain && code != 16, "{code}");
        }
    }

    #[test]
    fn only_containers_can_supply_the_background_behind_text() {
        assert!(box_kind(Kind::HStack as u8));
        for kind in [
            Kind::Conditional,
            Kind::ForEach,
            Kind::Group,
            Kind::Bind,
            Kind::Text,
            Kind::Circle,
            Kind::Image,
            Kind::Svg,
        ] {
            assert!(!box_kind(kind as u8));
        }
    }

    #[test]
    fn a_leaf_image_blends_with_its_background_or_border_only_when_faded() {
        let image = Kind::Image as u8;
        assert!(!blends_as_group(image, false, 0.5, true, false, 0.));
        assert!(blends_as_group(image, false, 0.5, false, true, 0.));
        assert!(blends_as_group(image, false, 0.5, false, false, 1.));
        assert!(!blends_as_group(image, false, 1., true, true, 1.));
        let group = Kind::Group as u8;
        assert!(!blends_as_group(group, false, 0.5, true, true, 1.));
        assert!(blends_as_group(group, true, 1., true, false, 0.));
        assert!(blends_as_group(group, true, 0.5, false, false, 0.));
        assert!(!blends_as_group(group, true, 1., false, true, 1.));
    }
}
