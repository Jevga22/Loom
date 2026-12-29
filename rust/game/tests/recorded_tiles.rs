use loom_game::{
    CodeTable, Colliders, Collision, FLIP_HORIZONTAL, TileInfo, TileLayer, TileRect, Tilemap, Tileset, ascii,
    decode_gids, encode_gids,
};
use std::collections::BTreeMap;

thread_local!(static SAID: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) });

macro_rules! say {
    ($($part:tt)*) => {
        SAID.with_borrow_mut(|said| {
            said.push_str(&format!($($part)*));
            said.push('\n');
        })
    };
}

const EXTREMES: [i64; 17] = [
    0,
    -1,
    1,
    2,
    63,
    64,
    65,
    4095,
    4096,
    4097,
    1 << 20,
    (1 << 20) + 1,
    i32::MAX as i64,
    i32::MIN as i64,
    i64::MAX,
    i64::MIN,
    i64::MAX / 2,
];

const FLOATS: [f32; 8] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30, 1e-30, 1e7, -0.0];

const COLLISIONS: [Collision; 6] = [
    Collision::None,
    Collision::Solid,
    Collision::OneWay,
    Collision::SlopeRight,
    Collision::SlopeLeft,
    Collision::Custom,
];

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn extreme(&mut self) -> i64 {
        if self.below(10) < 7 { self.below(221) as i64 - 20 } else { EXTREMES[self.below(EXTREMES.len())] }
    }

    fn size(&mut self) -> i64 {
        if self.below(100) < 97 { 1 + self.below(40) as i64 } else { EXTREMES[self.below(EXTREMES.len())] }
    }

    fn number(&mut self) -> f32 {
        if self.below(20) < 19 { self.below(33) as f32 / 16.0 - 0.5 } else { FLOATS[self.below(FLOATS.len())] }
    }

    fn gid(&mut self) -> u32 {
        match self.below(6) {
            0 => 0,
            1 => self.below(1 << 32) as u32,
            2 => (1 + self.below(40)) as u32 | (self.below(16) as u32) << 28,
            _ => (1 + self.below(40)) as u32,
        }
    }
}

struct Hash {
    value: u64,
    nans: usize,
}

impl Hash {
    fn new() -> Self {
        Self { value: 0xCBF2_9CE4_8422_2325, nans: 0 }
    }

    fn add(&mut self, word: u64) {
        self.value = (self.value ^ word).wrapping_mul(0x100_0000_01B3);
    }

    fn text(&mut self, text: &str) {
        text.bytes().for_each(|byte| self.add(byte.into()));
    }

    fn rect(&mut self, rect: &TileRect) {
        [rect.x, rect.y, rect.width, rect.height].iter().for_each(|&side| self.add(side as u64));
    }

    fn number(&mut self, number: f32) {
        self.nans += usize::from(number.is_nan());
        self.add(if number.is_nan() { 1 } else { number.to_bits().into() });
    }
}

fn odd(random: &mut Random) -> Tilemap {
    let (width, height) = (random.size(), random.size());
    let count = if random.below(50) == 0 { 33 } else { 1 + random.below(3) };
    let mut tilesets = Vec::new();
    for _ in 0..count {
        let mut tiles = BTreeMap::new();
        for _ in 0..4 + random.below(16) {
            let mut shapes = Vec::new();
            for _ in 0..random.below(3) {
                shapes.push((0..random.below(11)).map(|_| [random.number(), random.number()]).collect());
            }
            let local = if random.below(40) == 0 { random.gid() } else { random.below(41) as u32 };
            let collision = COLLISIONS[random.below(6)];
            let trigger =
                (random.below(3) == 0).then(|| ["", "a", "\u{E9}", "e\u{301}", "door"][random.below(5)].to_string());
            tiles.insert(local, TileInfo { collision, shapes, trigger });
        }
        let first_gid = if random.below(5) == 0 { random.gid() } else { 1 + random.below(20) as u32 };
        tilesets.push(Tileset {
            first_gid,
            tile_width: random.extreme(),
            tile_height: random.extreme(),
            columns: random.extreme(),
            tile_count: if random.below(4) == 0 { random.extreme() } else { random.below(60) as i64 },
            margin: random.extreme(),
            spacing: random.extreme(),
            tiles,
            ..Tileset::default()
        });
    }
    let count = if random.below(50) == 0 { 17 } else { 1 + random.below(3) };
    let mut layers = Vec::new();
    for _ in 0..count {
        let wide = if random.below(10) < 7 { width } else { random.size() };
        let high = if random.below(10) < 7 { height } else { random.size() };
        let fits = (1..=65).contains(&wide) && (1..=65).contains(&high);
        let mut count = if fits { (wide * high) as usize } else { random.below(17) };
        if random.below(8) == 0 {
            count = (count + random.below(7)).saturating_sub(3);
        }
        let same = random.below(3) == 0;
        let mut gid = random.gid();
        let mut gids = Vec::new();
        for _ in 0..count {
            if !same || random.below(6) == 0 {
                gid = random.gid();
            }
            gids.push(gid);
        }
        let collides = random.below(10) < 8;
        layers.push(TileLayer { width: wide, height: high, gids, collides, ..TileLayer::default() });
    }
    let (tile_width, tile_height) = (random.extreme(), random.extreme());
    Tilemap { width, height, tile_width, tile_height, tilesets, layers, objects: Vec::new() }
}

fn tile(collision: Collision, trigger: &str) -> TileInfo {
    let trigger = (!trigger.is_empty()).then(|| trigger.to_string());
    TileInfo { collision, trigger, ..TileInfo::default() }
}

fn level([width, height]: [usize; 2], count: usize, random: &mut Random, first: u32) -> Tilemap {
    let corner = vec![[0.0, 0.5], [0.5, 0.25], [1.0, 0.5], [1.0, 1.0], [0.0, 1.0]];
    let tiles = BTreeMap::from([
        (0, tile(Collision::Solid, "")),
        (1, tile(Collision::OneWay, "")),
        (2, tile(Collision::SlopeRight, "")),
        (3, tile(Collision::SlopeLeft, "")),
        (4, TileInfo { shapes: vec![corner], ..tile(Collision::Custom, "") }),
        (5, tile(Collision::None, "water")),
        (6, tile(Collision::OneWay, "ladder")),
        (200, tile(Collision::Solid, "")),
    ]);
    let tileset = Tileset {
        first_gid: first,
        tile_width: 16,
        tile_height: 16,
        columns: 16,
        tile_count: 256,
        tiles,
        ..Tileset::default()
    };
    let mut layers = Vec::new();
    for layer in 0..count {
        let mut gids = vec![0; width * height];
        let mut ground = height / 2;
        for x in 0..width {
            let turn = random.below(8);
            let before = ground;
            if turn == 0 {
                ground = ground.saturating_sub(1).max(1);
            }
            if turn == 1 {
                ground = (ground + 1).min(height - 1);
            }
            for y in ground..height {
                gids[y * width + x] = first + if random.below(9) == 0 { 200 } else { 0 };
            }
            if ground < before {
                gids[ground * width + x] = first + 2;
            }
            if ground > before && before < height {
                gids[before * width + x] = if random.below(2) == 0 { first + 3 } else { (first + 2) | FLIP_HORIZONTAL };
            }
        }
        for _ in 0..width * height / 300 {
            let (x, y, tile) = (random.below(width), random.below(height), random.below(8));
            let (wide, high) = (1 + random.below(12), 1 + random.below(4));
            for row in y..height.min(y + if tile == 1 { 1 } else { high }) {
                gids[row * width..][x..width.min(x + wide)].fill(if tile == 7 { 0 } else { first + tile as u32 });
            }
        }
        let (width, height) = (width as i64, height as i64);
        layers.push(TileLayer { width, height, gids, collides: layer != 1, ..TileLayer::default() });
    }
    let (width, height) = (width as i64, height as i64);
    Tilemap { width, height, tile_width: 16, tile_height: 16, tilesets: vec![tileset], layers, objects: Vec::new() }
}

fn write(name: &str, found: &Colliders) {
    let mut hash = Hash::new();
    found.solids.iter().chain(&found.one_ways).for_each(|rect| hash.rect(rect));
    for polygon in found.polygons.iter() {
        hash.add(polygon.len() as u64);
        polygon.iter().flatten().for_each(|&number| hash.number(number));
    }
    for trigger in &found.triggers {
        hash.text(&trigger.name);
        hash.rect(&trigger.rect);
    }
    let Colliders { solids, one_ways, polygons, triggers, tile_count } = found;
    let (solids, one_ways, polygons, triggers) = (solids.len(), one_ways.len(), polygons.len(), triggers.len());
    say!("{name} {solids} {one_ways} {polygons} {triggers} {tile_count} {} {}", hash.nans, hash.value);
}

fn gids(gids: Option<&[u32]>) -> String {
    let Some(gids) = gids else { return "none".into() };
    let mut hash = Hash::new();
    gids.iter().for_each(|&gid| hash.add(gid.into()));
    format!("{} {}", gids.len(), hash.value)
}

fn questions(map: &mut Tilemap, random: &mut Random) {
    let mut hash = Hash::new();
    for _ in 0..12 {
        let mut place = || if random.below(3) == 0 { random.extreme() } else { random.below(26) as i64 };
        let (x, y) = (place(), place());
        let (layer, gid) = (random.below(5), random.gid());
        hash.add(map.collision(x, y) as u64);
        hash.add(map.cell_blocks_path(x, y).into());
        if let Some(layer) = map.layers.get(layer) {
            hash.add(layer.gid(x, y).into());
        }
        let found = map.tileset(gid);
        hash.add(found.map_or(u64::MAX, |found| found.0 as u64));
        hash.add(found.map_or(0, |found| found.1.into()));
        hash.add(map.info(gid).map_or(9, |info| info.collision as u64));
        if let Some(tileset) = map.tilesets.first() {
            let frame = tileset.source_rect(random.gid());
            [frame.x, frame.y, frame.width, frame.height].iter().for_each(|&side| hash.add(side as u64));
        }
        map.set_gid(layer, x, y, gid);
    }
    say!("ask {}", hash.value);
}

fn base64(bytes: &[u8]) -> String {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let bits = group.iter().fold(0, |bits, &byte| bits << 8 | usize::from(byte)) << (8 * (3 - group.len()));
        for place in 0..4 {
            text.push(if place > group.len() { '=' } else { letters[bits >> (18 - 6 * place) & 63].into() });
        }
    }
    text
}

fn characters(row: &str) -> Vec<&str> {
    let mut ends = Vec::new();
    let mut previous = ' ';
    for (start, character) in row.char_indices() {
        if start > 0 && !matches!(character, '\u{1F3FD}' | '\u{301}') && (previous, character) != ('\r', '\n') {
            ends.push(start);
        }
        previous = character;
    }
    ends.push(row.len());
    let mut start = 0;
    let slice = |end| &row[std::mem::replace(&mut start, end)..end];
    ends.into_iter().map(slice).filter(|character| !character.is_empty()).collect()
}

fn texts(random: &mut Random) {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/=\n -_";
    let mut list = Vec::new();
    for _ in 0..random.below(40) {
        let gid = random.gid();
        list.resize(list.len() + if gid.is_multiple_of(5) { 201 } else { 1 }, gid);
    }
    let mut text = encode_gids(&list);
    say!("encode {text}");
    let mut count = list.len();
    match random.below(12) {
        0 => count = random.below(300),
        1 => text = (0..random.below(40)).map(|_| char::from(letters[random.below(letters.len())])).collect(),
        2 | 3 => {
            let mut bytes = text.into_bytes();
            for _ in 0..random.below(3) + 1 {
                if !bytes.is_empty() {
                    let place = random.below(bytes.len());
                    bytes[place] = letters[random.below(letters.len())];
                }
            }
            text = String::from_utf8(bytes).unwrap();
        }
        4 => {
            let length = random.below(30);
            let mut byte = || if random.below(3) == 0 { random.below(256) as u8 } else { random.below(4) as u8 };
            text = base64(&(0..length).map(|_| byte()).collect::<Vec<u8>>());
        }
        _ => {}
    }
    say!("decode {}", gids(decode_gids(&text, count).as_deref()));
    let kinds = ["#", "=", ".", " ", "#", "=", ".", "x", "é", "ж", "👍🏽", "\r\n", "?", "\r", "e\u{301}"];
    let used = [4, 7, 8, 8, 15][random.below(5)];
    let mut rows = Vec::new();
    for _ in 0..random.below(9) {
        let most = if random.below(90) == 0 { 5000 } else { 12 };
        rows.push((0..random.below(most)).map(|_| kinds[random.below(used)]).collect::<String>());
    }
    let mut legend = Vec::new();
    for character in &kinds[..kinds.len() - random.below(3)] {
        if random.below(10) < 9 {
            legend.push((*character, random.gid()));
        }
    }
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    match ascii(&rows, &legend, characters) {
        Ok(found) => say!("ascii {} {} {}", found.width, found.height, gids(Some(&found.gids))),
        Err(message) => {
            let mut hash = Hash::new();
            hash.text(&message);
            say!("ascii refused {}", hash.value);
        }
    }
}

fn answers(count: usize, seed: u64) {
    let mut random = Random(seed);
    for index in 0..count {
        let mut map = if index % 50 == 7 {
            let sides = [[1, 1], [64, 64], [65, 33], [128, 20], [300, 200], [1, 4096], [4096, 256], [200, 63]];
            let sides = sides[random.below(8)];
            let first = [1, 1, 5000, 200_000_000][random.below(4)];
            let layers = 1 + random.below(3);
            level(sides, layers, &mut random, first)
        } else {
            odd(&mut random)
        };
        say!("map {} {} {} {}", map.width, map.height, map.layers.len(), map.tilesets.len());
        write("whole", &map.colliders());
        let table = CodeTable::new(&map, 256);
        for _ in 0..3 {
            let wild = random.below(5) == 0;
            let [wide, high] = [map.width, map.height].map(|side| side.clamp(1, 4096) as usize);
            let side = |most| if wild { random.extreme() } else { random.below(most) as i64 - 3 };
            let [x, y, width, height] = [wide, high, wide + 9, high + 9].map(side);
            write("area", &map.colliders_in(TileRect { x, y, width, height }, None));
            let (x, y) = (random.below(wide) as i64 & !15, random.below(high) as i64 & !15);
            write("chunk", &map.colliders_in(TileRect { x, y, width: 16, height: 16 }, Some(&table)));
            questions(&mut map, &mut random);
        }
        say!("blocked {}", gids(Some(&map.blocked_grid().into_iter().map(u32::from).collect::<Vec<u32>>())));
        texts(&mut random);
    }
}

#[test]
fn tile_maps_answer_as_swift_did() {
    answers(300, 1);
    let said = SAID.take();
    let recorded = include_str!("recorded/tiles.txt");
    for (number, (swift, rust)) in recorded.lines().zip(said.lines()).enumerate() {
        let swift = if swift.ends_with(" loose") { "decode none" } else { swift };
        assert_eq!(rust, swift, "line {}", number + 1);
    }
    assert_eq!(said.lines().count(), recorded.lines().count());
}
