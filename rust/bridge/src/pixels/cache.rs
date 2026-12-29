#[repr(C)]
#[derive(Clone, Copy)]
pub struct Policy {
    count: isize,
    bytes: isize,
    volatile: isize,
    idle: f64,
    grace: f64,
    park_after: f64,
    sweep: f64,
}

#[derive(Clone, Copy)]
struct Pressure {
    resident: bool,
    parked: bool,
}

impl Policy {
    fn pressure(self, count: isize, cost: isize, parked: isize) -> Pressure {
        Pressure {
            resident: count > self.count || cost > self.bytes,
            parked: parked > self.volatile,
        }
    }

    pub fn over_limit(self, count: isize, cost: isize, parked: isize) -> bool {
        let pressure = self.pressure(count, cost, parked);
        pressure.resident || pressure.parked
    }

    pub fn evictable(self, resident: bool, count: isize, cost: isize, parked: isize) -> bool {
        let pressure = self.pressure(count, cost, parked);
        if resident {
            pressure.resident
        } else {
            pressure.parked
        }
    }

    pub fn expired(self, used: f64, closed: Option<f64>, now: f64) -> bool {
        now - used >= self.idle || closed.is_some_and(|time| now - time >= self.grace)
    }

    pub fn can_park(self, sample: bool, rejected: bool) -> bool {
        self.park_after.is_finite() && !sample && !rejected
    }

    pub fn idle(self, used: f64, now: f64) -> bool {
        now - used >= self.park_after
    }

    pub fn due(
        self,
        earliest: f64,
        used: f64,
        closed: Option<f64>,
        purged: bool,
        parks: bool,
        now: f64,
    ) -> f64 {
        if purged {
            return 0.;
        }
        let mut due = earliest;
        let mut before = |time: f64| {
            let delay = time - now;
            if delay < due {
                due = delay;
            }
        };
        before(used + self.idle);
        if let Some(closed) = closed {
            before(closed + self.grace);
        }
        if parks {
            before(used + self.park_after);
        }
        due
    }

    pub fn delay(self, due: f64) -> f64 {
        let due = if due >= 0. { due } else { 0. };
        if due >= self.sweep { due } else { self.sweep }
    }

    pub fn exit(self, remaining: isize) -> u8 {
        if remaining > 0 {
            0
        } else if self.grace <= 0. {
            1
        } else {
            2
        }
    }
}

pub fn evicts(orphaned: bool, used: f64, other_orphaned: bool, other_used: f64) -> bool {
    if orphaned != other_orphaned {
        orphaned
    } else {
        used < other_used
    }
}

pub fn regions(lengths: &mut [isize], limit: isize) -> usize {
    if lengths.is_empty() {
        return 0;
    }
    let mut regions = 0;
    let mut bytes = 0i128;
    for index in 0..lengths.len() {
        let length = lengths[index] as i128;
        if index > 0 && bytes + length > limit as i128 {
            lengths[regions] = index as isize;
            regions += 1;
            bytes = 0;
        }
        bytes += length;
    }
    lengths[regions] = lengths.len() as isize;
    regions + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: Policy = Policy {
        count: 2,
        bytes: 100,
        volatile: 400,
        idle: 60.,
        grace: 15.,
        park_after: 30.,
        sweep: 5.,
    };

    #[test]
    fn pressure_and_eviction_are_specific_to_the_storage_tier() {
        assert!(!POLICY.over_limit(2, 100, 400));
        for (n, cost, parked, resident) in [
            (3, 100, 400, true),
            (2, 101, 400, true),
            (1, 50, 401, false),
        ] {
            assert!(POLICY.over_limit(n, cost, parked));
            assert!(POLICY.evictable(resident, n, cost, parked));
            assert!(!POLICY.evictable(!resident, n, cost, parked));
        }
        assert!(evicts(true, 9., false, 1.));
        assert!(!evicts(false, 1., true, 9.));
        assert!(evicts(false, 1., false, 2.));
        assert!(!evicts(true, 2., true, 2.));
    }

    #[test]
    fn idle_and_orphan_times_expire_independently() {
        assert!(!POLICY.expired(100., None, 159.));
        assert!(POLICY.expired(100., None, 160.));
        assert!(!POLICY.expired(100., Some(105.), 119.));
        assert!(POLICY.expired(100., Some(105.), 120.));
        assert_eq!(POLICY.exit(2), 0);
        assert_eq!(POLICY.exit(0), 2);
        assert_eq!(
            Policy {
                grace: 0.,
                ..POLICY
            }
            .exit(0),
            1
        );
    }

    #[test]
    fn the_first_sweep_accounts_for_purge_parking_grace_and_minimum_delay() {
        let due = |closed, purged, parks| POLICY.due(100., 100., closed, purged, parks, 110.);
        assert_eq!(due(None, false, false), 50.);
        assert_eq!(due(None, false, true), 20.);
        assert_eq!(due(Some(105.), false, true), 10.);
        assert_eq!(due(Some(105.), true, true), 0.);
        assert_eq!(POLICY.delay(-1.), 5.);
        assert_eq!(POLICY.delay(11.), 11.);
        assert_eq!(POLICY.due(-2., 100., Some(105.), false, true, 110.), -2.);
    }

    #[test]
    fn buffers_rejections_and_infinite_timeouts_suppress_parking() {
        assert!(POLICY.can_park(false, false));
        assert!(!POLICY.can_park(true, false));
        assert!(!POLICY.can_park(false, true));
        assert!(
            !Policy {
                park_after: f64::INFINITY,
                ..POLICY
            }
            .can_park(false, false)
        );
        assert!(!POLICY.idle(100., 129.));
        assert!(POLICY.idle(100., 130.));
    }

    #[test]
    fn packing_keeps_whole_entries_even_when_sums_do_not_fit_a_host_integer() {
        let pack = |input: &[isize], limit| {
            let mut data = input.to_vec();
            let count = regions(&mut data, limit);
            data.truncate(count);
            data
        };
        assert!(pack(&[], 10).is_empty());
        assert_eq!(pack(&[4, 6], 10), [2]);
        assert_eq!(pack(&[4, 6, 1], 10), [2, 3]);
        assert_eq!(pack(&[4, 7, 3, 1], 10), [1, 3, 4]);
        assert_eq!(pack(&[20, 1, 20], 10), [1, 2, 3]);
        assert_eq!(pack(&[isize::MAX, 1, isize::MAX], isize::MAX), [1, 2, 3]);
    }
}
