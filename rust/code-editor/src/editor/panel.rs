use super::EditorAnswer;
use super::draw::{completion_row, doc_blocks, number, signature_blocks};
use super::read::{self, field, flag, items, text, whole};
use crate::geometry::Rect;
use crate::ink::{Face, Ink, TextRun, hex_color, record, spans};
use crate::palette;
use crate::popup::{CompletionList, EditorPopupLayout};
use crate::range::NsRange;
use loom_compiler::Value;

/// A completion list, the documentation of a name or the help of a call in a window of its own, for an editor
/// whose text the system draws. The host gives the place of the text on the screen and is told where the window goes.
#[derive(Default)]
pub(super) struct CodePanel {
    is_dark: bool,
    content: Option<Content>,
    place: (Rect, Option<Rect>, Rect),
    list_offset: f64,
    height: f64,
}

enum Content {
    List { list: CompletionList, selected: i64 },
    Help { width: f64, popup: EditorPopupLayout },
}

impl CodePanel {
    pub(super) fn receive(&mut self, name: &str, values: &[Value], page: &mut EditorAnswer) -> bool {
        let value = |index: usize| values.get(index);
        match name {
            "panelPlaced" => {
                let rect = |index| rect(items(value(index)));
                self.is_dark = flag(value(0));
                self.place = (rect(1).unwrap_or_default(), rect(2), rect(3).unwrap_or_default());
            }
            "panelList" => {
                let found = items(value(0)).iter().filter_map(read::item).collect();
                self.list(CompletionList::new(found, NsRange::new(0, 0), text(value(1))), page);
            }
            "panelStepped" => self.step(whole(value(0)), page),
            "panelDocument" => {
                let mut blocks = value(0).map_or_else(Vec::new, |doc| items(Some(&doc_blocks(self.is_dark, &read::doc(doc)))).to_vec());
                self.add_extras(&mut blocks, value(1));
                self.help(blocks, EditorPopupLayout::DOCUMENTATION_WIDTH, EditorPopupLayout::Documentation, page);
            }
            "panelSigned" => {
                let blocks = value(0).map_or_else(Vec::new, |help| items(Some(&signature_blocks(self.is_dark, help))).to_vec());
                let width = EditorPopupLayout::signature_width(read::number(value(1)));
                self.help(blocks, width, EditorPopupLayout::Signature, page);
            }
            "listed" if self.content.is_some() => self.list_offset = read::number(value(0)),
            "measured" if self.content.is_some() => {
                self.height = read::number(value(0));
                self.fit(page);
            }
            "pick" if self.content.is_some() => page.tell("picked", vec![Value::Int(whole(value(0)))]),
            _ => return false,
        }
        true
    }

    fn list(&mut self, list: CompletionList, page: &mut EditorAnswer) {
        let size = list.size();
        let (_, screen, parent) = self.place;
        let available = screen.unwrap_or(parent).width;
        let column = CompletionList::LIST_WIDTH.min(available);
        let width = if size.width <= available { size.width } else { column };
        let rows = list.items.iter().enumerate().map(|(index, item)| completion_row(self.is_dark, index, item, &list.partial));
        page.set("completions", Value::list(rows.collect()));
        page.set("completionFrame", frame(width, size.height, column));
        self.tell_place(EditorPopupLayout::Completion, width, size.height, page);
        self.content = Some(Content::List { list, selected: 0 });
        self.select(page);
    }

    fn step(&mut self, delta: i64, page: &mut EditorAnswer) {
        if let Some(Content::List { list, selected }) = &mut self.content
            && let Some(row) = list.row(*selected, delta)
        {
            *selected = row as i64;
            self.select(page);
        }
    }

    fn select(&mut self, page: &mut EditorAnswer) {
        let Some(Content::List { list, selected }) = &self.content else { return };
        let doc = list.item(*selected).and_then(|item| item.doc.as_ref());
        page.set("selected", Value::Int(*selected));
        page.set("detail", doc.map_or_else(|| Value::list(Vec::new()), |doc| doc_blocks(self.is_dark, doc)));
        page.tell("selected", vec![Value::Int(*selected)]);
        let top = *selected as f64 * CompletionList::ROW_HEIGHT;
        let offset = top.min(self.list_offset.max(top + CompletionList::ROW_HEIGHT - (list.size().height - 8.)));
        if offset != self.list_offset {
            self.list_offset = offset;
            page.tell("scroll", vec![Value::string("completions"), Value::Double(offset)]);
        }
    }

    fn help(&mut self, blocks: Vec<Value>, width: f64, popup: EditorPopupLayout, page: &mut EditorAnswer) {
        page.set("help", Value::list(blocks));
        self.content = Some(Content::Help { width, popup });
        self.fit(page);
    }

    fn fit(&mut self, page: &mut EditorAnswer) {
        let Some(Content::Help { width, popup }) = self.content else { return };
        let size = match popup {
            EditorPopupLayout::Signature => EditorPopupLayout::signature_size(width, self.height),
            _ => EditorPopupLayout::documentation_size(self.height),
        };
        page.set("helpFrame", frame(size.width, size.height, 0.));
        if self.height > 0. {
            self.tell_place(popup, size.width, size.height, page);
        }
    }

    fn tell_place(&self, popup: EditorPopupLayout, width: f64, height: f64, page: &mut EditorAnswer) {
        let (anchor, screen, parent) = self.place;
        let frame = popup.frame(crate::geometry::Size { width, height }, anchor, screen, parent);
        page.tell("place", [frame.x, frame.y, frame.width, frame.height].map(Value::Double).to_vec());
    }

    fn add_extras(&self, blocks: &mut Vec<Value>, extras: Option<&Value>) {
        let mut add = |at: usize, kind: &str, fields: Vec<(&str, Value)>| {
            let id = Value::Int((blocks.len() + 100) as i64);
            blocks.insert(at.min(blocks.len()), record([vec![("id", id), ("kind", Value::string(kind))], fields].concat()));
        };
        let line = |text: &str, face, ink, size| vec![("spans", spans(self.is_dark, &[TextRun::new(text, face, ink)], size, false))];
        let extra = |name| text(field(extras, name));
        if !extra("title").is_empty() {
            let title = [
                TextRun::new(extra("title"), Face::StrongCode, Ink::Primary),
                TextRun::new(&format!("\n{}", extra("detail")), Face::Code, Ink::Secondary),
            ];
            let ink = Value::string(&hex_color(palette::text(self.is_dark), 1.));
            let fields = vec![
                ("color", Value::string(extra("color"))),
                ("symbol", Value::string(extra("symbol"))),
                ("ink", ink),
                ("spans", spans(self.is_dark, &title, 11., false)),
            ];
            add(2, "preview", fields);
        }
        if !extra("snippet").is_empty() {
            add(usize::MAX, "text", line("Definition", Face::Plain, Ink::Secondary, 11.));
            add(usize::MAX, "text", line(extra("snippet"), Face::Code, Ink::Primary, 11.));
        }
        if !extra("hint").is_empty() {
            add(usize::MAX, "text", line(extra("hint"), Face::Plain, Ink::Tertiary, 10.));
        }
    }
}

fn rect(sides: &[Value]) -> Option<Rect> {
    let [x, y, width, height] = sides else { return None };
    let [x, y, width, height] = [x, y, width, height].map(|side| read::number(Some(side)));
    Some(Rect::new(x, y, width, height))
}

fn frame(width: f64, height: f64, list: f64) -> Value {
    record(vec![("x", number(0.)), ("y", number(0.)), ("w", number(width)), ("h", number(height)), ("list", number(list))])
}
