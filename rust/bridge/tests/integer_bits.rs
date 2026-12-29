#![forbid(unsafe_code)]

use loom_compiler::{CompileError, Compiled, Options, libraries::Libraries};
use loom_runtime::{
    model::{
        SlotId, Trust,
        Value::{self, Int, Null},
    },
    session::{Event, Input, Session},
    values::Values,
};

fn compile(source: &str) -> Result<Compiled, CompileError> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options)
}

fn run<const N: usize>(
    expression: &str,
    inputs: &[[i64; N]],
    check: impl Fn([i64; N], Values<'_>, &[Value]),
) {
    let source = format!(
        "state inputs = []\nstate out = []\non run {{ out = map(inputs, v => {expression}) }}\nText(\"\")"
    );
    let doc = compile(&source).unwrap().document;
    let slot = |name: &str| {
        doc.state
            .iter()
            .position(|s| s.name.as_ref() == name)
            .unwrap()
    };
    let (input, out) = (SlotId(slot("inputs") as u32), slot("out"));
    let bytes = doc.encoded().unwrap();
    for batch in inputs.chunks(500) {
        let rows: Vec<_> = batch.iter().map(|row| row.map(Input::Int)).collect();
        let items: Vec<_> = rows.iter().map(|row| Input::List(row)).collect();
        let initial = [(input, Input::List(&items))];
        let mut page = Session::open_restricted(&bytes, Trust::Untrusted, &initial, &[]).unwrap();
        page.step(&[Event::Clock(0.0)]).unwrap();
        page.step(&[Event::Handler("run", &[])]).unwrap();
        let values = page.values();
        let list = |value| {
            let Value::List(range) = value else {
                panic!("expected a list, got {value:?}")
            };
            values.list(range).unwrap()
        };
        let answers = list(page.state()[out]);
        assert_eq!(answers.len(), batch.len());
        for (&row, &answer) in batch.iter().zip(answers) {
            check(row, values, list(answer));
        }
    }
}

fn generator(mut state: u64) -> impl FnMut() -> i64 {
    move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        state as i64
    }
}

fn noise_bits(a: i64, salt: i64) -> u32 {
    let mut x = (a.wrapping_mul(73_856_093) ^ salt.wrapping_mul(19_349_663)) as u32;
    x ^= x >> 13;
    x = x.wrapping_mul(0x5bd1_e995);
    x ^ (x >> 15)
}

#[test]
fn bit_operations_match_swift_int() {
    let mut next = generator(11);
    let inputs: Vec<_> = (0..10_000)
        .map(|k| {
            let a = if k % 3 == 0 { next() % 100_000 } else { next() };
            [a, next(), (next() as u64 % 70) as i64]
        })
        .collect();
    run(
        "[bitAnd(v[0], v[1]), bitOr(v[0], v[1]), bitXor(v[0], v[1]), shiftLeft(v[0], v[2]), shiftRight(v[0], v[2]), wrapMul(v[0], v[1]), hash32(v[0], v[1])]",
        &inputs,
        |[a, b, n], _, answer| {
            let left = a.checked_shl(n as u32).unwrap_or(0);
            let right = a
                .checked_shr(n as u32)
                .unwrap_or(if a < 0 { -1 } else { 0 });
            let expected = [
                a & b,
                a | b,
                a ^ b,
                left,
                right,
                a.wrapping_mul(b),
                i64::from(noise_bits(a, b)),
            ];
            assert_eq!(answer, expected.map(Int), "{a} {b} {n}");
        },
    );
}

#[test]
fn noise_and_glyph_index_match_the_recipient_intro() {
    let mut next = generator(5);
    let inputs: Vec<_> = (0..10_000)
        .map(|_| {
            [
                (next() % 1_000_000).abs(),
                (next() % 80_000).abs(),
                (next() % 200).abs(),
            ]
        })
        .collect();
    run(
        "[hash32(v[0], v[2]) % 10000 / 10000.0, bitAnd(bitXor(bitXor(wrapMul(v[0], 2654435761), wrapMul(v[1], 40503)), wrapMul(v[2], 97)), 2147483647) % 62]",
        &inputs,
        |[index, tick, salt], values, answer| {
            let bits = index.wrapping_mul(2_654_435_761)
                ^ tick.wrapping_mul(40_503)
                ^ salt.wrapping_mul(97);
            let glyph = (bits & 0x7fff_ffff) % 62;
            let noise = f64::from(noise_bits(index, salt) % 10_000) / 10_000.0;
            assert_eq!(answer.len(), 2);
            let actual = values.double(answer[0]).unwrap();
            assert!(
                (actual - noise).abs() <= 1e-12,
                "{index} {tick} {salt}: {actual} vs {noise}"
            );
            assert_eq!(answer[1], Int(glyph), "{index} {tick} {salt}");
        },
    );
}

#[test]
fn non_integers_give_nil_and_arity_is_checked() {
    run(
        r#"[bitAnd(1.5, 1), bitXor("a", 1), bitOr(2.0, 1), shiftRight(-8, 1), bitAnd(true, 1), hash32(false, 1)]"#,
        &[[0]],
        |_, _, answer| assert_eq!(answer, [Null, Null, Int(3), Int(-4), Null, Null]),
    );
    assert!(compile("Text(str(bitXor(1)))").is_err());
}
