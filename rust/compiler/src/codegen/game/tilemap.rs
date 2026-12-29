use super::{Codegen, Location, Record, Result, Value, Values, atlas_layout, error, record, size};
use loom_tiled_import::{Collision, Layer, MapObject, TileInfo, Tilemap, Tileset};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

const MAX_CELLS: usize = 1 << 20;

fn encode_gids(ids: &[u32]) -> Value {
    let mut bytes = Vec::new();
    let mut start = 0;
    while start < ids.len() {
        let mut end = start + 1;
        while end < ids.len() && ids[end] == ids[start] {
            end += 1;
        }
        for mut value in [(end - start) as u32, ids[start]] {
            while value >= 128 {
                bytes.push(value as u8 | 128);
                value >>= 7;
            }
            bytes.push(value as u8);
        }
        start = end;
    }
    Value::string(&crate::standard::base64_encode(&bytes))
}

fn int(n: usize) -> Value {
    Value::Int(n as i64)
}
fn number(n: f32) -> Value {
    Value::Double(n as f64)
}

fn encode(map: Tilemap, pixels: &HashMap<String, Value>) -> Value {
    let tilesets = map
        .tilesets
        .into_iter()
        .map(|t| {
            let tiles = t
                .tiles
                .into_iter()
                .map(|(id, info)| {
                    let shapes = info
                        .shapes
                        .into_iter()
                        .map(|shape| Value::list(shape.into_iter().flatten().map(number).collect()))
                        .collect();
                    Value::list(vec![
                        int(id as usize),
                        int(info.collision as usize),
                        Value::string(info.trigger.as_deref().unwrap_or("")),
                        Value::list(shapes),
                    ])
                })
                .collect();
            let mut fields = vec![
                ("first", int(t.first_gid as usize)),
                ("image", Value::string(&t.image)),
                ("iw", int(t.image_width)),
                ("ih", int(t.image_height)),
                ("tw", int(t.tile_width)),
                ("th", int(t.tile_height)),
                ("cols", int(t.columns)),
                ("count", int(t.tile_count)),
                ("margin", int(t.margin)),
                ("spacing", int(t.spacing)),
                ("tiles", Value::list(tiles)),
            ];
            if let Some(art) = pixels.get(&t.image) {
                fields.push(("pixels", art.clone()));
            }
            Value::Record(Record::from_pairs(fields.into_iter().map(|(k, v)| (Rc::from(k), v))))
        })
        .collect();
    let layers = map
        .layers
        .into_iter()
        .map(|l| {
            record([
                ("name", Value::string(&l.name)),
                ("w", int(l.width)),
                ("h", int(l.height)),
                ("gids", encode_gids(&l.gids)),
                ("visible", Value::Bool(l.visible)),
                ("opacity", number(l.opacity)),
                ("collides", Value::Bool(l.collides)),
                ("ox", number(l.offset[0])),
                ("oy", number(l.offset[1])),
                ("px", number(l.parallax[0])),
                ("py", number(l.parallax[1])),
            ])
        })
        .collect();
    let objects = map
        .objects
        .into_iter()
        .map(|o| {
            let props = Record::from_pairs(o.properties.into_iter().map(|(k, v)| (Rc::from(k), Value::string(&v))));
            record([
                ("id", int(o.id)),
                ("name", Value::string(&o.name)),
                ("type", Value::string(&o.kind)),
                ("x", number(o.x)),
                ("y", number(o.y)),
                ("w", number(o.width)),
                ("h", number(o.height)),
                ("props", Value::Record(props)),
            ])
        })
        .collect();
    record([
        ("w", int(map.width)),
        ("h", int(map.height)),
        ("tw", int(map.tile_width)),
        ("th", int(map.tile_height)),
        ("tilesets", Value::list(tilesets)),
        ("layers", Value::list(layers)),
        ("objects", Value::list(objects)),
    ])
}

fn limits(map: &Tilemap) -> std::result::Result<(), String> {
    let check =
        |name: &str, n: usize, max: usize| if n > max { Err(format!("{name} is {n}, limit {max}")) } else { Ok(()) };
    check("tilewidth", map.tile_width, 1024)?;
    check("tileheight", map.tile_height, 1024)?;
    for ts in &map.tilesets {
        let owner = format!("tileset at firstgid {}:", ts.first_gid);
        let polygons = ts.tiles.values().any(|i| {
            matches!(i.collision, Collision::SlopeLeft | Collision::SlopeRight)
                || (i.collision == Collision::Custom && !i.shapes.is_empty())
        });
        if !ts.image.is_empty() || polygons {
            check(&format!("{owner} tilewidth"), ts.tile_width, 1024)?;
            check(&format!("{owner} tileheight"), ts.tile_height, 1024)?;
        }
        if !ts.image.is_empty() {
            check(&format!("{owner} margin"), ts.margin, 1024)?;
            check(&format!("{owner} spacing"), ts.spacing, 1024)?;
            check(&format!("{owner} columns"), ts.columns, 4096)?;
        }
        for (id, info) in &ts.tiles {
            if info.collision == Collision::Custom && info.shapes.len() > 8 {
                return Err(format!("{owner} tile {id} has {} collision shapes, limit 8", info.shapes.len()));
            }
        }
    }
    Ok(())
}

impl Codegen<'_> {
    fn tiled(&mut self, name: &str, source: &str, loc: Location) -> Result<Value> {
        let text;
        let trimmed = source.trim();
        let data = if trimmed.starts_with('{') {
            trimmed
        } else {
            let Some(resolve) = self.module_resolver else {
                return Err(error(
                    format!(
                        "tilemap tiled: \"{source}\" needs a file resolver; pass the map's JSON inline or compile with modules"
                    ),
                    Some(loc),
                ));
            };
            let lower = trimmed.to_lowercase();
            if !(lower.ends_with(".tmj") || lower.ends_with(".json")) {
                return Err(error("tilemap tiled: is Tiled JSON or a path to a .tmj file", Some(loc)));
            }
            text = resolve(trimmed, self.source_id).map_err(|e| error(format!("tilemap tiled: {e}"), Some(loc)))?.text;
            &text
        };
        if data.len() > loom_tiled_import::MAX_BYTES {
            return Err(error(
                format!("tilemap tiled: map is larger than {} MB", loom_tiled_import::MAX_BYTES >> 20),
                Some(loc),
            ));
        }
        let failure = |e: String| error(format!("tilemap {name}: {e}"), Some(loc));
        let map = loom_tiled_import::parse(data.as_bytes()).map_err(failure)?;
        limits(&map).map_err(failure)?;
        let mut pixels = HashMap::new();
        for tileset in &map.tilesets {
            if let Some(art) = self.pixels_for_image(&tileset.image, loc)? {
                pixels.insert(tileset.image.clone(), art);
            }
        }
        Ok(encode(map, &pixels))
    }
    pub(super) fn tilemap(&mut self, name: &str, v: &Values, order: Option<&[&str]>, at: Location) -> Result<Value> {
        let loc = Some(at);
        if let Some(tiled) = v.get("tiled") {
            let source = tiled
                .as_str()
                .filter(|_| v.len() == 1)
                .ok_or_else(|| error("tilemap tiled: takes the map alone (Tiled JSON or a .tmj path)", loc))?;
            return self.tiled(name, source, at);
        }
        let image = v
            .get("tileset")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| error("tilemap tileset: names a pixels declaration or an image", loc))?;
        let (tw, th) = size(v.get("tile"), 16, 1024)
            .ok_or_else(|| error("tilemap tile: is a size or [width, height] in pixels", loc))?;
        let art = self.pixels_for_image(image, at)?;
        let width_in_art = super::art_dimension(art.as_ref(), "w");
        let height_in_art = super::art_dimension(art.as_ref(), "h");
        let (columns, margin, spacing) = atlas_layout(v, "tilemap", width_in_art, tw, at)?;
        let mut legend = HashMap::new();
        let field = |key: &str| v.get(key).and_then(Value::as_record);
        let entries = field("legend")
            .ok_or_else(|| error("tilemap legend: maps characters to tile indexes [\"#\": 0, …]", loc))?;
        for (k, val) in entries.iter() {
            let Some(index) = val.as_int().filter(|n| (0..1 << 20).contains(n)) else {
                return Err(error(
                    "tilemap legend: maps single characters (not \".\" or space) to tile indexes 0…",
                    loc,
                ));
            };
            if crate::text::count(k) != 1 || matches!(&**k, "." | " ") {
                return Err(error(
                    "tilemap legend: maps single characters (not \".\" or space) to tile indexes 0…",
                    loc,
                ));
            }
            legend.insert(&**k, index as u32 + 1);
        }
        let mut tiles = BTreeMap::new();
        let local = |k: &str, what: &str| {
            legend
                .get(k)
                .map(|n| n - 1)
                .ok_or_else(|| error(format!("tilemap {what}: uses \"{k}\", which is not in the legend"), loc))
        };
        let empty = || TileInfo { collision: Collision::None, trigger: None, shapes: vec![] };
        if let Some(cr) = field("collision") {
            for (k, value) in cr.iter() {
                let kind = match value.as_str() {
                    Some("solid") => Collision::Solid,
                    Some("oneWay") => Collision::OneWay,
                    Some("slopeRight") => Collision::SlopeRight,
                    Some("slopeLeft") => Collision::SlopeLeft,
                    Some("none") => Collision::None,
                    _ => {
                        return Err(error(
                            "tilemap collision: kinds are .none, .oneWay, .slopeLeft, .slopeRight, .solid",
                            loc,
                        ));
                    }
                };
                tiles.entry(local(k, "collision")?).or_insert_with(empty).collision = kind;
            }
        } else if v.contains_key("collision") {
            return Err(error(
                "tilemap collision: maps legend characters to .solid, .oneWay, .slopeRight or .slopeLeft",
                loc,
            ));
        }
        if let Some(tr) = field("triggers") {
            for (k, value) in tr.iter() {
                let Some(trigger) = value.as_str().filter(|s| !s.is_empty() && crate::text::count(s) <= 64) else {
                    return Err(error("tilemap triggers: maps legend characters to sensor ids", loc));
                };
                tiles.entry(local(k, "triggers")?).or_insert_with(empty).trigger = Some(trigger.to_owned());
            }
        }
        let mut markers = HashMap::new();
        if let Some(mr) = field("markers") {
            for (k, value) in mr.iter() {
                let Some(kind) = value.as_str().filter(|_| crate::text::count(k) == 1 && !legend.contains_key(&**k))
                else {
                    return Err(error(
                        "tilemap markers: maps characters that are not in the legend to object types",
                        loc,
                    ));
                };
                markers.insert(&**k, kind);
            }
        }
        let mut sources = Vec::new();
        if let Some(layers) = field("layers") {
            for key in super::ordered(layers, order) {
                let data = layers
                    .get(key)
                    .and_then(Value::as_str)
                    .ok_or_else(|| error("tilemap layers: maps layer names to rows of characters", loc))?;
                sources.push((key, data));
            }
        } else if let Some(data) = v.get("data").and_then(Value::as_str) {
            sources.push(("main", data));
        } else {
            return Err(error("tilemap needs data: \"\"\"rows\"\"\" or layers: [\"name\": \"\"\"rows\"\"\", …]", loc));
        }
        if !(1..=16).contains(&sources.len()) {
            return Err(error("tilemap has 1…16 layers", loc));
        }
        let collides = if let Some(c) = v.get("collides") {
            let Some(names) =
                c.as_list().filter(|names| names.iter().all(|n| sources.iter().any(|(k, _)| n.as_str() == Some(*k))))
            else {
                let names = sources.iter().map(|(k, _)| format!("\"{k}\"")).collect::<Vec<_>>().join(", ");
                return Err(error(format!("tilemap collides: is a list of layer names: {names}"), loc));
            };
            Some(names)
        } else {
            None
        };
        let mut objects = Vec::new();
        let mut layers = Vec::new();
        let bad = |msg: &str| error(format!("tilemap {name}: {msg}"), loc);
        let mut width = 0;
        let mut height = 0;
        let mut total = 0;
        for (key, data) in sources {
            let mut rows: Vec<_> = data.split('\n').map(|s| s.strip_suffix('\r').unwrap_or(s)).collect();
            if rows.last().is_some_and(|s| s.trim().is_empty()) {
                rows.pop();
            }
            if rows.is_empty() {
                return Err(bad("ascii map has no rows"));
            }
            let h = rows.len();
            if h > 4096 {
                return Err(bad(&format!("ascii map has {h} rows, limit 4096")));
            }
            let mut w = 0;
            for row in &rows {
                let count = crate::text::count(row);
                if count > 4096 {
                    return Err(bad(&format!("ascii row has {count} columns, limit 4096")));
                }
                w = w.max(count);
            }
            if w == 0 {
                return Err(bad("ascii map is empty"));
            }
            if w * h > MAX_CELLS {
                return Err(bad(&format!("ascii map has {} cells, limit {MAX_CELLS}", w * h)));
            }
            total += w * h;
            if total > MAX_CELLS {
                return Err(error(format!("tilemap has more than {MAX_CELLS} cells over all layers"), loc));
            }
            let mut gids = vec![0; w * h];
            for (y, row) in rows.iter().enumerate() {
                for (x, (a, b)) in crate::text::clusters(row).into_iter().enumerate() {
                    let ch = &row[a as usize..b as usize];
                    if let Some(&kind) = markers.get(ch) {
                        if objects.len() >= 4096 {
                            return Err(error("tilemap has more than 4096 markers", loc));
                        }
                        objects.push(MapObject {
                            id: objects.len() + 1,
                            name: kind.to_owned(),
                            kind: kind.to_owned(),
                            x: (x * tw) as f32,
                            y: (y * th) as f32,
                            width: tw as f32,
                            height: th as f32,
                            properties: BTreeMap::new(),
                        });
                    } else if let Some(id) = legend.get(ch) {
                        gids[y * w + x] = *id;
                    } else if ch != "." && ch != " " {
                        return Err(bad(&format!("unknown ascii tile '{ch}' at {x},{y}")));
                    }
                }
            }
            width = width.max(w);
            height = height.max(h);
            layers.push(Layer {
                name: key.to_owned(),
                width: w,
                height: h,
                gids,
                visible: true,
                opacity: 1.0,
                collides: collides.is_none_or(|list| list.iter().any(|v| v.as_str() == Some(key))),
                offset: [0.0; 2],
                parallax: [1.0; 2],
            });
        }
        if width * height * layers.len() > MAX_CELLS {
            return Err(error(format!("tilemap has more than {MAX_CELLS} cells over all layers"), loc));
        }
        for layer in &mut layers {
            if layer.width == width && layer.height == height {
                continue;
            }
            let mut padded = vec![0; width * height];
            for (src, dst) in layer.gids.chunks_exact(layer.width).zip(padded.chunks_exact_mut(width)) {
                dst[..layer.width].copy_from_slice(src);
            }
            layer.width = width;
            layer.height = height;
            layer.gids = padded;
        }
        let highest = legend.values().copied().max().unwrap_or(1) as usize;
        let tile_count = highest.max(height_in_art.map_or(0, |h| super::grid_count(h, th, margin, spacing) * columns));
        let tileset = Tileset {
            first_gid: 1,
            image: image.to_owned(),
            image_width: width_in_art.unwrap_or(0),
            image_height: height_in_art.unwrap_or(0),
            tile_width: tw,
            tile_height: th,
            columns,
            tile_count,
            margin,
            spacing,
            tiles,
        };
        let pixels = art.map(|art| (image.to_owned(), art)).into_iter().collect();
        Ok(encode(
            Tilemap { width, height, tile_width: tw, tile_height: th, tilesets: vec![tileset], layers, objects },
            &pixels,
        ))
    }
}

#[cfg(test)]
mod tests;
