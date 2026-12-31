#![forbid(unsafe_code)]

use loom_render::{
    Frame, TableRange,
    glass::{Appearance, Panel},
    list::BoxShape,
    runtime::{Theme, packed},
};

fn shape(radius: f32) -> BoxShape {
    BoxShape {
        frame: Frame {
            x: 0.,
            y: 0.,
            width: 40.,
            height: 20.,
        },
        radii: [radius; 4],
        smooth: false,
    }
}
const PROGRAM: TableRange = TableRange {
    start: 0,
    count: 16,
};
const RED: [f64; 4] = [1., 0., 0., 1.];

#[test]
fn radius_precedence_and_default_chrome() {
    let theme = Theme::standard(false);
    for (own, explicit, expected) in [
        (3., None, 3.),
        (0., None, 10.),
        (3., Some(6.), 6.),
        (3., Some(0.), 0.),
    ] {
        let look = Panel {
            radius: explicit,
            ..Default::default()
        }
        .resolve(&theme, shape(own), None, PROGRAM);
        assert_eq!(look.glass.panel.shape.radii, [expected; 4]);
        assert_eq!(look.glass.shadow().unwrap().offset, [0., 1.]);
        assert_eq!(look.glass.panel.border, 0.5);
    }
    let theme = Theme::new(
        true,
        [("background".to_string(), [1.; 4])].into_iter().collect(),
    );
    let fill = |appearance| {
        Panel {
            appearance,
            ..Default::default()
        }
        .resolve(&theme, shape(0.), None, PROGRAM)
        .fill
    };
    assert_eq!(fill(Appearance::Chrome), fill(Appearance::Light));
    assert_ne!(fill(Appearance::Chrome), fill(Appearance::System));
}

#[test]
fn lens_and_panel_preserve_custom_alpha() {
    let theme = Theme::standard(false);
    let resolve = |p: Panel| p.resolve(&theme, shape(0.), None, PROGRAM);
    let p = Panel {
        tint: Some(RED),
        tint_alpha: Some(0.5),
        ..Default::default()
    };
    assert_eq!(resolve(p).fill, [1., 0.5, 0.5, 0.97]);
    assert_eq!(
        resolve(Panel {
            custom_tint: true,
            ..p
        })
        .fill,
        [1., 0., 0., 0.97]
    );
    assert_eq!(
        resolve(Panel {
            tint: Some([2., f64::NAN, 0., 1.]),
            ..Default::default()
        })
        .fill,
        [1., 0., 0., 0.97]
    );
    let night = Theme::standard(true);
    let [r, g, b, _] = night.token("card");
    assert_eq!(
        Panel {
            tint_alpha: Some(9.),
            ..Default::default()
        }
        .resolve(&night, shape(0.), None, PROGRAM)
        .fill,
        [r, g, b, 0.94]
    );
    for (custom, tint_alpha, expected) in [
        (true, Some(0.), 0.82),
        (false, Some(0.), 0.),
        (false, Some(9.), 1.),
        (false, None, 0.82),
    ] {
        let panel = Panel {
            tint: Some([1., 0., 0., 0.82]),
            tint_alpha,
            custom_tint: custom,
            ..Default::default()
        };
        assert_eq!(resolve(panel).lens_tint, Some([1., 0., 0., expected]));
    }
    assert_eq!(
        resolve(Panel {
            tint_alpha: Some(0.5),
            ..Default::default()
        })
        .lens_tint,
        None
    );
}

#[test]
fn forced_blur_and_reduced_transparency_skip_the_lens() {
    let theme = Theme::standard(false);
    let resolve = |p: Panel| p.resolve(&theme, shape(0.), None, PROGRAM);
    let p = Panel {
        tint: Some(RED),
        force_blur: true,
        ..Default::default()
    };
    assert_eq!(resolve(p).frost.blur, 30.);
    assert_eq!(resolve(p).frost.tint, 0);
    let glass = resolve(Panel {
        custom_tint: true,
        border: Some(false),
        shadow: Some(false),
        ..p
    })
    .glass;
    assert_eq!(glass.panel.color, 0xff0000ff);
    assert_eq!(glass.panel.border, 0.);
    assert!(glass.frost.is_none());
    assert!(glass.shadow().is_none());
    assert_eq!(glass.program.count, 0);
    let flat = resolve(Panel {
        reduce_transparency: true,
        ..Default::default()
    })
    .glass;
    assert_eq!(flat.program.count, 0);
    assert_eq!(flat.panel.color & 255, 255);
    assert!(flat.frost.is_none());
}

#[test]
fn compare_swift_day_and_night_panels() {
    let reference =
        std::env::var_os("LOOM_PANEL_BITS").map(|path| std::fs::read_to_string(path).unwrap());
    let mut rows = reference.as_deref().map(str::lines);
    let mut sum = 0u64;
    for dark in [false, true] {
        let theme = Theme::standard(dark);
        for mask in 0..1024 {
            let flag = |i| mask & (1 << i) != 0;
            let panel = Panel {
                reduce_transparency: flag(0),
                custom_tint: flag(1),
                force_blur: flag(2),
                border: (!flag(3)).then_some(false),
                shadow: (!flag(4)).then_some(false),
                tint: flag(5).then_some([0.75, 0.25, 0.5, 0.82]),
                tint_alpha: flag(6).then_some(0.5),
                radius: flag(7).then_some(7.),
                appearance: if flag(8) {
                    Appearance::Chrome
                } else {
                    Appearance::System
                },
                clear: false,
            };
            let resolved =
                panel.resolve(&theme, shape(if flag(9) { 3. } else { 0. }), None, PROGRAM);
            let g = resolved.glass;
            let f = resolved.frost;
            assert_eq!(resolved.dark, dark);
            assert_eq!(g.panel.border > 0., flag(3));
            assert_eq!(g.shadow, flag(4));
            assert_eq!(g.panel.color, packed(resolved.fill, 1.));
            let values = [
                u64::from(packed(resolved.fill, 1.)),
                u64::from(g.panel.border_color),
                u64::from(g.shadow),
                g.panel.shape.radii[0] as u64,
                u64::from(f.tint),
                u64::from(f.tone),
                f.blur.to_bits(),
                f.saturation.to_bits(),
                f.brightness.to_bits(),
            ];
            if let Some(rows) = &mut rows {
                let expected: Vec<u64> = rows
                    .next()
                    .unwrap()
                    .split_whitespace()
                    .map(|word| word.parse().unwrap())
                    .collect();
                assert_eq!(values.as_slice(), expected, "appearance dark {dark} mask {mask}");
            }
            for value in values {
                sum = sum.rotate_left(7).wrapping_add(value);
            }
        }
    }
    assert_eq!(sum, 3_639_345_140_166_522_850);
    assert!(rows.is_none_or(|mut lines| lines.next().is_none()));
}
