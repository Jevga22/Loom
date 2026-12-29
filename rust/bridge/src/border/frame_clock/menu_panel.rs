use super::super::{ControlRect, Number, guard, lend};
use loom_motion::{Rect, menu::{self, Hit, PanelLayout}};

impl Number for Rect {}

#[derive(Default)]
#[repr(C)]
struct PanelHit {
    test_content: bool,
    siblings: bool,
}

control_calls! {
    fn loom_menu_layout(bounds:Rect,body:ControlRect,collapsed:ControlRect,clip:bool,host:bool) -> PanelLayout = PanelLayout::default(),
        PanelLayout::new(bounds, body.optional(), collapsed.optional(), clip, host);
    fn loom_menu_hairline(layout:PanelLayout) -> Rect = Rect::ZERO, layout.hairline();
    fn loom_menu_corner(radius:f64,rect:Rect) -> f64 = 0., PanelLayout::corner(radius, rect);
    fn loom_menu_hit(point:ControlRect,body:ControlRect,backdrop:ControlRect,glass:bool) -> PanelHit = PanelHit::default(), {
        let mut test_content = false;
        let hit = menu::hit(point.menu_point(), body.optional(), backdrop.optional(), glass, || {
            test_content = true;
            false
        });
        PanelHit { test_content, siblings: hit == Hit::Siblings }
    };
    fn loom_menu_surface_size(size:ControlRect) -> Rect = Rect::ZERO,
        Rect { size: menu::surface_size(size.menu_size()), ..Rect::ZERO };
    fn loom_menu_panel_frame(size:ControlRect) -> Rect = Rect::ZERO, menu::panel_frame(size.menu_size());
    fn loom_menu_panel_content(frame:Rect,size:ControlRect,extra:f64,flipped:bool) -> Rect = Rect::ZERO,
        menu::top_panel_content_frame(frame, size.menu_size(), extra, flipped);
    fn loom_menu_host_frame(frames:*const Rect,count:usize) -> Rect = Rect::ZERO,
        lend(frames, count, |input| input.and_then(menu::host_frame).unwrap_or(Rect::new(0., 0., f64::NAN, 0.)));
}
