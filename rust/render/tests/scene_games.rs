#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_render::scene_pictures::ScenePictures;
use loom_runtime::{
    access::AccessHost,
    host::{Kind, NamedBinding},
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
        style::key::{NODE3D, SCENE3D},
    },
    model::{SlotId, Trust, Value},
    page::{Page, Surface},
    session::{Event, Input, Session},
    values::Values,
};

#[path = "scene_games/bodies.rs"]
mod bodies;
#[path = "scene_games/characters.rs"]
mod characters;
#[path = "scene_games/damaged.rs"]
mod damaged;
#[path = "scene_games/documents.rs"]
mod documents;
#[path = "scene_games/flight.rs"]
mod flight;
#[path = "scene_games/grid.rs"]
mod grid;
#[path = "scene_games/pages.rs"]
mod pages;
#[path = "scene_games/rules.rs"]
mod rules;

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size {
                width: item.text.chars().count() as f64 * 8.,
                height: 16.,
            },
            reusable: true,
        }
    }
    fn image(&mut self, _: &str) -> Size {
        Size {
            width: 16.,
            height: 16.,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Found {
    Nil,
    Flag(bool),
    Whole(i64),
    Number(f64),
    Text(String),
    List(Vec<Found>),
    Record(Vec<(String, Found)>),
}
use Found::{Flag, Nil, Whole};

impl Found {
    fn read(values: Values<'_>, value: Value) -> Self {
        match value {
            Value::Null => Nil,
            Value::Bool(flag) => Flag(flag),
            Value::Int(whole) => Whole(whole),
            Value::Double(number) => Self::Number(number),
            Value::String(id) => Self::Text(values.string(id).unwrap().to_owned()),
            Value::List(range) => Self::List(
                values
                    .list(range)
                    .unwrap()
                    .iter()
                    .map(|&item| Self::read(values, item))
                    .collect(),
            ),
            Value::Record(id) => {
                let (keys, items) = values.record(id).unwrap();
                Self::Record(
                    keys.iter()
                        .zip(items)
                        .map(|(&key, &item)| {
                            (
                                values.string(key).unwrap().to_owned(),
                                Self::read(values, item),
                            )
                        })
                        .collect(),
                )
            }
            Value::Spans(_) => panic!("spans"),
        }
    }

    fn field(&self, name: &str) -> &Self {
        let Self::Record(fields) = self else {
            panic!("{self:?} has no {name}")
        };
        &fields
            .iter()
            .find(|(key, _)| key == name)
            .unwrap_or_else(|| panic!("{self:?} has no {name}"))
            .1
    }

    fn list(&self) -> &[Self] {
        let Self::List(items) = self else {
            panic!("{self:?} is not a list")
        };
        items
    }

    fn text(&self) -> &str {
        let Self::Text(text) = self else {
            panic!("{self:?} is not a text")
        };
        text
    }

    fn number(&self) -> f64 {
        match self {
            Self::Number(number) => *number,
            Self::Whole(whole) => *whole as f64,
            _ => panic!("{self:?} is not a number"),
        }
    }

    fn point(&self) -> [f64; 3] {
        let items = self.list();
        assert_eq!(items.len(), 3);
        [0, 1, 2].map(|i| items[i].number())
    }
}

const QUERIES: [(&str, usize); 22] = [
    ("g3d.time", 0),
    ("g3d.fixedTime", 0),
    ("g3d.position", 1),
    ("g3d.velocity", 1),
    ("g3d.body", 1),
    ("g3d.vehicle", 1),
    ("g3d.contacts", 1),
    ("g3d.grounded", 1),
    ("g3d.overlap", 2),
    ("g3d.raycast", 7),
    ("g3d.shapeCast", 7),
    ("g3d.navPath", 6),
    ("g3d.navNearest", 3),
    ("g3d.path", 4),
    ("g3d.reachable", 4),
    ("g3d.nearestFree", 3),
    ("g3d.tickBudget", 0),
    ("p2d.time", 0),
    ("p2d.camera", 0),
    ("p2d.controller", 1),
    ("p2d.tile", 2),
    ("p2d.path", 5),
];
const ACTIONS: [(&str, usize); 19] = [
    ("g3d.walk", 3),
    ("g3d.navigate", 5),
    ("g3d.jump", 1),
    ("g3d.push", 4),
    ("g3d.place", 4),
    ("g3d.setVelocity", 4),
    ("g3d.gravity", 3),
    ("g3d.reset", 0),
    ("g3d.motor", 2),
    ("g3d.drive", 4),
    ("g3d.force", 2),
    ("g3d.applyImpulse", 2),
    ("g3d.setSpin", 2),
    ("g3d.orient", 2),
    ("g3d.setCamera", 4),
    ("g3d.cameraShake", 1),
    ("p2d.input", 3),
    ("p2d.place", 3),
    ("p2d.velocity", 3),
];

fn compile(source: &str) -> Vec<u8> {
    let call =
        |(name, count): &(&str, usize)| format!("{name}({})", vec!["nil"; *count].join(", "));
    let mut source = source.to_owned();
    if !source.contains("import g3d\n") {
        source.insert_str(0, "import g3d\n");
    }
    let known = |entry: &&(&str, usize)| source.contains(&format!("import {}\n", &entry.0[..3]));
    let answers: Vec<_> = QUERIES.iter().filter(known).map(call).collect();
    let orders: Vec<_> = ACTIONS.iter().filter(known).map(call).collect();
    let calls = format!(
        "state answers = nil\non calls() {{\n    answers = [{}]\n    {}\n}}\n",
        answers.join(", "),
        orders.join("\n    ")
    );
    let last = source.rfind("\nimport ").map_or(0, |at| at + 1);
    let end = last + source[last..].find('\n').unwrap() + 1;
    source.insert_str(end, &calls);
    plain(&source)
}

fn plain(source: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options)
        .unwrap_or_else(|e| panic!("{e:?}\n{source}"))
        .document
        .encoded()
        .unwrap()
}

struct Game<'a> {
    page: Page<'a>,
    scenes: ScenePictures,
    surface: Surface,
}

impl<'a> Game<'a> {
    fn open(bytes: &'a [u8], trust: Trust) -> Self {
        Self::sized(bytes, trust, 400., 300.)
    }

    fn sized(bytes: &'a [u8], trust: Trust, width: f64, height: f64) -> Self {
        let surface = Surface {
            viewport: Size { width, height },
            ..Surface::default()
        };
        let bindings = ACTIONS.map(|(name, _)| NamedBinding {
            name,
            kind: Kind::Action,
            access: Trust::Untrusted,
            min_arguments: 0,
            max_arguments: 8,
            replies: &[],
        });
        let page = Page::open_bytes(bytes, trust, &[], &bindings, surface, &mut Host).unwrap();
        let mut scenes = ScenePictures::default();
        scenes.draw_seconds = Some(0.);
        scenes.pipelines = Some(std::sync::Arc::new(|_| true));
        scenes.glyph_mask = Some(|_, [width, height], _| Some(vec![255; width * height]));
        let mut game = Self {
            page,
            scenes,
            surface,
        };
        game.show();
        game
    }

    fn session(&self) -> &Session<'a> {
        self.page.snapshot().unwrap().session
    }

    fn show(&mut self) {
        self.scenes
            .prepare(&self.page.snapshot().unwrap(), 1.)
            .unwrap();
    }

    fn step(&mut self, events: &[Event<'_>]) {
        self.page
            .step(events, &[], self.surface, &mut Host)
            .unwrap();
        self.show();
    }

    fn tick(&mut self, seconds: f64) {
        self.surface.now += seconds;
        self.step(&[]);
    }

    fn run(&mut self, frames: usize) {
        for _ in 0..frames {
            self.tick(1. / 60.);
        }
    }

    fn send(&mut self, handler: &str, arguments: &[Input<'_>]) {
        self.step(&[Event::Handler(handler, arguments)]);
    }

    fn slot(&self, name: &str) -> usize {
        let document = self.session().document();
        document
            .slots
            .iter()
            .position(|slot| document.constants.string(slot.name) == Some(name))
            .unwrap()
    }

    fn set(&mut self, name: &str, value: Input<'_>) {
        self.step(&[Event::Set(SlotId(self.slot(name) as u32), value)]);
    }

    fn state(&self, name: &str) -> Found {
        let session = self.session();
        Found::read(session.values(), session.state()[self.slot(name)])
    }

    fn ask(&self, name: &str, arguments: &[Input<'_>]) -> Found {
        self.session()
            .scene_call(name, arguments, false, Found::read)
            .unwrap()
    }

    fn tell(&mut self, name: &str, arguments: &[Input<'_>]) {
        self.session()
            .scene_call(name, arguments, true, |_, _| ())
            .unwrap();
        self.show();
    }

    fn body(&self, id: &str) -> Found {
        self.ask("g3d.body", &[Input::Text(id)])
    }

    fn at(&self, id: &str) -> [f64; 3] {
        self.body(id).field("position").point()
    }

    fn scene(&self) -> u64 {
        self.session()
            .instances()
            .iter()
            .find(|instance| instance.kind == 24)
            .unwrap()
            .identity
            .0
    }

    fn eye(&self) -> [f32; 3] {
        let bytes = self.scenes.lists()[0].draw.bytes();
        [0, 1, 2].map(|i| {
            let at = 8 * 16 + i * 4;
            f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
        })
    }

    fn moving(&self) -> bool {
        self.session().scene_moving()
    }
}

fn records(game: &Game<'_>, key: u16) -> Vec<Found> {
    let session = game.session();
    session
        .instances()
        .iter()
        .filter_map(|instance| instance.properties.slice(session.properties()))
        .flatten()
        .filter(|property| property.key == key)
        .map(|property| Found::read(session.values(), property.value))
        .collect()
}

fn near(found: f64, expected: f64, accuracy: f64) {
    assert!(
        (found - expected).abs() <= accuracy,
        "{found} is not {expected} ± {accuracy}"
    );
}

fn numbers(values: &[f64]) -> Vec<Input<'static>> {
    values.iter().map(|&value| Input::Double(value)).collect()
}
