use crate::scene_pictures::{
    DocumentScene, ModelLibrary, ModelResource, PanelTexture, ScenePictures, Trust,
};
use loom_runtime::layout::tree::Kind;
use loom_runtime::page::Snapshot;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

enum Asset {
    Model(Arc<ModelResource>),
    Sprite(PanelTexture),
    Taken,
}

pub struct Request {
    model: bool,
    trust: Trust,
    item: Mutex<Option<Asset>>,
    left: Arc<Mutex<usize>>,
}

impl Request {
    pub fn new(model: bool, trust: Trust, left: Arc<Mutex<usize>>) -> Self {
        Self { model, trust, left, item: Mutex::new(None) }
    }
}

pub fn deliver(request: &Request, width: usize, height: usize, data: &[u8]) -> bool {
    let Ok(mut item) = request.item.try_lock() else {
        return false;
    };
    let Ok(mut left) = request.left.lock() else {
        return false;
    };
    if item.is_some() || data.is_empty() || data.len() > *left {
        return false;
    }
    if request.model {
        if width != 0 || height != 0 {
            return false;
        }
        let Ok(model) = ModelLibrary::default().asset("", None, Some(data), request.trust) else {
            return false;
        };
        let cost = model.byte_cost().max(data.len());
        if cost > *left {
            return false;
        }
        *left -= cost;
        *item = Some(Asset::Model(model));
    } else {
        if width == 0
            || height == 0
            || width > 2048
            || height > 2048
            || width * height * 4 != data.len()
        {
            return false;
        }
        let cost = data.len() * 2;
        if cost > *left {
            return false;
        }
        let Ok(sprite) = PanelTexture::sprite(width, height, data.to_vec()) else {
            return false;
        };
        *left -= cost;
        *item = Some(Asset::Sprite(sprite));
    }
    true
}

#[derive(Default)]
pub struct Files<T> {
    session: Option<u64>,
    pub enabled: bool,
    tickets: HashMap<(bool, String), Option<(T, Arc<Request>)>>,
    left: Arc<Mutex<usize>>,
    pub sprites: HashMap<String, PanelTexture>,
}

impl<T: Default> Files<T> {
    pub fn has_arrived(&self) -> bool {
        self.tickets.values().flatten().any(|(_, request)| {
            request.item.try_lock().is_ok_and(|item| item.is_some())
        })
    }

    pub fn prepare(
        &mut self,
        s: &Snapshot<'_, '_>,
        pictures: &mut ScenePictures,
        sprites: bool,
        enable: impl FnOnce() -> bool,
        mut ask: impl FnMut(&str, bool, Arc<Request>) -> Option<T>,
    ) {
        let trust = match s.session.trust() {
            loom_runtime::model::Trust::App => Trust::App,
            loom_runtime::model::Trust::User => Trust::User,
            loom_runtime::model::Trust::Untrusted => Trust::Untrusted,
        };
        if self.session != Some(s.session_id) {
            if self.session.is_some() { pictures.models.clear(); }
            *self = Self {
                session: Some(s.session_id),
                enabled: s
                    .session
                    .document()
                    .tree
                    .nodes
                    .iter()
                    .any(|node| node.kind == Kind::Scene3D as u8)
                    && enable(),
                left: Arc::new(Mutex::new(trust.payload_limits().payload_bytes)),
                ..Self::default()
            };
        }
        if !self.enabled {
            return;
        }
        DocumentScene::visit_files(s.session, |name, model| {
            if !model && (!sprites || !matches!(trust, Trust::App))
                || name.is_empty()
                || name.len() > 800
                || self.tickets.len() >= 64
                || self.tickets.contains_key(&(model, name.to_owned()))
                || model && pictures.models.iter().any(|(loaded, _)| loaded == name)
            {
                return;
            }
            let request = Arc::new(Request::new(model, trust, self.left.clone()));
            if let Some(ticket) = ask(name, model, request.clone()) {
                self.tickets.insert((model, name.to_owned()), Some((ticket, request)));
            }
        });
        for ((_, name), ticket) in &mut self.tickets {
            let Some((_, request)) = ticket else { continue };
            let Ok(mut item) = request.item.try_lock() else { continue };
            let Some(asset) = item.take() else { continue };
            *item = Some(Asset::Taken);
            drop(item);
            pictures.await_sprite();
            match asset {
                Asset::Model(model) => pictures.models.push((name.clone(), model)),
                Asset::Sprite(sprite) => {
                    self.sprites.insert(name.clone(), sprite);
                }
                Asset::Taken => unreachable!(),
            }
            *ticket = None;
        }
    }
}
