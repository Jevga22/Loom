use super::{guard, lend};

#[derive(Debug, Default, PartialEq)]
#[repr(C)]
struct Retention {
    evictions: usize,
    replace: bool,
    retain: bool,
}

fn retention(
    costs: &[i64],
    previous: isize,
    cost: i64,
    max_count: isize,
    max_cost: i64,
    evicting: bool,
) -> Retention {
    let limit = max_count.max(0) as usize;
    let mut bytes = i128::from(cost) + costs.iter().map(|&v| i128::from(v)).sum::<i128>();
    if !evicting && (costs.len() >= limit || bytes > i128::from(max_cost)) {
        return Retention::default();
    }
    let replaced = costs.get(previous as usize);
    let mut plan = Retention {
        replace: replaced.is_some(),
        retain: cost <= max_cost && limit > 0,
        ..Retention::default()
    };
    if !plan.retain {
        return plan;
    }
    let mut count = costs.len();
    if let Some(&old) = replaced {
        bytes -= i128::from(old);
        count -= 1;
    }
    for (index, &victim) in costs.iter().enumerate() {
        if count < limit && bytes <= i128::from(max_cost) {
            break;
        }
        if index != previous as usize {
            count -= 1;
            bytes -= i128::from(victim);
            plan.evictions += 1;
        }
    }
    plan
}

#[derive(Clone, Copy)]
#[repr(C)]
struct CacheLimits {
    file: usize,
    header: usize,
}

const LIMITS: CacheLimits = CacheLimits {
    file: 16 << 20,
    header: 256 << 10,
};

fn payload_size(header: usize, body: usize) -> Option<usize> {
    if !(1..=LIMITS.header).contains(&header) {
        return None;
    }
    body.checked_add(header + 4)
        .filter(|&size| size <= LIMITS.file)
}

fn header_size(prefix: &[u8], file: isize) -> Option<usize> {
    let length = u32::from_be_bytes(prefix.try_into().ok()?) as usize;
    let size = payload_size(length, 0)?;
    (size <= usize::try_from(file).ok()?).then_some(length)
}

fn suffix_length(name: &[u8], extension: &[u8]) -> Option<usize> {
    let base = name.strip_suffix(b".sig").unwrap_or(name);
    let key = base.strip_suffix(extension)?.strip_suffix(b".")?;
    Some(name.len() - key.len())
}

control_calls! {
    fn loom_prelude_suffix(name:*const u8, count:usize, extension:*const u8, length:usize) -> usize = 0,
        lend(name, count, |name| lend(extension, length, |extension| suffix_length(name?, extension?))).unwrap_or(0);
    fn loom_prelude_cache_limits() -> CacheLimits = LIMITS, LIMITS;
    fn loom_prelude_payload(header:usize, body:usize) -> usize = 0,
        payload_size(header, body).unwrap_or(0);
    fn loom_prelude_header(prefix:*const u8, count:usize, file:isize) -> usize = 0,
        lend(prefix, count, |bytes| header_size(bytes?, file)).unwrap_or(0);
    fn loom_prelude_retain(costs:*const i64, count:usize, previous:isize, cost:i64, max_count:isize, max_cost:i64, evicting:bool) -> Retention = Retention::default(),
        lend(costs, count, |values| match values {
            Some(values) => retention(values, previous, cost, max_count, max_cost, evicting),
            None if count == 0 => retention(&[], previous, cost, max_count, max_cost, evicting),
            None => Retention::default(),
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_is_checked_before_replacement_for_speculative_children() {
        let old = [2, 3];
        assert_eq!(retention(&old, 0, 2, 2, 7, false), Retention::default());
        assert_eq!(retention(&old, 1, 3, 3, 7, false), Retention::default());
        assert_eq!(
            retention(&old, 0, 2, 3, 7, false),
            Retention {
                evictions: 0,
                replace: true,
                retain: true
            }
        );
    }

    #[test]
    fn an_open_replaces_the_old_copy_even_when_nothing_can_be_retained() {
        let discard = Retention {
            replace: true,
            ..Retention::default()
        };
        assert_eq!(retention(&[4], 0, 7, 1, 5, true), discard);
        assert_eq!(retention(&[4], 0, 4, 0, 5, true), discard);
        assert_eq!(retention(&[4], -1, 7, 1, 5, true), Retention::default());
    }

    #[test]
    fn evict_the_shortest_prefix_of_other_documents_for_both_limits() {
        assert_eq!(retention(&[3, 3, 3], -1, 7, 8, 10, true).evictions, 2);
        assert_eq!(retention(&[3, 3, 3], -1, 0, 2, 10, true).evictions, 2);
        assert_eq!(retention(&[4, 1, 5], 0, 5, 3, 10, true).evictions, 1);
        assert_eq!(retention(&[2, 4, 3, 1], 1, 7, 4, 10, true).evictions, 2);
        assert_eq!(
            retention(&[i64::MAX], -1, 1, 2, i64::MAX, true).evictions,
            1
        );
        assert!(loom_prelude_retain(std::ptr::null(), 0, -1, 1, 1, 1, false).retain);
        assert!(!loom_prelude_retain(std::ptr::null(), 1, -1, 1, 1, 1, false).retain);
    }

    #[test]
    fn an_exact_fit_includes_the_length_prefix() {
        assert_eq!(payload_size(2, LIMITS.file - 6), Some(LIMITS.file));
        assert_eq!(payload_size(2, LIMITS.file - 5), None);
        assert_eq!(payload_size(2, usize::MAX), None);
        assert_eq!(payload_size(0, 0), None);
        assert_eq!(payload_size(usize::MAX, 0), None);
        assert_eq!(payload_size(LIMITS.header, 0), Some(4 + LIMITS.header));
        assert_eq!(payload_size(LIMITS.header + 1, 0), None);
    }

    #[test]
    fn a_header_is_a_bounded_big_endian_length_inside_the_file() {
        let prefix = [0, 1, 2, 3];
        assert_eq!(header_size(&prefix, 66055), Some(66051));
        assert_eq!(header_size(&prefix, 66054), None);
        assert_eq!(header_size(&prefix[..3], 66055), None);
        assert_eq!(header_size(&[0; 5], 1024), None);
        assert_eq!(header_size(&[0; 4], 1024), None);
        assert_eq!(header_size(&[0, 4, 0, 0], 1 << 20), Some(LIMITS.header));
        assert_eq!(header_size(&[0, 4, 0, 1], 1 << 20), None);
        assert_eq!(header_size(&[255; 4], isize::MAX), None);
        assert_eq!(header_size(&prefix, isize::MIN), None);
    }

    #[test]
    fn only_a_cache_file_or_its_sidecar_identifies_a_copy() {
        let suffix = |name: &str| suffix_length(name.as_bytes(), b"loomc");
        assert_eq!(suffix("0af.loomc"), Some(6));
        assert_eq!(suffix(".loomc"), Some(6));
        assert_eq!(suffix("0af.loomc.sig"), Some(10));
        assert_eq!(suffix("a.b.loomc.loomc.sig"), Some(10));
        for name in [
            "launch.index",
            "launch.index.sig",
            "0af.sig",
            "0af.loomc.tmp",
            "loomc",
            ".DS_Store",
            "x.loomc.sig.sig",
            "a.loomc\0",
        ] {
            assert_eq!(suffix(name), None);
        }
    }
}
