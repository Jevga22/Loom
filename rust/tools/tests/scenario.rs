#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, compile, libraries::Libraries};
use loom_tools::{Value, protocol::Fields, scenario::Scenarios};

#[test]
fn named_scenarios_inherit_the_base_of_a_json_mock() {
    let f=Scenarios::json(br#"{"theme":"dark","width":320,"state":{"user":{"name":"Ann","age":30},"open":false},"scenarios":{"wide":{"width":640,"state":{"user":{"age":31}}},"alone":{"actions":[]}}}"#).unwrap();
    assert_eq!(f.names().collect::<Vec<_>>(), ["default", "alone", "wide"]);
    assert_eq!(f.resolve("default").unwrap().width, Some(320.));
    let wide = f.resolve("wide").unwrap();
    assert_eq!(wide.theme.as_deref(), Some("dark"));
    assert_eq!(wide.width, Some(640.));
    assert_eq!(wide.state["open"], Value::Bool(false));
    assert_eq!(wide.state["user"].string("name"), Some("Ann"));
    assert_eq!(wide.state["user"].integer("age"), Some(31));
    assert_eq!(
        f.resolve("tall").unwrap_err(),
        "unknown scenario tall. Available: default, alone, wide"
    );
}

#[test]
fn named_and_implicit_scenarios_start_with_the_default_state_and_size() {
    use loom_tools::{check::Environment, runner};
    use std::fs;

    let root = std::env::temp_dir().join(format!("loom-scenario-default-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let file = root.join("page.loom");
    let json = br#"{"state":{"text":"Hi"},"scenarios":{
        "default":{"state":{"status":"ready"},"width":500,"height":300},
        "dark":{"theme":"dark"}
    }}"#;
    let scenarios = Scenarios::json(json).unwrap();
    for (name, theme) in [("default", None), ("dark", Some("dark"))] {
        let scenario = scenarios.resolve(name).unwrap();
        assert_eq!((scenario.width, scenario.height, scenario.theme.as_deref()), (Some(500.), Some(300.), theme));
    }

    fs::write(&file, r#"
        state text = "none"
        state status = "none"
        VStack {
            Text("text \(text)").id("text")
            Text("status \(status)").id("status")
        }
    "#).unwrap();
    fs::write(file.with_extension("mock.json"), json).unwrap();
    let cases = ["", "scenario(\"default\")", "scenario(\"dark\")"].into_iter().enumerate().map(|(index, setup)| {
        format!(r#"test "default {index}" {{
            {setup}
            expect(element("text").text == "text Hi")
            expect(element("status").text == "status ready")
        }}"#)
    }).collect::<Vec<_>>().join("\n");
    fs::write(file.with_extension("test.loom"), cases).unwrap();
    let report = runner::run(&file, &Environment::default(), None, None).unwrap();
    fs::remove_dir_all(root).unwrap();
    assert_eq!(report.summary(), "3 passed, 0 failed", "{}", report.json());
}

#[test]
fn scenario_overrides_merge_records_but_replace_library_scripts() {
    let scenarios = Scenarios::json(br#"{
        "state":{"nested":{"base":1,"mode":"base"}},
        "update":{"nested":{"base":10}},
        "strings":{"a":"base","keep":"kept"},
        "libraries":{"example.call":{"value":"base","delayMs":20},"base.call":3},
        "theme":"light","width":420,"height":700,
        "scenarios":{
            "default":{"state":{"nested":{"preset":2,"mode":"default"}},"update":{"nested":{"preset":20}},
                "strings":{"a":"default"},"libraries":{"example.call":{"value":"default"}},"theme":"dark","direction":"rtl","width":500},
            "named":{"state":{"nested":{"mode":"named"}},"update":{"nested":{"named":30}},
                "libraries":{"example.call":"named"},"theme":"light","direction":"ltr","height":300}
        }
    }"#).unwrap();
    for (name, theme, direction, height) in [("default", "dark", "rtl", 700.), ("named", "light", "ltr", 300.)] {
        let scenario = scenarios.resolve(name).unwrap();
        assert_eq!(scenario.state["nested"].string("mode"), Some(name));
        assert_eq!(scenario.state["nested"].integer("base"), Some(1));
        assert_eq!(scenario.state["nested"].integer("preset"), Some(2));
        assert_eq!(scenario.update["nested"].integer("base"), Some(10));
        assert_eq!(scenario.update["nested"].integer("preset"), Some(20));
        assert_eq!(scenario.update["nested"].integer("named"), (name == "named").then_some(30));
        assert_eq!(scenario.strings["a"], Value::string("default"));
        assert_eq!(scenario.strings["keep"], Value::string("kept"));
        assert_eq!(scenario.libraries["base.call"], Value::Int(3));
        assert_eq!(scenario.theme.as_deref(), Some(theme));
        assert_eq!(scenario.direction.as_deref(), Some(direction));
        assert_eq!((scenario.width, scenario.height), (Some(500.), Some(height)));
    }
    let named = scenarios.resolve("named").unwrap();
    assert_eq!(named.libraries["example.call"], Value::string("named"));
    let base = scenarios.resolve("default").unwrap();
    assert_eq!(base.libraries["example.call"].string("value"), Some("default"));
    assert_eq!(base.libraries["example.call"].integer("delayMs"), None);
}
#[test]
fn loom_mock_reads_named_arguments_records_and_libraries() {
    let f = Scenarios::loom(
        r#"scenario "default" { state(count: 1, title: "A") state(count: 2) theme("light") }
        scenario "offline" { library("net.load", null) direction("rtl") }"#,
    )
    .unwrap();
    let base = f.resolve("default").unwrap();
    assert_eq!(base.state.len(), 2);
    assert_eq!(base.state["count"], Value::Int(2));
    assert_eq!(base.state["title"], Value::string("A"));
    assert_eq!(base.theme.as_deref(), Some("light"));
    let offline = f.resolve("offline").unwrap();
    assert_eq!(offline.state, base.state);
    assert_eq!(offline.direction.as_deref(), Some("rtl"));
    assert_eq!(offline.libraries["net.load"], Value::Null);
    assert_eq!(
        Scenarios::loom(r#"scenario "a" { state(1) }"#).unwrap_err(),
        "line 1: expected named arguments or a record"
    );
    assert_eq!(
        Scenarios::loom(r#"scenario "a" { theme("dark", "light") }"#).unwrap_err(),
        "line 1: expected one argument"
    );
}
#[test]
fn invalid_fields_are_refused() {
    for (input, msg) in [
        ("1", "expected a scenario object"),
        (
            r#"{"scenarios":{"a":1}}"#,
            "scenarios must be named objects",
        ),
        (r#"{"colour":"red"}"#, "unknown scenario field colour"),
        (r#"{"theme":"sepia"}"#, "theme must be light or dark"),
        (r#"{"direction":"up"}"#, "direction must be ltr or rtl"),
        (r#"{"width":0}"#, "width must be between 1 and 2048"),
        (r#"{"height":2049}"#, "height must be between 1 and 2048"),
        (r#"{"strings":{"a":1}}"#, "strings must contain strings"),
    ] {
        assert_eq!(Scenarios::json(input.as_bytes()).unwrap_err(), msg)
    }
}

fn scenario_document(source: &str, libraries: &Libraries) -> loom_compiler::Document {
    compile(
        source,
        &Options {
            trust: Trust::App,
            libraries,
            prelude: None,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        },
    )
    .unwrap()
    .document
}

#[test]
fn validation_checks_slots_actions_and_mocked_libraries() {
    let libraries = Libraries::standard();
    let doc = scenario_document("Text(\"OK\")", &libraries);
    let validate = |input: &str| {
        Scenarios::json(input.as_bytes())
            .unwrap()
            .resolve("default")
            .unwrap()
            .validate(&doc, &libraries)
    };
    validate(r#"{"actions":[{"tap":"save"},{"type":["name","Sam"]},{"swipe":["row","option"]},{"select":["tabs",1]},{"move":["row",2]},{"advance":25},{"handle":{"name":"move","args":[2]}}]}"#).unwrap();
    for (command, example) in [("scroll", 180), ("advance", 25)] {
        for value in ["25", "[25]", r#""2.5""#, r#"["2.5"]"#, "true", "[false]"] {
            let input = format!(r#"{{"actions":[{{"{command}":{value}}}]}}"#);
            assert_eq!(validate(&input), Ok(()), "{input}");
        }
        for value in ["[]", "[25,50]", r#""NaN""#, r#"["inf"]"#] {
            let input = format!(r#"{{"actions":[{{"{command}":{value}}}]}}"#);
            assert_eq!(
                validate(&input),
                Err(format!(
                    r#"scenario action {command} has the wrong form; write {{"{command}": {example}}}"#
                )),
                "{input}"
            );
        }
    }
    for (input, msg) in [
        (
            r#"{"state":{"missing":1}}"#,
            "unknown scenario state slot missing",
        ),
        (
            r#"{"libraries":{"net.load":1}}"#,
            "unknown mocked library function net.load",
        ),
        (
            r#"{"actions":[{"tap":1}]}"#,
            r#"scenario action tap has the wrong form; write {"tap": "id"}"#,
        ),
        (
            r#"{"actions":[{"select":["tabs"]}]}"#,
            r#"scenario action select has the wrong form; write {"select": ["id", 1]}"#,
        ),
        (
            r#"{"actions":[{"type":["name",42]}]}"#,
            r#"scenario action type has the wrong form; write {"type": ["id", "text"]}"#,
        ),
        (
            r#"{"actions":[{"swipe":[7,"option"]}]}"#,
            r#"scenario action swipe has the wrong form; write {"swipe": ["row-id", "option-id"]}"#,
        ),
        (
            r#"{"actions":[{"select":["tabs","one"]}]}"#,
            r#"scenario action select has the wrong form; write {"select": ["id", 1]}"#,
        ),
        (
            r#"{"actions":[{"move":["row",1.5]}]}"#,
            r#"scenario action move has the wrong form; write {"move": ["row-id", 2]}"#,
        ),
    ] {
        assert_eq!(validate(input).unwrap_err(), msg)
    }
    assert!(validate(r#"{"actions":[{"jump":1}]}"#).is_err());
    assert!(validate(r#"{"actions":[{"tap":"a","key":"down"}]}"#).is_err());
    assert!(
        validate(r#"{"actions":[{"expect":"true false"}]}"#)
            .unwrap_err()
            .contains("unexpected token after test expression")
    );
}

#[test]
fn mock_expectations_take_one_argument_and_require_event_and_call_names() {
    let libraries = Libraries::standard();
    let doc = scenario_document("Text(\"OK\")", &libraries);
    for (command, example) in [
        ("expect", "true"),
        ("expectEvent", r#""name""#),
        ("expectCall", r#""lib.fn""#),
    ] {
        let wrong = format!(
            r#"scenario action {command} has the wrong form; write {{"{command}": {example}}}"#
        );
        for (argument, valid) in [
            ("[]", false),
            (r#"["a", "b"]"#, false),
            ("[true, false]", false),
            ("42", command == "expect"),
            ("[false]", command == "expect"),
            (r#""true""#, true),
            (r#"["name"]"#, true),
        ] {
            let json = format!(r#"{{"actions":[{{"{command}":{argument}}}]}}"#);
            let loom = format!(r#"scenario "default" {{ actions([["{command}": {argument}]]) }}"#);
            for (source, parsed) in [
                (json.as_str(), Scenarios::json(json.as_bytes())),
                (loom.as_str(), Scenarios::loom(&loom)),
            ] {
                let scenarios = parsed.unwrap();
                let result = scenarios
                    .resolve("default")
                    .unwrap()
                    .validate(&doc, &libraries);
                assert_eq!(
                    result,
                    if valid { Ok(()) } else { Err(wrong.clone()) },
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn mock_set_requires_a_nonempty_record_of_known_state_slots() {
    let libraries = Libraries::standard();
    let doc = scenario_document(
        "state count = 0\nstate café = 0\nText(count > café ? \"first\" : \"second\")",
        &libraries,
    );
    for (json, loom, expected) in [
        (
            r#"{"actions":[{"set":{}}]}"#,
            r#"actions([["set": [:]]])"#,
            Err("set needs at least one state slot"),
        ),
        (
            r#"{"actions":[{"set":{"missing":1}}]}"#,
            r#"actions([["set": ["missing": 1]]])"#,
            Err("unknown scenario state slot missing"),
        ),
        (
            r#"{"actions":[{"set":{"count":2,"other":3,"missing":1}}]}"#,
            r#"actions([["set": ["count": 2, "other": 3, "missing": 1]]])"#,
            Err("unknown scenario state slot missing"),
        ),
        (
            r#"{"actions":[{"set":0}]}"#,
            r#"actions([["set": 0]])"#,
            Err(r#"scenario action set has the wrong form; write {"set": {"slot": value}}"#),
        ),
        (
            r#"{"actions":[{"set":{"count":2,"cafe\u0301":1}}]}"#,
            "actions([[\"set\": [\"count\": 2, \"cafe\u{301}\": 1]]])",
            Ok(()),
        ),
        (
            r#"{"state":{},"update":{}}"#,
            "state([:]) update([:])",
            Ok(()),
        ),
    ] {
        let loom = format!(r#"scenario "default" {{ {loom} }}"#);
        for (source, parsed) in [
            (json, Scenarios::json(json.as_bytes())),
            (loom.as_str(), Scenarios::loom(&loom)),
        ] {
            let mocks = parsed.unwrap_or_else(|error| panic!("{source}: {error}"));
            let result = mocks.resolve("default").unwrap().validate(&doc, &libraries);
            assert_eq!(result, expected.map_err(str::to_owned), "{source}");
        }
    }
}

#[test]
fn equivalent_slot_names_merge_records_across_scenario_layers() {
    let mocks = Scenarios::json(
        br#"{
            "state":{"caf\u00e9":{"name":"Ann","age":30}},
            "update":{"\u212a":{"open":true}},
            "scenarios":{"wide":{
                "state":{"cafe\u0301":{"age":31}},
                "update":{"K":{"count":2}}
            }}
        }"#,
    )
    .unwrap();
    let wide = mocks.resolve("wide").unwrap();
    assert_eq!(wide.state.len(), 1);
    assert_eq!(wide.state["café"].string("name"), Some("Ann"));
    assert_eq!(wide.state["café"].integer("age"), Some(31));
    assert_eq!(wide.update.len(), 1);
    assert_eq!(wide.update["\u{212a}"].field("open"), &Value::Bool(true));
    assert_eq!(wide.update["\u{212a}"].integer("count"), Some(2));
}

#[test]
fn equivalent_slot_names_apply_at_open_and_update() {
    use loom_tools::{json, runner::profile::command};
    use std::fs;

    let root = std::env::temp_dir().join(format!("loom-scenario-slots-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let file = root.join("page.loom");
    fs::write(
        &file,
        "state café = 100\nstate K = 200\nScrollView { Rect().frame(height: café + K) }.grow()",
    )
    .unwrap();
    let mock = file.with_extension("mock.json");
    fs::write(
        &mock,
        r#"{"state":{"cafe\u0301":300},"update":{"\u212a":600}}"#,
    )
    .unwrap();
    let args = [file.to_str().unwrap().to_owned(), "--json".into()];
    let report = json::parse(&command(&args).unwrap()).unwrap();
    let phases = report.field("phases").as_list().unwrap();
    assert_eq!(phases[2].field("scrollDistance").as_double(), Some(200.));
    fs::write(&mock, r#"{"update":{"cafe":600}}"#).unwrap();
    assert_eq!(
        command(&args).unwrap_err(),
        "unknown scenario state slot cafe"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_right_to_left_scenario_turns_the_page_before_its_sources_start() {
    use loom_tools::{check::Environment, json, runner};
    use std::fs;

    let root = std::env::temp_dir().join(format!("loom-scenario-turn-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let file = root.join("page.loom");
    fs::write(
        &file,
        r#"import shop
state stock = 0 from shop.stock()
state shelf = "" from shop.shelf(env.rtl)
state turns = 0
state early = nil
Text(env.rtl ? "right" : "left").id("side").onChange(of: env.rtl) {
    turns += 1
    early = stock
    emit("turned")
    shop.buy()
}
"#,
    )
    .unwrap();
    fs::write(
        file.with_extension("libraries.json"),
        r#"{"name":"shop","summary":"Shop","functions":[
{"name":"shop.stock","parameters":[],"optional":0,"kind":"source","access":"app","summary":"Stock"},
{"name":"shop.shelf","parameters":["rtl"],"optional":0,"kind":"source","access":"app","summary":"Shelf"},
{"name":"shop.buy","parameters":[],"optional":0,"kind":"action","access":"app","summary":"Buy"}]}"#,
    )
    .unwrap();
    fs::write(
        file.with_extension("mock.json"),
        r#"{"libraries":{"shop.stock":5,"shop.shelf":{"sequence":["first"]},"shop.buy":null},"scenarios":{
"plain":{},"ltr":{"direction":"ltr"},"given":{"state":{"env.rtl":true}},
"rtl":{"direction":"rtl"},"against":{"direction":"rtl","state":{"env.rtl":false}}}}"#,
    )
    .unwrap();
    let cases = [
        ("plain", false, 0),
        ("ltr", false, 0),
        ("given", true, 0),
        ("rtl", true, 1),
        ("against", true, 1),
    ];
    let tests = cases.map(|(name, rtl, turns)| {
        let side = if rtl { "right" } else { "left" };
        let early = if turns == 0 { "nil" } else { "0" };
        format!(
            r#"test "{name}" {{
    scenario("{name}")
    expect(element("side").text == "{side}")
    expect(turns == {turns} && early == {early})
    expect(stock == 5 && shelf == "first")
    expectCall("shop.shelf", args: [{rtl}])
    expectCall("shop.buy", count: {turns})
    expectEvent("turned", count: 0)
}}
"#
        )
    });
    fs::write(file.with_extension("test.loom"), tests.concat()).unwrap();
    let report = runner::run(&file, &Environment::default(), None, None).unwrap();
    assert_eq!(report.summary(), "5 passed, 0 failed", "{}", report.json());
    let args = [file.to_str().unwrap(), "--rtl", "--json"].map(str::to_owned);
    let report = json::parse(&runner::drive::command(&args).unwrap()).unwrap();
    let rows = report.field("elements").as_list().unwrap();
    assert_eq!(rows[0].string("text"), Some("right"));
    fs::remove_dir_all(root).unwrap();
}
