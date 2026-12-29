use crate::border::{Number, guard, lend, lend_written, overlaps};
use crate::vectors::LoomVectorPoint as Point;
use crate::{FAILED_ANSWER, LoomBridgeAnswer, find, keep};
use loom_motion::Rect;
use loom_runtime::{display::{Pattern, Pixels}, model::Frame};
use std::sync::{Arc, Mutex};

type Paint = dyn FnMut(&[[f32; 3]], i64, f64, [f64; 2], Option<f64>) -> Option<(Arc<Pixels>, bool)> + Send;

struct Motion {
    paint: Box<Paint>,
    previous: Option<Arc<Pixels>>,
}

#[repr(C)]
#[derive(Default)]
struct Picture {
    width: usize,
    height: usize,
    moving: bool,
    changed: bool,
}

impl Number for [f32; 3] {}

#[repr(C)]
#[derive(Default)]
struct PatternInfo {
    opacity: f32,
    tiled: bool,
    blends: bool,
    bottom: bool,
}

control_calls! {
    fn loom_wallpaper_pattern(colors:usize,invert:bool,intensity:f64) -> PatternInfo = PatternInfo::default(), {
        let p = Pattern::new(colors, invert, intensity);
        PatternInfo { opacity: p.opacity as f32, tiled: p.tiled, blends: p.blends, bottom: p.from_bottom }
    };
    fn loom_wallpaper_canvas(width:f64,height:f64) -> Point = Point::default(), {
        let [x, y] = Pixels::canvas([width, height]).unwrap_or_default();
        Point { x, y }
    };
    fn loom_wallpaper_size(width:f64,height:f64) -> Point = Point { x: 0., y: 0. }, {
        let [x, y] = Pixels::dimensions([width, height]);
        Point { x, y }
    };
    fn loom_wallpaper_ends(width:f64,height:f64,rotation:f64) -> Rect = Rect::ZERO, {
        let ([x, y], [u, v]) = Pixels::endpoints([width, height], rotation);
        Rect::new(x, y, u, v)
    };
    fn loom_wallpaper_phase(phase:i64,points:*mut Point,count:usize) -> () = (), lend_written(points, count, |out| {
        if let Some(out) = out {
            for (dst, [x, y]) in out.iter_mut().zip(Pixels::phase(phase)) { *dst = Point { x, y }; }
        }
    });
    fn loom_wallpaper_animates(duration:f64) -> bool = false, Pixels::animates(duration);
    fn loom_wallpaper_steps(duration:f64,values:*mut f64,count:usize) -> usize = 0,
        lend_written(values, count, |out| out.map_or(0, |out| Pixels::ramp(duration, out)));
    fn loom_wallpaper_tiles(rect:Rect,w:f64,h:f64,tiled:bool,bottom:bool,tiles:*mut Rect,count:usize) -> usize = 0,
        lend_written(tiles, count, |out| {
            let Some(out) = out else { return 0 };
            let pattern = Pattern { name: None, size: None, tiled, blends: false, opacity: 1., from_bottom: bottom };
            let frame = Frame { x: rect.min_x(), y: rect.min_y(), width: rect.width(), height: rect.height() };
            let found = pattern.tiles([w, h], frame);
            for (dst, tile) in out.iter_mut().zip(&found) { *dst = Rect::new(tile.x, tile.y, tile.width, tile.height); }
            found.len().min(count)
        });
    fn loom_wallpaper_pixels(width:usize,height:usize,stride:usize,padded:bool,flip:bool,colors:*const [f32;3],
        points:*const Point,length:usize,bytes:*mut u8,count:usize) -> () = (), {
        if overlaps(colors, length, bytes, count) || overlaps(points, length, bytes, count) { return; }
        lend(colors, length, |colors| lend(points, length, |points| lend_written(bytes, count, |out| {
            let (Some(colors), Some(points), Some(out)) = (colors, points, out) else { return };
            let make = |i: usize| ([points[i].x as f32, (1. - points[i].y) as f32], colors[i]);
            if length == 4 {
                let stops: [_; 4] = std::array::from_fn(make);
                Pixels::gradient(out, [width, height], stride, &stops, padded, flip);
            } else {
                let stops = (0..length).map(make).collect::<Vec<_>>();
                Pixels::gradient(out, [width, height], stride, &stops, padded, flip);
            }
        })));
    };
    fn loom_wallpaper_motion() -> LoomBridgeAnswer = FAILED_ANSWER,
        keep(|_| 0, || Some(Mutex::new(Motion { paint: Box::new(Pixels::animator()), previous: None })));
    fn loom_wallpaper_picture(id:u64,colors:*const [f32;3],count:usize,phase:i64,duration:f64,width:f64,height:f64,
        time:f64,still:bool,output:*mut u8,capacity:usize) -> Picture = Picture::default(), {
        if overlaps(colors, count, output, capacity) { return Picture::default(); }
        lend(colors, count, |colors| lend_written(output, capacity, |out| {
            let motion = find::<Mutex<Motion>>(id)?;
            let mut motion = motion.lock().ok()?;
            let (pixels, moving) = (motion.paint)(colors?, phase, duration, [width, height], (!still).then_some(time))?;
            let changed = !motion.previous.as_ref().is_some_and(|p| Arc::ptr_eq(&pixels, p));
            let picture = Picture { width: pixels.width as usize, height: pixels.height as usize, moving, changed };
            if changed {
                out?.get_mut(..pixels.bgra.len())?.copy_from_slice(&pixels.bgra);
                motion.previous = Some(pixels);
            }
            Some(picture)
        })).unwrap_or_default()
    };
}
