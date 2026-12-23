use cpal::{
    FromSample, SampleFormat, SizedSample, Stream, StreamConfig, SupportedStreamConfig,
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

pub(super) const RATE: u32 = 48_000;
pub(super) const BLOCK: usize = 480;
const QUEUED: usize = BLOCK * 4;
const STALLED: Duration = Duration::from_millis(250);
#[cfg(target_os = "linux")]
const TAIL: usize = RATE as usize;
#[cfg(target_os = "linux")]
const LOST: Duration = Duration::from_secs(2);
const LONGEST_RETRY: u64 = 8;

type Fill = extern "C" fn(u32);
type Lost = extern "C" fn();

#[derive(Default)]
struct Queue {
    samples: VecDeque<f32>,
    fraction: f64,
    consumed: Option<Instant>,
    asked: usize,
    running: bool,
    failed: bool,
}

impl Queue {
    fn wanted(&self) -> usize {
        QUEUED.max(self.asked * 2) * 2
    }

    fn is_full(&self) -> bool {
        self.samples.len() >= self.wanted()
    }

    fn write<T: SizedSample + FromSample<f32>>(&mut self, output: &mut [T], channels: usize, step: f64) {
        self.consumed = Some(Instant::now());
        self.asked = ((output.len() / channels) as f64 * step).ceil() as usize;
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
    fn needs_wake(&self) -> bool {
        self.failed || (self.running && !self.is_full())
    }
}

pub(super) struct Output {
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

pub(super) fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Output {
    fn running() -> Arc<Self> {
        Arc::new(Self { queue: Mutex::new(Queue { running: true, ..Default::default() }), changed: Condvar::new() })
    }

    fn change(&self, body: impl FnOnce(&mut Queue)) {
        let mut queue = lock(&self.queue);
        body(&mut queue);
        drop(queue);
        self.changed.notify_all();
    }

    fn change_if_needed(&self, body: impl FnOnce(&mut Queue)) {
        let mut queue = lock(&self.queue);
        body(&mut queue);
        let wake = queue.needs_wake();
        drop(queue);
        if wake {
            self.changed.notify_all();
        }
    }
}

fn push_samples(queue: &mut Queue, samples: &[f32]) -> bool {
    if queue.running && samples.len() <= (queue.wanted() * 2).saturating_sub(queue.samples.len()) {
        queue.samples.extend(samples.iter());
        true
    } else {
        false
    }
}

fn pause_queue(queue: &mut Queue) {
    queue.running = false;
    queue.fraction = 0.;
    queue.samples.clear();
}

fn build<T: SizedSample + FromSample<f32>>(device: &cpal::Device, config: &StreamConfig, output: &Arc<Output>) -> Option<Stream> {
    let (channels, step) = (usize::from(config.channels), f64::from(RATE) / f64::from(config.sample_rate.0));
    let (player, failed) = (output.clone(), output.clone());
    let write = move |samples: &mut [T], _: &cpal::OutputCallbackInfo| player.change_if_needed(|queue| queue.write(samples, channels, step));
    let lost = move |_| failed.change(|queue| queue.failed = true);
    device.build_output_stream(config, write, lost, None).ok()
}

fn device() -> Option<(cpal::Device, SupportedStreamConfig)> {
    let device = cpal::default_host().default_output_device()?;
    let supported = device.default_output_config().ok()?;
    Some((device, supported))
}

#[cfg(target_os = "linux")]
pub(super) fn has_device() -> bool {
    device().is_some()
}

fn open(output: &Arc<Output>) -> Option<Stream> {
    let (device, supported) = device()?;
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

#[cfg(target_os = "linux")]
pub(super) fn play_until_done(mut fill: impl FnMut(&mut [f32]) -> bool) -> bool {
    let output = Output::running();
    let Some(stream) = open(&output) else { return false };
    let mut block = [0.; BLOCK * 2];
    let mut left = TAIL;
    while left > 0 {
        let mut queue = lock(&output.queue);
        while !queue.failed && (queue.consumed.is_none() || queue.is_full()) {
            let (next, wait) = output.changed.wait_timeout(queue, LOST).unwrap_or_else(PoisonError::into_inner);
            queue = next;
            queue.failed |= wait.timed_out();
        }
        if queue.failed {
            return false;
        }
        drop(queue);
        block.fill(0.);
        left = if fill(&mut block) { TAIL } else { left.saturating_sub(BLOCK) };
        output.change(|queue| queue.samples.extend(block));
    }
    drop(stream);
    true
}

fn play(output: &Arc<Output>, fill: Fill, lost: Lost) {
    let stream = open(output);
    let mut paused = false;
    while let Some(stream) = &stream {
        let mut queue = lock(&output.queue);
        while !queue.failed && (if queue.running { queue.is_full() } else { paused }) {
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
    let output = Output::running();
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
            push_samples(queue, &samples);
        });
    }
}

#[ffi_export]
pub fn loom_audio_pause() {
    if let Some(output) = lock(&OUTPUT).as_ref() {
        output.change(pause_queue);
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
    fn a_device_that_asks_for_much_gets_a_longer_queue() {
        let mut queue = queue(vec![0.; QUEUED * 2]);
        assert!(queue.is_full());
        queue.write(&mut vec![0f32; QUEUED * 2], 2, 2.);
        assert_eq!(queue.asked, QUEUED * 2);
        queue.samples.resize(QUEUED * 8 - 2, 0.);
        assert!(!queue.is_full() && queue.needs_wake());
        assert!(push_samples(&mut queue, &[0.; 2]));
        assert!(queue.is_full() && !queue.needs_wake());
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

    #[test]
    fn pause_resets_fraction_and_push_respects_remaining_capacity() {
        let mut state = Queue { running: true, fraction: 0.75, ..Default::default() };
        assert!(state.needs_wake());
        let full = vec![0.25_f32; QUEUED * 4];
        assert!(push_samples(&mut state, &full));
        assert!(!state.needs_wake());
        assert!(!push_samples(&mut state, &[0.5]));
        assert_eq!(state.samples.len(), QUEUED * 4);
        assert!(push_samples(&mut state, &[]));
        state.samples.push_back(0.1);
        assert!(!push_samples(&mut state, &[0.2]));
        state.failed = true;
        assert!(state.needs_wake());
        state.failed = false;
        pause_queue(&mut state);
        assert!(!state.running);
        assert_eq!(state.fraction, 0.);
        assert!(state.samples.is_empty());
        assert!(!state.needs_wake());
    }
}
