use super::{guard, lend};
use crate::{
    pixels::{flat, ink},
    scroll::ControlRect,
};
use loom_motion::Size;

impl super::Number for flat::Layer {}

control_calls! {
    fn loom_flat_kind(kind:u8, movable:bool) -> bool = false, flat::flattenable(kind, movable);
    fn loom_flat_box_kind(kind:u8) -> bool = false, flat::box_kind(kind);
    fn loom_flat_group(kind:u8, children:bool, opacity:f64, clip:bool, background:bool, border:f64) -> bool = true,
        flat::blends_as_group(kind, children, opacity, clip, background, border);
    fn loom_flat_overlaps(a:ControlRect, b:ControlRect) -> bool = false,
        flat::overlaps(a, b);
    fn loom_flat_level(layers:*const flat::Layer, count:usize, frame:ControlRect) -> usize = 0,
        lend(layers, count, |layers| flat::level(layers.unwrap_or_default(), frame));
    fn loom_ink_turn(frame:ControlRect, ax:f64, ay:f64, degrees:f64, scale:f64, sx:f64, sy:f64, mirrored:bool) -> ink::Turn = ink::Turn::default(),
        ink::turn(frame, ax, ay, degrees, scale, sx, sy, mirrored);
    fn loom_ink_shadow(plain:f64, clipped:bool, themed:bool, path:bool, content:bool, radius:ink::Number, opacity:ink::Number, x:ink::Number, y:ink::Number) -> ink::Shadow = ink::Shadow::default(),
        ink::shadow(plain, clipped, themed, path, content, radius, opacity, x, y);
    fn loom_ink_extent(shadow:ink::Shadow, frame:ControlRect) -> ControlRect = ControlRect::default(),
        shadow.extent(frame);
    fn loom_ink_raster(shadow:ink::Shadow, frame:ControlRect, scale:f64, side:usize, limit:usize) -> ink::Raster = ink::Raster::default(),
        shadow.raster(frame, scale, side, limit).unwrap_or_default();
    fn loom_ink_scale(a:f64, b:f64, c:f64, d:f64, raster:bool) -> f64 = 1.,
        ink::device_scale(a, b, c, d, raster);
    fn loom_ink_picture(bounds:ControlRect, width:f64, height:f64, mode:*const u8, count:usize, scale:f64) -> ControlRect = bounds,
        lend(mode, count, |mode| ink::picture(bounds, Size { width, height }, mode.unwrap_or_default(), scale));
}
