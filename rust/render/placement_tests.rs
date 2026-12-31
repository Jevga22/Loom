use super::*;
use loom_render::{
    bindings::{Content, Instance, Prepared},
    placement::{ImageDrawing, Placement},
    runtime::Size,
};

const MODES: [&str; 22] = [
    "fit",
    "aspect",
    "fill",
    "aspectFill",
    "stretch",
    "resize",
    "center",
    "original",
    "aspectFit",
    "slice 0",
    "nine 4 -3 4 3",
    "slice 0 3 0 3",
    "slice -2 3",
    "slice -8",
    "slice 4 6 8",
    "slice 3 2 4 4",
    "nine 3,2,4,4",
    "slice 14 2",
    "slice 8",
    "slice 60 70",
    "nine 14 5 1 9",
    "slice 0 0 12 4",
];

fn images(scale: f32) -> Vec<image::RgbaImage> {
    let mut capture = Capture::open(96., 72., scale).unwrap();
    let bytes: Vec<u8> = (0u32..384)
        .flat_map(|i| {
            [
                (i * 13) as u8,
                (i % 24 * 11) as u8,
                (i / 24 * 16) as u8,
                255,
            ]
        })
        .collect();
    let image = resources::DecodedPicture::rgba(24, 16, &bytes).unwrap();
    let full = Frame {
        x: 0.,
        y: 0.,
        width: 96.,
        height: 72.,
    };
    let frame = Frame {
        x: 7.25,
        y: 6.5,
        width: 68.5,
        height: 51.75,
    };
    let shape = BoxShape {
        frame,
        radii: [12.; 4],
        smooth: false,
    };
    let bitmap = Picture {
        handle: image.handle().unwrap(),
        shape,
        image: frame,
        time: 0.,
        tint: None,
        opacity: 1.,
        grows: 1.,
    };
    let mut display = Display::default();
    display.layers.push(DisplayLayer {
        instance: 0,
        element: 0,
        clip: full,
        frame: full,
        opacity: 1.,
        ops: 0,
    });
    display.ops.push(Op::Fill {
        frame: full,
        color: [17. / 255., 68. / 255., 119. / 255., 1.],
        radius: 0.,
        ellipse: false,
    });
    display.ops.push(Op::Picture { frame, radius: 12. });
    let mut drawing = ImageDrawing::default();
    MODES
        .iter()
        .enumerate()
        .map(|(i, name)| {
            drawing
                .prepare(
                    bitmap,
                    Placement::parse(name).unwrap_or_default(),
                    Size {
                        width: 24.,
                        height: 16.,
                    },
                    Affine::IDENTITY,
                    f64::from(scale),
                    None,
                )
                .unwrap();
            let resources = Prepared {
                instances: &[Instance {
                    content: Content::PlacedPicture(0),
                    ..Default::default()
                }],
                drawings: &[drawing.list()],
                ..Default::default()
            };
            let revision = Revision {
                session: i as u64 + 1,
                display: 0,
                resources: 0,
            };
            let input = RuntimeFrame {
                display: &display,
                resources: &resources,
            };
            let shot = capture.render(revision, input).unwrap().unwrap();
            assert!(capture.render(revision, input).unwrap().is_none());
            shot
        })
        .collect()
}

#[test]
fn slice_edges_and_corners_survive_every_placement() {
    let _guard = media::tests::exclusive();
    let shots = images(1.);
    for (a, b) in [
        (0, 1),
        (2, 3),
        (4, 5),
        (0, 7),
        (0, 8),
        (4, 9),
        (11, 12),
        (4, 13),
        (4, 14),
        (15, 16),
    ] {
        assert!(shots[a] == shots[b], "{a} and {b}")
    }
    for (a, b) in [(4, 11), (0, 2), (2, 4), (0, 6), (4, 17), (4, 18)] {
        assert!(shots[a] != shots[b], "{a} and {b}")
    }
    for (i, image) in shots.iter().enumerate() {
        let background = image.get_pixel(0, 0);
        assert_eq!(image.get_pixel(7, 7), background, "top left of {i}");
        assert_eq!(image.get_pixel(75, 57), background, "bottom right of {i}");
    }
}

#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "Swift's answers were drawn with Vulkan on Linux")]
fn swift_placement_matches_rust() {
    let _guard = media::tests::exclusive();
    let mut differences = vec![];
    for scale in [1., 1.5, 2.] {
        let swift = SwiftShots::read("placement", scale);
        for (index, candidate) in images(scale).into_iter().enumerate() {
            let count = swift.differences(index, &candidate);
            if count > 0 {
                differences.push((index, scale, count))
            }
        }
    }
    assert!(differences.is_empty(), "{differences:?}");
}
