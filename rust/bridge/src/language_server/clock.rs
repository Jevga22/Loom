use super::deliveries::{self, Queue};
use std::sync::{Mutex, PoisonError};

#[derive(Default)]
struct Clock {
    queue: Queue<Delivery>,
    next_token: u64,
    cursors: std::collections::HashMap<String, usize>,
    reports: std::collections::HashSet<String>,
}

struct Delivery {
    token: u64,
    interval: Option<f64>,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Due {
    token: u64,
    time: f64,
    repeats: bool,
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

pub fn schedule(id: u64, time: f64, delay: f64, repeats: bool) -> u64 {
    access(id, |clock| {
        clock.next_token += 1;
        let token = clock.next_token;
        clock.queue.push(
            time + delay,
            0,
            Delivery {
                token,
                interval: repeats.then_some(delay),
            },
        );
        token
    })
}

pub fn cancel(id: u64, token: u64) {
    access(id, |clock| clock.queue.retain(|entry| entry.token != token))
}

pub fn next(id: u64, start: f64, millis: f64, delivered: usize) -> Due {
    let Ok(end) = deliveries::end(start, millis) else {
        return Due {
            time: f64::NAN,
            ..Due::default()
        };
    };
    access(id, |clock| {
        let queue = &mut clock.queue;
        let Some((time, _)) = queue.due(end) else {
            return Due {
                time: end,
                ..Due::default()
            };
        };
        if delivered >= deliveries::LIMIT {
            return Due {
                token: u64::MAX,
                time,
                repeats: false,
            };
        }
        let (_, delivery) = queue.pop().unwrap();
        let token = delivery.token;
        let repeats = delivery.interval.is_some();
        if let Some(interval) = delivery.interval {
            queue.push(time + interval, 0, delivery);
        }
        Due {
            token,
            time,
            repeats,
        }
    })
}

pub fn pick(id: u64, key: &str, count: usize, repeat: bool) -> usize {
    access(id, |clock| {
        let cursor = clock.cursors.entry(key.to_owned()).or_default();
        deliveries::select(cursor, count, repeat).map_or(0, |i| i + 1)
    })
}

pub fn reset(id: u64, scripts: bool) {
    access(id, |clock| {
        if scripts {
            clock.cursors.clear()
        }
        clock.reports.clear()
    })
}

pub fn report(id: u64, key: &str) -> bool {
    access(id, |clock| clock.reports.insert(key.to_owned()))
}

use loom_compiler::{Record, Value, json};
use loom_runtime::session::{Input, packet};

pub fn bind(_: u64, input: &[u8]) -> crate::LoomBridgeAnswer {
    crate::bytes(|| {
        packet::unpacked(input, 2_000_032, |input| {
            let Input::List([Input::Bool(live), Input::Record(scripts)]) = input else {
                return None;
            };
            let compiled = scripts
                .iter()
                .map(|(name, script)| ((*name).into(), deliveries::bind_script(*script, *live)));
            let mut text = String::new();
            json::write_value(&Value::Record(Record::from_pairs(compiled)), &mut text);
            Some(text.into_bytes())
        })?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_keep_their_token_but_take_a_new_place_in_the_queue() {
        let id = open().id;
        let timer = schedule(id, 1., 0.5, true);
        let once = schedule(id, 1., 1., false);
        let first = next(id, 1., 2., 0);
        assert_eq!((first.time, first.token, first.repeats), (1.5, timer, true));
        let nested = schedule(id, first.time, 0.5, false);
        for (i, expected) in [(once, false), (timer, true), (nested, false)]
            .into_iter()
            .enumerate()
        {
            let at_two = next(id, 1., 2., i + 1);
            assert_eq!(at_two.time, 2.);
            assert_eq!((at_two.token, at_two.repeats), expected);
        }
        cancel(id, timer);
        let end = next(id, 1., 2., 4);
        assert_eq!((end.time, end.token), (3., 0));
        assert!(crate::free(id));
    }

    #[test]
    fn a_refused_advance_preserves_the_next_firing() {
        let id = open().id;
        let timer = schedule(id, 0., 0., true);
        assert!(next(id, 0., f64::INFINITY, 0).time.is_nan());
        assert_eq!(next(id, 0., 0., deliveries::LIMIT).token, u64::MAX);
        assert_eq!(next(id, 0., 0., 0).token, timer);
        assert_eq!(next(id, 0., 0., 1).token, timer);
        cancel(id, timer);
        assert_eq!(next(id, 0., 0., 2).token, 0);
        assert!(crate::free(id));
    }
}
