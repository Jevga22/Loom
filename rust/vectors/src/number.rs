pub(crate) fn least<T: PartialOrd>(a: T, b: T) -> T {
    if b < a { b } else { a }
}

pub(crate) fn most<T: PartialOrd>(a: T, b: T) -> T {
    if b >= a { b } else { a }
}

const TENS: [f64; 20] =
    [1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19];
const ONES: u64 = 0x0101_0101_0101_0101;

pub fn read_number(bytes: &[u8], at: &mut usize) -> Option<f64> {
    let short = bytes.get(*at..).and_then(|rest| read_short(rest.first_chunk()?));
    let (value, end) = short.map(|(value, length)| (value, *at + length)).or_else(|| read_long(bytes, *at, LONGEST_NUMBER))?;
    *at = end;
    Some(value)
}

#[inline(always)]
pub(crate) fn read_short(text: &[u8; 9]) -> Option<(f64, usize)> {
    let has_sign = usize::from(text[0] == b'-' || text[0] == b'+');
    let digits = u64::from_le_bytes(*text[has_sign..].first_chunk()?) ^ (ONES * 0x30);
    let others = ((digits.wrapping_add(ONES * 0x76) | digits) >> 7) & ONES;
    let whole = others.trailing_zeros();
    let dot = u64::from(digits.wrapping_shr(whole) as u8 == b'.' ^ 0x30);
    let ends = others & others.wrapping_sub(dot);
    let length = ends.trailing_zeros();
    let count = length.wrapping_sub(8 * dot as u32);
    let last = digits.wrapping_shr(length) as u8 | 0x20;
    if ends == 0 || count == 0 || last == (b'.' ^ 0x30) | 0x20 || last == b'E' ^ 0x30 {
        return None;
    }
    let front = u64::MAX.wrapping_shl(whole);
    let joined = (digits & !front) | ((digits >> (8 * dot)) & front);
    let pairs = joined.wrapping_shl(count.wrapping_neg());
    let pairs = pairs * 10 + (pairs >> 8);
    let high = (pairs & 0x0000_00ff_0000_00ff).wrapping_mul(0x000f_4240_0000_0064);
    let low = ((pairs >> 16) & 0x0000_00ff_0000_00ff).wrapping_mul(0x0000_2710_0000_0001);
    let significand = high.wrapping_add(low) >> 32;
    let value = significand as f64 / TENS[(count.wrapping_sub(whole) / 8) as usize & 7];
    Some((if text[0] == b'-' { -value } else { value }, has_sign + (length / 8) as usize))
}

pub(crate) const LONGEST_NUMBER: usize = 16_384;

#[cold]
#[inline(never)]
pub(crate) fn read_long(bytes: &[u8], begin: usize, limit: usize) -> Option<(f64, usize)> {
    let start = begin + usize::from(matches!(bytes.get(begin), Some(b'-' | b'+')));
    let digit = |place: usize| bytes.get(place).map(|byte| byte.wrapping_sub(b'0')).filter(|digit| *digit <= 9);
    let (mut end, mut significand) = (start, 0u64);
    while let Some(next) = digit(end) {
        significand = significand.wrapping_mul(10).wrapping_add(next.into());
        end += 1;
    }
    let (mut count, mut fraction) = (end - start, 0);
    if bytes.get(end) == Some(&b'.') {
        end += 1;
        while let Some(next) = digit(end) {
            significand = significand.wrapping_mul(10).wrapping_add(next.into());
            end += 1;
            fraction += 1;
        }
        count += fraction;
    }
    if count == 0 {
        return None;
    }
    let plain = end;
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent = end + 1;
        exponent += usize::from(matches!(bytes.get(exponent), Some(b'-' | b'+')));
        if digit(exponent).is_some() {
            end = exponent + 1;
            while digit(end).is_some() {
                end += 1;
            }
        }
    }
    if end - begin > limit {
        return None;
    }
    if end == plain && count <= 19 && significand <= 1 << 53 {
        let value = significand as f64 / TENS[fraction];
        return Some((if bytes[begin] == b'-' { -value } else { value }, end));
    }
    let value: f64 = std::str::from_utf8(&bytes[begin..end]).ok()?.parse().ok()?;
    value.is_finite().then_some((value, end))
}
