use super::read_bounded;
use ffmpeg_sidecar::command::FfmpegCommand;
use std::{
    thread,
    time::{Duration, Instant},
};

pub(super) fn command() -> FfmpegCommand {
    let mut command = FfmpegCommand::new();
    command
        .hide_banner()
        .args(["-loglevel", "quiet", "-nostdin", "-nostats", "-xerror"])
        .args(["-max_alloc", "134217728", "-protocol_whitelist", "file"])
        .args(["-max_streams", "8"]);
    command
}

pub(super) fn run(mut command: FfmpegCommand, limit: usize) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut child = command.spawn().ok()?;
    let stdout = child.take_stdout()?;
    let stderr = child.take_stderr()?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let output = thread::Builder::new().spawn(move || read_bounded(stdout, limit));
    let metadata = thread::Builder::new().spawn(move || read_bounded(stderr, 128 << 10));
    let success = loop {
        match child.as_inner_mut().try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if output.is_ok() && metadata.is_ok() && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(2));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let output = output.ok()?.join().ok()?;
    let metadata = metadata.ok()?.join().ok()?;
    success.then_some((output?, metadata?))
}
