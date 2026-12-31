use super::{
    completion::Data,
    cursor::{Call, receiver_call},
    entries::{Entry, Parameter, cells},
    index::{Item, pool, rank},
    units::{Tokens, start, valid},
};
use crate::{Builtin, Token, TokenKind, documentation::topics, fixture::COMMANDS};
use std::{borrow::Cow, ops::Range, sync::Arc};

const COMMAND: &str = "Test Command";
const VALUE: &str = "Test Expression";

#[derive(PartialEq)]
enum Place {
    File,
    Test,
    Expression,
}

fn rows(heading: &str) -> impl Iterator<Item = Vec<String>> {
    let page = topics::page("testing").unwrap_or_default();
    let section = page
        .split("\n## ")
        .find_map(|s| s.strip_prefix(heading))
        .unwrap_or_default();
    section
        .lines()
        .filter(|l| l.starts_with("| "))
        .map(cells)
        .filter(|c| c.len() > 2)
}

fn code(cell: &str) -> impl Iterator<Item = &str> {
    cell.split('`').skip(1).step_by(2)
}

fn form(text: &str, category: &str, summary: &str) -> Option<Entry> {
    let (name, rest) = text.split_once('(')?;
    let arguments = rest.strip_suffix(')')?.split(", ").filter(|s| *s != "…");
    let parameters = arguments.map(|argument| {
        let (name, ty) = argument
            .split_once(": ")
            .map_or((argument, None), |(name, ty)| (name, Some(ty)));
        Parameter {
            ty: ty.map(str::to_owned),
            ..Parameter::new(name)
        }
    });
    Some(Entry {
        parameters: parameters.collect(),
        ..Entry::new(name, "action", category, text, summary)
    })
}

fn commands() -> Vec<Entry> {
    let mut out = Vec::new();
    for row in rows("Commands\n") {
        let found = code(&row[1]).filter_map(|text| form(text, COMMAND, &row[2]));
        out.extend(found.filter(|e| COMMANDS.contains(&&*e.name)))
    }
    let fixture = out.iter().find(|e| e.name == "scenario").map(|e| Entry {
        name: "fixture".into(),
        signature: e.signature.replace("scenario", "fixture"),
        ..e.clone()
    });
    out.extend(fixture);
    out
}

fn values() -> Vec<Entry> {
    let mut out = Vec::new();
    for row in rows("What expect can contain\n") {
        let found = code(&row[1]).filter_map(|text| form(text, VALUE, &row[1]));
        out.extend(found.map(|e| Entry {
            kind: "function",
            example: code(&row[2]).next().map(str::to_owned),
            ..e
        }))
    }
    out
}

fn merged(forms: Vec<Entry>) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for form in forms {
        let Some(known) = out.iter_mut().find(|e| e.name == form.name) else {
            out.push(form);
            continue;
        };
        known.signature = format!("{}\n{}", known.signature, form.signature);
        if !known.detail.contains(&form.detail) {
            known.detail = format!("{}\n\n{}", known.detail, form.detail)
        }
    }
    for entry in &mut out {
        entry.parameters.clear()
    }
    out
}

fn test() -> Entry {
    let summary = "A named test. Its commands run in order in a fresh view of the screen.";
    Entry::new("test", "keyword", COMMAND, "test \"name\" { … }", summary)
}

fn is_value(name: &str) -> bool {
    Builtin::named(name).is_some_and(|b| !matches!(b, Builtin::Random | Builtin::ImageSize))
}

impl Data<'_> {
    pub(super) fn is_test(&self) -> bool {
        self.source_id
            .is_some_and(|path| path.ends_with(".test.loom"))
    }

    fn place(&self, at: usize) -> (Place, usize, Cow<'_, [Token]>) {
        let tokens = &self.symbols.tokens;
        let tokens: Cow<'_, [Token]> = if tokens.last().is_some_and(|t| t.kind == TokenKind::Eof) {
            tokens.into()
        } else {
            valid(self.source).into()
        };
        let index = tokens.partition_point(|token| start(token) < at);
        let mut open = Vec::new();
        for i in 0..index {
            match tokens.symbol(i) {
                Some(symbol @ ("(" | "[" | "{")) => open.push(symbol),
                Some(")" | "]" | "}") => {
                    open.pop();
                }
                _ => {}
            }
        }
        let place = match open[..] {
            [] => Place::File,
            ["{"] => Place::Test,
            _ => Place::Expression,
        };
        (place, index, tokens)
    }

    fn element_fields(&self, from: usize) -> Vec<Entry> {
        let units = self.units;
        let is_frame = units.word_before(from - 1) == "frame";
        let end = if is_frame {
            (from - 1).saturating_sub("frame.".len())
        } else {
            from - 1
        };
        let is_element = end.checked_sub(1).is_some_and(|at| {
            units.is(at, ')') && receiver_call(units, at).as_deref() == Some("element")
        });
        let rows = rows("What expect can contain\n").filter(|_| is_element);
        let mut out: Vec<Entry> = Vec::new();
        for row in rows.filter(|row| row[1].starts_with("`element(")) {
            for field in code(&row[1]).skip(1) {
                let name = match field.split_once('.') {
                    Some((_, inner)) if is_frame => inner,
                    Some((outer, _)) => outer,
                    None if is_frame => continue,
                    None => field,
                };
                if out.iter().all(|e| e.name != name) {
                    let owner = if is_frame {
                        "element(\"id\").frame"
                    } else {
                        "element(\"id\")"
                    };
                    let summary = format!("Field {name} of {owner}.");
                    out.push(Entry::new(
                        name,
                        "field",
                        VALUE,
                        format!("{owner}.{name}"),
                        summary,
                    ))
                }
            }
        }
        out
    }

    pub(super) fn test_completions(&self, from: usize, partial: &str) -> Vec<Item> {
        let item = |entry: Entry| {
            let insert = format!("{}()", entry.name);
            Item::new(entry, "function", insert)
        };
        if from > 0 && self.units.is(from - 1, '.') {
            let fields = self.element_fields(from).into_iter().map(|e| {
                let name = e.name.clone();
                Item::new(e, "field", name)
            });
            return rank(&pool(fields), partial);
        }
        let (place, index, tokens) = self.place(from);
        match place {
            Place::File => rank(
                &pool([Item::new(test(), "keyword", "test \"name\" {}")]),
                partial,
            ),
            Place::Test => {
                let is_first = index > 0 && tokens.is_symbol(index - 1, "{");
                let found = merged(commands()).into_iter().filter(|e| match &*e.name {
                    "scenario" => is_first,
                    name => name != "fixture",
                });
                rank(&pool(found.map(item)), partial)
            }
            Place::Expression => {
                let mut found = pool(merged(values()).into_iter().map(item));
                found.extend(
                    self.index
                        .functions
                        .iter()
                        .filter(|f| is_value(&f.item.label))
                        .cloned(),
                );
                rank(&found, partial)
            }
        }
    }

    pub(super) fn test_form(&self, call: &Call, cursor: usize) -> Option<Arc<Entry>> {
        let (place, index, tokens) = self.place(call.start);
        let forms = match place {
            _ if call.is_modifier => return None,
            Place::File => return None,
            Place::Test => commands(),
            Place::Expression => values(),
        };
        let is_labelled = tokens.is_symbol(index + 1, "(")
            && tokens.ident(index + 2).is_some()
            && tokens.is_symbol(index + 3, ":")
            && start(&tokens[index + 3]) < cursor;
        let forms = forms.into_iter().filter(|e| e.name == call.callee);
        let form = forms.max_by_key(|e| {
            (
                e.parameters
                    .first()
                    .is_some_and(|p| p.ty.is_some() == is_labelled),
                e.parameters.len(),
            )
        });
        let has_value = place == Place::Expression && is_value(&call.callee);
        let value = || self.index.doc(&call.callee).filter(|_| has_value);
        form.map(Arc::new).or_else(value)
    }

    pub(super) fn test_documentation(
        &self,
        range: Range<usize>,
        next: Option<&str>,
    ) -> Option<(Range<usize>, Arc<Entry>)> {
        let word = self.units.text(range.clone());
        let named =
            |entries: Vec<Entry>| entries.into_iter().find(|e| e.name == word).map(Arc::new);
        let entry = if range.start > 0 && self.units.is(range.start - 1, '.') {
            named(self.element_fields(range.start))
        } else {
            let (place, index, tokens) = self.place(range.start);
            match (place, tokens.symbol(index + 1).or(next)) {
                (Place::File, _) => named(vec![test()]),
                (Place::Test, Some("(")) => named(merged(commands())),
                (Place::Expression, Some("(")) => named(merged(values()))
                    .or_else(|| self.index.doc(&word).filter(|_| is_value(&word))),
                (Place::Expression, Some(":"))
                    if index > 0 && matches!(tokens.symbol(index - 1), Some("(" | ",")) =>
                {
                    self.help(range.start).map(|h| h.entry)
                }
                _ => None,
            }
        };
        Some((range, entry?))
    }
}
