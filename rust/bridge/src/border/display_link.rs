use super::{guard, lend};
use loom_animation_clock::display::{self, Window};

control_calls! {
    fn loom_window_patience() -> f64 = 0.09, Window::PATIENCE;
    fn loom_window_timing() -> Window = Window::default(), Window::default();
    fn loom_window_refresh(clock:Window, period:f64) -> Window = clock, clock.refresh(period);
    fn loom_window_step(clock:Window, time:f64, fallback:bool) -> Window = clock, clock.advance(time, fallback);
    fn loom_window_target(clock:Window, now:f64) -> f64 = clock.target, clock.next_target(now);
    fn loom_window_gap(clock:Window, minimum:f32, maximum:f32, preferred:f32) -> f64 = 0.,
        clock.gap(minimum, maximum, preferred);
    fn loom_window_delay(clock:Window, last:f64, gap:f64, now:f64) -> f64 = 0.,
        clock.wait(last, gap, now);
    fn loom_window_fallback(clock:Window, now:f64, shortest:f64) -> bool = false,
        clock.fallback(now, shortest);

    fn loom_frames_interval(limit:f64) -> f64 = 0., display::interval(limit);
    fn loom_frames_ticks(interval:f64, rate:f64) -> f64 = rate, display::ticks(interval, rate);
    fn loom_frames_rate(intervals:*const f64, count:usize, top:f64) -> f64 = 60.,
        lend(intervals, count, |values| display::rate(values.unwrap_or_default(), top));
    fn loom_frames_model_time(host:f64, frame:f64) -> f64 = host, display::model_time(host, frame);
    fn loom_frames_due(last:f64, interval:f64, now:f64, elapsed:bool) -> bool = false,
        display::due(last, interval, now, elapsed);
    fn loom_frames_duration(last:f64, interval:f64, now:f64, vsync:f64, period:f64, elapsed:bool) -> f64 = period,
        display::duration(last, interval, now, vsync, period, elapsed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_list_uses_the_screen_and_an_unlimited_link_keeps_it() {
        assert_eq!(loom_frames_rate(std::ptr::null(), 0, 75.), 75.);
        let intervals = [loom_frames_interval(30.), loom_frames_interval(0.)];
        assert_eq!(loom_frames_rate(intervals.as_ptr(), 1, 120.), 30.);
        assert_eq!(loom_frames_rate(intervals.as_ptr(), 2, 120.), 120.);
    }
}
