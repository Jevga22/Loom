use super::*;
use crate::{
    binary::Constants,
    session::Input::{self, Bool, Double, Int, List, Record, Text},
    values::{Arena, Values},
};

fn art(input: Input<'_>) -> GameArt {
    let constants = Constants::default();
    let mut arena = Arena::default();
    let record = Record(&[("kind", Text("tilemap")), ("map", input)])
        .value(&constants, &mut arena)
        .unwrap();
    GameArt::read(&Fields {
        record,
        values: Values {
            constants: &constants,
            arena: &arena,
        },
    })
    .unwrap()
}

#[test]
fn a_compiled_map_retains_objects_shapes_and_runs() {
    let triangle = [Int(0), Int(0), Int(1), Int(0), Int(1), Int(1)];
    let game = art(Record(&[
        ("w", Int(2)),
        ("h", Int(2)),
        ("tw", Int(16)),
        ("th", Int(16)),
        (
            "tilesets",
            List(&[Record(&[
                ("first", Int(1)),
                ("image", Text("sheet.png")),
                ("iw", Int(64)),
                ("ih", Int(64)),
                ("tw", Int(16)),
                ("th", Int(16)),
                ("cols", Int(4)),
                ("count", Int(16)),
                ("margin", Int(0)),
                ("spacing", Int(0)),
                (
                    "tiles",
                    List(&[
                        List(&[Int(2), Int(2), Text(""), List(&[List(&triangle)])]),
                        List(&[Int(5), Int(0), Text("coin"), List(&[])]),
                        List(&[Int(9), Int(1), Text("exit"), List(&[])]),
                    ]),
                ),
            ])]),
        ),
        (
            "layers",
            List(&[Record(&[
                ("name", Text("ground")),
                ("w", Int(2)),
                ("h", Int(2)),
                ("gids", Text("AQEBAgEAAQU=")),
                ("visible", Bool(true)),
                ("opacity", Double(0.75)),
                ("collides", Bool(true)),
            ])]),
        ),
        (
            "objects",
            List(&[Record(&[
                ("id", Int(3)),
                ("name", Text("spawn")),
                ("type", Text("player")),
                ("x", Int(10)),
                ("y", Int(20)),
                ("w", Int(16)),
                ("h", Int(16)),
                ("props", Record(&[("role", Text("hero"))])),
            ])]),
        ),
    ]));
    let map = game.map;
    assert_eq!(
        (map.width, map.height, map.tilesets.len(), map.layers.len()),
        (2, 2, 1, 1)
    );
    let tiles = &map.tilesets[0].tiles;
    assert_eq!(tiles.keys().copied().collect::<Vec<_>>(), [2, 5, 9]);
    assert_eq!(tiles[&9].trigger.as_deref(), Some("exit"));
    assert_eq!(tiles[&2].shapes, vec![vec![[0., 0.], [1., 0.], [1., 1.]]]);
    assert_eq!(map.layers[0].gids, [1, 2, 0, 5]);
    assert_eq!(map.objects[0].properties["role"], "hero");
}

#[test]
fn eight_custom_shapes_at_the_tile_size_limit_are_colliders() {
    let square = [
        Int(0),
        Int(0),
        Double(1. / 128.),
        Int(0),
        Double(1. / 128.),
        Double(1. / 128.),
        Int(0),
        Double(1. / 128.),
    ];
    let polygons: Vec<_> = (0..8).map(|_| List(&square)).collect();
    let game = art(Record(&[
        ("w", Int(1)),
        ("h", Int(1)),
        ("tw", Int(1024)),
        ("th", Int(1024)),
        (
            "tilesets",
            List(&[Record(&[
                ("first", Int(5)),
                ("image", Text("tiles.png")),
                ("iw", Int(0)),
                ("ih", Int(0)),
                ("tw", Int(1024)),
                ("th", Int(1024)),
                ("cols", Int(4096)),
                ("count", Int(1)),
                ("margin", Int(1024)),
                ("spacing", Int(1024)),
                (
                    "tiles",
                    List(&[List(&[Int(0), Int(5), Text(""), List(&polygons)])]),
                ),
            ])]),
        ),
        (
            "layers",
            List(&[Record(&[
                ("name", Text("ground")),
                ("w", Int(1)),
                ("h", Int(1)),
                ("gids", Text("AQU=")),
                ("visible", Bool(true)),
                ("opacity", Double(1.)),
                ("collides", Bool(true)),
            ])]),
        ),
        ("objects", List(&[])),
    ]));
    assert_eq!(game.map.colliders().polygons.len(), 8);
}
