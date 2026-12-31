use super::guard;
use crate::navigation::{Header, header};
use loom_motion::pages::{self, Departure, Fade, HeaderDepartures};
use std::sync::{LazyLock, Mutex};

#[repr(C)]
#[derive(Default)]
struct StageUpdate {
    from: f64,
    to: f64,
    duration: f64,
    offset: f64,
    accepted: bool,
    run: bool,
    stop: bool,
}

#[repr(C)]
#[derive(Default)]
struct HeaderDeparture {
    travel: f64,
    turn: u64,
    slide: bool,
    stop: bool,
}

fn headers() -> std::sync::MutexGuard<'static, HeaderDepartures> {
    static HEADERS: LazyLock<Mutex<HeaderDepartures>> = LazyLock::new(Default::default);
    HEADERS.lock().unwrap_or_else(|e| e.into_inner())
}

control_calls! {
    fn loom_nav_slide(model:f64,target:f64,layer:bool,running:bool,shown:f64,duration:f64,animated:bool) -> StageUpdate = Default::default(),
        pages::slide(model, target, layer, running, || Some(shown), duration, animated).map_or_else(StageUpdate::default, |slide| StageUpdate {
            from: if running { shown } else { model },
            to: slide.target,
            duration,
            offset: slide.offset.unwrap_or_default(),
            accepted: true,
            run: slide.offset.is_some(),
            stop: slide.stop,
        });
    fn loom_nav_fade(model:f32,target:f32,layer:bool,running:bool,shown:f64,duration:f64,animated:bool) -> StageUpdate = Default::default(),
        match pages::fade(model, target, layer, running, || Some(shown), duration, animated) {
            Fade::Ignore => StageUpdate::default(),
            Fade::Set { opacity, stop } => StageUpdate { to: opacity.into(), accepted: true, stop, ..Default::default() },
            Fade::Animate { from, to, duration } => StageUpdate { from, to, duration, accepted: true, run: true, ..Default::default() },
        };
    fn loom_nav_header(reserved:f64,bottom:f64,height:f64,real:f64,id:u64) -> Header = Default::default(),
        header(reserved, bottom, height, real, headers().keep(id));
    fn loom_nav_header_departure(id:u64,top:f64,height:f64,animated:bool,duration:f64,layer:bool) -> HeaderDeparture = Default::default(),
        match headers().dismiss(id, top, height, animated, duration, layer) {
            Departure::Remove { stop } => HeaderDeparture { stop, ..Default::default() },
            Departure::Slide { travel, turn } => HeaderDeparture { travel, turn, slide: true, stop: false },
        };
    fn loom_nav_header_done(id:u64,turn:u64) -> bool = false, headers().completed(id, turn);
}
