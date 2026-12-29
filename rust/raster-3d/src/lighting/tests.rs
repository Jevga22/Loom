use super::*;

#[test]
fn a_contact_leaves_the_light_uniform_until_there_is_something_to_darken() {
    let contact = Contact::new([0., 0.3, 0.], [0., 1., 0.], 0.25);
    let lambert = Surface::new(1, 128, 0);
    let mut source = Light { sun: [1.; 3], ambient: [0.; 3], contacts: vec![contact], ..Light::default() };
    let mut light = Light::default();
    light.prepare(&source);
    assert!(light.is_uniform(&lambert, None));
    source.ambient = [0.2; 3];
    light.prepare(&source);
    assert!(!light.is_uniform(&lambert, None));
}

const POINTS: [[f32; 3]; 3] = [[0., 0., 0.], [2., 0., 0.], [0., 3., 0.]];
const PLACES: [[f32; 2]; 3] = [[0., 1.], [1., 1.], [0., 0.]];
const FLAT: [f32; 3] = [0., 0., 1.];

fn bent(points: [[f32; 3]; 3], uv: [[f32; 2]; 3], texel: [f32; 3], normal: [f32; 3], strength: f32) -> [f32; 3] {
    unit(Relief::new(points, [normal; 3], uv, false).normal(normal, texel, strength))
}

fn near(a: [f32; 3], b: [f32; 3]) {
    let gap = sub(a, b);
    assert!(dot(gap, gap).sqrt() < 1e-5, "{a:?} {b:?}");
}

#[test]
fn red_leans_along_u_and_green_up_the_image() {
    let lean = |uv, texel| bent(POINTS, uv, texel, FLAT, 1.);
    near(lean(PLACES, [0.5, 0.5, 1.]), FLAT);
    near(lean(PLACES, [1., 0.5, 0.5]), [1., 0., 0.]);
    near(lean(PLACES.map(|[u, v]| [1. - u, v]), [1., 0.5, 0.5]), [-1., 0., 0.]);
    assert!(lean(PLACES, [0.5, 1., 0.5])[1] > 0.999);
    assert!(lean(PLACES.map(|[u, v]| [u, 1. - v]), [0.5, 1., 0.5])[1] < -0.999);
}

#[test]
fn the_order_of_the_corners_does_not_matter() {
    let (texel, normal) = ([0.8, 0.3, 0.9], unit([0.2, -0.1, 1.]));
    let expected = bent(POINTS, PLACES, texel, normal, 1.);
    for order in [[1, 2, 0], [2, 0, 1], [0, 2, 1], [2, 1, 0]] {
        near(bent(order.map(|i| POINTS[i]), order.map(|i| PLACES[i]), texel, normal, 1.), expected);
    }
}

#[test]
fn strength_flattens_the_relief() {
    let lean = |strength| bent(POINTS, PLACES, [0.9, 0.5, 0.9], FLAT, strength);
    near(lean(0.), FLAT);
    assert!(lean(0.5)[0] < lean(1.)[0]);
    assert!(lean(-1.)[0] < 0.);
}

#[test]
fn a_triangle_without_an_area_keeps_its_normal() {
    let normal = unit([0.3, 0.2, 1.]);
    near(bent(POINTS, [[0.; 2]; 3], [1., 0., 0.1], normal, 1.), normal);
    near(bent([[0.; 3]; 3], PLACES, [1., 0., 0.1], normal, 1.), normal);
}

#[test]
fn a_finish_map_multiplies_the_factors_of_the_material() {
    let light = Light { towards_sun: unit([0.2, 0.3, 1.]), ..Light::default() };
    let whole =
        Surface { finish_map: Some(crate::Texture::new(1, 1, vec![255; 4]).unwrap()), ..Surface::new(2, 255, 255) };
    let mut block = Block { count: 4, ..Block::default() };
    let steps = [[0, 0], [51, 102], [153, 204], [255, 255]];
    for i in 0..block.length() {
        let [roughness, metalness] = steps[i % 4].map(|step| step as f32 / 255.);
        put([0., 0., i as f32 * 0.01], i, &mut block.world);
        put(FLAT, i, &mut block.normal);
        put([0.8, 0.5, 0.3], i, &mut block.color);
        (block.open[i], block.gloss[i], block.metal[i]) = (1., roughness, metalness);
    }
    let eye = [0.4, 0.1, 5.];
    light.light_rows(eye, &whole, &mut block, None);
    for (i, [roughness, metalness]) in steps.into_iter().enumerate() {
        let plain = Surface::new(2, roughness, metalness);
        assert!((block.gloss[i] - plain.gloss).abs() < 1e-6, "{i}");
        assert!((block.metal[i] - metalness as f32 / 255.).abs() < 1e-6, "{i}");
        let expected = light.color(eye, &plain, [0.8, 0.5, 0.3], 1., at(&block.world, i), FLAT, None);
        near(at(&block.lit, i), expected);
    }
}
