#![forbid(unsafe_code)]

use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(u64)]
pub enum Number {
    #[default]
    Null,
    Bool(bool),
    Int(i64),
    Double(f64),
}

use Number::{Bool, Double, Int, Null};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Coalesce,
}

impl BinaryOp {
    pub const ALL: [Self; 14] = {
        use BinaryOp::*;
        [Add, Sub, Mul, Div, Mod, Eq, Ne, Lt, Le, Gt, Ge, And, Or, Coalesce]
    };

    #[inline]
    pub fn accepts(self, order: Option<Ordering>) -> bool {
        order.is_some_and(|order| match self {
            Self::Lt => order.is_lt(),
            Self::Le => order.is_le(),
            Self::Gt => order.is_gt(),
            Self::Ge => order.is_ge(),
            _ => false,
        })
    }
}

impl Number {
    #[inline]
    fn double(self) -> Option<f64> {
        match self {
            Null => None,
            Bool(b) => Some(f64::from(u8::from(b))),
            Int(i) => Some(i as f64),
            Double(d) => Some(d),
        }
    }

    #[inline]
    fn truth(self) -> bool {
        self.double().is_some_and(|d| d != 0.0)
    }
}

pub fn parse_hex(hex: &str, negative: bool, windows: bool) -> Option<f64> {
    let sign = u64::from(negative) << 63;
    let (digits, power) = hex.split_once(['p', 'P']).unwrap_or((hex, "0"));
    let exponent_digits = power.strip_prefix(['+', '-']).unwrap_or(power);
    if exponent_digits.is_empty() || !exponent_digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let magnitude = exponent_digits
        .bytes()
        .fold(0i32, |n, c| (10 * n + i32::from(c - b'0')).min(8_388_608));
    let power = if power.starts_with('-') {
        -magnitude
    } else {
        magnitude
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    let mut significant = 0i32;
    let mut top = 0u64;
    let mut sticky = false;
    for digit in whole.chars().chain(fraction.chars()) {
        let nibble = digit.to_digit(16)?;
        for bit in (0..4).rev() {
            let one = (nibble >> bit) & 1;
            if significant == 0 && one == 0 {
                continue;
            }
            significant += 1;
            if significant <= 54 {
                top = top << 1 | u64::from(one);
            } else {
                sticky |= one != 0;
            }
        }
    }
    if significant == 0 {
        return Some(f64::from_bits(sign));
    }
    if windows && magnitude > 5200 {
        return Some(f64::from_bits(
            sign | if power > 0 { 0x7ff0_0000_0000_0000 } else { 0 },
        ));
    }
    let high = power - 4 * i32::try_from(fraction.len()).ok()? + significant - 1;
    if high < -1075 {
        return Some(f64::from_bits(sign));
    }
    if high > 1023 {
        return Some(f64::from_bits(sign | (0x7ff << 52)));
    }
    let places = 53.min(high + 1075);
    let available = significant.min(54);
    let mantissa = if places >= available {
        top << (places - available)
    } else {
        let discard = available - places;
        let retained = top >> discard;
        let round = 1u64 << (discard - 1);
        retained
            + u64::from(top & round != 0 && (top & (round - 1) != 0 || sticky || retained & 1 != 0))
    };
    if windows && high == -1023 && mantissa == 1 << 52 {
        let extra = if significant <= 53 {
            0
        } else {
            1 + (significant - 54) % 4
        };
        return Some(f64::from_bits(sign | ((extra as u64) << 52)));
    }
    let biased = (high + 1022).max(0) as u64;
    Some(f64::from_bits(sign | ((biased << 52) + mantissa)))
}

pub fn even_tie(value: f64, scientific: &mut String) {
    let Some(end) = scientific.find('e') else {
        return;
    };
    let count = end - usize::from(scientific[..end].contains('.'));
    if count < 16 || scientific.as_bytes()[end - 1] % 2 == 0 {
        return;
    }
    let bits = value.to_bits();
    let power = (bits >> 52 & 0x7ff) as i32;
    let Ok(exponent) = scientific[end + 1..].parse::<i32>() else {
        return;
    };
    let fraction = bits & ((1 << 52) - 1) | 1 << 52;
    let zeros = fraction.trailing_zeros();
    let odd = fraction >> zeros;
    let last = exponent - (count as i32 - 1);
    if power - 1075 + zeros as i32 != last - 1 {
        return;
    }
    let Some(five) = 5u64.checked_pow(last.unsigned_abs()) else {
        return;
    };
    let twice = if last < 0 {
        odd.checked_mul(five)
    } else {
        (odd % five == 0).then(|| odd / five)
    };
    let digits = scientific[..end]
        .bytes()
        .filter(u8::is_ascii_digit)
        .fold(0u64, |sum, digit| sum * 10 + u64::from(digit - b'0'));
    let Some(other) = twice.and_then(|twice| twice.checked_sub(digits)) else {
        return;
    };
    let digit = scientific.as_bytes()[end - 1];
    let even = match (other.checked_sub(digits), digits.checked_sub(other)) {
        (Some(1), _) if digit < b'9' => digit + 1,
        (_, Some(1)) => digit - 1,
        _ => return,
    };
    let mut even_text = [0; 4];
    let even_text = char::from(even).encode_utf8(&mut even_text);
    if odd == 1 {
        let mut candidate = scientific.clone();
        candidate.replace_range(end - 1..end, even_text);
        if candidate.parse() != Ok(value.abs()) {
            return;
        }
    }
    scientific.replace_range(end - 1..end, even_text);
}

#[inline]
pub fn exact(d: f64) -> Option<i64> {
    (d.trunc() == d && (-9223372036854775808.0..9223372036854775808.0).contains(&d)).then_some(d as i64)
}

#[inline]
fn whole(d: f64) -> Number {
    if d.abs() < 9.2e18 { Int(d as i64) } else { Double(d) }
}

#[inline]
pub fn equal(a: Number, b: Number) -> bool {
    match (a, b) {
        (Int(i), Double(d)) | (Double(d), Int(i)) => exact(d) == Some(i),
        _ => a == b,
    }
}

#[inline]
pub fn order(a: Number, b: Number) -> Option<Ordering> {
    match (a, b) {
        (Int(x), Int(y)) => Some(x.cmp(&y)),
        (Int(i), Double(d)) => Some(mixed_order(i, d)),
        (Double(d), Int(i)) => Some(mixed_order(i, d).reverse()),
        _ => Some(a.double()?.partial_cmp(&b.double()?).unwrap_or(Ordering::Equal)),
    }
}

#[inline]
fn mixed_order(i: i64, d: f64) -> Ordering {
    let rounded = i as f64;
    if rounded != d {
        return rounded.partial_cmp(&d).unwrap_or(Ordering::Equal);
    }
    exact(d).map_or(Ordering::Less, |exact| i.cmp(&exact))
}

#[inline]
pub fn negated(a: Number) -> Number {
    match a {
        Int(i) if i != i64::MIN => Int(-i),
        _ => Double(-a.double().unwrap_or(0.0)),
    }
}

#[inline]
pub fn binary(op: BinaryOp, a: Number, b: Number) -> Number {
    match (a, b) {
        (Int(x), Int(y)) => integers(op, x, y),
        (Double(x), Double(y)) => doubles(op, x, y),
        _ => mixed(op, a, b),
    }
}

#[inline]
pub fn integers(op: BinaryOp, x: i64, y: i64) -> Number {
    use BinaryOp::*;
    let exact = match op {
        Add => x.checked_add(y),
        Sub => x.checked_sub(y),
        Mul => x.checked_mul(y),
        Div if x.checked_rem(y) == Some(0) => Some(x / y),
        Div => None,
        Mod => return x.checked_rem(y).map_or(Null, Int),
        Eq => return Bool(x == y),
        Ne => return Bool(x != y),
        Lt => return Bool(x < y),
        Le => return Bool(x <= y),
        Gt => return Bool(x > y),
        Ge => return Bool(x >= y),
        And => return Int(if x != 0 { y } else { x }),
        Or => return Int(if x != 0 { x } else { y }),
        Coalesce => return Int(x),
    };
    exact.map_or_else(|| doubles(op, x as f64, y as f64), Int)
}

#[inline]
pub fn doubles(op: BinaryOp, x: f64, y: f64) -> Number {
    use BinaryOp::*;
    match op {
        Add => Double(x + y),
        Sub => Double(x - y),
        Mul => Double(x * y),
        Div if y != 0.0 => Double(x / y),
        Mod if y != 0.0 => Double(x % y),
        Div | Mod => Null,
        Eq => Bool(x == y),
        Ne => Bool(x != y),
        Lt => Bool(x < y),
        Le => Bool(x.partial_cmp(&y) != Some(Ordering::Greater)),
        Gt => Bool(x > y),
        Ge => Bool(x.partial_cmp(&y) != Some(Ordering::Less)),
        And => Double(if x != 0.0 { y } else { x }),
        Or => Double(if x != 0.0 { x } else { y }),
        Coalesce => Double(x),
    }
}

#[inline]
fn mixed(op: BinaryOp, a: Number, b: Number) -> Number {
    use BinaryOp::*;
    match op {
        And if a.truth() => b,
        Or if !a.truth() => b,
        Coalesce if a == Null => b,
        And | Or | Coalesce => a,
        Eq => Bool(equal(a, b)),
        Ne => Bool(!equal(a, b)),
        Lt | Le | Gt | Ge => Bool(op.accepts(order(a, b))),
        Add | Sub | Mul | Div | Mod => match (a.double(), b.double()) {
            (Some(x), Some(y)) => doubles(op, x, y),
            _ => Null,
        },
    }
}

#[inline]
pub fn abs(a: Number) -> Number {
    match a {
        Int(i) if i != i64::MIN => Int(i.abs()),
        _ => real(a, f64::abs),
    }
}

#[inline]
pub fn round(a: Number) -> Number {
    rounded(a, f64::round)
}

#[inline]
pub fn floor(a: Number) -> Number {
    rounded(a, f64::floor)
}

#[inline]
pub fn ceil(a: Number) -> Number {
    rounded(a, f64::ceil)
}

#[inline]
pub fn sin(a: Number) -> Number {
    real(a, f64::sin)
}

#[inline]
pub fn cos(a: Number) -> Number {
    real(a, f64::cos)
}

#[inline]
pub fn tan(a: Number) -> Number {
    real(a, f64::tan)
}

#[inline]
pub fn atan2(a: Number, b: Number) -> Number {
    match (a.double(), b.double()) {
        (Some(y), Some(x)) => Double(y.atan2(x)),
        _ => Null,
    }
}

#[inline]
pub fn sqrt(a: Number) -> Number {
    match a.double() {
        Some(x) if x >= 0.0 => Double(x.sqrt()),
        _ => Null,
    }
}

#[inline]
pub fn pow(a: Number, b: Number) -> Number {
    if let (Int(base), Int(exponent)) = (a, b)
        && let Some(power) = integer_power(base, exponent)
    {
        return Int(power);
    }
    match (a.double(), b.double()) {
        (Some(x), Some(y)) => Some(x.powf(y)).filter(|d| d.is_finite()).map_or(Null, Double),
        _ => Null,
    }
}

#[inline]
fn real(a: Number, function: impl Fn(f64) -> f64) -> Number {
    a.double().map_or(Null, |x| Double(function(x)))
}

#[inline]
fn rounded(a: Number, function: impl Fn(f64) -> f64) -> Number {
    match a {
        Int(_) => a,
        _ => a.double().map_or(Null, |x| whole(function(x))),
    }
}

#[inline]
fn integer_power(base: i64, exponent: i64) -> Option<i64> {
    match (base, u32::try_from(exponent)) {
        (_, Ok(exponent)) => base.checked_pow(exponent),
        (0 | 1, Err(_)) if exponent > 0 => Some(base),
        (-1, Err(_)) if exponent > 0 => Some(if exponent % 2 == 0 { 1 } else { -1 }),
        _ => None,
    }
}
