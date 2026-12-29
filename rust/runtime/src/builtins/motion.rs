use crate::binary::Constants;
use crate::display::timing::{MOST_FRAMES, timing};
use crate::model::Value::{self, *};
use crate::values::{Arena, Error, Result, Values};
use loom_motion::{SpringCurve, Timing, TimingCurve};

pub(super) fn call(c: &Constants<'_>, a: &mut Arena, name: &str, args: &[Value]) -> Result<Value> {
    let v = Values {
        constants: c,
        arena: a,
    };
    let number = |i: usize| args.get(i).and_then(|&n| v.double(n));
    let spring = |i: usize| Some(SpringCurve::new(number(i)?, number(i + 1)?));
    let value = match name {
        "motion.ease" => number(0).filter(|t| t.is_finite()).map(|t| {
            let curve = args.get(1).and_then(|&curve| timing(v, curve));
            TimingCurve::new(curve.unwrap_or(Timing::LINEAR).control_points()).value(t)
        }),
        "motion.springRemaining" => number(0).zip(spring(1)).map(|(t, s)| s.remaining(t)),
        "motion.springImpulse" => number(0).zip(spring(1)).map(|(t, s)| s.impulse(t)),
        "motion.springSettle" => number(0)
            .zip(number(1))
            .zip(spring(2))
            .map(|((far, near), s)| {
                s.settling_time(
                    far,
                    near,
                    number(4).unwrap_or(120.0),
                    number(5).unwrap_or(2.0),
                )
            }),
        "motion.springSamples" => {
            let count = args.get(4).and_then(|&n| v.integer(n));
            let duration = number(5).filter(|d| d.is_finite());
            let (Some(from), Some(to), Some(spring), Some(count), Some(duration)) =
                (number(0), number(1), spring(2), count, duration)
            else {
                return Ok(Null);
            };
            let last = count.clamp(2, MOST_FRAMES as i64) - 1;
            let at =
                |i: i64| to + (from - to) * spring.remaining(i as f64 / last as f64 * duration);
            let mut samples: Vec<_> = (0..last).map(at).chain([to]).map(Double).collect();
            if to.is_infinite() && !from.is_nan() {
                let invalid = if cfg!(any(target_os = "linux", target_os = "windows")) {
                    -f64::NAN
                } else {
                    f64::NAN
                };
                for sample in &mut samples {
                    if matches!(*sample, Double(n) if n.is_nan()) {
                        *sample = Double(invalid);
                    }
                }
            }
            return a.list(&samples);
        }
        _ => return Err(Error::Unsupported("standard library function")),
    };
    Ok(value.map_or(Null, Double))
}
