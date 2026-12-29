#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{
    Compiled, NodeKind, Options, PropKey, PropValue, SourceMap, Trust, Value, compile_with_source_map,
};
use std::collections::HashSet;

fn inspect(source: &str) -> (Compiled, SourceMap) {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile_with_source_map(source, &options, None, false).unwrap()
}

#[test]
fn every_card_node_is_reachable_from_the_root() {
    let source = r#"state open = false
component Card(title, icon = null, plain = false) {
  if icon != null { HStack { Image(icon) Text(title) } } else if plain { Text(title) } else { VStack { Text(title) Rect().frame(height: 1) } }
}
VStack {
  Card("a")
  Card("b", icon: "star")
  Card("c", plain: true)
  if open { Card("d") } else { if false { Text("e") } else { Card("f", plain: true) } }
  for item in ["g", "h"] { Card(item) }
}"#;
    let document = inspect(source).0.document;
    let mut found = HashSet::from([document.root]);
    let mut pending = vec![document.root];
    while let Some(index) = pending.pop() {
        for &child in &document.nodes[index as usize].children {
            if found.insert(child) {
                pending.push(child);
            }
        }
    }
    assert_eq!(found.len(), document.nodes.len());
}

#[test]
fn source_sites_and_component_calls_follow_renumbered_nodes() {
    let source = r#"component Title(text) { Text(text) }
VStack {
  if false { HStack { Text("hidden") Title("hidden too") } }
  Title("shown")
  Rect().frame(height: 1)
}"#;
    let (page, map) = inspect(source);
    let symbols = page.symbols.unwrap();
    let nodes = &page.document.nodes;
    assert_eq!(nodes.len(), 3);
    let index = |kind| nodes.iter().position(|node| node.kind == kind).unwrap() as i32;
    let text = index(NodeKind::Text);
    let rect = index(NodeKind::Rect);
    assert_eq!(symbols.node_sites[&text].line, 1);
    let title = &symbols.calls[symbols.node_calls[&text] as usize];
    assert_eq!(title.site.line, 4);
    assert_eq!(title.parent, None);
    assert_eq!(symbols.node_sites[&rect].line, 5);
    assert!(!symbols.node_calls.contains_key(&rect));
    assert_eq!(symbols.node_sites.keys().copied().collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(map.keys().copied().collect::<Vec<_>>(), [0, 1, 2]);
    let span = &map[&rect];
    assert!(source[span.start as usize..span.end as usize].starts_with("Rect()"));
}

#[test]
fn the_shader_layer_points_to_the_visible_stack_and_its_source_site() {
    let source = r#"HStack {
  if false { VStack { Text("hidden") }.id("amount") }
  VStack { Text("1") }.id("amount")
  Media("diamond").snapshotSource(["amount"], padding: 2).frame(width: 40, height: 40)
}"#;
    let (page, _) = inspect(source);
    let layers = page.document.meta.get("shaderTextureLayers").unwrap().as_list().unwrap();
    assert_eq!(layers.len(), 1);
    let index = i32::try_from(layers[0].as_int().unwrap()).unwrap();
    let layer = &page.document.nodes[index as usize];
    assert_eq!(layer.kind, NodeKind::Vstack);
    assert_eq!(layer.prop(PropKey::Id), Some(&PropValue::Constant(Value::string("amount"))));
    assert_eq!(page.symbols.unwrap().node_sites[&index].line, 3);
}

#[test]
fn a_hidden_view_still_enables_pixel_snapping() {
    let source = r#"VStack { if false { Text("a").pixelSnap() } Text("b") }"#;
    let document = inspect(source).0.document;
    assert_eq!(document.meta.get("pixelSnap"), Some(&Value::Bool(true)));
    assert_eq!(document.nodes.len(), 2);
}
