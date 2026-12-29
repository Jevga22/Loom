use super::{HashMap, Record, Value};
use loom_raster_3d::{Filter, Gloss, GlossMap, Texture, WrapMode};

struct Slide {
    by: [f32; 2],
    wait: f64,
    span: f64,
    every: f64,
    power: f32,
    back: bool,
    from: f64,
}

impl Slide {
    fn read(spec: Record<'_>) -> Self {
        let number = |name, fallback, least, most| {
            spec.get(name).and_then(|v| spec.values.double(v)).filter(|v| v.is_finite()).map_or(fallback, |v: f64| v.clamp(least, most))
        };
        Self {
            by: spec.range("by", [0.; 2]),
            wait: number("wait", 0., 0., 3600.),
            span: number("span", 1., 0.01, 3600.),
            every: number("every", 0., 0., 7200.),
            power: number("power", 1., 0.1, 10.) as f32,
            back: spec.boolean("back", false),
            from: number("from", 0., 0., 1e12),
        }
    }

    fn offset(&self, time: f64) -> [f32; 2] {
        let travel = self.wait + self.span * if self.back { 2. } else { 1. };
        let moved = ((self.from + time) % self.every.max(travel) - self.wait) / self.span;
        let part = (if self.back && moved > 1. { 2. - moved } else { moved }).clamp(0., 1.) as f32;
        let part = if self.power == 1. { part } else { 1. - (1. - part).powf(self.power) };
        self.by.map(|v| v * part)
    }
}

struct Image {
    name: String,
    transform: [f32; 4],
    slide: Option<Slide>,
    wrap: WrapMode,
    filter: Filter,
}

impl Image {
    fn read(material: Record<'_>, field: &str) -> Option<Self> {
        let spec = Record::new(material.values, material.get(field)?);
        let name = material.text(field).or_else(|| spec.text("asset"))?;
        if name.is_empty() {
            return None;
        }
        let [u, v] = spec.range("scale", [1.; 2]);
        let [x, y] = spec.range("offset", [0.; 2]);
        Some(Self {
            name: name.chars().take(200).collect(),
            transform: [u, v, x, y],
            slide: matches!(spec.get("slide"), Some(Value::Record(_)))
                .then(|| Slide::read(Record::new(spec.values, spec.get("slide").unwrap_or(Value::Null)))),
            wrap: match spec.text("wrap") {
                Some("repeat") => WrapMode::Repeat,
                Some("mirror") => WrapMode::Mirror,
                Some("zero") => WrapMode::Zero,
                _ => WrapMode::Clamp,
            },
            filter: match spec.text("filter") {
                Some("nearest") => Filter::Nearest,
                Some("linear") => Filter::Linear,
                _ => Filter::Trilinear,
            },
        })
    }

    fn bind(&self, textures: &HashMap<String, Texture>, time: f64) -> Option<GlossMap> {
        let [u, v, x, y] = self.transform;
        let [right, down] = self.slide.as_ref().map_or([0.; 2], |slide| slide.offset(time));
        Some(GlossMap {
            texture: textures.get(&self.name)?.clone(),
            transform: [u, v, x + right, y + down],
            wrap: self.wrap,
            filter: self.filter,
        })
    }
}

pub(crate) struct Material {
    pub tint: u32,
    base: Gloss,
    texture: Option<Image>,
    emissive: Option<Image>,
}

impl Material {
    pub(super) fn read(spec: Record<'_>, tint: u32) -> Self {
        let texture = Image::read(spec, "texture");
        let emissive = Image::read(spec, "emissive");
        Self {
            tint,
            base: Gloss {
                emission: spec.float("emission", f32::from(emissive.is_some())).clamp(0., 100.),
                metalness: spec.float("metalness", 0.).clamp(0., 1.),
                roughness: spec.float("roughness", 0.5).clamp(0., 1.),
                clearcoat: spec.float("clearcoat", 0.).clamp(0., 1.),
                coat_roughness: spec.float("coatRoughness", 0.).clamp(0., 1.),
                fill: spec.float("fill", 0.).clamp(0., 10.),
                ..Gloss::default()
            },
            texture,
            emissive,
        }
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.texture.iter().chain(&self.emissive).map(|image| image.name.as_str())
    }

    pub(crate) fn slides(&self) -> bool {
        self.texture.iter().chain(&self.emissive).any(|image| image.slide.is_some())
    }

    pub(crate) fn bind(&self, textures: &HashMap<String, Texture>, time: f64) -> Option<Gloss> {
        let mut surface = self.base.clone();
        if let Some(image) = &self.texture {
            surface.texture = Some(image.bind(textures, time)?);
        }
        if let Some(image) = &self.emissive {
            surface.glow = Some(image.bind(textures, time)?);
        }
        Some(surface)
    }
}
