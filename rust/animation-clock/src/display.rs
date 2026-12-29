use crate::swift::{max, min};

pub fn interval(limit: f64) -> f64 {
    if limit.is_finite() && limit > 0. {
        1. / limit
    } else {
        0.
    }
}

pub fn ticks(interval: f64, rate: f64) -> f64 {
    rate / max(1., (rate * interval * 0.9 - 1e-9).ceil())
}

pub fn rate(intervals: &[f64], top: f64) -> f64 {
    if !top.is_finite() || top <= 0. {
        return 60.;
    }
    if intervals.is_empty() || intervals.iter().any(|v| !v.is_finite() || *v <= 0.) {
        return top;
    }
    let wanted: Vec<_> = intervals.iter().map(|&v| ticks(v, top)).collect();
    let fastest = wanted.iter().copied().fold(0., max);
    if !fastest.is_finite() || fastest <= 0. {
        return top;
    }
    let limit = (top / fastest).ceil().clamp(1., 4096.) as u32;
    for divisor in (2..=limit).rev() {
        let rate = top / f64::from(divisor);
        if intervals
            .iter()
            .zip(&wanted)
            .all(|(&interval, &needed)| ticks(interval, rate) >= needed - 1e-9)
        {
            return rate;
        }
    }
    top
}

pub fn model_time(host: f64, frame: f64) -> f64 {
    if frame > 0. && (host - frame).abs() < 0.25 {
        frame
    } else {
        host
    }
}

pub fn due(last: f64, interval: f64, now: f64, elapsed: bool) -> bool {
    if last > 0. {
        (interval <= 0. || now - last >= interval * 0.9) && (!elapsed || now > last)
    } else {
        true
    }
}

pub fn duration(last: f64, interval: f64, now: f64, vsync: f64, period: f64, elapsed: bool) -> f64 {
    if elapsed && last > 0. {
        min(now - last, interval + 0.1)
    } else if interval > 0. {
        interval
    } else if elapsed && vsync > 0. {
        vsync
    } else {
        period
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Window {
    pub rate: isize,
    pub refresh: f64,
    pub period: f64,
    pub beat: f64,
    pub target: f64,
    pub stepped: f64,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            rate: 60,
            refresh: 0.,
            period: 1. / 60.,
            beat: f64::NEG_INFINITY,
            target: f64::NEG_INFINITY,
            stepped: 0.,
        }
    }
}

impl Window {
    pub const PATIENCE: f64 = 0.09;

    pub fn refresh(mut self, period: f64) -> Self {
        let rate = (1. / period).round();
        if period > 0. && period.is_finite() && rate < isize::MAX as f64 {
            self.rate = (rate as isize).max(1);
            self.refresh = period;
            self.period = period;
        } else {
            self.refresh = 0.;
            self.period = 1. / self.rate as f64;
        }
        self
    }

    fn even(self, time: f64) -> f64 {
        let elapsed = time - self.beat;
        if !(elapsed < 1.) {
            return time;
        }
        let next =
            self.beat + max(1., (elapsed / self.period + 0.2).round()) * self.period * (1. + 1e-6);
        let late = time - next;
        let even = if late > 0. {
            next + late * 0.2
        } else if late < self.period * -0.4 {
            next - self.period * 0.08
        } else {
            next
        };
        if even - time < self.period {
            even
        } else {
            max(self.beat, time)
        }
    }

    pub fn advance(mut self, time: f64, fallback: bool) -> Self {
        self.stepped = time;
        self.beat = if fallback {
            max(self.beat, time)
        } else if self.refresh > 0. {
            self.refresh = max(self.refresh, 1. / self.rate as f64);
            self.period = self.refresh;
            self.even(time)
        } else {
            time
        };
        self.target = self.next_target(self.beat);
        self
    }

    pub fn next_target(self, now: f64) -> f64 {
        max(self.target, now + self.period)
    }

    pub fn gap(self, minimum: f32, maximum: f32, preferred: f32) -> f64 {
        if !(preferred > 0.) {
            return 0.;
        }
        let ratio = self.rate as f64 / f64::from(preferred);
        let whole = ratio.round();
        let spacing = if minimum == maximum && whole >= 1. && (ratio - whole).abs() < 1e-3 {
            whole as isize
        } else {
            let least = ((ratio * 0.9 - 1e-9).ceil() as isize).max(1);
            if least > 1 && (self.rate as f32) / (least as f32) < minimum * 0.95 {
                least - 1
            } else {
                least
            }
        };
        if spacing <= 1 {
            0.
        } else if self.refresh > 0. {
            (spacing as f64 - 0.5) * self.refresh
        } else {
            0.9 / f64::from(preferred) + 1e-7
        }
    }

    pub fn wait(self, last: f64, gap: f64, now: f64) -> f64 {
        if gap == 0. {
            0.
        } else {
            max(0., last + gap - self.refresh * 0.1 + 0.004 - now)
        }
    }

    pub fn fallback(self, time: f64, shortest: f64) -> bool {
        time - self.stepped >= max(Self::PATIENCE * 0.95, shortest + Self::PATIENCE / 2.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_list_uses_the_screen_and_an_unlimited_link_keeps_it() {
        assert_eq!(rate(&[], 75.), 75.);
        let intervals = [interval(30.), interval(0.)];
        assert_eq!(rate(&intervals[..1], 120.), 30.);
        assert_eq!(rate(&intervals, 120.), 120.);
    }

    #[test]
    fn only_use_a_slower_rate_if_all_links_keep_their_ticks() {
        assert_eq!(rate(&[1. / 25.], 120.), 24.);
        assert_eq!(rate(&[1. / 25.], 60.), 20.);
        assert_eq!(rate(&[1. / 60., 1. / 30.], 120.), 60.);
        assert_eq!(rate(&[1. / 60., 1. / 25.], 120.), 120.);
        for top in [24., 59.94, 60., 90., 120., 144., 240.] {
            for fps in 1..=165 {
                let intervals = [1. / f64::from(fps), 1. / f64::from(fps + 13)];
                let actual = rate(&intervals, top);
                for dt in intervals {
                    assert!(ticks(dt, actual) >= ticks(dt, top) - 1e-9);
                }
            }
        }
    }

    #[test]
    fn a_bad_link_or_an_unknown_refresh_never_stops_the_clock() {
        assert_eq!(rate(&[], 90.), 90.);
        for limit in [0., -1., f64::INFINITY, f64::NAN] {
            assert_eq!(interval(limit), 0.);
            assert_eq!(rate(&[limit, 1. / 60.], 120.), 120.);
            assert_eq!(rate(&[1. / 60.], limit), 60.);
        }
        assert_eq!(rate(&[1e20], 120.), 120. / 4096.);
        assert_eq!(rate(&[f64::MAX], 120.), 120.);
        assert_eq!(rate(&[1. / 60., 86400.], 120.), 60.);
    }

    #[test]
    fn nominal_and_elapsed_links_disagree_only_on_repeated_or_late_ticks() {
        assert!(due(0., 0., 0., true));
        assert!(!due(10., 0., 10., true));
        assert!(due(10., 0., 10., false));
        assert!(!due(1., 0.01, 1.008, true));
        assert!(due(1., 0.01, 1.0091, true));
        assert_eq!(duration(0., 0., 2., 0.015, 0.02, true), 0.015);
        assert_eq!(duration(0., 0., 2., 0., 0.02, true), 0.02);
        assert_eq!(duration(0., 0., 2., 0.015, 0.02, false), 0.02);
        assert_eq!(duration(1., 0.05, 3., 0.015, 0.02, false), 0.05);
        assert_eq!(duration(1., 0.05, 3., 0.015, 0.02, true), 0.05 + 0.1);
        assert_eq!(duration(1., 0.05, 1.125, 0.015, 0.02, true), 0.125);
    }

    #[test]
    fn a_recent_frame_supplies_model_time() {
        assert_eq!(model_time(2., 2.125), 2.125);
        assert_eq!(model_time(2., 1.75), 2.);
        assert_eq!(model_time(0.1, 0.), 0.1);
    }
    #[test]
    fn a_missing_or_unrepresentable_refresh_keeps_the_known_rate() {
        let window = Window::default().refresh(1. / 120.);
        for invalid in [
            0.,
            -1.,
            f64::NAN,
            f64::INFINITY,
            f64::MIN_POSITIVE,
            f64::from_bits(1),
        ] {
            let sample = window.refresh(invalid);
            assert_eq!(sample.rate, 120);
            assert_eq!(sample.refresh, 0.);
            assert_eq!(sample.period, 1. / 120.);
        }
        assert_eq!(window.refresh(1. / 59.94).rate, 60);
        assert_eq!(window.refresh(2.).rate, 1);
    }

    #[test]
    fn unknown_and_known_periods_use_their_own_wake_margins() {
        let mut w = Window::default();
        assert_eq!(w.gap(60., 60., 60.), 0.);
        assert_eq!(w.gap(30., 30., 30.), 0.9 / 30. + 1e-7);
        assert_eq!(w.wait(1., 0., 0.), 0.);
        w = w.refresh(1. / 120.).advance(5., false);
        let gap = w.gap(30., 30., 30.);
        assert_eq!(gap, 3.5 * (1. / 120.));
        assert_eq!(w.wait(1., gap, 1.), 1. + gap - w.period * 0.1 + 0.004 - 1.);
        assert_eq!(w.wait(1., gap, 2.), 0.);
        assert_eq!(w.gap(59., 90., 59.), 1.5 * w.period);
        assert_eq!(w.gap(0., 0., 0.), 0.);
    }

    #[test]
    fn window_ticks_smooth_jitter_without_rewinding_the_next_target() {
        let period = 1. / 120.;
        let w = Window::default().refresh(period).advance(1., false);
        assert_eq!(w.target, 1. + period);
        let next = 1. + period * (1. + 1e-6);
        let late = w.advance(1.01, false);
        assert_eq!(late.beat, next + (1.01 - next) * 0.2);
        let early = w.advance(1.001, false);
        assert_eq!(early.beat, next - period * 0.08);
        assert!(early.target > w.target);
        let back = early.advance(0.9, true);
        assert_eq!(back.target, early.target);
        assert_eq!(back.beat, early.beat);
        assert_eq!(back.advance(10., false).beat, 10.);
    }

    #[test]
    fn a_window_waits_for_its_shortest_gap_before_using_the_fallback() {
        let w = Window::default().advance(1., false);
        assert!(!w.fallback(1.08, 0.));
        assert!(w.fallback(1.09, 0.));
        assert!(!w.fallback(1.09, 0.2));
        assert!(w.fallback(1.25, 0.2));
    }
}
