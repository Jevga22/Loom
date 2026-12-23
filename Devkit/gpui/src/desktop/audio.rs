use cpal::{
    FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use safer_ffi::prelude::*;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const RATE: u32 = 48_000;
const BLOCK: usize = 480;
const QUEUED: usize = BLOCK * 4;
const STALLED: Duration = Duration::from_millis(250);
const LONGEST_RETRY: u64 = 8;

type Fill = extern "C" fn(u32);
type Lost = extern "C" fn();

#[derive(Default)]
struct Queue {
    samples: VecDeque<f32>,
    fraction: f64,
    consumed: Option<Instant>,
    running: bool,
    failed: bool,
}

impl Queue {
    fn write<T: SizedSample + FromSample<f32>>(&mut self, output: &mut [T], channels: usize, step: f64) {
        self.consumed = Some(Instant::now());
        for frame in output.chunks_mut(channels) {
            let mut sides = [0.; 2];
            if self.running && self.samples.len() >= 4 {
                for (side, value) in sides.iter_mut().enumerate() {
                    let (from, to) = (self.samples[side], self.samples[side + 2]);
                    *value = from + (to - from) * self.fraction as f32;
                }
                self.fraction += step;
                let whole = (self.fraction as usize).min(self.samples.len() / 2);
                self.fraction = self.fraction.fract();
                self.samples.drain(..whole * 2);
            }
            if channels == 1 {
                frame.fill(T::from_sample((sides[0] + sides[1]) / 2.));
                continue;
            }
            for (channel, value) in frame.iter_mut().enumerate() {
                *value = T::from_sample(sides.get(channel).copied().unwrap_or(0.));
            }
        }
    }
}

struct Output {
    queue: Mutex<Queue>,
    changed: Condvar,
}

static OUTPUT: Mutex<Option<Arc<Output>>> = Mutex::new(None);
static FAILURES: AtomicU32 = AtomicU32::new(0);

fn retry_delay(failures: u32) -> Duration {
    Duration::from_secs((1 << failures.min(3)).min(LONGEST_RETRY))
}

fn wait_before_retry(played: bool, failures: &AtomicU32) -> Duration {
    if played {
        failures.store(0, Ordering::Relaxed);
        return Duration::ZERO;
    }
    retry_delay(failures.fetch_add(1, Ordering::Relaxed))
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Output {
    fn change(&self, body: impl FnOnce(&mut Queue)) {
        body(&mut lock(&self.queue));
        self.changed.notify_all();
    }
}

fn build<T: SizedSample + FromSample<f32>>(device: &cpal::Device, config: &StreamConfig, output: &Arc<Output>) -> Option<Stream> {
    let (channels, step) = (usize::from(config.channels), f64::from(RATE) / f64::from(config.sample_rate.0));
    let (player, failed) = (output.clone(), output.clone());
    let write = move |samples: &mut [T], _: &cpal::OutputCallbackInfo| player.change(|queue| queue.write(samples, channels, step));
    let lost = move |_| failed.change(|queue| queue.failed = true);
    device.build_output_stream(config, write, lost, None).ok()
}

fn open(output: &Arc<Output>) -> Option<Stream> {
    let device = cpal::default_host().default_output_device()?;
    let supported = device.default_output_config().ok()?;
    let (format, config) = (supported.sample_format(), supported.config());
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, &config, output),
        SampleFormat::I16 => build::<i16>(&device, &config, output),
        SampleFormat::U16 => build::<u16>(&device, &config, output),
        SampleFormat::I32 => build::<i32>(&device, &config, output),
        SampleFormat::U8 => build::<u8>(&device, &config, output),
        _ => None,
    }?;
    stream.play().ok()?;
    Some(stream)
}

fn play(output: &Arc<Output>, fill: Fill, lost: Lost) {
    let stream = open(output);
    let mut paused = false;
    while let Some(stream) = &stream {
        let mut queue = lock(&output.queue);
        while !queue.failed && (if queue.running { queue.samples.len() >= QUEUED * 2 } else { paused }) {
            queue = output.changed.wait(queue).unwrap_or_else(PoisonError::into_inner);
        }
        let (failed, running) = (queue.failed, queue.running);
        drop(queue);
        if failed {
            break;
        }
        if running == paused {
            let changed = if running { stream.play().is_ok() } else { stream.pause().is_ok() };
            if running && !changed {
                break;
            }
            paused = !running;
        }
        if running {
            fill(BLOCK as u32);
        }
    }
    drop(stream);
    let played = lock(&output.queue).consumed.is_some();
    thread::sleep(wait_before_retry(played, &FAILURES));
    let mut current = lock(&OUTPUT);
    if current.as_ref().is_some_and(|current| Arc::ptr_eq(current, output)) {
        *current = None;
        drop(current);
        lost();
    }
}

#[ffi_export]
pub fn loom_audio_start(fill: Fill, lost: Lost) -> bool {
    let mut current = lock(&OUTPUT);
    if let Some(output) = current.as_ref() {
        output.change(|queue| queue.running = true);
        return true;
    }
    let output = Arc::new(Output { queue: Mutex::new(Queue { running: true, ..Default::default() }), changed: Condvar::new() });
    let shared = output.clone();
    let started = thread::Builder::new().name("loom-audio".into()).spawn(move || play(&shared, fill, lost)).is_ok();
    if started {
        *current = Some(output);
    }
    started
}

#[ffi_export]
pub fn loom_audio_push(samples: c_slice::Ref<'_, f32>) {
    if let Some(output) = lock(&OUTPUT).as_ref() {
        output.change(|queue| {
            if queue.running && queue.samples.len() + samples.len() <= QUEUED * 4 {
                queue.samples.extend(samples.iter());
            }
        });
    }
}

#[ffi_export]
pub fn loom_audio_pause() {
    if let Some(output) = lock(&OUTPUT).as_ref() {
        output.change(|queue| {
            queue.running = false;
            queue.samples.clear();
        });
    }
}

#[ffi_export]
pub fn loom_audio_playing() -> bool {
    let current = lock(&OUTPUT);
    let Some(output) = current.as_ref() else { return false };
    let queue = lock(&output.queue);
    queue.running && !queue.failed && queue.consumed.is_some_and(|at| at.elapsed() < STALLED)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(samples: impl IntoIterator<Item = f32>) -> Queue {
        Queue { samples: samples.into_iter().collect(), running: true, ..Default::default() }
    }

    #[test]
    fn stereo_reaches_the_first_two_channels() {
        let mut output = [9f32; 8];
        queue([0.1, 0.2, 0.3, 0.4, 0.5, 0.6]).write(&mut output, 4, 1.);
        assert_eq!(output, [0.1, 0.2, 0., 0., 0.3, 0.4, 0., 0.]);
    }

    #[test]
    fn one_channel_gets_both_sides() {
        let mut output = [9f32; 2];
        queue([0.2, 0.4, 0.6, 0.8, 0., 0.]).write(&mut output, 1, 1.);
        assert!((output[0] - 0.3).abs() < 1e-6 && (output[1] - 0.7).abs() < 1e-6);
    }

    #[test]
    fn another_rate_interpolates() {
        let mut output = [9f32; 6];
        queue([0., 0., 1., 1., 2., 2.]).write(&mut output, 2, 0.5);
        assert_eq!(output, [0., 0., 0.5, 0.5, 1., 1.]);
    }

    #[test]
    fn a_missing_device_is_tried_less_and_less_often() {
        assert_eq!([0, 1, 2, 3, 40].map(|failures| retry_delay(failures).as_secs()), [1, 2, 4, 8, 8]);
    }

    #[test]
    fn only_a_device_that_played_is_reopened_at_once() {
        let failures = AtomicU32::new(0);
        let waits = [false, false, true, false].map(|played| wait_before_retry(played, &failures).as_secs());
        assert_eq!(waits, [1, 2, 0, 1]);
    }

    #[test]
    fn an_empty_or_paused_queue_is_silent() {
        let mut output = [9f32; 4];
        queue([]).write(&mut output, 2, 1.);
        assert_eq!(output, [0.; 4]);
        let mut paused = queue([1.; 8]);
        paused.running = false;
        paused.write(&mut output, 2, 1.);
        assert_eq!((output, paused.samples.len()), ([0.; 4], 8));
    }
}
