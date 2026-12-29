use crate::border::{Number, guard, lend_written};
use loom_motion::scheduler::Timed;

impl Number for Timed<usize> {}

#[derive(Default)]
#[repr(C)]
struct Schedule {
    ready: usize,
    ordered: usize,
    next: f64,
}

control_calls! {
    fn loom_commit_due(schedule:Schedule,count:usize,first:f64,now:f64) -> bool = false, {
        if count == 1 { first <= now } else { count != schedule.ordered || schedule.next <= now }
    };
    fn loom_commit_times(items:*mut Timed<usize>,count:usize,ordered:usize,now:f64,check:bool) -> Schedule = Schedule::default(), {
        lend_written(items, count, |items| {
            let Some(items) = items else { return Schedule::default() };
            let ready = Timed::batch(items, ordered, check.then_some(now));
            let next = items[ready..].iter().fold(f64::NAN, |time, item| time.min(item.due));
            Schedule { ready, ordered: count - ready, next }
        })
    };
}

#[test]
fn equal_deadlines_stay_ordered_across_a_restored_prefix() {
    let mut items = [7., 3., 2., 3., 9., 1.].map(|due| Timed { due, work: 0usize });
    for (index, item) in items.iter_mut().enumerate() {
        item.work = index;
    }
    let schedule = loom_commit_times(items.as_mut_ptr(), items.len(), 2, 3., true);
    assert_eq!(schedule.ready, 4);
    assert_eq!(schedule.ordered, 2);
    assert_eq!(schedule.next, 7.);
    assert_eq!(items.map(|item| item.work), [5, 2, 1, 3, 0, 4]);
    assert!(!loom_commit_due(schedule, 2, 7., 6.));
    assert!(loom_commit_due(Schedule::default(), 1, 6., 6.));
}
