#![forbid(unsafe_code)]

use loom_shader_program::*;

struct Dice {
    s: u64,
}

impl Dice {
    fn new(seed: u64) -> Self {
        let mut dice = Self { s: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1 };
        for _ in 0..4 {
            let _ = dice.next();
        }
        dice
    }

    fn next(&mut self) -> u64 {
        self.s ^= self.s << 13;
        self.s ^= self.s >> 7;
        self.s ^= self.s << 17;
        self.s.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 20) % (n.max(1) as u64)) as usize
    }

    fn pick<T: Copy>(&mut self, a: &[T]) -> T {
        a[self.below(a.len())]
    }

    fn number(&mut self) -> f32 {
        match self.below(12) {
            0 => 0.0,
            1 => -0.0,
            2 => self.pick(&[
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NAN,
                1e-40,
                3e38,
                -3e38,
                2_147_483_648.0,
                4_294_967_296.0,
                -1.0,
            ]),
            3 => self.below(9) as f32 - 4.0,
            4 => self.below(1000) as f32 * 0.5,
            _ => ((self.next() as i64) >> 40) as f32 / (1_u32 << 21) as f32,
        }
    }
}

struct Maker {
    dice: Dice,
    kind: Kind,
    values: Vec<Vec<Expr>>,
    globals: Vec<Type>,
    functions: Vec<Function>,
    locals: Vec<Type>,
    loops: Vec<usize>,
    is_entry: bool,
    returns: Type,
}

impl Maker {
    const TYPES: [Type; 13] = [
        Type::FLOAT,
        Type::FLOAT2,
        Type::FLOAT3,
        Type::FLOAT4,
        Type::INT,
        Type::UINT,
        Type::BOOL,
        Type::vector(Scalar::Int, 2),
        Type::vector(Scalar::Int, 3),
        Type::vector(Scalar::Uint, 4),
        Type::matrix(2),
        Type::matrix(3),
        Type::matrix(4),
    ];

    fn new(seed: u64) -> Self {
        Self {
            dice: Dice::new(seed),
            kind: Kind::Fill,
            values: vec![
                vec![
                    Expr::Construct(Type::FLOAT3, vec![Expr::Float(1.0), Expr::Float(-2.0), Expr::Float(0.5)]),
                    Expr::Construct(Type::FLOAT3, vec![Expr::Float(4.0)]),
                ],
                vec![Expr::Float(3.0)],
                vec![Expr::Int(3), Expr::Int(-7), Expr::Int(1)],
            ],
            globals: Vec::new(),
            functions: Vec::new(),
            locals: Vec::new(),
            loops: Vec::new(),
            is_entry: false,
            returns: Type::FLOAT,
        }
    }

    fn with_scalar(t: Type, scalar: Scalar) -> Type {
        Type { scalar, ..t }
    }

    fn leaf(&mut self, t: Type) -> Expr {
        let own: Vec<usize> = self.locals.iter().enumerate().filter_map(|(i, &ty)| (ty == t).then_some(i)).collect();
        let shared: Vec<usize> = self.globals.iter().enumerate().filter_map(|(i, &ty)| (ty == t).then_some(i)).collect();
        if self.dice.below(3) > 0 && !own.is_empty() {
            return Expr::Local(self.dice.pick(&own));
        }
        if self.dice.below(4) == 0 && !shared.is_empty() {
            return Expr::Global(self.dice.pick(&shared));
        }
        if t == Type::FLOAT2 && self.is_entry && self.dice.below(2) == 0 {
            return Expr::Input(Input::Position);
        }
        if t == Type::FLOAT2 && self.dice.below(3) == 0 {
            return Expr::Input(Input::Size);
        }
        if t == Type::FLOAT && self.dice.below(4) == 0 {
            return Expr::Input(Input::Time);
        }
        match t {
            Type::FLOAT => Expr::Float(self.dice.number()),
            Type::INT => Expr::Int(if self.dice.below(5) == 0 {
                self.dice.pick(&[i32::MIN, i32::MAX, -1, 0])
            } else {
                self.dice.below(20) as i32 - 8
            }),
            Type::UINT => Expr::Uint(if self.dice.below(5) == 0 {
                self.dice.pick(&[0, u32::MAX, 1 << 31])
            } else {
                self.dice.below(20) as u32
            }),
            Type::BOOL => Expr::Bool(self.dice.below(2) == 0),
            _ => Expr::Construct(t, vec![self.leaf(Type::vector(t.scalar, 1))]),
        }
    }

    fn expr(&mut self, t: Type, depth: i32) -> Expr {
        for _ in 0..20 {
            let e = self.made(t, depth);
            let mut functions: Vec<Function> = self
                .functions
                .iter()
                .map(|f| Function {
                    parameters: f.parameters,
                    locals: f.locals[..f.parameters].to_vec(),
                    returns: f.returns,
                    body: Vec::new(),
                })
                .collect();
            let mut locals = self.locals.clone();
            locals.push(t);
            functions.push(Function {
                parameters: 0,
                locals,
                returns: Type::FLOAT4,
                body: vec![Stmt::Assign(self.locals.len(), Vec::new(), e.clone())],
            });
            let probe = Program {
                kind: self.kind,
                globals: self.globals.clone(),
                global_values: self.values.clone(),
                functions,
            };
            if probe.validate().is_ok() {
                return e;
            }
        }
        self.leaf(t)
    }

    fn made(&mut self, t: Type, depth: i32) -> Expr {
        if depth <= 0 || t.is_array() {
            return self.leaf(t);
        }
        let d = depth - 1;
        let one = Type::vector(t.scalar, 1);
        if self.dice.below(9) == 0 {
            return Expr::Select(
                Box::new(self.expr(Type::BOOL, d)),
                Box::new(self.expr(t, d)),
                Box::new(self.expr(t, d)),
            );
        }
        let calls: Vec<usize> = self
            .functions
            .iter()
            .enumerate()
            .filter_map(|(i, f)| (f.returns == t).then_some(i))
            .collect();
        if !calls.is_empty() && self.dice.below(5) == 0 {
            let f = self.dice.pick(&calls);
            let params: Vec<Type> = self.functions[f].locals[..self.functions[f].parameters].to_vec();
            let args = params.into_iter().map(|ty| self.expr(ty, d)).collect();
            return Expr::Call(f, args);
        }
        if self.dice.below(12) == 0 {
            if t == Type::FLOAT3 {
                return Expr::Index(Box::new(Expr::Global(0)), Box::new(self.expr(Type::INT, d)));
            }
            if t == Type::INT {
                return Expr::Index(Box::new(Expr::Global(2)), Box::new(self.expr(Type::UINT, d)));
            }
        }
        let arrays: Vec<usize> = self
            .locals
            .iter()
            .enumerate()
            .filter_map(|(i, &ty)| (ty.is_array() && ty.element() == t).then_some(i))
            .collect();
        if !arrays.is_empty() && self.dice.below(3) == 0 {
            let slot = self.dice.pick(&arrays);
            let idx = if self.dice.below(2) == 0 { Type::INT } else { Type::UINT };
            return Expr::Index(Box::new(Expr::Local(slot)), Box::new(self.expr(idx, d)));
        }
        if t.is_matrix() {
            return match self.dice.below(6) {
                0 => Expr::Construct(
                    t,
                    (0..t.columns).map(|_| self.expr(Type::vector(Scalar::Float, t.size), d)).collect(),
                ),
                1 => Expr::Construct(t, vec![self.expr(Type::FLOAT, d)]),
                2 => Expr::Binary(Binary::Multiply, Box::new(self.expr(t, d)), Box::new(self.expr(t, d))),
                3 => Expr::Intrinsic(Intrinsic::Transpose, vec![self.expr(t, d)]),
                4 => Expr::Binary(
                    self.dice.pick(&[Binary::Add, Binary::Subtract]),
                    Box::new(self.expr(t, d)),
                    Box::new(self.expr(t, d)),
                ),
                _ => Expr::Binary(
                    self.dice.pick(&[Binary::Multiply, Binary::Divide]),
                    Box::new(self.expr(t, d)),
                    Box::new(self.expr(Type::FLOAT, d)),
                ),
            };
        }
        if t == Type::BOOL {
            return match self.dice.below(7) {
                0 => Expr::Unary(Unary::Not, Box::new(self.expr(Type::BOOL, d))),
                1 | 2 => Expr::Binary(
                    self.dice.pick(&[Binary::And, Binary::Or]),
                    Box::new(self.expr(Type::BOOL, d)),
                    Box::new(self.expr(Type::BOOL, d)),
                ),
                3 => Expr::Binary(
                    self.dice.pick(&[Binary::Equal, Binary::NotEqual]),
                    Box::new(self.expr(Type::BOOL, d)),
                    Box::new(self.expr(Type::BOOL, d)),
                ),
                _ => {
                    let s = self.dice.pick(&[Type::FLOAT, Type::FLOAT, Type::INT, Type::UINT]);
                    Expr::Binary(
                        self.dice.pick(&[
                            Binary::Less,
                            Binary::LessEqual,
                            Binary::Greater,
                            Binary::GreaterEqual,
                            Binary::Equal,
                            Binary::NotEqual,
                        ]),
                        Box::new(self.expr(s, d)),
                        Box::new(self.expr(s, d)),
                    )
                }
            };
        }
        if t.scalar == Scalar::Int || t.scalar == Scalar::Uint {
            return match self.dice.below(7) {
                0 => {
                    let scalar = self.dice.pick(&[Scalar::Float, Scalar::Float, Scalar::Int, Scalar::Uint]);
                    Expr::Convert(t.scalar, Box::new(self.expr(Self::with_scalar(t, scalar), d)))
                }
                1 => Expr::Binary(
                    self.dice.pick(&[
                        Binary::BitAnd,
                        Binary::BitOr,
                        Binary::BitXor,
                        Binary::ShiftLeft,
                        Binary::ShiftRight,
                    ]),
                    Box::new(self.expr(t, d)),
                    Box::new(self.expr(t, d)),
                ),
                2 => Expr::Intrinsic(self.dice.pick(&[Intrinsic::Abs]), vec![self.expr(t, d)]),
                3 => {
                    if self.dice.below(2) == 0 {
                        Expr::Intrinsic(
                            self.dice.pick(&[Intrinsic::Min, Intrinsic::Max]),
                            vec![self.expr(t, d), self.expr(t, d)],
                        )
                    } else {
                        Expr::Intrinsic(
                            Intrinsic::Clamp,
                            vec![self.expr(t, d), self.expr(t, d), self.expr(t, d)],
                        )
                    }
                }
                4 => {
                    let op = if t.scalar == Scalar::Int {
                        self.dice.pick(&[Unary::Negate, Unary::BitNot])
                    } else {
                        Unary::BitNot
                    };
                    Expr::Unary(op, Box::new(self.expr(t, d)))
                }
                5 if t.is_vector() => Expr::Binary(
                    self.dice.pick(&[Binary::Add, Binary::Subtract, Binary::Multiply, Binary::Divide]),
                    Box::new(self.expr(one, d)),
                    Box::new(self.expr(t, d)),
                ),
                _ => Expr::Binary(
                    self.dice.pick(&[
                        Binary::Add,
                        Binary::Subtract,
                        Binary::Multiply,
                        Binary::Divide,
                        Binary::Remainder,
                    ]),
                    Box::new(self.expr(t, d)),
                    Box::new(self.expr(t, d)),
                ),
            };
        }
        let simple = [
            Intrinsic::Abs,
            Intrinsic::Sign,
            Intrinsic::Floor,
            Intrinsic::Ceil,
            Intrinsic::Round,
            Intrinsic::Trunc,
            Intrinsic::Fract,
            Intrinsic::Sqrt,
            Intrinsic::Rsqrt,
            Intrinsic::Exp,
            Intrinsic::Exp2,
            Intrinsic::Log,
            Intrinsic::Log2,
            Intrinsic::Sin,
            Intrinsic::Cos,
            Intrinsic::Tan,
            Intrinsic::Asin,
            Intrinsic::Acos,
            Intrinsic::Atan,
            Intrinsic::Sinh,
            Intrinsic::Cosh,
            Intrinsic::Tanh,
            Intrinsic::Saturate,
            Intrinsic::Radians,
            Intrinsic::Degrees,
            Intrinsic::Fwidth,
            Intrinsic::Dfdx,
        ];
        let roll = self.dice.below(if t.is_vector() { 14 } else { 13 });
        match roll {
            0 | 1 => Expr::Intrinsic(self.dice.pick(&simple), vec![self.expr(t, d)]),
            2 | 3 => Expr::Intrinsic(
                self.dice.pick(&[
                    Intrinsic::Pow,
                    Intrinsic::Atan2,
                    Intrinsic::Fmod,
                    Intrinsic::Mod,
                    Intrinsic::Min,
                    Intrinsic::Max,
                    Intrinsic::Step,
                ]),
                vec![self.expr(t, d), self.expr(t, d)],
            ),
            4 => Expr::Intrinsic(
                self.dice.pick(&[Intrinsic::Clamp, Intrinsic::Mix, Intrinsic::Smoothstep, Intrinsic::Fma]),
                vec![self.expr(t, d), self.expr(t, d), self.expr(t, d)],
            ),
            5 => {
                let scalar = self.dice.pick(&[Scalar::Int, Scalar::Uint]);
                Expr::Convert(Scalar::Float, Box::new(self.expr(Self::with_scalar(t, scalar), d)))
            }
            6 => Expr::Unary(Unary::Negate, Box::new(self.expr(t, d))),
            7 => {
                let v = self.dice.pick(&[Type::FLOAT2, Type::FLOAT3, Type::FLOAT4]);
                if t == Type::FLOAT {
                    match self.dice.below(6) {
                        0 => Expr::Intrinsic(Intrinsic::Length, vec![self.expr(v, d)]),
                        1 => Expr::Intrinsic(
                            self.dice.pick(&[Intrinsic::Dot, Intrinsic::Distance]),
                            vec![self.expr(v, d), self.expr(v, d)],
                        ),
                        2 => {
                            let m = self.dice.pick(&[Type::matrix(2), Type::matrix(3), Type::matrix(4)]);
                            Expr::Intrinsic(Intrinsic::Determinant, vec![self.expr(m, d)])
                        }
                        3 => Expr::Index(Box::new(self.expr(v, d)), Box::new(self.expr(Type::INT, d))),
                        _ => Expr::Swizzle(Box::new(self.expr(v, d)), vec![self.dice.below(v.size as usize) as u8]),
                    }
                } else {
                    let value = self.expr(v, d);
                    let lanes = (0..t.size).map(|_| self.dice.below(v.size as usize) as u8).collect();
                    Expr::Swizzle(Box::new(value), lanes)
                }
            }
            8 if t == Type::FLOAT4 => {
                if self.dice.below(2) == 0 {
                    let idx = self.dice.pick(&[Type::INT, Type::UINT]);
                    Expr::Argument(Box::new(self.expr(idx, d)))
                } else {
                    let uv = self.expr(Type::FLOAT2, d);
                    let lod = if self.dice.below(2) == 0 { None } else { Some(Box::new(self.expr(Type::FLOAT, d))) };
                    Expr::Sample(Image::Input0, Box::new(uv), lod)
                }
            }
            8 | 9 if t.is_vector() => Expr::Binary(
                self.dice.pick(&[Binary::Add, Binary::Subtract, Binary::Multiply, Binary::Divide]),
                Box::new(self.expr(Type::FLOAT, d)),
                Box::new(self.expr(t, d)),
            ),
            10 if t.is_vector() => {
                let lhs = if self.dice.below(2) == 0 {
                    self.expr(Type::matrix(t.size), d)
                } else {
                    self.expr(t, d)
                };
                Expr::Binary(Binary::Multiply, Box::new(lhs), Box::new(self.expr(t, d)))
            }
            11 if t.is_vector() => {
                let matrix = self.expr(Type::matrix(t.size), d);
                let idx = self.dice.pick(&[Type::INT, Type::UINT]);
                Expr::Index(Box::new(matrix), Box::new(self.expr(idx, d)))
            }
            13 => match self.dice.below(5) {
                0 => Expr::Intrinsic(Intrinsic::Normalize, vec![self.expr(t, d)]),
                1 => Expr::Intrinsic(Intrinsic::Reflect, vec![self.expr(t, d), self.expr(t, d)]),
                2 => Expr::Intrinsic(
                    Intrinsic::Faceforward,
                    vec![self.expr(t, d), self.expr(t, d), self.expr(t, d)],
                ),
                3 => Expr::Intrinsic(
                    Intrinsic::Refract,
                    vec![self.expr(t, d), self.expr(t, d), self.expr(Type::FLOAT, d)],
                ),
                _ => {
                    if t == Type::FLOAT3 {
                        Expr::Intrinsic(Intrinsic::Cross, vec![self.expr(t, d), self.expr(t, d)])
                    } else {
                        Expr::Construct(t, (0..t.size).map(|_| self.expr(Type::FLOAT, d)).collect())
                    }
                }
            },
            _ => Expr::Binary(
                self.dice.pick(&[Binary::Add, Binary::Subtract, Binary::Multiply, Binary::Divide]),
                Box::new(self.expr(t, d)),
                Box::new(self.expr(t, d)),
            ),
        }
    }

    fn body(&mut self, depth: i32) -> Vec<Stmt> {
        let count = self.dice.below(4) + 1;
        (0..count).map(|_| self.stmt(depth)).collect()
    }

    fn stmt(&mut self, depth: i32) -> Stmt {
        match self.dice.below(if depth > 0 { 10 } else { 7 }) {
            0 if !self.loops.is_empty() => {
                if self.dice.below(2) == 0 { Stmt::Exit } else { Stmt::Skip }
            }
            1 if self.dice.below(3) == 0 => Stmt::Result(Some(self.expr(self.returns, 2))),
            7 | 8 => {
                let cond = self.expr(Type::BOOL, 2);
                let yes = self.body(depth - 1);
                let no = if self.dice.below(2) == 0 { Vec::new() } else { self.body(depth - 1) };
                Stmt::Branch(cond, yes, no)
            }
            9 => {
                let slots: Vec<usize> = self
                    .locals
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &ty)| ((ty == Type::INT || ty == Type::UINT) && !self.loops.contains(&i)).then_some(i))
                    .collect();
                if slots.is_empty() || self.loops.len() >= 2 {
                    return self.stmt(0);
                }
                let slot = self.dice.pick(&slots);
                self.loops.push(slot);
                let start = self.dice.below(5) as i32 - 2;
                let count = self.dice.below(6);
                let step = self.dice.pick(&[1, 2, -1]);
                let body = self.body(depth - 1);
                self.loops.pop();
                Stmt::Loop { slot, start, count, step, body }
            }
            _ => {
                let available: Vec<usize> = (0..self.locals.len()).filter(|i| !self.loops.contains(i)).collect();
                let slot = self.dice.pick(&available);
                let mut t = self.locals[slot];
                let mut path = Vec::new();
                while t.is_array() || t.is_matrix() || (t.is_vector() && self.dice.below(3) == 0) {
                    if t.is_matrix() && self.dice.below(3) > 0 {
                        break;
                    }
                    let idx = self.dice.pick(&[Type::INT, Type::UINT]);
                    path.push(PathStep::Index(self.expr(idx, 1)));
                    t = t.element();
                }
                if t.is_vector() && self.dice.below(3) == 0 {
                    let mut keyed: Vec<(u8, u64)> = (0..t.size).map(|lane| (lane, self.dice.next())).collect();
                    keyed.sort_by_key(|&(_, k)| k);
                    let take = 1 + self.dice.below(t.size as usize);
                    let lanes: Vec<u8> = keyed.into_iter().take(take).map(|(lane, _)| lane).collect();
                    t = Type::vector(t.scalar, lanes.len() as u8);
                    path.push(PathStep::Swizzle(lanes));
                    let same = self.locals.iter().any(|&ty| ty == t);
                    if self.locals[slot] == t && path.len() == 1 && same {
                        return Stmt::Assign(slot, path, Expr::Local(slot));
                    }
                }
                let value = self.expr(t, 3);
                Stmt::Assign(slot, path, value)
            }
        }
    }

    fn program(&mut self) -> Program {
        self.globals = vec![
            Type { count: 2, ..Type::FLOAT3 },
            Type::FLOAT,
            Type { count: 3, ..Type::INT },
        ];
        let helper_count = self.dice.below(4) + 1;
        for _ in 0..helper_count {
            let param_count = self.dice.below(4);
            self.locals = (0..param_count).map(|_| self.dice.pick(&Self::TYPES)).collect();
            self.locals.extend([
                Type::FLOAT,
                Type::INT,
                Type::UINT,
                Type::FLOAT3,
                Type::FLOAT4,
                Type { count: 3, ..Type::FLOAT },
                Type { count: 4, ..Type::FLOAT2 },
                Type::matrix(3),
                Type::FLOAT2,
            ]);
            let non_array: Vec<Type> = Self::TYPES.into_iter().filter(|t| !t.is_array()).collect();
            self.returns = self.dice.pick(&non_array);
            let mut body = self.body(2);
            body.push(Stmt::Result(Some(self.expr(self.returns, 3))));
            self.functions.push(Function {
                parameters: param_count,
                locals: self.locals.clone(),
                returns: self.returns,
                body,
            });
        }
        self.is_entry = true;
        self.returns = Type::FLOAT4;
        let own = vec![
            Type::FLOAT,
            Type::INT,
            Type::UINT,
            Type::BOOL,
            Type::FLOAT2,
            Type::FLOAT3,
            Type::FLOAT4,
            Type { count: 5, ..Type::INT },
            Type::matrix(4),
            Type::INT,
            Type::FLOAT,
        ];
        self.locals = Vec::new();
        let mut prologue = Vec::new();
        for (slot, &t) in own.iter().enumerate() {
            if t.is_array() {
                for k in 0..t.count {
                    prologue.push(Stmt::Assign(slot, vec![PathStep::Index(Expr::Int(k as i32))], Expr::Int(k as i32)));
                }
            } else if t.is_matrix() {
                let cols = (0..t.columns)
                    .map(|c| Expr::Construct(Type::vector(Scalar::Float, t.size), vec![Expr::Float(c as f32)]))
                    .collect();
                prologue.push(Stmt::Assign(slot, Vec::new(), Expr::Construct(t, cols)));
            } else {
                let v = self.leaf(t);
                prologue.push(Stmt::Assign(slot, Vec::new(), v));
            }
        }
        self.locals = own;
        prologue.extend(self.body(3));
        prologue.push(Stmt::Result(Some(self.expr(Type::FLOAT4, 4))));
        self.functions.push(Function {
            parameters: 0,
            locals: self.locals.clone(),
            returns: Type::FLOAT4,
            body: prologue,
        });
        Program {
            kind: Kind::Fill,
            globals: self.globals.clone(),
            global_values: self.values.clone(),
            functions: self.functions.clone(),
        }
    }
}

#[test]
fn random_programs_run_for_four_points_like_for_one() {
    let mut dice = Dice::new(11);
    let mut points = 0;
    let mut apart = 0;
    let mut sample = |_: Image, uv: [f32; 2], detail: Detail| {
        let lod = match detail {
            Detail::Level(l) => l,
            Detail::Step { .. } => 0.25,
        };
        [uv[0], uv[1] * 0.5, lod, 1.0]
    };
    for seed in 0..120_u64 {
        let mut maker = Maker::new(seed + 1);
        let program = maker.program();
        program.validate().unwrap();
        let mut four = Machine::<8>::new(&program).unwrap();
        let mut single: [Machine<8>; 4] = std::array::from_fn(|_| Machine::<8>::new(&program).unwrap());
        for round in 0..6 {
            let p: [[f32; 2]; 4] = std::array::from_fn(|_| [dice.number(), dice.number()]);
            let time = dice.number();
            let used = if round % 3 == 0 { dice.below(16) as u32 } else { 15 };
            four.set_fours(
                Input::Position,
                &[[p[0][0], p[1][0], p[2][0], p[3][0]], [p[0][1], p[1][1], p[2][1], p[3][1]]],
            );
            four.set(Input::Time, &[time]);
            let made = four.run_with(used, &mut sample);
            let mut first: Option<[f32; 4]> = None;
            for i in 0..4 {
                if used & (1 << i) == 0 {
                    continue;
                }
                single[i].set(Input::Position, &[p[i][0], p[i][1]]);
                single[i].set(Input::Time, &[time]);
                let raw = single[i].run_with(1, &mut sample);
                let one = [raw[0][0], raw[1][0], raw[2][0], raw[3][0]];
                let other = [made[0][i], made[1][i], made[2][i], made[3][i]];
                for k in 0..4 {
                    assert!(
                        one[k].to_bits() == other[k].to_bits() || (one[k].is_nan() && other[k].is_nan()),
                        "program {seed}, round {round}, point {i}: {one:?} alone, {other:?} with the others"
                    );
                }
                points += 1;
                if let Some(prev) = first && prev != one {
                    apart += 1;
                }
                first = Some(one);
            }
        }
    }
    assert!(points > 2000, "{points}");
    assert!(apart > 200, "{apart}");
}
