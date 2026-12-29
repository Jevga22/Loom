use loom_ascii_3d::{Analyzer, Cell, Config, Frame, Glyphs, oklab};

const STANDARD: u8 = 0;
const WATER: u8 = 1;
const GRASS: u8 = 2;
const GLOW: u8 = 3;
const PLAIN: u8 = 4;
const HERO: u8 = 5;
const HERO_DETAIL: u8 = 6;
const STANDARD_DETAIL: u8 = 7;

struct Scene {
    size: [usize; 2],
    grid: [usize; 2],
    pixels: Vec<u8>,
    depth: Vec<f32>,
    info: Vec<[u8; 4]>,
    sets: Vec<[f32; 4]>,
    tints: Vec<[f32; 4]>,
    fine: Vec<[f32; 4]>,
    time: f32,
    config: Config<'static>,
}

impl Scene {
    fn new(style: u8, gray: u8, cols: usize, rows: usize) -> Self {
        let size = [cols * 6, rows * 8];
        let count = size[0] * size[1];
        Self {
            size,
            grid: [cols, rows],
            pixels: [gray, gray, gray, 255].repeat(count),
            depth: vec![0.5; count],
            info: vec![[128, style, 0, 128]; count],
            sets: vec![[1., 0., 0., 1.]],
            tints: vec![[0.; 4]],
            fine: Vec::new(),
            time: 0.,
            config: Config::default(),
        }
    }

    fn cell(style: u8) -> Self {
        Self::new(style, 128, 1, 1)
    }

    fn frame(&self) -> Frame<'_> {
        Frame {
            width: self.size[0],
            height: self.size[1],
            cols: self.grid[0],
            rows: self.grid[1],
            pixels: &self.pixels,
            info: &self.info,
            depth: &self.depth,
            sets: &self.sets,
            tints: &self.tints,
            fine_rects: &self.fine,
            fine_level: if self.fine.is_empty() { 1 } else { 2 },
            time: self.time,
            config: self.config.clone(),
            ..Frame::default()
        }
    }

    fn cells(&self) -> Vec<Cell> {
        let mut cells = vec![Cell::default(); self.grid[0] * self.grid[1]];
        Analyzer::default().analyze_cells(&self.frame(), Glyphs::default(), &mut cells).expect("cells");
        cells
    }

    fn first(&self) -> Cell {
        self.cells()[0]
    }

    fn refined(&self, parent: &[Cell]) -> Vec<u8> {
        let mut analyzer = Analyzer::default();
        let detail = analyzer.refine(&self.frame(), Glyphs::default(), parent).expect("detail");
        detail.iter().map(|cell| cell.glyph).collect()
    }

    fn restyle(&mut self, style: u8) {
        self.info.iter_mut().for_each(|info| info[1] = style);
    }

    fn split_depth(&mut self) {
        self.depth.iter_mut().enumerate().filter(|(i, _)| i % 6 >= 3).for_each(|(_, depth)| *depth = 1.);
    }
}

#[test]
fn oklab_takes_display_and_linear_colors() {
    for (value, expected) in oklab([1., 0., 0.], false).into_iter().zip([0.627955, 0.224863, 0.125846]) {
        assert!((value - expected).abs() < 1e-5, "{value} {expected}");
    }
    assert!((oklab([0.125; 3], true)[0] - 0.5).abs() < 1e-5);
}

#[test]
fn every_gray_takes_the_tint_of_its_lightness() {
    for gray in (10..=255).filter(|gray| !(60..=190).contains(gray)) {
        let mut scene = Scene::new(STANDARD, gray, 1, 1);
        scene.config.hue_shift = 1.;
        let [red, _, blue] = scene.first().ink;
        assert_eq!(red > blue, gray > 190, "{gray} {red} {blue}");
    }
}

#[test]
fn light_paper_dark_paper_and_the_exposure_of_a_node() {
    let mut scene = Scene::cell(STANDARD);
    assert_eq!(scene.first(), Cell { ink: [180; 3], glyph: 6, paper: [49; 3], mode: 0 });
    scene.sets.push([0.5, 0., 0., 1.]);
    scene.info.iter_mut().for_each(|info| info[2] = 1);
    assert_eq!(scene.first().glyph, 3);
    let mut scene = Scene::new(STANDARD, 255, 1, 1);
    scene.sets[0][1] = 1.;
    assert_eq!((scene.first().ink, scene.first().paper), ([141; 3], [237; 3]));
}

#[test]
fn one_texel_gives_the_cell_of_a_full_grid() {
    let full = Scene::cell(STANDARD);
    let mut tiny = Scene::cell(STANDARD);
    tiny.size = [1, 1];
    tiny.pixels.truncate(4);
    tiny.depth.truncate(1);
    tiny.info.truncate(1);
    assert_eq!(tiny.first(), full.first());
    tiny.pixels.pop();
    let refused = Analyzer::default().analyze_cells(&tiny.frame(), Glyphs::default(), &mut [Cell::default()]);
    assert!(refused.is_err());
}

#[test]
fn a_silhouette_survives_suppressed_edges_but_plain_keeps_the_picture() {
    let edge = Glyphs::default().ramp;
    let mut scene = Scene::cell(STANDARD);
    scene.split_depth();
    scene.sets[0][2] = 1.;
    assert_eq!(scene.first().glyph, edge);
    scene.config.edges = false;
    scene.config.outline = 1.;
    scene.config.outline_color = Some(0xff000000);
    let outlined = scene.first();
    assert_eq!((outlined.glyph, outlined.ink), (edge, [0; 3]));
    scene.restyle(PLAIN);
    assert_eq!(scene.first().mode, 2);
    scene.config.outline = 0.;
    scene.depth.clear();
    assert_eq!(scene.first().mode, 2);
}

#[test]
fn facing_and_light_edges_respect_the_surface_and_its_flags() {
    let glyphs = Glyphs::default();
    let mut facing = Scene::cell(WATER);
    facing.info[24..].iter_mut().for_each(|info| info[3] = 255);
    assert_eq!(facing.first().glyph, glyphs.ramp + 2);
    facing.sets[0][2] = 1.;
    assert_eq!(facing.first().glyph, glyphs.water_start() + 4);
    for (reflected, direction) in [(false, 1), (true, 3)] {
        let mut diagonal = Scene::cell(STANDARD);
        for (i, info) in diagonal.info.iter_mut().enumerate() {
            let y = if reflected { 7 - i / 6 } else { i / 6 };
            info[3] = if i % 6 + y >= 6 { 255 } else { 0 };
        }
        assert_eq!(diagonal.first().glyph, glyphs.ramp + direction);
    }
    let mut light = Scene::new(STANDARD, 0, 1, 1);
    for (i, pixel) in light.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if i % 6 >= 3 {
            *pixel = [255; 4];
        }
    }
    assert_eq!(light.first().glyph, glyphs.ramp);
    light.restyle(GRASS);
    assert_eq!(light.first().glyph, glyphs.grass_start() + 3);
}

#[test]
fn moving_water_and_quiet_grass_take_letters_of_their_own() {
    let glyphs = Glyphs::default();
    let mut water = Scene::cell(WATER);
    water.time = std::f32::consts::PI / 3.8;
    assert_eq!(water.first().glyph, glyphs.water_start() + 5);
    water.config.animate = false;
    assert_eq!(water.first().glyph, glyphs.water_start() + 4);
    let mut grass = Scene::cell(GRASS);
    grass.config.quiet = 1.;
    assert!((glyphs.quiet_start() + 1..=glyphs.quiet_start() + 2).contains(&grass.first().glyph));
    grass.config.quiet = 0.;
    assert_eq!(grass.first().glyph, glyphs.grass_start() + 3);
}

#[test]
fn stars_and_the_horizon_ignore_fog_and_tints() {
    let glyphs = Glyphs::default();
    let mut scene = Scene::new(STANDARD, 128, 1, 2);
    scene.info.iter_mut().for_each(|info| info[0] = 255);
    scene.tints = vec![[0., 0., 0., 1.]];
    scene.config.stars = 0.25;
    scene.config.background = Some(0xff0000ff);
    scene.config.horizon = Some(0xffff0000);
    scene.config.fog = Some([0., 1.]);
    let sky = scene.cells();
    assert_eq!([sky[0].paper, sky[1].paper], [[255, 0, 0], [0, 0, 255]]);
    assert!((glyphs.star_start()..glyphs.quiet_start()).contains(&sky[0].glyph));
    assert!(sky[0].ink[0] > 178);
    scene.config.stars = 0.;
    assert_eq!(scene.first().glyph, 0);
}

#[test]
fn fog_comes_first_then_the_tint_then_the_palette() {
    let mut scene = Scene::cell(STANDARD);
    scene.config.fog = Some([0., 8.]);
    scene.config.fog_color = Some(0xffff0000);
    assert_eq!(scene.first().paper, [0, 0, 97]);
    let [l, a, b] = oklab([1., 0., 0.], false);
    scene.tints = vec![[l, a, b, 1.]];
    assert_eq!(scene.first().ink, [255, 0, 0]);
    scene.config.palette = &[0xff00ff00];
    let [red, green, _] = scene.first().ink;
    assert!(green > 204 && red < 26, "{red} {green}");
}

#[test]
fn distance_fades_cells_and_ground_dimming_touches_only_grass() {
    let mut scene = Scene::cell(STANDARD);
    scene.config.aerial = 1.;
    scene.config.aerial_range = Some([0., 8.]);
    assert_eq!(scene.first().glyph, 3);
    scene.config.aerial_range = Some([9., 20.]);
    scene.config.ground_dim = 1.;
    let near = scene.first();
    assert_eq!(near.glyph, 6);
    scene.restyle(GRASS);
    let grass = scene.first();
    assert_eq!(grass.glyph, Glyphs::default().grass_start() + 1);
    assert!(grass.paper[1] < near.paper[1]);
}

#[test]
fn glow_reaches_the_neighbour_and_leaves_its_own_surface() {
    let mut scene = Scene::new(STANDARD, 0, 2, 1);
    scene.config.edges = false;
    for i in (0..scene.info.len()).filter(|i| i % 12 >= 6) {
        scene.info[i][1] = GLOW;
        scene.pixels[i * 4] = 255;
    }
    let lit = scene.cells();
    assert!(lit[0].paper[0] > 0);
    assert_eq!(lit[1].glyph, Glyphs::default().ramp - 1);
    scene.config.glow = 0.;
    assert_eq!(scene.first().paper, [0; 3]);
}

#[test]
fn a_hero_needs_a_quarter_and_a_divided_cell_needs_half_of_the_samples() {
    let mut scene = Scene::cell(STANDARD);
    scene.config.focus = 1.;
    scene.fine = vec![[0., 0., 1., 1.]];
    scene.info[..11].iter_mut().for_each(|info| info[1] = HERO_DETAIL);
    assert_eq!(scene.first().glyph, 6);
    scene.info[11][1] = HERO_DETAIL;
    assert_eq!(scene.first().glyph, 8);
    scene.info[12..23].iter_mut().for_each(|info| info[1] = STANDARD_DETAIL);
    assert_eq!(scene.first().mode, 0);
    scene.info[23][1] = STANDARD_DETAIL;
    assert_eq!(scene.first().mode, 1);
    scene.fine.clear();
    assert_eq!(scene.first().mode, 0);
}

#[test]
fn fine_cells_are_packed_by_parent_and_then_by_row() {
    let mut scene = Scene::new(STANDARD_DETAIL, 128, 3, 1);
    scene.config.edges = false;
    scene.fine = vec![[2., 0., 3., 1.], [0., 0., 1., 1.]];
    for (i, pixel) in scene.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % 18, i / 18);
        let tile = y / 4 * 2 + x % 6 / 3;
        pixel[..3].fill([0, 64, 128, 255][if x >= 12 { 3 - tile } else { tile }]);
    }
    let parent = scene.cells();
    assert_eq!([parent[0].mode, parent[1].mode, parent[2].mode], [1, 0, 1]);
    assert_eq!(scene.refined(&parent), [0, 3, 6, 9, 9, 6, 3, 0]);
}

#[test]
fn a_fine_silhouette_needs_only_one_vote() {
    let mut scene = Scene::cell(STANDARD_DETAIL);
    scene.config.edge_threshold = 1.;
    scene.fine = vec![[0., 0., 1., 1.]];
    scene.split_depth();
    let parent = scene.cells();
    assert_eq!(parent[0].glyph, 6);
    assert_eq!(scene.refined(&parent), [Glyphs::default().ramp; 4]);
}

#[test]
fn cells_at_the_farthest_depth_keep_their_style() {
    let cell = |style: u8, change: &dyn Fn(&mut Scene)| {
        let mut scene = Scene::cell(style);
        scene.depth.fill(1.);
        scene.info.iter_mut().for_each(|info| info[0] = 255);
        change(&mut scene);
        scene.first()
    };
    let plain = cell(STANDARD, &|_| {});
    assert_eq!(cell(GRASS, &|_| {}).ink, plain.ink);
    assert!(cell(GRASS, &|scene| scene.config.ground_dim = 1.).ink[1] < plain.ink[1]);
    assert_eq!(cell(HERO, &|scene| scene.config.focus = 1.).ink, plain.ink);
    let divided = |style| cell(style, &|scene| scene.fine = vec![[0., 0., 1., 1.]]).mode;
    assert_eq!((divided(STANDARD_DETAIL), divided(STANDARD)), (1, 0));
}
