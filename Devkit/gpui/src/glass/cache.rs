use gpui::{EffectContents, EffectImage, EffectTexture};
use std::{collections::HashMap, rc::Rc};

pub const MAX_ENTRIES: usize = 128;
pub const MAX_COST: u64 = 256 << 20;

pub struct Fresh {
    pub id: u64,
    pub definition: Box<[u8]>,
    pub dependencies: Vec<Rc<EffectImage>>,
    pub cost: u64,
    pub image: Rc<EffectImage>,
}

struct Kept {
    fresh: Fresh,
    used: u64,
}

#[derive(Default)]
pub struct Cache {
    entries: HashMap<u64, Kept>,
    cost: u64,
    tick: u64,
}

impl Cache {
    pub fn find_pixels(
        &self,
        id: u64,
        texture: EffectTexture,
        pixels: &[u8],
        padding: &[u8],
    ) -> Option<Rc<EffectImage>> {
        let kept = &self.entries.get(&id)?.fresh;
        let EffectContents::Pixels(bytes) = &kept.image.contents else {
            return None;
        };
        (kept.image.texture == texture && *kept.definition == *padding && bytes == pixels)
            .then(|| kept.image.clone())
    }

    pub fn find_steps(
        &self,
        id: u64,
        definition: &[u8],
        dependencies: &[Rc<EffectImage>],
    ) -> Option<Rc<EffectImage>> {
        let kept = &self.entries.get(&id)?.fresh;
        let same = *kept.definition == *definition
            && kept.dependencies.len() == dependencies.len()
            && kept
                .dependencies
                .iter()
                .zip(dependencies)
                .all(|(a, b)| Rc::ptr_eq(a, b));
        same.then(|| kept.image.clone())
    }

    pub fn commit(&mut self, used: &[u64], fresh: Vec<Fresh>) {
        self.tick += 1;
        for entry in fresh {
            self.remove(entry.id);
            if entry.cost <= MAX_COST {
                self.cost += entry.cost;
                self.entries.insert(
                    entry.id,
                    Kept {
                        fresh: entry,
                        used: self.tick,
                    },
                );
            }
        }
        for id in used {
            if let Some(kept) = self.entries.get_mut(id) {
                kept.used = self.tick;
            }
        }
        while self.entries.len() > MAX_ENTRIES || self.cost > MAX_COST {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, kept)| kept.used)
                .map(|(id, _)| *id)
            else {
                break;
            };
            self.remove(oldest);
        }
    }

    fn remove(&mut self, id: u64) {
        if let Some(kept) = self.entries.remove(&id) {
            self.cost -= kept.fresh.cost;
        }
    }

    #[cfg(test)]
    pub fn definition_bytes(&self, id: u64) -> usize {
        self.entries[&id].fresh.definition.len()
    }

    #[cfg(test)]
    pub fn totals(&self) -> (usize, u64) {
        (self.entries.len(), self.cost)
    }
}
