use loom_render::scene_files::{self, Request as File};
use std::sync::Arc;

struct Request {
    page: u64,
    file: Arc<File>,
}

#[derive(Default)]
pub struct Ticket(u64);

impl Ticket {
    pub fn id(&self) -> u64 { self.0 }

    pub fn new(page: u64, file: Arc<File>) -> Self {
        Self(crate::keep(|_| 0, || Some(Request { page, file })).id)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        crate::free(self.0);
    }
}

pub fn deliver(id: u64, width: usize, height: usize, data: &[u8]) -> bool {
    crate::find::<Request>(id).is_some_and(|request| {
        (request.page == 0 || crate::is_kept(request.page))
            && scene_files::deliver(&request.file, width, height, data)
    })
}

#[test]
fn only_live_requests_can_consume_the_scene_budget() {
    use loom_render::scene_pictures::Trust;
    use std::sync::Mutex;
    let left = Arc::new(Mutex::new(8));
    let ticket = Ticket::new(0, Arc::new(File::new(false, Trust::App, left.clone())));
    let id = ticket.0;
    assert!(!deliver(id, usize::MAX, 1, &[255; 4]));
    assert!(!deliver(id, 2, 1, &[255; 4]));
    assert!(!deliver(id, 2, 1, &[255; 8]));
    assert!(deliver(id, 1, 1, &[255; 4]));
    assert!(!deliver(id, 1, 1, &[255; 4]));
    assert_eq!(*left.lock().unwrap(), 0);
    drop(ticket);
    assert!(crate::find::<Request>(id).is_none());
    assert!(!deliver(id, 1, 1, &[255; 4]));
}
