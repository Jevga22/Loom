mod folder;
mod sources;
mod style;
use crate::{
    Record, Value, files, json,
    protocol::{Fields, encode},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    rc::Rc,
};

const MAX_INPUT: usize = 2 << 20;
const LOOM: i64 = 10;
const INVALID: &str = "Expected a source skin package";
pub const USAGE: &str = "Usage: loom skin-check <skin folder or .tgskin> [--user] [--build <number>] [--emit <file>]\nCompiles the skin the way the app does when it opens it: the skin compiler service, then the app's validation of its reply. Parents named by extends come from <id>.tgskin or <id>/ next to the input. The skin and its parents count as official skins; --user checks the skin with the limits of an imported one. The build defaults to CFBundleVersion in Telegram-Mac/Info.plist. --emit writes the compiled official skin in the form the app restores at launch from OfficialSkins/<id>.compiled; it needs a .tgskin with its parents as .tgskin files next to it. Exits 1 when the app would refuse the skin or skip any of its components or icons.";

fn entries(v: &Value) -> impl Iterator<Item = (&Rc<str>, &Value)> {
    v.as_record().into_iter().flat_map(Record::iter)
}
fn count(v: &Value) -> usize {
    v.as_record().map_or(0, Record::len)
}
fn strings<'a>(v: &'a Value, key: &str) -> Vec<&'a str> {
    v.field(key)
        .as_list()
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_str)
        .collect()
}
fn record(v: Option<&Value>) -> Record {
    v.and_then(Value::as_record)
        .cloned()
        .unwrap_or_else(Record::empty)
}
fn bounded(s: &str) -> &str {
    &s[..s.floor_char_boundary(s.len().min(512))]
}
use crate::files::valid_id;

fn semver(text: &str) -> bool {
    let mut pieces = text.split('.');
    let mut positive = false;
    for _ in 0..3 {
        let Some(p) = pieces.next() else { return false };
        if !(1..=6).contains(&p.len()) || !p.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        positive |= p.bytes().any(|b| b != b'0')
    }
    positive && pieces.next().is_none()
}

fn required(v: &Value, path: &str, k: &str) -> Result<(), String> {
    if v.contains(k) {
        return Ok(());
    }
    let location = if path.is_empty() {
        String::new()
    } else {
        format!("Path: {path}. ")
    };
    Err(format!(
        "DecodingError.keyNotFound: Key '{k}' not found in keyed decoding container. {location}Debug description: No value associated with key CodingKeys(stringValue: \"{k}\", intValue: nil) (\"{k}\")."
    ))
}

fn mismatch(v: &Value, path: &str, ty: &str) -> String {
    let kind = match v {
        Value::Bool(_) => "bool",
        Value::Int(_) | Value::Double(_) => "number",
        Value::String(_) => "a string",
        Value::Record(_) => "a dictionary",
        Value::List(_) => "an array",
        _ => "null",
    };
    format!(
        "DecodingError.typeMismatch: Expected value of type {ty}. Path: {path}. Debug description: Expected to decode {ty} but found {kind} instead."
    )
}

fn parse(layer: &Value) -> Result<&Value, String> {
    if layer.as_record().is_none()
        || entries(layer).any(|(key, _)| {
            !matches!(
                &**key,
                "manifest"
                    | "formatVersion"
                    | "style"
                    | "theme"
                    | "screens"
                    | "components"
                    | "replacements"
                    | "icons"
                    | "assets"
                    | "slots"
            )
        })
    {
        return Err(INVALID.into());
    }
    required(layer, "", "manifest")?;
    let m = layer.field("manifest");
    for k in [
        "id",
        "name",
        "author",
        "version",
        "minimumBuild",
        "maximumBuild",
        "minimumLoom",
        "maximumLoom",
    ] {
        required(m, "manifest", k)?;
        if k == "version"
            && let Some(s) = m.string(k)
        {
            if !semver(s) {
                return Err("DecodingError.dataCorrupted: Data was corrupted. Path: manifest.version. Debug description: Use a semantic version such as 1.2.0".into());
            }
        } else if matches!(k, "id" | "name" | "author") {
            if m.string(k).is_none() {
                return Err(mismatch(m.field(k), &format!("manifest.{k}"), "String"));
            }
        } else if m.integer(k).is_none()
            || k.ends_with("Loom") && !matches!(m.integer(k), Some(0..=65535))
        {
            return Err(mismatch(
                m.field(k),
                &format!("manifest.{k}"),
                if k.ends_with("Loom") { "UInt16" } else { "Int" },
            ));
        }
    }
    for k in ["extends", "platform", "release"] {
        if !matches!(m.field(k), Value::Null | Value::String(_)) {
            return Err(mismatch(m.field(k), &format!("manifest.{k}"), "String"));
        }
    }
    if !matches!(m.field("abstract"), Value::Null | Value::Bool(_))
        || !matches!(m.field("contracts"), Value::Null | Value::Record(_))
        || entries(m.field("contracts")).any(|(k, _)| m.field("contracts").integer(k).is_none())
    {
        return Err(INVALID.into());
    }
    for k in [
        "style",
        "theme",
        "assets",
        "slots",
        "components",
        "replacements",
        "screens",
        "icons",
    ] {
        if !matches!(layer.field(k), Value::Null | Value::Record(_)) {
            return Err(INVALID.into());
        }
        if !matches!(k, "style" | "theme" | "assets")
            && entries(layer.field(k)).any(|(_, v)| v.as_str().is_none())
        {
            return Err(INVALID.into());
        }
    }
    if !matches!(layer.field("formatVersion"), Value::Null)
        && !matches!(layer.integer("formatVersion"), Some(1 | 2))
    {
        return Err(
            "Incompatible skin format. Export a version 1 or 2 .tgskin or update Telegram.".into(),
        );
    }
    style::check_keys(layer.field("style"))?;
    style::keys(layer.field("theme"), "icons")?;
    Ok(m)
}

fn manifest(m: &Value, build: i64, theme: &Value, catalog: &Value) -> Result<(), String> {
    let id = m.string("id").unwrap();
    let label = |k| {
        m.string(k).is_some_and(|s| {
            s.len() <= 100 && !s.trim().is_empty() && !s.chars().any(char::is_control)
        })
    };
    let min = m.integer("minimumBuild").unwrap();
    let max = m.integer("maximumBuild").unwrap();
    let lo = m.integer("minimumLoom").unwrap();
    let hi = m.integer("maximumLoom").unwrap();
    if !valid_id(id)
        || id.bytes().any(|b| b.is_ascii_uppercase())
        || matches!(id, "builtin" | "add")
        || !label("name")
        || !label("author")
        || min < 0
        || m.integer("version")
            .is_some_and(|v| v < 0 || !semver(m.string("release").unwrap_or(&format!("{v}.0.0"))))
        || m.string("extends").is_some_and(|p| !valid_id(p) || p == id)
    {
        return Err("Use a lowercase skin id, a short name and author, a semantic version and a different parent id.".into());
    }
    if count(m.field("contracts")) > 2048 {
        return Err("Name at most 2048 contract versions in manifest.contracts.".into());
    }
    if let Some(p) = m.string("platform")
        && p != "macos"
    {
        return Err(format!(
            "Incompatible skin. It is made for {}; this app is macos.",
            p.chars().take(16).collect::<String>()
        ));
    }
    let icons = theme.field("icons");
    let roles = strings(catalog, "roles");
    if count(icons) > 256
        || entries(icons)
            .any(|(key, v)| !valid_id(key) || !v.as_str().is_some_and(|role| roles.contains(&role)))
    {
        return Err(format!(
            "Map theme.icons keys to a role: {}.",
            roles.join(", ")
        ));
    }
    if !(min..=max).contains(&build) || !(lo..=hi).contains(&LOOM) {
        return Err(format!(
            "Incompatible skin. Requires Telegram build {min}–{max} and Loom {lo}–{hi}. Installed build {build}, Loom {LOOM}. Get an updated skin."
        ));
    }
    Ok(())
}

fn merge(mut base: Record, child: &Value, depth: u8) -> Record {
    for (k, v) in entries(child) {
        if matches!(v, Value::Null) {
            base.remove(k)
        } else if depth < 3
            && v.as_record().is_some()
            && let Some(prev) = base.get(k).and_then(Value::as_record)
        {
            base.set(k, Value::Record(merge(prev.clone(), v, depth + 1)))
        } else {
            base.set(k, v.clone())
        }
    }
    base
}

fn layers(path: &Path, catalog: &Value) -> Result<Vec<Value>, String> {
    let dir = path.parent().ok_or(INVALID)?;
    let mut next = path.to_owned();
    let mut layers = Vec::new();
    let mut seen = BTreeSet::new();
    loop {
        let layer = folder::load(&next, catalog)?;
        let m = parse(&layer)?;
        if let Some(child) = layers.last() {
            let c: &Value = child;
            let c = c.field("manifest");
            if c.string("extends") != m.string("id") {
                return Err(format!(
                    "{} must name {} in manifest.extends",
                    c.string("id").unwrap(),
                    m.string("id").unwrap()
                ));
            }
        }
        let parent = m.string("extends").map(str::to_owned);
        layers.push(layer);
        let Some(parent) = parent else { break };
        if !valid_id(&parent) {
            return Err("Invalid parent skin id".into());
        }
        if layers.len() >= 4 || !seen.insert(parent.clone()) {
            return Err(format!("needs-parent:{parent}"));
        }
        next = dir.join(format!("{parent}.tgskin"));
        if !next.exists() {
            next = dir.join(&parent)
        }
        if !next.exists() {
            return Err(format!(
                "Missing parent skin {parent}: no {parent}.tgskin or {parent}/ in {}",
                dir.display()
            ));
        }
    }
    layers.reverse();
    Ok(layers)
}

fn app_build(path: &Path) -> Option<i64> {
    let cwd = std::env::current_dir().ok()?;
    for dir in path.ancestors().skip(1).chain([cwd.as_path()]) {
        let Ok(text) = std::fs::read_to_string(dir.join("Telegram-Mac/Info.plist")) else {
            continue;
        };
        if let Some((_, suffix)) = text.split_once("<key>CFBundleVersion</key>") {
            return suffix
                .trim_start()
                .strip_prefix("<string>")?
                .split_once("</string>")?
                .0
                .parse()
                .ok();
        }
    }
    None
}

pub struct Options<'a> {
    path: &'a str,
    user: bool,
    build: Option<i64>,
    emit: Option<&'a str>,
}
impl<'a> Options<'a> {
    pub fn parse(args: &'a [String]) -> Option<Self> {
        let (mut path, mut user, mut build, mut emit) = (None, false, None, None);
        let mut rest = args.iter().map(String::as_str);
        while let Some(arg) = rest.next() {
            match arg {
                "--user" => user = true,
                "--build" => build = Some(rest.next()?.parse().ok()?),
                "--emit" => emit = Some(rest.next()?),
                _ if path.is_none() && !arg.starts_with('-') => path = Some(arg),
                _ => return None,
            }
        }
        Some(Self {
            path: path?,
            user,
            build,
            emit,
        })
    }
    fn check(&self, path: &Path) -> Result<(bool, String), String> {
        let build = self.build.or_else(|| app_build(path)).ok_or_else(|| {
            format!(
                "Pass --build: no Telegram-Mac/Info.plist above {} or the current folder",
                self.path
            )
        })?;
        let catalog = json::read(include_bytes!("../../resources/skin.json"), 65536, 24, true)
            .expect("skin catalog");
        let layers = layers(path, &catalog)?;
        let chain = layers
            .iter()
            .map(|l| l.field("manifest").string("id").unwrap())
            .collect::<Vec<_>>();
        let id = chain.last().unwrap();
        let failures = sources::check(&layers, &catalog, build, self.user)?;
        if self.emit.is_some() {
            if self.user || !path.extension().is_some_and(|s| s == "tgskin") {
                return Err("--emit takes an official .tgskin".into());
            }
            return Err("Compiled skin emission requires the host package encoder.".into());
        }
        let mut lines = failures
            .iter()
            .map(|(k, e)| format!("{id}: skipped {k}: {}", bounded(e)))
            .collect::<Vec<_>>();
        let result = if failures.is_empty() {
            "ok".into()
        } else {
            format!("{} skipped", failures.len())
        };
        let kind = if self.user { "user" } else { "official" };
        lines.push(format!(
            "{id}: {result} ({}, build {build}, Loom {LOOM}, {kind} limits)",
            chain.join(" > ")
        ));
        Ok((failures.is_empty(), lines.join("\n")))
    }
    pub fn run(&self) -> (bool, String) {
        let path = std::path::absolute(self.path).unwrap_or_else(|_| PathBuf::from(self.path));
        self.check(&path).unwrap_or_else(|e| {
            (
                false,
                format!(
                    "{}: refused: {}",
                    path.file_stem().unwrap_or_default().to_string_lossy(),
                    bounded(&e)
                ),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input(text: &str) -> Value {
        json::read(text.as_bytes(), 65536, 24, true).unwrap()
    }
    fn validate(style: &str) -> Result<(), String> {
        let s = input(style);
        style::check_keys(&s)?;
        style::validate(&s, &input(include_str!("../../resources/skin.json")))
    }
    #[test]
    fn motion_keys_are_bounded() {
        validate(r#"{"motion":{"curve":"easeOutCirc","duration":200,"layer":200,"section":240,"sectionShift":100,"header":150,"menuShow":200,"menuHide":150}}"#).unwrap();
        validate(r#"{"motion":{"duration":120}}"#).unwrap();
        for field in [
            r#""curve":"easeOutBack""#,
            r#""duration":351"#,
            r#""layer":601"#,
            r#""layer":-1"#,
            r#""section":601"#,
            r#""sectionShift":401"#,
            r#""header":601"#,
            r#""header":-1"#,
            r#""menuShow":601"#,
            r#""menuHide":-1"#,
            r#""menuHide":"150""#,
            r#""ripple":650"#,
        ] {
            assert!(
                validate(&format!(r#"{{"motion":{{{field}}}}}"#)).is_err(),
                "{field}"
            )
        }
    }
    #[test]
    fn style_and_version_boundaries() {
        for style in [
            r#"{"motion":{"curve":"custom"}}"#,
            r#"{"motion":{"spring":100}}"#,
            r#"{"titlebar":{"style":"filled","text":"Enter your password"}}"#,
            r#"{"presentations":{"not a screen":"modal"}}"#,
            r#"{"presentations":{"contacts.list":{"kind":"modal","height":2000}}}"#,
            r#"{"presentations":{"contacts.list":{"kind":"modal","verticalMargin":200}}}"#,
            r#"{"tokens":{"badFont":14}}"#,
            r##"{"day":{"text":"#BAD"}}"##,
            r#"{"unknown":1}"#,
            r#"{"fontFamily":"Comic Sans"}"#,
            r#"{"fontFamily":1}"#,
            r#"{"titlebar":{"style":"filled","unread":"yes"}}"#,
            r#"{"titlebar":{"style":"filled","count":true}}"#,
        ] {
            assert!(validate(style).is_err(), "{style}")
        }
        let entries = (0..65)
            .map(|n| format!(r#""screen.page{n}":"modal""#))
            .collect::<Vec<_>>()
            .join(",");
        assert!(validate(&format!(r#"{{"presentations":{{{entries}}}}}"#)).is_err());
        validate(r#"{"fontFamily":"openSans","titlebar":{"style":"filled","text":"Telegram","unread":true}}"#).unwrap();
        validate(r#"{"presentations":{"contacts.list":{"kind":"modal","width":400,"height":600,"verticalMargin":40},"media.gallery.any":"modal"}}"#).unwrap();
        let mut data = input(
            r#"{"formatVersion":3,"manifest":{"name":"Skin","id":"test","author":"Proof","version":"1.0.0","minimumBuild":0,"maximumBuild":20,"minimumLoom":9,"maximumLoom":10},"screens":{"settings.aitools":"Text(1)","developer.workspace":"Text(1)"}}"#,
        );
        assert!(parse(&data).unwrap_err().contains("Incompatible skin"));
        if let Value::Record(r) = &mut data {
            r.set("formatVersion", Value::Int(2))
        }
        parse(&data).unwrap();
        assert_eq!(
            sources::check(
                &[data],
                &input(include_str!("../../resources/skin.json")),
                12,
                true
            )
            .unwrap()
            .len(),
            2
        )
    }
    #[test]
    fn the_catalog_knows_the_contracts_of_the_official_skins() {
        validate(r##"{"tokens":{"walletCardInset":40,"memberRowHeight":58},"accents":{"day":["#40A7E3","#45BCE7"],"night":["#5288C1"]}}"##).unwrap();
        let thirteen = vec![r##""#40A7E3""##; 13].join(",");
        for accents in [
            r#"{"day":[]}"#.to_owned(),
            format!(r#"{{"day":[{thirteen}]}}"#),
            r##"{"night":["#40A7E3FF"]}"##.to_owned(),
            r#"{"night":["blue"]}"#.to_owned(),
            r#"{"night":[1]}"#.to_owned(),
            r##"{"day":"#40A7E3"}"##.to_owned(),
            r##"{"dusk":["#40A7E3"]}"##.to_owned(),
        ] {
            assert!(
                validate(&format!(r#"{{"accents":{accents}}}"#)).is_err(),
                "{accents}"
            )
        }
        let skin = input(
            r#"{"formatVersion":2,"manifest":{"name":"Desktop","id":"desktop-base","author":"Telegram","version":"1.0.0","minimumBuild":0,"maximumBuild":20,"minimumLoom":9,"maximumLoom":10,"contracts":{"AudioDurationPill":2,"StickerSearchStatus":1}},"components":{"AudioDurationPill":"component AudioDurationPill(a, v) { Text(\"0:01\") }","StickerSearchStatus":"component StickerSearchStatus(searchLoading, search, category, columns = 5, side = 60) { Text(search) }"}}"#,
        );
        let catalog = input(include_str!("../../resources/skin.json"));
        assert_eq!(
            sources::check(&[skin], &catalog, 12, false).unwrap(),
            BTreeMap::new()
        );
    }
    #[test]
    fn inheritance_deletes_nulls_and_replaces_lists() {
        let base = input(r#"{"a":{"b":1,"c":2},"d":[1,2]}"#);
        let result = merge(
            base.as_record().unwrap().clone(),
            &input(r#"{"a":{"b":null,"x":4},"d":[3]}"#),
            0,
        );
        assert_eq!(
            encode(&Value::Record(result)),
            r#"{"a":{"c":2,"x":4},"d":[3]}"#
        );
    }
}
