use super::deliveries::{self, Queue};
use std::sync::{Mutex, PoisonError};

#[derive(Default)]
struct Clock {
    queue: Queue<()>,
    live: Vec<(u64, f64)>,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Due {
    token: u64,
    time: f64,
}

pub fn open() -> crate::LoomBridgeAnswer {
    crate::keep(|_| 0, || Some(Mutex::<Clock>::default()))
}

fn access<T: Default>(id: u64, body: impl FnOnce(&mut Clock) -> T) -> T {
    crate::with::<Mutex<Clock>, _>(id, |clock| {
        body(&mut clock.lock().unwrap_or_else(PoisonError::into_inner))
    })
    .unwrap_or_default()
}

pub fn schedule(id: u64, time: f64) -> u64 {
    access(id, |clock| clock.queue.push(time, 0, ()))
}

pub fn cancel(id: u64, token: u64) {
    access(id, |clock| clock.queue.cancel(token))
}

pub fn end(time: f64, millis: f64) -> f64 {
    deliveries::end(time, millis).unwrap_or(f64::NAN)
}

pub fn next(id: u64, end: f64, delivered: usize) -> Due {
    access(id, |clock| {
        let queue = &mut clock.queue;
        let Some((time, _)) = queue.due(end) else {
            return Due {
                token: 0,
                time: end,
            };
        };
        let token = if delivered >= deliveries::LIMIT {
            u64::MAX
        } else {
            queue.pop().unwrap().0
        };
        Due { token, time }
    })
}

pub fn live(id: u64) -> Due {
    access(id, |clock| {
        if clock.live.is_empty() {
            clock.live = clock.queue.drain()
        }
        clock
            .live
            .pop()
            .map(|(token, time)| Due { token, time })
            .unwrap_or_default()
    })
}
