use loom_compiler::{
    CompileError, Compiled, ModuleSource, Options, Prelude, Resolver, Trust, compile_with_source_map,
    libraries::Libraries,
};

pub const INSETS: &str = r#"let pageInset = 20
let doubleInset = pageInset * 2
component Inset() { VStack(spacing: 0) { content }.padding(h: pageInset) }"#;

pub const BADGE: &str = r#"let unit = 4
func double(x) = x * 2
func badgeModel(count) {
    let shown = count > 99 ? "99+" : "\(count)"
    return ["text": shown, "width": double(unit) + count(shown) * unit]
}
component Badge(count) {
    let m = badgeModel(count)
    Text(m.text).frame(width: m.width)
}"#;

pub const INLINE: &str = r#"component Badge(count) {
    let shown = count > 99 ? "99+" : "\(count)"
    let m = ["text": shown, "width": 8 + count(shown) * 4]
    Text(m.text).frame(width: m.width)
}"#;

pub const CHAT: &str = r#"component ChatBubble(text) { Card(title: text).id("bubble") }"#;
pub const STARS: &str = r#"let starInk = "accent"
component StarBadge(count) { Text("\(count)").color(starInk) }"#;

pub fn bundle(chat: &str, stars: &str) -> String {
    format!(
        "let pageInset = 20\ncomponent Card(title) {{ Text(title).padding(pageInset) }}\n//@family chat\n{chat}\n//@family stars\n{stars}"
    )
}

pub fn families<'p>(prelude: &'p Prelude, source: &str) -> Vec<&'p str> {
    prelude.families_referencing([source]).into_iter().map(|(name, _)| name).collect()
}

pub fn compile(source: &str, prelude: &str) -> Result<Compiled, CompileError> {
    prepared(source, Some(&Prelude::parse(prelude)?), None)
}

pub fn prepared(source: &str, prelude: Option<&Prelude>, module: Option<&str>) -> Result<Compiled, CompileError> {
    let resolve = module
        .map(|text| move |path: &str, _: Option<&str>| Ok(ModuleSource { id: path.to_owned(), text: text.to_owned() }));
    let options = Options {
        trust: Trust::App,
        prelude,
        libraries: &Libraries::standard(),
        resolver: resolve.as_ref().map(|f| f as Resolver<'_>),
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile_with_source_map(source, &options, None, false).map(|(compiled, _)| compiled)
}
