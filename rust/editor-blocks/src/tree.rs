//! The questions `DocumentEditor` asks its tree of boxes. A stack is the list of blocks of the document, of a
//! quote or of a table cell.

use crate::positions::length;
use crate::{Block, BlockId, Document, Field, Kind, Run, Table};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Quote(usize),
    Cell(usize, usize, usize),
}

pub(crate) type Stack = Vec<Step>;

#[derive(Clone, Debug)]
pub(crate) struct Spot {
    pub stack: Stack,
    pub index: usize,
    pub start: usize,
    pub local: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Text {
    pub id: BlockId,
    pub field: Field,
    pub start: usize,
    pub length: usize,
}

impl Block {
    pub(crate) fn text_start(&self, node: usize) -> usize {
        match &self.kind {
            Kind::Code { language, .. } => node + language.as_deref().map_or(0, loom_strings::utf16_count) + 3,
            Kind::Media(_) | Kind::Group(_) => node + 2,
            _ => node,
        }
    }

    pub(crate) fn text_length(&self) -> usize {
        self.runs(Field::Text).map_or(0, |runs| length(runs))
    }

    pub(crate) fn runs(&self, field: Field) -> Option<&Vec<Run>> {
        match (&self.kind, field) {
            (Kind::Paragraph(paragraph), Field::Text) => Some(&paragraph.runs),
            (Kind::Code { runs, .. } | Kind::PullQuote { runs, .. }, Field::Text) => Some(runs),
            (Kind::PullQuote { author, .. }, Field::Author) => Some(author),
            (Kind::Details { title, .. }, Field::Title) => Some(title),
            (Kind::Media(media), Field::Text) => Some(&media.caption),
            (Kind::Group(group), Field::Text) => Some(&group.caption),
            _ => None,
        }
    }

    pub(crate) fn runs_mut(&mut self, field: Field) -> Option<&mut Vec<Run>> {
        match (&mut self.kind, field) {
            (Kind::Paragraph(paragraph), Field::Text) => Some(&mut paragraph.runs),
            (Kind::Code { runs, .. } | Kind::PullQuote { runs, .. }, Field::Text) => Some(runs),
            (Kind::PullQuote { author, .. }, Field::Author) => Some(author),
            (Kind::Details { title, .. }, Field::Title) => Some(title),
            (Kind::Media(media), Field::Text) => Some(&mut media.caption),
            (Kind::Group(group), Field::Text) => Some(&mut group.caption),
            _ => None,
        }
    }

    pub(crate) fn offset_of(&self, node: usize, position: usize, secondary: bool) -> Option<usize> {
        let mut texts = Vec::new();
        self.texts(node, &mut texts);
        if !matches!(self.kind, Kind::Paragraph(_)) && !secondary {
            texts.retain(|text| text.start == self.text_start(node));
            texts.truncate(1);
        }
        let text = texts.iter().find(|text| (text.start..=text.start + text.length).contains(&position))?;
        Some(position - text.start)
    }

    pub(crate) fn texts(&self, node: usize, into: &mut Vec<Text>) {
        self.regions::<()>(node, &mut |region| {
            into.push(Text { id: region.id.clone(), field: region.field, start: region.start, length: region.length });
            None
        });
    }
}

pub(crate) fn starts(blocks: &[Block], base: usize) -> impl Iterator<Item = (usize, &Block)> {
    blocks.iter().scan(base, |before, block| {
        let start = *before + 1;
        *before += block.node_size();
        Some((start, block))
    })
}

fn last_at(blocks: &[Block], base: usize, position: usize) -> Option<(usize, usize, &Block)> {
    starts(blocks, base)
        .enumerate()
        .take_while(|(_, (start, _))| *start <= position)
        .last()
        .map(|(index, (start, block))| (index, start, block))
}

fn cell_base(table: &Table, node: usize, row: usize, column: usize) -> usize {
    let total = |blocks: &[Block]| blocks.iter().map(Block::node_size).sum::<usize>() + 2;
    let before: usize =
        table.rows[..row].iter().map(|row| row.cells.iter().map(|cell| total(&cell.blocks)).sum::<usize>() + 2).sum();
    let inside: usize = table.rows[row].cells[..column].iter().map(|cell| total(&cell.blocks)).sum();
    node + 2 + before + inside
}

impl Document {
    pub(crate) fn highest_made_id(&self) -> u64 {
        fn highest(blocks: &[Block]) -> u64 {
            let number = |id: &BlockId| {
                let found = id.0.strip_prefix("new").and_then(|rest| rest.parse::<u64>().ok());
                found.filter(|number| *number < u64::MAX / 2).unwrap_or(0)
            };
            let inside = |block: &Block| match &block.kind {
                Kind::Quote { children, .. } | Kind::Details { children, .. } => highest(children),
                Kind::Table(table) => table
                    .rows
                    .iter()
                    .flat_map(|row| {
                        let cells = row.cells.iter().map(|cell| number(&cell.id).max(highest(&cell.blocks)));
                        cells.chain([number(&row.id)])
                    })
                    .max()
                    .unwrap_or(0),
                _ => 0,
            };
            blocks.iter().map(|block| number(&block.id).max(inside(block))).max().unwrap_or(0)
        }
        highest(&self.blocks)
    }

    pub(crate) fn stack(&self, stack: &[Step]) -> (&[Block], usize) {
        let mut blocks = self.blocks.as_slice();
        let mut base = 0;
        for step in stack {
            let index = match *step {
                Step::Quote(index) | Step::Cell(index, ..) => index,
            };
            let node = starts(blocks, base).nth(index).expect("a block of the stack").0;
            match (*step, &blocks[index].kind) {
                (Step::Quote(_), Kind::Quote { children, .. }) => (blocks, base) = (children, node),
                (Step::Cell(_, row, column), Kind::Table(table)) => {
                    blocks = &table.rows[row].cells[column].blocks;
                    base = cell_base(table, node, row, column);
                }
                _ => unreachable!("a stack goes through quotes and tables"),
            }
        }
        (blocks, base)
    }

    pub(crate) fn stack_mut(&mut self, stack: &[Step]) -> &mut Vec<Block> {
        let mut blocks = &mut self.blocks;
        for step in stack {
            blocks = match *step {
                Step::Quote(index) => match &mut blocks[index].kind {
                    Kind::Quote { children, .. } => children,
                    _ => unreachable!("a quote"),
                },
                Step::Cell(index, row, column) => match &mut blocks[index].kind {
                    Kind::Table(table) => &mut table.rows[row].cells[column].blocks,
                    _ => unreachable!("a table"),
                },
            };
        }
        blocks
    }

    pub(crate) fn starts_of(&self, stack: &[Step], index: usize) -> Option<(usize, usize)> {
        let (blocks, base) = self.stack(stack);
        let (node, block) = starts(blocks, base).nth(index)?;
        Some((node, block.text_start(node)))
    }

    pub(crate) fn at(&self, spot: &Spot) -> &Block {
        &self.stack(&spot.stack).0[spot.index]
    }

    pub(crate) fn top(&self, position: usize) -> Option<(usize, usize, &Block)> {
        last_at(&self.blocks, 0, position)
    }

    pub(crate) fn resolve(&self, position: usize) -> Option<Spot> {
        let spot = |index, start, local| Spot { stack: Stack::new(), index, start, local };
        let Some((index, start, block)) = self.top(position) else {
            return (!self.blocks.is_empty()).then(|| spot(0, 1, 0));
        };
        let (text, end) = (block.text_start(start), block.text_start(start) + block.text_length());
        if position > end {
            return Some(match self.blocks.get(index + 1) {
                Some(_) => spot(index + 1, start + block.node_size(), 0),
                None => spot(index, start, block.text_length()),
            });
        }
        Some(spot(index, start, position.saturating_sub(text)))
    }

    pub(crate) fn text(&self, position: usize) -> Option<(Text, usize)> {
        let (region, local) = self.locate(position)?;
        let text = Text { id: region.id.clone(), field: region.field, start: region.start, length: region.length };
        Some((text, local))
    }

    pub(crate) fn all_texts(&self) -> Vec<Text> {
        let mut texts = Vec::new();
        for (start, block) in starts(&self.blocks, 0) {
            block.texts(start, &mut texts);
        }
        texts
    }

    pub(crate) fn place_of(&self, id: &BlockId) -> Option<(Stack, usize)> {
        fn search(blocks: &[Block], id: &BlockId, stack: &mut Stack) -> Option<usize> {
            for (index, block) in blocks.iter().enumerate() {
                if block.id == *id {
                    return Some(index);
                }
                match &block.kind {
                    Kind::Quote { children, .. } => {
                        stack.push(Step::Quote(index));
                        if let Some(found) = search(children, id, stack) {
                            return Some(found);
                        }
                        stack.pop();
                    }
                    Kind::Table(table) => {
                        for (row, cells) in table.rows.iter().enumerate() {
                            for (column, cell) in cells.cells.iter().enumerate() {
                                stack.push(Step::Cell(index, row, column));
                                if let Some(found) = search(&cell.blocks, id, stack) {
                                    return Some(found);
                                }
                                stack.pop();
                            }
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        let mut stack = Stack::new();
        let index = search(&self.blocks, id, &mut stack)?;
        Some((stack, index))
    }

    pub(crate) fn active(&self, position: usize) -> Option<Spot> {
        if let Some(spot) = self.descend(Stack::new(), position) {
            return Some(spot);
        }
        if self.inside_quote(position) || self.inside_table(position) {
            return None;
        }
        let spot = self.resolve(position)?;
        let block = self.at(&spot);
        if matches!(block.kind, Kind::Table(_) | Kind::Quote { .. } | Kind::Buttons { .. }) {
            return None;
        }
        if let Some((text, _)) = self.text(position) {
            let mut own = Vec::new();
            block.texts(spot.start, &mut own);
            if text.start != block.text_start(spot.start) && own.iter().any(|one| one.start == text.start) {
                return None;
            }
        }
        Some(spot)
    }

    fn descend(&self, mut stack: Stack, position: usize) -> Option<Spot> {
        let (blocks, base) = self.stack(&stack);
        let (index, start, block) = last_at(blocks, base, position)?;
        if position > start && position < start + block.node_size() {
            match &block.kind {
                Kind::Quote { collapsed: false, .. } => {
                    stack.push(Step::Quote(index));
                    return self.descend(stack, position);
                }
                Kind::Table(table) => {
                    for (row, cells) in table.rows.iter().enumerate() {
                        for (column, cell) in cells.cells.iter().enumerate() {
                            let base = cell_base(table, start, row, column);
                            for (at, (node, child)) in starts(&cell.blocks, base).enumerate() {
                                if let Some(local) = child.offset_of(node, position, false) {
                                    stack.push(Step::Cell(index, row, column));
                                    return Some(Spot { stack, index: at, start: node, local });
                                }
                            }
                        }
                    }
                    return None;
                }
                _ => {}
            }
        }
        let local = block.offset_of(start, position, false)?;
        Some(Spot { stack, index, start, local })
    }

    fn inside(&self, position: usize, container: fn(&Kind) -> bool) -> bool {
        self.top(position)
            .is_some_and(|(_, start, block)| container(&block.kind) && block.offset_of(start, position, true).is_some())
    }

    pub(crate) fn inside_quote(&self, position: usize) -> bool {
        self.inside(position, |kind| matches!(kind, Kind::Quote { .. }))
    }

    pub(crate) fn inside_table(&self, position: usize) -> bool {
        self.inside(position, |kind| matches!(kind, Kind::Table(_)))
    }

    pub(crate) fn owning_stack(&self, position: usize) -> Option<Stack> {
        if let Some(spot) = self.active(position) {
            return Some(spot.stack);
        }
        let text = self.all_texts().into_iter().find(|t| (t.start..=t.start + t.length).contains(&position))?;
        self.place_of(&text.id).map(|(stack, _)| stack)
    }

    pub(crate) fn enclosing_quote(&self, position: usize) -> Option<(Stack, usize)> {
        let mut stack = Stack::new();
        let mut found = None;
        loop {
            let (blocks, base) = self.stack(&stack);
            let Some((index, start, block)) = last_at(blocks, base, position) else { return found };
            if position <= start || position >= start + block.node_size() {
                return found;
            }
            match &block.kind {
                Kind::Quote { collapsed, .. } => {
                    found = Some((stack.clone(), index));
                    if *collapsed {
                        return found;
                    }
                    stack.push(Step::Quote(index));
                }
                Kind::Table(table) => {
                    let inside = table.rows.iter().enumerate().find_map(|(row, cells)| {
                        cells.cells.iter().enumerate().find_map(|(column, cell)| {
                            let base = cell_base(table, start, row, column);
                            let end = base + cell.blocks.iter().map(Block::node_size).sum::<usize>();
                            (position > base && position <= end).then_some(Step::Cell(index, row, column))
                        })
                    });
                    match inside {
                        Some(step) => stack.push(step),
                        None => return found,
                    }
                }
                _ => return found,
            }
        }
    }

    pub(crate) fn button_row(&self, position: usize) -> Option<(Stack, usize, usize)> {
        let mut stack = Stack::new();
        loop {
            let (blocks, base) = self.stack(&stack);
            let (index, start, block) = last_at(blocks, base, position)?;
            match &block.kind {
                Kind::Buttons { .. } => {
                    return (position < start + block.node_size()).then_some((stack, index, start));
                }
                Kind::Quote { collapsed: false, .. } => stack.push(Step::Quote(index)),
                _ => return None,
            }
        }
    }

    pub(crate) fn pill(&self, position: usize) -> Option<(Stack, usize, usize)> {
        let (stack, index, start) = self.button_row(position)?;
        let size = self.stack(&stack).0[index].node_size();
        (position > start && position < start + size - 1).then(|| (stack, index, position - start - 1))
    }

    pub(crate) fn is_media_gap(&self, position: usize) -> bool {
        self.top(position).is_some_and(|(_, start, block)| start == position && matches!(block.kind, Kind::Media(_)))
    }

    pub(crate) fn button_rows(&self) -> Vec<(usize, usize)> {
        fn visit(blocks: &[Block], base: usize, rows: &mut Vec<(usize, usize)>) {
            for (start, block) in starts(blocks, base) {
                match &block.kind {
                    Kind::Buttons { buttons, .. } => rows.push((start, buttons.len())),
                    Kind::Quote { children, collapsed: false } => visit(children, start, rows),
                    _ => {}
                }
            }
        }
        let mut rows = Vec::new();
        visit(&self.blocks, 0, &mut rows);
        rows
    }

    /// Whether a text of a cell of the table that starts at `start` holds `position`.
    pub(crate) fn cell_contains(
        &self,
        start: usize,
        table: &Table,
        row: usize,
        column: usize,
        position: usize,
    ) -> bool {
        let base = cell_base(table, start, row, column);
        let blocks = &table.rows[row].cells[column].blocks;
        starts(blocks, base).any(|(node, block)| block.offset_of(node, position, true).is_some())
    }

    pub(crate) fn cell_start(&self, start: usize, table: &Table, row: usize, column: usize) -> Option<usize> {
        let cell = table.rows.get(row)?.cells.get(column)?;
        let mut texts = Vec::new();
        for (node, block) in starts(&cell.blocks, cell_base(table, start, row, column)) {
            block.texts(node, &mut texts);
        }
        texts.first().map(|text| text.start)
    }
}
