#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Subscriber {
    id: usize,
    interval: f64,
    fast: bool,
    timestamp: f64,
    started: bool,
    paused: f64,
    removed: bool,
}

impl Subscriber {
    pub fn new(id: usize, max_fps: f64, fast: bool, initial_timestamp: Option<f64>) -> Self {
        let interval = if max_fps > 0.0 { 1.0 / max_fps } else { 0.0 };
        let mut subscriber = Self { id, interval, fast, ..Self::default() };
        subscriber.set_last(initial_timestamp);
        subscriber
    }

    fn wait(&self, now: f64) -> f64 {
        if self.started && self.interval > 0.0 { self.interval * 0.9 - (now - self.timestamp) } else { 0.0 }
    }

    pub fn next_tick(&self, now: f64) -> f64 {
        now + self.wait(now)
    }

    pub fn notify(&mut self, now: f64) -> Option<Due> {
        if self.wait(now) <= 0.0 {
            let dt = if self.started { now - self.timestamp - self.paused } else { 0.0 };
            self.set_last(Some(now));
            Some(Due { dt, fast: self.fast })
        } else {
            None
        }
    }

    pub fn pause(&mut self, seconds: f64) {
        self.paused += seconds;
    }

    pub fn set_last(&mut self, last: Option<f64>) {
        self.timestamp = last.unwrap_or_default();
        self.started = last.is_some();
        self.paused = 0.0;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Due {
    pub dt: f64,
    pub fast: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FrameClockRegistry {
    subscribers: Vec<Subscriber>,
    next_id: usize,
    deliveries: usize,
}

impl FrameClockRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    fn live(&self) -> impl Iterator<Item = &Subscriber> {
        self.subscribers.iter().filter(|subscriber| !subscriber.removed)
    }

    fn live_mut(&mut self) -> impl Iterator<Item = &mut Subscriber> {
        self.subscribers.iter_mut().filter(|subscriber| !subscriber.removed)
    }

    pub fn count(&self) -> usize {
        self.live().count()
    }

    pub fn is_empty(&self) -> bool {
        self.live().next().is_none()
    }

    pub fn max_rate(&self) -> f32 {
        Self::rate_limit(self.live().map(|subscriber| subscriber.interval))
    }

    pub fn rate_limit(intervals: impl Iterator<Item = f64>) -> f32 {
        let mut shortest = None;
        for interval in intervals {
            if interval == 0.0 {
                return 0.0;
            }
            if shortest.is_none_or(|old| interval < old) {
                shortest = Some(interval);
            }
        }
        (1.0 / shortest.unwrap_or(1.0 / 60.0)) as f32
    }

    pub fn wants_fast(&self) -> bool {
        self.live().any(|subscriber| subscriber.fast)
    }

    pub fn requested_rate(&self, screen_rate: f32) -> f32 {
        if self.wants_fast() { screen_rate } else { Self::request(false, self.max_rate(), screen_rate) }
    }

    pub fn request(fast: bool, limit: f32, screen_rate: f32) -> f32 {
        if !fast && limit > 0.0 { limit } else { screen_rate }
    }

    pub fn next_tick(&self, now: f64) -> Option<f64> {
        let mut earliest: Option<f64> = None;
        for subscriber in self.live() {
            let due = subscriber.next_tick(now);
            if earliest.is_none_or(|time| due < time) {
                earliest = Some(due);
            }
        }
        earliest
    }

    pub fn add(&mut self, max_fps: f64, fast: bool, initial_timestamp: Option<f64>) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.subscribers.push(Subscriber::new(id, max_fps, fast, initial_timestamp));
        id
    }

    pub fn remove(&mut self, id: usize) {
        let Ok(at) = self.subscribers.binary_search_by_key(&id, |subscriber| subscriber.id) else { return };
        if self.deliveries > 0 {
            self.subscribers[at].removed = true;
        } else {
            self.subscribers.remove(at);
        }
    }

    pub fn reset_last_timestamps(&mut self, timestamp: Option<f64>) {
        for subscriber in self.live_mut() {
            subscriber.set_last(timestamp);
        }
    }

    pub fn pause(&mut self, seconds: f64) {
        for subscriber in self.live_mut() {
            subscriber.pause(seconds);
        }
    }

    pub fn begin_delivery(&mut self) -> Vec<usize> {
        self.deliveries += 1;
        let mut ids = Vec::with_capacity(self.subscribers.len());
        ids.extend(self.live().map(|subscriber| subscriber.id));
        ids
    }

    pub fn notify(&mut self, id: usize, now: f64) -> Option<Due> {
        let offset = id.checked_sub(self.subscribers.first()?.id)?;
        let at = if self.subscribers.get(offset).is_some_and(|subscriber| subscriber.id == id) {
            offset
        } else {
            self.subscribers.binary_search_by_key(&id, |subscriber| subscriber.id).ok()?
        };
        self.subscribers[at].notify(now)
    }

    pub fn end_delivery(&mut self) {
        self.deliveries -= 1;
        if self.deliveries == 0 {
            self.subscribers.retain(|subscriber| !subscriber.removed);
        }
    }
}
