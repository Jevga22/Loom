use super::UNIFORMS;
use super::cards::{BLADE, SIGHT, SPARK, SPOT};
use super::commands::Format;
use super::gloss::BLOCK;
use super::plan::{BONE, FACE, LETTERS, NUMBERS, PAINT, RECORD, SEAT};
use super::resources::{CORNER, MODEL_CORNER};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Pipeline {
    ShadowMesh,
    ShadowMeshLetters,
    ShadowModel,
    ShadowModelCut,
    ShadowModelLetters,
    Mesh,
    MeshLetters,
    Model,
    ModelCut,
    ModelClear,
    ModelLetters,
    Grass,
    Particle,
    Panel,
    Emitter,
    BrightEmitter,
    Vignette,
    BlurDown,
    BlurUp,
    GlossMesh,
    GlossModel,
    GlossEmitter,
    GlossBrightEmitter,
    InfoMesh,
    InfoModel,
    InfoGrass,
    InfoParticle,
    InfoPanel,
    AsciiDog,
    AsciiEdge,
    AsciiCell,
    AsciiFine,
    AsciiCompose,
    Material,
    Sprites,
}

pub(super) struct Row {
    pub vertex: &'static str,
    pub fragment: &'static str,
    pub formats: [Format; 3],
    pub samples: u8,
    pub blend: [u8; 4],
    pub records: [usize; 9],
    pub pictures: [u32; 2],
    pub stepped: Option<usize>,
}

pub(super) const STRIP: usize = 8;
const OWN: &str = "*";
const NONE: Format = Format::None;
const SHADOW: [Format; 3] = [NONE, NONE, Format::Depth];
const SCREEN: [Format; 3] = [Format::Bgra, NONE, Format::Depth];
const LINEAR: [Format; 3] = [Format::BgraLinear, NONE, Format::Depth];
const INFO: [Format; 3] = [Format::Bgra, Format::Rgba, Format::Depth];
const PICTURE: [Format; 3] = [Format::Bgra, NONE, NONE];
const LEVELS: [Format; 3] = [Format::Alpha, NONE, NONE];
const CELLS: [Format; 3] = [Format::Rgba, Format::Rgba, NONE];
const OPAQUE: [u8; 4] = [1, 0, 1, 0];
const OVER: [u8; 4] = [1, 5, 1, 5];
const ADDS: [u8; 4] = [1, 1, 1, 1];
const DARKENS: [u8; 4] = [0, 2, 0, 1];
const BY_ALPHA: [u8; 4] = [4, 5, 0, 1];

const MESH: [usize; 4] = [CORNER, RECORD, UNIFORMS, 0];
const MODEL: [usize; 4] = [MODEL_CORNER, RECORD, UNIFORMS, BONE];
const GRASS: [usize; 4] = [BLADE, RECORD, UNIFORMS, 32];
const PARTICLE: [usize; 4] = [SPOT, 0, UNIFORMS, 0];
const PANEL: [usize; 4] = [CORNER, RECORD, UNIFORMS, 32];
const EMITTER: [usize; 4] = [SPARK, 32, SIGHT, 0];
const GLOSS_MESH: [usize; 4] = [CORNER, BLOCK, SIGHT, 0];
const GLOSS_MODEL: [usize; 4] = [MODEL_CORNER, BLOCK, SIGHT, BONE];
const PLACED: [usize; 4] = [SEAT, 0, 0, 0];
const ALONE: [usize; 4] = [0; 4];

const NOTHING: [usize; 5] = [0; 5];
const LIT: [usize; 5] = [UNIFORMS, 0, 0, 0, 0];
const FACED: [usize; 5] = [UNIFORMS, 0, 0, 0, FACE];
const SHINY: [usize; 5] = [BLOCK, SIGHT, 0, 0, 0];
const TOLD: [usize; 5] = [NUMBERS, 0, 0, 0, 0];

const SUNNY: [u32; 2] = [1, 1];
const LETTERED: [u32; 2] = [0b101, 0b101];
const PICTURED: [u32; 2] = [0b11, 0b11];
const DRESSED: [u32; 2] = [0b111_0011, 0b1011];
const COATED: [u32; 2] = [0b1111, 0b111];

const fn row(
    vertex: &'static str,
    fragment: &'static str,
    formats: [Format; 3],
    blend: [u8; 4],
    corners: [usize; 4],
    faces: [usize; 5],
    pictures: [u32; 2],
) -> Row {
    let samples = if matches!(formats, [Format::Bgra | Format::BgraLinear, NONE, Format::Depth]) { 4 } else { 1 };
    let stepped = match corners {
        GRASS | PARTICLE | EMITTER => Some(0),
        MESH | MODEL | PANEL => Some(1),
        PLACED => Some(STRIP),
        _ => None,
    };
    let [a, b, c, d] = corners;
    let [e, f, g, h, i] = faces;
    Row { vertex, fragment, formats, samples, blend, records: [a, b, c, d, e, f, g, h, i], pictures, stepped }
}

static ROWS: [Row; 35] = [
    row("loom3dShadowVertex", "", SHADOW, OPAQUE, MESH, NOTHING, [0; 2]),
    row("loom3dShadowVertexGlyph", "loom3dShadowFragmentGlyph", SHADOW, OPAQUE, MESH, [0, 0, 0, LETTERS, 0], [0b100; 2]),
    row("loom3dModelShadowVertex", "", SHADOW, OPAQUE, MODEL, NOTHING, [0; 2]),
    row("loom3dModelShadowVertexCutout", "loom3dModelShadowFragmentCutout", SHADOW, OPAQUE, MODEL, [0, 0, 0, 0, FACE], [0b10; 2]),
    row("loom3dModelShadowVertexGlyph", "loom3dShadowFragmentGlyph", SHADOW, OPAQUE, MODEL, [0, 0, 0, LETTERS, 0], [0b100; 2]),
    row("loom3dVertex", "loom3dFragment", SCREEN, OPAQUE, MESH, LIT, SUNNY),
    row("loom3dVertexGlyph", "loom3dFragmentGlyph", SCREEN, OPAQUE, MESH, [UNIFORMS, 0, 0, LETTERS, 0], LETTERED),
    row("loom3dModelVertex", "loom3dModelFragment", SCREEN, OPAQUE, MODEL, FACED, DRESSED),
    row("loom3dModelVertex", "loom3dModelFragmentCut", SCREEN, OPAQUE, MODEL, FACED, DRESSED),
    row("loom3dModelVertex", "loom3dModelFragmentCut", SCREEN, OVER, MODEL, FACED, DRESSED),
    row("loom3dModelVertexGlyph", "loom3dModelFragmentGlyph", SCREEN, OPAQUE, MODEL, [UNIFORMS, 0, 0, LETTERS, FACE], [0b1_0111, 0b1111]),
    row("loom3dGrassVertex", "loom3dGrassFragment", SCREEN, OPAQUE, GRASS, LIT, LETTERED),
    row("loom3dParticleVertex", "loom3dGrassFragment", SCREEN, OPAQUE, PARTICLE, LIT, LETTERED),
    row("loom3dPanelVertex", "loom3dPanelFragment", SCREEN, OPAQUE, PANEL, LIT, PICTURED),
    row("loom3dEmitterVertex", "loom3dEmitterFragmentEncoded", SCREEN, OVER, EMITTER, NOTHING, [1; 2]),
    row("loom3dEmitterVertex", "loom3dEmitterFragmentEncoded", SCREEN, ADDS, EMITTER, NOTHING, [1; 2]),
    row("loom3dVignetteVertex", "loom3dVignetteFragment", SCREEN, DARKENS, ALONE, LIT, [0; 2]),
    row("loom3dTiltShiftVertex", "loom3dTiltShiftDown", PICTURE, OPAQUE, ALONE, NOTHING, [1; 2]),
    row("loom3dTiltShiftVertex", "loom3dTiltShiftUp", PICTURE, BY_ALPHA, ALONE, [32, 0, 0, 0, 0], [1; 2]),
    row("loom3dGlossMeshVertex", "loom3dGlossFragment", LINEAR, OPAQUE, GLOSS_MESH, SHINY, COATED),
    row("loom3dGlossModelVertex", "loom3dGlossFragment", LINEAR, OPAQUE, GLOSS_MODEL, SHINY, COATED),
    row("loom3dEmitterVertex", "loom3dEmitterFragment", LINEAR, OVER, EMITTER, NOTHING, [1; 2]),
    row("loom3dEmitterVertex", "loom3dEmitterFragment", LINEAR, ADDS, EMITTER, NOTHING, [1; 2]),
    row("loom3dVertex", "loom3dFragmentG", INFO, OPAQUE, MESH, LIT, SUNNY),
    row("loom3dModelVertex", "loom3dModelFragmentG", INFO, OPAQUE, MODEL, FACED, DRESSED),
    row("loom3dGrassVertex", "loom3dGrassFragmentG", INFO, OPAQUE, GRASS, LIT, LETTERED),
    row("loom3dParticleVertex", "loom3dGrassFragmentG", INFO, OPAQUE, PARTICLE, LIT, LETTERED),
    row("loom3dPanelVertex", "loom3dPanelFragmentG", INFO, OPAQUE, PANEL, LIT, PICTURED),
    row("loomAsciiVertex", "loomAsciiDog", LEVELS, OPAQUE, ALONE, NOTHING, [1, 0]),
    row("loomAsciiVertex", "loomAsciiEdge", LEVELS, OPAQUE, ALONE, NOTHING, [0b111, 0]),
    row("loomAsciiVertex", "loomAsciiCell", CELLS, OPAQUE, ALONE, TOLD, [0b111, 1]),
    row("loomAsciiVertex", "loomAsciiFine", CELLS, OPAQUE, ALONE, TOLD, [0b1111, 1]),
    row("loomAsciiVertex", "loomAsciiCompose", PICTURE, OPAQUE, ALONE, TOLD, [0xff, 1]),
    row("loom3dMaterialVertex", OWN, SCREEN, OPAQUE, MESH, [0, 0, 0, 0, PAINT], [0b1110_0000, 0b11_0000]),
    row(OWN, OWN, SCREEN, OVER, PLACED, [SEAT, 0, 0, 0, 0], [0b1110, 0b11]),
];

pub(super) static SHADER: Row = row(OWN, OWN, PICTURE, OPAQUE, ALONE, NOTHING, [0; 2]);

pub const ASCII: u64 = {
    let mut bits = 0;
    let mut row = Pipeline::InfoMesh as u64;
    while row <= Pipeline::AsciiCompose as u64 {
        bits |= 1 << row;
        row += 1;
    }
    bits
};

pub const PLAIN: u64 = 1 << Pipeline::Mesh as u64;

impl Pipeline {
    pub(super) fn row(self) -> &'static Row {
        &ROWS[self as usize]
    }

    pub(super) fn informed(self, is_ascii: bool) -> Self {
        match self {
            Self::Mesh if is_ascii => Self::InfoMesh,
            Self::Model if is_ascii => Self::InfoModel,
            Self::Grass if is_ascii => Self::InfoGrass,
            Self::Particle if is_ascii => Self::InfoParticle,
            Self::Panel if is_ascii => Self::InfoPanel,
            _ => self,
        }
    }
}

pub fn table() -> String {
    let mut text = String::new();
    for row in &ROWS {
        let fragment = if row.fragment.is_empty() { "-" } else { row.fragment };
        let _ = write!(text, "{} {fragment}", row.vertex);
        let numbers = row.formats.map(|format| format as usize).into_iter().chain([usize::from(row.samples)]);
        let numbers = numbers.chain(row.blend.map(usize::from)).chain(row.records);
        for number in numbers.chain(row.pictures.map(|bits| bits as usize)).chain([row.stepped.unwrap_or(9)]) {
            let _ = write!(text, " {number}");
        }
        text.push('\n');
    }
    text
}

pub fn library() -> String {
    [include_str!("scene.metal"), include_str!("gloss.metal"), include_str!("blur.metal"), include_str!("ascii.metal")]
        .concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(text: &str, name: &str) -> usize {
        match name {
            "float4x4" => return 64,
            "float4" | "uint4" => return 16,
            "packed_float3" => return 12,
            "ushort4" | "uint2" => return 8,
            "float" | "uint" | "char4" | "uchar4" => return 4,
            _ => {}
        }
        let start = text.find(&format!("struct {name} {{")).unwrap_or_else(|| panic!("{name} is missing"));
        let body = &text[start + name.len() + 9..start + text[start..].find('}').unwrap()];
        let members = body.split(';').map(str::trim).filter(|member| !member.is_empty());
        members
            .map(|member| {
                let (kind, names) = member.split_once(' ').unwrap();
                let count = |name: &str| name.split_once('[').map_or(1, |(_, n)| n.trim_end_matches(']').parse().unwrap());
                size(text, kind) * names.split(',').map(count).sum::<usize>()
            })
            .sum()
    }

    fn arguments(text: &str, name: &str) -> ([usize; 5], [u32; 2]) {
        let start = text.find(&format!(" {name}(")).unwrap_or_else(|| panic!("{name} is missing"));
        let head = &text[start..start + text[start..].find(" {").unwrap()];
        let number = |part: &str| part[..part.find(')').unwrap()].parse::<usize>().unwrap();
        let mut records = [0; 5];
        let parts: Vec<_> = head.split("[[buffer(").collect();
        for (before, after) in parts.iter().zip(&parts[1..]) {
            let argument = before.rsplit([',', '(']).next().unwrap().trim();
            let kind = argument.trim_start_matches("const device ").trim_start_matches("constant ").split(' ').next();
            records[number(after)] = size(text, kind.unwrap());
        }
        let bits = |kind: &str| head.split(&format!("[[{kind}(")).skip(1).fold(0, |bits, part| bits | 1 << number(part));
        (records, [bits("texture"), bits("sampler")])
    }

    #[test]
    fn every_row_names_shaders_and_all_that_they_read() {
        let text = library();
        for row in &ROWS {
            let (corners, faces) = row.records.split_at(4);
            let fits = |given: &[usize], read: [usize; 5]| {
                given.iter().zip(read).all(|(&given, read)| given >= read && (given > 0) == (read > 0))
            };
            if row.vertex == OWN {
                continue;
            }
            let (read, pictures) = arguments(&text, row.vertex);
            assert!(fits(corners, read) && read[4] == 0 && pictures == [0; 2], "{} {read:?}", row.vertex);
            if row.fragment == OWN {
                continue;
            }
            let (read, pictures) = if row.fragment.is_empty() { Default::default() } else { arguments(&text, row.fragment) };
            assert!(fits(faces, read), "{} {read:?}", row.fragment);
            assert_eq!(pictures, row.pictures, "{}", row.fragment);
        }
        assert_eq!(table().lines().count(), ROWS.len());
        let first = "loom3dShadowVertex - 0 0 252 1 1 0 1 0 20 80 1024 0 0 0 0 0 0 0 0 1";
        assert_eq!(table().lines().next(), Some(first));
        assert_eq!(table().lines().last(), Some("* * 80 0 252 4 1 5 1 5 160 0 0 0 160 0 0 0 0 14 3 8"));
        assert_eq!(Pipeline::Sprites as usize + 1, ROWS.len());
    }
}
