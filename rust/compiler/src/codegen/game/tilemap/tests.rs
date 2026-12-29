use super::*;

#[test]
fn encode_preserves_object_properties_tile_order_shapes_and_cells() {
    let mut tiles = BTreeMap::new();
    tiles.insert(
        9,
        TileInfo {
            collision: Collision::Solid,
            shapes: vec![],
            trigger: Some("exit".into()),
        },
    );
    let triangle = vec![[0., 0.], [1., 0.], [1., 1.]];
    tiles.insert(
        2,
        TileInfo {
            collision: Collision::OneWay,
            shapes: vec![triangle],
            trigger: None,
        },
    );
    tiles.insert(
        5,
        TileInfo {
            collision: Collision::None,
            shapes: vec![],
            trigger: Some("coin".into()),
        },
    );
    let tileset = Tileset {
        first_gid: 1,
        image: "sheet.png".into(),
        image_width: 64,
        image_height: 64,
        tile_width: 16,
        tile_height: 16,
        columns: 4,
        tile_count: 16,
        margin: 0,
        spacing: 0,
        tiles,
    };
    let layer = Layer {
        name: "ground".into(),
        width: 2,
        height: 2,
        gids: vec![1, 2, 0, 5],
        visible: true,
        opacity: 0.75,
        collides: true,
        offset: [1., 2.],
        parallax: [1., 1.],
    };
    let object = MapObject {
        id: 3,
        name: "spawn".into(),
        kind: "player".into(),
        x: 10.,
        y: 20.,
        width: 16.,
        height: 16.,
        properties: BTreeMap::from([("role".into(), "hero".into())]),
    };
    let map = Tilemap {
        width: 2,
        height: 2,
        tile_width: 16,
        tile_height: 16,
        tilesets: vec![tileset],
        layers: vec![layer],
        objects: vec![object],
    };
    let value = encode(map, &HashMap::new());
    let root = value.as_record().unwrap();
    for (name, want) in [("w", 2), ("h", 2), ("tw", 16), ("th", 16)] {
        assert_eq!(root.get(name).unwrap().as_int(), Some(want));
    }
    let only = |key: &str| {
        let all = root.get(key).unwrap().as_list().unwrap();
        assert_eq!(all.len(), 1);
        all[0].as_record().unwrap()
    };
    let tiles = only("tilesets").get("tiles").unwrap().as_list().unwrap();
    let rows: Vec<_> = tiles.iter().map(|v| v.as_list().unwrap()).collect();
    assert_eq!(
        rows.iter()
            .map(|r| r[0].as_int().unwrap())
            .collect::<Vec<_>>(),
        [2, 5, 9]
    );
    assert_eq!(rows[2][2].as_str(), Some("exit"));
    let shapes = rows[0][3].as_list().unwrap();
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0].as_list().unwrap().len(), 6);
    let gids = only("layers").get("gids").unwrap().as_str().unwrap();
    assert_eq!(
        gids,
        crate::standard::base64_encode(&[1, 1, 1, 2, 1, 0, 1, 5])
    );
    let props = only("objects").get("props").unwrap().as_record().unwrap();
    assert_eq!(props.get("role").unwrap().as_str(), Some("hero"));
}
