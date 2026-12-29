//! The live-reload logic of `Sources/LoomTools/Portable/LiveRegistry.swift`, `LiveChange.swift` and
//! `LiveSourceEvents.swift`: which sources a file change touches, rescans, revision subscriptions and the
//! retry of failed compiles. Scheduling (the checkout queue, the compile thread, file-system events) stays
//! with the host; the core here is synchronous and takes the clock as an argument.

mod appearance;
pub mod baseline;
mod events;
pub mod inputs;
pub(crate) mod paths;
mod poll;
mod registry;
mod revisions;
mod rules;

pub use appearance::{Appearance, Font};
pub use events::{MUST_SCAN_SUB_DIRS, SourceEvents, must_scan};
pub use paths::{delete_extension, directory_of, file_name, resolved_file};
pub use poll::Watch;
pub use registry::{
    CompileFailure, Compiler, LiveRegistry, ModuleSource, Options, Resolver,
    Strings,
};
pub use revisions::{LiveRevisions, Snapshot, Subscription};
pub use rules::{LiveChange, LiveRules};
