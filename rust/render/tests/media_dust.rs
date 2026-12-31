use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    controls::{
        Point,
        actions::Tap,
        batch::{Input, TimedInput},
    },
    display::{Effect, Scene, Shell, Step},
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::Trust,
    page::{Page, Surface},
};

struct Blank;

impl AccessHost for Blank {}
impl TextHost for Blank {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn compiled(source: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap()
}

fn drawn<T>(view: &str, look: impl FnOnce(&Scene) -> T) -> T {
    let bytes = compiled(&format!("ZStack {{ {view} }}.frame(width: 200, height: 200)"));
    let surface = Surface { viewport: Size { width: 200., height: 200. }, ..Surface::default() };
    let page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut Blank).unwrap();
    look(page.snapshot().unwrap().display.drawing().unwrap())
}

fn dust(scene: &Scene) -> (usize, Vec<[f64; 4]>) {
    let place = scene.commands.iter().position(|command| matches!(command.step, Step::Dust { .. })).unwrap();
    let clips = scene.commands[..place].iter().filter_map(|command| match command.step {
        Step::Group { effect: Effect::Clip(shell), end } if end as usize > place => Some(shell.radii),
        _ => None,
    });
    (place, clips.collect())
}

const DUST: &str = r#".particles(style: "spoiler", revealed: false)"#;

#[test]
fn dust_stays_in_the_round_corners_of_the_view_that_clips() {
    let view = |clip: &str, content: &str| {
        format!("ZStack {{ {content} }}.frame(width: 100, height: 60).cornerRadius(16){clip}{DUST}")
    };
    for content in ["", "Rect().frame(width: 20, height: 20)"] {
        assert_eq!(drawn(&view(".clip()", content), dust).1, [[16.; 4]], "{content}");
        assert!(drawn(&view("", content), dust).1.is_empty(), "{content}");
    }
    let child = "Rect().frame(width: 20, height: 20)";
    for look in [r##".fill("#446688").shadow(6)"##, r#".glass(radius: 8, look: "baked")"#] {
        assert_eq!(drawn(&view(&format!("{look}.clip()"), child), dust).1, [[16.; 4]], "{look}");
    }
    let path = format!(r#"Path("M0 0H100V60H0Z").frame(width: 100, height: 60).cornerRadius(16).clip(){DUST}"#);
    assert_eq!(drawn(&path, dust).1, [[16.; 4]]);
}

#[test]
fn dust_lies_over_the_picture_and_under_the_children() {
    let picture = format!(r#"Image("photo").frame(width: 100, height: 60){DUST}"#);
    drawn(&picture, |scene| {
        let content = scene.commands.iter().position(|command| matches!(command.step, Step::Content(_))).unwrap();
        assert!(content < dust(scene).0);
    });
    let parent = format!(r##"ZStack {{ Rect().fill("#ff0000").frame(width: 20, height: 20) }}.frame(width: 100, height: 60){DUST}"##);
    drawn(&parent, |scene| {
        let child = scene.commands.iter().rposition(|command| matches!(command.step, Step::Fill { .. })).unwrap();
        assert!(dust(scene).0 < child);
    });
}

const LEAF: Size = Size { width: 120., height: 80. };

fn leaf(now: f64, inactive: bool) -> Surface {
    Surface { viewport: LEAF, now, inactive, renders_frames: true, ..Surface::default() }
}

fn emitting(page: &Page<'_>) -> Option<(u64, u32)> {
    let snapshot = page.snapshot().unwrap();
    let scene = snapshot.display.drawing()?;
    snapshot.session.instances().iter().enumerate().find_map(|(at, item)| {
        let element = snapshot.layout.element(at)?;
        (snapshot.layout.draws_particles(element) && scene.has_particles(snapshot.layout, element)).then_some((item.identity.0, element))
    })
}

#[test]
fn media_dust_survives_a_style_update_and_leaves_in_a_third_of_a_second() {
    let bytes = compiled(r##"
state shown = false
Rect().fill("#446688").frame(width: 120, height: 80).cornerRadius(12).clip()
    .particles(style: "spoiler", revealed: shown)
    .onTap { shown = true }
"##);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], leaf(0., false), &mut Blank).unwrap();
    let wake = |page: &Page<'_>| page.snapshot().unwrap().display.drawing().unwrap().frame_wake();
    let dust = emitting(&page).unwrap();
    assert_eq!(wake(&page), Some(1. / 30.));
    let point = Point { x: 60., y: 40. };
    for event in [Input::ClickPress { point, clicks: 1 }, Input::Release { point, window_local: None, cancelled: false }] {
        let tap = |_, _: Option<Point>, _| Tap { local: point, window: point, modifiers: 0 };
        page.step_inputs(&[], &[TimedInput { time: 0., event }], leaf(0., false), &mut Blank, tap).unwrap();
    }
    page.step(&[], &[], leaf(0., false), &mut Blank).unwrap();
    assert_eq!((emitting(&page), wake(&page)), (Some(dust), Some(1. / 60.)));
    page.step(&[], &[], leaf(0.15, false), &mut Blank).unwrap();
    assert_eq!(wake(&page), Some(1. / 60.));
    page.step(&[], &[], leaf(0.31, false), &mut Blank).unwrap();
    assert_eq!(wake(&page), None);
}

#[test]
fn dust_goes_on_as_the_page_would_draw_it() {
    let row = |x: f64| format!(r##"ZStack {{ Rect().fill("#ff0000").frame(width: 20, height: 20) }}.frame(width: 50, height: 60).margin(leading: {x}){DUST}"##);
    let bytes = compiled(&format!("HStack(spacing: 0) {{ {} {} }}", row(0.), row(10.)));
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], leaf(0., false), &mut Blank).unwrap();
    let cycles = |page: &Page<'_>| {
        let snapshot = page.snapshot().unwrap();
        let scene = snapshot.display.drawing().unwrap();
        scene.commands.iter().enumerate().filter_map(|(at, command)| match command.step {
            Step::Dust { specks, .. } => Some((specks.slice(&scene.specks).unwrap().to_vec(), scene.dust_loop_at(at).cloned())),
            _ => None,
        }).collect::<Vec<_>>()
    };
    page.step(&[], &[], leaf(3., false), &mut Blank).unwrap();
    let first = cycles(&page);
    assert_eq!((first.len(), page.snapshot().unwrap().display.drawing().unwrap().wake), (2, None));
    for later in [0., 0.1, 1., 7.5] {
        page.step(&[], &[], leaf(3. + later, false), &mut Blank).unwrap();
        for ((_, cycle), (expected, _)) in first.iter().zip(cycles(&page)) {
            let mut specks = Vec::new();
            cycle.as_ref().unwrap().specks(later, |speck| specks.push(speck));
            assert!(!specks.is_empty() && specks == expected, "{later}");
        }
    }
    page.step(&[], &[], leaf(11., true), &mut Blank).unwrap();
    assert_eq!(page.snapshot().unwrap().display.drawing().unwrap().frame_wake(), None);
    let still = Surface { renders_frames: false, ..leaf(12., false) };
    page.step(&[], &[], still, &mut Blank).unwrap();
    assert!(cycles(&page).iter().all(|(_, cycle)| cycle.is_none()));
    assert_eq!(page.snapshot().unwrap().display.drawing().unwrap().wake, Some(1. / 30.));
}

#[test]
fn the_modifier_emits_over_the_view_and_keeps_its_picture() {
    for view in [r##"Rect().fill("#222222")"##, r#"Image("photo")"#] {
        let bytes = compiled(&format!(
            r##"{view}.frame(width: 120, height: 80).particles(birthRate: 60, lifetime: 1, velocity: 40, emissionRange: 180, color: "#ffcc00", size: 6)"##
        ));
        let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], leaf(0., false), &mut Blank).unwrap();
        let mut at = |now, inactive| {
            page.step(&[], &[], leaf(now, inactive), &mut Blank).unwrap();
            let (_, element) = emitting(&page).unwrap();
            let snapshot = page.snapshot().unwrap();
            let scene = snapshot.display.drawing().unwrap();
            let (additive, textures) = scene.particle_textures(snapshot.layout, element).unwrap();
            assert_eq!((additive, textures), (false, vec![("", 6.)]), "{view}");
            let pictures = scene.commands.iter().filter(|command| matches!(command.step, Step::Content(_))).count();
            assert_eq!(pictures, usize::from(view.starts_with("Image")), "{view}");
            scene.particles(snapshot.layout, element).unwrap().2
        };
        assert_eq!(at(0., false)[0][1..3], [60., 40.]);
        let before = at(0.5, false);
        assert_eq!(before.len(), 31);
        assert_eq!(at(1., true), before);
        assert_eq!(at(5., false), before);
        assert_ne!(at(5.25, false), before);
    }
}

#[test]
fn sparks_stay_inside_the_view_that_cuts_them() {
    const DOTS: &str = "birthRate: 60, lifetime: 1, velocity: 40, emissionRange: 180, size: 6";
    const STARS: &str = r#"image: "star", birthRate: 60, lifetime: 1, velocity: 40, emissionRange: 180, scale: 0.3"#;
    let round = [([0., 0., 120., 80.], [15.; 4])];
    for sparks in [DOTS, STARS] {
        for (view, cut, expected) in [
            (format!("Particles({sparks})"), ".cornerRadius(15).clip()", &round[..]),
            (format!("Rect().particles({sparks})"), ".cornerRadius(15).clip()", &round[..]),
            (format!("Particles({sparks})"), ".cornerRadius(15)", &[]),
        ] {
            let bytes = compiled(&format!("{view}.frame(width: 120, height: 80){cut}"));
            let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], leaf(0., false), &mut Blank).unwrap();
            page.step(&[], &[], leaf(0.5, false), &mut Blank).unwrap();
            let scene = page.snapshot().unwrap().display.drawing().unwrap();
            let is_spark = |step: &Step| matches!(step, Step::Spark { .. } | Step::Fill { shell: Shell { radii: [3., ..], .. }, .. });
            let places: Vec<_> = scene.commands.iter().enumerate().filter(|(_, command)| is_spark(&command.step)).map(|(place, _)| place).collect();
            assert!(!places.is_empty(), "{view}{cut}");
            for place in places {
                let clips: Vec<_> = scene.commands[..place].iter().filter_map(|command| match command.step {
                    Step::Group { effect: Effect::Clip(shell), end } if end as usize > place => {
                        Some(([shell.frame.x, shell.frame.y, shell.frame.width, shell.frame.height], shell.radii))
                    }
                    _ => None,
                }).collect();
                assert_eq!(clips, expected, "{view}{cut}");
            }
        }
    }
}
