use super::{LoomVideoFormat, profile, to_new_file};
use loom_win32_shell::hello::ensure_apartment;
use safer_ffi::prelude::*;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    thread,
};
use tiny_skia::{Color, FilterQuality, IntSize, Pixmap, PixmapMut, PixmapPaint, Transform};
use windows::{
    Foundation::{PropertyValue, Rect, Size, TimeSpan},
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode,
    },
    Media::{
        Editing::{MediaClip, MediaComposition, VideoFramePrecision},
        Effects::VideoTransformEffectDefinition,
        MediaProperties::{MediaMirroringOptions, MediaRotation},
        Transcoding::{MediaTranscoder, PrepareTranscodeResult},
    },
    Storage::{
        FileAccessMode, StorageFile,
        Streams::{FileRandomAccessStream, IRandomAccessStream},
    },
    Win32::{
        Foundation::{E_ABORT, E_FAIL, E_INVALIDARG},
        Media::MediaFoundation::{
            CODECAPI_AVEncCommonMaxBitRate, CODECAPI_AVEncCommonRateControlMode,
            eAVEncCommonRateControlMode_PeakConstrainedVBR,
        },
    },
    core::{HSTRING, Ref, Result},
};
use windows_future::{AsyncActionProgressHandler, IAsyncActionWithProgress};

const SECOND: i64 = 10_000_000;
const MAX_RATE: u32 = 30;
const BITS_PER_PIXEL: f64 = 0.12;
const MIN_BIT_RATE: f64 = 64_000.;
const ROOM: f64 = 0.9;
const TRIES: usize = 3;
const SLACK: f32 = 0.01;

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomVideoInfo {
    width: u32,
    height: u32,
    duration: i64,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomVideoView {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    turns: u32,
    mirrored: bool,
    out_width: u32,
    out_height: u32,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomVideoRange {
    start: i64,
    end: i64,
    max_bytes: i64,
}

#[derive(Default)]
struct Cut {
    cancelled: bool,
    progress: f64,
    running: Option<IAsyncActionWithProgress<f64>>,
}

struct Movie {
    clip: MediaClip,
    width: f32,
    height: f32,
    rate: [u32; 2],
    duration: i64,
}

static CUTS: LazyLock<Mutex<HashMap<u32, Cut>>> = LazyLock::new(Mutex::default);

fn cuts() -> MutexGuard<'static, HashMap<u32, Cut>> {
    CUTS.lock().unwrap_or_else(PoisonError::into_inner)
}

impl LoomVideoView {
    fn is_valid(&self, movie: &Movie) -> bool {
        self.left >= 0.
            && self.top >= 0.
            && self.width >= 1.
            && self.height >= 1.
            && self.left + self.width <= movie.width + SLACK
            && self.top + self.height <= movie.height + SLACK
            && self.out_width > 0
            && self.out_height > 0
    }

    fn turned(&self, [width, height]: [f32; 2]) -> [f32; 2] {
        if self.turns.is_multiple_of(2) { [width, height] } else { [height, width] }
    }

    fn zoom(&self) -> [f32; 2] {
        let [width, height] = self.turned([self.width, self.height]);
        [self.out_width as f32 / width, self.out_height as f32 / height]
    }

    fn transform(&self) -> Transform {
        let [across, down] = self.zoom();
        Transform::from_translate(-self.left - self.width / 2., -self.top - self.height / 2.)
            .post_scale(if self.mirrored { -1. } else { 1. }, 1.)
            .post_rotate(self.turns as f32 * 90.)
            .post_scale(across, down)
            .post_translate(self.out_width as f32 / 2., self.out_height as f32 / 2.)
    }

    fn effect(&self, movie: &Movie) -> Result<VideoTransformEffectDefinition> {
        let whole = LoomVideoView { left: 0., top: 0., width: movie.width, height: movie.height, ..*self };
        let [width, height] = self.turned([movie.width, movie.height]);
        let placed = LoomVideoView { out_width: width as u32, out_height: height as u32, ..whole };
        let part = tiny_skia::Rect::from_xywh(self.left, self.top, self.width, self.height)
            .and_then(|part| part.transform(placed.transform()))
            .ok_or(E_INVALIDARG)?;
        let effect = VideoTransformEffectDefinition::new()?;
        effect.SetMirror(match (self.mirrored, self.turns.is_multiple_of(2)) {
            (false, _) => MediaMirroringOptions::None,
            (true, true) => MediaMirroringOptions::Horizontal,
            (true, false) => MediaMirroringOptions::Vertical,
        })?;
        effect.SetRotation(MediaRotation((self.turns % 4).cast_signed()))?;
        effect.SetCropRectangle(Rect { X: part.x(), Y: part.y(), Width: part.width(), Height: part.height() })?;
        effect.SetOutputSize(Size { Width: self.out_width as f32, Height: self.out_height as f32 })?;
        Ok(effect)
    }
}

fn movie(path: &str) -> Result<Movie> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
    let clip = MediaClip::CreateFromFileAsync(&file)?.join()?;
    let video = clip.GetVideoEncodingProperties()?;
    let rate = video.FrameRate()?;
    let movie = Movie {
        width: video.Width()? as f32,
        height: video.Height()? as f32,
        rate: [rate.Numerator()?, rate.Denominator()?],
        duration: clip.OriginalDuration()?.Duration,
        clip,
    };
    if movie.width > 0. && movie.height > 0. && movie.duration > 0 { Ok(movie) } else { Err(E_FAIL.into()) }
}

fn still(path: &str, time: i64, view: LoomVideoView, rgba: &mut [u8]) -> Result<()> {
    let movie = movie(path)?;
    let mut target = PixmapMut::from_bytes(rgba, view.out_width, view.out_height).ok_or(E_INVALIDARG)?;
    if !view.is_valid(&movie) {
        return Err(E_INVALIDARG.into());
    }
    let composition = MediaComposition::new()?;
    composition.Clips()?.Append(&movie.clip)?;
    let zoom = view.zoom().into_iter().fold(0f32, f32::max).min(1.);
    let [width, height] = [movie.width, movie.height].map(|side| (side * zoom).ceil() as i32);
    let time = TimeSpan { Duration: time.clamp(0, movie.duration - 1) };
    let picture = composition.GetThumbnailAsync(time, width, height, VideoFramePrecision::NearestFrame)?.join()?;
    let decoder = BitmapDecoder::CreateAsync(&picture)?.join()?;
    let size = IntSize::from_wh(decoder.PixelWidth()?, decoder.PixelHeight()?).ok_or(E_FAIL)?;
    let mut pixels = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Ignore,
            &BitmapTransform::new()?,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?
        .to_vec();
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel[3] = 255);
    let source = Pixmap::from_vec(pixels, size).ok_or(E_FAIL)?;
    let placed = view.transform().pre_scale(movie.width / size.width() as f32, movie.height / size.height() as f32);
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
    target.fill(Color::BLACK);
    target.draw_pixmap(0, 0, source.as_ref(), &paint, placed, None);
    Ok(())
}

fn prepare(movie: &Movie, source: &str, output: &IRandomAccessStream, format: LoomVideoFormat, view: LoomVideoView, range: LoomVideoRange, hardware: bool) -> Result<PrepareTranscodeResult> {
    let source = FileRandomAccessStream::OpenAsync(&HSTRING::from(source), FileAccessMode::Read)?.join()?;
    let transcoder = MediaTranscoder::new()?;
    transcoder.SetHardwareAccelerationEnabled(hardware)?;
    transcoder.SetAlwaysReencode(true)?;
    transcoder.SetTrimStartTime(TimeSpan { Duration: range.start })?;
    transcoder.SetTrimStopTime(TimeSpan { Duration: range.end })?;
    let effect = view.effect(movie)?;
    transcoder.AddVideoEffectWithSettings(&effect.ActivatableClassId()?, true, &effect.Properties()?)?;
    let profile = profile(format)?;
    if hardware {
        let properties = profile.Video()?.Properties()?;
        for (key, value) in [
            (CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_PeakConstrainedVBR.0.cast_unsigned()),
            (CODECAPI_AVEncCommonMaxBitRate, format.bit_rate.saturating_add(format.bit_rate / 2)),
        ] {
            properties.Insert(key, &PropertyValue::CreateUInt32(value)?)?;
        }
    }
    let prepared = transcoder.PrepareStreamTranscodeAsync(&source, output, &profile)?.join()?;
    if prepared.CanTranscode()? { Ok(prepared) } else { Err(E_FAIL.into()) }
}

fn is_stopped(id: u32) -> bool {
    cuts().get(&id).is_none_or(|cut| cut.cancelled)
}

fn rewind(output: &IRandomAccessStream) -> Result<()> {
    output.SetSize(0)?;
    output.Seek(0)
}

fn run(id: u32, prepared: &PrepareTranscodeResult) -> Result<()> {
    let running = prepared.TranscodeAsync()?;
    running.SetProgress(&AsyncActionProgressHandler::new(move |_, percent: Ref<'_, f64>| {
        if let Some(cut) = cuts().get_mut(&id) {
            cut.progress = (*percent / 100.).clamp(0., 1.);
        }
        Ok(())
    }))?;
    match cuts().get_mut(&id) {
        Some(cut) if !cut.cancelled => cut.running = Some(running.clone()),
        _ => running.Cancel()?,
    }
    running.join()?;
    if is_stopped(id) { Err(E_ABORT.into()) } else { Ok(()) }
}

fn cut(id: u32, source: &str, output: &IRandomAccessStream, view: LoomVideoView, range: LoomVideoRange) -> Result<()> {
    let movie = movie(source)?;
    let length = range.end - range.start;
    if !view.is_valid(&movie) || range.start < 0 || length <= 0 || range.end > movie.duration || range.max_bytes <= 0 {
        return Err(E_INVALIDARG.into());
    }
    let [rate, rate_base] = if movie.rate[1] > 0 && (1..=MAX_RATE * movie.rate[1]).contains(&movie.rate[0]) { movie.rate } else { [MAX_RATE, 1] };
    let wanted = f64::from(view.out_width) * f64::from(view.out_height) * f64::from(rate) / f64::from(rate_base) * BITS_PER_PIXEL;
    let limit = range.max_bytes as f64 * 8. * SECOND as f64 / length as f64;
    let mut bit_rate = wanted.min(limit * ROOM).max(MIN_BIT_RATE);
    for _ in 0..TRIES {
        let format = LoomVideoFormat { width: view.out_width, height: view.out_height, rate, rate_base, bit_rate: bit_rate as u32, key_interval: (rate / rate_base).max(1), hevc: false };
        let encode = |hardware| run(id, &prepare(&movie, source, output, format, view, range, hardware)?);
        if let Err(error) = encode(true) {
            if is_stopped(id) {
                return Err(error);
            }
            rewind(output)?;
            encode(false)?;
        }
        let size = output.Size()?;
        if size <= range.max_bytes.cast_unsigned() {
            return Ok(());
        }
        bit_rate *= range.max_bytes as f64 / size as f64 * ROOM;
        rewind(output)?;
    }
    Err(E_FAIL.into())
}

fn apart<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Option<T> {
    thread::scope(|scope| {
        let worker = thread::Builder::new().name("loom-video".into()).spawn_scoped(scope, || {
            ensure_apartment();
            work()
        });
        worker.ok()?.join().ok()?.ok()
    })
}

#[ffi_export]
pub fn loom_video_info(path: char_p::Ref<'_>) -> LoomVideoInfo {
    let path = path.to_str();
    apart(|| {
        let movie = movie(path)?;
        Ok(LoomVideoInfo { width: movie.width as u32, height: movie.height as u32, duration: movie.duration })
    })
    .unwrap_or_default()
}

#[ffi_export]
pub fn loom_video_still(path: char_p::Ref<'_>, time: i64, view: LoomVideoView, mut rgba: c_slice::Mut<'_, u8>) -> bool {
    let (path, rgba) = (path.to_str(), &mut rgba[..]);
    apart(|| still(path, time, view, rgba)).is_some()
}

#[ffi_export]
pub fn loom_video_cut(id: u32, source: char_p::Ref<'_>, output: char_p::Ref<'_>, view: LoomVideoView, range: LoomVideoRange, finished: extern "C" fn(u32, bool)) -> bool {
    let (source, output) = (source.to_string(), output.to_string());
    cuts().insert(id, Cut::default());
    let started = thread::Builder::new()
        .name("loom-video".into())
        .spawn(move || {
            let result = to_new_file(&output, |stream| cut(id, &source, stream, view, range));
            cuts().remove(&id);
            finished(id, result.is_ok());
        })
        .is_ok();
    if !started {
        cuts().remove(&id);
    }
    started
}

#[ffi_export]
pub fn loom_video_cut_progress(id: u32) -> f64 {
    cuts().get(&id).map_or(0., |cut| cut.progress)
}

#[ffi_export]
pub fn loom_video_cut_stop(id: u32) {
    let running = cuts().get_mut(&id).and_then(|cut| {
        cut.cancelled = true;
        cut.running.take()
    });
    if let Some(running) = running {
        let _ = running.Cancel();
    }
}

#[cfg(test)]
mod tests;
