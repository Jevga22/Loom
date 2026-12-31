//! What a step answers, for an app that draws a copy of the blocks: the blocks that changed, the selection,
//! and the numbers nothing holds any more.

use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

use crate::{Block, BlockId, Document, Editor, Field, Kind, TableSelection};

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// The top-level blocks of the document. One that is not in it is gone.
    pub order: Vec<BlockId>,
    /// The top-level blocks that are new or differ from the last answer, whole.
    pub changed: Vec<Block>,
    pub anchor: usize,
    pub head: usize,
    pub marked: Option<(usize, usize)>,
    pub table_selection: Option<TableSelection>,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Numbers that no block, no kept undo step and no composition holds, and that no held number points to.
    pub freed: Vec<u32>,
}

/// What the app was told last.
#[derive(Default)]
pub(crate) struct Told {
    blocks: HashMap<BlockId, Block>,
    numbers: HashSet<u32>,
}

pub(crate) fn numbers_of(blocks: &[Block], into: &mut HashSet<u32>) {
    for block in blocks {
        for field in [Field::Text, Field::Author, Field::Title] {
            into.extend(block.runs(field).into_iter().flatten().map(|run| run.number));
        }
        match &block.kind {
            Kind::Buttons { buttons, .. } => into.extend(buttons),
            Kind::Quote { children, .. } | Kind::Details { children, .. } => numbers_of(children, into),
            Kind::Table(table) => {
                table.rows.iter().flat_map(|row| &row.cells).for_each(|cell| numbers_of(&cell.blocks, into));
            }
            _ => {}
        }
    }
}

impl Editor {
    /// Sets another document. It is no step of undo, and the steps before it are dropped: they replace blocks
    /// of the old document.
    pub(crate) fn open(&mut self, document: Document) {
        self.forget_steps();
        self.document = document;
        self.restart();
    }

    fn held_numbers(&mut self) -> HashSet<u32> {
        let mut held = HashSet::new();
        numbers_of(&self.document.blocks, &mut held);
        self.kept.retain(|step| step.strong_count() > 0);
        for step in self.kept.iter().filter_map(Weak::upgrade) {
            held.extend(step.iter().copied());
        }
        for blocks in self.waiting_blocks() {
            numbers_of(blocks, &mut held);
        }
        held.extend(self.typed_as);
        held.extend(self.marked.as_ref().map(|marked| marked.number));
        let empty = self.numbers.empty;
        held.extend([empty.paragraph, empty.code, empty.quote, empty.author, empty.caption]);
        // A number that another one points to stays.
        let mut pointed: Vec<u32> = held.iter().copied().collect();
        while let Some(number) = pointed.pop() {
            let attribute = self.numbers.attribute(number);
            for next in [attribute.next, attribute.without_link] {
                if held.insert(next) {
                    pointed.push(next);
                }
            }
        }
        held
    }

    /// The answer to the steps since the last one. The first answer gives the whole document.
    pub fn answer(&mut self) -> Answer {
        let order: Vec<BlockId> = self.document.blocks.iter().map(|block| block.id.clone()).collect();
        let mut changed = Vec::new();
        for block in &self.document.blocks {
            if self.told.blocks.get(&block.id) != Some(block) {
                self.told.blocks.insert(block.id.clone(), block.clone());
                changed.push(block.clone());
            }
        }
        if self.told.blocks.len() > order.len() {
            let present: HashSet<&BlockId> = order.iter().collect();
            self.told.blocks.retain(|id, _| present.contains(id));
        }
        let held = self.held_numbers();
        let mut freed: Vec<u32> = self.told.numbers.difference(&held).copied().collect();
        freed.sort_unstable();
        freed.iter().for_each(|number| self.numbers.remove(*number));
        self.told.numbers = held;
        Answer {
            order,
            changed,
            anchor: self.anchor,
            head: self.head,
            marked: self.marked(),
            table_selection: self.table_selection.clone(),
            can_undo: self.can_undo(),
            can_redo: self.can_redo(),
            freed,
        }
    }
}

/// The numbers of the blocks a step of undo keeps. They live as long as the step does.
pub(crate) type Kept = Vec<Weak<Vec<u32>>>;

pub(crate) fn keep(kept: &mut Kept, blocks: &[Block]) -> Rc<Vec<u32>> {
    let mut numbers = HashSet::new();
    numbers_of(blocks, &mut numbers);
    let numbers = Rc::new(numbers.into_iter().collect::<Vec<_>>());
    kept.push(Rc::downgrade(&numbers));
    numbers
}
