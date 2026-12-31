pub use loom_compiler::fixture::{Block, COMMANDS, Step, parse};

use crate::{Record, files, runner::steps, scenario::Scenarios};
use loom_compiler::syntax::Expr;
use std::{collections::BTreeMap, path::Path};

fn check_arguments(step: &Step, setup: bool) -> Result<(), String> {
    if step
        .arguments
        .iter()
        .all(|(_, e)| matches!(e, Expr::Literal(_)))
    {
        let args = steps::Args::read(step, &crate::runner::expression::Constant)?;
        if setup {
            args.validate(true)?;
            return args.string(0).map(|_| ());
        }
        return args.plan()?.check_target();
    }
    let keys: Vec<_> = step
        .arguments
        .iter()
        .filter_map(|(key, _)| key.as_deref())
        .collect();
    let count = step.arguments.len() - keys.len();
    steps::validate(&step.name, count, &keys, setup)
}

pub fn check(block: &Block) -> impl Iterator<Item = (u32, String)> + '_ {
    let mut errors: Vec<_> = loom_compiler::fixture::check(block).collect();
    for (i, step) in block.steps.iter().enumerate() {
        let name = step.name.as_str();
        let setup = matches!(name, "fixture" | "scenario");
        if (setup && i != 0) || (!setup && !COMMANDS.contains(&name)) {
            continue;
        }
        if let Err(message) = check_arguments(step, setup) {
            errors.push((step.line, message));
        }
    }
    errors.sort_by_key(|&(line, _)| line);
    errors.into_iter()
}

impl Scenarios {
    pub fn load(screen: &Path) -> Result<Self, String> {
        match Self::load_if_present(screen, |file| files::bytes(file, 2 << 20, true), Self::loom)? {
            Some(scenarios) => Ok(scenarios),
            None => Self::build(&Record::empty(), BTreeMap::new()),
        }
    }
    pub fn of_file(file: &Path) -> Result<Self, String> {
        Self::read(file, |file| files::bytes(file, 2 << 20, true), Self::loom)
    }
    pub fn loom(source: &str) -> Result<Self, String> {
        use crate::runner::expression::{Constant, evaluate};
        Self::parse(source, |expr| evaluate(expr, &Constant))
    }
}
