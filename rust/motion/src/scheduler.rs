use crate::number::max;
use std::mem::{replace, take};
#[derive(Clone, Copy, Debug)]
pub struct TimingTrack {
    pub repeat_count: f64,
    pub repeat_duration: f64,
    pub autoreverses: bool,
    pub speed: f64,
    pub start: Option<f64>,
    pub duration: f64,
}
pub fn end(tracks: &[TimingTrack], now: f64) -> Option<f64> {
    tracks.iter().try_fold(now, |last, t| {
        (t.repeat_count == 0. && t.repeat_duration == 0. && !t.autoreverses && t.speed > 0.)
            .then(|| max(last, t.start.unwrap_or(now) + t.duration / t.speed))
    })
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timed<T> {
    pub due: f64,
    pub work: T,
}
impl<T> Timed<T> {
    fn insertion(rows: &[Self], due: f64) -> usize {
        rows.iter()
            .rposition(|item| item.due.partial_cmp(&due) != Some(std::cmp::Ordering::Greater))
            .map_or(0, |i| i + 1)
    }

    fn ready(&self, now: f64) -> bool {
        self.due <= now
    }

    pub fn batch(rows: &mut [Self], ordered: usize, now: Option<f64>) -> usize {
        for i in ordered..rows.len() {
            let start = Self::insertion(&rows[..i], rows[i].due);
            rows[start..=i].rotate_right(1);
        }
        let Some(now) = now else { return rows.len() };
        let count = rows.partition_point(|t| t.ready(now));
        if rows[..count].iter().any(|t| !t.ready(now)) || rows[count..].iter().any(|t| t.ready(now)) {
            rows.sort_by_key(|t| !t.ready(now));
            rows.partition_point(|t| t.ready(now))
        } else {
            count
        }
    }
}

pub struct EndResult<T> {
    pub release_retired: bool,
    pub timed: Vec<Timed<T>>,
    pub schedule_drain: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameDecision {
    Nested,
    TopLevel(bool),
}
pub struct Scheduler<T> {
    deliveries: Vec<T>,
    host: Vec<T>,
    frame: Vec<T>,
    timed: Vec<Timed<T>>,
    refresh: bool,
    frames: usize,
    depth: usize,
    drain: bool,
    stepped: bool,
}
impl<T> Default for Scheduler<T> {
    fn default() -> Self {
        Self {
            deliveries: vec![],
            host: vec![],
            frame: vec![],
            timed: vec![],
            refresh: false,
            frames: 0,
            depth: 0,
            drain: false,
            stepped: false,
        }
    }
}
impl<T> Scheduler<T> {
    pub fn defers(&self) -> bool {
        self.frames > 0
    }
    pub fn in_frame(&self) -> bool {
        self.depth > 0
    }
    pub fn pending(&self) -> bool {
        !self.deliveries.is_empty() || !self.host.is_empty() || !self.frame.is_empty()
    }
    pub fn timed_count(&self) -> usize {
        self.timed.len()
    }
    pub fn queues_host(&self, main: bool) -> bool {
        main && ((self.defers() && !self.in_frame()) || !self.host.is_empty())
    }
    pub fn begin_frames(&mut self) {
        self.frames = self.frames.saturating_add(1)
    }
    pub fn end_frames(&mut self) -> EndResult<T> {
        self.frames = self.frames.saturating_sub(1);
        let release_retired = !self.defers();
        let timed = if release_retired { take(&mut self.timed) } else { vec![] };
        let schedule_drain = release_retired && self.pending() && !self.drain;
        self.drain |= schedule_drain;
        EndResult { release_retired, timed, schedule_drain }
    }
    pub fn finish_scheduled_drain(&mut self) -> bool {
        self.drain = false;
        !self.defers() && self.pending()
    }
    pub fn deliver(&mut self, refresh: bool, work: T) -> bool {
        if !self.defers() && self.deliveries.is_empty() {
            return false;
        }
        self.deliveries.push(work);
        self.refresh |= refresh;
        true
    }
    pub fn enqueue_host(&mut self, main: bool, work: T) -> bool {
        if !self.queues_host(main) {
            return false;
        }
        self.host.push(work);
        true
    }
    pub fn defer(&mut self, work: T) -> bool {
        if !self.defers() {
            return false;
        }
        self.frame.push(work);
        true
    }
    pub fn schedule(&mut self, due: f64, work: T) -> bool {
        if !self.defers() {
            return false;
        }
        let i = Timed::insertion(&self.timed, due);
        self.timed.insert(i, Timed { due, work });
        true
    }
    pub fn restore(&mut self, mut work: Vec<Timed<T>>) {
        if !work.is_empty() {
            work.append(&mut self.timed);
            self.timed = work
        }
    }
    pub fn take_due(&mut self, now: f64) -> Vec<T> {
        self.timed.extract_if(.., |t| t.ready(now)).map(|t| t.work).collect()
    }
    pub fn enter(&mut self, bracket: bool, drains: bool) -> FrameDecision {
        let nested = self.in_frame() || !drains;
        self.depth = self.depth.saturating_add(1);
        if nested {
            FrameDecision::Nested
        } else {
            self.stepped = true;
            FrameDecision::TopLevel(bracket || self.pending())
        }
    }
    pub fn exit(&mut self) {
        self.depth = self.depth.saturating_sub(1)
    }
    pub fn should_bracket_tick(&self, active: bool) -> bool {
        active || (!self.stepped && self.pending())
    }
    pub fn finish_tick(&mut self) {
        self.stepped = false
    }
    pub fn take_frame(&mut self) -> Vec<T> {
        take(&mut self.frame)
    }
    pub fn take_host(&mut self) -> Vec<T> {
        take(&mut self.host)
    }
    pub fn take_deliveries(&mut self) -> (Vec<T>, bool) {
        (take(&mut self.deliveries), take(&mut self.refresh))
    }
}
pub struct Retirement<T> {
    removed: Vec<T>,
    committed: Vec<T>,
    frame: f64,
    turned_at: f64,
}
impl<T> Default for Retirement<T> {
    fn default() -> Self {
        Self { removed: vec![], committed: vec![], frame: f64::NEG_INFINITY, turned_at: f64::NEG_INFINITY }
    }
}
impl<T> Retirement<T> {
    pub fn is_empty(&self) -> bool {
        self.removed.is_empty() && self.committed.is_empty()
    }
    pub fn retire(&mut self, item: T) {
        self.removed.push(item)
    }
    pub fn turn(&mut self, frame: f64, now: f64) -> Vec<T> {
        if self.frame == frame {
            return vec![];
        }
        self.frame = frame;
        self.rotate(now)
    }
    pub fn turn_if_stalled(&mut self, now: f64, patience: f64) -> Vec<T> {
        if !self.is_empty() && now - self.turned_at > patience { self.rotate(now) } else { vec![] }
    }
    pub fn take_all(&mut self) -> Vec<T> {
        self.committed.append(&mut self.removed);
        take(&mut self.committed)
    }
    fn rotate(&mut self, now: f64) -> Vec<T> {
        self.turned_at = now;
        replace(&mut self.committed, take(&mut self.removed))
    }
}
