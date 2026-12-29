use crate::scroll::ControlRect;
use loom_runtime::model::Trust;
use loom_runtime::page::effects::{self, Flight, Options, Plan};
use loom_runtime::session::packet;

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct LoomOverlayFlight {
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
    elevation: f64,
    scale: f64,
}

impl From<Flight> for LoomOverlayFlight {
    fn from(value: Flight) -> Self {
        let Flight { from: [ax, ay], to: [bx, by], elevation, scale } = value;
        Self { ax, ay, bx, by, elevation, scale }
    }
}

impl From<LoomOverlayFlight> for Flight {
    fn from(value: LoomOverlayFlight) -> Self {
        let LoomOverlayFlight { ax, ay, bx, by, elevation, scale } = value;
        Self { from: [ax, ay], to: [bx, by], elevation, scale }
    }
}

#[derive(Default)]
#[repr(C)]
pub struct LoomOverlayPlan {
    frame: ControlRect,
    duration: f64,
    flight: LoomOverlayFlight,
}

#[derive(Default)]
#[repr(C)]
pub struct LoomOverlayPose {
    x: f64,
    y: f64,
    scale: f64,
}

#[derive(Default)]
#[repr(C)]
pub struct LoomOverlayPath {
    points: [[f64; 2]; 10],
}

pub fn path(flight: LoomOverlayFlight) -> LoomOverlayPath {
    let flight = Flight::from(flight);
    LoomOverlayPath { points: std::array::from_fn(|i| flight.point_at(i as f64 / 9.)) }
}

pub fn pose(flight: LoomOverlayFlight, progress: f64, interpolated: bool) -> LoomOverlayPose {
    let path = Flight::from(flight);
    let ([x, y], scale) = if interpolated { path.pose(progress) } else { (path.point_at(progress), 1.) };
    LoomOverlayPose { x, y, scale }
}

pub fn prepare(bytes: &[u8], start: ControlRect, target: ControlRect, flies: bool, rtl: bool) -> Option<LoomOverlayPlan> {
    let options = packet::page(bytes, Options::from_host)??;
    let plan = if flies {
        Plan::fly(start.into(), target.into(), &options)
    } else {
        Plan::play(target.into(), &options, rtl)
    }?;
    Some(LoomOverlayPlan {
        frame: plan.frame.into(),
        duration: plan.duration,
        flight: plan.flight.map(Into::into).unwrap_or_default(),
    })
}

pub fn frame(plan: LoomOverlayPlan, time: f64) -> ControlRect {
    Plan { frame: plan.frame.into(), duration: plan.duration, flight: Some(plan.flight.into()) }.frame_at(time).into()
}

pub fn limit(app: bool) -> usize {
    effects::limit(if app { Trust::App } else { Trust::User })
}
