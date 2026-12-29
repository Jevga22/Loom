#![forbid(unsafe_code)]

use loom_compiler::{Compiled, CompileError, Options, PropKey, Trust, compile, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    binary::DecodeProfile,
    document::decode,
    layout::{box_model::Size, engine::TextAnswer, page::{TextHost, TextItem}, tree::Kind},
    page::{Page, Surface},
    model::{Trust as RuntimeTrust, Value},
    session::{Event, Input, Session},
};

fn compiled(source: &str) -> Result<Compiled, CompileError> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        libraries: &libraries,
        prelude: None,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options)
}

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size { width: item.text.len() as f64 * 8., height: 16. }, reusable: true }
    }
    fn image(&mut self, _: &str) -> Size { Size::default() }
}

fn text(source: &str) -> String {
    let bytes = compiled(source).unwrap().document.encoded().unwrap();
    let surface = Surface { viewport: Size { width: 400., height: 300. }, ..Surface::default() };
    let page = Page::open_bytes(&bytes, RuntimeTrust::Untrusted, &[], &[], surface, &mut Host).unwrap();
    let session = page.session();
    let values = session.values();
    session.instances().iter().filter_map(|instance| {
        if instance.kind != Kind::Text as u8 { return None; }
        let props = instance.properties.slice(session.properties()).unwrap();
        let id = props.iter().find(|prop| prop.key == PropKey::Id as u16)?;
        let Value::String(id) = id.value else { return None; };
        if values.string(id).unwrap() != "t" { return None; }
        let prop = props.iter().find(|prop| prop.key == PropKey::Text as u16).unwrap();
        let Value::String(id) = prop.value else { panic!("expected text property: {:?}", prop.value); };
        Some(values.string(id).unwrap().to_owned())
    }).last().unwrap_or_else(|| "?".into())
}

#[test]
fn a_local_named_on_is_an_ordinary_boolean() {
    let states = "state a = 1\nstate b = [5]\nstate none = []\n";
    for (source, expected) in [
        ("component C() {\n let on = a != nil && b[0] > -900\n Text(on ? \"yes\" : \"no\").id(\"t\")\n}\nC()", "yes"),
        ("component C() {\n let on = a != nil && none[0] > -900\n Text(\"\\(on)\").id(\"t\")\n}\nC()", "false"),
        ("component C(items) {\n VStack { for p in items key p {\n let on = p > 2\n Text(on ? \"big\" : \"small\").id(\"t\")\n } }\n}\nC(items: [1, 5])", "big"),
        ("component C() {\n Scene3D(background: \"#000\") {\n let on = a != nil && b[0] > -900\n Mesh(.box).visible(on)\n Panel3D { Text(\"\\(on)\").id(\"t\") }\n }.frame(height: 50)\n}\nC()", "true"),
        ("func f(a, b) {\n let on = a != nil && b[0] > -900\n return on\n}\nText(\"\\(f(a, b))\").id(\"t\")", "true"),
    ] {
        assert_eq!(text(&format!("{states}{source}")), expected, "{source}");
    }
    assert!(compiled(&format!("{states}let on = a != nil\nText(\"x\")")).is_err());
}

#[test]
fn loop_keeps_conditionally_assigned_locals() {
    let source = r#"state items = map(range(40), i => ["id": i, "pinned": i == 30, "title": "t"])
state out = []
on run(target) { var hit = -1; var name = nil; for m, i in items { if m.id == target { hit = i }; if m.pinned { name = m.title } }; out = [hit, name] }
VStack { Text("loops") }"#;
    let bytes = compiled(source).unwrap().document.encoded().unwrap();
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), RuntimeTrust::App).unwrap();
    assert!(session.has_handler("run"));
    session.step(&[Event::Handler("run", &[Input::Int(20)])]).unwrap();
    let Value::List(range) = session.state()[1] else { panic!("expected out list"); };
    assert_eq!(session.values().list(range).unwrap().first(), Some(&Value::Int(20)));
}
