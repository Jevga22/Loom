mod seat;
#[cfg(test)]
mod tests;

use super::{
    LivePage,
    frame::Writer,
    input::{list, packet, text, truth},
};
use loom_audio_mixer::{Listener, Pause, Place, Settings, Song, Sound, Volumes};
use loom_runtime::{
    layout::tree::Kind,
    model::{Trust, Value},
    page::Snapshot,
    session::{EvaluatedProperty, Input, Session},
    values::Values,
};
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashSet};

pub(super) use seat::Seat;
use seat::Source;

const NAME: u16 = 48;
const PHYSICS: u16 = 152;
const SOUND: u16 = 220;
const AUDIO: u16 = 221;
const LONGEST_NAME: usize = 200;
const MOST_LOOPS_OF_A_SOUND: usize = 16;
const MOST_PRELOADED: usize = 32;
const MOST_TRIGGER_BYTES: usize = 1 << 20;
const QUIET_FADE: f64 = 0.05;
const LONGEST_FADE: f64 = 10.;
const SONG_FADE: f64 = 1.;
const LONGEST_SONG_FADE: f64 = 30.;

#[derive(Default)]
pub(super) struct Audio {
    has_sound: Option<bool>,
    seen: Option<Seen>,
    config: Config,
    overrides: Volumes,
    declared: String,
    plays_declared: bool,
    emitters: BTreeMap<u64, Emitter>,
    named: u64,
    has_waiting: bool,
    is_paused: bool,
    listener: Option<usize>,
    ear: [f32; 2],
}

#[derive(Clone, Copy, PartialEq)]
struct Seen {
    revision: u64,
    silences: u64,
    given: u64,
    has_scene: bool,
}

struct Emitter {
    key: String,
    name: String,
    trigger: Vec<u8>,
    volume: f32,
    pitch: f32,
    fade: f64,
    is_looping: bool,
    is_stopped: bool,
}

struct Rights {
    voices: usize,
    volume: f32,
    emitters: usize,
    has_music: bool,
}

struct Config {
    volumes: Volumes,
    voices: usize,
    range: Option<f32>,
    rolloff: f32,
    is_binaural: bool,
    is_paused: bool,
    listener: String,
    music: Option<String>,
    loops_music: bool,
    crossfade: f64,
}

struct Turn<'a> {
    seat: &'a Seat,
    snapshot: &'a Snapshot<'a, 'static>,
    source: OnceCell<Option<Source>>,
}

#[derive(Clone, Copy)]
struct Fields<'a> {
    values: Values<'a>,
    record: Value,
}

pub(super) fn sync(live: &mut LivePage) {
    let LivePage {
        audio,
        page,
        library,
        ..
    } = live;
    let Some(seat) = library.sound().filter(|_| audio.has_sound != Some(false)) else {
        return;
    };
    let Ok(snapshot) = page.snapshot() else {
        return;
    };
    let uses = || uses_sound(snapshot.session);
    if *audio.has_sound.get_or_insert_with(uses) && snapshot.layout.element(0).is_some() {
        seat.show();
        audio.hear(&Turn {
            seat,
            snapshot: &snapshot,
            source: OnceCell::new(),
        });
        seat.call_card();
    }
}

pub(super) fn follow(live: &mut LivePage) {
    let LivePage { audio, page, library, .. } = live;
    let Some(seat) = library.sound().filter(|seat| audio.has_sound == Some(true) && seat.has_room()) else {
        return;
    };
    let Ok(snapshot) = page.snapshot() else {
        return;
    };
    if snapshot.layout.element(0).is_some() {
        audio.follow(&Turn { seat, snapshot: &snapshot, source: OnceCell::new() });
    }
}

fn uses_sound(session: &Session<'_>) -> bool {
    let document = session.document();
    let names = document
        .functions
        .iter()
        .filter_map(|&name| document.constants.string(name));
    let mut properties = document.tree.properties.iter();
    names.into_iter().any(|name| name.starts_with("audio."))
        || properties.any(|property| matches!(property.key, SOUND | AUDIO))
}

fn finite(number: f64) -> Option<f32> {
    Some(number as f32).filter(|number| number.is_finite())
}

fn number(value: Input<'_>) -> Option<f32> {
    finite(super::input::number(value)?)
}

fn seconds(asked: Option<f32>, usual: f64, longest: f64) -> f64 {
    asked.map_or(usual, f64::from).clamp(0., longest)
}

fn property(properties: &[EvaluatedProperty], key: u16) -> Value {
    let mut properties = properties.iter().rev();
    let found = properties.find(|property| property.key == key && property.action.is_none());
    found.map_or(Value::Null, |property| property.value)
}

impl Rights {
    fn of(trust: Trust) -> Self {
        let (voices, volume, emitters, has_music) = match trust {
            Trust::Untrusted => (4, 0.5, 8, false),
            Trust::User => (16, 1., 64, true),
            Trust::App => (32, 1., 256, true),
        };
        Self {
            voices,
            volume,
            emitters,
            has_music,
        }
    }
}

impl<'a> Fields<'a> {
    fn get(self, name: &str) -> Option<Value> {
        let Value::Record(id) = self.record else {
            return None;
        };
        let (keys, fields) = self.values.record(id).ok()?;
        let at = keys
            .iter()
            .position(|&key| self.values.string(key) == Ok(name))?;
        fields.get(at).copied()
    }

    fn number(self, name: &str) -> Option<f32> {
        finite(self.values.double(self.get(name)?)?)
    }

    fn flag(self, name: &str) -> Option<bool> {
        self.values.truth(self.get(name)?).ok()
    }

    fn text(self, name: &str) -> &'a str {
        match self.get(name) {
            Some(Value::String(id)) => self.values.string(id).unwrap_or_default(),
            _ => "",
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            volumes: Volumes::default(),
            voices: 1,
            range: None,
            rolloff: 1.,
            is_binaural: false,
            is_paused: false,
            listener: String::new(),
            music: None,
            loops_music: true,
            crossfade: SONG_FADE,
        }
    }
}

impl Config {
    fn read(fields: Fields<'_>, trust: Trust) -> Self {
        let volume = |name| fields.number(name).unwrap_or(1.).clamp(0., 1.);
        let most = Rights::of(trust).voices as f32;
        let usual = Self::default();
        Self {
            volumes: Volumes {
                master: volume("volume"),
                effects: volume("effectsVolume"),
                music: volume("musicVolume"),
            },
            voices: fields.number("voices").unwrap_or(most).clamp(1., most) as usize,
            range: fields.number("range").map(|range| range.max(0.)),
            rolloff: fields
                .number("rolloff")
                .map_or(usual.rolloff, |rolloff| rolloff.clamp(0., 8.)),
            is_binaural: fields.text("spatial") == "hrtf",
            is_paused: fields.flag("paused").unwrap_or(usual.is_paused),
            listener: fields.text("listener").to_owned(),
            music: fields.get("music").map(|_| fields.text("music").to_owned()),
            loops_music: fields.flag("loopMusic").unwrap_or(usual.loops_music),
            crossfade: seconds(
                fields.number("crossfade"),
                usual.crossfade,
                LONGEST_SONG_FADE,
            ),
        }
    }

    fn settings(&self, overrides: Volumes, range: f32, trust: Trust) -> Settings {
        let (own, rights) = (self.volumes, Rights::of(trust));
        Settings {
            volumes: Volumes {
                master: (own.master * overrides.master).min(rights.volume),
                effects: own.effects * overrides.effects,
                music: own.music * overrides.music,
            },
            voices: self.voices,
            range,
            rolloff: self.rolloff,
            is_binaural: self.is_binaural,
            allows_music: rights.has_music,
        }
    }
}

impl<'a> Turn<'a> {
    fn source(&self) -> Option<&Source> {
        let source = self.source.get_or_init(|| self.seat.source());
        source.as_ref().filter(|source| source.is_allowed)
    }

    fn property(&self, index: usize, key: u16) -> Value {
        let session = self.snapshot.session;
        let instance = session.instances().get(index);
        let properties =
            instance.and_then(|instance| instance.properties.slice(session.properties()));
        properties.map_or(Value::Null, |properties| property(properties, key))
    }

    fn fields(&self, record: Value) -> Fields<'a> {
        Fields {
            values: self.snapshot.session.values(),
            record,
        }
    }

    fn count(&self) -> usize {
        self.snapshot.session.instances().len()
    }

    fn identity(&self, index: usize) -> Option<u64> {
        Some(self.snapshot.session.instances().get(index)?.identity.0)
    }

    fn named(&self, name: &str) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        let values = self.snapshot.session.values();
        (0..self.count()).find(|&index| match self.property(index, NAME) {
            Value::String(id) => values.string(id) == Ok(name),
            _ => false,
        })
    }

    fn middle(&self, index: usize) -> Option<[f32; 2]> {
        let Snapshot {
            session,
            layout,
            display,
            ..
        } = self.snapshot;
        let at = layout.seen_middle(layout.element(index)?, session, display.drawing())?;
        Some(at.map(|side| side as f32))
    }

    fn place(&self, index: usize) -> Option<Place> {
        let inside = self.snapshot.session.sound_position(self.identity(index)?);
        inside
            .map(Place::Space)
            .or_else(|| self.middle(index).map(Place::Flat))
    }

    fn waits_for_its_scene(&self, index: usize) -> bool {
        let session = self.snapshot.session;
        let instances = session.instances();
        let up = |&at: &usize| Some(instances.get(at)?.parent? as usize);
        let mut above = std::iter::successors(Some(index), up).filter_map(|at| instances.get(at));
        let scene = above.find(|instance| instance.kind == Kind::Scene3D as u8);
        scene.is_some_and(|scene| session.mounted_scene(scene.identity.0).is_none())
    }

    fn point(&self, sides: &[Input<'_>]) -> Option<Place> {
        let side = |at: usize| match sides.get(at) {
            Some(&side @ (Input::Int(_) | Input::Double(_))) => number(side),
            _ => Some(0.),
        };
        let [x, y, z] = [side(0)?, side(1)?, side(2)?];
        let has_scene = self.snapshot.session.scene_listener().is_some();
        match sides.len() {
            0 | 1 => None,
            2 => Some(Place::Flat([x, y])),
            _ if has_scene => Some(Place::Space([x, y, z])),
            _ => Some(Place::Flat([x, y])),
        }
    }

    fn physics_is_paused(&self) -> bool {
        let mut worlds = (0..self.count()).map(|index| self.property(index, PHYSICS));
        let world = worlds.find(|world| *world != Value::Null);
        world
            .and_then(|world| self.fields(world).flag("paused"))
            .unwrap_or(false)
    }

    fn play(&self, sound: Sound) {
        if let Some(source) = self.source() {
            self.seat.play(sound, source);
        }
    }

    fn play_on(&self, index: usize, sound: Sound) {
        let (target, place) = (self.identity(index), self.place(index));
        self.play(Sound {
            target,
            place,
            ..sound
        });
    }

    fn play_song(&self, song: Song) {
        if let Some(source) = self.source() {
            self.seat.play_song(song, source);
        }
    }

    fn stop(&self, key: &str, fade: f64) {
        self.seat.with(|session| session.stop(key, fade));
    }
}

impl Audio {
    fn hear(&mut self, turn: &Turn<'_>) {
        let seen = Seen {
            revision: turn.snapshot.revision,
            silences: turn.seat.silences(),
            given: turn.seat.given(),
            has_scene: turn.snapshot.session.has_scene(),
        };
        let is_silenced = self
            .seen
            .is_some_and(|before| before.silences != seen.silences);
        let late = turn.seat.take_late();
        let is_new = (self.seen.replace(seen) != Some(seen)) | !late.is_empty();
        if is_silenced {
            self.declared.clear();
            self.plays_declared = false;
            for emitter in self.emitters.values_mut() {
                emitter.is_looping = false;
            }
        }
        let previous = is_new.then(|| self.configure(turn));
        self.follow(turn);
        for (action, args) in turn.seat.take_calls() {
            packet(&args, |args| self.perform(turn, &action, list(args)?));
        }
        if let Some(previous) = previous {
            self.play_declared(turn, &previous, &late);
        }
        for emitter in self.emitters.values_mut() {
            emitter.is_looping &= emitter.is_stopped || !late.contains(&emitter.name);
        }
        if is_new || self.has_waiting {
            self.play_emitters(turn);
        }
        for name in &late {
            if turn.seat.with(|session| session.expects(name))
                && let Some(source) = turn.source()
            {
                turn.seat.fetch(name, source);
            }
        }
    }

    fn configure(&mut self, turn: &Turn<'_>) -> Config {
        let Snapshot {
            session,
            layout,
            display,
            ..
        } = turn.snapshot;
        let configs = (0..turn.count()).map(|index| (index, turn.property(index, AUDIO)));
        let found = configs
            .into_iter()
            .find(|(_, config)| *config != Value::Null);
        let record = found.map_or(Value::Null, |(_, config)| config);
        let trust = turn.seat.trust();
        let config = Config::read(turn.fields(record), trust);
        let own = found.and_then(|(index, _)| {
            let frame = layout
                .layout
                .tree
                .nodes
                .get(layout.element(index)? as usize)?
                .frame;
            Some((turn.middle(index)?, [frame.width, frame.height]))
        });
        let surface = display
            .surface()
            .map_or([0.; 2], |(size, _)| [size.width, size.height]);
        let whole = || (surface.map(|side| (side / 2.) as f32), surface);
        let (ear, [width, height]) = own.unwrap_or_else(whole);
        let has_scene = session.scene_listener().is_some();
        let side = if has_scene {
            0.
        } else {
            width.max(height) as f32
        };
        self.ear = ear;
        self.listener = turn.named(&config.listener);
        self.is_paused = config.is_paused || turn.physics_is_paused();
        let settings = config.settings(self.overrides, config.range.unwrap_or(side), trust);
        turn.seat.with(|session| session.update(settings));
        std::mem::replace(&mut self.config, config)
    }

    fn follow(&self, turn: &Turn<'_>) {
        let Snapshot {
            session: page,
            display,
            ..
        } = turn.snapshot;
        let scene = page.scene_listener();
        let is_still = display
            .drawing()
            .is_some_and(|drawing| drawing.physics_paused());
        let is_paused = self.is_paused || is_still || scene.is_some_and(|(_, is_paused)| is_paused);
        let own = self.listener.and_then(|index| turn.place(index));
        turn.seat.with(|session| {
            session.pause(Pause::Game, is_paused);
            session.set_ear(match own {
                Some(Place::Flat(at)) => at,
                _ => self.ear,
            });
            if let Some(([eye, forward, up], _)) = scene {
                let position = match own {
                    Some(Place::Space(at)) => at,
                    _ => eye,
                };
                session.set_listener(Listener {
                    position,
                    forward,
                    up,
                });
            }
            let targets: Vec<_> = session.targets().collect();
            let count = if targets.is_empty() { 0 } else { turn.count() };
            for index in 0..count {
                if let Some(target) = turn
                    .identity(index)
                    .filter(|target| targets.contains(target))
                    && let Some(place) = turn.place(index)
                {
                    session.follow(target, place);
                }
            }
        });
    }

    fn play_declared(&mut self, turn: &Turn<'_>, previous: &Config, late: &HashSet<String>) {
        let config = &self.config;
        let Some(music) = &config.music else {
            return;
        };
        let is_changed = config.music != previous.music;
        self.plays_declared |= is_changed;
        let is_late = self.plays_declared && late.contains(music);
        if is_late || is_changed && *music != self.declared {
            self.declared.clone_from(music);
            if music.is_empty() {
                return turn
                    .seat
                    .with(|session| session.stop_song(config.crossfade));
            }
            turn.play_song(Song {
                name: music.clone(),
                fade: config.crossfade,
                volume: 1.,
                loops: config.loops_music,
            });
        } else if config.loops_music != previous.loops_music && *music == self.declared {
            turn.seat
                .with(|session| session.set_song_loops(config.loops_music));
        }
    }

    fn play_emitters(&mut self, turn: &Turn<'_>) {
        let mut before = std::mem::take(&mut self.emitters);
        let most = Rights::of(turn.seat.trust()).emitters;
        let mut trigger_bytes = 0;
        self.has_waiting = false;
        for index in (1..turn.count()).chain(0..turn.count().min(1)) {
            let record = turn.property(index, SOUND);
            let (Value::Record(_), Some(id)) = (record, turn.identity(index)) else {
                continue;
            };
            if turn.waits_for_its_scene(index) {
                self.has_waiting = true;
                continue;
            }
            let fields = turn.fields(record);
            let mut trigger = Writer(Vec::new());
            let is_read = trigger.value(
                fields.values,
                fields.get("trigger").unwrap_or(Value::Null),
                0,
            );
            trigger_bytes += trigger.0.len();
            if is_read.is_none()
                || trigger_bytes > MOST_TRIGGER_BYTES
                || self.emitters.len() == most
            {
                break;
            }
            let emitter = self.play_emitter(turn, index, fields, trigger.0, before.remove(&id));
            self.emitters.insert(id, emitter);
        }
        for gone in before.into_values().filter(|gone| gone.is_looping) {
            turn.stop(&gone.key, gone.fade);
        }
    }

    fn play_emitter(
        &mut self,
        turn: &Turn<'_>,
        index: usize,
        fields: Fields<'_>,
        trigger: Vec<u8>,
        old: Option<Emitter>,
    ) -> Emitter {
        let name = Some(fields.text("name")).filter(|name| name.len() <= LONGEST_NAME);
        let name = name.unwrap_or_default().to_owned();
        let is_playing = fields.flag("playing").unwrap_or(true) && !name.is_empty();
        let loops = fields.flag("loop").unwrap_or(false);
        let is_fired = match &old {
            Some(old) => fields.get("trigger").is_some() && old.trigger != trigger,
            None => fields.get("trigger").is_none(),
        };
        let looping = old.as_ref().filter(|old| old.is_looping);
        let is_looping = is_playing && loops && (looping.is_some() || turn.source().is_some());
        let key = old.as_ref().map(|old| old.key.clone()).unwrap_or_else(|| {
            self.named += 1;
            format!("~r{}", self.named)
        });
        let volume = fields.number("volume").unwrap_or(1.);
        let pitch = fields.number("pitch").unwrap_or(1.);
        let fade = seconds(fields.number("fade"), QUIET_FADE, LONGEST_FADE);
        if looping.is_some() && !is_looping {
            turn.stop(&key, fade);
        }
        let is_started = is_looping && looping.is_none_or(|old| old.name != name);
        if is_started || is_playing && !loops && is_fired {
            let voices = fields
                .number("voices")
                .unwrap_or(4.)
                .clamp(1., MOST_LOOPS_OF_A_SOUND as f32);
            let sound = Sound {
                name: name.clone(),
                key: if loops { key.clone() } else { String::new() },
                volume,
                pan: fields.number("pan").unwrap_or(0.),
                pitch,
                is_pitched: fields.get("pitch").is_some(),
                loops,
                limit: if loops {
                    MOST_LOOPS_OF_A_SOUND
                } else {
                    voices as usize
                },
                range: fields.number("range").unwrap_or(0.).max(0.),
                ..Sound::default()
            };
            if fields.flag("spatial").unwrap_or(true) {
                turn.play_on(index, sound);
            } else {
                turn.play(sound);
            }
        } else if is_looping
            && looping.is_some_and(|old| (old.volume, old.pitch) != (volume, pitch))
        {
            turn.seat
                .with(|session| session.set(&key, Some(volume), Some(pitch)));
        }
        Emitter {
            key,
            name,
            trigger,
            volume,
            pitch,
            fade,
            is_looping,
            is_stopped: is_looping && !is_started && looping.is_some_and(|old| old.is_stopped),
        }
    }

    fn perform(&mut self, turn: &Turn<'_>, action: &str, args: &[Input<'_>]) -> Option<()> {
        let is_always_heard =
            matches!(action, "pause" | "resume" | "volume") || action.starts_with("stop");
        if !is_always_heard {
            turn.source()?;
        }
        let number = |at: usize| number(*args.get(at)?);
        let name = |at: usize| args.get(at).and_then(|&arg| text(arg)).unwrap_or_default();
        let (volume, pitch) = (number(2).unwrap_or(1.), number(3).unwrap_or(1.));
        let is_pitched = (pitch - 1.).abs() > 0.001;
        let sound = Sound {
            name: name(0).to_owned(),
            volume,
            pitch,
            is_pitched,
            ..Sound::default()
        };
        match action {
            "play" => {
                let (volume, pan) = (number(1).unwrap_or(1.), number(2).unwrap_or(0.));
                turn.play(Sound {
                    volume,
                    pan,
                    ..sound
                });
            }
            "playAt" => {
                let place = Some(turn.point(list(*args.get(1)?)?)?);
                turn.play(Sound { place, ..sound });
            }
            "playOn" => turn.play_on(
                turn.named(name(0))?,
                Sound {
                    name: name(1).to_owned(),
                    ..sound
                },
            ),
            "start" if !name(0).is_empty() => {
                let sound = Sound {
                    name: name(1).to_owned(),
                    key: name(0).to_owned(),
                    is_pitched: true,
                    loops: true,
                    limit: MOST_LOOPS_OF_A_SOUND,
                    ..sound
                };
                match turn.named(name(4)) {
                    Some(index) => turn.play_on(index, sound),
                    None => turn.play(sound),
                }
            }
            "stop" => {
                for emitter in self.emitters.values_mut() {
                    let is_called = [&emitter.key, &emitter.name]
                        .iter()
                        .any(|own| *own == name(0));
                    emitter.is_stopped |= emitter.is_looping && is_called;
                }
                turn.stop(name(0), seconds(number(1), QUIET_FADE, LONGEST_FADE));
            }
            "set" => turn
                .seat
                .with(|session| session.set(name(0), number(1), number(2))),
            "stopAll" => {
                for emitter in self.emitters.values_mut() {
                    emitter.is_stopped = emitter.is_looping;
                }
                turn.seat.with(|session| session.stop_all(QUIET_FADE));
            }
            "pause" | "resume" => turn
                .seat
                .with(|session| session.pause(Pause::User, action == "pause")),
            "preload" => {
                let source = turn.source()?;
                let names = list(*args.first()?)?.iter().take(MOST_PRELOADED);
                names
                    .filter_map(|&name| text(name))
                    .for_each(|name| turn.seat.fetch(name, source));
            }
            "music" => {
                name(0).clone_into(&mut self.declared);
                self.plays_declared = false;
                turn.play_song(Song {
                    name: name(0).to_owned(),
                    fade: seconds(number(1), SONG_FADE, LONGEST_SONG_FADE),
                    volume,
                    loops: args.get(3).is_none_or(|&loops| truth(loops)),
                });
            }
            "stopMusic" => {
                self.declared.clear();
                self.plays_declared = false;
                let fade = seconds(number(0), SONG_FADE, LONGEST_SONG_FADE);
                turn.seat.with(|session| session.stop_song(fade));
            }
            "volume" => {
                let volume = number(1)?.clamp(0., 1.);
                *match name(0) {
                    "master" => &mut self.overrides.master,
                    "effects" => &mut self.overrides.effects,
                    "music" => &mut self.overrides.music,
                    _ => return None,
                } = volume;
                turn.seat.with(|session| {
                    let range = session.settings().range;
                    session.update(
                        self.config
                            .settings(self.overrides, range, turn.seat.trust()),
                    );
                });
            }
            _ => {}
        }
        Some(())
    }
}
