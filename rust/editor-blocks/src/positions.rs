use crate::{Block, BlockId, Document, Kind, Run};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Text,
    Language,
    Author,
    Title,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region<'a> {
    pub id: &'a BlockId,
    pub field: Field,
    pub start: usize,
    pub length: usize,
}

pub fn length(runs: &[Run]) -> usize {
    runs.iter().map(|run| loom_strings::utf16_count(&run.text)).sum()
}

fn total(blocks: &[Block]) -> usize {
    blocks.iter().map(Block::node_size).sum()
}

fn shows_author(runs: &[Run], author: &[Run]) -> bool {
    length(runs) > 0 || length(author) > 0
}

impl Block {
    pub fn node_size(&self) -> usize {
        match &self.kind {
            Kind::Paragraph(paragraph) => length(&paragraph.runs) + 2,
            Kind::Code { language, runs } => {
                language.as_deref().map_or(0, loom_strings::utf16_count) + length(runs) + 6
            }
            Kind::PullQuote { runs, author } => {
                let author = if shows_author(runs, author) { length(author) + 2 } else { 0 };
                length(runs) + 2 + author
            }
            Kind::Quote { collapsed: true, .. } => 3,
            Kind::Quote { children, .. } => total(children) + 2,
            Kind::Details { title, children, expanded } => {
                length(title) + 4 + if *expanded { total(children) } else { 0 }
            }
            Kind::Table(table) => {
                let cells = |row: &crate::Row| row.cells.iter().map(|cell| total(&cell.blocks) + 2).sum::<usize>();
                2 + table.rows.iter().map(|row| 2 + cells(row)).sum::<usize>()
            }
            Kind::Buttons { buttons, .. } => buttons.len().max(1) + 2,
            Kind::Media(media) => length(&media.caption) + 5,
            Kind::Group(group) => length(&group.caption) + 5,
        }
    }

    pub(crate) fn regions<'a, T>(&'a self, node: usize, visit: &mut impl FnMut(Region<'a>) -> Option<T>) -> Option<T> {
        let mut text = |field, start, length| visit(Region { id: &self.id, field, start, length });
        match &self.kind {
            Kind::Paragraph(paragraph) => text(Field::Text, node, length(&paragraph.runs)),
            Kind::Code { language, runs } => {
                let language = language.as_deref().map_or(0, loom_strings::utf16_count);
                text(Field::Language, node + 1, language)
                    .or_else(|| text(Field::Text, node + language + 3, length(runs)))
            }
            Kind::PullQuote { runs, author } => text(Field::Text, node, length(runs)).or_else(|| {
                shows_author(runs, author)
                    .then(|| text(Field::Author, node + length(runs) + 2, length(author)))
                    .flatten()
            }),
            Kind::Quote { collapsed: true, .. } | Kind::Buttons { .. } => None,
            Kind::Quote { children, .. } => regions(children, node, visit),
            Kind::Details { title, children, expanded } => text(Field::Title, node + 1, length(title))
                .or_else(|| expanded.then(|| regions(children, node + length(title) + 2, visit)).flatten()),
            Kind::Table(table) => {
                let mut base = node + 2;
                for row in &table.rows {
                    for cell in &row.cells {
                        if let found @ Some(_) = regions(&cell.blocks, base, visit) {
                            return found;
                        }
                        base += total(&cell.blocks) + 2;
                    }
                    base += 2;
                }
                None
            }
            Kind::Media(media) => text(Field::Text, node + 2, length(&media.caption)),
            Kind::Group(group) => text(Field::Text, node + 2, length(&group.caption)),
        }
    }

    fn find(&self, id: &BlockId) -> Option<&Block> {
        if self.id == *id {
            return Some(self);
        }
        match &self.kind {
            Kind::Quote { children, .. } | Kind::Details { children, .. } => {
                children.iter().find_map(|block| block.find(id))
            }
            Kind::Table(table) => table
                .rows
                .iter()
                .flat_map(|row| &row.cells)
                .flat_map(|cell| &cell.blocks)
                .find_map(|block| block.find(id)),
            _ => None,
        }
    }
}

fn regions<'a, T>(blocks: &'a [Block], base: usize, visit: &mut impl FnMut(Region<'a>) -> Option<T>) -> Option<T> {
    let mut before = base;
    for block in blocks {
        if let found @ Some(_) = block.regions(before + 1, visit) {
            return found;
        }
        before += block.node_size();
    }
    None
}

impl Document {
    pub fn size(&self) -> usize {
        total(&self.blocks)
    }

    pub fn block(&self, id: &BlockId) -> Option<&Block> {
        self.blocks.iter().find_map(|block| block.find(id))
    }

    pub fn node_starts(&self) -> impl Iterator<Item = (usize, &Block)> {
        crate::tree::starts(&self.blocks, 0)
    }

    pub fn block_at(&self, position: usize) -> Option<(usize, &Block)> {
        self.node_starts().take_while(|(start, _)| *start <= position).last()
    }

    pub fn regions(&self) -> Vec<Region<'_>> {
        let mut all = Vec::new();
        regions::<()>(&self.blocks, 0, &mut |region| {
            all.push(region);
            None
        });
        all
    }

    pub fn locate(&self, position: usize) -> Option<(Region<'_>, usize)> {
        let (start, block) = self.block_at(position)?;
        block.regions(start, &mut |region| {
            let offset = position.checked_sub(region.start)?;
            (offset <= region.length).then_some((region, offset))
        })
    }

    pub fn position(&self, id: &BlockId, field: Field, offset: usize) -> Option<usize> {
        regions(&self.blocks, 0, &mut |region| (region.field == field && region.id == id).then_some(region))
            .and_then(|region| (offset <= region.length).then_some(region.start + offset))
    }
}
