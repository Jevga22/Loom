use super::{super::*, *};
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use std::{os::fd::AsFd, thread, time::Duration};
use wayland_client::{
    globals::{GlobalList, GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer,
        wl_compositor::WlCompositor,
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
    },
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::XdgToplevel,
    xdg_wm_base::XdgWmBase,
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

const WIDTH: i32 = 1280;
const HEIGHT: i32 = 720;

#[derive(Default)]
struct Page {
    place: Option<(f64, f64)>,
    is_answered: bool,
}

struct Session {
    connection: Connection,
    globals: GlobalList,
    queue: EventQueue<Page>,
    page: Page,
    mouse: ZwlrVirtualPointerV1,
}

delegate_noop!(Page: WlCompositor);
delegate_noop!(Page: WlShmPool);
delegate_noop!(Page: ZwlrVirtualPointerManagerV1);
delegate_noop!(Page: ZwlrVirtualPointerV1);
delegate_noop!(Page: ignore WlSurface);
delegate_noop!(Page: ignore WlShm);
delegate_noop!(Page: ignore WlBuffer);
delegate_noop!(Page: ignore WlSeat);
delegate_noop!(Page: ignore XdgToplevel);
delegate_noop!(Page: ignore XdgWmBase);

impl Dispatch<WlRegistry, GlobalListContents> for Page {
    fn event(_: &mut Self, _: &WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WlCallback, ()> for Page {
    fn event(page: &mut Self, _: &WlCallback, _: wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        page.is_answered = true;
    }
}

impl Dispatch<XdgSurface, WlSurface> for Page {
    fn event(_: &mut Self, role: &XdgSurface, event: xdg_surface::Event, surface: &WlSurface, _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = event {
            role.ack_configure(serial);
            surface.commit();
        }
    }
}

impl Dispatch<WlPointer, ()> for Page {
    fn event(page: &mut Self, _: &WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_pointer::Event::Enter { surface_x, surface_y, .. } | wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                page.place = Some((surface_x, surface_y));
            }
            wl_pointer::Event::Leave { .. } => page.place = None,
            _ => {}
        }
    }
}

impl Session {
    fn start() -> Self {
        let connection = Connection::connect_to_env().unwrap();
        let (globals, queue) = registry_queue_init::<Page>(&connection).unwrap();
        let handle = queue.handle();
        let mice: ZwlrVirtualPointerManagerV1 = globals.bind(&handle, 1..=1, ()).unwrap();
        let mut session = Self { mouse: mice.create_virtual_pointer(None, &handle, ()), connection, globals, queue, page: Page::default() };
        session.settle();
        let seat: WlSeat = session.globals.bind(&handle, 1..=7, ()).unwrap();
        seat.get_pointer(&handle, ());
        session.settle();
        session
    }

    fn settle(&mut self) {
        for _ in 0..5 {
            self.connection.display().sync(&self.queue.handle(), ());
            let end = Instant::now() + PATIENCE * 4;
            wait(&mut self.queue, &mut self.page, end, |page| std::mem::take(&mut page.is_answered).then_some(())).expect("sway answers");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn open(&mut self) -> WlSurface {
        let handle = self.queue.handle();
        let compositor: WlCompositor = self.globals.bind(&handle, 1..=4, ()).unwrap();
        let shell: XdgWmBase = self.globals.bind(&handle, 1..=1, ()).unwrap();
        let shared: WlShm = self.globals.bind(&handle, 1..=1, ()).unwrap();
        let surface = compositor.create_surface(&handle, ());
        let role = shell.get_xdg_surface(&surface, &handle, surface.clone());
        role.get_toplevel(&handle, ());
        surface.commit();
        self.settle();
        let size = WIDTH * HEIGHT * 4;
        let memory = memfd_create("loom-page", MemfdFlags::CLOEXEC).unwrap();
        ftruncate(&memory, size as u64).unwrap();
        let pool = shared.create_pool(memory.as_fd(), size, &handle, ());
        surface.attach(Some(&pool.create_buffer(0, WIDTH, HEIGHT, WIDTH * 4, Format::Xrgb8888, &handle, ())), 0, 0);
        surface.damage(0, 0, WIDTH, HEIGHT);
        surface.commit();
        self.settle();
        surface
    }

    fn push(&mut self, dx: f64, dy: f64) {
        self.mouse.motion(0, dx, dy);
        self.mouse.frame();
        self.settle();
    }
}

#[test]
#[ignore = "requires a private sway and GPUI_TEST_ISOLATED_DISPLAY=$WAYLAND_DISPLAY"]
fn sway_locks_the_mouse_and_leaves_it_where_it_was() {
    assert_eq!(std::env::var("GPUI_TEST_ISOLATED_DISPLAY").unwrap(), std::env::var("WAYLAND_DISPLAY").unwrap());
    let mut session = Session::start();
    let surface = session.open();
    session.mouse.motion_absolute(0, 640, 360, WIDTH as u32, HEIGHT as u32);
    session.push(1., 0.);
    let (x, y) = session.page.place.expect("the mouse is over the window");
    DESK.set(Some(Desk { connection: session.connection.clone(), surface: Some(surface), scale: 2., client: None }));

    assert!(loom_pointer_lock());
    session.push(12., -7.);
    assert_eq!(loom_pointer_move(), LoomPointerMove { dx: 24., dy: -14. });
    session.push(-5000., 0.);
    assert_eq!(loom_pointer_move(), LoomPointerMove { dx: -10000., dy: 0. });
    assert_eq!(session.page.place, Some((x, y)));
    loom_pointer_unlock();
    session.settle();
    assert_eq!(session.page.place, Some((x, y)));
    session.push(10., 5.);
    assert_eq!(session.page.place, Some((x + 10., y + 5.)));
    leave();
}
