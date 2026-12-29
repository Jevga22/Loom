pub use loom_compiler::fixture::{Block, COMMANDS, Step, check, parse};

use crate::{Record, files, scenario::Scenarios};
use std::{collections::BTreeMap, path::Path};

impl Scenarios {
    pub fn load(screen: &Path) -> Result<Self, String> {
        match Self::load_if_present(screen, |file| files::bytes(file, 2 << 20, true), Self::loom)? {
            Some(scenarios) => Ok(scenarios),
            None => Self::build(&Record::empty(), BTreeMap::new()),
        }
    }
    pub fn loom(source: &str) -> Result<Self, String> {
        use crate::runner::expression::{Constant, evaluate};
        Self::parse(source, |expr| evaluate(expr, &Constant))
    }
}
