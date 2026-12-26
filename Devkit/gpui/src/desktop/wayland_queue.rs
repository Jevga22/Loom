use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    io::ErrorKind,
    time::{Duration, Instant},
};
use wayland_client::{EventQueue, backend::WaylandError};

#[cfg(test)]
pub mod fake;

pub const PATIENCE: Duration = Duration::from_millis(500);

fn unbroken<T>(result: Result<T, WaylandError>) -> Option<()> {
    match result {
        Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => Some(()),
        result => result.ok().map(drop),
    }
}

pub fn catch_up<S>(queue: &mut EventQueue<S>, state: &mut S) -> Option<()> {
    queue.dispatch_pending(state).ok()?;
    unbroken(queue.flush())
}

pub fn wait<S, T>(queue: &mut EventQueue<S>, state: &mut S, end: Instant, mut answer: impl FnMut(&mut S) -> Option<T>) -> Option<T> {
    loop {
        catch_up(queue, state)?;
        if let Some(answer) = answer(state) {
            return Some(answer);
        }
        let left = end.checked_duration_since(Instant::now())?;
        let Some(events) = queue.prepare_read() else { continue };
        let descriptor = events.connection_fd();
        let limit = Timespec::try_from(left).ok()?;
        if poll(&mut [PollFd::new(&descriptor, PollFlags::IN)], Some(&limit)).is_ok_and(|ready| ready > 0) {
            unbroken(events.read())?;
        }
    }
}
