use crate::{Model, Place, Rule, Words};

pub enum Block {
    F32(Vec<f32>),
    U32(Vec<u32>),
    U16(Vec<u16>),
    U8(Vec<u8>),
    Lent {
        start: u64,
        end: u64,
        size: usize,
        count: usize,
        rules: Vec<Rule>,
    },
}

#[derive(Default)]
pub struct Table(pub Vec<u32>);

impl Table {
    pub fn word(&mut self, value: u32) {
        self.0.push(value)
    }

    pub fn count(&mut self, value: usize) {
        self.0.push(value as u32)
    }

    pub fn index(&mut self, value: i32) {
        self.0.push(value as u32)
    }

    pub fn float(&mut self, value: f32) {
        self.0.push(value.to_bits())
    }

    pub fn name(&mut self, text: &str) {
        self.count(text.len());
        self.0.extend(text.bytes().map(u32::from))
    }
}

#[derive(Default)]
struct Handed {
    table: Table,
    blocks: Vec<Block>,
    lent: Option<(Vec<Place>, usize, u64)>,
}

impl Handed {
    fn next(&mut self, size: usize) -> bool {
        let Some((places, cursor, base)) = self.lent.as_mut() else {
            return false;
        };
        let Some(place) = places.get_mut(*cursor).filter(|p| p.size == size) else {
            return false;
        };
        *cursor += 1;
        let count = (place.end - place.start) / size;
        let edges = [place.start, place.end].map(|edge| *base + edge as u64);
        self.table.count(count);
        for edge in edges {
            self.table.word(edge as u32);
            self.table.word((edge >> 32) as u32)
        }
        self.blocks.push(Block::Lent {
            start: edges[0],
            end: edges[1],
            size,
            count,
            rules: std::mem::take(&mut place.rules),
        });
        true
    }

    fn floats(&mut self, words: Words<'_>) {
        if words.1.is_some() && self.next(4) {
            return;
        }
        let values: Vec<f32> = words.floats().collect();
        self.table.count(values.len());
        if !values.is_empty() {
            self.blocks.push(Block::F32(values))
        }
    }

    fn bytes(&mut self, bytes: &[u8]) {
        if self.next(1) {
            return;
        }
        self.table.count(bytes.len());
        if !bytes.is_empty() {
            self.blocks.push(Block::U8(bytes.to_vec()))
        }
    }
}

impl Model<'_> {
    pub fn handed(&self) -> (Vec<u32>, Vec<Block>) {
        self.handed_from(None)
    }

    pub(crate) fn lent(&self, places: Vec<Place>, base: u64) -> (Vec<u32>, Vec<Block>) {
        self.handed_from(Some((places, 0, base)))
    }

    fn handed_from(&self, lent: Option<(Vec<Place>, usize, u64)>) -> (Vec<u32>, Vec<Block>) {
        let mut out = Handed {
            lent,
            ..Handed::default()
        };
        for count in [
            self.materials.len(),
            self.textures.len(),
            self.meshes.len(),
            self.joints.len(),
            self.clips.len(),
            self.morph_clips.len(),
        ] {
            out.table.count(count)
        }
        for m in &self.materials {
            for value in m.color {
                out.table.float(value)
            }
            out.table.float(m.metalness);
            out.table.float(m.roughness);
            out.table.index(m.texture);
            out.table.word(m.lighting);
            out.table.word(u32::from(m.double_sided));
            out.table.name(m.name);
            out.table.word(m.surface.coverage);
            out.table.float(m.surface.cutoff);
            out.table.word(m.surface.wrap);
            for value in m.surface.emission {
                out.table.float(value)
            }
            out.table.index(m.surface.emission_texture);
            out.table.word(m.surface.emission_wrap);
            out.table
                .word(m.normal.map_or(u32::MAX, |(texture, _)| texture));
            out.table.float(m.normal.map_or(1.0, |(_, scale)| scale));
            out.table.word(m.finish.unwrap_or(u32::MAX));
        }
        for t in &self.textures {
            out.table.count(t.width);
            out.table.count(t.height);
            out.bytes(t.rgba);
        }
        for m in &self.meshes {
            out.table.index(m.material);
            out.table.name(m.name);
            out.floats(m.positions);
            out.floats(m.normals);
            out.floats(m.texcoords);
            if !out.next(2) {
                out.table.count(m.joint_indices.len());
                if !m.joint_indices.is_empty() {
                    let joints = m.joint_indices.iter().map(|j| u16::from_le_bytes(*j));
                    out.blocks.push(Block::U16(joints.collect()))
                }
            }
            out.floats(m.joint_weights);
            out.floats(m.cards);
            out.bytes(m.colors);
            out.table.count(m.targets.len());
            if !m.targets.is_empty() {
                out.floats(m.morph_weights)
            }
            for target in &m.targets {
                out.floats(target.positions);
                out.floats(target.normals);
            }
            if !(m.indices.1.is_some() && out.next(4)) {
                let indices: Vec<u32> = m.indices.integers().collect();
                out.table.count(indices.len());
                if !indices.is_empty() {
                    out.blocks.push(Block::U32(indices))
                }
            }
        }
        for j in &self.joints {
            out.table.name(j.name);
            out.table.index(j.parent);
            out.table.0.extend(j.transform.integers());
        }
        for clip in &self.clips {
            out.table.name(clip.name);
            out.table.float(clip.duration);
            out.table.count(clip.tracks.len());
            out.table.count(clip.events.len());
            for track in &clip.tracks {
                out.table.word(track.joint);
                out.floats(track.times);
                out.floats(track.translations);
                out.floats(track.rotations);
                out.floats(track.scales);
            }
            for event in &clip.events {
                out.table.float(event.time);
                out.table.name(event.name);
            }
        }
        for clip in &self.morph_clips {
            out.table.name(clip.name);
            out.table.float(clip.duration);
            out.table.count(clip.tracks.len());
            for track in &clip.tracks {
                out.table.word(track.mesh);
                out.floats(track.times);
                out.floats(track.weights);
            }
        }
        (out.table.0, out.blocks)
    }
}
