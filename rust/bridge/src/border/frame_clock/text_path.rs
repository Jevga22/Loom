use crate::border::guard;
use loom_vectors::{
    geometry::Rect,
    text_path::{Place, RoundedPath, TextPath, animation_steps},
};

#[repr(C)]
#[derive(Default)]
struct Measure {
    radius: f64,
    length: f64,
}

control_calls! {
    fn loom_text_path_measure(rect:Rect,radius:f64) -> Measure = Measure::default(), {
        let path = RoundedPath::new(&rect, radius);
        Measure { radius: path.radius(), length: path.length() }
    };
    fn loom_text_path_place(rect:Rect,radius:f64,distance:f64,inset:f64) -> Place = Place::default(), RoundedPath::new(&rect, radius).place(distance, inset);
    fn loom_text_path_steps(length:f64) -> usize = 0, animation_steps(length);
    fn loom_text_path_frames(input:TextPath,animated:bool) -> usize = 0, input.frames(&RoundedPath::new(&input.rect, input.radius), animated);
}

#[test]
fn path_frames_match_the_animated_and_stationary_tracks() {
    let rect = Rect {
        x: 2.,
        y: -4.,
        width: 100.,
        height: 50.,
    };
    let path = RoundedPath::new(&rect, 80.);
    let measure = loom_text_path_measure(rect, 80.);
    assert_eq!(measure.radius, 25.);
    assert_eq!(measure.length, path.length());
    for distance in [-120., 0., 5., 140., 2000.] {
        assert_eq!(
            loom_text_path_place(rect, measure.radius, distance, -3.),
            path.place(distance, -3.)
        );
    }
    for speed in [0., 100.] {
        let input = TextPath {
            rect,
            radius: 80.,
            offset: 0.,
            speed,
            inset: -3.,
            copies: 2,
        };
        for animated in [false, true] {
            let plan = input.plan(&[], animated, 12.);
            let expected = plan.animation.map_or(0, |a| a.steps.len());
            assert_eq!(loom_text_path_frames(input, animated), expected);
        }
    }
}
