#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Update {
    pub enabled: bool,
    pub recycle: bool,
    pub host_changed: bool,
}

pub fn update(existing: Option<f64>, spacing: f64, has_factory: bool, has_host: bool) -> Update {
    let enabled = spacing >= 0. && has_factory && has_host;
    let recycle = existing.is_some_and(|old| !enabled || old != spacing);
    let host_changed = recycle && (existing.is_some_and(|old| old > 0.) || (enabled && spacing > 0.));
    Update { enabled, recycle, host_changed }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recycling_invalidates_the_host_if_either_active_group_blends() {
        for (old, next, factory, host, expected) in [
            (None, 0.5, true, true, (true, false, false)),
            (Some(0.5), 0.5, true, true, (true, false, false)),
            (Some(0.5), 0.75, true, true, (true, true, true)),
            (Some(0.), 0.5, true, true, (true, true, true)),
            (Some(0.5), 0., true, true, (true, true, true)),
            (Some(0.), -0., true, true, (true, false, false)),
            (Some(0.), 0.5, false, true, (false, true, false)),
            (Some(0.5), 0.5, true, false, (false, true, true)),
            (Some(0.), -1., true, true, (false, true, false)),
            (Some(0.5), f64::NAN, true, true, (false, true, true)),
        ] {
            let result = update(old, next, factory, host);
            assert_eq!((result.enabled, result.recycle, result.host_changed), expected);
        }
    }
}
