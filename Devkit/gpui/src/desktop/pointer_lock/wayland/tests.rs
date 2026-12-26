use super::{super::*, *};
use crate::desktop::wayland_queue::fake::{Request, announce, emit, receive};
use std::{
    net::Shutdown,
    os::unix::net::UnixStream,
    sync::mpsc::{self, Receiver, Sender},
    thread,
};
use wayland_client::protocol::{wl_compositor::WlCompositor, wl_display};
use wayland_protocols::wp::{pointer_constraints::zv1::client::zwp_pointer_constraints_v1, relative_pointer::zv1::client::zwp_relative_pointer_manager_v1};

const GLOBALS: [(&str, u32); 4] =
    [("wl_compositor", 6), ("wl_seat", 7), ("zwp_pointer_constraints_v1", 1), ("zwp_relative_pointer_manager_v1", 1)];
const HIDDEN: [u32; 4] = [41, 0, 0, 0];

struct Page;

delegate_noop!(Page: ignore WlRegistry);
delegate_noop!(Page: WlCompositor);
delegate_noop!(Page: ignore WlSurface);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Locks,
    Refuses,
    IsSilent,
    HasNoProtocols,
}

struct Desktop {
    socket: UnixStream,
    requests: Receiver<Request>,
    connection: Connection,
    lock: u32,
    motion: u32,
}

fn serve(mut socket: UnixStream, kind: Kind, requests: &Sender<Request>) -> Option<()> {
    let (mut registries, mut bound, mut surface) = (Vec::new(), [0; GLOBALS.len()], 0);
    loop {
        let (object, opcode, arguments) = receive(&mut socket)?;
        requests.send((object, opcode, arguments.clone())).ok()?;
        let last = arguments.last().copied().unwrap_or_default();
        match (object, opcode) {
            (1, wl_display::REQ_SYNC_OPCODE) if kind != Kind::IsSilent => emit(&socket, last, wl_callback::EVT_DONE_OPCODE, &[0]),
            (1, wl_display::REQ_GET_REGISTRY_OPCODE) => {
                registries.push(last);
                let count = if kind == Kind::HasNoProtocols { 2 } else { GLOBALS.len() };
                for (name, (interface, version)) in GLOBALS.into_iter().enumerate().take(count) {
                    announce(&socket, last, name as u32, interface, version);
                }
            }
            (registry, wl_registry::REQ_BIND_OPCODE) if registries.contains(&registry) => {
                bound[arguments[0] as usize] = last;
                if arguments[0] == 1 {
                    emit(&socket, last, wl_seat::EVT_CAPABILITIES_OPCODE, &[1]);
                }
            }
            (object, 0) if object == bound[0] => surface = last,
            (object, wl_seat::REQ_GET_POINTER_OPCODE) if object == bound[1] => emit(&socket, last, wl_pointer::EVT_ENTER_OPCODE, &[41, surface, 0, 0]),
            (object, zwp_pointer_constraints_v1::REQ_LOCK_POINTER_OPCODE) if object == bound[2] && kind == Kind::Locks => {
                emit(&socket, arguments[0], zwp_locked_pointer_v1::EVT_LOCKED_OPCODE, &[]);
            }
            _ => {}
        }
    }
}

impl Desktop {
    fn start(kind: Kind) -> Self {
        let (client, socket) = UnixStream::pair().unwrap();
        let (ask, requests) = mpsc::channel();
        let (server, end) = (socket.try_clone().unwrap(), socket.try_clone().unwrap());
        thread::spawn(move || {
            _ = thread::spawn(move || serve(server, kind, &ask)).join();
            _ = end.shutdown(Shutdown::Both);
        });
        let connection = Connection::from_socket(client).unwrap();
        let handle = connection.new_event_queue::<Page>().handle();
        let compositor: WlCompositor = connection.display().get_registry(&handle, ()).bind(0, 6, &handle, ());
        let surface = Some(compositor.create_surface(&handle, ()));
        DESK.set(Some(Desk { connection: connection.clone(), surface, scale: 2., client: None }));
        Self { socket, requests, connection, lock: 0, motion: 0 }
    }

    fn lock(&mut self) {
        assert!(loom_pointer_lock());
        let asked: Vec<Request> = self.requests.try_iter().collect();
        self.lock = asked.iter().rfind(|request| request.1 == zwp_pointer_constraints_v1::REQ_LOCK_POINTER_OPCODE && request.2.len() == 5).unwrap().2[0];
        self.motion = asked.iter().rfind(|request| request.1 == zwp_relative_pointer_manager_v1::REQ_GET_RELATIVE_POINTER_OPCODE && request.2.len() == 2).unwrap().2[0];
    }

    fn answers(&self) -> bool {
        let mut queue = self.connection.new_event_queue();
        self.connection.display().sync(&queue.handle(), 1);
        wait(&mut queue, &mut State::default(), Instant::now() + PATIENCE, |state| state.answer).is_some()
    }

    fn push(&self, dx: i32, dy: i32) {
        let [dx, dy] = [dx, dy].map(|way| (way * 256) as u32);
        emit(&self.socket, self.motion, zwp_relative_pointer_v1::EVT_RELATIVE_MOTION_OPCODE, &[0, 0, dx, dy, 0, 0]);
        assert!(self.answers());
    }

    fn hides(&self) -> bool {
        conceal();
        assert!(self.answers());
        self.requests.try_iter().any(|request| request.2 == HIDDEN)
    }
}

#[test]
fn a_locked_mouse_reports_its_way_in_pixels_until_it_is_let_go() {
    let mut desktop = Desktop::start(Kind::Locks);
    desktop.lock();
    assert!(!loom_pointer_lock());
    assert!(desktop.hides());
    assert!(starts_following() && !starts_following());
    assert!(!has_news());
    desktop.push(12, -7);
    desktop.push(3, 0);
    assert!(has_news());
    assert_eq!(loom_pointer_move(), LoomPointerMove { dx: 30., dy: -14. });
    assert_eq!(loom_pointer_move(), LoomPointerMove::default());

    loom_pointer_unlock();
    assert!(!loom_pointer_locked() && !is_held());
    assert!(desktop.answers());
    let asked: Vec<Request> = desktop.requests.try_iter().collect();
    assert!([desktop.lock, desktop.motion].iter().all(|object| asked.contains(&(*object, 0, vec![]))));
    assert!(!desktop.hides());
}

#[test]
fn a_lock_that_the_desktop_ends_brings_the_last_way() {
    let mut desktop = Desktop::start(Kind::Locks);
    desktop.lock();
    desktop.push(5, 0);
    emit(&desktop.socket, desktop.lock, zwp_locked_pointer_v1::EVT_UNLOCKED_OPCODE, &[]);
    desktop.push(90, 0);
    assert!(has_news() && loom_pointer_locked());
    assert_eq!(loom_pointer_move(), LoomPointerMove { dx: 10., dy: 0. });
    assert!(!loom_pointer_locked());

    desktop.lock();
    desktop.socket.shutdown(Shutdown::Both).unwrap();
    assert!(!desktop.answers());
    assert_eq!(loom_pointer_move(), LoomPointerMove::default());
    assert!(!loom_pointer_locked());
}

#[test]
fn a_desktop_that_does_not_lock_holds_a_click_up_once_at_most() {
    for (kind, limit) in [(Kind::Refuses, PATIENCE), (Kind::HasNoProtocols, PATIENCE), (Kind::IsSilent, PATIENCE * 2)] {
        let (_desktop, start) = (Desktop::start(kind), Instant::now());
        assert!(!lock() && !is_held());
        assert!(start.elapsed() < limit);
    }
}
