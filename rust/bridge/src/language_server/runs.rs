//! The runner in a host's own process: the tests, component contracts, budgets and layout tasks of
//! a page.

use loom_compiler::{
    Prelude, Value,
    libraries::{Libraries, Library},
};
use loom_tools::{
    check::Environment,
    protocol::{Fields, encode},
    runner::{Fonts, LayoutHost},
    scenario::Scenario,
};
use std::{
    path::Path,
    sync::{
        Arc,
        mpsc::{Sender, channel},
    },
};

/// A question for the host's page, sent by the runner's thread to the thread that made the request.
pub(super) struct Question {
    page: u64,
    kind: u32,
    request: Vec<u8>,
    answer: Sender<Option<Vec<u8>>>,
}

impl Question {
    /// Runs the page's callback.
    pub(super) fn answer(mut self) {
        let reply = crate::page::asker(self.page).and_then(|asker| {
            asker.ask_with(self.kind, &mut self.request, |reply| Some(reply.to_vec()))
        });
        let _ = self.answer.send(reply);
    }
}

/// Puts one question to `page` and waits for its answer.
fn ask(questions: &Sender<Question>, page: u64, kind: u32, request: Vec<u8>) -> Option<Vec<u8>> {
    let (answer, answered) = channel();
    questions.send(Question { page, kind, request, answer }).ok()?;
    answered.recv().ok()?
}

/// A call of a host function: its name and then its arguments, as a page asks them.
fn function_request(name: &str, args: &[Value]) -> Option<Vec<u8>> {
    fn length(out: &mut Vec<u8>, n: usize) -> Option<()> {
        out.extend(u32::try_from(n).ok()?.to_le_bytes());
        Some(())
    }
    fn text(out: &mut Vec<u8>, text: &str) -> Option<()> {
        length(out, text.len())?;
        out.extend(text.as_bytes());
        Some(())
    }
    fn value(out: &mut Vec<u8>, item: &Value) -> Option<()> {
        match item {
            Value::Null => out.push(0),
            Value::Bool(b) => out.push(1 + u8::from(*b)),
            Value::Int(n) => {
                out.push(3);
                out.extend(n.to_le_bytes());
            }
            Value::Double(n) => {
                out.push(4);
                out.extend(n.to_le_bytes());
            }
            Value::String(string) => {
                out.push(5);
                text(out, string)?;
            }
            Value::List(items) => {
                out.push(6);
                length(out, items.len())?;
                for item in items.iter() {
                    value(out, item)?;
                }
            }
            Value::Record(record) => {
                out.push(7);
                length(out, record.iter().count())?;
                for (key, item) in record.iter() {
                    text(out, key)?;
                    value(out, item)?;
                }
            }
            Value::LongList(_) => return None,
        }
        Some(())
    }
    let mut out = Vec::new();
    text(&mut out, name)?;
    length(&mut out, args.len())?;
    for item in args {
        value(&mut out, item)?;
    }
    Some(out)
}

thread_local! {
    /// The pages whose host measures the runner's text, in a light and in a dark scenario, and the
    /// way to the thread that may ask them.
    static MEASURING: std::cell::RefCell<Option<(Sender<Question>, [u64; 2])>> = const { std::cell::RefCell::new(None) };
}

/// A text question of the runner's measurer, taken to the thread that made the request.
extern "C" fn relay(page: u64, kind: u32, request: u64, _: usize) {
    let Some(question) = crate::find::<Vec<u8>>(request).map(|bytes| bytes.to_vec()) else { return };
    let reply = MEASURING.with_borrow(|held| ask(&held.as_ref()?.0, page, kind, question));
    if let Some(reply) = reply {
        crate::page::host::answer(request, Some(&reply));
    }
}

fn measurer(scenario: &Scenario) -> Box<dyn LayoutHost> {
    let dark = scenario.theme.as_deref() == Some("dark");
    let page = MEASURING.with_borrow(|held| held.as_ref().map_or(0, |held| held.1[usize::from(dark)]));
    crate::page::measurer(crate::page::host::Asker::new(page, relay), pictured)
}

/// The size of a picture of the host's theme, which the host's page knows.
fn pictured(name: &str, dark: bool) -> Option<[f64; 2]> {
    let page = MEASURING.with_borrow(|held| held.as_ref().map(|held| held.1[usize::from(dark)]))?;
    crate::page::host::Asker::new(page, relay).image_dimensions(name)
}

/// The pure functions of the host behind `page`.
fn functions(questions: &Sender<Question>, page: u64) -> loom_tools::check::HostFunctions {
    let questions = std::sync::Mutex::new(questions.clone());
    Arc::new(move |name, args| {
        let request = function_request(name, args)?;
        ask(&*questions.lock().ok()?, page, crate::page::host::FUNCTION, request)
    })
}

pub(super) fn field<'a>(request: &'a Value, key: &str) -> Result<&'a str, String> {
    request.string(key).ok_or_else(|| format!("missing {key}"))
}

pub(super) fn environment(request: &Value) -> Result<Environment, String> {
    let mut env = Environment::default();
    if let Some(libraries) = request.field("libraries").as_list() {
        env.libraries = Libraries::default();
        for raw in libraries {
            env.libraries.declare(Library::from_json(&encode(raw))?);
        }
    }
    if let Some(modules) = request.field("modules").as_record() {
        for (id, text) in modules.iter() {
            env.modules.insert(
                id.to_string(),
                text.as_str().ok_or("invalid module")?.to_owned(),
            );
        }
    }
    if let Some(source) = request.string("prelude") {
        env.prelude = Some(Prelude::parse(source).map_err(|e| e.to_string())?);
    }
    env.trust = match request.string("trust").unwrap_or("app") {
        "app" => loom_compiler::Trust::App,
        "user" => loom_compiler::Trust::User,
        "untrusted" => loom_compiler::Trust::Untrusted,
        _ => return Err("invalid trust".into()),
    };
    if request.contains("strings") {
        env.strings.extend(super::table(request)?);
    }
    if let Some(directory) = request.string("themes") {
        env.themes = loom_tools::theme_export::themes(Path::new(directory)).into();
    }
    Ok(env)
}

pub(super) fn call(
    request: &Value,
    questions: &Sender<Question>,
) -> Option<Result<String, String>> {
    Some(match request.string("operation")? {
        "test" => test(request, questions),
        "contractTest" => contract(request),
        "measureBudget" => budget(request, questions),
        "task" => task(request, questions),
        _ => return None,
    })
}

/// What a page is run with: `source` stands in for the screen on disk, and with `host`, the id of
/// an open page, the pure functions that no scenario mocks are asked of it.
fn running(request: &Value, questions: &Sender<Question>) -> Result<Environment, String> {
    let mut env = environment(request)?;
    env.source = request.string("source").map(str::to_owned);
    let host = request.integer("host").and_then(|page| u64::try_from(page).ok());
    env.functions = host.map(|page| functions(questions, page));
    // A host without a text system answers no text question, and every size would be zero.
    if host.is_some()
        && matches!(request.field("measures"), Value::Bool(true))
    {
        env.fonts = Fonts::Host(measurer);
    }
    env.system = host.map(|page| crate::page::system(crate::page::host::Asker::new(page, relay)));
    let dark = request.integer("darkHost").and_then(|page| u64::try_from(page).ok());
    MEASURING.set(host.map(|page| (questions.clone(), [page, dark.unwrap_or(page)])));
    Ok(env)
}

/// The tests beside one screen or in a folder.
fn test(request: &Value, questions: &Sender<Question>) -> Result<String, String> {
    let mut env = running(request, questions)?;
    env.invoke = request
        .contains("invoke")
        .then(|| request.field("invoke").clone());
    let path = Path::new(field(request, "path")?);
    loom_tools::runner::run(
        path,
        &env,
        request.string("filter"),
        request.string("scenario"),
    )
    .map(|report| report.json())
}

/// One component against its contract. Without a `reference` the prelude is compared with itself.
fn contract(request: &Value) -> Result<String, String> {
    let source = field(request, "prelude")?;
    let prelude = Prelude::parse(source).map_err(|e| e.to_string())?;
    let report = loom_tools::runner::contracts::test(
        request.field("contract"),
        Some(&prelude),
        Some(request.string("reference").unwrap_or(source)),
        source,
    )?;
    Ok(encode(&report))
}

/// What a page costs in one scenario, against its budget.
fn budget(request: &Value, questions: &Sender<Question>) -> Result<String, String> {
    let (mut report, passed) = loom_tools::runner::budget::measure(
        Path::new(field(request, "path")?),
        &running(request, questions)?,
        request.string("scenario").unwrap_or("default"),
    )?;
    report.set("passed", Value::Bool(passed));
    Ok(encode(&Value::Record(report)))
}

/// `loom_task` on the text of a screen. The host installs `accepted`, the source that reaches the
/// goal.
fn task(request: &Value, questions: &Sender<Question>) -> Result<String, String> {
    let mut env = running(request, questions)?;
    env.themes = [("light", false), ("dark", true)]
        .into_iter()
        .filter_map(|(name, dark)| {
            let theme = env.themes.iter().find(|(_, theme)| theme.is_dark == dark)?;
            Some((name.to_owned(), theme.1.clone()))
        })
        .collect();
    let (mut report, accepted) = loom_tools::agent::task::tool_with_source(
        field(request, "screen")?,
        Path::new(field(request, "path")?),
        &env,
        request,
        None,
    )?;
    if let Some((_, source)) = accepted {
        report.set("accepted", Value::string(&source));
    }
    Ok(encode(&Value::Record(report)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_tools::protocol::object;

    fn call(request: &Value) -> Option<Result<String, String>> {
        super::call(request, &channel().0)
    }

    #[test]
    fn a_function_of_the_host_is_asked_of_its_page_on_the_calling_thread() {
        let blank = crate::page::motion_tests::test_document(r#"Text("")"#);
        let opening = crate::page::host::tests::opening();
        let asker = crate::page::host::Asker::new(21, crate::page::host::tests::native);
        let page = crate::page::open_hosted(Some(&blank), 2, Some(&opening), asker).id;
        assert_ne!(page, 0);

        let folder = super::super::support::Folder::new();
        std::fs::write(folder.join("card.loom"), "import shop\nimport format\nText(shop.price(\"7\")).id(\"price\")\nText(format.duration(65)).id(\"time\")").unwrap();
        std::fs::write(
            folder.join("card.test.loom"),
            "test \"the price is the host's\" {\n    expect(element(\"price\").text == \"$7\")\n    expect(element(\"time\").text == \"1:05\")\n}\n",
        )
        .unwrap();
        let libraries = loom_compiler::json::parse(
            r#"[{"name":"shop","functions":[{"name":"shop.price","parameters":["item"]}]},{"name":"format","functions":[{"name":"format.duration","parameters":["seconds"]}]}]"#,
        )
        .unwrap();
        let passed = |host: Option<u64>| {
            let mut request = loom_compiler::Record::empty();
            request.set("operation", Value::string("test"));
            request.set("path", Value::string(folder.join("card.test.loom").to_str().unwrap()));
            request.set("libraries", libraries.clone());
            if let Some(host) = host {
                request.set("host", Value::Int(host as i64));
            }
            let mut input = String::new();
            loom_compiler::json::write_value(&Value::Record(request), &mut input);
            let answer = crate::language_server::request(0, input.as_bytes());
            let answer = crate::find::<Vec<u8>>(answer.id).unwrap();
            assert_eq!(answer[0], 0, "{}", String::from_utf8_lossy(&answer[1..]));
            let report = loom_compiler::json::parse(std::str::from_utf8(&answer[1..]).unwrap()).unwrap();
            (report.field("passed") == &Value::Int(1), String::from_utf8_lossy(&answer[1..]).into_owned())
        };
        let (held, report) = passed(Some(page));
        assert!(held, "{report}");
        let asked = crate::page::host::tests::PRICED_ON.lock().unwrap().clone();
        assert!(!asked.is_empty());
        assert!(asked.iter().all(|&thread| thread == std::thread::current().id()));
        assert!(!passed(None).0);

        let ask = |fields: [(&str, Value); 4]| {
            let mut input = String::new();
            loom_compiler::json::write_value(&object(fields), &mut input);
            let answer = crate::language_server::request(0, input.as_bytes());
            let answer = crate::find::<Vec<u8>>(answer.id).unwrap();
            assert_eq!(answer[0], 0, "{}", String::from_utf8_lossy(&answer[1..]));
        };
        crate::page::host::tests::PRICED_ON.lock().unwrap().clear();
        let file = folder.join("card.loom");
        ask([
            ("operation", Value::string("measureBudget")),
            ("path", Value::string(file.to_str().unwrap())),
            ("libraries", libraries.clone()),
            ("host", Value::Int(page as i64)),
        ]);
        assert!(!crate::page::host::tests::PRICED_ON.lock().unwrap().is_empty());
    }

    /// A page whose host measures every text as 123×20.
    extern "C" fn wide(host: u64, kind: u32, request: u64, length: usize) {
        if kind == crate::page::host::TEXT {
            let mut answer = b"LPI1\x06\x02\0\0\0".to_vec();
            for side in [123f64, 20.] {
                answer.push(4);
                answer.extend(side.to_le_bytes());
            }
            assert!(crate::page::host::answer(request, Some(&answer)));
        } else if kind == crate::page::host::FUNCTION {
            let question = crate::find::<Vec<u8>>(request).unwrap();
            if question.windows(10).any(|at| at == b"text.lines") {
                let mut rows = b"LPI1\x06\x01\0\0\0\x03".to_vec();
                rows.extend(7i64.to_le_bytes());
                assert!(crate::page::host::answer(request, Some(&rows)));
                return;
            }
            assert!(question.windows(12).any(|at| at == b"text.measure"), "{question:?}");
            // [width, height, lines]
            let mut answer = b"LPI1\x06\x03\0\0\0".to_vec();
            for side in [456f64, 20.] {
                answer.push(4);
                answer.extend(side.to_le_bytes());
            }
            answer.push(3);
            answer.extend(1i64.to_le_bytes());
            assert!(crate::page::host::answer(request, Some(&answer)));
        } else if kind == crate::page::host::LOCALE_FIELDS {
            crate::page::host::tests::native(21, kind, request, length);
        } else {
            crate::page::host::tests::native(host, kind, request, length);
        }
    }

    #[test]
    fn a_text_is_measured_by_the_host_of_the_page() {
        let blank = crate::page::motion_tests::test_document(r#"Text("")"#);
        let opening = crate::page::host::tests::opening();
        let asker = crate::page::host::Asker::new(1, wide);
        let page = crate::page::open_hosted(Some(&blank), 2, Some(&opening), asker).id;
        assert_ne!(page, 0);

        let folder = super::super::support::Folder::new();
        std::fs::write(folder.join("card.loom"), "import text\nVStack { Text(\"hi\").id(\"title\")\n    Text(\"\\(text.measure(\"hi\", 13)[0])\").id(\"asked\") }").unwrap();
        std::fs::write(
            folder.join("card.test.loom"),
            "test \"the width is the host's\" {\n    expect(element(\"title\").frame.width == 123)\n    expect(element(\"asked\").text == \"456\")\n}\n",
        )
        .unwrap();
        let passed = |host: Option<u64>| {
            let mut request = loom_compiler::Record::empty();
            request.set("operation", Value::string("test"));
            request.set("path", Value::string(folder.join("card.test.loom").to_str().unwrap()));
            if let Some(host) = host {
                request.set("host", Value::Int(host as i64));
                request.set("measures", Value::Bool(true));
            }
            let mut input = String::new();
            loom_compiler::json::write_value(&Value::Record(request), &mut input);
            let answer = crate::language_server::request(0, input.as_bytes());
            let answer = crate::find::<Vec<u8>>(answer.id).unwrap();
            assert_eq!(answer[0], 0, "{}", String::from_utf8_lossy(&answer[1..]));
            let report = loom_compiler::json::parse(std::str::from_utf8(&answer[1..]).unwrap()).unwrap();
            report.field("passed") == &Value::Int(1)
        };
        assert!(passed(Some(page)));
        assert!(!passed(None));
    }

    #[test]
    fn a_text_function_called_by_a_test_is_answered_by_the_host_unless_mocked() {
        let blank = crate::page::motion_tests::test_document(r#"Text("")"#);
        let opening = crate::page::host::tests::opening();
        let asker = crate::page::host::Asker::new(1, wide);
        let page = crate::page::open_hosted(Some(&blank), 2, Some(&opening), asker).id;
        assert_ne!(page, 0);

        let folder = super::super::support::Folder::new();
        std::fs::write(folder.join("card.loom"), "import text\nfunc width() = text.measure(\"hi\", 13)[0]\nfunc rows() = text.lines(\"hi there\", 13, 40)\nfunc frames() = text.frames(\"hi\", 13)\nText(\"x\")").unwrap();
        std::fs::write(folder.join("card.mock.json"), r#"{"libraries":{"text.frames":"scripted"}}"#).unwrap();
        std::fs::write(
            folder.join("card.test.loom"),
            "test \"the host answers\" {\n    expect(width() == 456)\n    expect(rows() == [7])\n    expect(frames() == \"scripted\")\n}\n",
        )
        .unwrap();
        let mut request = loom_compiler::Record::empty();
        request.set("operation", Value::string("test"));
        request.set("path", Value::string(folder.join("card.test.loom").to_str().unwrap()));
        request.set("host", Value::Int(page as i64));
        request.set("measures", Value::Bool(true));
        let mut input = String::new();
        loom_compiler::json::write_value(&Value::Record(request), &mut input);
        let answer = crate::language_server::request(0, input.as_bytes());
        let answer = crate::find::<Vec<u8>>(answer.id).unwrap();
        assert_eq!(answer[0], 0, "{}", String::from_utf8_lossy(&answer[1..]));
        let report = String::from_utf8_lossy(&answer[1..]);
        assert!(report.contains("\"failed\":0") && report.contains("\"passed\":1"), "{report}");
    }

    #[test]
    fn test_runs_a_hosted_folder_after_the_invoke_handler() {
        let folder = super::super::support::Folder::new();
        let file = folder.join("card.loom");
        std::fs::write(&file, "state point = \"\"\non invoke(context) { point = context.point }\nText(point).id(\"point\")\n").unwrap();
        std::fs::write(
            folder.join("card.test.loom"),
            "test \"the context arrives\" {\n    expect(element(\"point\").text == \"settings\")\n}\n",
        )
        .unwrap();
        let run = |context: Option<Value>| {
            let mut request = loom_compiler::Record::empty();
            request.set("operation", Value::string("test"));
            request.set(
                "path",
                Value::string(folder.join("card.test.loom").to_str().unwrap()),
            );
            request.set("trust", Value::string("user"));
            if let Some(context) = context {
                request.set("invoke", context);
            }
            let request = Value::Record(request);
            loom_compiler::json::parse(&call(&request).unwrap().unwrap()).unwrap()
        };
        let report = run(Some(object([("point", Value::string("settings"))])));
        assert_eq!(report.field("failed"), &Value::Int(0));
        assert_eq!(report.field("passed"), &Value::Int(1));
        assert_eq!(run(None).field("failed"), &Value::Int(1));
    }

    #[test]
    fn a_component_and_a_page_are_measured_without_the_language_server() {
        let ask =
            |request: Value| loom_compiler::json::parse(&call(&request).unwrap().unwrap()).unwrap();
        let contract = loom_compiler::json::parse(r#"{"name":"Probe","family":"test","version":1,"summary":"","parameters":[],"sample":"","ids":["press"],"events":{}}"#).unwrap();
        let report = ask(object([
            ("operation", Value::string("contractTest")),
            ("contract", contract),
            (
                "prelude",
                Value::string(r#"component Probe() { Text("Open").id("press") }"#),
            ),
        ]));
        assert_eq!(report.field("passed"), &Value::Bool(true));

        let folder = super::super::support::Folder::new();
        let file = folder.join("card.loom");
        std::fs::write(&file, r#"Text("hello")"#).unwrap();
        let report = ask(object([
            ("operation", Value::string("measureBudget")),
            ("path", Value::string(file.to_str().unwrap())),
        ]));
        assert_eq!(report.field("kind"), &Value::string("screen"));
    }

    /// What a screen with one text shows to a test: whether the text is `expected`.
    fn shows(screen: &str, expected: &str, host: Option<u64>) -> (bool, String) {
        let folder = super::super::support::Folder::new();
        std::fs::write(folder.join("card.loom"), screen).unwrap();
        let test = format!("test \"the text\" {{\n    expect(element(\"it\").text == \"{expected}\")\n}}\n");
        std::fs::write(folder.join("card.test.loom"), test).unwrap();
        let mut request = loom_compiler::Record::empty();
        request.set("operation", Value::string("test"));
        request.set("path", Value::string(folder.join("card.test.loom").to_str().unwrap()));
        if let Some(host) = host {
            request.set("host", Value::Int(host as i64));
        }
        let mut input = String::new();
        loom_compiler::json::write_value(&Value::Record(request), &mut input);
        let answer = crate::language_server::request(0, input.as_bytes());
        let answer = crate::find::<Vec<u8>>(answer.id).unwrap();
        let report = String::from_utf8_lossy(&answer[1..]).into_owned();
        (report.contains("\"passed\":1"), report)
    }

    fn speaking_host() -> u64 {
        let blank = crate::page::motion_tests::test_document(r#"Text("")"#);
        let opening = crate::page::host::tests::opening();
        let asker = crate::page::host::Asker::new(21, crate::page::host::tests::native);
        let page = crate::page::open_hosted(Some(&blank), 2, Some(&opening), asker).id;
        assert_ne!(page, 0);
        page
    }

    #[test]
    fn a_translation_is_the_hosts() {
        let screen = "Text(l10n(\"greeting\")).id(\"it\")";
        let (held, report) = shows(screen, "Saved", Some(speaking_host()));
        assert!(held, "{report}");
        assert!(shows(screen, "greeting", None).0);
    }

    #[test]
    fn a_number_is_written_as_the_hosts_locale_writes_it() {
        let screen = "state n = 123456\nText(text: formatUnits(n, 2)).id(\"it\")";
        let (held, report) = shows(screen, "1 234,56", Some(speaking_host()));
        assert!(held, "{report}");
        assert!(!shows(screen, "1 234,56", None).0);
    }

    #[test]
    fn a_function_with_no_answer_is_named_and_an_action_is_only_recorded() {
        let folder = super::super::support::Folder::new();
        std::fs::write(
            folder.join("card.loom"),
            "import shop\nstate items = [] from shop.items()\nstate deals = [] from shop.deals()\nVStack {\n    Text(shop.price(\"7\")).id(\"price\")\n    Button(\"Buy\") { shop.buy(\"tea\") }.id(\"buy\")\n    Button(\"Load\") { await shop.fetch(\"a\") }.id(\"load\")\n    Button(\"Ask\") { await shop.ask(\"a\") }.id(\"ask\")\n}",
        )
        .unwrap();
        std::fs::write(
            folder.join("card.mock.json"),
            r#"{"libraries":{"shop.deals":[],"shop.ask":true,"shop.price":"$1"}}"#,
        )
        .unwrap();
        std::fs::write(
            folder.join("card.test.loom"),
            "test \"a purchase\" {\n    tap(\"buy\")\n    tap(\"load\")\n    tap(\"load\")\n    tap(\"ask\")\n    expectCall(\"shop.buy\", args: [\"tea\"], count: 1)\n}\ntest \"a failure\" {\n    expect(element(\"price\").text == \"other\")\n}\n",
        )
        .unwrap();
        let libraries = loom_compiler::json::parse(
            r#"[{"name":"shop","functions":[{"name":"shop.price","parameters":["item"]},{"name":"shop.buy","parameters":["item"],"kind":"action"},{"name":"shop.fetch","parameters":["id"],"kind":"async"},{"name":"shop.ask","parameters":["id"],"kind":"async"},{"name":"shop.items","parameters":[],"kind":"source"},{"name":"shop.deals","parameters":[],"kind":"source"}]}]"#,
        )
        .unwrap();
        crate::page::host::tests::OTHER_ASKS.lock().unwrap().clear();
        let mut request = loom_compiler::Record::empty();
        request.set("operation", Value::string("test"));
        request.set("path", Value::string(folder.join("card.test.loom").to_str().unwrap()));
        request.set("libraries", libraries);
        request.set("host", Value::Int(speaking_host() as i64));
        let mut input = String::new();
        loom_compiler::json::write_value(&Value::Record(request), &mut input);
        let answer = crate::language_server::request(0, input.as_bytes());
        let answer = crate::find::<Vec<u8>>(answer.id).unwrap();
        let text = String::from_utf8_lossy(&answer[1..]).into_owned();
        let report = loom_compiler::json::parse(&text).unwrap();
        assert_eq!(report.field("passed"), &Value::Int(1), "{text}");
        assert_eq!(report.field("failed"), &Value::Int(1), "{text}");
        let notes = Value::list(vec![
            Value::string("no answer given for `shop.items`"),
            Value::string("no answer given for `shop.fetch`"),
        ]);
        let tests = report.field("tests").as_list().unwrap();
        assert_eq!(tests[0].field("notes"), &notes, "{text}");
        assert_eq!(
            tests[1].field("notes"),
            &Value::list(vec![Value::string("no answer given for `shop.items`")]),
            "{text}"
        );
        assert!(crate::page::host::tests::OTHER_ASKS.lock().unwrap().is_empty());
    }

    /// A page whose host knows a picture of 15×21 and otherwise measures as `wide`.
    extern "C" fn pictures(host: u64, kind: u32, request: u64, length: usize) {
        const IMAGE_DIMENSIONS: u32 = 13;
        if kind == IMAGE_DIMENSIONS {
            let mut answer = b"LPI1\x06\x02\0\0\0".to_vec();
            for side in [15f64, 21.] {
                answer.push(4);
                answer.extend(side.to_le_bytes());
            }
            assert!(crate::page::host::answer(request, Some(&answer)));
        } else {
            wide(host, kind, request, length);
        }
    }

    #[test]
    fn the_size_of_a_theme_picture_is_asked_of_the_host() {
        let blank = crate::page::motion_tests::test_document(r#"Text("")"#);
        let opening = crate::page::host::tests::opening();
        let asker = crate::page::host::Asker::new(1, pictures);
        let page = crate::page::open_hosted(Some(&blank), 2, Some(&opening), asker).id;

        let folder = super::super::support::Folder::new();
        std::fs::write(folder.join("card.loom"), r#"Text("\(imageSize("icon.probe") ?? "nil")").id("size")"#).unwrap();
        std::fs::write(
            folder.join("card.test.loom"),
            "test \"by the page\" {\n    expect(element(\"size\").text != \"nil\")\n    expect(imageSize(\"icon.probe\") == [15, 21])\n}\n",
        )
        .unwrap();
        let mut request = loom_compiler::Record::empty();
        request.set("operation", Value::string("test"));
        request.set("path", Value::string(folder.join("card.test.loom").to_str().unwrap()));
        request.set("host", Value::Int(page as i64));
        request.set("measures", Value::Bool(true));
        let mut input = String::new();
        loom_compiler::json::write_value(&Value::Record(request), &mut input);
        let answer = crate::language_server::request(0, input.as_bytes());
        let answer = crate::find::<Vec<u8>>(answer.id).unwrap();
        let text = String::from_utf8_lossy(&answer[1..]).into_owned();
        assert_eq!(loom_compiler::json::parse(&text).unwrap().field("passed"), &Value::Int(1), "{text}");
    }

    /// A page whose host measures every text as 55×20.
    extern "C" fn narrow(host: u64, kind: u32, request: u64, length: usize) {
        if kind == crate::page::host::TEXT {
            let mut answer = b"LPI1\x06\x02\0\0\0".to_vec();
            for side in [55f64, 20.] {
                answer.push(4);
                answer.extend(side.to_le_bytes());
            }
            assert!(crate::page::host::answer(request, Some(&answer)));
        } else {
            wide(host, kind, request, length);
        }
    }

    #[test]
    fn a_dark_scenario_is_measured_by_the_dark_page() {
        let blank = crate::page::motion_tests::test_document(r#"Text("")"#);
        let opening = crate::page::host::tests::opening();
        let open = |call| {
            let asker = crate::page::host::Asker::new(1, call);
            crate::page::open_hosted(Some(&blank), 2, Some(&opening), asker).id
        };
        let (light, dark) = (open(wide), open(narrow));

        let folder = super::super::support::Folder::new();
        std::fs::write(folder.join("card.loom"), "VStack { Text(\"hi\").id(\"title\") }").unwrap();
        std::fs::write(folder.join("card.mock.json"), r#"{"scenarios":{"night":{"theme":"dark"}}}"#).unwrap();
        std::fs::write(
            folder.join("card.test.loom"),
            "test \"by day\" {\n    expect(element(\"title\").frame.width == 123)\n}\ntest \"by night\" {\n    scenario(\"night\")\n    expect(element(\"title\").frame.width == 55)\n}\n",
        )
        .unwrap();
        let mut request = loom_compiler::Record::empty();
        request.set("operation", Value::string("test"));
        request.set("path", Value::string(folder.join("card.test.loom").to_str().unwrap()));
        request.set("host", Value::Int(light as i64));
        request.set("darkHost", Value::Int(dark as i64));
        request.set("measures", Value::Bool(true));
        let mut input = String::new();
        loom_compiler::json::write_value(&Value::Record(request), &mut input);
        let answer = crate::language_server::request(0, input.as_bytes());
        let answer = crate::find::<Vec<u8>>(answer.id).unwrap();
        let text = String::from_utf8_lossy(&answer[1..]).into_owned();
        assert_eq!(loom_compiler::json::parse(&text).unwrap().field("passed"), &Value::Int(2), "{text}");
    }

    #[test]
    fn a_task_changes_the_text_it_was_given_and_hands_it_back() {
        let folder = super::super::support::Folder::new();
        let task = |goal: &str, source: &str| {
            let mut request = loom_compiler::Record::empty();
            request.set("operation", Value::string("task"));
            request.set("screen", Value::string("card"));
            request.set("path", Value::string(folder.join("card.loom").to_str().unwrap()));
            request.set("source", Value::string(source));
            request.set("goal", Value::string(goal));
            request.set("budget", Value::Int(3));
            request.set("tokens", Value::Int(4000));
            let answer = call(&Value::Record(request)).unwrap().unwrap();
            loom_compiler::json::parse(&answer).unwrap()
        };
        let cut = r#"VStack { Text("Skin name").frame(width: 12).lineLimit(1).id("title") }"#;
        let done = task("fix truncation", cut);
        assert_eq!(done.field("stop"), &Value::string("success"), "{done:?}");
        let accepted = done.field("accepted").as_str().unwrap();
        assert!(!accepted.contains("width: 12"), "{accepted}");
        let held = task("fix truncation", accepted);
        assert_eq!(held.field("stop"), &Value::string("satisfied"), "{held:?}");
        assert_eq!(held.field("accepted"), &Value::Null);
    }

    #[test]
    fn a_task_finds_a_cut_text_with_the_sizes_of_the_host() {
        let blank = crate::page::motion_tests::test_document(r#"Text("")"#);
        let opening = crate::page::host::tests::opening();
        let asker = crate::page::host::Asker::new(1, wide);
        let page = crate::page::open_hosted(Some(&blank), 2, Some(&opening), asker).id;

        let folder = super::super::support::Folder::new();
        let mut request = loom_compiler::Record::empty();
        request.set("operation", Value::string("task"));
        request.set("screen", Value::string("card"));
        request.set("path", Value::string(folder.join("card.loom").to_str().unwrap()));
        request.set("source", Value::string(r#"VStack { Text("Skin name").frame(width: 12).lineLimit(1).id("title") }"#));
        request.set("goal", Value::string("fix truncation"));
        request.set("budget", Value::Int(3));
        request.set("tokens", Value::Int(4000));
        request.set("host", Value::Int(page as i64));
        request.set("measures", Value::Bool(true));
        let mut input = String::new();
        loom_compiler::json::write_value(&Value::Record(request), &mut input);
        let answer = crate::language_server::request(0, input.as_bytes());
        let answer = crate::find::<Vec<u8>>(answer.id).unwrap();
        let text = String::from_utf8_lossy(&answer[1..]).into_owned();
        let report = loom_compiler::json::parse(&text).unwrap();
        assert_eq!(report.field("before"), &Value::Int(2), "{text}");
        assert_eq!(report.field("stop"), &Value::string("success"), "{text}");
    }
}
