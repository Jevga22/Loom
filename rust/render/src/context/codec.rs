use crate::{Frame, geometry::Affine};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RectBox {
    Null,
    Finite(Frame),
    Infinite,
}

impl RectBox {
    pub fn finite(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self::Finite(Frame {
            x,
            y,
            width,
            height,
        })
    }

    pub fn is_null(self) -> bool {
        matches!(self, Self::Null)
    }

    pub fn integral(self) -> Self {
        match self {
            Self::Finite(f) => {
                let s = standardize(f);
                let min_x = s.x.floor();
                let min_y = s.y.floor();
                let max_x = (s.x + s.width).ceil();
                let max_y = (s.y + s.height).ceil();
                Self::Finite(Frame {
                    x: min_x,
                    y: min_y,
                    width: max_x - min_x,
                    height: max_y - min_y,
                })
            }
            other => other,
        }
    }

    pub fn union(self, other: Self) -> Self {
        match (self, other) {
            (Self::Null, b) => b,
            (a, Self::Null) => a,
            (Self::Infinite, _) | (_, Self::Infinite) => Self::Infinite,
            (Self::Finite(a), Self::Finite(b)) => {
                let a = standardize(a);
                let b = standardize(b);
                let left = a.x.min(b.x);
                let top = a.y.min(b.y);
                let right = (a.x + a.width).max(b.x + b.width);
                let bottom = (a.y + a.height).max(b.y + b.height);
                Self::Finite(Frame {
                    x: left,
                    y: top,
                    width: right - left,
                    height: bottom - top,
                })
            }
        }
    }

    pub fn intersection(self, other: Self) -> Self {
        match (self, other) {
            (Self::Null, _) | (_, Self::Null) => Self::Null,
            (Self::Infinite, b) => b,
            (a, Self::Infinite) => a,
            (Self::Finite(a), Self::Finite(b)) => {
                let a = standardize(a);
                let b = standardize(b);
                let left = a.x.max(b.x);
                let top = a.y.max(b.y);
                let right = (a.x + a.width).min(b.x + b.width);
                let bottom = (a.y + a.height).min(b.y + b.height);
                if left > right || top > bottom {
                    Self::Null
                } else {
                    Self::Finite(Frame {
                        x: left,
                        y: top,
                        width: right - left,
                        height: bottom - top,
                    })
                }
            }
        }
    }

    pub fn applying(self, transform: Affine) -> Self {
        match self {
            Self::Finite(f) => {
                if transform == Affine::IDENTITY {
                    Self::Finite(f)
                } else {
                    Self::Finite(transform.bounds(f))
                }
            }
            other => other,
        }
    }
}

pub fn standardize(f: Frame) -> Frame {
    let (x, width) = if f.width < 0. {
        (f.x + f.width, -f.width)
    } else {
        (f.x, f.width)
    };
    let (y, height) = if f.height < 0. {
        (f.y + f.height, -f.height)
    } else {
        (f.y, f.height)
    };
    Frame {
        x,
        y,
        width,
        height,
    }
}

pub fn invert_affine(t: Affine) -> Affine {
    let det = t.a * t.d - t.b * t.c;
    if det == 0. || !det.is_finite() {
        return t;
    }
    Affine {
        a: t.d / det,
        b: -t.b / det,
        c: -t.c / det,
        d: t.a / det,
        tx: (t.c * t.ty - t.d * t.tx) / det,
        ty: (t.b * t.tx - t.a * t.ty) / det,
    }
}

pub fn is_sane_frame(f: Frame) -> bool {
    let s = standardize(f);
    let values = [s.x, s.y, s.width, s.height];
    values.iter().all(|v| v.is_finite() && v.abs() <= 1e9)
}

pub fn bitmap_dimensions(width: f64, height: f64, scale: f64) -> Option<(usize, usize)> {
    if !width.is_finite() || !height.is_finite() || !scale.is_finite() || scale <= 0. {
        return None;
    }
    let w = (width * scale).ceil();
    let h = (height * scale).ceil();
    if !(1. ..=8192.).contains(&w) || !(1. ..=8192.).contains(&h) || w * h > (16 << 20) as f64 {
        return None;
    }
    Some((w as usize, h as usize))
}

pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.at)
    }

    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let slice = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(slice)
    }

    pub fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|s| s[0])
    }

    pub fn bool(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    pub fn u32(&mut self) -> Option<u32> {
        let s: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(u32::from_le_bytes(s))
    }

    pub fn u64(&mut self) -> Option<u64> {
        let s: [u8; 8] = self.take(8)?.try_into().ok()?;
        Some(u64::from_le_bytes(s))
    }

    pub fn f64(&mut self) -> Option<f64> {
        let s: [u8; 8] = self.take(8)?.try_into().ok()?;
        Some(f64::from_le_bytes(s))
    }

    pub fn frame(&mut self) -> Option<Frame> {
        Some(Frame {
            x: self.f64()?,
            y: self.f64()?,
            width: self.f64()?,
            height: self.f64()?,
        })
    }

    pub fn rect_box(&mut self) -> Option<RectBox> {
        match self.u8()? {
            0 => Some(RectBox::Null),
            1 => Some(RectBox::Finite(self.frame()?)),
            2 => Some(RectBox::Infinite),
            _ => None,
        }
    }

    pub fn affine(&mut self) -> Option<Affine> {
        Some(Affine {
            a: self.f64()?,
            b: self.f64()?,
            c: self.f64()?,
            d: self.f64()?,
            tx: self.f64()?,
            ty: self.f64()?,
        })
    }

    pub fn color_f64(&mut self) -> Option<[f64; 4]> {
        Some([self.f64()?, self.f64()?, self.f64()?, self.f64()?])
    }

    pub fn bytes_vec(&mut self) -> Option<&'a [u8]> {
        let len = self.u32()? as usize;
        self.take(len)
    }
}

#[derive(Default)]
pub struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(cap),
        }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub fn u8(&mut self, v: u8) {
        self.bytes.push(v);
    }

    pub fn bool(&mut self, v: bool) {
        self.u8(u8::from(v));
    }

    pub fn u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn u64(&mut self, v: u64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn f64(&mut self, v: f64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn frame(&mut self, f: Frame) {
        self.f64(f.x);
        self.f64(f.y);
        self.f64(f.width);
        self.f64(f.height);
    }

    pub fn rect_box(&mut self, r: RectBox) {
        match r {
            RectBox::Null => self.u8(0),
            RectBox::Finite(f) => {
                self.u8(1);
                self.frame(f);
            }
            RectBox::Infinite => self.u8(2),
        }
    }

    pub fn affine(&mut self, t: Affine) {
        self.f64(t.a);
        self.f64(t.b);
        self.f64(t.c);
        self.f64(t.d);
        self.f64(t.tx);
        self.f64(t.ty);
    }

    pub fn bytes_slice(&mut self, data: &[u8]) {
        self.u32(data.len() as u32);
        self.bytes.extend_from_slice(data);
    }
}
