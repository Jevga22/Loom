use loom_compiler::{
    CompileError, Document, NodeKind, Options, PropKey, Resolver, Trust, Value,
    libraries::Libraries,
};
use loom_runtime::{model::SlotId, session::Session};
use loom_tools::runner::{steps::property, values::export};

pub fn compile(
    source: &str,
    trust: Trust,
    libraries: &Libraries,
    resolver: Option<Resolver<'_>>,
) -> Result<Document, CompileError> {
    loom_compiler::compile(
        source,
        &Options {
            trust,
            prelude: None,
            libraries,
            resolver,
            source_id: None,
            lints: false,
            pixels: false,
        },
    )
    .map(|compiled| compiled.document)
}

pub fn slot(page: &Session<'_>, name: &str) -> SlotId {
    let doc = page.document();
    SlotId(
        doc.slots
            .iter()
            .position(|s| doc.constants.string(s.name) == Some(name))
            .expect(name) as u32,
    )
}

pub fn state(page: &Session<'_>, name: &str) -> Value {
    export(page.values(), page.state()[slot(page, name).0 as usize]).unwrap()
}

pub fn text(page: &Session<'_>, index: usize) -> String {
    assert_eq!(page.instances()[index].kind, NodeKind::Text as u8);
    let value = property(page, index, PropKey::Text).unwrap().value;
    page.values().text(value).unwrap()
}
