use crate::page::{
    frame::Writer,
    host::{Asker, FUNCTION},
    input::{list, packet, text},
};
use crate::sounds::{Speaker, is_builtin};
use loom_audio_mixer::{Session, Song, Sound};
use loom_audio_payload::Limits;
use loom_runtime::{
    host::LibraryCall,
    model::{Trust, Value},
    session::Input,
    values::{Result, Values},
};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

const LONGEST_NAME: usize = 200;
const QUESTION: &str = "audio.source";

pub(in crate::page) struct Seat {
    asker: Asker,
    trust: Trust,
    room: OnceLock<(Arc<Speaker>, u64)>,
    calls: Mutex<Vec<(String, Vec<u8>)>>,
    known: Mutex<Option<([u64; 2], Option<Source>)>>,
    is_shown: AtomicBool,
    own: Option<Source>,
}

#[derive(Clone)]
pub(super) struct Source {
    pub(super) is_allowed: bool,
    scope: Option<String>,
}

pub(super) struct Wanted<'a> {
    name: &'a str,
    ticket: u64,
}

fn is_name(name: &str) -> bool {
    (1..=LONGEST_NAME).contains(&name.len())
        && !name.contains(['/', '\\'])
        && !name.starts_with('.')
}

impl Seat {
    pub(in crate::page) fn new(asker: Asker, trust: Trust) -> Self {
        Self {
            asker,
            trust,
            room: OnceLock::new(),
            calls: Mutex::default(),
            known: Mutex::default(),
            is_shown: AtomicBool::new(false),
            own: None,
        }
    }

    pub(in crate::page) fn with_files(mut self, files: Option<u64>) -> Self {
        self.own = Some(Source { is_allowed: true, scope: files.map(crate::audio::scope) });
        self
    }

    pub(in crate::page) fn perform(&self, name: &str, args: &[Value], values: Values<'_>) -> bool {
        let Some(action) = name.strip_prefix("audio.") else {
            return false;
        };
        let mut w = Writer(b"LPI1".to_vec());
        let written = w.byte(6).and_then(|()| w.count(args.len()));
        let written =
            written.and_then(|()| args.iter().try_for_each(|&arg| w.value(values, arg, 0)));
        if written.is_some() {
            let mut calls = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
            calls.push((action.to_owned(), w.0));
        }
        true
    }

    pub(super) fn take_calls(&self) -> Vec<(String, Vec<u8>)> {
        std::mem::take(&mut self.calls.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub(super) fn room(&self) -> (&Arc<Speaker>, u64) {
        let (speaker, id) = self.room.get_or_init(|| {
            let speaker = Speaker::current();
            let id = speaker.open();
            (speaker, id)
        });
        (speaker, *id)
    }

    pub(super) fn trust(&self) -> Trust {
        self.trust
    }

    pub(super) fn with<R>(&self, work: impl FnOnce(&mut Session<'_>) -> R) -> R {
        let (speaker, id) = self.room();
        speaker.with(id, work)
    }

    pub(super) fn heard<R>(&self, work: impl FnOnce(&mut Session<'_>) -> R) -> Option<R> {
        self.room.get().map(|(speaker, id)| speaker.with(*id, work))
    }

    pub(super) fn has_room(&self) -> bool {
        self.room.get().is_some()
    }

    pub(super) fn silences(&self) -> u64 {
        self.room
            .get()
            .map_or(0, |(speaker, id)| speaker.silences(*id))
    }

    pub(super) fn given(&self) -> u64 {
        let room = self.room.get();
        room.map_or(0, |(speaker, id)| speaker.given(*id))
    }

    pub(super) fn take_late(&self) -> HashSet<String> {
        let room = self.room.get();
        room.map(|(speaker, id)| speaker.take_late(*id))
            .unwrap_or_default()
    }

    pub(super) fn show(&self) {
        self.is_shown.store(true, Ordering::Relaxed);
    }

    pub(super) fn source(&self) -> Option<Source> {
        let heard = [self.given(), self.silences()];
        let known = {
            let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
            known.clone().filter(|(at, _)| *at == heard)
        };
        known.map_or_else(|| self.ask(None), |(_, source)| source)
    }

    fn ask(&self, wanted: Option<Wanted<'_>>) -> Option<Source> {
        let (speaker, id) = self.room();
        let heard = [speaker.given(id), speaker.silences(id)];
        let source = self.question(id, wanted);
        speaker.answered(id);
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if source.is_some() || self.is_shown.load(Ordering::Relaxed) {
            *known = Some((heard, source.clone()));
        }
        source
    }

    fn question(&self, id: u64, wanted: Option<Wanted<'_>>) -> Option<Source> {
        if let Some(own) = &self.own {
            let is_allowed = wanted.is_none();
            if let Some(Wanted { name, .. }) = wanted {
                crate::audio::report_unknown(name);
            }
            return Some(Source { is_allowed, ..own.clone() });
        }
        let number = |n: u64| i64::try_from(n).ok().map(Input::Int);
        let mut args = vec![number(id)?];
        if let Some(Wanted { name, ticket }) = wanted {
            args.extend([Input::Text(name), number(ticket)?]);
        }
        let mut request = Writer(Vec::new());
        request.string(QUESTION)?;
        request.count(args.len())?;
        for arg in args {
            crate::page::library::input(&mut request, arg)?;
        }
        self.asker.ask_with(FUNCTION, &mut request.0, |reply| {
            packet(reply, |value| {
                let &[Input::Bool(is_allowed), scope] = list(value)? else {
                    return None;
                };
                Some(Source {
                    is_allowed,
                    scope: text(scope).map(str::to_owned),
                })
            })
        })
    }

    pub(super) fn call_card(&self) {
        let room = self.room.get();
        if room.is_some_and(|(speaker, id)| speaker.take_call(*id)) {
            self.ask(None);
        }
    }

    fn limits(&self, scope: Option<&str>) -> Option<Limits> {
        match (self.trust, scope) {
            (Trust::Untrusted, _) | (Trust::User, None) => None,
            (Trust::User, Some(_)) => Some(Limits::PLUGIN),
            (Trust::App, _) => Some(Limits::STANDARD),
        }
    }

    pub(super) fn play(&self, sound: Sound, source: &Source) {
        let name = sound.name.clone();
        self.with(|session| session.expect(sound));
        self.fetch(&name, source);
    }

    pub(super) fn play_song(&self, song: Song, source: &Source) {
        let name = song.name.clone();
        self.with(|session| session.expect_song(song));
        self.fetch(&name, source);
    }

    pub(super) fn fetch(&self, name: &str, source: &Source) {
        let (speaker, id) = self.room();
        if !is_name(name) || speaker.is_missing(id, name) {
            return speaker.refuse(id, name);
        }
        if is_builtin(name) {
            return speaker.make_builtin(id, name);
        }
        let Some(limits) = self.limits(source.scope.as_deref()) else {
            return if self.trust == Trust::Untrusted {
                speaker.refuse(id, name)
            } else {
                speaker.miss(id, name)
            };
        };
        let Some(ticket) = speaker.request(id, source.scope.as_deref(), name, limits) else {
            return;
        };
        if let Some(scope) = source.scope.as_deref()
            && crate::audio::request(scope, name, ticket)
        {
            return;
        }
        let answer = self.ask(Some(Wanted { name, ticket }));
        if !answer.is_some_and(|source| source.is_allowed) && speaker.withdraw(id, name, ticket) {
            speaker.refuse(id, name);
        }
    }

    fn seconds(&self, name: &str) -> Option<f64> {
        let (speaker, id) = self.room();
        if is_builtin(name) {
            if let Some(seconds) = speaker.seconds(None, name) {
                return Some(seconds);
            }
            speaker.make_builtin(id, name);
            return speaker.seconds(None, name);
        }
        if !is_name(name) || self.trust == Trust::Untrusted || speaker.is_missing(id, name) {
            return None;
        }
        let source = self.source()?;
        let scope = source.scope.as_deref();
        let known = speaker.seconds(scope, name);
        if known.is_some() || !source.is_allowed {
            return known;
        }
        self.fetch(name, &source);
        speaker.seconds(scope, name)
    }

    pub(in crate::page) fn answer(
        &self,
        name: &str,
        args: &[Value],
        call: &mut LibraryCall<'_, '_>,
    ) -> Result<()> {
        let first = match args.first() {
            Some(Value::String(id)) => call.values().string(*id)?.to_owned(),
            _ => String::new(),
        };
        call.answer(match name {
            "audio.duration" => {
                let seconds = self.seconds(&first);
                seconds.map_or(Input::Null, |seconds| {
                    Input::Double((seconds * 1000.).round() / 1000.)
                })
            }
            "audio.playing" => {
                let is_playing = self.heard(|session| session.is_playing(&first));
                Input::Bool(is_playing.unwrap_or(false))
            }
            "audio.voices" => {
                let voices = self.heard(|session| session.active_voices());
                Input::Int(voices.unwrap_or(0) as i64)
            }
            _ => Input::Null,
        })
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        if let Some((speaker, id)) = self.room.get() {
            speaker.close(*id);
        }
    }
}
