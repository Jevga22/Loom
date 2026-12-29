use loom_physics::fields::{Field, FieldKind, acceleration};
use loom_physics::math::V3;

fn field(kind: FieldKind) -> Field {
    Field { kind, center: V3::ZERO, half: None, radius: 0., vector: V3::ZERO, strength: 1., mask: u32::MAX }
}

fn at(field: Field, x: f32, y: f32) -> [f32; 2] {
    let push = field.acceleration(V3::new(x, y, 0.), V3::new(30., -20., 0.), V3::new(0., 600., 0.), 1);
    assert_eq!(push.z, 0.);
    [push.x, push.y]
}

#[test]
fn each_kind_of_field_pushes_by_its_own_rule() {
    let vector = V3::new(10., -40., 0.);
    assert_eq!(at(Field { vector, ..field(FieldKind::Gravity) }, 5., 5.), [10., -640.]);
    assert_eq!(at(Field { vector, strength: -3., ..field(FieldKind::Wind) }, 5., 5.), [-30., 120.]);
    assert_eq!(at(Field { strength: 2., ..field(FieldKind::Drag) }, 5., 5.), [-60., 40.]);
    assert_eq!(at(Field { strength: 90., ..field(FieldKind::Drag) }, 5., 5.), [-1800., 1200.]);
    assert_eq!(at(Field { strength: -2., ..field(FieldKind::Drag) }, 5., 5.), [0., 0.]);
    assert_eq!(at(Field { strength: 1.5, ..field(FieldKind::Buoyancy) }, 5., 5.), [-60., -860.]);
    assert_eq!(at(Field { strength: 700., ..field(FieldKind::Magnet) }, 0., 50.), [0., -700.]);
    assert_eq!(at(Field { strength: 700., ..field(FieldKind::Vortex) }, 0., 50.), [-700., 0.]);
}

#[test]
fn magnets_and_vortices_fade_to_the_edge_of_their_circle_and_rest_in_its_middle() {
    for (kind, near, half) in [
        (FieldKind::Magnet, [-600., 0.], [-400., 0.]),
        (FieldKind::Vortex, [0., 600.], [0., 400.]),
    ] {
        let field = Field { strength: 800., radius: 100., ..field(kind) };
        assert_eq!(at(field, 25., 0.), near);
        assert_eq!(at(field, 50., 0.), half);
        assert_eq!(at(field, 101., 0.), [0., 0.]);
        assert_eq!(at(field, 0., 0.), [0., 0.]);
    }
}

#[test]
fn a_field_ends_at_its_box_and_skips_other_categories() {
    let wind = Field { half: Some(V3::new(20., 10., 0.)), vector: V3::new(1., 0., 0.), ..field(FieldKind::Wind) };
    for (x, y, push) in [(20., 10., 1.), (20.5, 0., 0.), (0., -10.5, 0.), (-20., -10., 1.)] {
        assert_eq!(at(wind, x, y), [push, 0.], "{x} {y}");
    }
    let picky = Field { mask: 2, ..wind };
    let push = |category| acceleration(&[wind, picky, wind], V3::ZERO, V3::ZERO, V3::ZERO, category).x;
    assert_eq!([push(1), push(2), push(3)], [2., 3., 3.]);
}

#[test]
fn a_vortex_turns_around_its_own_axis() {
    let vortex = Field { strength: 10., vector: V3::new(0., 0., -3.), ..field(FieldKind::Vortex) };
    assert_eq!(at(vortex, 5., 0.), [0., -10.]);
}

#[test]
fn field_names_are_those_of_the_page() {
    let names = ["gravity", "wind", "magnet", "drag", "buoyancy", "vortex"];
    let kinds = [
        FieldKind::Gravity,
        FieldKind::Wind,
        FieldKind::Magnet,
        FieldKind::Drag,
        FieldKind::Buoyancy,
        FieldKind::Vortex,
    ];
    assert_eq!(names.map(FieldKind::from_raw), kinds.map(Some));
    assert_eq!(FieldKind::from_raw("noise"), None);
}
