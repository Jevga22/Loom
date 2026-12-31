use loom_shader_program::{
    Coverage, Detail, Expr, Input, Kind, Machine, PathStep, PlacedLayer, Placement, Program, Stmt, Target,
};
use std::fmt::Write;

const SOURCE: &str = "4def79d1f1058af0f3d139b44c582764a3a59552 1365 cases, seed 4\n";

fn recorded() -> Vec<u8> {
    let payload = include_bytes!("recorded.bin").strip_prefix(SOURCE.as_bytes()).expect("the recording of this Swift");
    let (size, compressed) = payload.split_first_chunk().unwrap();
    let size = u32::from_le_bytes(*size) as usize;
    assert!(size <= 8 << 20);
    loom_wire_bytes::inflate_zlib(compressed, size).expect("the recorded answers")
}

fn text<'a>(rest: &mut &'a [u8]) -> &'a [u8] {
    let (size, after) = rest.split_first_chunk().unwrap();
    let (text, after) = after.split_at(u32::from_le_bytes(*size) as usize);
    *rest = after;
    text
}

fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))
}

fn put(line: &mut String, value: f32) {
    if value.is_nan() {
        line.push_str(" nan");
    } else {
        write!(line, " {}", value.to_bits()).unwrap();
    }
}

fn cpu(p: &Program, rounds: usize) -> Result<(f64, String), String> {
    let mut machine = Machine::<8>::new(p)?;
    let mut result = String::new();
    let mut state = 0x79120acu32;
    let edge = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        0.,
        -0.,
        0.5,
        -0.5,
        1.5,
        -2.5,
        3e9,
        -3e9,
        f32::from_bits(71362),
        4294967296.,
        7.,
        -7.,
        33.,
        f32::from_bits(1),
        -f32::from_bits(1),
        f32::MAX,
        -f32::MAX,
        -1.,
        1.,
        f32::MIN_POSITIVE,
        f32::from_bits(0xffc00012),
    ];
    let mut number = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        ((state as i32) >> 8) as f32 / 1048576.
    };
    let mut samples = 0u64;
    for j in 0..rounds {
        for &input in Input::ALL {
            let n = input.ty().components();
            let mut values = [0.; 9];
            for x in &mut values[..n] {
                *x = number()
            }
            machine.set(input, &values[..n]);
        }
        for i in 0..8 {
            machine.set_argument(i, std::array::from_fn(|_| number()))
        }
        if p.kind == Kind::Place {
            for v in machine.place().ok_or("place")? {
                put(&mut result, v);
            }
            continue;
        }
        let mut x = [0.; 8];
        let mut y = [0.; 8];
        for i in 0..4 {
            if j < 4 {
                x[i] = number();
                y[i] = number();
            } else {
                let k = (j - 4) * 4 + i;
                x[i] = edge[k % edge.len()];
                y[i] = edge[k / edge.len() % edge.len()]
            }
        }
        for i in 0..4 {
            x[7 - i] = x[i];
            y[7 - i] = y[i];
        }
        machine.set_lanes(Input::Position, &[x, y]);
        machine.set_lanes(Input::Color, &[y, x, y.map(|v| 0. - v), x]);
        let mask: u32 = match j {
            1 => 5,
            2 => 10,
            _ => 15,
        };
        let lanes = mask | (mask.reverse_bits() >> 24);
        let v = machine.run_with(lanes, &mut |tex, uv, detail| {
            samples += 1;
            let level = if let Detail::Level(level) = detail { level } else { 0.25 };
            [uv[0], uv[1] * 0.5, level, tex as u8 as f32 + 1.]
        });
        for i in 0..4 {
            if mask & (1 << i) != 0 {
                for channel in v {
                    if channel[i].to_bits() != channel[7 - i].to_bits() {
                        return Err("lane order changed shader result".into());
                    }
                    put(&mut result, channel[i]);
                }
            }
        }
    }
    if !samples.is_multiple_of(2) {
        return Err("asymmetric sampler count".into());
    }
    write!(result, " {}", samples / 2).unwrap();
    Ok((machine.cost(), result.trim_start().into()))
}

fn picture(p: &Program) -> String {
    let (width, height) = (128u16, 96u16);
    let mut machine = Machine::<8>::new(p).unwrap();
    machine.set(Input::Size, &[width.into(), height.into()]);
    machine.set(Input::TargetSize, &[width.into(), height.into()]);
    machine.set(Input::Scale, &[1.]);
    machine.set(Input::Time, &[0.125]);
    for (i, first) in [0.15, 0.3, 0.45000002, 0.6].into_iter().enumerate() {
        machine.set_argument(i, [first, 0.3, 0.7, 1.])
    }
    let mut sum = 0u64;
    for y in 0..height {
        for x in (0..width).step_by(8) {
            let across = [0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5].map(|lane| f32::from(x) + lane);
            machine.set_lanes(Input::Position, &[across, [f32::from(y) + 0.5; 8]]);
            let pixels = machine.run(u32::MAX);
            sum += pixels.as_flattened().iter().map(|channel| u64::from(channel.to_bits())).sum::<u64>();
        }
    }
    sum.to_string()
}

fn placed(p: &[Program]) -> String {
    let mut results = Vec::new();
    let (width, height) = (67, 35);
    let size = [67., 35.];
    let mut placer = Machine::<8>::new(&p[0]).unwrap();
    let mut layer = PlacedLayer::new(width, height).unwrap();
    let mut dense = vec![[0.; 4]; width * height];
    let mut coverage = Coverage::new(width, height, size).unwrap();
    let cases = [
        (1, 1, [[65., 34., 4., 0.], [1., 0., 0., 1.], [0., 0., 0., 1.]]),
        (2, 4, [[31., 31., 26., 0.7], [0.75, 0.25, 2., 0.6], [4., -7., 0.15, 1.]]),
        (1, 3, [[66.2, 34., 17., 0.3], [3., 0.75, -0.5, 1.5], [-2., -1., 0.2, 2.]]),
        (2, 2, [[-2., 4., 17., -0.4], [0.25, 0.125, 0.75, -0.5], [5., 1., 0.2, 1.]]),
        (1, 1, [[33., 17., 100., 0.], [0.125, -0.25, 0.5, 0.25], [0., 0., 0., 1.]]),
    ];
    for (which, count, args) in cases {
        let mut f = Machine::<8>::new(&p[which]).unwrap();
        let mut full = [[0.; 4]; 8];
        full[..3].copy_from_slice(&args);
        let ok = coverage.add(&mut placer, count, 0.25, &full);
        let batch = Placement { width, height, size, time: 0.25, count, arguments: &args };
        batch.draw(&mut f, &mut placer, Target::Dense(&mut dense), &mut |_, _, _| [0.; 4]);
        batch.draw(&mut f, &mut placer, Target::Layer(&mut layer), &mut |_, _, _| [0.; 4]);
        let mut pixels = String::new();
        let mut show = |at: usize, pixel: [f32; 4]| {
            let [r, g, b, a] = pixel.map(f32::to_bits);
            writeln!(pixels, "{at} {r} {g} {b} {a}").unwrap();
        };
        layer.for_each_pixel(&mut show);
        dense.iter().enumerate().for_each(|(at, pixel)| show(at, *pixel));
        results.push(format!("{ok} {} {:016x}", layer.allocated_pixels(), hash(pixels.as_bytes())));
    }
    results.join("\n")
}

fn restore_literals(p: &mut Program) {
    fn expr(e: &mut Expr) {
        use Expr::*;
        match e {
            Float(x) => match x.to_bits() {
                0x7f100001 => *x = f32::NAN,
                0x7f100002 => *x = f32::INFINITY,
                0x7f100003 => *x = f32::NEG_INFINITY,
                _ => {}
            },
            Argument(a) | Unary(_, a) | Convert(_, a) | Swizzle(a, _) => expr(a),
            Index(a, b) | Binary(_, a, b) => {
                expr(a);
                expr(b)
            }
            Select(a, b, c) => {
                expr(a);
                expr(b);
                expr(c)
            }
            Call(_, args) | Construct(_, args) | Intrinsic(_, args) => args.iter_mut().for_each(expr),
            Sample(_, uv, lod) => {
                expr(uv);
                if let Some(l) = lod {
                    expr(l)
                }
            }
            _ => {}
        }
    }
    fn block(stmts: &mut [Stmt]) {
        for s in stmts {
            match s {
                Stmt::Assign(_, path, e) => {
                    expr(e);
                    for step in path {
                        if let PathStep::Index(i) = step {
                            expr(i)
                        }
                    }
                }
                Stmt::Branch(c, a, b) => {
                    expr(c);
                    block(a);
                    block(b)
                }
                Stmt::Loop { body, .. } => block(body),
                Stmt::Result(Some(e)) => expr(e),
                _ => {}
            }
        }
    }
    p.global_values.iter_mut().flatten().for_each(expr);
    for f in &mut p.functions {
        block(&mut f.body)
    }
}

fn cost_before_paid_samples(program: &Program, metal: &str, cost: f64, swift: f64) -> f64 {
    let extra = cost - swift;
    let pays = program.kind == Kind::Material && metal.contains(".sample");
    if pays && extra >= 200. && extra % 200. == 0. { swift } else { cost }
}

fn before_density(wgsl: &str) -> String {
    let covered = "fn loom_covered(color: vec4<f32>) -> vec4<f32> {\n    let shown = clamp(color, vec4<f32>(0.0), vec4<f32>(1.0));\n    return min(shown, vec4<f32>(shown.a));\n}\n\n";
    let corners =
        "    return LoomVertexOut(vec4<f32>(corner * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0));\n";
    let placed = "    let pixels = u.origin + corner * u.size * u.scale;\n    let clip = pixels / max(u.targetSize, vec2<f32>(1.0)) * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);\n    return LoomVertexOut(vec4<f32>(clip, 0.0, 1.0));\n";
    let shared = wgsl
        .replace("    density: vec2<f32>,\n", "")
        .replace("u.density", "u.scale")
        .replace(covered, "")
        .replace(corners, placed);
    let line = |line: &str| match line.split_once("return loom_covered(") {
        Some((indent, color)) => format!("{indent}return {};\n", color.strip_suffix(");").unwrap()),
        None => format!("{line}\n"),
    };
    shared.lines().map(line).collect()
}

fn runs(program: &Program, rounds: usize, swift_cost: &str) -> String {
    let (metal, wgsl) = (program.metal_source("s").unwrap(), before_density(&program.wgsl_source().unwrap()));
    let (cost, run) = cpu(program, rounds).unwrap_or_else(|error| (0., format!("!{error}")));
    let swift = f64::from_bits(u64::from_str_radix(swift_cost, 16).unwrap());
    let cost = cost_before_paid_samples(program, &metal, cost, swift).to_bits();
    let [encoded, metal, wgsl, run] =
        [program.encode().unwrap(), metal.into(), wgsl.into(), run.into()].map(|bytes| hash(&bytes));
    format!("{encoded:016x} {metal:016x} {wgsl:016x} {rounds} {cost:x} {run:016x}")
}

fn answer(kind: u8, input: &[u8], expected: &str) -> String {
    if kind == b'p' {
        let mut rest = input;
        let programs: Vec<_> = (0..3).map(|_| Program::decode(text(&mut rest)).unwrap()).collect();
        return placed(&programs);
    }
    let mut program = match if kind == b'b' { Program::decode_bundled(input) } else { Program::decode(input) } {
        Ok(program) => program,
        Err(error) => return error,
    };
    if kind == b'g' {
        return picture(&program);
    }
    let work = program.work().unwrap().to_bits();
    match kind {
        b'!' | b'd' => format!("{work:x} {:016x}", hash(&program.encode().unwrap())),
        b'm' | b'n' => {
            restore_literals(&mut program);
            runs(&program, 12, expected.split(' ').nth(4).unwrap())
        }
        _ => {
            let mut fields = expected.split(' ').skip(4);
            let rounds = fields.next().unwrap().parse().unwrap();
            format!("{work:x} {}", runs(&program, rounds, fields.next().unwrap()))
        }
    }
}

fn check(kinds: &[u8], count: usize) {
    let recorded = recorded();
    let mut rest = &recorded[..];
    let mut asked = 0;
    while let Some((&kind, after)) = rest.split_first() {
        rest = after;
        let input = text(&mut rest);
        let expected = std::str::from_utf8(text(&mut rest)).unwrap();
        if kinds.contains(&kind) {
            assert_eq!(answer(kind, input, expected), expected, "{} {}", char::from(kind), input.escape_ascii());
            asked += 1;
        }
    }
    assert_eq!(asked, count);
}

#[test]
fn programs_are_read_written_and_run_as_by_the_last_swift() {
    check(b"abdm!", 982);
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn programs_with_sines_and_powers_sprites_and_pictures_answer_as_the_last_swift() {
    check(b"snpg", 383);
}
