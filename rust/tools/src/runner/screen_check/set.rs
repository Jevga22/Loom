use super::{Check, FRAME, STEPS, data};
use crate::{
    Record, Value,
    protocol::object,
    runner::shot,
    scenario::Scenario,
};
use loom_compiler::Document;
use std::{
    fs,
    path::{Path, PathBuf},
};

const OPEN: usize = 45;
const LABELS: &[&str] = &[
    "text", "title", "subtitle", "heading", "body", "caption", "label", "description", "placeholder", "name",
];

#[derive(Clone, Copy)]
pub(super) struct Variant {
    pub is_dark: bool,
    pub is_wide: bool,
    pub is_long: bool,
    pub is_rtl: bool,
}

impl Variant {
    pub(super) fn all() -> impl Iterator<Item = Self> {
        (0..16).map(|bits| Self {
            is_dark: bits & 8 != 0,
            is_wide: bits & 4 != 0,
            is_long: bits & 2 != 0,
            is_rtl: bits & 1 != 0,
        })
    }

    fn words(self) -> [&'static str; 4] {
        [
            if self.is_dark { "dark" } else { "light" },
            if self.is_wide { "wide" } else { "narrow" },
            if self.is_long { "long" } else { "normal" },
            if self.is_rtl { "rtl" } else { "ltr" },
        ]
    }

    pub(super) fn scenario(self, base: &Scenario, document: &Document) -> Scenario {
        let mut values = base.clone();
        let [theme, _, _, direction] = self.words();
        (values.theme, values.direction) = (Some(theme.into()), Some(direction.into()));
        (values.width, values.height) = (Some(if self.is_wide { 1080. } else { 380. }), Some(720.));
        values.state.append(&mut values.update);
        if self.is_long {
            for slot in &document.state {
                let before = values.state.get(&*slot.name).unwrap_or(&slot.initial);
                let after = stress(before, &slot.name);
                if after != *before {
                    values.state.insert(slot.name.to_string(), after);
                }
            }
            for text in values.strings.values_mut() {
                if let Some(longer) = text.as_str().map(longer) {
                    *text = Value::string(&longer);
                }
            }
        }
        values
    }
}

pub(crate) fn longer(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    format!("{text} · Additional information and preferences for this item")
}

fn stress(value: &Value, key: &str) -> Value {
    match value {
        Value::String(text) if LABELS.contains(&&*key.to_lowercase()) && !text.contains("://") => {
            Value::string(&longer(text))
        }
        Value::Record(fields) => {
            Value::Record(Record::from_pairs(fields.iter().map(|(name, field)| (name.clone(), stress(field, name)))))
        }
        value => match value.as_list() {
            Some(items) => Value::list(items.iter().map(|item| stress(item, key)).collect()),
            None => value.clone(),
        },
    }
}

pub(super) struct Shot {
    path: String,
    variant: Variant,
    size: [u32; 2],
    data: String,
    rows: usize,
}

impl Shot {
    pub(super) fn value(&self) -> Value {
        let [theme, _, text, direction] = self.variant.words();
        object([
            ("path", Value::string(&self.path)),
            ("theme", Value::string(theme)),
            ("size", Value::list(self.size.map(|side| Value::Int(side.into())).to_vec())),
            ("direction", Value::string(direction)),
            ("text", Value::string(text)),
            ("data", Value::string(&self.data)),
            ("rows", Value::Int(self.rows as i64)),
            ("step", Value::string(STEPS[0])),
            ("frame", Value::Int(OPEN as i64 - 1)),
        ])
    }
}

pub(super) struct Folder {
    destination: PathBuf,
    stage: shot::OutputStage,
}

impl Folder {
    pub(super) fn new(path: &Path) -> Result<Self, String> {
        let destination = shot::output_path(path)?;
        if fs::symlink_metadata(&destination).is_ok() {
            return Err(format!("picture directory already exists: {}", destination.display()));
        }
        let stage = shot::OutputStage::new(destination.parent().ok_or("--pictures needs a new directory")?)?;
        Ok(Self { destination, stage })
    }

    pub(super) fn take(&self, check: &Check<'_>, variant: Variant, data: &str) -> Result<Shot, String> {
        let taken = |many| {
            check.open(data, many, Some(variant), |screen, rows, arrivals| {
                for frame in 0..OPEN {
                    super::next_frame(screen, arrivals, frame, if frame == 0 { 0. } else { FRAME })?;
                    if frame == 0 && rows > data::BUILT && super::items(screen)?.len() > super::TOO_MANY_VIEWS {
                        return Ok(None);
                    }
                }
                let image = check.picture(screen, true)?;
                Ok(Some((image, rows)))
            })
        };
        let taken = match taken(check.many(data, Some(variant))?)? {
            None => taken(data::BUILT)?,
            taken => taken,
        };
        let (image, rows) = taken.ok_or("the screen builds too many views")?;
        let [theme, width, text, direction] = variant.words();
        let path = format!("{theme}-{width}-{text}-{direction}-{data}.png");
        let png = shot::encode_picture(&image).ok_or("could not encode screenshot PNG")?;
        fs::write(self.stage.path().join(&path), png).map_err(|error| format!("{path}: {error}"))?;
        let area = image.area();
        let side = |range: &std::ops::Range<_>| u32::try_from(range.end - range.start).unwrap_or_default();
        Ok(Shot { path, variant, size: [side(&area.columns), side(&area.rows)], data: data.into(), rows })
    }

    pub(super) fn publish(self) -> Result<(), String> {
        fs::rename(self.stage.path(), &self.destination).map_err(|error| format!("{}: {error}", self.destination.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::{Scenario, Variant, data, stress};
    use crate::protocol::Fields;

    #[test]
    fn generated_picture_rows_replace_first_frame_updates() {
        let source = r#"state rows = [["id": 0, "title": "Old"]]
Text("Rows")"#;
        let compiled = loom_compiler::compile(source, &loom_compiler::Options {
            libraries: &loom_compiler::libraries::Libraries::standard(),
            trust: loom_compiler::Trust::App,
            prelude: None,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        })
        .unwrap();
        let mut base = Scenario::default();
        let update = crate::json::parse(r#"[{"id":1,"title":"First"},{"id":2,"title":"Second"}]"#).unwrap();
        base.update.insert("rows".into(), update);
        let variant = Variant::all().next().unwrap();
        for (name, count) in [("none", 0), ("one", 1), ("many", data::MANY)] {
            let mut scenario = variant.scenario(&base, &compiled.document);
            assert!(scenario.update.is_empty());
            let generated = data::fill(name, &compiled.document, &mut scenario, data::MANY);
            assert_eq!(generated, count);
            let rows = scenario.state["rows"].as_list().unwrap();
            assert_eq!(rows.len(), count);
            if let Some(first) = rows.first() {
                assert_eq!(first.string("title"), Some("First"));
            }
        }
        assert_eq!(base.update["rows"].as_list().unwrap().len(), 2);
    }

    #[test]
    fn long_picture_text_keeps_ids_links_and_placeholders() {
        let row = crate::json::parse(r#"{"id":"stable","title":"Hi %@","body":"https://example.com"}"#).unwrap();
        let stressed = stress(&row, "rows");
        assert_eq!(stressed.field("id"), row.field("id"));
        assert_eq!(stressed.field("body"), row.field("body"));
        let title = stressed.string("title").unwrap();
        assert!(title.starts_with("Hi %@"));
        assert!(title.len() > "Hi %@".len());
        assert_eq!(title.matches("%@").count(), 1);
    }
}
