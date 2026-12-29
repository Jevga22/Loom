#![forbid(unsafe_code)]

use loom_raster_3d::{self as raster, Clouds, Instance, Mesh, Renderer, Scene, Surface, Vertex, math};
use loom_scene_3d::{Camera, IDENTITY, Lamp, LightKind, Matrix, Pose, Trust, V, generated_mesh, illuminate, look_at};
use loom_terrain_particles::primitives::Primitive;

type Pixel = [u8; 4];

const RED: u32 = 0xff00_00ff;
const GREEN: u32 = 0xff00_ff00;
const WHITE: u32 = 0xffff_ffff;
const CLEAR: Pixel = [0; 4];

struct Random(u64);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / 16_777_216.
    }
    fn signed(&mut self, reach: f32) -> f32 {
        (self.next() * 2. - 1.) * reach
    }
}

struct Picture {
    width: usize,
    pixels: Vec<Pixel>,
}

impl Picture {
    fn at(&self, x: usize, y: usize) -> Pixel {
        self.pixels[y * self.width + x]
    }
    fn covered(&self) -> f64 {
        self.pixels.iter().map(|pixel| f64::from(pixel[3])).sum::<f64>() / 255.
    }
}

fn seen(camera: Camera, eye: V, target: V, aspect: f32) -> Scene {
    let lens = camera.lens(math::dot(math::sub(eye, target), math::sub(eye, target)).sqrt(), aspect);
    let turn = look_at(eye, target, [0., 1., 0.]);
    let view_proj = turn.map(|column| math::transform(lens, column));
    Scene { view: raster::View { view_proj, eye, ..raster::View::default() }, ..Scene::default() }
}

fn flat(size: f32, aspect: f32) -> Scene {
    seen(Camera { ortho_size: Some(size), ..Camera::default() }, [0., 0., 10.], [0.; 3], aspect)
}

fn deep(fov: f32, eye: V, target: V) -> Scene {
    seen(Camera { fov, ..Camera::default() }, eye, target, 1.)
}

fn at(position: V, scale: V, rotation: V) -> Matrix {
    Pose { position, rotation, scale }.matrix()
}

fn shape(primitive: Primitive) -> Mesh {
    let mut mesh = loom_terrain_particles::Mesh::default();
    primitive.build(&mut mesh).unwrap();
    generated_mesh(mesh, Trust::App).unwrap()
}

fn ball() -> Mesh {
    shape(Primitive::Sphere { segments: 24, rings: 16 })
}

fn solid(mesh: Mesh, transform: Matrix, color: u32, kind: u8) -> Instance {
    Instance { mesh, transform, color, surface: Surface::new(kind, 128, 0) }
}

fn cube(position: V, scale: V, color: u32) -> Instance {
    solid(shape(Primitive::Box), at(position, scale, [0.; 3]), color, 0)
}

fn triangle(corners: [V; 3], colors: [u32; 3], kind: u8) -> Instance {
    let vertex = |i: usize| Vertex { position: corners[i], normal: [0., 0., 1.], color: colors[i], uv: [0.; 2] };
    solid(Mesh::new((0..3).map(vertex).collect(), vec![0, 1, 2]).unwrap(), IDENTITY, WHITE, kind)
}

fn render(renderer: &mut Renderer, scene: &Scene, width: usize, height: usize) -> Picture {
    let pixels = renderer.draw(scene, width, height).unwrap().pixels.as_chunks().0.to_vec();
    assert_eq!(pixels.len(), width * height);
    Picture { width, pixels }
}

fn draw(scene: &Scene, instances: Vec<Instance>) -> Picture {
    sized(scene, instances, 64, 64)
}

fn sized(scene: &Scene, instances: Vec<Instance>, width: usize, height: usize) -> Picture {
    render(&mut Renderer::default(), &Scene { instances, ..scene.clone() }, width, height)
}

fn near(a: impl Into<f64>, b: impl Into<f64>, gap: f64) {
    let (a, b) = (a.into(), b.into());
    assert!((a - b).abs() <= gap, "{a} {b}");
}

#[test]
fn a_box_from_the_front_covers_its_square_and_keeps_the_background_clear() {
    let picture = draw(&flat(4., 1.), vec![cube([0.; 3], [2.; 3], RED)]);
    for (x, y) in [(32, 32), (16, 16), (47, 47)] {
        assert_eq!(picture.at(x, y), [255, 0, 0, 255]);
    }
    for (x, y) in [(15, 32), (48, 32), (32, 15), (32, 48), (0, 0)] {
        assert_eq!(picture.at(x, y), CLEAR);
    }
    assert_eq!(picture.covered(), 1024.);
}

#[test]
fn the_orthographic_size_is_the_visible_height_whatever_the_aspect() {
    for (size, side) in [(4., 32.), (8., 16.), (16., 8.)] {
        let picture = sized(&flat(size, 2.), vec![cube([0.; 3], [1.; 3], RED)], 256, 128);
        assert_eq!(picture.covered(), side * side);
    }
}

#[test]
fn a_perspective_box_shrinks_with_its_distance() {
    let scene = deep(90., [0.; 3], [0., 0., -1.]);
    for (distance, side) in [(2., 32.), (4., 16.), (8., 8.)] {
        let picture = draw(&scene, vec![cube([0., 0., -distance - 1.], [2.; 3], RED)]);
        near(picture.covered(), side * side, side * 0.1);
    }
}

#[test]
fn the_nearer_of_two_boxes_wins_in_either_order() {
    let boxes = [cube([0.5, 0., 2.], [1.; 3], GREEN), cube([0., 0., -2.], [2., 2., 1.], RED)];
    for order in [[0, 1], [1, 0]] {
        let picture = draw(&flat(4., 1.), order.map(|i| boxes[i].clone()).into());
        assert_eq!(picture.at(40, 32), [0, 255, 0, 255]);
        assert_eq!(picture.at(20, 32), [255, 0, 0, 255]);
        assert_eq!(picture.at(40, 18), [255, 0, 0, 255]);
    }
}

#[test]
fn crossing_triangles_are_sorted_per_sample() {
    let sloped = |z: f32, color| triangle([[-2., -2., -z], [2., -2., z], [0., 2., 0.]], [color; 3], 0);
    let picture = draw(&flat(4., 1.), vec![sloped(1., RED), sloped(-1., GREEN)]);
    assert_eq!(picture.at(20, 50), [0, 255, 0, 255]);
    assert_eq!(picture.at(44, 50), [255, 0, 0, 255]);
}

#[test]
fn a_plane_through_the_camera_is_cut_at_the_near_plane() {
    let scene = deep(60., [0., 1., 0.], [0., 1., -5.]);
    let floor = solid(shape(Primitive::Plane), at([0.; 3], [200., 1., 200.], [0.; 3]), GREEN, 0);
    let picture = draw(&scene, vec![floor]);
    for x in (0..64).step_by(7) {
        assert_eq!(picture.at(x, 63), [0, 255, 0, 255]);
        assert_eq!(picture.at(x, 36), [0, 255, 0, 255]);
        assert_eq!(picture.at(x, 28), CLEAR);
    }
    assert_eq!(draw(&scene, vec![cube([0., 1., 5.], [1.; 3], RED)]).covered(), 0.);
}

#[test]
fn nothing_is_drawn_before_the_near_plane() {
    let scene = deep(90., [0.; 3], [0., 0., -5.]);
    let share = |a: f32, b: f32| {
        let (first, last) = ([-0.3, -0.3, -a], [0.3, 0.3, -b]);
        let halves = [[first, [0.3, -0.3, -a], last], [first, last, [-0.3, 0.3, -b]]];
        draw(&scene, halves.map(|half| triangle(half, [RED; 3], 0)).into()).covered() / 4096.
    };
    assert_eq!(share(0.09, 0.09), 0.);
    assert_eq!(share(0.11, 0.11), 1.);
    near(share(0., 0.2), 0.5, 0.02);
}

#[test]
fn nothing_is_drawn_behind_the_far_plane() {
    let covered = |z| draw(&flat(4., 1.), vec![cube([0., 0., z], [1.; 3], RED)]).covered();
    assert!(covered(-129.) > 0.);
    assert_eq!(covered(-131.), 0.);
}

fn lamp(kind: LightKind) -> (Lamp, V) {
    (Lamp { kind, color: WHITE, intensity: 1. }, [0.; 3])
}

fn sun(direction: V) -> (Lamp, V) {
    lamp(LightKind::Sun { direction, shadows: true })
}

fn ambient(intensity: f32) -> (Lamp, V) {
    (Lamp { intensity, ..lamp(LightKind::Ambient).0 }, [0.; 3])
}

fn bulb(position: V, range: f32) -> (Lamp, V) {
    (lamp(LightKind::Point { range }).0, position)
}

fn lit(mut scene: Scene, lamps: &[(Lamp, V)]) -> Scene {
    illuminate(&mut scene.view.light, lamps.iter().copied(), false);
    scene
}

#[test]
fn back_faces_are_culled_unless_the_material_is_double_sided() {
    let back = triangle([[-1., -1., 0.], [0., 1., 0.], [1., -1., 0.]], [RED; 3], 1);
    assert_eq!(draw(&flat(4., 1.), vec![back.clone()]).covered(), 0.);
    let open = Instance { surface: Surface { culls: false, flips_back: true, ..Surface::new(1, 128, 0) }, ..back };
    let picture = draw(&lit(flat(4., 1.), &[sun([0., 0., -1.])]), vec![open]);
    near(picture.covered(), 512., 8.);
    assert_eq!(picture.at(32, 32), [0, 0, 0, 255]);
}

fn brightness(lamps: &[(Lamp, V)], kind: u8, fog: Option<[f32; 2]>, eye: V) -> Pixel {
    let camera = Camera { ortho_size: Some(4.), ..Camera::default() };
    let mut scene = lit(seen(camera, eye, [0.; 3], 1.), lamps);
    (scene.view.light.fog, scene.view.light.fog_color) = (fog, [0., 0., 1.]);
    let side = solid(shape(Primitive::Box), at([0.; 3], [2.; 3], [0.; 3]), WHITE, kind);
    draw(&scene, vec![side]).at(32, 32)
}

const FRONT: V = [0., 0., 10.];

#[test]
fn the_sun_lights_the_side_it_shines_on() {
    let color = |direction| brightness(&[sun(direction)], 1, None, FRONT);
    assert_eq!(color([0., 0., -1.]), [255; 4]);
    assert_eq!(color([0., 0., 1.]), [0, 0, 0, 255]);
    assert_eq!(color([0.6, 0., -0.8])[0], 204);
    let orange = (Lamp { color: 0xff00_80ff, ..sun([0., 0., -1.]).0 }, [0.; 3]);
    assert_eq!(brightness(&[orange], 1, None, FRONT), [255, 128, 0, 255]);
}

#[test]
fn ambient_light_is_weaker_on_sides_than_on_top() {
    assert_eq!(brightness(&[ambient(0.5)], 1, None, FRONT)[0], 102);
    assert_eq!(brightness(&[ambient(0.5)], 1, None, [0., 10., 0.001])[0], 128);
}

#[test]
fn a_point_light_fades_with_the_square_of_its_remaining_range() {
    let color = |z, range| brightness(&[bulb([0., 0., z], range)], 1, None, FRONT)[0];
    near(color(3., 4.), 64, 1.);
    assert_eq!(color(3., 2.), 0);
    assert_eq!(color(-3., 8.), 0);
}

#[test]
fn only_four_point_lights_count() {
    let bulbs = [(Lamp { intensity: 0.1, ..bulb([0.; 3], 100.).0 }, [0., 0., 11.]); 6];
    assert_eq!(lit(Scene::default(), &bulbs).view.light.points.len(), 4);
    let four = brightness(&bulbs[..4], 1, None, FRONT);
    assert_eq!(brightness(&bulbs, 1, None, FRONT), four);
    assert!(brightness(&bulbs[..3], 1, None, FRONT)[0] < four[0]);
}

#[test]
fn a_picture_drawn_again_with_the_same_buffers_is_the_same() {
    let lamps = [sun([-0.4, -1., -0.5]), ambient(0.4), bulb([2., 2., 2.], 8.)];
    let mut scene = lit(deep(60., [1., 2., 5.], [0.; 3]), &lamps);
    scene.view.background = 0xff40_2010;
    let mut instances: Vec<_> =
        (0..3).map(|kind| solid(ball(), at([f32::from(kind) - 1., 0., 0.], [1.5; 3], [0.; 3]), RED, kind)).collect();
    instances.push(solid(shape(Primitive::Plane), at([0., -1., 0.], [200., 1., 200.], [0.; 3]), GREEN, 1));
    for fog in [None, Some([3., 9.])] {
        scene.view.light.fog = fog;
        let fresh = draw(&scene, instances.clone());
        let mut used = Renderer::default();
        let other = Scene { instances: vec![cube([0.; 3], [3.; 3], WHITE)], ..flat(4., 1.) };
        render(&mut used, &other, 64, 64);
        let again = render(&mut used, &Scene { instances: instances.clone(), ..scene.clone() }, 64, 64);
        assert!(again.pixels == fresh.pixels);
    }
}

#[test]
fn a_rough_metal_reflects_by_the_formula_of_the_metal_shader() {
    let scene = lit(flat(4., 1.), &[sun([0., 0., -1.]), ambient(0.2)]);
    let metal = Instance { surface: Surface::new(2, 204, 255), ..cube([0.; 3], [2.; 3], 0xff00_0080) };
    let shine = 3f32.exp2();
    let expected = 128. / 255. * ((shine + 8.) / 25. + 0.2 * 0.5);
    near(draw(&scene, vec![metal]).at(32, 32)[0], expected * 255., 2.);
}

#[test]
fn fog_reaches_its_color_at_the_far_distance() {
    let color = |fog| brightness(&[], 0, Some(fog), FRONT);
    assert_eq!(color([20., 30.]), [255; 4]);
    near(color([4., 14.])[0], 128, 1.);
    assert_eq!(color([4., 14.])[2], 255);
    assert_eq!(color([2., 8.]), [0, 0, 255, 255]);
}

#[test]
fn a_background_with_alpha_is_premultiplied_and_edges_are_smooth() {
    let mut scene = flat(4., 1.);
    scene.view.background = 0x8000_00ff;
    let picture = draw(&scene, vec![cube([0.03, 0., 0.], [2.; 3], GREEN)]);
    assert_eq!(picture.at(0, 0), [128, 0, 0, 128]);
    assert_eq!(picture.at(32, 32), [0, 255, 0, 255]);
    assert_eq!(picture.at(16, 32), [64, 128, 0, 192]);
}

#[test]
fn degenerate_huge_and_invalid_triangles_are_safe() {
    let scene = deep(60., [0., 0., 5.], [0.; 3]);
    let broken = [
        [[0.; 3]; 3],
        [[-1., 0., 0.], [0.; 3], [1., 0., 0.]],
        [[f32::NAN, 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        [[0., f32::INFINITY, 0.], [-1., 0., 0.], [1., 0., 0.]],
    ];
    let mut instances: Vec<_> = broken.map(|corners| triangle(corners, [RED; 3], 0)).into();
    instances.push(cube([f32::NAN, 0., 0.], [1.; 3], RED));
    assert_eq!(draw(&scene, instances).covered(), 0.);
    let vertices = triangle([[-1., -1., 0.], [1., -1., 0.], [0., 1., 0.]], [RED; 3], 0).mesh.vertices().to_vec();
    assert!(Mesh::new(vertices, vec![0, 1, 9, 0, 1]).is_err());
    let wide = |reach: f32, back: f32| [[-reach, -reach, 0.], [reach, -reach, 0.], [0., reach, back]];
    for reach in [1e2, 1e5, 1e8] {
        assert_eq!(draw(&scene, vec![triangle(wide(reach, 0.), [RED; 3], 0)]).covered(), 4096., "{reach}");
    }
    let mut foggy = lit(scene, &[sun([0., 0., -1.]), bulb([0., 0., 1.], 8.)]);
    foggy.view.light.fog = Some([1., 1.]);
    for kind in 0..3 {
        for reach in [1e18, 1e30, 1e37] {
            draw(&foggy, vec![triangle(wide(reach, -reach), [RED; 3], kind)]);
        }
    }
}

#[test]
fn neighbouring_triangles_neither_overlap_nor_leave_a_gap() {
    let scene = deep(70., [1., 3., 4.], [0.; 3]);
    let grid = shape(Primitive::CardGrid { cells: 16 });
    let vertices = grid.vertices().iter().map(|vertex| Vertex { color: WHITE, ..*vertex }).collect();
    let grid = Mesh::new(vertices, grid.indices().to_vec()).unwrap();
    let mut random = Random(11);
    for _ in 0..8 {
        let turn = [random.signed(20.) - 20., random.signed(20.), random.signed(90.)];
        let sheet = solid(grid.clone(), at([0., 0., 1.], [60., 60., 1.], turn), WHITE, 0);
        let picture = sized(&scene, vec![sheet], 160, 160);
        for (y, x) in (40..120).flat_map(|y| (40..120).map(move |x| (y, x))) {
            assert_eq!(picture.at(x, y)[3], 255, "a gap at {x}, {y}");
        }
    }
}

#[test]
fn small_and_large_pictures_agree_on_every_lane() {
    let scene = deep(60., [1., 2., 5.], [0.; 3]);
    let picture = |side| sized(&scene, vec![solid(ball(), at([0.; 3], [3.; 3], [0.; 3]), RED, 1)], side, side);
    let first = picture(400);
    assert!(first.pixels == picture(400).pixels);
    near(first.covered() / 160_000., picture(100).covered() / 10_000., 0.001);
}

#[test]
fn bars_in_front_change_no_color_between_them() {
    let (width, height) = (97, 48);
    let mut random = Random(23);
    let facets: Vec<_> = (0..36)
        .map(|_| {
            let position = [random.signed(3.), random.signed(1.5), random.signed(2.)];
            let normal = math::unit([random.signed(1.), random.signed(1.), 1.]);
            let color = (random.next() * 16_777_215.) as u32 | ((random.next() * 255.) as u32) << 24;
            Vertex { position, normal, color, uv: [0.; 2] }
        })
        .collect();
    let facets = Mesh::new(facets, (0..36).collect()).unwrap();
    let camera = Camera { fov: 45., position: [0., 1., 6.], ..Camera::default() };
    let projection = camera.project([width as f32, height as f32]);
    let light = [
        (Lamp { color: 0xffb3_e6ff, ..sun([-0.5, -1., -0.6]).0 }, [0.; 3]),
        ambient(0.3),
        (Lamp { color: 0xffff_994d, ..bulb([0.; 3], 6.).0 }, [1., 1., 3.]),
    ];
    for (i, (kind, fog, shadows, cloudy)) in [
        (0, 0., false, false),
        (0, 9., false, false),
        (1, 0., false, false),
        (1, 9., true, false),
        (2, 0., true, false),
        (2, 9., false, false),
        (0, 0., false, true),
        (1, 0., false, true),
        (1, 9., true, true),
        (2, 0., true, true),
        (2, 9., false, true),
    ]
    .into_iter()
    .enumerate()
    {
        let mut scene = lit(seen(camera, camera.position, camera.target, width as f32 / height as f32), &light);
        let view = &mut scene.view.light;
        if i % 3 == 2 {
            assert!(view.consider_contact([0.1, -1., -0.5], [1.1, 1., 0.5], [0.; 3]));
        }
        view.fog_color = [0.6, 0.7, 0.8];
        view.fog = (fog > 0.).then_some([3., fog]);
        view.projection = shadows.then(|| projection.shadow(view.towards_sun.map(|x| -x), None));
        if cloudy {
            (view.mist, view.clouds) = (0.8, Some(Clouds::new([0.6, 2., 0.3, 0.9], [0.; 2])));
        }
        let both = Surface { culls: false, flips_back: true, ..Surface::new(kind, 128, 0) };
        let shown = vec![
            solid(ball(), at([-1., 0., 0.], [2.; 3], [0.; 3]), WHITE, kind),
            Instance { mesh: facets.clone(), transform: IDENTITY, color: WHITE, surface: both },
        ];
        for ascii in [false, true] {
            scene.view.ascii = ascii;
            let clear = [0, 0, 0, if ascii { 255 } else { 0 }];
            let whole = sized(&scene, shown.clone(), width, height);
            if cloudy {
                let (mut open, mut dry) = (scene.clone(), scene.clone());
                (open.view.light.clouds, dry.view.light.mist) = (None, 0.);
                assert!(kind == 0 || sized(&open, shown.clone(), width, height).pixels != whole.pixels);
                assert!(sized(&dry, shown.clone(), width, height).pixels != whole.pixels);
            }
            for _ in 0..3 {
                let bars: Vec<_> = (0..14)
                    .map(|_| {
                        let position = [random.signed(0.5), 1., 5.];
                        let scale = [0.002 + random.next() * 0.02, 2., 0.01];
                        let transform = at(position, scale, [0., 0., random.signed(4.)]);
                        let surface = Surface { casts: false, ..Surface::new(0, 128, 0) };
                        Instance { mesh: shape(Primitive::Box), transform, color: RED, surface }
                    })
                    .collect();
                let alone = sized(&scene, bars.clone(), width, height);
                let fenced = sized(&scene, [shown.clone(), bars].concat(), width, height);
                let open = || (0..width * height).filter(|&i| alone.pixels[i] == clear);
                assert!(open().filter(|&i| whole.pixels[i] != clear).count() > 500);
                let changed = open().filter(|&i| fenced.pixels[i] != whole.pixels[i]).count();
                assert_eq!(changed, 0, "{kind} {fog} {shadows} {ascii} {cloudy}");
            }
        }
    }
}

#[test]
fn sun_and_fog_stop_at_their_limits() {
    let dim = [ambient(0.5)];
    for kind in [1, 2] {
        let behind = brightness(&[ambient(0.5), sun([0., 0., 1.])], kind, None, FRONT);
        assert_eq!(behind, brightness(&dim, kind, None, FRONT));
    }
    assert_eq!(brightness(&dim, 1, Some([20., 30.]), FRONT), brightness(&dim, 1, None, FRONT));
}

#[test]
fn a_metal_in_the_shadow_reflects_no_sun() {
    let camera = Camera { ortho_size: Some(4.), position: [6., 8., 0.], ..Camera::default() };
    let direction = [0.6, -0.8, 0.];
    let mut scene = lit(seen(camera, camera.position, camera.target, 1.), &[sun(direction)]);
    scene.view.light.projection = Some(camera.project([64.; 2]).shadow(direction, None));
    let floor = Instance { surface: Surface::new(2, 204, 255), ..cube([0., -1., 0.], [8., 2., 8.], WHITE) };
    let reflected = |z| {
        let blocker = cube([-1.5, 2., z], [1., 0.1, 1.], RED);
        draw(&scene, vec![floor.clone(), blocker]).at(32, 32)[0]
    };
    assert_eq!(reflected(0.), 0);
    assert!(reflected(3.) > 100);
}

#[test]
fn colors_are_read_at_the_pixel_centers() {
    let corners = [[-2., -2., 0.], [6., -2., 0.], [-2., 6., 0.]];
    let picture = draw(&flat(4., 1.), vec![triangle(corners, [0xff00_0000, RED, GREEN], 0)]);
    for y in 0..64 {
        for x in 0..64 {
            let [red, green, ..] = picture.at(x, y);
            near(red, (x as f64 + 0.5) / 128. * 255., 0.51);
            near(green, (63.5 - y as f64) / 128. * 255., 0.51);
        }
    }
}

#[test]
fn one_renderer_follows_every_new_size_and_background() {
    let mut renderer = Renderer::default();
    for (width, height, background, clear) in [
        (64, 40, 0xff00_00ff, [255, 0, 0, 255]),
        (64, 40, 0, CLEAR),
        (37, 90, 0x8000_00ff, [128, 0, 0, 128]),
        (90, 37, 0x8000_00ff, [128, 0, 0, 128]),
        (400, 330, 0xff00_ff00, [0, 255, 0, 255]),
        (400, 330, 0xffff_ffff, [255; 4]),
    ] {
        let mut scene = flat(4., width as f32 / height as f32);
        scene.view.background = background;
        scene.instances = vec![solid(shape(Primitive::Box), at([0.; 3], [1.; 3], [20., 30., 0.]), RED, 0)];
        let picture = render(&mut renderer, &scene, width, height);
        assert!(picture.pixels == render(&mut Renderer::default(), &scene, width, height).pixels);
        for (x, y) in [(0, 0), (width - 1, 0), (0, height - 1), (width - 1, height - 1), (0, height / 2)] {
            assert_eq!(picture.at(x, y), clear);
        }
    }
}

fn cast(origin: [f64; 3], direction: [f64; 3], corners: [V; 3]) -> Option<f64> {
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross =
        |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let [p, q, r] = corners.map(|corner| corner.map(f64::from));
    let (e, f) = (sub(q, p), sub(r, p));
    let side = cross(direction, f);
    let scale = dot(e, side);
    if scale <= 1e-12 {
        return None;
    }
    let from = sub(origin, p);
    let turn = cross(from, e);
    let (u, v, distance) = (dot(from, side) / scale, dot(direction, turn) / scale, dot(f, turn) / scale);
    (u >= 0. && v >= 0. && u + v <= 1. && (0. ..=1.).contains(&distance)).then_some(distance)
}

#[test]
fn random_triangles_match_a_ray_caster() {
    let (side, eye) = (48, [0., 0., 4.]);
    let camera = Camera { fov: 60., position: eye, ..Camera::default() };
    let (scene, projection) = (deep(60., eye, [0.; 3]), camera.project([1.; 2]));
    let mut random = Random(7);
    let (mut differing, mut solid) = (0, 0);
    for _ in 0..12 {
        let triangles: Vec<_> = (0..20)
            .map(|_| {
                let corners: [V; 3] =
                    std::array::from_fn(|_| [random.signed(3.), random.signed(3.), random.signed(4.)]);
                (corners, 0xff00_0000 | (random.next() * 16_777_215.) as u32)
            })
            .collect();
        let shapes = triangles.iter().map(|&(corners, color)| triangle(corners, [color; 3], 0)).collect();
        let picture = sized(&scene, shapes, side, side);
        for y in 0..side {
            for x in 0..side {
                let mut sum = [0i32; 4];
                for (dx, dy) in [(0.375, 0.125), (0.875, 0.375), (0.125, 0.625), (0.625, 0.875)] {
                    let point = [x as f64 + dx, y as f64 + dy];
                    let (start, ahead) = projection.ray(point, [side as f64; 2]).unwrap();
                    let ray = ahead.map(|v| f64::from(v) * 144.);
                    let hits = triangles
                        .iter()
                        .filter_map(|&(corners, color)| Some((cast(start.map(f64::from), ray, corners)?, color)));
                    if let Some((_, color)) = hits.min_by(|a, b| a.0.total_cmp(&b.0)) {
                        for (sum, channel) in sum.iter_mut().zip(color.to_le_bytes()) {
                            *sum += i32::from(channel);
                        }
                    }
                }
                solid += usize::from(sum[3] > 0);
                let pixel = picture.at(x, y);
                differing += usize::from((0..4).any(|i| (i32::from(pixel[i]) * 4 - sum[i]).abs() > 8));
            }
        }
    }
    assert!(solid > 12_000, "{solid}");
    assert!((differing as f64) < solid as f64 * 0.01, "{differing} {solid}");
}
