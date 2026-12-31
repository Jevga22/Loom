use crate::runner::elements::Elements;
use super::{Screen, Value, kind_of, string};
use crate::Record;
use loom_compiler::PropKey;
use loom_runtime::{
    display::{Grid, Scene},
    model::Frame,
};
use std::collections::{BTreeMap, HashMap};

struct Seen {
    name: String,
    owners: Vec<u64>,
    frame: Frame,
    opacity: f64,
}

fn show(shown: &mut Record, name: &str, frame: Frame, opacity: f64) {
    if shown.len() < 512 {
        let place = [frame.x, frame.y, frame.width, frame.height, opacity];
        shown.set(name, Value::list(place.map(Value::Double).to_vec()));
    }
}

#[derive(Default)]
pub(super) struct Motion {
    scene: Scene,
    seen: BTreeMap<u64, Seen>,
}

impl Motion {
    pub fn sample(&mut self, screen: &mut Screen<'_>) -> Result<Value, String> {
        if screen.games.is_some() {
            screen.draw_games()?;
        } else {
            screen.snapshot_scene(Grid::default(), &mut self.scene);
        }
        let drawn = screen.games.as_ref().and_then(|games| games.scene()).unwrap_or(&self.scene);
        let nodes = screen.runtime.instances();
        let page = &screen.viewport.page;
        let instances: HashMap<u32, usize> = (0..nodes.len())
            .filter_map(|i| Some((page.element(i)?, i)))
            .collect();
        let secrets = screen.redactor();
        let id = |i| {
            Some(string(screen, i, PropKey::Id)).filter(|id| !id.is_empty() && !secrets.hides(id))
        };
        let mut now = BTreeMap::new();
        let mut shown = Record::empty();
        page.presented(
            drawn,
            screen.viewport.size,
            |element, frame, opacity| {
                let Some(&i) = instances.get(&element) else {
                    return;
                };
                let name = id(i).unwrap_or_else(|| {
                    let owner = screen.ancestors(i).find_map(id).unwrap_or_default();
                    let kind = kind_of(screen, i).map_or("", |kind| kind.name());
                    format!("@{owner}.{}.{kind}", nodes[i].node.0)
                });
                let owners = screen.ancestors(i).map(|i| nodes[i].identity.0).collect();
                let seen = Seen {
                    name,
                    owners,
                    frame,
                    opacity,
                };
                show(&mut shown, &seen.name, frame, opacity);
                now.insert(nodes[i].identity.0, seen);
            },
        );
        let exits = &drawn.exits;
        for exit in &exits.samples {
            let Some(root) = self.seen.get(&exit.id).map(|root| root.frame) else {
                continue;
            };
            let entered = exits.sources.iter().find(|source| source.id == exit.id);
            let (pose, turn) = exit.since(entered.and_then(|source| source.entered));
            let (dx, dy) = (exit.frame.x - root.x, exit.frame.y - root.y);
            let leaving: Vec<u64> = self
                .seen
                .iter()
                .filter(|(id, seen)| seen.owners.contains(&exit.id) && !now.contains_key(id))
                .map(|(&id, _)| id)
                .collect();
            for id in leaving {
                let Some(seen) = self.seen.remove(&id) else {
                    continue;
                };
                let still = Frame {
                    x: seen.frame.x + dx,
                    y: seen.frame.y + dy,
                    ..seen.frame
                };
                if shown.get(&seen.name).is_none() {
                    show(
                        &mut shown,
                        &seen.name,
                        turn.bounds(still),
                        seen.opacity * pose.opacity,
                    );
                }
                now.insert(id, seen);
            }
        }
        self.seen = now;
        Ok(Value::Record(shown))
    }
}
