use crate::border::{Number, guard, lend, lend_written};
use loom_motion::{
    Countdown, FireTimer, FireTimerBlend as Blend, FireTimerEvents as Events, FireTimerGeometry as Geometry,
    FireTimerWake as Wake, PaceInput, Point, Size, Spark, fire_angle, fire_delay, fire_longitude, fire_share, spark_diameter,
};

#[repr(C)]
#[derive(Default)]
struct Change {
    clock: FireTimer,
    changed: bool,
}

#[repr(C)]
#[derive(Default)]
struct Reading {
    remaining: f64,
    due: f64,
    timed: bool,
    counting: bool,
}

#[repr(C)]
#[derive(Default)]
struct Delivery {
    clock: FireTimer,
    sent: Events,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Stop {
    channels: [f64; 4],
    present: u64,
}

impl Stop {
    fn color(self) -> Option<[f64; 4]> { (self.present != 0).then_some(self.channels) }
}

#[repr(C)]
#[derive(Default)]
struct Color {
    index: usize,
    stop: Stop,
}

numbers!(Stop Spark);

fn wake(now: f64, deadline: f64, timeout: f64, remaining: f64, has_events: bool, half: bool, expired: bool, paused: bool) -> Wake {
    Wake { now, deadline, timeout, remaining, has_events, sent: Events { half, timeout: expired }, paused }
}

control_calls! {
    fn loom_fire_geometry(width:f64,height:f64,line:f64) -> Geometry = Geometry::new(Size::default(), 0.),
        Geometry::new(Size { width, height }, line);
    fn loom_fire_head(geometry:Geometry,angle:f64) -> Point = Point::default(), geometry.head(angle);
    fn loom_fire_share(remaining:f64,timeout:f64) -> f64 = 0., fire_share(remaining, timeout);
    fn loom_fire_angle(share:f64) -> f64 = 0., fire_angle(share);
    fn loom_fire_longitude(angle:f64) -> f64 = 0., fire_longitude(angle);
    fn loom_fire_diameter(line:f64) -> f64 = 0., spark_diameter(line);
    fn loom_fire_pause(clock:Countdown,paused:bool,now:f64,reset:bool) -> Countdown = clock, {
        let mut clock = clock;
        if reset { clock.retime(paused, now); } else { clock.set_paused(paused, now); }
        clock
    };
    fn loom_fire_remaining(clock:Countdown,deadline:f64,timeout:f64,now:f64) -> f64 = 0., clock.remaining(deadline, timeout, now);
    fn loom_fire_delay(remaining:f64,timeout:f64,radius:f64,scale:f64,wall:f64,color_count:usize,per_second_step:f64) -> f64 = f64::NAN,
        fire_delay(&PaceInput { remaining, timeout, radius, scale, wall, color_count, per_second_step }).unwrap_or(f64::NAN);
    fn loom_fire_due(now:f64,deadline:f64,timeout:f64,remaining:f64,enabled:bool,half:bool,expired:bool,paused:bool) -> f64 = f64::NAN,
        wake(now, deadline, timeout, remaining, enabled, half, expired, paused).due().unwrap_or(f64::NAN);
    fn loom_fire_events(now:f64,deadline:f64,timeout:f64,remaining:f64,enabled:bool,half:bool,expired:bool,paused:bool) -> Events = Events::default(),
        wake(now, deadline, timeout, remaining, enabled, half, expired, paused).events();
    fn loom_fire_set(clock:FireTimer,deadline:f64,timeout:f64,paused:bool,restart:bool,now:f64) -> Change = Change::default(), {
        let mut clock = clock;
        let changed = clock.set(deadline, timeout, paused, restart, now);
        Change { clock, changed }
    };
    fn loom_fire_read(clock:FireTimer,now:f64,enabled:bool) -> Reading = Reading::default(),
        Reading { remaining: clock.remaining(now), due: clock.due(now, enabled).unwrap_or(f64::NAN), timed: clock.is_timed(), counting: clock.is_counting() };
    fn loom_fire_send(clock:FireTimer,now:f64,enabled:bool) -> Delivery = Delivery::default(), {
        let mut clock = clock;
        let sent = clock.events(now, enabled);
        Delivery { clock, sent }
    };
    fn loom_fire_steps(stops:*const Stop,count:usize) -> Point = Point::default(),
        lend(stops, count, |stops| {
            let steps = Blend::new(stops.unwrap_or_default().iter().map(|s| s.color()).collect());
            Point { x: steps.per_second_step(), y: steps.redraw_step() }
        });
    fn loom_fire_progress(deadline:f64,timeout:f64,wall:f64) -> f64 = f64::NAN, Blend::progress(deadline, timeout, wall).unwrap_or(f64::NAN);
    fn loom_fire_color(stops:*const Stop,count:usize,progress:f64) -> Color = Color::default(),
        lend(stops, count, |stops| {
            let stops = stops.unwrap_or_default();
            let (index, color) = Blend::sample(progress, stops.len(), |i| stops[i].color());
            Color { index, stop: color.map_or_else(Stop::default, |channels| Stop { channels, present: 1 }) }
        });
    fn loom_fire_sparks(geometry:Geometry,timeout:f64,remaining:f64,sparks:*mut Spark,capacity:usize) -> usize = 0,
        lend_written(sparks, capacity, |out| {
            let Some(out) = out else { return 0 };
            let mut count = 0;
            Spark::emit(&geometry, timeout, remaining, |spark| {
                if let Some(slot) = out.get_mut(count) { *slot = spark; }
                count += 1;
            });
            count
        });
}

use loom_motion::FireTimerSpark;

#[repr(C)]
#[derive(Clone, Copy)]
struct Ember {
    spark: FireTimerSpark,
    time: f64,
    opacity: f64,
}

impl Number for Ember {}

#[repr(C)]
#[derive(Default)]
struct Step {
    kept: usize,
    births: usize,
    remainder: f64,
}

control_calls! {
    fn loom_fire_step(embers:*mut Ember,count:usize,time:f64,previous:f64,remainder:f64) -> Step = Step::default(),
        lend_written(embers, count, |embers| {
            let mut remainder = remainder;
            let (kept, births) = FireTimerSpark::begin(embers.unwrap_or_default(), time, (!previous.is_nan()).then_some(previous), &mut remainder, |row| {
                row.time = time;
                row.opacity = row.spark.opacity(time);
                &mut row.spark
            });
            Step { kept, births, remainder }
        });
    fn loom_fire_ember(time:f64,x:f64,y:f64,angle:f64,turn:u32,speed:u32,life:u32) -> Ember =
        Ember { spark: FireTimerSpark { position: Point::default(), velocity: Point::default(), birth: 0., lifetime: 0. }, time: 0., opacity: 0. },
        Ember { spark: FireTimerSpark::born(time, Point { x, y }, angle, turn, speed, life), time, opacity: 1. };
    fn loom_fire_opacity(ember:Ember,time:f64) -> f64 = 0., ember.spark.opacity(time);
}
