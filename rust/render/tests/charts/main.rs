#![forbid(unsafe_code)]
use loom_compiler::libraries::Libraries;
use loom_render::{
    list::{DisplayList, Error, Quad},
    step_fills::{Label, StepFills},
};
use loom_runtime::{
    access::{AccessHost, Allowed, Role, allowed, offered_actions},
    controls::{
        Point,
        actions::Tap,
        batch::{Input as Touch, TimedInput},
    },
    display::{ChartSource, Grid, Step},
    host::Effect,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    letters::characters,
    model::{Frame, SlotId, Trust, Value},
    page::{AccessAction, Page, Snapshot, Surface},
    session::{Event, Input},
    values::Values,
};

mod access;
mod card;
mod data;
mod dates;
mod legend;
mod look;
mod motion;
mod pie;
mod pointer;
mod steps;
mod strip;

const DAY: f64 = 86_400.;

struct Room;

impl AccessHost for Room {}

impl TextHost for Room {
    fn segment_width(&mut self, label: &str, _: f32) -> Option<f64> {
        Some(width(label))
    }

    fn weighted_width(&mut self, label: &str, _: f32, _: &str) -> Option<f64> {
        Some(width(label))
    }

    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size {
                width: 40.,
                height: 16.,
            },
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn width(label: &str) -> f64 {
    match label {
        "‹ Zoom Out" => 53.,
        _ => characters(label).count() as f64 * 8.,
    }
}

fn line(label: &str, _: f32, _: f32) -> Result<Label, Error> {
    Ok(Label {
        block: 1,
        width: width(label),
        height: 14.,
        ascent: 11.,
    })
}

fn compiled(source: &str) -> Vec<u8> {
    let options = loom_compiler::Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options)
        .unwrap_or_else(|_| panic!("{source}"))
        .document
        .encoded()
        .unwrap()
}

fn text(values: Values<'_>, value: Value) -> String {
    match value {
        Value::List(range) => {
            let items = values.list(range).unwrap().iter();
            format!(
                "[{}]",
                items
                    .map(|&v| text(values, v))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
        value => values.text(value).unwrap(),
    }
}

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn frame(x: f64, y: f64, width: f64, height: f64) -> Frame {
    Frame {
        x,
        y,
        width,
        height,
    }
}

struct Word {
    text: String,
    size: f32,
    weight: f32,
    x: f64,
    y: f64,
    color: u32,
}

fn write(charts: &Charts, index: usize, measure: impl Fn(&str) -> Label) -> Vec<Word> {
    let mut texts = Vec::new();
    let drawing = charts.part(index, |source, shown, frame| {
        let drawing = StepFills::step_chart(source, shown, frame, |text, size, weight| {
            let label = Label {
                block: texts.len() as u32,
                ..measure(text)
            };
            texts.push((text.to_owned(), size, weight, label.ascent));
            Ok(label)
        });
        drawing.unwrap().unwrap()
    });
    let words = drawing.list().text.iter().map(|line| {
        let (text, size, weight, ascent) = texts[line.block as usize].clone();
        Word {
            text,
            size,
            weight,
            x: line.x.into(),
            y: f64::from(line.baseline) - ascent,
            color: line.tint.unwrap(),
        }
    });
    words.collect()
}

fn written(charts: &Charts, index: usize) -> Vec<Word> {
    write(charts, index, |text| line(text, 0., 0.).unwrap())
}

struct Plot {
    title: String,
    plot: Frame,
    local_plot: Frame,
    horizontal: Vec<(f64, String)>,
    vertical: Vec<(f64, String, bool, Option<usize>)>,
}

fn plot(charts: &Charts, index: usize) -> Plot {
    charts.part(index, |source, shown, frame| {
        let scale = shown.layout.layout.scale.max(1.);
        let chart = source
            .stroke_chart(frame, scale, shown.layout.theme.dark)
            .unwrap()
            .unwrap();
        let (title, plot, local_plot) = (chart.title, chart.plot, chart.local_plot);
        Plot {
            title,
            plot,
            local_plot,
            horizontal: chart.horizontal,
            vertical: chart.vertical,
        }
    })
}

struct Charts {
    page: Page<'static>,
    surface: Surface,
    calls: Vec<String>,
}

impl Charts {
    fn open(width: f64, height: f64, source: &str) -> Self {
        Self::open_on(
            Surface {
                viewport: Size { width, height },
                ..Surface::default()
            },
            source,
        )
    }

    fn open_on(surface: Surface, source: &str) -> Self {
        let surface = Surface {
            accessibility: true,
            ..surface
        };
        let page =
            Page::open_owned(&compiled(source), Trust::App, &[], &[], surface, &mut Room).unwrap();
        Self {
            page,
            surface,
            calls: Vec::new(),
        }
    }

    fn part<T>(
        &self,
        index: usize,
        read: impl FnOnce(&ChartSource<'_>, &Snapshot<'_, '_>, Frame) -> T,
    ) -> T {
        let shown = self.page.snapshot().unwrap();
        let drawing = shown.display.drawing().unwrap();
        let mut parts = drawing.commands.iter().filter_map(|command| {
            let Step::Control { frame, .. } = command.step else {
                return None;
            };
            Some((command.chart(shown.session, shown.layout).unwrap()?, frame))
        });
        let (source, frame) = parts.nth(index).unwrap();
        read(&source, &shown, frame)
    }

    fn drawn<T>(&self, index: usize, read: impl FnOnce(DisplayList<'_>) -> T) -> T {
        self.part(index, |source, shown, frame| {
            read(
                StepFills::step_chart(source, shown, frame, line)
                    .unwrap()
                    .unwrap()
                    .list(),
            )
        })
    }

    fn chips(&self, index: usize) -> Vec<(Quad, Option<Quad>)> {
        self.part(index, |source, shown, frame| {
            let drawing =
                StepFills::chart_legend(source, shown, frame, |label| Ok(width(label)), line)
                    .unwrap();
            let mut chips: Vec<(Quad, Option<Quad>)> = Vec::new();
            for quad in drawing.iter().flat_map(|drawing| drawing.list().quads) {
                match chips.last_mut() {
                    Some((_, sheen)) if quad.gradient.is_some() => *sheen = Some(*quad),
                    _ => chips.push((*quad, None)),
                }
            }
            chips
        })
    }

    fn visible(&self, index: usize) -> Vec<bool> {
        self.part(index, |source, _, _| {
            source
                .selection(&source.data(1 << 20).unwrap())
                .unwrap()
                .visible
        })
    }

    fn hear(&mut self) {
        let shown = self.page.snapshot().unwrap();
        let values = shown.session.values();
        for effect in shown.session.effects() {
            if let Effect::Emit { name, args, .. } = effect {
                let args = args.iter().map(|&v| format!(" {}", text(values, v)));
                self.calls
                    .push(values.string(*name).unwrap().to_owned() + &args.collect::<String>());
            }
        }
    }

    fn calls(&mut self) -> Vec<String> {
        std::mem::take(&mut self.calls)
    }

    fn touch(&mut self, event: Touch<'_>) {
        let input = TimedInput {
            time: self.surface.now,
            event,
        };
        self.page
            .step_inputs(&[], &[input], self.surface, &mut Room, |_, _, _| {
                Tap::default()
            })
            .unwrap();
        self.hear();
    }

    fn hover(&mut self, x: f64, y: f64) {
        self.touch(Touch::Hover {
            point: at(x, y),
            leave_local: None,
            content_changed: false,
        });
    }

    fn down(&mut self, point: Point) {
        self.touch(Touch::ClickPress { point, clicks: 1 });
    }

    fn drag(&mut self, point: Point) {
        self.touch(Touch::MovePress {
            point,
            threshold: 4.,
        });
    }

    fn up(&mut self, point: Point) {
        self.touch(Touch::Release {
            point,
            window_local: None,
            cancelled: false,
        });
    }

    fn click(&mut self, point: Point) {
        self.down(point);
        self.up(point);
    }

    fn wait(&mut self, time: f64) {
        self.surface.now += time;
        self.page.step(&[], &[], self.surface, &mut Room).unwrap();
        self.hear();
    }

    fn settle_for(&mut self, time: f64) {
        for _ in 0..20 {
            self.wait(time / 20.);
        }
    }

    fn settle(&mut self) {
        for _ in 0..60 {
            self.wait(0.05);
        }
        assert!(!self.page.snapshot().unwrap().moves_on);
    }

    fn set(&mut self, slot: u32, value: Input<'_>) {
        self.page
            .step(
                &[Event::Set(SlotId(slot), value)],
                &[],
                self.surface,
                &mut Room,
            )
            .unwrap();
        self.hear();
    }

    fn state(&self, slot: usize) -> String {
        let shown = self.page.snapshot().unwrap();
        text(shown.session.values(), shown.session.state()[slot])
    }

    fn row(&self, role: Role) -> usize {
        self.page
            .snapshot()
            .unwrap()
            .access
            .iter()
            .position(|node| node.role == role)
            .unwrap()
    }

    fn said(&self, role: Role) -> String {
        let row = &self.page.snapshot().unwrap().access[self.row(role)];
        format!(
            "{}: {}",
            row.label,
            row.value.as_deref().unwrap_or_default()
        )
    }

    fn offered(&self, role: Role) -> Vec<String> {
        let shown = self.page.snapshot().unwrap();
        let offered = offered_actions(
            shown.session,
            shown.layout,
            shown.access[self.row(role)].instance,
        )
        .unwrap();
        offered.into_iter().map(|offered| offered.name).collect()
    }

    fn act(&mut self, role: Role, index: u32) -> bool {
        let revision = self.page.snapshot().unwrap().revision;
        let row = self.row(role) as u32;
        self.page
            .accessibility_action(
                revision,
                row,
                AccessAction::Chart(index),
                Tap::default(),
                &mut Room,
            )
            .unwrap()
    }
}
