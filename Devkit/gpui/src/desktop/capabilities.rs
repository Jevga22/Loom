use safer_ffi::prelude::*;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};
use windows::{
    Devices::Geolocation::{GeolocationAccessStatus, Geolocator, Geoposition},
    Foundation::{IReference, PropertyValue, TimeSpan},
    Security::Authorization::AppCapabilityAccess::AppCapability,
    core::{HSTRING, Interface, Result},
};
use windows_future::IAsyncOperation;

type Status = extern "C" fn(u32, i32);
type Located = extern "C" fn(u32, LoomPlace);

/// What Windows doesn't know is NaN. `failure` is zero when there is a place.
#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct LoomPlace {
    failure: u32,
    latitude: f64,
    longitude: f64,
    accuracy: f64,
    altitude: f64,
    altitude_accuracy: f64,
    heading: f64,
    speed: f64,
    time: i64,
}

impl LoomPlace {
    fn failed(failure: u32) -> Self {
        let unknown = f64::NAN;
        Self {
            failure,
            latitude: unknown,
            longitude: unknown,
            accuracy: unknown,
            altitude: unknown,
            altitude_accuracy: unknown,
            heading: unknown,
            speed: unknown,
            time: 0,
        }
    }

    fn new(position: Result<Geoposition>) -> Self {
        position.and_then(|position| Self::read(&position)).unwrap_or_else(|error| Self::failed(error.code().0.cast_unsigned()))
    }

    fn read(position: &Geoposition) -> Result<Self> {
        let place = position.Coordinate()?;
        let point = place.Point()?.Position()?;
        Ok(Self {
            failure: 0,
            latitude: point.Latitude,
            longitude: point.Longitude,
            accuracy: place.Accuracy()?,
            altitude: point.Altitude,
            altitude_accuracy: known(place.AltitudeAccuracy()),
            heading: known(place.Heading()),
            speed: known(place.Speed()),
            time: place.Timestamp()?.UniversalTime,
        })
    }
}

fn known(value: Result<IReference<f64>>) -> f64 {
    value.and_then(|value| value.Value()).unwrap_or(f64::NAN)
}

static SEARCHES: LazyLock<Mutex<HashMap<u32, IAsyncOperation<Geoposition>>>> = LazyLock::new(Mutex::default);

fn searches() -> MutexGuard<'static, HashMap<u32, IAsyncOperation<Geoposition>>> {
    SEARCHES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn capability(name: &str) -> Result<AppCapability> {
    AppCapability::Create(&HSTRING::from(name))
}

/// The access to `name`, or -1 when this Windows doesn't answer.
#[ffi_export]
pub fn loom_capability_access(name: char_p::Ref<'_>) -> i32 {
    capability(name.to_str()).and_then(|it| it.CheckAccess()).map_or(-1, |status| status.0)
}

#[ffi_export]
pub fn loom_capability_request(id: u32, name: char_p::Ref<'_>, reply: Status) {
    let asked = capability(name.to_str())
        .and_then(|it| it.RequestAccessAsync())
        .and_then(|answer| answer.when(move |status| reply(id, status.map_or(-1, |status| status.0))));
    if asked.is_err() {
        reply(id, -1);
    }
}

#[ffi_export]
pub fn loom_location_access(id: u32, reply: Status) {
    let unknown = GeolocationAccessStatus::Unspecified;
    let asked = Geolocator::RequestAccessAsync()
        .and_then(|answer| answer.when(move |status| reply(id, status.unwrap_or(unknown).0)));
    if asked.is_err() {
        reply(id, unknown.0);
    }
}

fn search(meters: u32, age: i64, timeout: i64) -> Result<IAsyncOperation<Geoposition>> {
    let locator = Geolocator::new()?;
    locator.SetDesiredAccuracyInMeters(&PropertyValue::CreateUInt32(meters)?.cast::<IReference<u32>>()?)?;
    locator.GetGeopositionAsyncWithAgeAndTimeout(TimeSpan { Duration: age }, TimeSpan { Duration: timeout })
}

/// Times are in ticks of 100 nanoseconds.
#[ffi_export]
pub fn loom_location_find(id: u32, meters: u32, age: i64, timeout: i64, reply: Located) {
    let started = search(meters, age, timeout).and_then(|operation| {
        searches().insert(id, operation.clone());
        operation.when(move |position| {
            if searches().remove(&id).is_some() {
                reply(id, LoomPlace::new(position));
            }
        })
    });
    if let Err(error) = started {
        searches().remove(&id);
        reply(id, LoomPlace::new(Err(error)));
    }
}

#[ffi_export]
pub fn loom_location_cancel(id: u32) {
    let operation = searches().remove(&id);
    if let Some(operation) = operation {
        let _ = operation.Cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};
    use windows::core::{Error, HRESULT};

    fn refused() -> Error {
        HRESULT::from_win32(5).into()
    }

    #[test]
    fn a_failure_keeps_its_code_and_knows_no_place() {
        let place = LoomPlace::new(Err(refused()));
        assert_eq!(place.failure, 0x8007_0005);
        assert!(place.latitude.is_nan() && place.speed.is_nan());
        assert!(known(Err(refused())).is_nan());
    }

    #[test]
    fn windows_tells_the_access_to_every_device() {
        for name in [c"webcam", c"microphone", c"location"] {
            let access = loom_capability_access(name.into());
            assert!((0..=4).contains(&access), "{name:?}: {access}");
        }
    }

    #[test]
    fn a_search_ends_once_and_a_cancelled_one_stays_silent() {
        static ANSWERS: Mutex<Option<mpsc::Sender<u32>>> = Mutex::new(None);
        extern "C" fn located(id: u32, _: LoomPlace) {
            if let Some(sender) = &*ANSWERS.lock().unwrap() {
                sender.send(id).unwrap();
            }
        }
        let (sender, answers) = mpsc::channel();
        *ANSWERS.lock().unwrap() = Some(sender);
        loom_location_find(1, 3000, 0, 20_000_000, located);
        loom_location_find(2, 3000, 0, 20_000_000, located);
        loom_location_cancel(2);
        let first = answers.recv_timeout(Duration::from_secs(20)).unwrap();
        let rest: Vec<_> = answers.recv_timeout(Duration::from_secs(2)).into_iter().collect();
        assert!(searches().is_empty());
        assert_eq!((first, rest.iter().filter(|id| **id == 1).count()), (1, 0));
    }
}
