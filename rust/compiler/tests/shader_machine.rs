#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use loom_compiler::shader::compile;
use loom_shader_program::{Input, Machine, Placement, Target};

fn machine(source: &str) -> Machine<4> {
    Machine::<4>::new(&compile(source, "s").unwrap()).unwrap()
}

fn run_one(m: &mut Machine<4>) -> [f32; 4] {
    let out = m.run(1);
    [out[0][0], out[1][0], out[2][0], out[3][0]]
}

fn four(m: &mut Machine<4>, p: [[f32; 2]; 4], mask: u32) -> [[f32; 4]; 4] {
    m.set_lanes(
        Input::Position,
        &[[p[0][0], p[1][0], p[2][0], p[3][0]], [p[0][1], p[1][1], p[2][1], p[3][1]]],
    );
    let c = m.run(mask);
    std::array::from_fn(|i| [c[0][i], c[1][i], c[2][i], c[3][i]])
}

fn assert_same(a: f32, b: f32, message: &str) {
    assert!(a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()), "{message}: {a} is not {b}");
}

fn whole(v: f32) -> i32 {
    if v.is_nan() { 0 } else { v.clamp(-2_147_483_648.0, 2_147_483_520.0) as i32 }
}

fn positive(v: f32) -> u32 {
    if v.is_nan() { 0 } else { v.clamp(0.0, 4_294_967_040.0) as u32 }
}

fn check(text: &str, expected: impl Fn(f32, f32) -> f32) {
    let values: [f32; 16] = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        0.0,
        -0.0,
        0.5,
        -0.5,
        1.5,
        -2.5,
        3e9,
        -3e9,
        1e-40,
        4_294_967_296.0,
        7.0,
        -7.0,
        33.0,
    ];
    let mut m = machine(&format!("LOOM_FILL(s) {{ float a = position.x, b = position.y; return half4({text}, 0, 0, 1); }}"));
    for b in values {
        for at in (0..values.len()).step_by(4) {
            let p = [
                [values[at], b],
                [values[at + 1], values[(at + 1) % 5]],
                [values[at + 2], b],
                [values[at + 3], values[(at + 3) % 5]],
            ];
            let colors = four(&mut m, p, 15);
            for i in 0..4 {
                assert_same(colors[i][0], expected(p[i][0], p[i][1]), &format!("{text} for {:?}", p[i]));
            }
            m.set(Input::Position, &[p[2][0], p[2][1]]);
            assert_same(run_one(&mut m)[0], expected(p[2][0], p[2][1]), &format!("{text} alone for {:?}", p[2]));
        }
    }
}

fn built_in_corpus() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = fs::read_to_string(root.join("Sources/LoomUI/Shaders/LoomShaders.metal")).unwrap();
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut depth: isize = 0;
    for line in text.replace("\r\n", "\n").split('\n') {
        if depth == 0 && current.is_empty() && (line.starts_with('#') || line.trim().is_empty()) {
            continue;
        }
        current.push_str(line);
        current.push('\n');
        depth += line.bytes().filter(|&b| b == b'{').count() as isize;
        depth -= line.bytes().filter(|&b| b == b'}').count() as isize;
        if depth == 0 && (line.contains('}') || line.ends_with(';')) {
            chunks.push(std::mem::take(&mut current));
        }
    }
    let helpers: Vec<&String> = chunks
        .iter()
        .filter(|c| c.starts_with("static ") || c.starts_with("constant "))
        .collect();
    chunks
        .iter()
        .filter_map(|chunk| {
            if !chunk.starts_with("LOOM_") {
                return None;
            }
            let open = chunk.find('(')?;
            let close = chunk.find(')')?;
            let name = chunk[open + 1..close].to_owned();
            let mut source = String::new();
            for &h in &helpers {
                let delim = if h.starts_with("constant ") { '[' } else { '(' };
                let Some(paren) = h.find(delim) else { continue };
                let used = if h.starts_with("constant ") {
                    let helper_name = h[..paren].split(' ').rfind(|s| !s.is_empty()).unwrap_or("_");
                    chunk.contains(helper_name)
                } else {
                    let helper_name = h[..paren].split(' ').rfind(|s| !s.is_empty()).unwrap_or("");
                    let needle = format!("{helper_name}(");
                    chunk.contains(&needle)
                        || helpers.iter().any(|&other| {
                            if other == h || !other.contains(&needle) {
                                return false;
                            }
                            let end = other.find('(').unwrap_or(other.len());
                            let other_name = other[..end].split(' ').rfind(|s| !s.is_empty()).unwrap_or("_");
                            chunk.contains(&format!("{other_name}("))
                        })
                };
                if used {
                    source.push_str(h);
                }
            }
            source.push_str(chunk);
            Some((name, source))
        })
        .collect()
}

#[test]
fn the_cost_counts_every_statement_and_call() {
    let cost = |body: &str| {
        machine(&format!(
            "static float4 keep(float4 v) {{ return v; }} LOOM_FILL(s) {{ float4 a = 1, b = 0; bool on = true; {body} return half4(a); }}"
        ))
        .cost()
    };
    let empty = cost("");
    let line = "a = b; b = a; if (on) { a = b; } ";
    assert!(cost(line) - empty >= 16.0);
    assert!(cost(&format!("for (int i = 0; i < 1000; i++) {{ {line} }}")) - empty >= 16_000.0);
    assert!(cost("for (int i = 0; i < 1000; i++) { a = keep(b); }") - empty >= 10_000.0);
    let identity = "float4x4 m = float4x4(float4(1, 0, 0, 0), float4(0, 1, 0, 0), float4(0, 0, 1, 0), float4(0, 0, 0, 1)); ";
    let made = cost(identity);
    assert!(cost(&format!("{identity}m = m * m;")) - made >= 64.0);
    assert!(cost(&format!("{identity}a.x = determinant(m);")) - made >= 100.0);
}

#[test]
fn constant_vectors_stay_the_same_while_their_copies_change() {
    let mut m = machine(
        r#"static float4 mixed(float2 p) {
            float4 v = float4(1, 2, 3, 4);
            v.x = v.w;
            v.w = p.y;
            v.yz = v.zy * float2(2, 0.5);
            return v;
        }
        LOOM_FILL(s) {
            float4 sum = 0;
            for (int i = 0; i < 3; i++) {
                float3 step = float3(0.5);
                step.y += position.x;
                step.x = step.y;
                sum += float4(step, 1) + mixed(position.yx);
            }
            return half4(sum);
        }"#,
    );
    m.set_lanes(Input::Position, &[[0.0, 1.0, 2.0, 3.0], [9.0; 4]]);
    for _ in 0..2 {
        let made = m.run(15);
        assert_eq!(made[0], [13.5, 16.5, 19.5, 22.5]);
        assert_eq!(made[1], [19.5, 22.5, 25.5, 28.5]);
        assert_eq!(made[2], [4.5; 4]);
        assert_eq!(made[3], [3.0, 6.0, 9.0, 12.0]);
    }
}

#[test]
fn the_determinant_of_four_columns() {
    let mut m = machine("LOOM_FILL(s) { return half4(determinant(float4x4(u.args[0], u.args[1], u.args[2], u.args[3]))); }");
    let cases = [
        ([[1.0, 2.0, 3.0, 4.0], [5.0, 6.0, 7.0, 8.0], [2.0, 6.0, 4.0, 8.0], [3.0, 1.0, 1.0, 2.0]], 72.0_f32),
        ([[2.0, 0.0, 0.0, 0.0], [0.0, 3.0, 0.0, 0.0], [0.0, 0.0, 4.0, 0.0], [0.0, 0.0, 0.0, 5.0]], 120.0),
        ([[0.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]], -1.0),
    ];
    for (columns, expected) in cases {
        for (i, col) in columns.into_iter().enumerate() {
            m.set_argument(i, col);
        }
        assert!((run_one(&mut m)[0] - expected).abs() <= 0.001);
    }
}

#[test]
fn control_flow_calls_and_arrays() {
    let mut m = machine(
        r#"constant float weights[4] = {1, 2, 3, 4};
        static float twice(float x) { return x * 2; }
        static float pick(int i) { const float local[3] = {10, 20, 30}; return local[i]; }
        LOOM_FILL(s) {
            float sum = 0;
            for (int i = 0; i < 10; i++) {
                if (i == 1) { continue; }
                if (i == 4) { break; }
                sum += weights[i];
            }
            float3 v = float3(1, 2, 3);
            v.zx = v.xz;
            float2x2 m = float2x2(float2(1, 2), float2(3, 4));
            float2 w = m * float2(1, 1);
            return half4(sum, twice(twice(v.x)) + pick(7), w.x + w.y, position.x + u.args[1].y);
        }"#,
    );
    m.set(Input::Position, &[5.0, 6.0]);
    m.set_argument(1, [0.0, 0.5, 0.0, 0.0]);
    assert_eq!(run_one(&mut m), [8.0, 42.0, 10.0, 5.5]);
}

#[test]
fn work_counts_loops_calls_and_the_costlier_branch() {
    let work = |source: &str| compile(source, "s").unwrap().work().unwrap();
    let looped = |count: usize, body: &str| {
        format!("LOOM_FILL(s) {{ float sum = 0; for (int i = 0; i < {count}; i++) {{ {body} }} return half4(sum); }}")
    };
    let one = work(&looped(1, "sum += 1;"));
    let ten = work(&looped(10, "sum += 1;"));
    let more = work(&looped(100, "sum += 1;"));
    assert!(ten > one);
    assert!(((more - ten) - 10.0 * (ten - one)).abs() <= 0.001);
    let inside = "if (sum > 1.0) { sum += sin(sum) * cos(sum); } else { sum += 1; }";
    assert_eq!(
        work(&looped(8, inside)),
        work(&looped(8, &inside.replace("sum += 1;", "sum += 2 * sum;")))
    );
    let called = "static float wave(float x) { float sum = 0; for (int i = 0; i < 1000; i++) { sum += sin(x); } return sum; }\n";
    assert!(work(&format!("{called}{}", looped(1000, "sum += wave(sum);"))) > 1e6);
}

#[test]
fn open_loops_stop_at_their_bound_or_the_limit() {
    let cases: &[(&str, &[(f32, f32)])] = &[
        ("for (int i = 0; i < n; i++) { a += 1; }", &[(0.0, 0.0), (-3.0, 0.0), (5.0, 5.0), (1024.0, 1024.0), (5000.0, 1024.0)]),
        ("for (int i = -n; i <= n; i++) { if (i == 0) { continue; } a += 1; }", &[(0.0, 0.0), (4.0, 8.0), (-1.0, 0.0)]),
        ("for (int i = n; i > 0; i -= 3) { a += float(i); }", &[(10.0, 22.0), (0.0, 0.0)]),
        ("for (int i = 0; i < 20 && a < float(n); i += 2) { a += float(i); }", &[(5.0, 6.0), (1000.0, 90.0)]),
        ("for (uint i = 7u; i < uint(n); i++) { if (i == 9u) { break; } a += float(i); }", &[(8.0, 7.0), (100.0, 15.0), (3.0, 0.0)]),
        ("for (int i = 0; i < min(n, 6); i++) { for (int k = i; k < min(n, 90); k++) { a += 1; } }", &[(3.0, 6.0), (6.0, 21.0)]),
        ("int r = n > 4 ? -1 : 4; for (int y = -r; y <= r; y++) { for (int x = -r; x <= r; x++) { a += 1; } }", &[(3.0, 81.0), (9.0, 0.0)]),
        ("for (int i = 0; i < 9; i++) { for (int k = 0; k < i + 1; k++) { a += 1; } }", &[(0.0, 45.0)]),
        ("int i = 4; for (int i = 0; i < 5 - i; i++) { a += 1; }", &[(0.0, 3.0)]),
    ];
    for &(loop_code, values) in cases {
        let mut m = machine(&format!("LOOM_FILL(s) {{ float a = 0; int n = int(u.args[0].x); {loop_code} return half4(a); }}"));
        for &(n, expected) in values {
            m.set_argument(0, [n, 0.0, 0.0, 0.0]);
            assert_eq!(run_one(&mut m)[0], expected, "{loop_code} {n}");
        }
    }
}

#[test]
fn vectors_are_compared_by_component() {
    let cases = [
        ("float4(any(p < 0.0) ? 1 : 0, all(p < 9.0) ? 1 : 0, any(p.xy > p.yx) ? 1 : 0, all(p == p) ? 1 : 0)", [1.0, 1.0, 1.0, 1.0]),
        ("float4(any(p > 9.0) ? 1 : 0, all(p >= 0.0) ? 1 : 0, all(p.xy != p.xy) ? 1 : 0, any(!(p < 9.0)) ? 1 : 0)", [0.0, 0.0, 0.0, 0.0]),
        ("select(p, -p, p < 0.0)", [3.0, 2.0, 7.0, 0.5]),
        ("select(p, 1.0, p > 2.5 || p < -1.0)", [1.0, 2.0, 1.0, 0.5]),
        ("select(p, float4(8), p.x > p.y && true)", [8.0, 8.0, 8.0, 8.0]),
        ("float4(p.xy * float2x2(p.xy, p.zw), float2x2(p.xy, p.zw) * p.xy)", [13.0, -20.0, -5.0, 7.0]),
        ("float4(uint4(17, 18, 19, 20) % 5u)", [2.0, 3.0, 4.0, 0.0]),
        ("float4(7 - int4(1, 2, 3, 4) * 2)", [5.0, 3.0, 1.0, -1.0]),
        ("float4(int4(3) << 2)", [12.0, 12.0, 12.0, 12.0]),
        ("float4(int4(-7, 7, -8, 5) % 5)", [-2.0, 2.0, -3.0, 0.0]),
        ("float4(-17 % int4(5, -5, 3, 17))", [-2.0, -2.0, -2.0, 0.0]),
        ("select(float4(1), float4(2), p / 0.0 * 0.0 == p / 0.0 * 0.0)", [1.0, 1.0, 1.0, 1.0]),
        ("select(float4(1), float4(2), p / 0.0 * 0.0 != p)", [2.0, 2.0, 2.0, 2.0]),
        ("float4(any(p / 0.0 * 0.0 < 1.0) ? 1 : 0, all(!(p / 0.0 * 0.0 >= 1.0)) ? 1 : 0, 0, 0)", [0.0, 1.0, 0.0, 0.0]),
        ("float4(any(int2(position) % 2 == 1) ? 1 : 0, all(int2(position) % 2 == 1) ? 1 : 0, any(true) ? 1 : 0, all(false) ? 1 : 0)", [1.0, 0.0, 1.0, 0.0]),
    ];
    for (value, expected) in cases {
        let mut m = machine(&format!("LOOM_FILL(s) {{ float4 p = float4(3, 2, -7, 0.5); return half4({value}); }}"));
        m.set(Input::Position, &[5.0, 6.0]);
        assert_eq!(run_one(&mut m), expected, "{value}");
    }
}

#[test]
fn integers_wrap_like_the_gpu() {
    let mut m = machine(
        r#"LOOM_FILL(s) {
            uint h = 4000000000u * 3u;
            int d = 7 / (int(position.x) - 5);
            int r = -7 % 3;
            uint shifted = 1u << 33;
            return half4(float(h % 1000u), float(d), float(r), float(shifted));
        }"#,
    );
    m.set(Input::Position, &[5.0, 0.0]);
    let out = run_one(&mut m);
    assert_eq!(out[0], (4_000_000_000_u32.wrapping_mul(3) % 1000) as f32);
    assert_eq!(out[1], 7.0);
    assert_eq!(out[2], -1.0);
    assert_eq!(out[3], 2.0);
}

#[test]
fn four_points_that_take_different_ways_match_the_plain_algorithm() {
    let mut m = machine(
        r#"static float climb(float x) {
            if (x > 5) { return 100; }
            for (int i = 0; i < 8; i++) { if (i == int(x)) { return float(i) * 10; } }
            return -1;
        }
        LOOM_FILL(s) {
            float sum = 0;
            int last = -1;
            for (int i = 0; i < 40; i++) {
                if (i % 3 == int(position.x) % 3) { continue; }
                if (float(i) > position.y) { break; }
                for (int k = 0; k < 4; k++) { if (k > i || sum > 60) { break; } sum += 1; }
                last = i;
            }
            float list[4] = {1, 2, 3, 4};
            list[int(position.x) - 1] = sum;
            float2 turned = position;
            turned.yx = turned;
            float4 v = float4(list[0], list[1], list[2], list[3]);
            if (position.y > 20 && position.x < 3) { v.zyx = v.xyz; } else if (last < 0) { return half4(-5); }
            return half4(sum, climb(position.x) + turned.x * 0.5, v[int(position.y) - 2], sum > 30 ? float(last) : v.x);
        }"#,
    );
    let plain = |p: [f32; 2]| -> [f32; 4] {
        let mut sum = 0.0_f32;
        let mut last = -1_i32;
        for i in 0..40_i32 {
            if i % 3 == (p[0] as i32) % 3 {
                continue;
            }
            if i as f32 > p[1] {
                break;
            }
            for k in 0..4_i32 {
                if k > i || sum > 60.0 {
                    break;
                }
                sum += 1.0;
            }
            last = i;
        }
        let mut list = [1.0_f32, 2.0, 3.0, 4.0];
        list[(p[0] as i32 - 1).clamp(0, 3) as usize] = sum;
        let mut v = list;
        if p[1] > 20.0 && p[0] < 3.0 {
            v = [v[2], v[1], v[0], v[3]];
        } else if last < 0 {
            return [-5.0; 4];
        }
        let climbed = if p[0] > 5.0 { 100.0 } else { (p[0] as i32) as f32 * 10.0 };
        let end = if sum > 30.0 { last as f32 } else { v[0] };
        [sum, climbed + p[1] * 0.5, v[(p[1] as i32 - 2).clamp(0, 3) as usize], end]
    };
    let points: Vec<[f32; 2]> = (0..400)
        .map(|i| [(i * 7 % 13) as f32 * 0.5, (i * 11 % 83) as f32 * 0.5])
        .collect();
    for at in (0..points.len()).step_by(4) {
        let p = [points[at], points[at + 1], points[at + 2], points[at + 3]];
        let mask = if at % 16 == 0 { ((at / 16) % 16) as u32 } else { 15 };
        let colors = four(&mut m, p, mask);
        for i in 0..4 {
            if mask & (1 << i) != 0 {
                assert_eq!(colors[i], plain(p[i]), "{:?}", p[i]);
            }
        }
        m.set(Input::Position, &[p[1][0], p[1][1]]);
        assert_eq!(run_one(&mut m), plain(p[1]));
    }
}

#[test]
fn points_return_from_nested_loops_at_different_times() {
    let mut m = machine(
        r#"LOOM_FILL(s) {
            for (int i = 0; i < 6; i++) {
                for (int k = 0; k < 5; k++) {
                    if (k > int(position.x)) { return half4(float(i), float(k), 0, 1); }
                    if (i * 5 + k > int(position.y)) { return half4(float(i), float(k), 1, 1); }
                }
            }
            return half4(-1);
        }"#,
    );
    let colors = four(&mut m, [[1.0, 90.0], [9.0, 13.0], [9.0, 90.0], [3.0, 2.0]], 15);
    assert_eq!(colors, [[0.0, 2.0, 0.0, 1.0], [2.0, 4.0, 1.0, 1.0], [-1.0; 4], [0.0, 3.0, 1.0, 1.0]]);
}

#[test]
fn calls_in_conditions_run_for_the_points_that_need_them() {
    let mut m = machine(
        r#"static float half_of(float x) { if (x < 0) { return -1; } for (int i = 0; i < 9; i++) { if (float(i) * 2 >= x) { return float(i); } } return 9; }
        LOOM_FILL(s) {
            float x = position.x;
            bool both = x > 2 && half_of(x) > 2;
            bool one = x > 6 || half_of(x) == 1;
            return half4(both ? half_of(x) : half_of(-x), one ? 1.0 : 0.0, half_of(both ? 4.0 : x), 1);
        }"#,
    );
    let colors = four(&mut m, [[1.0, 0.0], [3.0, 0.0], [5.0, 0.0], [30.0, 0.0]], 15);
    assert_eq!(colors, [[-1.0, 1.0, 1.0, 1.0], [-1.0, 0.0, 2.0, 1.0], [3.0, 0.0, 2.0, 1.0], [9.0, 1.0, 2.0, 1.0]]);
}

#[test]
fn a_placed_sprite_covers_exactly_its_pixels() {
    let mut fragment = Machine::<8>::new(&compile(
        "LOOM_INSTANCE(dot) { return half4(instance.uv.x, instance.uv.y, position.x * 0.1, 1); }",
        "dot",
    ).unwrap()).unwrap();
    let mut placer = Machine::<8>::new(&compile(
        "LOOM_PLACE(spot) { return float4x4(float4(u.args[0].xy, u.args[0].z, 0), float4(0), float4(0), float4(1, 0, 0, 0)); }",
        "spot",
    ).unwrap()).unwrap();
    for (x, y, side) in [
        (8.3_f32, 3.0_f32, 7.0_f32),
        (0.2, 5.6, 5.0),
        (5.0, 3.0, 1.2),
        (5.0, 3.0, 40.0),
        (5.0, 3.0, 3.0),
        (1e20, 3.0, 7.0),
        (-1e20, 3.0, 7.0),
        (3e38, 3.0, 3e38),
        (5.0, 3.0, 1e30),
    ] {
        let mut color = vec![[0.0_f32; 4]; 60];
        let arguments = [[x, y, side, 0.0]];
        let batch = Placement { width: 10, height: 6, size: [10.0, 6.0], time: 0.0, arguments: &arguments, count: 1 };
        batch.draw(&mut fragment, &mut placer, Target::Dense(&mut color), &mut |_, _, _| [0.0; 4]);
        for row in 0..6 {
            for column in 0..10 {
                let px = column as f32 + 0.5;
                let u = (px - x) / side + 0.5;
                let v = (row as f32 + 0.5 - y) / side + 0.5;
                let is_inside = u >= 0.0 && u < 1.0 && v >= 0.0 && v < 1.0;
                assert_eq!(
                    color[row * 10 + column],
                    if is_inside { [u, v, px * 0.1, 1.0] } else { [0.0; 4] },
                    "{column}, {row}, side {side}"
                );
            }
        }
    }
}

#[test]
fn every_point_keeps_special_values() {
    let fmin = |a: f32, b: f32| if b < a { b } else { a };
    let fmax = |a: f32, b: f32| if b >= a { b } else { a };
    check("-a", |a, _| -a);
    check("a - b", |a, b| a - b);
    check("a / b", |a, b| a / b);
    check("abs(a)", |a, _| a.abs());
    check("min(a, b)", fmin);
    check("max(a, b)", fmax);
    check("clamp(a, b, 2.0)", |a, b| fmin(fmax(a, b), 2.0));
    check("saturate(a)", |a, _| fmin(fmax(a, 0.0), 1.0));
    check("sign(a)", |a, _| if a > 0.0 { 1.0 } else if a < 0.0 { -1.0 } else { 0.0 });
    check("floor(a)", |a, _| a.floor());
    check("ceil(a)", |a, _| a.ceil());
    check("trunc(a)", |a, _| a.trunc());
    check("round(a)", |a, _| a.round());
    check("fract(a)", |a, _| a - a.floor());
    check("sqrt(a)", |a, _| a.sqrt());
    check("step(a, b)", |a, b| if b < a { 0.0 } else { 1.0 });
    check("mix(a, b, 0.25)", |a, b| a + (b - a) * 0.25);
    check("fmod(a, b)", |a, b| a - b * (a / b).trunc());
    check("sin(a)", |a, _| a.sin());
    check("pow(a, b)", |a, b| a.powf(b));
    check("atan2(a, b)", |a, b| a.atan2(b));
    check("smoothstep(a, b, 1.0)", |a, b| {
        let t = fmin(fmax((1.0 - a) / (b - a), 0.0), 1.0);
        t * t * (3.0 - 2.0 * t)
    });
    check("a < b ? a : b", |a, b| if a < b { a } else { b });
    check("a >= b ? 1.0 : 0.0", |a, b| if a >= b { 1.0 } else { 0.0 });
    check("a != b ? 1.0 : 0.0", |a, b| if a != b { 1.0 } else { 0.0 });
    check("a > 0 && b > 0 ? 1.0 : 0.0", |a, b| if a > 0.0 && b > 0.0 { 1.0 } else { 0.0 });
    check("a > 0 || b > 0 ? 1.0 : 0.0", |a, b| if a > 0.0 || b > 0.0 { 1.0 } else { 0.0 });
}

#[test]
fn every_point_keeps_special_integers() {
    check("float(int(a))", |a, _| whole(a) as f32);
    check("float(uint(a))", |a, _| positive(a) as f32);
    check("float(int(a) / int(b))", |a, b| {
        let (x, y) = (whole(a), whole(b));
        (if y == 0 || (y == -1 && x == i32::MIN) { x } else { x / y }) as f32
    });
    check("float(int(a) % int(b))", |a, b| {
        let (x, y) = (whole(a), whole(b));
        (if y == 0 || y == -1 { 0 } else { x % y }) as f32
    });
    check("float(uint(a) / uint(b))", |a, b| {
        let (x, y) = (positive(a), positive(b));
        (if y == 0 { x } else { x / y }) as f32
    });
    check("float(int(a) * int(b))", |a, b| whole(a).wrapping_mul(whole(b)) as f32);
    check("float(int(a) + int(b))", |a, b| whole(a).wrapping_add(whole(b)) as f32);
    check("float(int(a) >> int(b))", |a, b| (whole(a) >> (whole(b) & 31)) as f32);
    check("float(uint(a) << uint(b))", |a, b| (positive(a) << (positive(b) & 31)) as f32);
    check("float(abs(int(a)))", |a, _| whole(a).wrapping_abs() as f32);
    check("float(max(uint(a), uint(b)))", |a, b| positive(a).max(positive(b)) as f32);
}

#[test]
fn pictures_are_read_only_for_points_that_need_them() {
    let mut m = machine(
        r#"LOOM_FILL(s) {
            half4 c = half4(0);
            if (position.x > 1) { c = inputs.sample0(position); }
            return c;
        }"#,
    );
    let p = [[0.0, 9.0], [5.0, 1.0], [6.0, 2.0], [7.0, 3.0]];
    m.set_lanes(Input::Position, &[[0.0, 5.0, 6.0, 7.0], [9.0, 1.0, 2.0, 3.0]]);
    let mut read = Vec::new();
    let out = m.run_with(0b1011, &mut |_, uv, _| {
        read.push(uv);
        [uv[0], uv[1], 3.0, 4.0]
    });
    let colors: [[f32; 4]; 4] = std::array::from_fn(|i| [out[0][i], out[1][i], out[2][i], out[3][i]]);
    assert_eq!(read, [p[1], p[3]]);
    assert_eq!(colors[0], [0.0; 4]);
    assert_eq!([colors[1], colors[3]], [[5.0, 1.0, 3.0, 4.0], [7.0, 3.0, 3.0, 4.0]]);
}

#[test]
fn built_in_corpus_runs_on_the_cpu() {
    for (name, source) in built_in_corpus() {
        let Ok(program) = compile(&source, &name) else { continue };
        let mut m = Machine::<8>::new(&program).unwrap();
        m.set(Input::Size, &[64.0, 32.0]);
        m.set(Input::Scale, &[2.0]);
        m.set(Input::Time, &[0.5]);
        for i in 0..8 {
            m.set_argument(i, [0.3, 0.6, 0.9, 1.0]);
        }
        for y in (0..32).step_by(7) {
            for x in (0..64).step_by(9) {
                m.set(Input::Position, &[x as f32, y as f32]);
                m.set(Input::Color, &[0.2, 0.4, 0.6, 1.0]);
                let out = m.run_with(1, &mut |_, uv, _| [uv[0], uv[1], 0.0, 1.0]);
                assert!(!out[0][0].is_nan() && !out[3][0].is_nan(), "{name} {x},{y}");
            }
        }
    }
}
