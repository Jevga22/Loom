#![forbid(unsafe_code)]

mod program;

use loom_tools::{Value, json, protocol::Fields};
use program::{Folder, loomc, write};

const BUTTON: &str = r#"component Action(h = 32) { Text("Open").frame(height: h).id("press").accessibility(role: "button").onTap { emit("open") } }"#;
const SILENT: &str = r#"component Action(h = 32) { Text("Open").frame(height: h).id("press").accessibility(role: "button") }"#;
const BROKEN: &str = r#"component Action(h = 32) { Text("Open").frame(height: 32).id("press") }"#;
const ACTION: &str = r#"{"family":"test","version":1,"summary":"","parameters":["h = 32"],"sample":"","variants":["h: 48"],"ids":["press"],"roles":["button"],"events":{"open":[0]},"sizes":{"press":{"height":"h"}}}"#;

fn catalog() -> String {
    format!(
        r#"{{"Action":{ACTION},"Missing":{{"family":"test","version":1,"summary":"","parameters":[],"sample":""}}}}"#
    )
}

fn contracts(folder: &Folder, args: &[&str], code: i32) -> Value {
    let answer = loomc(folder, &[&["contract-test", "--json"], args].concat());
    assert_eq!(
        answer.code,
        Some(code),
        "{args:?}: {}{}",
        answer.stdout,
        answer.stderr
    );
    assert_eq!(answer.stderr, "", "{args:?}");
    let report = json::parse(&answer.stdout).unwrap();
    assert_eq!(report.field("ok"), &Value::Bool(code == 0), "{args:?}");
    report
}

fn texts(list: &Value) -> Vec<&str> {
    let list = list.as_list().unwrap().iter();
    list.map(|text| text.as_str().unwrap()).collect()
}

#[test]
fn a_catalog_is_checked_whole_or_by_one_component() {
    let folder = Folder::new();
    write(&folder, "catalog.json", &catalog());
    write(&folder, "skin.loom", BUTTON);
    let all = ["--contracts", "catalog.json", "--prelude", "skin.loom"];
    let action = [&all[..], &["Action"]].concat();
    let selected = contracts(&folder, &action, 0);
    assert_eq!(
        (selected.integer("checked"), selected.integer("events")),
        (Some(1), Some(1))
    );
    let both = contracts(&folder, &all, 1);
    assert_eq!(both.integer("checked"), Some(2));
    let failures = both.field("failures").as_record().unwrap();
    assert_eq!(
        failures.iter().map(|(name, _)| &**name).collect::<Vec<_>>(),
        ["Missing"]
    );
    write(&folder, "skin.loom", BROKEN);
    let broken = contracts(&folder, &action, 1);
    let failures = texts(broken.field("failures").field("Action"));
    assert!(failures.contains(&"missing role button"), "{failures:?}");
    assert!(failures.contains(&"event missing open"), "{failures:?}");
    let measured = |text: &&str| text.contains("measured") && text.contains("48");
    assert!(failures.iter().any(measured), "{failures:?}");
}

#[test]
fn a_contract_passes_fails_and_excuses_what_its_reference_lacks() {
    let folder = Folder::new();
    let probe = r#"{"Probe":{"family":"test","version":1,"summary":"","parameters":["h = 32"],"sample":"","ids":["press"],"roles":["button"],"events":{"open":[0]},"sizes":{"press":{"height":"h"}}}}"#;
    write(&folder, "probe.json", probe);
    let run = |skin: &str, code| {
        write(&folder, "skin.loom", skin);
        contracts(
            &folder,
            &["--contracts", "probe.json", "--prelude", "skin.loom"],
            code,
        )
    };
    let valid = run(&BUTTON.replace("Action", "Probe"), 0);
    assert_eq!(valid.field("passed"), &Value::Bool(true));
    assert_eq!(
        (valid.integer("checked"), valid.integer("events")),
        (Some(1), Some(1))
    );
    let broken = BROKEN
        .replace("Action", "Probe")
        .replace("height: 32", "height: 10");
    let broken = run(&broken, 1);
    assert_eq!(broken.field("passed"), &Value::Bool(false));
    let failures = texts(broken.field("failures").field("Probe"));
    for part in ["event missing", "missing role", "measured"] {
        assert!(
            failures.iter().any(|text| text.contains(part)),
            "{part}: {failures:?}"
        );
    }

    let option = r#"{"Opt":{"family":"test","version":1,"summary":"","parameters":[],"sample":"","ids":["label"],"roles":[],"events":{"open":[0]}}}"#;
    write(&folder, "option.json", option);
    write(
        &folder,
        "option.loom",
        r#"component Opt() { Text("Hi").id("label") }"#,
    );
    let args = [
        "--contracts",
        "option.json",
        "--prelude",
        "option.loom",
        "--reference",
        "option.loom",
    ];
    let compared = contracts(&folder, &args, 0);
    assert_eq!(compared.field("passed"), &Value::Bool(true));
    assert_eq!(
        texts(compared.field("conditional").field("Opt")),
        ["event missing open"]
    );
}

#[test]
fn an_exported_profile_keeps_its_contract_and_reference_under_another_prelude() {
    let folder = Folder::new();
    write(
        &folder,
        "catalog.json",
        &format!(r#"{{"Action":{ACTION}}}"#),
    );
    write(&folder, "silent.loom", SILENT);
    write(&folder, "active.loom", BUTTON);
    let profile = r#"{"name":"Sample","prelude":"silent.loom","referencePrelude":"silent.loom","contracts":"catalog.json","libraries":[]}"#;
    write(&folder, "profile.json", profile);
    let export = [
        "export-profile",
        "host",
        "--profile",
        ".",
        "--prelude",
        "active.loom",
    ];
    let exported = loomc(&folder, &export);
    assert_eq!(exported.code, Some(0), "{}", exported.stderr);
    let active = contracts(&folder, &["--profile", "host"], 0);
    assert_eq!(active.integer("events"), Some(1));
    let silent = ["--profile", "host", "--prelude", "silent.loom"];
    let compared = contracts(&folder, &silent, 0);
    assert_eq!(
        texts(compared.field("conditional").field("Action")),
        ["event missing open"]
    );
    contracts(
        &folder,
        &[&silent[..], &["--reference", "active.loom"]].concat(),
        1,
    );
}

#[test]
fn a_registry_of_version_one_names_the_component_it_checks() {
    let folder = Folder::new();
    let registry = r#"{"version":1,"contracts":{"Primary":{"component":"Action","family":"test","version":1,"summary":"","parameters":["h = 32"],"sample":"","events":{"open":[0]}}}}"#;
    write(&folder, "registry.json", registry);
    write(&folder, "skin.loom", BUTTON);
    let args = [
        "Primary",
        "--contracts",
        "registry.json",
        "--prelude",
        "skin.loom",
    ];
    assert_eq!(contracts(&folder, &args, 0).integer("events"), Some(1));
    for invalid in [
        r#"{"version":2,"contracts":{}}"#,
        r#"{"version":1,"contracts":{},"contracts":{}}"#,
    ] {
        write(&folder, "registry.json", invalid);
        assert!(contracts(&folder, &args, 1).string("error").is_some());
    }
}

#[test]
fn wrong_input_is_told_in_json() {
    let folder = Folder::new();
    write(&folder, "catalog.json", &catalog());
    let wrong: [&[&str]; 7] = [
        &[],
        &["--contracts"],
        &["--bad"],
        &["a", "b"],
        &["--contracts", "catalog.json", "Unknown"],
        &["--profile", "no-profile"],
        &["--contracts", "catalog.json", "--contracts", "catalog.json"],
    ];
    for args in wrong {
        assert!(
            contracts(&folder, args, 1).string("error").is_some(),
            "{args:?}"
        );
    }
    for key in ["contracts", "referencePrelude"] {
        let profile = format!(r#"{{"name":"test","libraries":[],"{key}":"../outside"}}"#);
        write(&folder, "profile.json", &profile);
        let report = contracts(&folder, &["--profile", "."], 1);
        assert!(
            report
                .string("error")
                .unwrap()
                .contains("outside the profile"),
            "{key}"
        );
    }
}

#[test]
fn the_deepest_screens_are_read_and_deeper_ones_are_refused() {
    let folder = Folder::new();
    let check = |opening: &str, depth: usize| {
        let (open, close) = (format!("{opening} {{ ").repeat(depth), " }".repeat(depth));
        write(&folder, "deep.loom", &format!("{open}Text(\"x\"){close}"));
        loomc(&folder, &["check", "deep.loom"])
    };
    for opening in ["VStack", "if true"] {
        let deepest = check(opening, 124);
        assert_eq!(
            deepest.code,
            Some(0),
            "{opening}: {}{}",
            deepest.stdout,
            deepest.stderr
        );
        let deeper = check(opening, 5_000);
        assert!(deeper.code.is_some(), "{opening}");
        let told = deeper.stdout + &deeper.stderr;
        assert!(
            told.contains("nesting deeper than 128 levels"),
            "{opening}: {told}"
        );
    }
}
