use super::Rgba;
use super::scene::Pen;
use crate::model::Frame;
use loom_motion::effects::{
    FIN_COUNT, STEP_ANGLE, STEP_INTERVAL, STOPPED_ALPHA, fin_alpha, spinner,
};
use loom_motion::policy::PausedLoop;
use loom_motion::{Point, Size};

const FINS: usize = FIN_COUNT as usize;

#[derive(Default)]
pub(super) struct Spinner {
    clock: PausedLoop,
}

impl Spinner {
    pub(super) fn sample(&mut self, now: f64, paused: bool) -> f64 {
        self.clock.follow(paused, now);
        self.clock.time(now)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fins {
    pub(super) first: u32,
    time: f64,
    color: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fin {
    pub ahead: f64,
    pub every: f64,
    pub colors: [Rgba; FINS],
}

impl Fins {
    pub(super) const COUNT: u32 = FIN_COUNT as u32;

    pub(super) fn after(self, shift: u32) -> Self {
        Self { first: self.first + shift, ..self }
    }

    pub(super) fn at(&self, command: usize, start: f64) -> Option<Fin> {
        let fin = command.checked_sub(self.first as usize).filter(|&fin| fin < FINS)?;
        let colors = std::array::from_fn(|phase| ink(self.color, fin as i64, phase as i64));
        Some(Fin { ahead: self.time - start, every: STEP_INTERVAL, colors })
    }
}

fn ink(mut color: Rgba, fin: i64, phase: i64) -> Rgba {
    color[3] *= fin_alpha(FIN_COUNT - fin + phase, 0).max(STOPPED_ALPHA);
    color
}

fn phase(time: f64) -> i64 {
    ((time / STEP_INTERVAL).floor() as i64).rem_euclid(FIN_COUNT)
}

impl Fin {
    pub fn phase(time: f64) -> usize {
        phase(time) as usize
    }

    pub fn wake(time: f64) -> f64 {
        ((time / STEP_INTERVAL).floor() * STEP_INTERVAL + STEP_INTERVAL - time).max(0.001)
    }

    pub fn segments(frame: Frame, mut emit: impl FnMut(usize, [f64; 2], [f64; 2], f64)) {
        let (center, from, to, width) = spinner(Size { width: frame.width, height: frame.height });
        if !(width > 0. && width.is_finite()) || from == to {
            return;
        }
        for index in 0..FINS {
            let angle = index as f64 * STEP_ANGLE;
            let (sin, cos) = (angle.sin(), angle.cos());
            let rotate = |p: Point| [
                frame.x + center.x + (p.x * cos - p.y * sin),
                frame.y + center.y + (p.x * sin + p.y * cos),
            ];
            emit(index, rotate(from), rotate(to), width);
        }
    }
}

pub(super) fn fins(frame: Frame, color: Rgba, time: f64, moving: bool, pen: &mut Pen<'_>) {
    let phase = phase(time);
    Fin::segments(Frame { x: 0., y: 0., ..frame }, |index, from, to, width| {
        if moving && index == 0 {
            let first = pen.scene().commands.len() as u32;
            pen.turn(Fins { first, time, color }, Fin::wake(time));
        }
        let path = pen.trace(|tracer| {
            tracer.start(from);
            tracer.line(to);
        });
        pen.round_stroke(frame, path, width, ink(color, index as i64, phase));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_wraps_and_freezes_for_paused_loops() {
        assert_eq!(phase(-0.001), FIN_COUNT - 1);
        assert_eq!(phase(STEP_INTERVAL * FIN_COUNT as f64), 0);
        let mut spinner = Spinner::default();
        assert_eq!(spinner.sample(0.25, true), 0.25);
        assert_eq!(spinner.sample(1.25, false), 0.25);
        assert_eq!(spinner.sample(1.5, false), 0.5);
    }

    #[test]
    fn the_twelve_fins_share_one_geometry() {
        let mut segments = Vec::new();
        Fin::segments(Frame { x: 10., y: 20., width: 32., height: 20. }, |i, from, to, width| {
            segments.push((from, to, width, ink([1.; 4], i as i64, 0)[3]));
        });
        assert_eq!(segments.len(), 12);
        let ([x, y], [u, v], width, alpha) = segments[0];
        for (actual, expected) in [(x, 26.), (y, 34.6875), (u, 26.), (v, 38.4375), (width, 1.71875)] {
            assert!((actual - expected).abs() <= 0.0001);
        }
        assert_eq!(alpha, 1.);
        assert!(segments[1].0[0] < x);
        assert!((segments[1].3 - 0.85f64.powf(11.)).abs() <= 0.0001);
    }

    #[test]
    fn the_spinner_advances_one_fin_every_forty_milliseconds() {
        for (time, expected) in [(0., 0), (0.0399, 0), (0.04, 1), (0.47, 11), (0.48, 0)] {
            assert_eq!(Fin::phase(time), expected);
        }
        for (time, expected) in [(0., 0.04), (0.025, 0.015), (0.04, 0.04)] {
            assert!((Fin::wake(time) - expected).abs() <= 0.0001);
        }
    }

    #[test]
    fn every_fin_takes_the_colors_in_turn() {
        for step in 0..12 {
            let phase = Fin::phase((step as f64 + 0.5) * 0.04);
            let mut count = 0;
            Fin::segments(Frame { x: 0., y: 0., width: 20., height: 20. }, |fin, _, _, _| {
                let expected = 0.85f64.powf(((12 - fin + step) % 12) as f64).max(0.15);
                assert_eq!(ink([1.; 4], fin as i64, phase as i64)[3], expected);
                count += 1;
            });
            assert_eq!(count, 12);
        }
    }
}
