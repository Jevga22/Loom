use super::{LoomBridgeAnswer, bytes, frame::Writer};
use loom_compiler::PropKey;
#[cfg(test)]
use loom_compiler::Builtin;
#[cfg(test)]
use std::collections::HashMap;
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
};
#[cfg(test)]
use loom_runtime::document::{Document, Instruction};
#[cfg(test)]
use loom_runtime::model::{ExprId, PropertyValue};

fn take<'a>(input: &mut &'a [i32]) -> Option<&'a [i32]> {
    let (&count, rest) = input.split_first()?;
    let (values, rest) = rest.split_at_checked(usize::try_from(count).ok()?)?;
    *input = rest;
    Some(values)
}

#[repr(C)]
pub(crate) struct Arguments {
    take: usize,
    pad: usize,
}

pub(crate) fn arguments(parameters: usize, supplied: usize) -> Arguments {
    Arguments { take: supplied.min(parameters), pad: parameters.saturating_sub(supplied) }
}

pub(crate) fn asynchronous(exclusive: bool, actions: u32) -> bool {
    exclusive || actions & ((1 << 14) | (1 << 15) | (1 << 16)) != 0
}

#[test]
fn action_markers_include_exclusive_and_continuation_operations() {
    assert!(asynchronous(true, 0));
    assert!(!asynchronous(false, 0));
    for op in 0..=16 {
        assert_eq!(asynchronous(false, 1 << op), op >= 14);
    }
}

#[test]
fn host_arguments_follow_the_declared_parameter_count() {
    for count in 0..=16 {
        for supplied in 0..=18 {
            let plan = arguments(count, supplied);
            assert_eq!(plan.take + plan.pad, count);
            assert_eq!(plan.pad > 0, supplied < count);
            assert_eq!(plan.take, supplied.min(count));
        }
    }
}

#[repr(C)]
pub(crate) struct Uses {
    instructions: u32,
    actions: u32,
    builtin: u8,
    each: u8,
    high: u8,
}

pub(crate) fn version(requested: u16, uses: Uses, asynchronous: bool, shapes: bool, vectors: bool) -> u16 {
    use loom_runtime::document::instruction_version;
    let call = instruction_version(9, uses.builtin);
    let required = |version| match version {
        10 => uses.instructions & (1 << 18) != 0,
        9 => uses.high != 0,
        8 => call >= 8 || (uses.instructions & ((1 << 16) | (1 << 17))) != 0 || uses.actions & (1 << 16) != 0,
        7 => asynchronous || call >= 7 || instruction_version(15, uses.each) >= 7 || uses.actions & ((1 << 12) | (1 << 13)) != 0,
        6 => shapes,
        _ => true,
    };
    let mut v = requested;
    while !required(v) {
        v -= 1;
        if v == 5 && !vectors { return 4; }
    }
    v
}

#[test]
fn minimum_wire_version_respects_explicit_legacy_formats() {
    let blank = || Uses { instructions: 0, actions: 0, builtin: 0, each: 0, high: 0 };
    assert_eq!(version(10, blank(), false, false, false), 4);
    assert_eq!(version(5, blank(), false, false, false), 5);
    assert_eq!(version(10, blank(), false, false, true), 5);
    assert_eq!(version(10, blank(), false, true, false), 6);
    assert_eq!(version(10, blank(), true, false, false), 7);
    assert_eq!(version(10, Uses { each: 12, ..blank() }, false, false, false), 7);
    assert_eq!(version(10, Uses { builtin: 41, ..blank() }, false, false, false), 7);
    assert_eq!(version(10, Uses { builtin: 62, ..blank() }, false, false, false), 8);
    assert_eq!(version(10, Uses { actions: 1 << 16, ..blank() }, false, false, false), 8);
    assert_eq!(version(10, Uses { high: 1, ..blank() }, false, false, false), 9);
    assert_eq!(version(10, Uses { instructions: 1 << 18, ..blank() }, false, false, false), 10);
}

#[cfg(test)]
#[derive(PartialEq)]
enum Key<'a> {
    Path(Vec<&'a str>),
    Computed(ExprId, u8),
}

#[cfg(test)]
fn row_key<'a>(doc: &'a Document<'_>, key: PropertyValue, base: u8) -> Option<Key<'a>> {
    let PropertyValue::Expression(id) = key else {
        return None;
    };
    let program = &doc.program;
    let code = program
        .expressions
        .get(id.0 as usize)?
        .slice(&program.instructions)?;
    if let [Instruction::Local(at), tail @ ..] = code
        && *at == base
        && tail.iter().all(|op| matches!(op, Instruction::Field(_)))
    {
        let mut path = Vec::with_capacity(tail.len());
        for op in tail {
            let Instruction::Field(name) = op else {
                return None;
            };
            path.push(doc.constants.string(*name)?);
        }
        return Some(Key::Path(path));
    }
    let mut reads_row = false;
    for op in code {
        match *op {
            Instruction::Local(at) if at == base => reads_row = true,
            Instruction::Local(_)
            | Instruction::Slot(_)
            | Instruction::Host(..)
            | Instruction::Apply(..)
            | Instruction::Each(..) => return None,
            Instruction::Call(op, _) => {
                let builtin = *Builtin::ALL.get(op as usize)?;
                if builtin.needs_environment()
                    || matches!(builtin, Builtin::Plural | Builtin::Random)
                {
                    return None;
                }
            }
            _ => {}
        }
    }
    reads_row.then_some(Key::Computed(id, base))
}

#[cfg(test)]
pub(crate) fn lists(_: u64, source: &[u8]) -> LoomBridgeAnswer {
    bytes(|| {
        let doc = decode(source, DecodeProfile::Bundled).ok()?;
        let mut order = Vec::new();
        let mut targets = HashMap::new();
        let mut stack = vec![(doc.root, false)];
        let mut seen = vec![[false; 2]; doc.tree.nodes.len()];
        while let Some((id, lazy)) = stack.pop() {
            let node = doc.tree.node(id)?;
            if std::mem::replace(&mut seen[id.0 as usize][usize::from(lazy)], true) {
                continue;
            }
            if node.kind == 16 {
                let props = node.properties.slice(&doc.tree.properties)?;
                let prop = |key| props.iter().find(|p| p.key == key).map(|p| p.value);
                if let Some(target) = prop(39).and_then(|items| doc.list_source(items)) {
                    let key = prop(40).and_then(|value| row_key(&doc, value, node.locals));
                    match targets.entry(target) {
                        std::collections::hash_map::Entry::Vacant(entry) => {
                            order.push(target);
                            entry.insert((lazy, key));
                        }
                        std::collections::hash_map::Entry::Occupied(mut entry) => {
                            let (eligible, agreed) = entry.get_mut();
                            *eligible |= lazy;
                            if *agreed != key {
                                *agreed = None
                            }
                        }
                    }
                }
            }
            let children_lazy = match node.kind {
                13 | 33 => true,
                15 | 19 | 28 => lazy,
                _ => false,
            };
            for &child in node.children.slice(&doc.tree.children)?.iter().rev() {
                stack.push((child, children_lazy));
            }
        }
        let mut writer = Writer(Vec::new());
        let targets = order
            .into_iter()
            .filter_map(|target| {
                let (true, Some(key)) = targets.remove(&target)? else {
                    return None;
                };
                Some((target, key))
            })
            .collect::<Vec<_>>();
        writer.count(targets.len())?;
        for ((slot, field), key) in targets {
            writer.u32(slot.0)?;
            writer.byte(u8::from(field.is_some()))?;
            if let Some(field) = field {
                writer.string(field)?;
            }
            writer.byte(u8::from(matches!(key, Key::Path(_))))?;
            if let Key::Path(names) = key {
                writer.count(names.len())?;
                for name in names {
                    writer.string(name)?;
                }
            }
        }
        Some(writer.0)
    })
}

mod host_lists;
mod node_facts;
pub(crate) mod tables;

#[cfg(test)]
mod tests;
