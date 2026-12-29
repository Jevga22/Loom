use super::super::{guard, lend};
use crate::{FAILED_ANSWER, LoomBridgeAnswer, clock::ParsedCurve};
use loom_motion::{
    Curve, CurveKind, Preset, Rect,
    element_transition::{Context, Moving, Side, sides},
};
use loom_runtime::number::parse_double;

#[repr(C)]
struct TransitionTiming {
    duration: f64,
    delay: f64,
    points: [f64; 4],
    kind: u32,
}

impl TransitionTiming {
    fn curve(self) -> Option<Curve> {
        let [mass, stiffness, damping, spring_duration] = self.points;
        let kind = match self.kind {
            1 => CurveKind::Preset(Preset::Linear),
            2 => CurveKind::Preset(Preset::EaseIn),
            3 => CurveKind::Preset(Preset::EaseOut),
            4 => CurveKind::Preset(Preset::EaseInOut),
            5 => CurveKind::Preset(Preset::Default),
            6 => CurveKind::Bezier(self.points),
            7 => CurveKind::Spring { mass, stiffness, damping, spring_duration },
            _ => return None,
        };
        Some(Curve::new(kind, self.duration, self.delay))
    }
}

#[repr(C)]
#[derive(Default)]
struct TransitionSide {
    name: usize,
    scale: f64,
    duration: f64,
    x: f64,
    y: f64,
    blur: f64,
    blur_duration: f64,
    curve: u32,
    has_scale: bool,
    has_duration: bool,
    has_offset: bool,
    has_blur: bool,
    has_blur_duration: bool,
    sinks: bool,
    lifts: bool,
    immediate: bool,
}

impl From<Side<'_>> for TransitionSide {
    fn from(side: Side<'_>) -> Self {
        let offset = side.offset.unwrap_or_default();
        Self {
            name: side.name.len(),
            scale: side.scale.unwrap_or_default(),
            duration: side.duration.unwrap_or_default(),
            x: offset.x,
            y: offset.y,
            blur: side.blur.unwrap_or_default(),
            blur_duration: side.blur_duration.unwrap_or_default(),
            curve: if side.spring { 7 } else { side.timing.map_or(0, |t| ParsedCurve::timing(t).kind) },
            has_scale: side.scale.is_some(),
            has_duration: side.duration.is_some(),
            has_offset: side.offset.is_some(),
            has_blur: side.blur.is_some(),
            has_blur_duration: side.blur_duration.is_some(),
            sinks: side.sinks,
            lifts: side.lifts,
            immediate: side.immediate,
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct TransitionPose {
    opacity: f64,
    scale: f64,
    x: f64,
    y: f64,
    own: f64,
    radius: f64,
}

control_calls! {
    fn loom_transition_side(text:*const u8,count:usize) -> TransitionSide = TransitionSide::default(),
        lend(text, count, |bytes| {
            let text = bytes.and_then(|b| str::from_utf8(b).ok()).unwrap_or_default();
            Side::read(text, parse_double).into()
        });
    fn loom_transition_start(previous:u64,operation:u8,text:*const u8,count:usize,frame:Rect,width:f64,
        mirrored:bool,timing:TransitionTiming,animation:f64,update:f64,limit:f64,time:f64) -> LoomBridgeAnswer = FAILED_ANSWER,
        lend(text, count, |bytes| crate::keep(|_| 0, || {
            let (enter, exit) = sides(str::from_utf8(bytes?).ok()?);
            let context = Context {
                frame, container_width: width.is_finite().then_some(width), mirrored,
                own: timing.curve(), animation, update_duration: update, blur_limit: limit,
            };
            if operation == 0 {
                let motion = Moving::entering(Side::read(enter, parse_double), context, time);
                return motion.moves(time).then_some(motion);
            }
            let mut motion = crate::with(previous, Moving::clone).unwrap_or_default();
            match operation {
                1 => motion.leaving(Side::read(exit?, parse_double), context, time).then_some(motion),
                2 => {
                    motion.fade_out(context.own?, time);
                    Some(motion)
                }
                _ => None,
            }
        }));
    fn loom_transition_active(id:u64,time:f64) -> bool = false,
        crate::with(id, |m: &Moving| m.moves(time)).unwrap_or(false);
    fn loom_transition_pose(id:u64,time:f64) -> TransitionPose = TransitionPose::default(),
        crate::with(id, |m: &Moving| {
            let p = m.pose(time);
            TransitionPose {
                opacity: p.opacity, scale: p.scale, x: p.offset.x, y: p.offset.y,
                own: p.blur_own, radius: p.blur_radius,
            }
        }).unwrap_or_default();
}

mod sampling;
mod fire;
mod gradient;
mod wallpaper;
