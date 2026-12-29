use super::guard;
use loom_motion::pages::{self, DisplayTurn, SectionSelection, TurnStatus};

control_calls! {
    fn loom_nav_begin(number:u64) -> DisplayTurn = Default::default(), DisplayTurn::begin(number);
    fn loom_nav_status(active:DisplayTurn,number:u64,showing:bool,previous:bool) -> TurnStatus = Default::default(),
        active.status(number, showing, previous);
    fn loom_nav_insert(index:isize,count:usize) -> usize = 0, pages::insertion(index, count);
    fn loom_nav_truncate(count:usize,keep:usize) -> usize = 0, pages::truncation(count, keep);
    fn loom_nav_can_pop(count:usize) -> bool = false, pages::can_pop(count);
    fn loom_nav_section(count:usize,selected:usize,index:usize) -> SectionSelection = Default::default(),
        SectionSelection::at(count, selected, index);
}


use pages::{Departure, Fade, HeaderDepartures};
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
    fn loom_nav_header_keep(id:u64) -> bool = false, headers().keep(id);
    fn loom_nav_header_departure(id:u64,top:f64,height:f64,animated:bool,duration:f64,layer:bool) -> HeaderDeparture = Default::default(),
        match headers().dismiss(id, top, height, animated, duration, layer) {
            Departure::Remove { stop } => HeaderDeparture { stop, ..Default::default() },
            Departure::Slide { travel, turn } => HeaderDeparture { travel, turn, slide: true, stop: false },
        };
    fn loom_nav_header_done(id:u64,turn:u64) -> bool = false, headers().completed(id, turn);
}
