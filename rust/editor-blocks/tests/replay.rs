//! Runs the commands of each recorded case and compares every state with the Swift editor's. A case stops at
//! the first command that the crate doesn't have yet.

#[allow(dead_code)]
mod format;

use format::{Format, field, integer, list, optional, parse, string};
use loom_compiler::{Record, Value};
use loom_editor_blocks::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// The steps of `tests/recorded` that replay today. It only grows: with more cases or more commands.
const REPLAYED: usize = 3891;

/// The key presses that answer as recorded from the recorded state before them.
const ALONE: usize = 3334;

/// Plays the app: it keeps what each number means, and registers it before Rust can meet it.
#[derive(Default)]
struct App {
    format: Format,
    /// What is on the clipboard, in the recorded form, and what the last copy put there.
    clipboard: Option<(String, Vec<Value>)>,
    copied: Option<Clip>,
    /// The captions of the media at the last copy or cut.
    captions: Vec<String>,
    emoji: usize,
}

const PLAIN: &str = r#"{"bold":false,"inlineCode":false,"italic":false,"spoiler":false,"strikethrough":false,
    "underline":false}"#;

impl App {
    fn style(&self, name: &str) -> Style {
        match name {
            "heading1" => Style::Heading1,
            "heading2" => Style::Heading2,
            "heading3" => Style::Heading3,
            "heading4" => Style::Heading4,
            "heading5" => Style::Heading5,
            "heading6" => Style::Heading6,
            "caption" => Style::Caption,
            "pullQuote" => Style::PullQuote,
            _ => Style::Body,
        }
    }

    /// The app's part of a paste: read the blocks, with a new instance for each emoji.
    fn pasted(&mut self, blocks: &[Value]) -> Vec<Block> {
        let blocks: Vec<Value> = blocks.iter().map(|block| self.again(block)).collect();
        self.read_blocks(&blocks)
    }

    fn again(&mut self, value: &Value) -> Value {
        match value {
            Value::List(items) => Value::list(items.iter().map(|item| self.again(item)).collect()),
            Value::Record(record) => Value::Record(Record::from_pairs(record.iter().map(|(key, item)| {
                let item = if &**key == "instanceID" {
                    self.emoji += 1;
                    Value::string(&format!("made-emoji{}", self.emoji))
                } else {
                    self.again(item)
                };
                (key.clone(), item)
            }))),
            other => other.clone(),
        }
    }

    /// The number of an emoji, a formula or a button the app puts into the text.
    fn atom(&mut self, editor: &Editor, key: &str, thing: &Value) -> u32 {
        let spoiler = key == "emoji"
            && editor.typing_number().is_some_and(|number| {
                matches!(optional(&self.format.value_of(number), "spoiler"), Some(Value::Bool(true)))
            });
        let value = parse(&PLAIN.replace(r#""spoiler":false"#, &format!(r#""spoiler":{spoiler}"#)));
        let record = value.as_record().expect("attributes");
        let mut pairs: Vec<_> = record.iter().map(|(key, value)| (key.clone(), value.clone())).collect();
        pairs.push((key.into(), thing.clone()));
        self.format.number_of(&Value::Record(Record::from_pairs(pairs)))
    }

    fn formula_at_selection(&self, editor: &Editor) -> Option<usize> {
        let (anchor, head) = editor.selection();
        let formula = |at: usize| {
            editor.number_at(at).is_some_and(|number| optional(&self.format.value_of(number), "formula").is_some())
        };
        match () {
            _ if anchor.abs_diff(head) > 1 => None,
            _ if anchor == head && head > 0 && formula(head - 1) => Some(head - 1),
            _ => Some(anchor.min(head)).filter(|at| formula(*at)),
        }
    }

    /// The two steps of a format: ask the editor which runs, and send back their new numbers.
    fn format_letters(&mut self, editor: &mut Editor, given: &Value) {
        let (key, url) = match string(field(given, "do")) {
            "toggle" => (string(field(given, "format")), None),
            kind => ("link", (kind == "setLink").then(|| field(given, "url").clone())),
        };
        let (anchor, head) = editor.selection();
        let on = |value: &Value| matches!(optional(value, key), Some(Value::Bool(true)));
        if anchor == head {
            let Some(number) = editor.typing_number() else { return };
            if key == "link" {
                return;
            }
            let value = self.format.value_of(number);
            let next = formatted(&value, key, Some(Value::Bool(!on(&value))));
            let number = self.format.number_of(&next);
            *editor.numbers_mut() = self.numbers();
            return editor.execute(Command::TypeAs(number));
        }
        let mut targets = editor.selection_targets();
        let values: Vec<Value> = targets.iter().map(|target| self.format.value_of(target.number)).collect();
        let shown = |target: &Target| key == "bold" && target.shown_bold || key == "italic" && target.shown_italic;
        let counted: Vec<bool> = targets
            .iter()
            .zip(&values)
            .filter(|(_, value)| {
                key == "spoiler" || ["emoji", "formula", "button"].iter().all(|key| optional(value, key).is_none())
            })
            .map(|(target, value)| shown(target) || on(value))
            .collect();
        let enabled = counted.is_empty() || !counted.iter().all(|on| *on);
        for (target, value) in targets.iter_mut().zip(&values) {
            if shown(target) {
                continue;
            }
            let set = if key == "link" { url.clone() } else { Some(Value::Bool(enabled)) };
            target.number = self.format.number_of(&formatted(value, key, set));
        }
        *editor.numbers_mut() = self.numbers();
        editor.execute(Command::Restyle(targets));
    }

    fn read_blocks(&mut self, blocks: &[Value]) -> Vec<Block> {
        self.format.read_blocks(&Value::list(blocks.to_vec()))
    }

    /// The table for every number there is: a number that another points to is registered with it.
    fn numbers(&mut self) -> Numbers {
        let plain = parse(PLAIN);
        let author =
            parse(&PLAIN.replace(r#""italic":false"#, r#""italic":true"#).replace(r#""bold":false"#, r#""bold":true"#));
        let plain = self.format.number_of(&plain);
        let mut numbers = Numbers::default();
        numbers.empty = EmptyTexts {
            paragraph: plain,
            code: plain,
            quote: plain,
            author: self.format.number_of(&author),
            caption: plain,
        };
        let mut links: Vec<Value> = Vec::new();
        let mut number = 0;
        while number < self.format.count() {
            let value = self.format.value_of(number);
            if value.as_record().is_some() {
                let link = optional(&value, "link").map_or(0, |url| {
                    let found = links.iter().position(|known| known == url).unwrap_or_else(|| {
                        links.push(url.clone());
                        links.len() - 1
                    });
                    found as u32 + 1
                });
                let next = self.format.number_of(&without(&value, &["emoji", "formula", "button"]));
                let without_link = self.format.number_of(&without(&value, &["link"]));
                let indivisible = ["emoji", "formula", "button"].iter().any(|key| optional(&value, key).is_some());
                let code = optional(&value, "inlineCode").is_some_and(|flag| matches!(flag, Value::Bool(true)));
                numbers.register(number, Attribute { indivisible, code, link, next, without_link });
            }
            number += 1;
        }
        numbers
    }
}

fn without(value: &Value, keys: &[&str]) -> Value {
    let record = value.as_record().expect("an object");
    let kept = record.iter().filter(|(key, _)| !keys.contains(&&***key));
    Value::Record(Record::from_pairs(kept.map(|(key, value)| (key.clone(), value.clone()))))
}

fn unsized_attributes(attributes: &Value) -> Value {
    const OF_A_STYLE: [i64; 8] = [12, 14, 17, 18, 19, 20, 22, 24];
    match optional(attributes, "fontSize").and_then(Value::as_int).is_some_and(|size| OF_A_STYLE.contains(&size)) {
        true => without(attributes, &["fontSize"]),
        false => attributes.clone(),
    }
}

fn upright(attributes: &Value) -> Value {
    let record = attributes.as_record().expect("attributes");
    Value::Record(Record::from_pairs(record.iter().map(|(key, value)| {
        let value = if &**key == "italic" { Value::Bool(false) } else { value.clone() };
        (key.clone(), value)
    })))
}

fn all_upright(value: &Value) -> Value {
    match value {
        Value::List(items) => Value::list(items.iter().map(all_upright).collect()),
        Value::Record(record) => Value::Record(Record::from_pairs(record.iter().map(|(key, item)| {
            let item = if &**key == "attributes" { upright(item) } else { all_upright(item) };
            (key.clone(), item)
        }))),
        other => other.clone(),
    }
}

/// The recorded block as the app would register it: without what the place of the text gives, a font size
/// of a paragraph style and the slant of a pull quote.
fn unsized_block(value: &Value, slanted: bool) -> Value {
    match value {
        Value::List(items) => Value::list(items.iter().map(|item| unsized_block(item, slanted)).collect()),
        Value::Record(record) => {
            let pull_quote = optional(value, "type").map(string).map(|kind| kind == "pullQuote");
            let slanted = pull_quote.unwrap_or(slanted);
            let pairs = record.iter().map(|(key, item)| {
                let item = match &**key {
                    "attributes" if slanted => upright(&unsized_attributes(item)),
                    "attributes" => unsized_attributes(item),
                    _ => unsized_block(item, slanted && &**key != "author"),
                };
                (key.clone(), item)
            });
            Value::Record(Record::from_pairs(pairs))
        }
        other => other.clone(),
    }
}

/// The recorder names the ids the editor made `new1`, `new2`, … in the order they appear in the file. An
/// editor counts for its own document, so the ids that weren't in the given document are renamed.
/// Each document has its own editor, which counts its ids by itself.
fn renamed(value: &Value, doc: &str, given: &HashSet<String>, names: &mut HashMap<String, String>) -> Value {
    match value {
        Value::List(items) => Value::list(items.iter().map(|item| renamed(item, doc, given, names)).collect()),
        Value::Record(record) => Value::Record(Record::from_pairs(record.iter().map(|(key, value)| {
            let value = match value.as_str() {
                // Swift drops the spaces around a code language when it reads the block; the crate keeps them.
                Some(language) if &**key == "language" => Value::string(language.trim()),
                Some(id)
                    if (&**key == "id" && id.starts_with("new") && !given.contains(id))
                        || (&**key == "instanceID" && id.starts_with("made")) =>
                {
                    let next = format!("new{}", names.len() + 1);
                    Value::string(names.entry(format!("{doc}:{id}")).or_insert(next))
                }
                _ => renamed(value, doc, given, names),
            };
            (key.clone(), value)
        }))),
        other => other.clone(),
    }
}

fn ids(value: &Value, into: &mut HashSet<String>) {
    match value {
        Value::List(items) => items.iter().for_each(|item| ids(item, into)),
        Value::Record(record) => {
            for (key, value) in record.iter() {
                match value.as_str() {
                    Some(id) if &**key == "id" => {
                        into.insert(id.into());
                    }
                    _ => ids(value, into),
                }
            }
        }
        _ => {}
    }
}

/// The app's part of a format: the attributes of a run with one value changed. An emoji and a formula keep
/// only the spoiler, a button nothing.
fn formatted(value: &Value, key: &str, set: Option<Value>) -> Value {
    let atom = ["emoji", "formula"].iter().any(|key| optional(value, key).is_some());
    if optional(value, "button").is_some() || atom && key != "spoiler" {
        return value.clone();
    }
    let linked = optional(value, "link").is_some();
    let mut dropped = vec![key];
    let mut added = Vec::new();
    match (&set, key) {
        (Some(_), "link") => {
            dropped.push("underline");
            added.push(("underline", Value::Bool(false)));
        }
        (None, "link") if !linked => return value.clone(),
        (None, "link") => {
            dropped.push("underline");
            added.push(("underline", Value::Bool(false)));
        }
        (Some(Value::Bool(true)), "underline") if linked => return value.clone(),
        (Some(Value::Bool(true)), "inlineCode") => dropped.extend(["fontSize", "fontFamily", "highlight"]),
        _ => {}
    }
    added.extend(set.map(|set| (key, set)));
    let record = without(value, &dropped);
    let mut pairs: Vec<_> =
        record.as_record().expect("attributes").iter().map(|(key, value)| (key.clone(), value.clone())).collect();
    pairs.extend(added.into_iter().map(|(key, value)| (key.into(), value)));
    Value::Record(Record::from_pairs(pairs))
}

/// The media blocks of the top level. A `quote` that lowers it lost a media block in Swift, which the crate
/// refuses to do: a case stops there, and the step is left out of the key presses.
fn media(blocks: &[Value]) -> usize {
    blocks.iter().filter(|block| string(field(block, "type")).starts_with("appMedia")).count()
}

fn loses_media(kind: &str, before: &[Value], after: &[Value]) -> bool {
    kind == "quote" && media(after) < media(before)
}

/// The code languages of the top level. A key that changed one may have left spaces around it, which the Swift
/// layout counts and the recorded document doesn't show, so a place after it can't be rebuilt.
fn languages(blocks: &[Value]) -> Vec<String> {
    let code = blocks.iter().filter(|block| string(field(block, "type")) == "code");
    code.map(|block| optional(field(block, "value"), "language").map_or("", string).to_string()).collect()
}

fn alignment(name: &str) -> Alignment {
    match name.to_ascii_lowercase().as_str() {
        "left" => Alignment::Left,
        "center" => Alignment::Center,
        "right" => Alignment::Right,
        _ => Alignment::Natural,
    }
}

/// Selects what a recorded state has selected in its table. The command names the rows or columns; the block is
/// the one of the state after it.
fn select_table(editor: &mut Editor, block: &str, range: &Value, names: &HashMap<String, String>) {
    let columns = optional(range, "columns");
    let ends = list(columns.unwrap_or_else(|| field(range, "rows")));
    let made = names.iter().find(|(_, name)| *name == block).and_then(|(key, _)| Some(key.split_once(':')?.1));
    editor.execute(Command::SelectTable {
        table: BlockId(made.unwrap_or(block).into()),
        columns: columns.is_some(),
        first: integer(&ends[0]),
        last: integer(&ends[1]),
    });
}

/// The selected rows or columns as a recorded state writes them.
fn selected(editor: &Editor, doc: &str, names: &HashMap<String, String>) -> Option<(String, bool, usize, usize)> {
    let selection = editor.table_selection()?;
    let id = selection.table.0.to_string();
    let id = names.get(&format!("{doc}:{id}")).cloned().unwrap_or(id);
    Some((id, selection.columns, selection.first, selection.last))
}

fn recorded_selection(step: &Value) -> Option<(String, bool, usize, usize)> {
    let table = optional(step, "table")?;
    let columns = optional(table, "columns");
    let ends = list(columns.unwrap_or_else(|| field(table, "rows")));
    Some((string(field(table, "block")).into(), columns.is_some(), integer(&ends[0]), integer(&ends[1])))
}

fn captions(document: &Document) -> Vec<String> {
    let caption = |block: &Block| match &block.kind {
        Kind::Media(Media { caption, .. }) | Kind::Group(Group { caption, .. }) => {
            Some(caption.iter().map(|run| run.text.as_str()).collect())
        }
        _ => None,
    };
    document.blocks.iter().filter_map(caption).collect()
}

/// The clipboard a copy or a cut left, as recorded.
fn pasteboard(step: &Value) -> Option<(String, Vec<Value>)> {
    let pasteboard = optional(step, "pasteboard")?;
    let blocks = optional(pasteboard, "rich").filter(|rich| !rich.is_null()).map_or_else(Vec::new, |rich| {
        list(field(rich, "blocks")).iter().map(|block| unsized_block(block, false)).collect()
    });
    Some((string(field(pasteboard, "text")).into(), blocks))
}

/// Compares what a copy or a cut left on the clipboard with the recording, after the document's own ids.
fn check_clipboard(
    app: &mut App,
    step: &Value,
    doc: &str,
    given: &HashSet<String>,
    names: &mut HashMap<String, String>,
) -> Result<(), String> {
    let Some(recorded) = pasteboard(step) else { return Ok(()) };
    let wrote = app.copied.is_some();
    let found = match app.copied.take() {
        Some(clip) => {
            // Exception: what Swift leaves off its clipboard, the media blocks and the selected part of a caption
            // that does not go with its media. Bringing them back has tests of its own.
            let caption_alone = |block: &Block| {
                let Kind::Paragraph(paragraph) = &block.kind else { return false };
                let text: String = paragraph.runs.iter().map(|run| run.text.as_str()).collect();
                let held = |blocks: &[Value]| blocks.iter().any(|one| one.text().contains(&format!("text: {text}}}")));
                !text.is_empty() && app.captions.iter().any(|caption| caption.contains(&text)) && !held(&recorded.1)
            };
            let core = clip
                .blocks
                .iter()
                .filter(|block| !matches!(block.kind, Kind::Media(_) | Kind::Group(_)) && !caption_alone(block));
            let blocks = core.map(|block| renamed(&app.format.write(block), doc, given, names));
            (clip.text, blocks.collect())
        }
        None => app.clipboard.clone().unwrap_or_default(),
    };
    if wrote {
        app.clipboard = Some(recorded.clone());
    }
    if found == recorded {
        return Ok(());
    }
    let shown = |(text, blocks): (String, Vec<Value>)| format!("{text:?} {}", Value::list(blocks).text());
    Err(format!("recorded {}\n  found    {}", shown(recorded), shown(found)))
}

/// Does what a case names; `false` for a command the crate doesn't have yet.
fn play(editor: &mut Editor, app: &mut App, given: &Value, names: &mut HashMap<String, String>) -> bool {
    let kind = string(field(given, "do"));
    let id = {
        let recorded = optional(given, "block").map_or("", string);
        let made = names
            .iter()
            .filter_map(|(key, name)| Some((key.split_once(':')?.1, name)))
            .find(|(made, name)| *name == recorded && made.starts_with("new"))
            .map(|(made, _)| made);
        BlockId(made.unwrap_or(recorded).into())
    };
    let strings = |key| list(field(given, key)).iter().map(|id| string(id).to_string()).collect();
    let tile = || optional(given, "tile").filter(|tile| !tile.is_null()).map(integer);
    let group = |name: &str| match name {
        "slideshow" => GroupKind::Slideshow,
        _ => GroupKind::Collage,
    };
    let command = match kind {
        "select" => Command::Select { anchor: integer(field(given, "anchor")), head: integer(field(given, "head")) },
        "insertText" => Command::InsertText(string(field(given, "text")).into()),
        "insertNewline" => Command::InsertNewline,
        "return" => Command::Return { leaving_block: matches!(field(given, "shift"), Value::Bool(true)) },
        "deleteBackward" => Command::DeleteBackward,
        "deleteForward" => Command::DeleteForward,
        "setParagraphStyle" => Command::SetParagraphStyle(app.style(string(field(given, "style")))),
        "setList" => Command::SetList(optional(given, "marker").filter(|marker| !marker.is_null()).map(|marker| {
            match string(marker) {
                "bullet" => Marker::Bullet,
                "ordered" => Marker::Ordered,
                _ => Marker::Checklist,
            }
        })),
        "toggleChecklist" => Command::ToggleChecklist(id),
        "indent" => Command::Indent,
        "outdent" => Command::Outdent,
        "toggleCollapsed" => Command::ToggleCollapsed(id),
        "quote" => Command::Quote,
        "pullQuote" => Command::PullQuote,
        "codeBlock" => Command::CodeBlock,
        "setCodeBlockLanguage" => Command::SetCodeLanguage(string(field(given, "language")).into()),
        "insertMedia" => Command::InsertMedia {
            kind: match string(field(given, "kind")) {
                "video" => MediaKind::Video,
                "audio" => MediaKind::Audio,
                "file" => MediaKind::File,
                "map" => MediaKind::Map,
                _ => MediaKind::Image,
            },
            media_id: string(field(given, "mediaID")).into(),
        },
        "insertMediaGroup" => {
            Command::InsertGroup { kind: group(string(field(given, "kind"))), media_ids: strings("mediaIDs") }
        }
        "addMediaToGroup" => Command::AddToGroup { block: id, media_ids: strings("mediaIDs") },
        "setMediaGroupKind" => Command::SetGroupKind { block: id, kind: group(string(field(given, "kind"))) },
        "convertMediaToGroup" => {
            let kind = group(optional(given, "kind").map_or("collage", string));
            Command::GroupFromMedia { block: id, kind, adding: strings("mediaIDs") }
        }
        "removeCollageTile" => Command::RemoveTile { block: id, tile: integer(field(given, "index")) },
        "setMediaSpoiler" => Command::SetMediaSpoiler {
            block: id,
            tile: tile(),
            spoiler: matches!(field(given, "spoiler"), Value::Bool(true)),
        },
        "removeMedia" => Command::RemoveMedia(id),
        "insertButtonRow" => Command::InsertButtonRow(app.format.number_of(field(given, "button"))),
        "insertInlineButton" => Command::InsertInlineButton(app.atom(editor, "button", field(given, "button"))),
        "insertEmoji" => {
            // The app makes the instance id, which the recorder names like the ids of blocks.
            let instance = format!("new{}", names.len() + 1);
            names.insert(format!("emoji{}", names.len()), instance.clone());
            let emoji = Record::from_pairs([
                ("altText".into(), field(given, "altText").clone()),
                ("id".into(), field(given, "id").clone()),
                ("instanceID".into(), Value::string(&instance)),
            ]);
            let number = Some(app.atom(editor, "emoji", &Value::Record(emoji)));
            Command::InsertAtom { number, replacing: None }
        }
        "insertFormula" => {
            let latex = string(field(given, "latex")).trim().to_string();
            let number = (!latex.is_empty()).then(|| app.atom(editor, "formula", &Value::string(&latex)));
            Command::InsertAtom { number, replacing: app.formula_at_selection(editor) }
        }
        "moveLeft"
        | "moveRight"
        | "moveWordLeft"
        | "moveWordRight"
        | "moveToBeginningOfDocument"
        | "moveToEndOfDocument" => {
            let movement = match kind {
                "moveLeft" => Movement::Left,
                "moveRight" => Movement::Right,
                "moveWordLeft" => Movement::WordLeft,
                "moveWordRight" => Movement::WordRight,
                "moveToBeginningOfDocument" => Movement::DocumentStart,
                _ => Movement::DocumentEnd,
            };
            Command::Move { movement, extending: false }
        }
        "insertTab" => Command::Tab { backwards: false },
        "insertBacktab" => Command::Tab { backwards: true },
        "selectAll" => Command::SelectAll,
        "moveUp" | "moveDown" | "moveUpAndModifySelection" | "moveDownAndModifySelection" => {
            // Only the cases of the line keys say what the layout answered.
            let Some(layout) = optional(given, "vertical") else { return false };
            let flag = |key| matches!(optional(layout, key), Some(Value::Bool(true)));
            Command::Vertical(Vertical {
                down: kind.starts_with("moveDown"),
                place: integer(field(layout, "place")),
                first_line: flag("firstLine"),
                last_line: flag("lastLine"),
                at_edge: flag("atEdge"),
                extending: kind.ends_with("AndModifySelection"),
            })
        }
        "moveToBeginningOfLine"
        | "moveToEndOfLine"
        | "moveToBeginningOfLineAndModifySelection"
        | "moveToEndOfLineAndModifySelection" => {
            let Some(texts) = optional(given, "lines") else { return false };
            let head = editor.selection().1;
            let before = list(texts).iter().filter(|text| integer(field(text, "at")) <= head);
            let text = before.max_by_key(|text| integer(field(text, "at")));
            let starts = text.map_or_else(Vec::new, |text| list(field(text, "starts")).iter().map(integer).collect());
            Command::LineKey {
                forward: kind.starts_with("moveToEnd"),
                extending: kind.ends_with("AndModifySelection"),
                starts,
            }
        }
        "selectWord" => Command::SelectWord { at: integer(field(given, "at")) },
        "selectParagraph" => Command::SelectParagraph { at: integer(field(given, "at")) },
        "mark" => {
            let selected = list(field(given, "selected"));
            Command::Mark {
                text: string(field(given, "text")).into(),
                selected: (integer(&selected[0]), integer(&selected[1])),
            }
        }
        "unmark" => Command::Unmark,
        "insertTable" => {
            Command::InsertTable { rows: integer(field(given, "rows")), columns: integer(field(given, "columns")) }
        }
        "insertTableRowAbove" => Command::InsertRow { above: true },
        "insertTableRowBelow" => Command::InsertRow { above: false },
        "insertTableColumnLeft" => Command::InsertColumn { left: true },
        "insertTableColumnRight" => Command::InsertColumn { left: false },
        "deleteTableRow" => Command::DeleteRows,
        "deleteTableColumn" => Command::DeleteColumns,
        "deleteTableSelection" => {
            if matches!(field(given, "columns"), Value::Bool(true)) {
                Command::DeleteColumns
            } else {
                Command::DeleteRows
            }
        }
        "setColumnAlignment" => Command::SetColumnAlignment(alignment(string(field(given, "alignment")))),
        "toggleTableBordered" => Command::ToggleTableBordered,
        "toggleTableCompact" => Command::ToggleTableCompact,
        "tableMenu" => Command::TableMenu(match string(field(given, "action")) {
            "addRowAbove" => TableAction::AddRowAbove,
            "addRowBelow" => TableAction::AddRowBelow,
            "deleteRows" => TableAction::DeleteRows,
            "addColumnLeft" => TableAction::AddColumnLeft,
            "addColumnRight" => TableAction::AddColumnRight,
            "deleteColumns" => TableAction::DeleteColumns,
            "borders" => TableAction::ToggleBordered,
            "compact" => TableAction::ToggleCompact,
            other => TableAction::Align(alignment(other.trim_start_matches("align"))),
        }),
        "undo" => Command::Undo,
        "redo" => Command::Redo,
        // Swift's clipboard never holds media. Both are played with media allowed, and the media blocks are
        // taken out before comparing.
        "copy" => {
            app.captions = captions(editor.document());
            app.copied = editor.copy(ClipMedia::Allowed);
            return true;
        }
        "cut" => {
            app.captions = captions(editor.document());
            app.copied = editor.copy(ClipMedia::Allowed);
            Command::Cut(ClipMedia::Allowed)
        }
        "paste" => match app.clipboard.clone() {
            None => return true,
            Some((_, blocks)) if !blocks.is_empty() => {
                Command::Paste { blocks: app.pasted(&blocks), present_media: Vec::new() }
            }
            Some((text, _)) => Command::PasteText(text),
        },
        "toggle" | "setLink" | "removeLink" => {
            app.format_letters(editor, given);
            return true;
        }
        _ => return false,
    };
    *editor.numbers_mut() = app.numbers();
    editor.execute(command);
    true
}

fn flag(step: &Value, key: &str) -> bool {
    matches!(field(step, key), Value::Bool(true))
}

/// The number of steps that replayed, or where the first one differs.
fn replay(name: &str, case: &str) -> Result<usize, String> {
    let mut app = App::default();
    let mut editors: HashMap<String, Editor> = HashMap::new();
    let mut recorded: HashMap<(String, String), Value> = HashMap::new();
    let mut names = HashMap::new();
    let mut previous: HashMap<String, Vec<Value>> = HashMap::new();
    let mut given_ids: HashMap<String, HashSet<String>> = HashMap::new();
    for (number, line) in case.lines().enumerate() {
        let step = parse(line);
        let doc = string(field(&step, "doc")).to_string();
        for block in list(field(&step, "changed")) {
            let id = string(field(field(block, "value"), "id"));
            recorded.insert((doc.clone(), id.into()), unsized_block(block, false));
        }
        let expected: Vec<Value> = list(field(&step, "order"))
            .iter()
            .map(|id| recorded[&(doc.clone(), string(id).to_string())].clone())
            .collect();
        let given = field(&step, "command");
        if string(field(given, "do")) == "start" {
            let blocks = app.read_blocks(&expected);
            let document = Document { blocks, direction: Direction::Auto };
            ids(&Value::list(expected.clone()), given_ids.entry(doc.clone()).or_default());
            editors.insert(doc.clone(), Editor::new(app.numbers(), document));
        }
        let editor = editors.get_mut(&doc).expect("a started document");
        if string(field(given, "do")) != "start" {
            *editor.numbers_mut() = app.numbers();
            if loses_media(string(field(given, "do")), &previous[&doc], &expected) {
                return Ok(number);
            }
            // The caret Swift sends to 0 after a new line in a quote inside a quote: the case stops there.
            let zero = |key| integer(field(&step, key)) == 0;
            if string(field(given, "do")) == "insertNewline"
                && editor.selection().1 > 0
                && zero("anchor")
                && zero("head")
            {
                return Ok(number);
            }
            // Swift leaves composed text marked through a command of a table, where its range no longer fits: the
            // crate ends the composition, and the case stops there.
            let kind = string(field(given, "do"));
            if editor.marked().is_some() && optional(&step, "marked").is_some() && kind.contains("Table")
                || editor.marked().is_some() && kind == "tableMenu"
            {
                return Ok(number);
            }
            if kind == "selectTable" {
                let Some(table) = optional(&step, "table") else { return Ok(number) };
                select_table(editor, string(field(table, "block")), given, &names);
            } else if !play(editor, &mut app, given, &mut names) {
                return Ok(number);
            }
        }
        let at = format!("{name}, line {}: {}", number + 1, given.text());
        let blocks = &editor.document().blocks;
        let given_ids = &given_ids[&doc];
        let written: Vec<Value> =
            blocks.iter().map(|block| renamed(&app.format.write(block), &doc, given_ids, &mut names)).collect();
        if written != expected {
            let found = Value::list(written).text();
            return Err(format!("{at}\n  recorded {}\n  found    {found}", Value::list(expected).text()));
        }
        if let Err(difference) = check_clipboard(&mut app, &step, &doc, given_ids, &mut names) {
            return Err(format!("{at}\n  {difference}"));
        }
        let (wanted, found) = (recorded_selection(&step), selected(editor, &doc, &names));
        if wanted != found {
            return Err(format!("{at}\n  recorded table {wanted:?}\n  found    {found:?}"));
        }
        previous.insert(doc.clone(), expected.clone());
        let marked = optional(&step, "marked").map(|range| {
            let range = list(range);
            (integer(&range[0]), integer(&range[1]))
        });
        if editor.marked() != marked {
            return Err(format!("{at}\n  recorded marked {marked:?}\n  found    {:?}", editor.marked()));
        }
        let selection = (integer(field(&step, "anchor")), integer(field(&step, "head")));
        let undo = (flag(&step, "undo"), flag(&step, "redo"));
        if editor.selection() != selection || (editor.can_undo(), editor.can_redo()) != undo {
            return Err(format!(
                "{at}\n  recorded {selection:?} {undo:?}\n  found    {:?} {:?}",
                editor.selection(),
                (editor.can_undo(), editor.can_redo())
            ));
        }
    }
    Ok(case.lines().count())
}

fn cases() -> Vec<PathBuf> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/recorded");
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jsonl"))
        .collect();
    paths.sort();
    paths
}

fn made(id: &str) -> Option<usize> {
    id.strip_prefix("new")?.parse().ok()
}

#[test]
fn every_recorded_command_the_crate_has_answers_as_swift_did() {
    let mut replayed = 0;
    let mut differences = Vec::new();
    for path in cases() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        match replay(&name, &std::fs::read_to_string(&path).unwrap()) {
            Ok(steps) => replayed += steps,
            Err(difference) => differences.push(difference),
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert!(replayed >= REPLAYED, "{replayed} steps replayed, {REPLAYED} did before");
    println!("{replayed} steps replayed");
}

/// The blocks of a recorded state, its anchor and head, whether a key press can't start from it, and its
/// selected rows or columns.
type State = (Vec<Value>, usize, usize, bool, Option<Value>);

/// One key press or table command from the recorded state before it, also after commands the crate doesn't have. Left out: undo
/// and redo, which need the steps before, composed text, formats switched on at a bare caret,
/// which Swift keeps outside the document, and texts where Swift has split a surrogate pair.
#[test]
fn every_recorded_key_press_answers_from_the_state_before_it() {
    let mut pressed = 0;
    let mut differences = Vec::new();
    for path in cases() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let mut app = App::default();
        let mut recorded: HashMap<(String, String), Value> = HashMap::new();
        let mut states: HashMap<String, State> = HashMap::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut clipboard = None;
        let mut first_languages: HashMap<String, Vec<String>> = HashMap::new();
        for (number, line) in std::fs::read_to_string(&path).unwrap().lines().enumerate() {
            let step = parse(line);
            let doc = string(field(&step, "doc")).to_string();
            let highest = seen.iter().filter_map(|id| made(id)).max().unwrap_or(0);
            ids(&step, &mut seen);
            for block in list(field(&step, "changed")) {
                let id = string(field(field(block, "value"), "id"));
                recorded.insert((doc.clone(), id.into()), unsized_block(block, false));
            }
            let expected: Vec<Value> = list(field(&step, "order"))
                .iter()
                .map(|id| recorded[&(doc.clone(), string(id).to_string())].clone())
                .collect();
            let (anchor, head) = (integer(field(&step, "anchor")), integer(field(&step, "head")));
            let special = ["marked", "pending"].iter().any(|key| optional(&step, key).is_some())
                || Value::list(expected.clone()).text().contains('\u{fffd}');
            let given = field(&step, "command");
            let kind = string(field(given, "do"));
            let key = [
                "insertText",
                "insertNewline",
                "return",
                "deleteBackward",
                "deleteForward",
                "toggle",
                "setLink",
                "removeLink",
                "setList",
                "toggleChecklist",
                "indent",
                "outdent",
                "toggleCollapsed",
                "setParagraphStyle",
                "quote",
                "pullQuote",
                "codeBlock",
                "setCodeBlockLanguage",
                "insertMedia",
                "insertMediaGroup",
                "addMediaToGroup",
                "setMediaGroupKind",
                "convertMediaToGroup",
                "removeCollageTile",
                "setMediaSpoiler",
                "removeMedia",
                "insertButtonRow",
                "insertInlineButton",
                "insertEmoji",
                "insertFormula",
                "moveLeft",
                "moveRight",
                "moveWordLeft",
                "moveWordRight",
                "moveToBeginningOfDocument",
                "moveToEndOfDocument",
                "insertTab",
                "insertBacktab",
                "selectAll",
                "selectWord",
                "selectParagraph",
                "insertTable",
                "insertTableRowAbove",
                "insertTableRowBelow",
                "insertTableColumnLeft",
                "insertTableColumnRight",
                "deleteTableRow",
                "deleteTableColumn",
                "deleteTableSelection",
                "setColumnAlignment",
                "toggleTableBordered",
                "toggleTableCompact",
                "tableMenu",
                "copy",
                "cut",
                "paste",
            ]
            .contains(&kind)
                || optional(given, "lines").is_some();
            let first = first_languages.entry(doc.clone()).or_insert_with(|| languages(&expected));
            let hidden_spaces = kind == "moveToEndOfDocument" && *first != languages(&expected);
            if let Some((blocks, anchor_before, head_before, special_before, table_before)) = states.get(&doc)
                && key
                && !hidden_spaces
                && !special_before
                && !loses_media(kind, blocks, &expected)
                // Swift sends the caret to 0 after a new line in a quote inside a quote; the crate doesn't.
                && !(kind == "insertNewline" && (anchor, head) == (0, 0) && *head_before > 0)
                && !Value::list(expected.clone()).text().contains('\u{fffd}')
            {
                let mut before = HashSet::new();
                ids(&Value::list(blocks.clone()), &mut before);
                let blocks = app.read_blocks(blocks);
                let mut editor = Editor::new(app.numbers(), Document { blocks, direction: Direction::Auto });
                editor.execute(Command::Select { anchor: *anchor_before, head: *head_before });
                if let Some(table) = table_before {
                    select_table(&mut editor, string(field(table, "block")), table, &HashMap::new());
                    assert_eq!(editor.selection(), (*anchor_before, *head_before), "{name}, line {}", number + 1);
                }
                let mut names: HashMap<String, String> =
                    (1..=highest).map(|n| (format!("earlier{n}"), format!("new{n}"))).collect();
                app.clipboard = clipboard.clone();
                app.copied = None;
                assert!(play(&mut editor, &mut app, given, &mut names));
                let written: Vec<Value> = editor
                    .document()
                    .blocks
                    .iter()
                    .map(|block| renamed(&app.format.write(block), &doc, &before, &mut names))
                    .collect();
                // Text that left a pull quote keeps its slant in Swift, which a number here never had.
                let slant = |blocks: &[Value]| match kind {
                    "pullQuote" => blocks.iter().map(all_upright).collect(),
                    _ => blocks.to_vec(),
                };
                let clipped = check_clipboard(&mut app, &step, &doc, &before, &mut names);
                if let Err(difference) = &clipped {
                    differences.push(format!("{name}, line {}: {}\n  {difference}", number + 1, given.text()));
                }
                if clipped.is_ok() && slant(&written) == slant(&expected) && editor.selection() == (anchor, head) {
                    pressed += 1;
                } else {
                    differences.push(format!(
                        "{name}, line {}: {}\n  recorded {} {:?}\n  found    {} {:?}",
                        number + 1,
                        given.text(),
                        Value::list(expected.clone()).text(),
                        (anchor, head),
                        Value::list(written).text(),
                        editor.selection()
                    ));
                }
            }
            // An empty pasteboard is one that nothing was written to.
            clipboard = pasteboard(&step).filter(|(text, blocks)| !text.is_empty() || !blocks.is_empty()).or(clipboard);
            states.insert(doc, (expected, anchor, head, special, optional(&step, "table").cloned()));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert!(pressed >= ALONE, "{pressed} key presses answered, {ALONE} did before");
    println!("{pressed} key presses answered");
}
