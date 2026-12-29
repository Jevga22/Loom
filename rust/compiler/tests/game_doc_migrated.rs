#![forbid(unsafe_code)]

use loom_compiler::{Compiled, CompileError, Options, PropKey, PropValue, Record, Trust, Value, compile, libraries::Libraries};
use loom_game::decode_gids;

fn compiled(source: &str) -> Result<Compiled, CompileError> {
    let libraries = Libraries::standard();
    let options = Options { trust: Trust::App, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: true, pixels: false };
    compile(source, &options)
}

fn game_props(doc: &Compiled) -> Vec<&Record> {
    doc.document.nodes.iter().flat_map(|node| &node.props).filter(|p| p.key == PropKey::Game).map(|p| {
        let PropValue::Constant(Value::Record(game)) = &p.value else { panic!("expected constant game property") };
        game
    }).collect()
}

fn get_record<'a>(record: &'a Record, key: &str) -> &'a Record {
    record.get(key).unwrap().as_record().unwrap()
}

fn get_list<'a>(record: &'a Record, key: &str) -> &'a [Value] {
    record.get(key).unwrap().as_list().unwrap()
}

fn integer(record: &Record, key: &str) -> i64 {
    record.get(key).unwrap().as_int().unwrap()
}

fn coordinate(record: &Record, key: &str) -> f64 {
    record.get(key).unwrap().as_double().unwrap()
}

fn gids(layer: &Record) -> Vec<u32> {
    let count = usize::try_from(integer(layer, "w") * integer(layer, "h")).unwrap();
    decode_gids(layer.get("gids").unwrap().as_str().unwrap(), count).unwrap()
}

#[test]
fn tilemap_rows_preserve_blank_lines_and_markers_with_crlf() {
    let source = r##"tilemap level(tileset: "tiles.png", tile: [8, 8], columns: 1, legend: ["#": 0], markers: ["P": "player"], data: """
#.

.P
""")
Tilemap("level")"##;
    for ending in ["\n", "\r\n"] {
        let doc = compiled(&source.replace('\n', ending)).unwrap();
        let game = game_props(&doc);
        let map = get_record(game[0], "map");
        assert_eq!([integer(map, "w"), integer(map, "h")], [2, 3]);
        assert_eq!(gids(get_list(map, "layers")[0].as_record().unwrap()), [1, 0, 0, 0, 0, 0]);
        let object = get_list(map, "objects")[0].as_record().unwrap();
        assert_eq!([coordinate(object, "x"), coordinate(object, "y")], [8., 16.]);
    }
}

#[test]
fn tilemap_layers_keep_blank_edge_rows() {
    let source = r##"tilemap level(tileset: "tiles.png", tile: [8, 8], columns: 1, legend: ["#": 0], markers: ["P": "player"], layers: ["back": """
##
##
##
""", "front": """

P#

"""])
Tilemap("level")"##;
    let doc = compiled(source).unwrap();
    let game = game_props(&doc);
    let map = get_record(game[0], "map");
    assert_eq!([integer(map, "w"), integer(map, "h")], [2, 3]);
    let front = get_list(map, "layers").iter().map(|value| value.as_record().unwrap())
        .find(|layer| layer.get("name").unwrap().as_str() == Some("front")).unwrap();
    assert_eq!(gids(front), [0, 0, 0, 1, 0, 0]);
    let objects = get_list(map, "objects");
    assert_eq!(objects.len(), 1);
    let object = objects[0].as_record().unwrap();
    assert_eq!([coordinate(object, "x"), coordinate(object, "y")], [0., 8.]);
}

#[test]
fn tilemap_drops_indented_closing_line() {
    for (last, height) in [("", 3), ("  ", 3), ("\n  ", 4)] {
        let source = format!("tilemap level(tileset: \"tiles.png\", tile: 8, columns: 1, legend: [\"#\": 0], data: \"\"\"\n  \n##\n  \n{last}\"\"\")\nTilemap(\"level\")");
        let doc = compiled(&source).unwrap();
        let game = game_props(&doc);
        let map = get_record(game[0], "map");
        assert_eq!(integer(map, "h"), height, "closing line {last:?}");
        let layer = get_list(map, "layers")[0].as_record().unwrap();
        assert_eq!(&gids(layer)[..4], [0, 0, 1, 1]);
    }
}

#[test]
fn game_codegen_atlas_span_and_unknown_arguments() {
    let valid = r##"pixels heroArt(
    palette: ["x": "#ff0000"],
    size: [14, 10],
    data: """
    xxxxxxxxxxxxxx
    xxxxxxxxxxxxxx
    xxxxxxxxxxxxxx
    xxxxxxxxxxxxxx
    xxxxxxxxxxxxxx
    xxxxxxxxxxxxxx
    xxxxxxxxxxxxxx
    xxxxxxxxxxxxxx
    xxxxxxxxxxxxxx
    xxxxxxxxxxxxxx
    """
)
spritesheet hero(
    image: "heroArt",
    frame: [4, 4],
    margin: 1,
    spacing: 2,
    clips: ["idle": ["frames": [0], "fps": 8]]
)
tilemap level(
    tileset: "heroArt",
    tile: [4, 2],
    margin: 1,
    spacing: 2,
    legend: ["#": 0],
    data: """
    ##
    """
)
VStack {
    Sprite("hero", clip: "idle")
    Tilemap("level")
}"##;
    let doc = compiled(valid).unwrap();
    let props = game_props(&doc);
    assert_eq!(props.len(), 2);
    assert_eq!(integer(get_record(props[0], "sheet"), "cols"), 2);
    let map = get_record(props[1], "map");
    let tileset = get_list(map, "tilesets")[0].as_record().unwrap();
    assert_eq!([integer(tileset, "cols"), integer(tileset, "count")], [2, 4]);
    for (bad, expected) in [
        (r#"Physics(camera: .follow("hero", bogus: 1)) {
    Text("a")
}"#, "unknown camera argument bogus"),
        (r#"spritesheet hero(
    image: "atlas.png",
    frame: 8,
    columns: 2,
    clips: ["idle": ["frames": [0], "bogus": 1]]
)
VStack { Sprite("hero") }"#, "unknown clip argument bogus"),
        (r##"tilemap level(
    tileset: "atlas.png",
    columns: 2,
    legend: ["#": 0],
    bogus: 1,
    data: "#"
)
VStack { Tilemap("level") }"##, "unknown tilemap argument bogus"),
    ] {
        let error = compiled(bad).err().unwrap().to_string();
        assert!(error.contains(expected), "{error}");
    }
}
