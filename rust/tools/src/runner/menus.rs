use super::{locale::Formats, values::reason};
use crate::{Record, Value, protocol::object};
use loom_compiler::{Options, Trust, libraries::Libraries};
use loom_runtime::{
    controls::menu_stack::{ENABLED, HOVERS, INERT, PICKS_WITH_SUBMENU, Row, SEPARATOR, SUBMENU},
    display::Rgba,
    environment::Environment,
};
use loom_strings::{Keys, characters, emoji_properties, key_label};
use std::collections::BTreeMap;

const CHROME: &str = include_str!("../../resources/desktop-menu.loom");
const LONGEST: usize = 30;
const KEPT: usize = 27;
const MOST_SPANS: usize = 512;
const KEY_BYTES: usize = 1 << 16;
const EMOJI: u8 = 1;
const TILE: f64 = 26.;
const SPINNER: f64 = 16.;

pub fn chrome() -> Result<Vec<u8>, String> {
    let libraries = Libraries::standard();
    let options = Options { trust: Trust::App, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    Ok(loom_compiler::compile(CHROME, &options).map_err(|error| error.to_string())?.document.encoded()?)
}

pub fn environment(palette: &[(String, Rgba)]) -> Result<Environment<'static>, String> {
    let environment = Environment::new(&[], &[]).map_err(reason)?;
    let environment = environment.with_fact_host(&Formats::OPCODES, Formats::system().as_ref()).with_library_host(Formats::system().clone());
    environment.with_palette(palette.iter().map(|(name, rgba)| (name.as_str(), *rgba))).map_err(reason)
}

struct Item {
    row: Row,
    id: Value,
    picks: bool,
    data: Value,
}

#[derive(Clone, Default)]
struct Names {
    ids: Vec<Value>,
    paths: Vec<(u64, Value)>,
}

fn place<T: PartialEq>(list: &mut Vec<T>, item: T) -> u64 {
    let at = list.iter().position(|known| *known == item).unwrap_or(list.len());
    if at == list.len() {
        list.push(item);
    }
    at as u64 + 1
}

#[derive(Default)]
pub struct Menu {
    names: Names,
    levels: BTreeMap<u64, Vec<Item>>,
    pub notes: Vec<String>,
}

fn spans_text(spans: &Value) -> String {
    let items = spans.as_list().unwrap_or_default().iter().take(MOST_SPANS);
    items.map(|item| item.as_record().map_or_else(|| item.text(), |item| item.get("text").map(Value::text).unwrap_or_default())).collect()
}

fn searchable(title: &str) -> String {
    characters(title).filter(|letter| letter.is_ascii() || !letter.chars().any(|letter| emoji_properties(letter) & EMOJI != 0)).collect()
}

fn purified(items: Vec<Item>) -> Vec<Item> {
    let mut kept = Vec::<Item>::with_capacity(items.len());
    let is_separator = |item: &Item| item.row.flags & SEPARATOR != 0;
    for item in items {
        if !is_separator(&item) || kept.last().is_some_and(|last| !is_separator(last)) {
            kept.push(item);
        }
    }
    if kept.last().is_some_and(is_separator) {
        kept.pop();
    }
    kept
}

fn drawing(name: &str, is_known: bool) -> [Value; 2] {
    let is_art = name.starts_with("icon.") || is_known;
    let shown = if is_art || name.starts_with("lottie:") { name.to_owned() } else { format!("lottie:{name}") };
    [Value::string(&shown), Value::Bool(is_art)]
}

fn slider(value: &Value, is_picture: &dyn Fn(&str) -> bool) -> Option<Value> {
    let fields = value.as_record()?;
    let number = |name: &str| fields.get(name).and_then(Value::as_finite_double);
    let text = |name: &str| fields.get(name).filter(|value| !value.is_null()).map(Value::text);
    let (low, high) = (number("min").unwrap_or(0.), number("max").unwrap_or(1.));
    if low >= high {
        return None;
    }
    let icon = text("icon").unwrap_or_default();
    let off = text("iconOff").or_else(|| text("mutedIcon")).filter(|name| !name.is_empty()).unwrap_or_else(|| icon.clone());
    let [name, art] = drawing(&icon, is_picture(&icon));
    let [off, off_art] = drawing(&off, is_picture(&off));
    let change = fields.get("onChange").filter(|name| name.as_str().is_some_and(|name| !name.is_empty()));
    Some(object([
        ("min", Value::Double(low)),
        ("max", Value::Double(high)),
        ("value", Value::Double(number("value").map_or(low, |value| value.clamp(low, high)))),
        ("mid", Value::Double(number("mid").map_or(low + (high - low) / 2., |mid| mid.clamp(low, high)))),
        ("speed", Value::Bool(icon == "menu_speed")),
        ("name", if icon.is_empty() { Value::Null } else { name }),
        ("art", art),
        ("off", off),
        ("offArt", off_art),
        ("change", change.cloned().unwrap_or(Value::Null)),
    ]))
}

fn tile(value: &Value, is_picture: &dyn Fn(&str) -> bool) -> Option<Value> {
    let fields = value.as_record()?;
    let text = |name: &str| fields.get(name).filter(|value| !value.is_null()).map(Value::text).filter(|text| !text.is_empty());
    let id = fields.get("id").cloned().unwrap_or(Value::Null);
    let found = ["media", "image", "icon"].into_iter().find_map(|kind| Some((kind, text(kind)?)));
    if id.is_null() && found.is_none() {
        return None;
    }
    let (kind, source) = found.unwrap_or(("media", String::new()));
    let [name, art] = if kind == "icon" { drawing(&source, is_picture(&source)) } else { [Value::string(&source), Value::Bool(kind == "image")] };
    let label = text("label").or_else(|| Some(id.text()).filter(|text| !id.is_null() && !text.is_empty())).unwrap_or(source);
    let size = fields.get("size").and_then(Value::as_finite_double).filter(|size| *size > 0.).unwrap_or(TILE);
    Some(object([("id", id), ("name", name), ("art", art), ("size", Value::Double(size)), ("label", Value::string(&label))]))
}

impl Menu {
    pub fn read(values: &[Value], is_picture: &dyn Fn(&str) -> bool) -> Self {
        let mut menu = Self::default();
        menu.level(values, 0, is_picture);
        menu
    }

    pub fn updated(&self, values: &[Value], is_picture: &dyn Fn(&str) -> bool) -> Self {
        let mut menu = Self { names: self.names.clone(), ..Self::default() };
        menu.level(values, 0, is_picture);
        menu
    }

    pub fn rows(&self, level: u64) -> Vec<Row> {
        self.items(level).iter().map(|item| item.row.clone()).collect()
    }

    pub fn shown(&self, level: u64) -> Value {
        Value::list(self.items(level).iter().map(|item| item.data.clone()).collect())
    }

    pub fn picks(&self, level: u64, row: usize) -> bool {
        self.items(level).get(row).is_some_and(|item| item.picks)
    }

    pub fn id(&self, level: u64, row: usize) -> Value {
        self.items(level).get(row).map_or(Value::Null, |item| item.id.clone())
    }

    pub fn level_id(&self, level: u64) -> Value {
        let at = usize::try_from(level).ok().and_then(|level| level.checked_sub(1));
        at.and_then(|at| self.names.paths.get(at)).map_or(Value::Null, |(_, id)| id.clone())
    }

    fn items(&self, level: u64) -> &[Item] {
        self.levels.get(&level).map_or(&[], Vec::as_slice)
    }

    fn level(&mut self, values: &[Value], level: u64, is_picture: &dyn Fn(&str) -> bool) -> bool {
        let items = values.iter().enumerate().filter_map(|(at, value)| self.item(value, at, level, is_picture)).collect();
        let items = purified(items);
        let has_rows = !items.is_empty();
        if has_rows {
            self.levels.insert(level, items);
        }
        has_rows
    }

    fn item(&mut self, value: &Value, at: usize, level: u64, is_picture: &dyn Fn(&str) -> bool) -> Option<Item> {
        let alone = [("title".into(), value.clone())];
        let fields = value.as_record().cloned().unwrap_or_else(|| Record::from_pairs(alone));
        let field = |name: &str| fields.get(name).filter(|value| !value.is_null());
        if field("media").is_some() {
            self.notes.push("menu row with media is not drawn".into());
            return None;
        }
        let flag = |name: &str, missing: bool| field(name).map_or(missing, Value::is_truthy);
        let text = |name: &str| field(name).map(Value::text).unwrap_or_default();
        let id = field("id").cloned().unwrap_or(Value::Int(at as i64));
        let source = place(&mut self.names.paths, (level, id.clone()));
        let has_submenu = self.level(field("items").and_then(Value::as_list).unwrap_or_default(), source, is_picture);
        let shown_slider = field("slider").map(|value| slider(value, is_picture));
        let strip = field("strip").map(|value| value.as_list().unwrap_or_default().iter().filter_map(|value| tile(value, is_picture)).collect::<Vec<_>>());
        if flag("omitEmpty", false) && !has_submenu || strip.as_ref().is_some_and(Vec::is_empty) || matches!(shown_slider, Some(None)) {
            return None;
        }
        let spans = field("spans").filter(|spans| !spans_text(spans).is_empty());
        let name = field("title").map(Value::text).or_else(|| spans.map(spans_text)).unwrap_or_default();
        let (is_heading, is_enabled, is_separator) = (flag("header", false), flag("enabled", true), flag("separator", false));
        let is_inert = is_heading || field("follow").is_some() || shown_slider.is_some() || strip.is_some();
        let wrap = field("wrap").and_then(Value::as_finite_double).unwrap_or(0.).max(0.);
        let is_cut = spans.is_none() && !flag("full", false) && wrap == 0. && !is_inert && characters(&name).nth(LONGEST).is_some();
        let title = if is_cut { characters(&name).take(KEPT).chain(["..."]).collect() } else { name.clone() };
        let accessory = field("accessory").and_then(Value::as_record);
        let accessory = |name: &str| accessory.and_then(|fields| fields.get(name)).filter(|value| !value.is_null());
        let number = |name: &str, missing: f64| Value::Double(accessory(name).and_then(Value::as_finite_double).filter(|value| *value > 0.).unwrap_or(missing));
        let color = |missing: &str| accessory("color").cloned().unwrap_or_else(|| Value::string(missing));
        let badge = accessory("text").map(|text| object([("text", Value::string(&text.text())), ("color", color("white")), ("gap", number("gap", 0.))]));
        let spinner = accessory("spinner").filter(|value| value.is_truthy()).map(|_| {
            object([("color", color("secondary")), ("width", number("width", SPINNER)), ("height", number("height", SPINNER)), ("gap", number("gap", 0.))])
        });
        let (detail, subtitle, key) = (text("detail"), text("subtitle"), text("key"));
        let picks = flag("picks", true);
        let lines = if wrap > 0. { 0 } else if name.contains('\n') { 2 } else { 1 };
        let data = object([
            ("id", id.clone()),
            ("title", Value::string(&title)),
            ("name", Value::string(&name)),
            ("separator", Value::Bool(is_separator)),
            ("heading", Value::Bool(is_heading)),
            ("enabled", Value::Bool(is_enabled)),
            ("quiet", Value::Bool(is_heading || !is_enabled)),
            ("red", Value::Bool(flag("destructive", false))),
            ("checked", Value::Bool(flag("checked", false))),
            ("picks", Value::Bool(picks)),
            ("opens", Value::Bool(has_submenu)),
            ("strong", Value::Bool(detail.is_empty() && !subtitle.is_empty())),
            ("detail", Value::string(if detail.is_empty() { &subtitle } else { &detail })),
            ("key", Value::string(key_label(&key, Keys::HERE, KEY_BYTES).as_deref().unwrap_or(&key))),
            ("wrap", Value::Double(wrap)),
            ("lines", Value::Int(lines)),
            ("spans", spans.cloned().unwrap_or(Value::Null)),
            ("badge", badge.unwrap_or(Value::Null)),
            ("spinner", spinner.unwrap_or(Value::Null)),
            ("slider", shown_slider.flatten().unwrap_or(Value::Null)),
            ("strip", strip.map_or(Value::Null, Value::list)),
            ("follow", field("follow").filter(|follow| !follow.text().is_empty()).cloned().unwrap_or(Value::Null)),
            ("preset", field("sliderPreset").cloned().unwrap_or(Value::Null)),
        ]);
        let flags = [
            (is_separator, SEPARATOR),
            (is_inert, INERT),
            (is_enabled && !is_heading, ENABLED),
            (has_submenu, SUBMENU),
            (has_submenu && field("id").is_some() && picks, PICKS_WITH_SUBMENU),
            (flag("hover", false) && !is_inert && !has_submenu, HOVERS),
        ];
        let row = Row {
            searchable: searchable(&name),
            title: name,
            equivalent: key,
            id: place(&mut self.names.ids, id.clone()),
            source: if has_submenu { source } else { 0 },
            flags: flags.iter().filter(|(is_on, _)| *is_on).fold(0, |flags, (_, flag)| flags | flag),
        };
        Some(Item { row, id, picks, data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn read(text: &str) -> Menu {
        Menu::read(json::parse(text).unwrap().as_list().unwrap(), &|name| name == "own")
    }

    fn shown(menu: &Menu, level: u64, field: &str) -> Vec<String> {
        menu.shown(level).as_list().unwrap().iter().map(|row| row.as_record().unwrap().get(field).unwrap().text()).collect()
    }

    #[test]
    fn the_page_of_a_menu_is_compiled() {
        assert!(!chrome().unwrap().is_empty());
        environment(&[("card".into(), [1.; 4])]).unwrap();
    }

    #[test]
    fn rows_are_read_from_the_values_of_a_page() {
        let menu = read(
            r#"[{"separator":true},"Reply",{"separator":true},{"separator":true},{"title":"Info","header":true},{"title":"Pin","id":"pin","enabled":false},
            {"title":"Mute 🔕","id":"mute","items":[{"title":"Hour","id":60},{"separator":true}]},{"title":"None","items":[],"omitEmpty":true},
            {"title":"A title of more than thirty letters","key":"⌘C","subtitle":"small","picks":false,"hover":true},{"media":"a"},{"separator":true}]"#,
        );
        let rows = menu.rows(0);
        assert_eq!(rows.iter().map(|row| row.title.as_str()).collect::<Vec<_>>(), ["Reply", "", "Info", "Pin", "Mute 🔕", "A title of more than thirty letters"]);
        assert_eq!(
            rows.iter().map(|row| row.flags).collect::<Vec<_>>(),
            [ENABLED, SEPARATOR | ENABLED, INERT, 0, ENABLED | SUBMENU | PICKS_WITH_SUBMENU, ENABLED | HOVERS]
        );
        assert_eq!((rows[4].searchable.as_str(), rows[5].equivalent.as_str()), ("Mute ", "⌘C"));
        assert_eq!((menu.id(0, 0), menu.id(0, 3), menu.picks(0, 4), menu.picks(0, 5)), (Value::Int(1), Value::string("pin"), true, false));
        assert_eq!(shown(&menu, 0, "title")[5], "A title of more than thirty...");
        assert_eq!((&*shown(&menu, 0, "detail")[5], &*shown(&menu, 0, "strong")[5]), ("small", "true"));
        let hours = rows[4].source;
        assert_eq!(menu.rows(hours).len(), 1);
        assert_eq!((menu.id(hours, 0), menu.level_id(hours), menu.level_id(0)), (Value::Int(60), Value::string("mute"), Value::Null));
        assert_eq!(menu.notes, ["menu row with media is not drawn"]);
    }

    #[test]
    fn sliders_and_tiles_are_checked() {
        let menu = read(
            r#"[{"slider":{"min":2,"max":1}},{"slider":{"max":4,"value":9,"icon":"own"},"title":"Volume"},{"strip":[]},
            {"strip":[{"id":1,"icon":"own"},{"id":2,"media":"star","size":40,"label":"Star"},{}]}]"#,
        );
        assert_eq!(menu.rows(0).iter().map(|row| row.flags).collect::<Vec<_>>(), [INERT | ENABLED; 2]);
        let sliders = shown(&menu, 0, "slider");
        let known = object([
            ("min", Value::Double(0.)), ("max", Value::Double(4.)), ("value", Value::Double(4.)), ("mid", Value::Double(2.)), ("speed", Value::Bool(false)),
            ("name", Value::string("own")), ("art", Value::Bool(true)), ("off", Value::string("own")), ("offArt", Value::Bool(true)), ("change", Value::Null),
        ]);
        assert_eq!(sliders[0], known.text());
        let tiles = menu.shown(0).as_list().unwrap()[1].as_record().unwrap().get("strip").unwrap().clone();
        let tiles = tiles.as_list().unwrap().iter().map(|tile| {
            let tile = tile.as_record().unwrap();
            ["name", "art", "size", "label"].map(|name| tile.get(name).unwrap().text()).join(" ")
        });
        assert_eq!(tiles.collect::<Vec<_>>(), ["own true 26 1", "star false 40 Star"]);
    }

    #[test]
    fn a_changed_menu_keeps_the_numbers_of_its_rows() {
        let old = read(r#"[{"title":"A","id":"a"},{"title":"B","id":"b","items":["C"]}]"#);
        let new = json::parse(r#"[{"title":"New"},{"title":"B","id":"b","items":["C","D"]}]"#).unwrap();
        let new = old.updated(new.as_list().unwrap(), &|_| false);
        let [before, after] = [&old, &new].map(|menu| menu.rows(0).pop().unwrap());
        assert_eq!((before.id, before.source), (after.id, after.source));
        assert_eq!(new.rows(after.source).len(), 2);
        assert_ne!(old.rows(0)[0].id, new.rows(0)[0].id);
    }
}
