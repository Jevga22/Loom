use super::*;

pub(super) fn keys(v: &Value, allowed: &str) -> Result<(), String> {
    for (key, _) in entries(v) {
        if !allowed.split_ascii_whitespace().any(|k| k == &**key) {
            return Err(format!(
                "Remove unknown style field {key}. See loom_docs telegram-skins."
            ));
        }
    }
    Ok(())
}

pub(super) fn check_keys(s: &Value) -> Result<(), String> {
    for (path, text, integers, flags) in [
        (
            "",
            "glass sidebar folders bubbleTail fontFamily tabBar chatListButtons modal",
            "foldersWidth sidebarWidth",
            "bubbles",
        ),
        ("titlebar", "style color text", "", "unread"),
        (
            "motion",
            "curve",
            "duration layer section sectionShift header menuShow menuHide",
            "",
        ),
        ("menu", "", "radius padding itemHeight", ""),
        (
            "scrollbar",
            "day night",
            "width radius inset top bottom hoverWidth hold fade",
            "",
        ),
        ("chatHeader", "layout panels", "", "avatar"),
        ("composer", "layout panels", "", ""),
        ("toast", "", "fadeIn fadeOut duration", ""),
    ] {
        let val = if path.is_empty() { s } else { s.field(path) };
        let prefix = if path.is_empty() {
            "style".to_owned()
        } else {
            format!("style.{path}")
        };
        if !matches!(val, Value::Null | Value::Record(_)) {
            return Err(INVALID.into());
        }
        for (ty, fields) in [("String", text), ("Int", integers), ("Bool", flags)] {
            for k in fields.split_ascii_whitespace() {
                if has(val, k)
                    && !match ty {
                        "Int" => val.integer(k).is_some(),
                        "Bool" => matches!(val.field(k), Value::Bool(_)),
                        _ => val.string(k).is_some(),
                    }
                {
                    return Err(mismatch(val.field(k), &format!("{prefix}.{k}"), ty));
                }
            }
        }
    }
    for (prefix, map, ty) in [
        ("style.tokens", s.field("tokens"), "Int"),
        ("style.day", s.field("day"), "String"),
        ("style.night", s.field("night"), "String"),
    ] {
        if !matches!(map, Value::Null | Value::Record(_)) {
            return Err(INVALID.into());
        }
        for (k, v) in entries(map) {
            if (ty == "Int" && map.integer(k).is_none()) || (ty == "String" && v.as_str().is_none())
            {
                return Err(mismatch(v, &format!("{prefix}.{k}"), ty));
            }
        }
    }
    for key in ["palette", "accents", "wallpaper", "presentations"] {
        if !matches!(s.field(key), Value::Null | Value::Record(_)) {
            return Err(INVALID.into());
        }
    }
    for side in ["day", "night"] {
        let paper = s.field("wallpaper").field(side);
        if !matches!(paper.field("pattern"), Value::Null | Value::Bool(_)) {
            return Err(mismatch(
                paper.field("pattern"),
                &format!("style.wallpaper.{side}.pattern"),
                "Bool",
            ));
        }
        if paper
            .field("colors")
            .as_list()
            .is_some_and(|list| list.iter().any(|v| v.as_str().is_none()))
        {
            return Err(INVALID.into());
        }
    }

    if entries(s.field("accents")).any(|(_, colors)| {
        colors
            .as_list()
            .is_none_or(|list| list.iter().any(|v| v.as_str().is_none()))
    }) {
        return Err(INVALID.into());
    }

    keys(
        s,
        "tokens day night palette accents glass sidebar folders foldersWidth sidebarWidth bubbles bubbleTail settingsOrder titlebar fontFamily presentations motion chatHeader composer menu scrollbar wallpaper tabBar chatListButtons modal toast",
    )?;
    for (key, allowed) in [
        ("chatHeader", "layout avatar panels"),
        ("composer", "layout panels"),
        ("menu", "radius padding itemHeight day night"),
        (
            "scrollbar",
            "width radius inset top bottom hoverWidth hold fade day night",
        ),
        ("wallpaper", "day night"),
        (
            "motion",
            "duration layer section sectionShift header menuShow menuHide curve",
        ),
        ("toast", "fadeIn fadeOut duration"),
        ("palette", "day night"),
        ("accents", "day night"),
        ("titlebar", "style color text unread"),
    ] {
        keys(s.field(key), allowed)?
    }
    for side in ["day", "night"] {
        keys(
            s.field("wallpaper").field(side),
            "colors rotation pattern intensity",
        )?
    }
    for (_, p) in entries(s.field("presentations")) {
        keys(
            p,
            "kind width height margin verticalMargin top anchor animation dim",
        )?
    }
    Ok(())
}

fn color(s: &str) -> bool {
    matches!(s.len(), 7 | 9)
        && s.starts_with('#')
        && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}
fn has(v: &Value, k: &str) -> bool {
    !matches!(v.field(k), Value::Null)
}
fn one(v: &Value, k: &str, choices: &[&str]) -> bool {
    !has(v, k) || v.string(k).is_some_and(|s| choices.contains(&s))
}
fn range(v: &Value, k: &str, min: i64, max: i64) -> bool {
    !has(v, k) || v.integer(k).is_some_and(|n| (min..=max).contains(&n))
}
fn bounds(ranges: &Value, k: &str) -> Option<(i64, i64)> {
    match ranges.field(k).as_list()? {
        [Value::Int(lo), Value::Int(hi)] => Some((*lo, *hi)),
        _ => None,
    }
}
fn within(v: &Value, ranges: &Value) -> bool {
    entries(v).all(|(k, _)| bounds(ranges, k).is_none_or(|(min, max)| range(v, k, min, max)))
}

fn presentation(p: &Value) -> bool {
    let Some(kind) = p.as_str().or_else(|| p.string("kind")) else {
        return false;
    };
    matches!(kind, "modal" | "default" | "layer")
        && range(p, "width", 240, 720)
        && range(p, "height", 240, 1200)
        && range(p, "margin", 0, 120)
        && range(p, "verticalMargin", 0, 120)
        && one(p, "anchor", &["top", "bottom"])
        && one(p, "animation", &["slide", "fade"])
        && (!has(p, "dim") || p.string("dim").is_some_and(|s| s.len() == 9 && color(s)))
        && (!has(p, "top")
            || matches!(p.field("top").as_list(),Some([Value::Int(1..=120),Value::Int(lo),Value::Int(hi)]) if *lo>=0&&lo<=hi&&*hi<=120))
}

pub(super) fn validate(s: &Value, catalog: &Value) -> Result<(), String> {
    let tokens = s.field("tokens");
    for (key, _) in entries(tokens) {
        let Some((lo, hi)) = bounds(catalog.field("ranges"), key) else {
            return Err(format!(
                "Remove unknown token {key}. See loom_docs telegram-skins."
            ));
        };
        if !tokens.integer(key).is_some_and(|n| (lo..=hi).contains(&n)) {
            return Err(format!("Set tokens.{key} to an integer in {lo}...{hi}."));
        }
    }
    let bar = s.field("titlebar");
    if has(s, "titlebar")
        && (!has(bar, "style")
            || !one(bar, "style", &["filled", "system"])
            || !valid_id(bar.string("color").unwrap_or("card"))
            || !one(bar, "text", &["Telegram", "Telegram Desktop"]))
    {
        return Err("Use a system or filled titlebar, a palette key and Telegram or Telegram Desktop as text.".into());
    }
    let fonts = strings(catalog, "fontFamilies");
    if !one(s, "fontFamily", &fonts) {
        return Err(format!("Use fontFamily {}.", fonts.join(", ")));
    }
    let presets = s.field("presentations");
    if count(presets) > 64
        || entries(presets).any(|(key, v)| (&**key != "*" && !valid_id(key)) || !presentation(v))
    {
        return Err("Key presentations by screen id or \"*\" for every screen pushed into the main column, at most 64, each modal, default or a record (kind modal or layer, width 240–720, height 240–1200, margin and verticalMargin 0–120, top [ratio, min, max], anchor top or bottom, animation slide or fade, dim #RRGGBBAA).".into());
    }
    let motion = s.field("motion");
    if !within(motion, catalog.field("motionRanges"))
        || !one(
            motion,
            "curve",
            &["standard", "easeOut", "easeInOut", "desktop", "easeOutCirc"],
        )
    {
        return Err("Use motion.duration 0–350 ms, motion.layer, motion.section, motion.header, motion.menuShow and motion.menuHide 0–600 ms, motion.sectionShift 0–400 and curve standard, easeOut, easeInOut, desktop or easeOutCirc.".into());
    }
    if !one(s, "bubbleTail", &["ios", "tdesktop", "none"]) {
        return Err("Use bubbleTail ios, tdesktop or none.".into());
    }
    if !one(s, "glass", &["chrome", "flat", "classic", "default"])
        || !one(s, "sidebar", &["leading", "trailing"])
        || !one(s, "folders", &["leading", "trailing"])
        || !range(s, "foldersWidth", 48, 160)
        || !range(s, "sidebarWidth", 240, 480)
    {
        return Err("Unsupported skin style or size".into());
    }
    if has(s, "settingsOrder") {
        let order = strings(s, "settingsOrder");
        let allowed = [
            "general",
            "notifications",
            "privacy",
            "data",
            "sessions",
            "appearance",
            "language",
            "stickers",
            "filters",
        ];
        if order.len() != allowed.len() || !allowed.iter().all(|k| order.contains(k)) {
            return Err("Expected all settings sections exactly once".into());
        }
    }
    chrome(s, catalog)?;
    let allowed = strings(catalog, "paletteKeys");
    let alpha = strings(catalog, "translucentThemeKeys");
    for side in ["day", "night"] {
        if entries(s.field("palette").field(side))
            .any(|(key, v)| !allowed.contains(&key.as_ref()) || !v.as_str().is_some_and(color))
        {
            return Err(
                "Use palette keys from loom_docs telegram-skins with #RRGGBB or #RRGGBBAA colours."
                    .into(),
            );
        }
    }
    for side in ["day", "night"] {
        let colors = s.field(side);
        if count(colors) > 96
            || entries(colors).any(|(key, v)| {
                !valid_id(key)
                    || !v.as_str().is_some_and(|c| {
                        color(c) && (c.len() == 7 || alpha.contains(&key.as_ref()))
                    })
            })
        {
            return Err(format!(
                "Use up to 96 theme keys per theme with #RRGGBB colours; only {} take #RRGGBBAA.",
                alpha.join(", ")
            ));
        }
    }
    Ok(())
}

fn chrome(s: &Value, catalog: &Value) -> Result<(), String> {
    if !one(s, "tabBar", &["floating", "hidden"]) {
        return Err("Use tabBar floating or hidden.".into());
    }
    if !one(s, "chatListButtons", &["search", "title", "sidebar"]) {
        return Err("Use chatListButtons search, title or sidebar.".into());
    }
    if !one(s, "modal", &["default", "box"]) {
        return Err("Use modal default or box.".into());
    }
    for key in ["chatHeader", "composer"] {
        if ["layout", "panels"]
            .iter()
            .any(|k| !one(s.field(key), k, &["bubbles", "bar"]))
        {
            let suffix = if key == "chatHeader" {
                " and a boolean chatHeader.avatar"
            } else {
                ""
            };
            return Err(format!(
                "Use {key}.layout and {key}.panels bubbles or bar{suffix}."
            ));
        }
    }
    let menu = s.field("menu");
    if !within(menu, catalog.field("menuRanges"))
        || ["day", "night"].iter().any(|side| {
            entries(menu.field(side)).any(|(k, v)| {
                !matches!(&**k, "background" | "separator" | "text" | "icon")
                    || !v.as_str().is_some_and(color)
            })
        })
    {
        return Err("Use menu.radius 0–16, menu.padding 0–16, menu.itemHeight 22–44 and day or night background, separator, text and icon as #RRGGBB or #RRGGBBAA.".into());
    }
    let scroll = s.field("scrollbar");
    if !within(scroll, catalog.field("scrollbarRanges"))
        || ["day", "night"]
            .iter()
            .any(|side| has(scroll, side) && !scroll.string(side).is_some_and(color))
    {
        return Err("Use scrollbar.width 2–12, scrollbar.radius 0–6, scrollbar.inset 0–8, scrollbar.top and scrollbar.bottom 0–16, scrollbar.hoverWidth 2–12, scrollbar.hold 300–5000, scrollbar.fade 0–1000 and day or night as #RRGGBB or #RRGGBBAA.".into());
    }
    if !within(s.field("toast"), catalog.field("toastRanges")) {
        return Err(
            "Use toast.fadeIn 0–1000 ms, toast.fadeOut 0–2000 ms and toast.duration 1000–10000 ms."
                .into(),
        );
    }
    for side in ["day", "night"] {
        let colors = strings(s.field("accents"), side);
        if has(s.field("accents"), side)
            && (!(1..=12).contains(&colors.len())
                || colors.iter().any(|s| s.len() != 7 || !color(s)))
        {
            return Err("Use accents.day or accents.night with 1–12 #RRGGBB colors, the skin's own accent first.".into());
        }
    }
    for side in ["day", "night"] {
        let wallpaper = s.field("wallpaper").field(side);
        if matches!(wallpaper, Value::Null) {
            continue;
        }
        let colors = strings(wallpaper, "colors");
        if !(1..=4).contains(&colors.len())
            || colors.iter().any(|s| s.len() != 7 || !color(s))
            || !range(wallpaper, "rotation", 0, 359)
            || !range(wallpaper, "intensity", 0, 100)
        {
            return Err("Use wallpaper day or night with 1–4 #RRGGBB colors, rotation 0–359, intensity 0–100 and a boolean pattern.".into());
        }
    }
    Ok(())
}
