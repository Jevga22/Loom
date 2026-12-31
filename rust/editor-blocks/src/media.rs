//! Media and media groups, button rows, and the things inside a text that are one letter: emoji, formulas
//! and buttons. The app makes their numbers.

use crate::editor::Joins;
use crate::positions::length;
use crate::runs::slice;
use crate::tree::{Stack, Text};
use crate::{Block, BlockId, ButtonAlignment, Editor, Field, Group, GroupKind, Kind, Media, MediaKind, Paragraph};

const MOST_IN_A_GROUP: usize = 10;
const ATOM: &str = "\u{fffc}";

impl Editor {
    pub fn number_at(&self, position: usize) -> Option<u32> {
        let (region, local) = self.document.text(position)?;
        let runs = self.document.block(&region.id)?.runs(region.field)?;
        crate::runs::number_at(runs, local)
    }

    pub(crate) fn insert_media(&mut self, kind: MediaKind, media_id: String) {
        let media = Media { kind, media_id, display_width: None, height: None, caption: Vec::new(), spoiler: false };
        self.insert_captioned(Kind::Media(media));
    }

    pub(crate) fn insert_group(&mut self, kind: GroupKind, mut media_ids: Vec<String>) {
        if media_ids.is_empty() {
            return;
        }
        media_ids.truncate(MOST_IN_A_GROUP);
        let spoilers = vec![false; media_ids.len()];
        self.insert_captioned(Kind::Group(Group { kind, media_ids, caption: Vec::new(), spoilers }));
    }

    fn insert_captioned(&mut self, kind: Kind) {
        if self.document.blocks.is_empty() {
            return;
        }
        self.editing(Joins::Nothing, true, |editor| {
            let Some(spot) = editor.document.resolve(editor.head) else { return };
            let block = Block { id: editor.new_id(), kind };
            let index = editor.insert_block(&Stack::new(), block, spot.index, spot.local, false);
            editor.place_in(&Stack::new(), index, 0);
        });
    }

    /// Puts a block at an offset of the block at `index`, splitting a paragraph; answers where it went.
    fn insert_block(&mut self, stack: &Stack, block: Block, index: usize, offset: usize, over_empty: bool) -> usize {
        let at = self.document.stack(stack).0[index].clone();
        if let Kind::Paragraph(paragraph) = &at.kind
            && offset > 0
            && offset < length(&paragraph.runs)
        {
            let runs = |from, to| Paragraph { runs: slice(&paragraph.runs, from, to), ..paragraph.clone() };
            let upper = Block { id: at.id.clone(), kind: Kind::Paragraph(runs(0, offset)) };
            let lower = runs(offset, length(&paragraph.runs));
            let lower = Block { id: self.new_id(), kind: Kind::Paragraph(lower) };
            self.document.stack_mut(stack).splice(index..=index, [upper, block, lower]);
            return index + 1;
        }
        if over_empty && at.text_length() == 0 {
            self.document.stack_mut(stack)[index] = block;
            return index;
        }
        let index = if offset == 0 { index } else { index + 1 };
        self.document.stack_mut(stack).insert(index, block);
        index
    }

    fn top_index(&self, id: &BlockId) -> Option<usize> {
        self.document.blocks.iter().position(|block| block.id == *id)
    }

    fn group(&self, id: &BlockId) -> Option<(usize, &Group)> {
        let index = self.top_index(id)?;
        match &self.document.blocks[index].kind {
            Kind::Group(group) => Some((index, group)),
            _ => None,
        }
    }

    fn change_group(&mut self, index: usize, change: impl FnOnce(&mut Group)) {
        self.editing(Joins::Nothing, false, |editor| {
            if let Kind::Group(group) = &mut editor.document.blocks[index].kind {
                change(group);
            }
        });
    }

    pub(crate) fn select_tile(&mut self, id: BlockId, tile: usize) {
        let chosen = Some((id.clone(), tile));
        self.tile = if self.tile == chosen { None } else { chosen };
        let start = self.group(&id).and_then(|(index, _)| self.document.starts_of(&[], index));
        if let Some((node, _)) = start {
            self.place(node);
        }
    }

    pub(crate) fn remove_tile(&mut self, id: &BlockId, tile: usize) {
        let Some((index, group)) = self.group(id) else { return };
        let count = group.media_ids.len();
        if tile >= count {
            return;
        }
        self.tile = None;
        if count <= 1 {
            return self.editing(Joins::Nothing, false, |editor| editor.delete_media(index));
        }
        self.change_group(index, |group| {
            group.media_ids.remove(tile);
            group.spoilers.remove(tile);
        });
    }

    pub(crate) fn remove_media(&mut self, id: &BlockId) {
        let Some(index) = self.top_index(id) else { return };
        if matches!(self.document.blocks[index].kind, Kind::Media(_) | Kind::Group(_)) {
            self.editing(Joins::Nothing, false, |editor| editor.delete_media(index));
        }
    }

    pub(crate) fn add_to_group(&mut self, id: &BlockId, media_ids: Vec<String>) {
        let Some((index, _)) = self.group(id) else { return };
        if media_ids.is_empty() {
            return;
        }
        self.change_group(index, |group| {
            group.media_ids.extend(media_ids);
            group.media_ids.truncate(MOST_IN_A_GROUP);
            group.spoilers.resize(group.media_ids.len(), false);
        });
    }

    pub(crate) fn set_group_kind(&mut self, id: &BlockId, kind: GroupKind) {
        let Some((index, group)) = self.group(id) else { return };
        if group.kind != kind {
            self.change_group(index, |group| group.kind = kind);
        }
    }

    /// Another file for a media block, or for one tile of a group.
    pub(crate) fn replace_media(&mut self, id: &BlockId, tile: Option<usize>, media_id: String) {
        let Some(index) = self.top_index(id) else { return };
        let known = match &self.document.blocks[index].kind {
            Kind::Media(_) => tile.is_none(),
            Kind::Group(group) => tile.is_some_and(|tile| tile < group.media_ids.len()),
            _ => false,
        };
        if !known {
            return;
        }
        self.editing(Joins::Nothing, false, |editor| match (&mut editor.document.blocks[index].kind, tile) {
            (Kind::Media(media), _) => media.media_id = media_id,
            (Kind::Group(group), Some(tile)) => group.media_ids[tile] = media_id,
            _ => {}
        });
    }

    pub(crate) fn set_media_spoiler(&mut self, id: &BlockId, tile: Option<usize>, spoiler: bool) {
        let Some(index) = self.top_index(id) else { return };
        let old = match &self.document.blocks[index].kind {
            Kind::Media(media) => Some(media.spoiler),
            Kind::Group(group) => tile.and_then(|tile| group.spoilers.get(tile).copied()),
            _ => None,
        };
        if old.is_none_or(|old| old == spoiler) {
            return;
        }
        self.editing(Joins::Nothing, false, |editor| match (&mut editor.document.blocks[index].kind, tile) {
            (Kind::Media(media), _) => media.spoiler = spoiler,
            (Kind::Group(group), Some(tile)) => group.spoilers[tile] = spoiler,
            _ => {}
        });
    }

    pub(crate) fn group_from_media(&mut self, id: &BlockId, kind: GroupKind, adding: Vec<String>) {
        let Some(index) = self.top_index(id) else { return };
        let Kind::Media(media) = &self.document.blocks[index].kind else { return };
        let mut media_ids: Vec<String> = [media.media_id.clone()].into_iter().chain(adding).collect();
        media_ids.truncate(MOST_IN_A_GROUP);
        let mut spoilers = vec![false; media_ids.len()];
        spoilers[0] = media.spoiler;
        let group = Group { kind, media_ids, caption: media.caption.clone(), spoilers };
        let block = Block { id: self.new_id(), kind: Kind::Group(group) };
        self.editing(Joins::Nothing, false, |editor| {
            editor.document.blocks[index] = block;
            editor.place_in(&Stack::new(), index, 0);
        });
    }

    pub(crate) fn insert_button_row(&mut self, button: u32) {
        let outside = !self.document.inside_table(self.head) && !self.document.inside_quote(self.head);
        let paragraph = |editor: &Self| {
            let spot = editor.document.active(editor.head)?;
            matches!(editor.document.at(&spot).kind, Kind::Paragraph(_)).then_some(spot)
        };
        if !outside || paragraph(self).is_none() {
            return;
        }
        self.editing(Joins::Nothing, true, |editor| {
            let Some(spot) = paragraph(editor) else { return };
            let kind = Kind::Buttons { buttons: vec![button], alignment: ButtonAlignment::Justify };
            let row = Block { id: editor.new_id(), kind };
            let index = editor.insert_block(&spot.stack, row, spot.index, spot.local, true);
            if let Some((node, _)) = editor.document.starts_of(&spot.stack, index) {
                editor.place(node + 1);
            }
        });
    }

    /// A button row that is on the position axis: not in a table or a folded quote.
    fn row(&self, id: &BlockId) -> Option<(Stack, usize, usize)> {
        self.document.button_rows().into_iter().find_map(|(node, _)| {
            let (stack, index, _) = self.document.button_row(node)?;
            (self.document.stack(&stack).0[index].id == *id).then_some((stack, index, node))
        })
    }

    fn change_row(&mut self, id: &BlockId, change: impl FnOnce(&mut Vec<u32>, &mut ButtonAlignment)) {
        let Some((stack, index, _)) = self.row(id) else { return };
        self.editing(Joins::Nothing, false, |editor| {
            if let Kind::Buttons { buttons, alignment } = &mut editor.document.stack_mut(&stack)[index].kind {
                change(buttons, alignment);
            }
        });
    }

    pub(crate) fn append_button(&mut self, id: &BlockId, button: u32) {
        let Some((.., node)) = self.row(id) else { return };
        self.change_row(id, |buttons, _| buttons.push(button));
        let buttons = self.document.button_rows().into_iter().find(|(found, _)| *found == node);
        if let Some((_, count)) = buttons {
            self.place(node + count);
        }
    }

    pub(crate) fn align_buttons(&mut self, id: &BlockId, wanted: ButtonAlignment) {
        self.change_row(id, |_, alignment| *alignment = wanted);
    }

    pub(crate) fn delete_button_row(&mut self, id: &BlockId) {
        let Some((stack, index, node)) = self.row(id) else { return };
        self.editing(Joins::Nothing, false, |editor| {
            editor.remove_block(&stack, index);
            let caret = editor.snap(node, false);
            editor.place(caret);
        });
    }

    fn put_atom(&mut self, region: &Text, from: usize, to: usize, number: Option<u32>) {
        let text = if number.is_some() { ATOM } else { "" };
        self.edit_text(&region.id, region.field, from, to, text, number.unwrap_or_default());
        self.place(region.start + from + usize::from(number.is_some()));
    }

    /// An emoji or a formula at the caret. `replacing` is the place of a formula that the new one takes;
    /// without a number it is deleted.
    pub(crate) fn insert_atom(&mut self, number: Option<u32>, replacing: Option<usize>) {
        let in_code = self.document.text(self.head).is_some_and(|(region, _)| self.is_code(&region));
        if self.document.blocks.is_empty() || in_code {
            return;
        }
        self.editing(Joins::Nothing, false, |editor| {
            if let Some(start) = replacing {
                let end = editor.document.size();
                (editor.anchor, editor.head) = (start.min(end), start.saturating_add(1).min(end));
            }
            if editor.has_selection() {
                editor.replace_selection("");
            }
            let Some(number) = number else { return };
            if editor.document.text(editor.head).is_none() {
                match editor.paragraph_insertion_index() {
                    Some(index) => editor.insert_body(&Stack::new(), index, ""),
                    None => {
                        let caret = editor.snap(editor.head, true);
                        editor.place(caret);
                    }
                }
            }
            if let Some((region, local)) = editor.document.text(editor.head)
                && !editor.is_code(&region)
            {
                editor.put_atom(&region, local, local, Some(number));
            }
        });
    }

    /// A button inside a text, in place of the selection when it is within one text.
    pub(crate) fn insert_inline_button(&mut self, number: u32) {
        let Some((region, from)) = self.document.text(self.from()) else { return };
        let to = if self.has_selection() { self.to() - region.start } else { from };
        if self.document.blocks.is_empty() || self.is_code(&region) || to > region.length {
            return;
        }
        self.editing(Joins::Nothing, false, |editor| editor.put_atom(&region, from, to, Some(number)));
    }

    /// Changes or, without a number, deletes the indivisible thing at a place.
    pub(crate) fn replace_atom(&mut self, at: usize, number: Option<u32>) {
        let atom = self.number_at(at).is_some_and(|number| self.numbers.attribute(number).indivisible);
        let Some((region, local)) = self.document.text(at) else { return };
        if atom && region.field != Field::Language {
            self.editing(Joins::Nothing, false, |editor| editor.put_atom(&region, local, local + 1, number));
        }
    }
}
