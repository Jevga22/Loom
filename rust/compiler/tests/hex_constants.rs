#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, Value, compile, libraries::Libraries};

fn compiled_number(text: &str) -> Option<u64> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let source = format!("state n = parseDouble(\"{text}\")\nText(str(n))\n");
    let result = compile(&source, &options).unwrap();
    match result.document.state[0].initial {
        Value::Double(value) => Some(value.to_bits()),
        Value::Null => None,
        ref other => panic!("unexpected compiled number {text}: {other:?}"),
    }
}

#[test]
fn hexadecimal_constants_keep_their_exact_binary64_value() {
    for (text, bits) in [
        ("0x0p1024", 0),
        ("-0x0p1024", 1 << 63),
        ("0x1p-1074", 1),
        ("-0x1p-1074", (1 << 63) | 1),
        ("0x10000000000000p-1074", 1 << 52),
        ("0x1.fffffffffffffp1023", 0x7fef_ffff_ffff_ffff),
        ("0x1.00000000000008p0", 0x3ff0_0000_0000_0000),
        ("0x1.00000000000008000001p0", 0x3ff0_0000_0000_0001),
        ("0x1.00000000000018p0", 0x3ff0_0000_0000_0002),
        ("0x1p-1075", 0),
        ("-0x1p-1075", 1 << 63),
    ] {
        assert_eq!(compiled_number(text), Some(bits), "{text}");
    }
}

#[test]
fn hexadecimal_constant_parsing_preserves_normal_and_refused_inputs() {
    for (text, bits) in [
        ("0x10", 16.0f64.to_bits()),
        ("0X1P3", 8.0f64.to_bits()),
        (" 0x1p-2 ", 0.25f64.to_bits()),
        ("1e3", 1000.0f64.to_bits()),
        ("-0.0", (-0.0f64).to_bits()),
    ] {
        assert_eq!(compiled_number(text), Some(bits), "{text}");
    }
    for text in ["0x1p1024", "0x", "0x1p", "0x1p+", "0x1.2.3", "inf", "NaN"] {
        assert_eq!(compiled_number(text), None, "{text}");
    }
}
