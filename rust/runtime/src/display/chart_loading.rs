use super::{
    motion::FRAME,
    scene::{GradientShape, Pen, Playing, SceneGradient, Shell, Step},
    theme::Rgba,
};
use crate::{
    layout::{
        legend::{self, Legend, Shown},
        page::{PageLayout, TextHost},
    },
    model::{Frame, TableRange},
};
use std::sync::Arc;

pub(crate) fn measure(host: &mut impl TextHost) -> [f64; 8] {
    let mut sizes = [0.; 8];
    for (i, title) in [
        "…",
        "S…",
        "Se…",
        "Ser…",
        "Seri…",
        "Serie…",
        "Series…",
        "Series",
    ]
    .into_iter()
    .enumerate()
    {
        sizes[i] = host
            .segment_width(title, 14.)
            .filter(|v| v.is_finite() && *v >= 0.)
            .unwrap_or(title.chars().count() as f64 * legend::LETTER);
    }
    sizes
}

const DURATION: f64 = 1.35;

fn title(width: f64) -> Frame {
    Frame {
        x: ((width - 140.) * 0.5).floor(),
        y: 14.,
        width: 140.,
        height: 14.,
    }
}

fn colors(dark: bool) -> (f64, f64, f64) {
    if dark { (1., 0.07, 0.16) } else { (0., 0.06, 0.12) }
}

pub struct ChartSweep {
    pub frame: Frame,
    pub channel: f64,
    pub base: f64,
    pub shine: f64,
    pub duration: f64,
}

impl PageLayout {
    pub fn chart_sweep(&self, element: u32, first: Frame, (width, height): (f64, f64)) -> Option<ChartSweep> {
        let animated = self.effects.get(&element)?.loading_chart? && !self.movers.is_calm;
        let heading = title(width);
        if first.width != heading.width || first.height != heading.height {
            return None;
        }
        let (channel, base, shine) = colors(self.theme.dark);
        Some(ChartSweep {
            frame: Frame { x: first.x - heading.x, y: first.y - heading.y, width, height },
            channel, base, shine,
            duration: if animated { DURATION } else { 0. },
        })
    }
}

fn shapes(width: f64, legend: &Legend, sizes: &[f64; 8], mut add: impl FnMut(Frame, f64)) {
    let span = (width - 32.).max(40.);
    add(title(width), 7.);
    let bar = ((span - 6. * 15.) / 16.).max(4.);
    let heights = [
        0.32, 0.52, 0.44, 0.72, 0.61, 0.85, 0.54, 0.68, 0.92, 0.64, 0.48, 0.77, 0.58, 0.83, 0.69,
        0.45,
    ];
    for (i, part) in heights.into_iter().enumerate() {
        let height = 162. * part;
        add(
            Frame {
                x: 16. + i as f64 * (bar + 6.),
                y: 52. + (162. - height),
                width: bar,
                height,
            },
            4.,
        );
    }
    add(
        Frame {
            x: 16.,
            y: 251.,
            width: span,
            height: 46.,
        },
        9.,
    );
    if legend.letters.len() > 1 {
        let (chips, _) = legend::chips(&legend.letters, width, |_, shown| match shown {
            Shown::Whole => sizes[7],
            Shown::Prefix(n) => sizes[n.min(6) as usize],
            Shown::Nothing => 0.,
        });
        for chip in chips {
            let mut f = chip.frame;
            f.y += legend::CARD_HEIGHT;
            add(f, 15.);
        }
    }
}

fn phase(time: Option<f64>) -> f64 {
    time.map_or(0.5, |t| -0.5 + 2. * ((t % DURATION) / DURATION))
}

fn stop(at: f64, from: f64, to: f64, width: f64, phase: f64, dark: bool) -> (f64, [f64; 4]) {
    let intensity = (1. - (at * width / width - phase).abs() * 2.).max(0.);
    let (channel, base, shine) = colors(dark);
    (
        (at - from) / (to - from),
        [channel, channel, channel, base + (shine - base) * intensity],
    )
}

pub struct ChartLight {
    bones: Vec<(Shell, [f64; 2])>,
    pub reach: Frame,
    width: f64,
    is_dark: bool,
    now: f64,
}

impl ChartLight {
    pub fn sample(&self, elapsed: f64, mut draw: impl FnMut(Shell, &[(f64, Rgba)])) -> f64 {
        let phase = phase(Some(self.now + elapsed));
        let mut stops = Vec::with_capacity(5);
        for &(shell, span) in &self.bones {
            stops.clear();
            light(span, self.width, phase, self.is_dark, &mut stops);
            draw(shell, &stops);
        }
        FRAME
    }
}

fn light([from, to]: [f64; 2], width: f64, phase: f64, dark: bool, stops: &mut Vec<(f64, Rgba)>) {
    let point = |at| stop(at, from, to, width, phase, dark);
    stops.push(point(from));
    for bend in [phase - 0.5, phase, phase + 0.5] {
        if bend > from && bend < to {
            stops.push(point(bend));
        }
    }
    stops.push(point(to));
}

pub(super) fn draw(
    frame: Frame,
    legend: &Legend,
    sizes: &[f64; 8],
    dark: bool,
    time: Option<f64>,
    pen: &mut Pen<'_>,
) {
    if !(frame.width > 1. && frame.height > 1.) {
        return;
    }
    let (first, phase) = (pen.reached(), phase(time));
    let mut bones = Vec::new();
    let mut reach = frame;
    shapes(frame.width, legend, sizes, |mut rect, radius| {
        let from = rect.x / frame.width;
        let to = (rect.x + rect.width) / frame.width;
        if !(from.is_finite() && to.is_finite() && from < to) {
            return;
        }
        let stops = pen.stops();
        let Ok(start) = u32::try_from(stops.len()) else {
            return;
        };
        light([from, to], frame.width, phase, dark, stops);
        let count = (stops.len() - start as usize) as u32;
        let gradient = pen.shade(SceneGradient {
            shape: GradientShape::Linear { angle: 90. },
            stops: TableRange { start, count },
        });
        rect.x += frame.x;
        rect.y += frame.y;
        let radius = radius.min(rect.width.min(rect.height) * 0.5);
        let shell = Shell {
            frame: rect,
            radii: [radius; 4],
            smooth: false,
        };
        pen.put(Step::Shade { shell, gradient });
        reach.width = reach.width.max(rect.x + rect.width - reach.x);
        reach.height = reach.height.max(rect.y + rect.height - reach.y);
        bones.push((shell, [from, to]));
    });
    let Some(now) = time.filter(|_| !pen.native_cycle()) else { return };
    let playing = ChartLight { bones, reach, width: frame.width, is_dark: dark, now };
    pen.plays(first, (None, [frame.x, frame.y]), Playing::Chart(Arc::new(playing)), FRAME);
}

#[test]
fn loading_series_wrap_below_the_preview() {
    let mut frames = Vec::new();
    shapes(
        210.,
        &Legend {
            above: legend::CARD_HEIGHT,
            letters: vec![6; 3],
        },
        &[40.; 8],
        |f, _| frames.push(f),
    );
    assert_eq!(frames.len(), 21);
    assert_eq!(frames[0].x, 35.);
    assert_eq!(frames[17].y, 251.);
    assert_eq!(frames[18].y, 308.);
    assert_eq!(frames[19].x, 104.);
    assert_eq!(frames[20].y, 346.);
}
#[test]
fn two_loading_series_stand_side_by_side_below_the_preview() {
    let mut bones = Vec::new();
    let legend = Legend {
        above: legend::CARD_HEIGHT,
        letters: vec![6; 2],
    };
    shapes(320., &legend, &[48.; 8], |frame, radius| {
        bones.push((frame, radius))
    });
    assert_eq!(bones.len(), 20);
    assert_eq!(
        bones[0].0,
        Frame {
            x: 90.,
            y: 14.,
            width: 140.,
            height: 14.
        }
    );
    assert!((bones[16].0.y + bones[16].0.height - 214.).abs() < 0.001);
    assert_eq!(bones[17].1, 9.);
    assert_eq!(
        bones[18].0,
        Frame {
            x: 16.,
            y: 308.,
            width: 88.,
            height: 30.
        }
    );
}

#[test]
fn stationary_shine_uses_the_chart_midpoint_for_every_bar() {
    assert_eq!(
        stop(0.5, 0.4, 0.6, 300., 0.5, false),
        (0.5, [0., 0., 0., 0.12])
    );
    assert_eq!(stop(0., 0., 1., 300., 0.5, true), (0., [1., 1., 1., 0.07]));
}

#[test]
fn a_shine_lights_a_shape_by_its_place_in_the_chart() {
    for (from, to, phase, places, positions, lights) in [
        (
            0.,
            1.,
            0.5,
            &[0., 0.5, 1.][..],
            &[0., 0.5, 1.][..],
            &[0., 1., 0.][..],
        ),
        (0., 1., -0.5, &[0., 1.], &[0., 1.], &[0., 0.]),
        (0., 1., 1.5, &[0., 1.], &[0., 1.], &[0., 0.]),
        (
            0.,
            1.,
            0.25,
            &[0., 0.25, 0.75, 1.],
            &[0., 0.25, 0.75, 1.],
            &[0.5, 1., 0., 0.],
        ),
        (
            -0.25,
            1.25,
            0.5,
            &[-0.25, 0., 0.5, 1., 1.25],
            &[0., 1. / 6., 0.5, 5. / 6., 1.],
            &[0., 0., 1., 0., 0.],
        ),
    ] {
        for (place, (position, light)) in places.iter().zip(positions.iter().zip(lights)) {
            let (at, color) = stop(*place, from, to, 100., phase, false);
            assert!((at - position).abs() < 1e-12, "{phase} {place} {at}");
            assert_eq!(color, [0., 0., 0., 0.06 + 0.06 * light], "{phase} {place}");
        }
    }
}

#[test]
fn a_still_loading_picture_is_the_moving_one_at_half_its_duration() {
    assert_eq!(phase(Some(0.675)), phase(None));
    assert_ne!(phase(Some(0.2)), phase(None));
    assert_ne!(phase(Some(1.35)), phase(None));
}
