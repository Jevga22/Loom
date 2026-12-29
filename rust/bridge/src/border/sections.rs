use super::{guard, lend, lend_written};
use crate::{FAILED_ANSWER, LoomBridgeAnswer, bytes, keep};
use loom_runtime::controls::paging::sections::{self, Sections};
use std::sync::Mutex;

#[derive(Default)]
#[repr(C)]
struct Summary {
    count: isize,
    selected: isize,
    generation: isize,
    attached: usize,
    offset: f64,
}

fn apply<R>(id: u64, work: impl FnOnce(&mut Sections) -> R) -> Option<R> {
    crate::with(id, |lock: &Mutex<Sections>| {
        lock.lock().ok().map(|mut model| work(&mut model))
    })?
}

fn snapshot(id: u64) -> Option<Sections> {
    apply(id, |model| model.clone())
}

control_calls! {
    fn loom_sections_open(count:isize, selected:isize) -> LoomBridgeAnswer = FAILED_ANSWER,
        keep(|_| 0, || Some(Mutex::new(Sections::new(count, selected))));
    fn loom_sections_copy(id:u64) -> LoomBridgeAnswer = FAILED_ANSWER,
        keep(|_| 0, || snapshot(id).map(Mutex::new));
    fn loom_sections_equal(a:u64, b:u64) -> bool = false,
        a == b || snapshot(a).is_some_and(|lhs| apply(b, |rhs| lhs == *rhs) == Some(true));
    fn loom_sections_summary(id:u64) -> Summary = Summary::default(),
        apply(id, |model| Summary {
            count: model.count(), selected: model.selected(), generation: model.generation(),
            attached: model.attached().len(), offset: model.offset(),
        }).unwrap_or_default();
    fn loom_sections_order(id:u64, distance:usize, output:*mut usize, count:usize) -> usize = 0,
        lend_written(output, count, |output| {
            let output = output?;
            apply(id, |model| {
                let mut written = 0;
                for (slot, index) in output.iter_mut().zip(model.indices(distance)) {
                    *slot = index as usize;
                    written += 1;
                }
                written
            })
        }).unwrap_or(0);
    fn loom_sections_contains(id:u64, index:isize) -> bool = false,
        apply(id, |model| model.contains(index)).unwrap_or(false);
    fn loom_sections_placement(id:u64, index:isize) -> u8 = 0,
        apply(id, |model| model.placement(index) as u8).unwrap_or(0);
    fn loom_sections_x(id:u64, index:isize, width:f64, rtl:bool) -> f64 = 0.,
        apply(id, |model| model.x(index, width, rtl)).unwrap_or(0.);
    fn loom_sections_position(id:u64, width:f64) -> f64 = 0.,
        apply(id, |model| model.position(width)).unwrap_or(0.);
    fn loom_sections_neighbor(id:u64, delta:f64) -> isize = -1,
        apply(id, |model| model.neighbor(delta)).flatten().unwrap_or(-1);
    fn loom_sections_target(id:u64, width:f64, velocity:f64) -> isize = 0,
        apply(id, |model| model.target(width, velocity)).unwrap_or(0);
    fn loom_sections_slot(id:u64, index:isize) -> LoomBridgeAnswer = FAILED_ANSWER,
        bytes(|| apply(id, |model| model.slot(index).into_bytes()));
    fn loom_sections_index(id:u64, data:*const u8, count:usize) -> isize = -1,
        lend(data, count, |data| {
            let name = std::str::from_utf8(data?).ok()?;
            apply(id, |model| model.index_of_slot(name))?
        }).unwrap_or(-1);
    fn loom_sections_replace(id:u64, index:isize) -> () = (),
        { apply(id, |model| model.replace_content(index)); };
    fn loom_sections_attach(id:u64, index:isize, parked:bool) -> () = (),
        { apply(id, |model| model.attach(index, parked)); };
    fn loom_sections_detach(id:u64, index:isize) -> () = (),
        { apply(id, |model| model.detach(index)); };
    fn loom_sections_interrupt(id:u64) -> () = (),
        { apply(id, Sections::interrupt); };
    fn loom_sections_settle(id:u64) -> isize = 0,
        apply(id, Sections::begin_settle).unwrap_or(0);
    fn loom_sections_catch(id:u64, shown:f64, has_shown:bool, rtl:bool) -> () = (),
        { apply(id, |model| model.catch_settle(has_shown.then_some(shown), rtl)); };
    fn loom_sections_select(id:u64, index:isize) -> bool = false,
        apply(id, |model| model.select(index)).unwrap_or(false);
    fn loom_sections_center(id:u64) -> () = (),
        { apply(id, Sections::center); };
    fn loom_sections_restart(id:u64, count:isize, selected:isize) -> () = (),
        { apply(id, |model| model.restart(count, selected)); };
    fn loom_sections_track(id:u64, delta:f64, width:f64) -> isize = -1,
        apply(id, |model| model.track(delta, width)).flatten().unwrap_or(-1);
    fn loom_sections_mounts(stack:*mut usize, count:usize) -> () = (),
        { lend_written(stack, count, |stack| stack.map(sections::mounts)); };
    fn loom_sections_count(count:isize) -> isize = 1, sections::page_count(count);
    fn loom_sections_alpha(parked:bool) -> f64 = 1., sections::content_alpha(parked);
    fn loom_sections_preserve(detached:bool, running:bool) -> bool = false, sections::preserve_animation(detached, running);
    fn loom_sections_accessible(window:bool, attached:isize) -> bool = false, sections::accessibility_hit(window, attached);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DONE, free};

    #[test]
    fn a_copy_keeps_order_and_stamps_until_a_host_mutates_it() {
        let original = loom_sections_open(3, 1);
        assert_eq!(original.state, DONE);
        let id = original.id;
        loom_sections_attach(id, 1, false);
        loom_sections_replace(id, 1);
        let copy = loom_sections_copy(id);
        assert_eq!(copy.state, DONE);
        let other = copy.id;
        assert_ne!(id, other);
        assert!(loom_sections_equal(id, other));
        let name = b"page:1:1";
        assert_eq!(loom_sections_index(other, name.as_ptr(), name.len()), 1);
        loom_sections_replace(other, 1);
        assert!(!loom_sections_equal(id, other));
        assert_eq!(loom_sections_index(other, name.as_ptr(), name.len()), -1);
        assert_eq!(loom_sections_index(id, name.as_ptr(), name.len()), 1);
        assert_eq!(loom_sections_track(other, -40., 400.), 2);
        loom_sections_attach(other, 2, true);
        assert_eq!(loom_sections_summary(other).attached, 2);
        assert_eq!(loom_sections_summary(id).attached, 1);
        let mut order = [99; 3];
        assert_eq!(loom_sections_order(other, 0, order.as_mut_ptr(), 2), 2);
        assert_eq!(order, [2, 1, 99]);
        assert_eq!(loom_sections_order(other, 1, order.as_mut_ptr(), 1), 1);
        assert_eq!(order, [2, 1, 99]);
        assert!(free(other));
        assert!(free(id));
        assert_eq!(loom_sections_index(id, name.as_ptr(), name.len()), -1);
    }
}
