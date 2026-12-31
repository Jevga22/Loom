use super::super::capture_devices::link_of_camera;
use super::{ACCESS, Camera, FAILED, LoomCameraFrame, REMOVED, STALL, WAIT};
use ::windows::{
    Foundation::{IPropertyValue, TypedEventHandler},
    Graphics::Imaging::BitmapPixelFormat,
    Media::{
        Capture::{
            Frames::{
                MediaFrameReader, MediaFrameReaderStartStatus, MediaFrameReference, MediaFrameSource,
                MediaFrameSourceKind,
            },
            MediaCapture, MediaCaptureFailedEventHandler, MediaCaptureInitializationSettings,
            MediaCaptureMemoryPreference, MediaCaptureSharingMode, MediaStreamType, StreamingCaptureMode,
        },
        MediaProperties::MediaEncodingSubtypes,
    },
    Storage::Streams::{Buffer, DataReader},
    Win32::{
        Foundation::{E_ACCESSDENIED, E_BOUNDS, E_FAIL},
        Media::MediaFoundation::{
            MF_E_NO_CAPTURE_DEVICES_AVAILABLE, MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED, MF_MT_VIDEO_NOMINAL_RANGE,
            MF_MT_VIDEO_ROTATION, MF_MT_YUV_MATRIX, MFNominalRange_0_255, MFVideoTransferMatrix_BT601,
        },
    },
    core::{GUID, HRESULT, HSTRING, Interface, Result, RuntimeType},
};
use loom_win32_shell::webcam::{Picture, Webcam};
use safer_ffi::prelude::*;
use std::{
    sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};
use windows_future::{IAsyncAction, IAsyncOperation};

const OPENING: Duration = Duration::from_secs(10);

#[ffi_export]
pub fn loom_camera_start(
    id: u32,
    device: char_p::Ref<'_>,
    frame: extern "C" fn(u32, LoomCameraFrame, c_slice::Raw<u8>),
    finish: extern "C" fn(u32, u32),
) {
    let camera = Camera { id, frame, finish };
    let device = device.to_str().to_owned();
    let open = move || link_of_camera(&device).map_or(REMOVED, |link| camera.open(&link).map_or_else(|error| status(error.code()), |()| 0));
    if !camera.start(open) {
        camera.end(FAILED);
    }
}

fn status(error: HRESULT) -> u32 {
    match error {
        E_ACCESSDENIED => ACCESS,
        MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED | MF_E_NO_CAPTURE_DEVICES_AVAILABLE => REMOVED,
        _ => FAILED,
    }
}

fn byte_count(width: u32, height: u32) -> Option<u32> {
    let edge = |n: u32| (2..=4096).contains(&n) && n.is_multiple_of(2);
    (edge(width) && edge(height)).then(|| width * height / 2 * 3)
}

fn quarter_turns(degrees: u32) -> Option<u32> {
    (degrees < 360 && degrees.is_multiple_of(90)).then_some(degrees / 90)
}

fn nanoseconds(ticks: i64) -> Option<i64> {
    ticks.checked_mul(100).filter(|time| *time >= 0)
}

pub(super) fn planar(mut nv12: Vec<u8>) -> Vec<u8> {
    let colors = nv12.split_off(nv12.len() / 3 * 2);
    let pairs = colors.as_chunks::<2>().0;
    nv12.extend(pairs.iter().map(|pair| pair[0]));
    nv12.extend(pairs.iter().map(|pair| pair[1]));
    nv12
}

fn color_source(capture: &MediaCapture) -> Result<MediaFrameSource> {
    let sources = capture.FrameSources()?.First()?;
    let mut record = None;
    while sources.HasCurrent()? {
        let source = sources.Current()?.Value()?;
        let info = source.Info()?;
        if info.SourceKind()? == MediaFrameSourceKind::Color {
            let format = source.CurrentFormat()?.VideoFormat()?;
            if byte_count(format.Width()?, format.Height()?).is_some() {
                match info.MediaStreamType()? {
                    MediaStreamType::VideoPreview => return Ok(source),
                    MediaStreamType::VideoRecord => record = Some(source),
                    _ => {}
                }
            }
        }
        sources.MoveNext()?;
    }
    record.ok_or_else(|| E_FAIL.into())
}

impl Camera {
    fn wait_action(&self, action: &IAsyncAction, timeout: Duration, check_active: bool) -> Result<()> {
        let (sender, done) = mpsc::channel();
        action.when(move |result| {
            let _ = sender.send(result);
        })?;
        let started = Instant::now();
        loop {
            if (check_active && !self.active()) || started.elapsed() >= timeout {
                let _ = action.Cancel();
                return Err(E_FAIL.into());
            }
            match done.recv_timeout(WAIT) {
                Ok(result) => return result,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    let _ = action.Cancel();
                    return Err(E_FAIL.into());
                }
            }
        }
    }

    fn wait_operation<T: RuntimeType + Send + 'static>(&self, operation: &IAsyncOperation<T>, timeout: Duration) -> Result<T> {
        let (sender, done) = mpsc::channel();
        operation.when(move |result| {
            let _ = sender.send(result);
        })?;
        let started = Instant::now();
        loop {
            if !self.active() || started.elapsed() >= timeout {
                let _ = operation.Cancel();
                return Err(E_FAIL.into());
            }
            match done.recv_timeout(WAIT) {
                Ok(result) => return result,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    let _ = operation.Cancel();
                    return Err(E_FAIL.into());
                }
            }
        }
    }

    fn open(&self, link: &str) -> Result<()> {
        if link.is_empty() {
            return Err(E_FAIL.into());
        }
        let _apartment = winsafe::CoInitializeEx(winsafe::co::COINIT::MULTITHREADED).map_err(|_| E_FAIL)?;
        if !self.active() {
            return Ok(());
        }
        if link.starts_with(r"\\?\") { self.capture(link) } else { self.watch(link) }
    }

    fn capture(&self, link: &str) -> Result<()> {
        let settings = MediaCaptureInitializationSettings::new()?;
        settings.SetVideoDeviceId(&HSTRING::from(link))?;
        settings.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
        settings.SetSharingMode(MediaCaptureSharingMode::SharedReadOnly)?;
        settings.SetMemoryPreference(MediaCaptureMemoryPreference::Cpu)?;
        let capture = MediaCapture::new()?;
        let opening = capture.InitializeWithSettingsAsync(&settings)?;
        let result = self.wait_action(&opening, OPENING, true).and_then(|()| self.stream(&capture));
        let _ = capture.Close();
        result
    }

    fn watch(&self, link: &str) -> Result<()> {
        let webcam = Webcam::open(link)?;
        let mut delivered = super::Instant::now();
        while self.active() {
            if let Some(picture) = webcam.next(WAIT)? {
                self.show(picture);
                delivered = super::Instant::now();
            } else if delivered.elapsed() >= STALL {
                return Err(E_FAIL.into());
            }
        }
        Ok(())
    }

    fn show(&self, Picture { width, height, nv12, bt601, time }: Picture) {
        if let Some(time) = nanoseconds(time) {
            self.send(LoomCameraFrame { width, height, bt601, time, ..Default::default() }, &planar(nv12));
        }
    }

    fn stream(&self, capture: &MediaCapture) -> Result<()> {
        if !self.active() {
            return Ok(());
        }
        let source = color_source(capture)?;
        let creating = capture.CreateFrameReaderWithSubtypeAsync(&source, &MediaEncodingSubtypes::Nv12()?)?;
        let reader = self.wait_operation(&creating, STALL)?;
        let result = self.read(capture, &reader);
        let _ = reader.Close();
        result
    }

    fn read(&self, capture: &MediaCapture, reader: &MediaFrameReader) -> Result<()> {
        let (wake, events) = mpsc::sync_channel(1);
        let failure = Arc::new(AtomicI32::new(0));
        let status = failure.clone();
        let notify = wake.clone();
        capture.Failed(&MediaCaptureFailedEventHandler::new(move |_, args| {
            let code = args
                .as_ref()
                .and_then(|event| event.Code().ok())
                .map_or(E_FAIL.0, u32::cast_signed);
            status.store(code, Ordering::Release);
            let _ = notify.try_send(());
            Ok(())
        }))?;
        reader.FrameArrived(&TypedEventHandler::new(move |_, _| {
            let _ = wake.try_send(());
            Ok(())
        }))?;
        if !self.active() {
            return Ok(());
        }
        let starting = reader.StartAsync()?;
        match self.wait_operation(&starting, STALL)? {
            MediaFrameReaderStartStatus::Success => {}
            MediaFrameReaderStartStatus::DeviceNotAvailable => {
                return Err(MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED.into());
            }
            _ => return Err(E_FAIL.into()),
        }
        let mut delivered = super::Instant::now();
        while self.active() {
            if delivered.elapsed() >= STALL {
                return Err(E_FAIL.into());
            }
            match events.recv_timeout(WAIT) {
                Ok(()) => {}
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(E_FAIL.into()),
            }
            let code = failure.load(Ordering::Acquire);
            if code != 0 {
                return Err(HRESULT(code).into());
            }
            let frame = match reader.TryAcquireLatestFrame() {
                Ok(frame) => frame,
                Err(error) if error.code().is_ok() => continue,
                Err(error) => return Err(error),
            };
            let result = self.deliver(&frame);
            let _ = frame.Close();
            result?;
            delivered = super::Instant::now();
        }
        let stopping = reader.StopAsync()?;
        self.wait_action(&stopping, STALL, false)
    }

    fn deliver(&self, frame: &MediaFrameReference) -> Result<()> {
        let Some(time) = nanoseconds(frame.SystemRelativeTime()?.Value()?.Duration) else {
            return Ok(());
        };
        let pixels = frame.VideoMediaFrame()?.SoftwareBitmap()?;
        let width = pixels.PixelWidth()?.cast_unsigned();
        let height = pixels.PixelHeight()?.cast_unsigned();
        let count = byte_count(width, height).ok_or(E_BOUNDS)?;
        if pixels.BitmapPixelFormat()? != BitmapPixelFormat::Nv12 {
            return Err(E_FAIL.into());
        }
        let properties = frame.Format()?.Properties()?;
        let attribute = |key: GUID| {
            properties
                .Lookup(key)
                .and_then(|v| v.cast::<IPropertyValue>())
                .and_then(|value| value.GetUInt32())
                .ok()
        };
        let turn = quarter_turns(attribute(MF_MT_VIDEO_ROTATION).unwrap_or(0)).ok_or(E_FAIL)?;
        let bt601 = attribute(MF_MT_YUV_MATRIX).map_or(height <= 576, |matrix| {
            matrix == MFVideoTransferMatrix_BT601.0.cast_unsigned()
        });
        let full = attribute(MF_MT_VIDEO_NOMINAL_RANGE) == Some(MFNominalRange_0_255.0.cast_unsigned());
        let buffer = Buffer::Create(count)?;
        pixels.CopyToBuffer(&buffer)?;
        if buffer.Length()? != count {
            return Err(E_BOUNDS.into());
        }
        let mut nv12 = vec![0; count as usize];
        DataReader::FromBuffer(&buffer)?.ReadBytes(&mut nv12)?;
        self.send(LoomCameraFrame { width, height, turn, bt601, full, time }, &planar(nv12));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_frame_with_known_measures_is_read() {
        assert_eq!([(2, 2), (4, 2), (640, 480), (4096, 4096)].map(|(width, height)| byte_count(width, height)), [6, 12, 460_800, 25_165_824].map(Some));
        for edge in [0, 1, 3, 4098, u32::MAX] {
            assert_eq!((byte_count(edge, 480), byte_count(640, edge)), (None, None));
        }
        assert_eq!([0, 90, 180, 270].map(quarter_turns), [0, 1, 2, 3].map(Some));
        assert_eq!([45, 89, 360, 450, u32::MAX].map(quarter_turns), [None; 5]);
        assert_eq!([0, 7, i64::MAX / 100].map(nanoseconds), [0, 700, i64::MAX / 100 * 100].map(Some));
        assert_eq!([-1, i64::MIN, i64::MAX / 100 + 1].map(nanoseconds), [None; 3]);
    }

    #[test]
    fn paired_colours_are_sent_as_two_planes() {
        assert_eq!(planar(vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 10, 12]), (1..=12).collect::<Vec<_>>());
        let nv12: Vec<u8> = (0..36).collect();
        let (luma, colors) = nv12.split_at(24);
        let every_other = |start| colors.iter().copied().skip(start).step_by(2).collect::<Vec<_>>();
        assert_eq!(planar(nv12.clone()), [luma, &every_other(0), &every_other(1)].concat());
    }

    #[test]
    fn an_unknown_id_opens_no_camera_and_says_that_it_is_gone() {
        static ENDED: std::sync::Mutex<Vec<(u32, u32)>> = std::sync::Mutex::new(Vec::new());
        extern "C" fn frame(_: u32, _: LoomCameraFrame, _: c_slice::Raw<u8>) {}
        extern "C" fn finish(id: u32, failure: u32) {
            ENDED.lock().unwrap().push((id, failure));
        }
        let id = u32::MAX - 100;
        loom_camera_start(id, char_p::new("loom-no-such-camera").as_ref(), frame, finish);
        let started = Instant::now();
        while ENDED.lock().unwrap().is_empty() && started.elapsed() < STALL {
            std::thread::sleep(WAIT);
        }
        assert_eq!(*ENDED.lock().unwrap(), [(id, REMOVED)]);
    }

    #[test]
    fn a_failure_keeps_its_cause() {
        assert_eq!(status(E_ACCESSDENIED), ACCESS);
        assert_eq!([MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED, MF_E_NO_CAPTURE_DEVICES_AVAILABLE].map(status), [REMOVED; 2]);
        assert_eq!([E_FAIL, E_BOUNDS].map(status), [FAILED; 2]);
    }
}
