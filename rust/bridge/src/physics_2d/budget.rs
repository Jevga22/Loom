use crate::{LoomBridgeAnswer, keep, with};
pub use loom_runtime::display::physics_plans::{Budget, BudgetInput, RunStats, Usage};
use loom_runtime::display::physics_plans::{Run, RunPause};
use std::sync::Mutex;

pub fn open() -> LoomBridgeAnswer {
    keep(|_| 0, || Some(Mutex::new(Run::default())))
}

pub fn stopped() -> RunStats {
    RunStats {
        pause: RunPause::Limit,
        ..Default::default()
    }
}

pub fn update(id: u64, action: impl FnOnce(&mut Run)) -> RunStats {
    with::<Mutex<Run>, _>(id, |held| {
        let mut run = held.lock().ok()?;
        action(&mut run);
        Some(run.stats)
    })
    .flatten()
    .unwrap_or_else(stopped)
}
