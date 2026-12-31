use super::codec::{
    Reader, RectBox, Writer, bitmap_dimensions, invert_affine, is_sane_frame, standardize,
};
use crate::{Frame, geometry::Affine};
use loom_pixels::{Clip, Element, Image, Page};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Automatic = 0,
    None = 1,
    Low = 2,
    Medium = 3,
    High = 4,
}

impl Quality {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Automatic),
            1 => Some(Self::None),
            2 => Some(Self::Low),
            3 => Some(Self::Medium),
            4 => Some(Self::High),
            _ => None,
        }
    }

    fn program_code(self) -> f64 {
        match self {
            Self::Automatic | Self::High => 0.,
            Self::None => 1.,
            Self::Low => 2.,
            Self::Medium => 3.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    Normal = 0,
    Copy = 1,
    SoftLight = 2,
    SourceIn = 3,
    DestinationIn = 4,
    DestinationOut = 5,
    Difference = 6,
}

impl Blend {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Normal),
            1 => Some(Self::Copy),
            2 => Some(Self::SoftLight),
            3 => Some(Self::SourceIn),
            4 => Some(Self::DestinationIn),
            5 => Some(Self::DestinationOut),
            6 => Some(Self::Difference),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum BitmapOp {
    Save,
    Restore,
    Translate(f64, f64),
    Scale(f64, f64),
    Concat(Affine),
    FillColor([f64; 4]),
    BlendMode(Blend),
    AllowsAntialiasing(bool),
    ShouldAntialias(bool),
    Quality(Quality),
    AddRect(RectBox),
    AddPath(Vec<Element>),
    ClipRect(RectBox),
    ClipRoundedRect(RectBox, f64),
    ClipRects(Vec<RectBox>),
    ClipPath(bool),
    BeginTransparencyLayer,
    EndTransparencyLayer,
    FillRect(RectBox),
    ClearRect(RectBox),
    DrawImage(usize, RectBox),
    DrawRawImage(usize, RectBox, Quality, Affine),
    Fail,
}

#[derive(Clone, Debug)]
enum ClipShape {
    Rect(RectBox),
    RoundedRect(RectBox, f64),
    Path(Vec<f64>),
}

impl ClipShape {
    fn bounds(&self) -> RectBox {
        match self {
            Self::Rect(r) | Self::RoundedRect(r, _) => *r,
            Self::Path(program) => match loom_pixels::bounds(program) {
                Ok(Some([x, y, width, height])) => RectBox::finite(x, y, width, height),
                _ => RectBox::Null,
            },
        }
    }
}

#[derive(Clone)]
struct State {
    transform: Affine,
    color: [f64; 4],
    area: RectBox,
    mask: Option<Vec<f32>>,
    antialiases: bool,
    quality: Quality,
    blend: Blend,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QueryState {
    pub ctm: Affine,
    pub device: Affine,
    pub clip_box: RectBox,
    pub quality: Quality,
}

#[derive(Clone, Debug)]
pub struct BitmapResult {
    pub width: usize,
    pub height: usize,
    pub bytes_per_row: usize,
    pub pixels: Vec<u8>,
}

pub struct BitmapContext {
    width: usize,
    height: usize,
    bytes_per_row: usize,
    pixels: Vec<u8>,
    state: State,
    saved: Vec<State>,
    layers: Vec<(Vec<u8>, State, usize)>,
    path: Vec<(ClipShape, Affine)>,
    allows_antialiasing: bool,
    is_whole: bool,
    track_pixels: bool,
}

fn push_transform(program: &mut Vec<f64>, t: Affine) {
    let inv = invert_affine(t);
    program.extend_from_slice(&[
        t.a, t.b, t.c, t.d, t.tx, t.ty, inv.a, inv.b, inv.c, inv.d, inv.tx, inv.ty,
    ]);
}

fn push_rect_bounds(program: &mut Vec<f64>, f: Frame) {
    let s = standardize(f);
    program.extend_from_slice(&[s.x, s.y, s.width, s.height]);
}

fn encode_transformed_path(elements: &[Element], transform: Affine) -> Vec<f64> {
    let mut out = Vec::with_capacity(elements.len() * 3 + 2);
    out.push(0.);
    out.push(elements.len() as f64);
    for element in elements {
        match *element {
            Element::Move([x, y]) => {
                let (px, py) = transform.apply(x, y);
                out.extend_from_slice(&[0., px, py]);
            }
            Element::Line([x, y]) => {
                let (px, py) = transform.apply(x, y);
                out.extend_from_slice(&[1., px, py]);
            }
            Element::Curve([ax, ay], [bx, by], [cx, cy]) => {
                let (pax, pay) = transform.apply(ax, ay);
                let (pbx, pby) = transform.apply(bx, by);
                let (pcx, pcy) = transform.apply(cx, cy);
                out.extend_from_slice(&[2., pax, pay, pbx, pby, pcx, pcy]);
            }
            Element::Close => out.push(3.),
        }
    }
    out
}

impl BitmapContext {
    pub fn new(width: usize, height: usize, packed_rows: bool, track_pixels: bool) -> Option<Self> {
        let (width, height) = bitmap_dimensions(width as f64, height as f64, 1.)?;
        let bytes_per_row = if packed_rows {
            width * 4
        } else {
            (width * 4 + 63) & !63
        };
        let pixels = if track_pixels {
            vec![0u8; bytes_per_row.checked_mul(height)?]
        } else {
            Vec::new()
        };
        Some(Self {
            width,
            height,
            bytes_per_row,
            pixels,
            state: State {
                transform: Affine::IDENTITY,
                color: [0., 0., 0., 1.],
                area: RectBox::finite(0., 0., width as f64, height as f64),
                mask: None,
                antialiases: true,
                quality: Quality::Automatic,
                blend: Blend::Normal,
            },
            saved: Vec::new(),
            layers: Vec::new(),
            path: Vec::new(),
            allows_antialiasing: true,
            is_whole: true,
            track_pixels,
        })
    }

    fn flip(&self) -> Affine {
        Affine {
            a: 1.,
            b: 0.,
            c: 0.,
            d: -1.,
            tx: 0.,
            ty: self.height as f64,
        }
    }

    fn device(&self) -> Affine {
        self.state.transform.then(self.flip())
    }

    fn is_crisp(&self) -> bool {
        !(self.allows_antialiasing && self.state.antialiases)
    }

    pub fn query_state(&self) -> QueryState {
        let device = self.device();
        let clip_box = if self.state.area.is_null() {
            RectBox::Null
        } else {
            self.state.area.applying(invert_affine(device))
        };
        QueryState {
            ctm: self.state.transform,
            device,
            clip_box,
            quality: self.state.quality,
        }
    }

    pub fn apply(&mut self, op: &BitmapOp, images: &[Image<'_>]) {
        match op {
            BitmapOp::Save => self.saved.push(self.state.clone()),
            BitmapOp::Restore => {
                if let Some(last) = self.saved.pop() {
                    self.state = last;
                }
            }
            BitmapOp::Translate(x, y) => {
                let t = Affine {
                    tx: *x,
                    ty: *y,
                    ..Affine::IDENTITY
                };
                self.state.transform = t.then(self.state.transform);
            }
            BitmapOp::Scale(x, y) => {
                let t = Affine {
                    a: *x,
                    d: *y,
                    ..Affine::IDENTITY
                };
                self.state.transform = t.then(self.state.transform);
            }
            BitmapOp::Concat(t) => {
                self.state.transform = t.then(self.state.transform);
            }
            BitmapOp::FillColor(c) => self.state.color = *c,
            BitmapOp::BlendMode(b) => self.state.blend = *b,
            BitmapOp::AllowsAntialiasing(a) => self.allows_antialiasing = *a,
            BitmapOp::ShouldAntialias(a) => self.state.antialiases = *a,
            BitmapOp::Quality(q) => self.state.quality = *q,
            BitmapOp::AddRect(rect) => {
                let d = self.device();
                self.path.push((ClipShape::Rect(*rect), d));
            }
            BitmapOp::AddPath(elements) => {
                let encoded = encode_transformed_path(elements, self.device());
                self.path.push((ClipShape::Path(encoded), Affine::IDENTITY));
            }
            BitmapOp::ClipRect(rect) => {
                let d = self.device();
                let snaps = self.is_crisp();
                self.clip(&[(ClipShape::Rect(*rect), d)], false, snaps);
            }
            BitmapOp::ClipRoundedRect(rect, radius) => {
                let d = self.device();
                let snaps = self.is_crisp();
                let shape = if *radius > 0. {
                    ClipShape::RoundedRect(*rect, *radius)
                } else {
                    ClipShape::Rect(*rect)
                };
                self.clip(&[(shape, d)], false, snaps);
            }
            BitmapOp::ClipRects(rects) => {
                let d = self.device();
                let shapes: Vec<_> = rects.iter().map(|r| (ClipShape::Rect(*r), d)).collect();
                self.clip(&shapes, false, false);
            }
            BitmapOp::ClipPath(even_odd) => {
                let shapes = std::mem::take(&mut self.path);
                let snaps = self.is_crisp();
                self.clip(&shapes, *even_odd, snaps);
            }
            BitmapOp::BeginTransparencyLayer => {
                let next_pixels = if self.track_pixels {
                    vec![0u8; self.bytes_per_row * self.height]
                } else {
                    Vec::new()
                };
                let under = std::mem::replace(&mut self.pixels, next_pixels);
                self.layers
                    .push((under, self.state.clone(), self.saved.len()));
                self.state.mask = None;
                self.state.blend = Blend::Normal;
            }
            BitmapOp::EndTransparencyLayer => {
                let Some((under, prev_state, prev_saved)) = self.layers.pop() else {
                    return;
                };
                let drawn = std::mem::replace(&mut self.pixels, under);
                self.state = prev_state;
                self.saved.truncate(prev_saved);
                if self.track_pixels {
                    let Some(img) =
                        Image::new(&drawn, self.width, self.height, self.bytes_per_row)
                    else {
                        self.is_whole = false;
                        return;
                    };
                    let rect = Frame {
                        x: 0.,
                        y: 0.,
                        width: self.width as f64,
                        height: self.height as f64,
                    };
                    self.paint_image(img, rect, Quality::None, self.flip());
                }
            }
            BitmapOp::FillRect(rect) => {
                self.path.clear();
                if self.track_pixels {
                    if let RectBox::Finite(f) = *rect {
                        self.paint_fill(self.state.color, f, self.device());
                    }
                }
            }
            BitmapOp::ClearRect(rect) => {
                if self.track_pixels {
                    if let RectBox::Finite(f) = *rect {
                        self.paint_clear(f, self.device());
                    }
                }
            }
            BitmapOp::DrawImage(idx, rect) => {
                if self.track_pixels {
                    if let (Some(&img), RectBox::Finite(f)) = (images.get(*idx), *rect) {
                        self.paint_image(img, f, self.state.quality, self.device());
                    } else if images.get(*idx).is_none() {
                        self.is_whole = false;
                    }
                }
            }
            BitmapOp::DrawRawImage(idx, rect, quality, transform) => {
                if self.track_pixels {
                    if let (Some(&img), RectBox::Finite(f)) = (images.get(*idx), *rect) {
                        self.paint_image(img, f, *quality, *transform);
                    } else if images.get(*idx).is_none() {
                        self.is_whole = false;
                    }
                }
            }
            BitmapOp::Fail => {
                self.is_whole = false;
            }
        }
    }

    pub fn finish(self) -> Option<BitmapResult> {
        if !self.is_whole {
            return None;
        }
        Some(BitmapResult {
            width: self.width,
            height: self.height,
            bytes_per_row: self.bytes_per_row,
            pixels: self.pixels,
        })
    }

    fn clip(&mut self, shapes: &[(ClipShape, Affine)], even_odd: bool, snaps: bool) {
        self.path.clear();
        let mut frame = RectBox::Null;
        for (shape, transform) in shapes {
            let bounds = shape.bounds();
            if !bounds.is_null() {
                frame = frame.union(bounds.applying(*transform));
            }
        }
        if frame.is_null() {
            return;
        }
        let target = if snaps { frame.integral() } else { frame };
        self.state.area = self.state.area.intersection(target);
        let RectBox::Finite(area) = self.state.area else {
            self.state.mask = None;
            return;
        };
        if area.width <= 0. || area.height <= 0. {
            self.state.mask = None;
            return;
        }
        let first = shapes[0].1;
        if shapes.len() == 1
            && matches!(shapes[0].0, ClipShape::Rect(_))
            && ((first.b == 0. && first.c == 0.) || (first.a == 0. && first.d == 0.))
            && self.state.area == self.state.area.integral()
        {
            return;
        }
        if !self.track_pixels {
            return;
        }
        let mut program = Vec::new();
        for (shape, transform) in shapes {
            push_transform(&mut program, *transform);
            match shape {
                ClipShape::Rect(RectBox::Finite(r)) => {
                    program.push(0.);
                    push_rect_bounds(&mut program, *r);
                }
                ClipShape::RoundedRect(RectBox::Finite(r), radius) => {
                    program.push(2.);
                    program.push(*radius);
                    push_rect_bounds(&mut program, *r);
                }
                ClipShape::Path(path_prog) => {
                    program.push(3.);
                    let start = program.len();
                    program.extend_from_slice(path_prog);
                    if start < program.len() {
                        program[start] = if even_odd { 1. } else { 0. };
                    }
                }
                _ => {
                    program.push(0.);
                    program.extend_from_slice(&[0., 0., 0., 0.]);
                }
            }
        }
        let mut values = vec![0.0f32; self.width * self.height];
        if loom_pixels::coverage(&program, self.width, self.height, even_odd, &mut values).is_err()
        {
            values.fill(0.);
        } else {
            if self.is_crisp() {
                for v in &mut values {
                    *v = if *v > 1.0 / 512.0 { 1.0 } else { 0.0 };
                }
            }
            if let Some(prev) = &self.state.mask {
                for (v, p) in values.iter_mut().zip(prev.iter()) {
                    *v *= *p;
                }
            }
        }
        self.state.mask = Some(values);
    }

    fn clip_bounds(&self) -> Option<(std::ops::Range<usize>, std::ops::Range<usize>)> {
        let RectBox::Finite(area) = self.state.area else {
            return None;
        };
        if area.width <= 0. || area.height <= 0. {
            return None;
        }
        let RectBox::Finite(boxed) = self.state.area.integral() else {
            return None;
        };
        let left = (boxed.x as i64).clamp(0, self.width as i64) as usize;
        let right = ((boxed.x + boxed.width) as i64).clamp(left as i64, self.width as i64) as usize;
        let top = (boxed.y as i64).clamp(0, self.height as i64) as usize;
        let bottom =
            ((boxed.y + boxed.height) as i64).clamp(top as i64, self.height as i64) as usize;
        Some((left..right, top..bottom))
    }

    fn run_draw(&mut self, program: &[f64], images: &[Image<'_>]) {
        let Some((columns, rows)) = self.clip_bounds() else {
            return;
        };
        let page = Page {
            width: self.width,
            height: self.height,
            bytes_per_row: self.bytes_per_row,
            is_opaque: false,
        };
        let clip = Clip {
            columns,
            rows,
            mask: self.state.mask.as_deref(),
            is_crisp: self.is_crisp(),
        };
        if loom_pixels::draw(&mut self.pixels, &page, program, images, Some(&clip)).is_err() {
            self.is_whole = false;
        }
    }

    fn paint_fill(&mut self, color: [f64; 4], rect: Frame, transform: Affine) {
        let mut program = Vec::with_capacity(25);
        program.extend_from_slice(&[0., self.state.blend as u8 as f64, 1., 1.]);
        program.extend_from_slice(&color);
        push_transform(&mut program, transform);
        program.push(0.);
        push_rect_bounds(&mut program, rect);
        self.run_draw(&program, &[]);
    }

    fn paint_clear(&mut self, rect: Frame, transform: Affine) {
        let mut program = Vec::with_capacity(21);
        program.extend_from_slice(&[0., self.state.blend as u8 as f64, 1., 0.]);
        push_transform(&mut program, transform);
        program.push(0.);
        push_rect_bounds(&mut program, rect);
        self.run_draw(&program, &[]);
    }

    fn paint_image(&mut self, image: Image<'_>, rect: Frame, quality: Quality, transform: Affine) {
        let s = standardize(rect);
        let det = transform.a * transform.d - transform.b * transform.c;
        let frame = transform.bounds(s);
        if !(s.width > 0.
            && s.height > 0.
            && det != 0.
            && det.is_finite()
            && is_sane_frame(frame)
            && frame.x + frame.width > 0.
            && frame.x < self.width as f64
            && frame.y + frame.height > 0.
            && frame.y < self.height as f64)
        {
            return;
        }
        let mut program = Vec::with_capacity(26);
        program.extend_from_slice(&[0., self.state.blend as u8 as f64, 1., 3.]);
        push_transform(&mut program, transform);
        program.extend_from_slice(&[
            s.x,
            s.y,
            s.width,
            s.height,
            frame.x,
            frame.y,
            frame.x + frame.width,
            frame.y + frame.height,
            quality.program_code(),
            0.,
        ]);
        self.run_draw(&program, &[image]);
    }
}

pub fn decode_path(reader: &mut Reader<'_>) -> Option<Vec<Element>> {
    let count = reader.u32()? as usize;
    if count > reader.remaining() {
        return None;
    }
    let mut out = Vec::with_capacity(count.min(256));
    for _ in 0..count {
        match reader.u8()? {
            0 => out.push(Element::Move([reader.f64()?, reader.f64()?])),
            1 => out.push(Element::Line([reader.f64()?, reader.f64()?])),
            2 => out.push(Element::Curve(
                [reader.f64()?, reader.f64()?],
                [reader.f64()?, reader.f64()?],
                [reader.f64()?, reader.f64()?],
            )),
            3 => out.push(Element::Close),
            _ => return None,
        }
    }
    Some(out)
}

pub fn apply_ops(
    ctx: &mut BitmapContext,
    reader: &mut Reader<'_>,
    images: &[Image<'_>],
) -> Option<()> {
    let op_count = reader.u32()? as usize;
    if op_count > reader.remaining() {
        return None;
    }
    for _ in 0..op_count {
        let op = match reader.u8()? {
            0 => BitmapOp::Save,
            1 => BitmapOp::Restore,
            2 => BitmapOp::Translate(reader.f64()?, reader.f64()?),
            3 => BitmapOp::Scale(reader.f64()?, reader.f64()?),
            4 => BitmapOp::Concat(reader.affine()?),
            5 => BitmapOp::FillColor(reader.color_f64()?),
            6 => BitmapOp::BlendMode(Blend::from_u8(reader.u8()?)?),
            7 => BitmapOp::AllowsAntialiasing(reader.bool()?),
            8 => BitmapOp::ShouldAntialias(reader.bool()?),
            9 => BitmapOp::Quality(Quality::from_u8(reader.u8()?)?),
            10 => BitmapOp::AddRect(reader.rect_box()?),
            11 => BitmapOp::AddPath(decode_path(reader)?),
            12 => BitmapOp::ClipRect(reader.rect_box()?),
            13 => BitmapOp::ClipRoundedRect(reader.rect_box()?, reader.f64()?),
            14 => {
                let count = reader.u32()? as usize;
                if count > reader.remaining() {
                    return None;
                }
                let mut rects = Vec::with_capacity(count.min(64));
                for _ in 0..count {
                    rects.push(reader.rect_box()?);
                }
                BitmapOp::ClipRects(rects)
            }
            15 => BitmapOp::ClipPath(reader.bool()?),
            16 => BitmapOp::BeginTransparencyLayer,
            17 => BitmapOp::EndTransparencyLayer,
            18 => BitmapOp::FillRect(reader.rect_box()?),
            19 => BitmapOp::ClearRect(reader.rect_box()?),
            20 => BitmapOp::DrawImage(reader.u32()? as usize, reader.rect_box()?),
            21 => BitmapOp::DrawRawImage(
                reader.u32()? as usize,
                reader.rect_box()?,
                Quality::from_u8(reader.u8()?)?,
                reader.affine()?,
            ),
            22 => BitmapOp::Fail,
            _ => return None,
        };
        ctx.apply(&op, images);
    }
    Some(())
}

pub fn write_query_state(ctx: &BitmapContext, out: &mut Writer) {
    let state = ctx.query_state();
    out.affine(state.ctm);
    out.affine(state.device);
    out.rect_box(state.clip_box);
    out.u8(state.quality as u8);
}

pub fn query_packet(reader: &mut Reader<'_>) -> Option<Vec<u8>> {
    let width = reader.u32()? as usize;
    let height = reader.u32()? as usize;
    let mut ctx = BitmapContext::new(width, height, true, false)?;
    apply_ops(&mut ctx, reader, &[])?;
    let mut out = Writer::with_capacity(136);
    write_query_state(&ctx, &mut out);
    Some(out.into_bytes())
}

pub fn render_packet(reader: &mut Reader<'_>) -> Option<Vec<u8>> {
    let width = reader.u32()? as usize;
    let height = reader.u32()? as usize;
    let packed_rows = reader.bool()?;
    let image_count = reader.u32()? as usize;
    if image_count > reader.remaining() / 16 {
        return None;
    }
    let mut images = Vec::with_capacity(image_count.min(64));
    for _ in 0..image_count {
        let w = reader.u32()? as usize;
        let h = reader.u32()? as usize;
        let stride = reader.u32()? as usize;
        let bytes = reader.bytes_vec()?;
        images.push(Image::new(bytes, w, h, stride)?);
    }
    let mut ctx = BitmapContext::new(width, height, packed_rows, true)?;
    apply_ops(&mut ctx, reader, &images)?;
    let mut out = Writer::new();
    if let Some(result) = ctx.finish() {
        out.bool(true);
        out.u32(result.width as u32);
        out.u32(result.height as u32);
        out.u32(result.bytes_per_row as u32);
        out.bytes_slice(&result.pixels);
    } else {
        out.bool(false);
    }
    Some(out.into_bytes())
}
