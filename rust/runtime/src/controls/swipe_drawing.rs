use super::swipe::Run;
use loom_motion::{
    SwipeMotion, SwipeState,
    swipe_scene::{Applied, Change, FRAME_RATE, HORIZON, Scene},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Render {
    Now,
    Drag { deadline: f64 },
    Deferred(u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wake {
    Ignore,
    In(f64),
    Draw(f64),
    Rest,
}

#[derive(Default)]
pub struct SwipeDrawing {
    pub applied: Applied,
    tracks: Vec<loom_motion::swipe_scene::Track>,
    generation: u64,
    timer_generation: u64,
    idle_deadline: Option<f64>,
}

pub struct Frame<'a> {
    pub now: f64,
    pub row_translation: f64,
    pub icons: &'a [usize],
    pub playing: &'a [bool],
}

impl SwipeDrawing {
    pub fn render(&mut self, run: &mut Run, now: f64) -> Render {
        run.rest = None;
        self.request(&run.motion, now, run.idle_delay())
    }

    pub fn request(&mut self, motion: &SwipeMotion, now: f64, idle_delay: f64) -> Render {
        self.generation = self.generation.wrapping_add(1);
        self.idle_deadline = None;
        if motion.is_at_rest() {
            Render::Now
        } else if motion.state() == SwipeState::Dragging {
            let deadline = now + idle_delay;
            self.idle_deadline = Some(deadline);
            Render::Drag { deadline }
        } else {
            Render::Deferred(self.generation)
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn waiting(&self) -> bool {
        self.idle_deadline.is_some()
    }

    pub fn is_current(&self, generation: u64) -> bool {
        self.generation == generation
    }

    pub fn draw(
        &mut self,
        run: &mut Run<SwipeMotion>,
        scene: &Scene<'_>,
        frame: Frame<'_>,
        put: impl FnMut(Change<'_>),
        icon: impl FnMut(f64, usize, bool),
    ) -> f64 {
        let (rest, end, wake) = self.predict(&run.motion, scene, frame, put, icon);
        run.rest = Some((rest, end));
        wake
    }

    pub fn predict(
        &mut self,
        motion: &SwipeMotion,
        scene: &Scene<'_>,
        frame: Frame<'_>,
        mut put: impl FnMut(Change<'_>),
        mut icon: impl FnMut(f64, usize, bool),
    ) -> (SwipeMotion, f64, f64) {
        self.idle_deadline = None;
        let Frame {
            now,
            row_translation,
            icons,
            playing,
        } = frame;
        self.timer_generation = self.generation;
        if motion.is_at_rest() {
            self.applied.current(scene, motion, row_translation, put);
            return (motion.clone(), now, now);
        }
        let sim = scene.simulate_with(
            motion.clone(),
            HORIZON,
            icons,
            playing,
            std::mem::take(&mut self.tracks),
        );
        for &(step, i, on) in &sim.changes {
            icon(now + step as f64 / FRAME_RATE, i, on);
        }
        self.applied.settling(&sim, row_translation, &mut put);
        let end = now + sim.steps as f64 / FRAME_RATE;
        let wake = end - if sim.motion.is_at_rest() { 0. } else { 0.04 };
        self.tracks = sim.tracks;
        (sim.motion, end, wake)
    }

    pub fn wake(&mut self, run: &mut Run, now: f64, live: bool) -> Wake {
        let result = self.wake_at(run.motion.state(), run.time, now, live);
        if result == Wake::Rest {
            run.catch_up(now.max(run.time));
        }
        result
    }

    pub fn wake_at(&mut self, state: SwipeState, time: f64, now: f64, live: bool) -> Wake {
        if let Some(deadline) = self.idle_deadline {
            if !live || state != SwipeState::Dragging {
                self.idle_deadline = None;
                return Wake::Ignore;
            }
            let remaining = deadline - now;
            if remaining > 0.0005 {
                return Wake::In(remaining);
            }
            self.idle_deadline = None;
            return Wake::Draw(time);
        }
        if !live || self.timer_generation != self.generation {
            return Wake::Ignore;
        }
        Wake::Rest
    }
}
