#![forbid(unsafe_code)]

use loom_compiler::{Options, Value, compile, libraries::Libraries};
use loom_runtime::{
    model::Trust,
    session::{Event, Session},
};
use loom_tools::runner::values::export;

fn page(source: &str) -> Result<Vec<u8>, loom_compiler::CompileError> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    Ok(compile(source, &options)?.document.encoded().unwrap())
}

fn run(source: &str, slot: usize) -> Value {
    let bytes = page(source).unwrap();
    let mut session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    assert_eq!(session.trust(), Trust::Untrusted);
    session.step(&[Event::Handler("run", &[])]).unwrap();
    export(session.values(), session.state()[slot]).unwrap()
}

fn eval(expression: &str) -> Value {
    run(
        &format!("state out = nil\non run {{ out = {expression} }}\nText(\"\")"),
        0,
    )
}

#[test]
fn argument_labels_order_colors_and_preserve_substring_arguments() {
    assert_eq!(eval(r#"substring("abcd", from: 1, to: 3,)"#), Value::string("bc"));
    for name in ["color", "colour"] {
        assert_eq!(
            eval(&format!("{name}(dark: .white, light: .accent)")),
            Value::string("accent|white")
        );
        assert_eq!(
            eval(&format!("{name}(.accent, setAlpha: 0.5)")),
            Value::string("accent@=0.5")
        );
    }
}

#[test]
fn color_none_matches_dynamic_transparency() {
    let mut differences = Vec::new();
    for (input, call, expected) in [
        (r#""none""#, "color(token)", Value::string("#00000000")),
        (r#""none""#, "color(token, opacity: 0.5)", Value::string("#00000000")),
        (r#""none""#, "color(token, setAlpha: 0.3)", Value::string("#00000000@=0.3")),
        (r#""none""#, "color(light: token, dark: .accent)", Value::string("#00000000|accent")),
        (r#""none""#, "color(light: .accent, dark: token)", Value::string("accent|#00000000")),
        (r#""clear""#, "color(token)", Value::string("#00000000")),
        (r#""clear""#, "color(token, opacity: 0.5)", Value::string("#00000000")),
        (r#""clear""#, "color(token, setAlpha: 0.3)", Value::string("#00000000@=0.3")),
        (r#""accent""#, "color(token)", Value::string("accent")),
        (r##""#zzzzzz""##, "color(token)", Value::Null),
        (r#""""#, "color(token)", Value::Null),
        ("nil", "color(token)", Value::Null),
    ] {
        let literal = call.replace("token", input);
        let source = format!("state out = {literal}\nstate token = {input}\non run {{ out = {call} }}\nText(\"\")");
        let bytes = page(&source).unwrap();
        let mut session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
        let folded = export(session.values(), session.state()[0]).unwrap();
        session.step(&[Event::Handler("run", &[])]).unwrap();
        let dynamic = export(session.values(), session.state()[0]).unwrap();
        assert_eq!(dynamic, expected, "dynamic: {literal}");
        if folded != expected {
            differences.push(format!("{literal}: folded {folded:?}; dynamic {dynamic:?}"));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn format_folds_and_runs_the_same_integer_placeholders() {
    for (pattern, expected) in [
        ("%1$lld.{1}:%@", "β.-1:β"),
        ("κι%3$ld:{0}", "κιx:β"),
        ("%ld/%lld/%@", "β/-1/x"),
        ("%% %llld %l@ %l {0}", "% %llld %l@ %l β"),
        ("%2$@ {1} {0} %99$lld", "-1 -1 β %99$lld"),
        ("雨%2$@文%%🙂{0}%я%@界", "雨-1文%🙂β%яβ界"),
    ] {
        let source = format!(
            "state out = format({pattern:?}, \"β\", -1, \"x\")\nText(\"\")"
        );
        let bytes = page(&source).unwrap();
        let session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
        let folded = export(session.values(), session.state()[0]).unwrap();
        let dynamic = run(
            &format!(
                "state out = nil\nstate pattern = {pattern:?}\non run {{ out = format(pattern, \"β\", -1, \"x\") }}\nText(\"\")"
            ),
            0,
        );
        assert_eq!(dynamic, Value::string(expected), "runtime {pattern}");
        assert_eq!(folded, dynamic, "folded {pattern}");
    }
}

#[test]
fn color_keeps_long_mixed_operands_within_the_color_limit() {
    let mixed = |size| format!("mix({},accent,0.5)", "a".repeat(size - "mix(,accent,0.5)".len()));
    let mut cases = Vec::new();
    for size in [64, 65, 160, 161] {
        let source = mixed(size);
        assert_eq!(source.len(), size);
        let expected = if size <= 160 { Value::string(&source) } else { Value::Null };
        cases.push((format!("{source:?}"), "color(token)", expected));
    }
    for size in [64, 65] {
        let source = "a".repeat(size);
        let expected = if size <= 64 { Value::string(&source) } else { Value::Null };
        cases.push((format!("{source:?}"), "color(token)", expected));
    }
    for (size, call, suffix, accepted) in [
        (156, "color(token, opacity: 0.5)", "@0.5", true),
        (157, "color(token, opacity: 0.5)", "@0.5", false),
        (155, "color(token, setAlpha: 0.3)", "@=0.3", true),
        (156, "color(token, setAlpha: 0.3)", "@=0.3", false),
    ] {
        let source = mixed(size);
        let expected = if accepted { Value::string(&format!("{source}{suffix}")) } else { Value::Null };
        cases.push((format!("{source:?}"), call, expected));
    }
    cases.push((format!("{:?}", "a".repeat(64)), "color(token, opacity: 0.5)", Value::Null));
    let joined = format!("\"mix\u{301}{}\"", "a".repeat(65));
    cases.push((joined, "color(token)", Value::Null));
    let text = "\"text\"".to_owned();
    cases.push((text.clone(), "mixColors(.background, token, 0.5)", Value::string("mix(background,text,0.5)")));
    cases.push((text.clone(), "color(mixColors(.background, token, 0.5), opacity: 0.25)", Value::string("mix(background,text,0.5)@0.25")));
    cases.push((text, r##"mixColors(color(light: "#ffffff", dark: "#000000"), token, 0.25)"##, Value::string("mix(#ffffffff,text,0.25)|mix(#000000ff,text,0.25)")));
    cases.push(("\"\"".to_owned(), "mixColors(token, .text, 0.5)", Value::Null));
    let hsb = format!("mixhsb({},accent,0.5)", "a".repeat(48));
    cases.push((format!("{hsb:?}"), "color(token)", Value::string(&hsb)));
    let theme = "mix(secondaryBackground,accent,0.5)|mix(secondaryBackground,accent,0.5)";
    cases.push((format!("{theme:?}"), "color(token)", Value::string(theme)));
    let mix = r##"mixColors(color(light: "#ffffff", dark: "#000000"), .secondaryText, 0.06)"##;
    cases.push((mix.to_owned(), "color(token, opacity: 0.5)", Value::string("mix(#ffffffff,secondaryText,0.06)@0.5|mix(#000000ff,secondaryText,0.06)@0.5")));
    let side = mixed(65);
    cases.push((format!("{side:?}"), "color(light: token, dark: .accent)", Value::string(&format!("{side}|accent"))));
    cases.push((format!("{side:?}"), "color(light: .accent, dark: token)", Value::string(&format!("accent|{side}"))));
    let mut differences = Vec::new();
    for (input, call, expected) in cases {
        let literal = call.replace("token", &input);
        let bytes = page(&format!("state out = {literal}\nstate token = {input}\non run {{ out = {call} }}\nText(\"\")")).unwrap();
        let mut session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
        let folded = export(session.values(), session.state()[0]).unwrap();
        session.step(&[Event::Handler("run", &[])]).unwrap();
        let dynamic = export(session.values(), session.state()[0]).unwrap();
        assert_eq!(dynamic, expected, "dynamic: {literal}");
        if folded != expected {
            differences.push(format!("{literal}: folded {folded:?}; dynamic {dynamic:?}"));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn logarithms_keep_their_domain_precision_and_arity() {
    let near = |expr: &str, expected: f64, tolerance| {
        let actual = eval(expr).as_double().unwrap();
        assert!((actual - expected).abs() <= tolerance, "{expr}: {actual}");
    };
    assert_eq!(eval("log(1)"), Value::Double(0.0));
    near("log(2.718281828459045)", 1.0, 1e-15);
    near("log(25, 25) * 25", 25.0, 1e-12);
    for (delta, expected) in [
        (1.0, 0.0),
        (6.0, 13.916034406992232),
        (59.5, 31.734497809642033),
        (120.0, 37.182948358827055),
        (300.0, 44.29949138290964),
    ] {
        near(&format!("log({delta:?}, 25) * 25"), expected, 1e-12);
    }
    near("log(8, 2)", 3.0, 1e-15);
    for expr in [
        "log(0)",
        "log(-1)",
        r#"log("a")"#,
        "log(nil)",
        "log(8, 1)",
        "log(8, 0)",
        "log(8, -2)",
        r#"log(8, "a")"#,
    ] {
        assert_eq!(eval(expr), Value::Null, "{expr}");
    }
    for expr in ["log()", "log(1, 2, 3)"] {
        assert!(page(&format!("Text(str({expr}))")).is_err());
    }
    page("func log(x) = x\nText(str(log(1)))").unwrap();
    assert_eq!(eval("log(1000, 10)"), Value::Double(3.0));
    assert_eq!(eval("floor(log(1000000, 10))"), Value::Int(6));
    assert_eq!(eval("ceil(log(536870912, 2))"), Value::Int(29));
}

#[test]
fn compact_rounding_carries_into_the_next_unit() {
    for (number, expected) in [
        ("12345", "12.3K"),
        ("999949", "999.9K"),
        ("999950", "1.0M"),
        ("-999999", "-1.0M"),
        ("999949000", "999.9M"),
        ("999950000", "1.0B"),
        ("-999999999", "-1.0B"),
    ] {
        assert_eq!(eval(&format!("compact({number})")), Value::string(expected), "{number}");
    }
}

#[test]
fn derived_colors_keep_opacity_and_theme_sides() {
    for (expr, expected) in [
        ("darker(\"#ff8000\", 0.5)", "#804000ff"),
        ("lighter(\"#804000\", 1)", "#ff8000ff"),
        ("lighter(\"#ff8000\", 1)", "#ff8000ff"),
        ("darker(.accent)", "accent*0.85"),
        ("lighter(.accent)", "accent*1.15"),
        ("darker(darker(.accent, 0.5), 0.5)", "accent*0.25"),
        ("darker(color(.accent, opacity: 0.5), 0.2)", "accent*0.8@0.5"),
        ("mix(\"#000000\", \"#ffffff\")", "#808080ff"),
        ("mix(\"#ff0000\", .clear, 0.25)", "#ff0000bf"),
        ("mix(.accent, .white, 0.3)", "accent+white~0.3"),
        ("mix(.accent, .white, 0)", "accent"),
        ("mix(.accent, .white, 2)", "white"),
        (
            "color(mix(.accent, .white, 0.3), opacity: 0.5)",
            "accent@0.5+white@0.5~0.3",
        ),
        (
            "mix(color(light: \"#000000\", dark: \"#ffffff\"), .accent, 0.5)",
            "#000000ff+accent~0.5|#ffffffff+accent~0.5",
        ),
    ] {
        assert_eq!(eval(expr), Value::string(expected), "{expr}");
    }
    for expr in [
        "mix(mix(.accent, .white, 0.5), .red)",
        "darker(1)",
        "darker(nil)",
        r#"darker(.accent, "a")"#,
        "mix(.accent, 3)",
        "mix(.accent, .white, nil)",
    ] {
        assert_eq!(eval(expr), Value::Null, "{expr}");
    }
    for expr in ["darker()", "lighter(.accent, 1, 2)", "mix(.accent)"] {
        assert!(page(&format!("Text(str({expr}))")).is_err());
    }
    page("func mix(a, b) = a\nText(str(mix(1, 2)))").unwrap();
    for name in ["darker", "lighter", "mix"] {
        let function = format!("func {name}(a, b) = a * b");
        let source = format!("{function}\nstate out = nil\non run {{ out = {name}(3, 4) + 1 }}\nText(\"\")");
        assert_eq!(run(&source, 0), Value::Int(13));
        page(&format!("{function}\nRect().frame(width: {name}(3, 4) + 1)")).unwrap();
    }
    let source = "state p = 0.5\nstate out = 0\non run {\n    let mix = p >= 1 ? 1 : p\n    out = mix * 4\n}\nRect().frame(width: out)";
    assert_eq!(run(source, 1).as_double(), Some(2.0));
}

#[test]
fn digest_and_uuid_values_are_exact() {
    for (expr, expected) in [
        (
            "sha256(\"\")",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        ),
        (
            "sha256(\"abc\")",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        ("uuid(\"abc\")", "ba7816bf-8f01-8fea-8141-40de5dae2223"),
    ] {
        assert_eq!(eval(expr), Value::string(expected), "{expr}");
    }
    assert_eq!(eval(r#"uuid("inbox:42")"#), eval(r#"uuid("inbox:42")"#));
    for expr in ["sha256(123)", "uuid(123)"] {
        assert_eq!(eval(expr), Value::Null);
    }
}

fn plan(name: &str, arguments: &[loom_runtime::session::Input<'_>]) -> Value {
    let bytes = page(include_str!("../../compiler/plans/ChromeLayout.loom")).unwrap();
    let mut session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    session.step(&[Event::Handler(name, arguments)]).unwrap();
    export(session.values(), session.state()[0]).unwrap()
}

fn field(value: &Value, name: &str) -> Value {
    value.as_record().unwrap().get(name).cloned().unwrap_or_default()
}

#[test]
fn chrome_layout_plans_the_navigation_bar_and_the_controller() {
    use loom_runtime::session::Input::{Bool, Double, List, Null, Text};
    let bar = plan("navigationBar", &[Bool(true), Text("close"), Text("Close"), Bool(true), Text("Profile"), Text("online"), Null]);
    let back = field(&bar, "back");
    assert_eq!([field(&back, "kind"), field(&back, "label")], [Value::string("close"), Value::string("Close")]);
    let plain = plan("navigationBar", &[Bool(false), Text("back"), Text(""), Bool(false), Text("Profile"), Text("online"), List(&[])]);
    assert_eq!(field(&plain, "title"), Value::string("Profile"));
    assert_eq!(field(&plain, "actions"), Value::list(Vec::new()));
    let rect = field(&plan("controller", &[4., 8., 620., 440., 64., 200.].map(Double)), "rect");
    let rect: Vec<_> = rect.as_list().unwrap().iter().map(|v| v.as_double().unwrap()).collect();
    assert_eq!(rect, [4., 8., 420., 376.]);
}
