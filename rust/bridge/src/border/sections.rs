use crate::{DONE, free, keep, with};
use loom_runtime::controls::paging::sections::Sections;
use std::sync::Mutex;

fn apply<R>(id: u64, work: impl FnOnce(&mut Sections) -> R) -> Option<R> {
    with(id, |lock: &Mutex<Sections>| {
        lock.lock().ok().map(|mut model| work(&mut model))
    })?
}

fn snapshot(id: u64) -> Option<Sections> {
    apply(id, |model| model.clone())
}

fn order(id: u64, distance: usize, output: &mut [isize]) -> usize {
    apply(id, |model| {
        let mut written = 0;
        for (slot, index) in output.iter_mut().zip(model.indices(distance)) {
            *slot = index;
            written += 1;
        }
        written
    })
    .unwrap()
}

#[test]
fn a_copy_keeps_order_and_stamps_until_a_host_mutates_it() {
    let original = keep(|_| 0, || Some(Mutex::new(Sections::new(3, 1))));
    assert_eq!(original.state, DONE);
    let id = original.id;
    apply(id, |model| model.attach(1, false));
    apply(id, |model| model.replace_content(1));
    let copy = keep(|_| 0, || snapshot(id).map(Mutex::new));
    assert_eq!(copy.state, DONE);
    let other = copy.id;
    assert_ne!(id, other);
    assert_eq!(snapshot(id), snapshot(other));
    let lookup = |key| apply(key, |model| model.index_of_slot("page:1:1")).flatten();
    assert_eq!(lookup(other), Some(1));
    apply(other, |model| model.replace_content(1));
    assert_ne!(snapshot(id), snapshot(other));
    assert_eq!(lookup(other), None);
    assert_eq!(lookup(id), Some(1));
    assert_eq!(apply(other, |model| model.track(-40., 400.)), Some(Some(2)));
    apply(other, |model| model.attach(2, true));
    assert_eq!(snapshot(other).unwrap().attached().len(), 2);
    assert_eq!(snapshot(id).unwrap().attached().len(), 1);
    let mut indices = [99; 3];
    assert_eq!(order(other, 0, &mut indices[..2]), 2);
    assert_eq!(indices, [2, 1, 99]);
    assert_eq!(order(other, 1, &mut indices[..1]), 1);
    assert_eq!(indices, [2, 1, 99]);
    assert!(free(other));
    assert!(free(id));
    assert_eq!(lookup(id), None);
}
