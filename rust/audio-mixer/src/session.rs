use crate::engine::Output;
use crate::{Clip, Decks, Graph, Kind, Listener, Placement, Player, Volumes};
use std::sync::Arc;

const MOST_VOICES: usize = 32;
const TAIL_SECONDS: f64 = 0.05;
const FRAME_SECONDS: f64 = 1.0 / 60.0;
const LATE_SECONDS: f64 = 0.35;
const FARTHEST: f32 = 60.0;
const HEARD: f32 = 0.0005;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Flat([f32; 2]),
    Space([f32; 3]),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub name: String,
    pub key: String,
    pub volume: f32,
    pub pan: f32,
    pub pitch: f32,
    pub is_pitched: bool,
    pub loops: bool,
    pub limit: usize,
    pub target: Option<u64>,
    pub place: Option<Place>,
    pub range: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub name: String,
    pub fade: f64,
    pub volume: f32,
    pub loops: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub volumes: Volumes,
    pub voices: usize,
    pub range: f32,
    pub rolloff: f32,
    pub is_binaural: bool,
    pub allows_music: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Pause {
    User,
    Game,
    Hidden,
}

pub(crate) struct Wait {
    pub(crate) began: f64,
    pub(crate) persists: bool,
    since: f64,
}

struct Fade {
    start: f64,
    length: f64,
    from: f32,
}

struct Voice {
    player: Player,
    kind: Kind,
    clip: Option<Arc<Clip>>,
    sound: Sound,
    gain: f32,
    ends: f64,
    fade: Option<Fade>,
    serial: u64,
    wait: Option<Wait>,
    volume: f32,
    pan: f32,
    point: [f32; 3],
    is_binaural: bool,
    lane: Option<usize>,
}

struct Track {
    player: Player,
    clip: Option<Arc<Clip>>,
    wait: Option<Wait>,
    volume: f32,
}

struct Room {
    settings: Settings,
    ear: [f32; 2],
    listener: Listener,
}

pub(crate) struct State {
    pub(crate) graph: Graph,
    is_attached: bool,
    room: Room,
    pauses: [bool; 3],
    paused_at: Option<f64>,
    voices: Vec<Voice>,
    tracks: Vec<Track>,
    decks: Decks,
    song: String,
    loading: Vec<(Sound, f64)>,
    next_song: Option<Song>,
    serial: u64,
}

pub struct Session<'a> {
    pub(crate) state: &'a mut State,
    pub(crate) output: &'a mut Output,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            name: String::new(),
            key: String::new(),
            volume: 1.0,
            pan: 0.0,
            pitch: 1.0,
            is_pitched: false,
            loops: false,
            limit: 4,
            target: None,
            place: None,
            range: 0.0,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volumes: Volumes::default(),
            voices: MOST_VOICES,
            range: 0.0,
            rolloff: 1.0,
            is_binaural: false,
            allows_music: true,
        }
    }
}

fn length(clip: &Clip) -> f64 {
    clip.frames() as f64 / f64::from(clip.rate())
}

impl Sound {
    fn is_3d(&self) -> bool {
        matches!(self.place, Some(Place::Space(_)))
    }
}

impl Voice {
    fn new(player: Player, kind: Kind) -> Self {
        Self {
            player,
            kind,
            clip: None,
            sound: Sound::default(),
            gain: 1.0,
            ends: 0.0,
            fade: None,
            serial: 0,
            wait: None,
            volume: 1.0,
            pan: 0.0,
            point: [0.0; 3],
            is_binaural: false,
            lane: None,
        }
    }

    fn is_active(&self) -> bool {
        self.clip.is_some()
    }

    fn ends(&self) -> f64 {
        let fade = self.fade.as_ref();
        fade.map_or(self.ends, |fade| self.ends.min(fade.start + fade.length))
    }

    fn is_heard(&self, now: f64, is_paused: bool) -> bool {
        self.is_active() && (self.sound.loops || is_paused || self.ends() > now)
    }

    fn is_called(&self, key: &str) -> bool {
        self.is_active() && (self.sound.key == key || self.sound.name == key)
    }

    fn halt(&mut self, output: &mut Output) {
        output.control.stop(self.player);
        output.sweep_later();
        output.lane(self.player, false);
        (self.clip, self.wait, self.fade) = (None, None, None);
    }

    fn load(&mut self, output: &mut Output) {
        if let Some(clip) = &self.clip {
            let loops = self.sound.loops;
            output.control.load(self.player, clip, loops, 0.0);
        }
    }

    fn put(&mut self, output: &mut Output, room: &Room) {
        let mut level = self.sound.volume * self.gain;
        if let Some(Place::Space(point)) = self.sound.place {
            self.point_at(output, point);
        } else {
            let offset = match self.sound.place {
                Some(Place::Flat([x, y])) => Some([x - room.ear[0], y - room.ear[1], 0.0]),
                _ => None,
            };
            let own = Some(self.sound.range).filter(|range| *range > 0.0);
            let range = own.unwrap_or(room.settings.range);
            let placement = Placement::new(self.sound.pan, offset, range, room.settings.rolloff);
            if self.kind == Kind::Spatial {
                self.point_at(output, placement.point(&room.listener));
            } else if (self.pan - placement.pan).abs() > HEARD {
                self.pan = placement.pan;
                output.control.set_pan(self.player, placement.pan);
            }
            level *= placement.attenuation;
        }
        if (self.volume - level).abs() > HEARD {
            self.volume = level;
            output.control.set_volume(self.player, level);
        }
    }

    fn point_at(&mut self, output: &mut Output, point: [f32; 3]) {
        let apart = [0, 1, 2].map(|axis| (point[axis] - self.point[axis]).powi(2));
        let is_near = apart.iter().sum::<f32>() < 1e-8;
        if !is_near {
            self.point = point;
            output.control.set_position(self.player, point);
        }
    }

    fn set_binaural(&mut self, output: &mut Output, is_binaural: bool) {
        if self.is_binaural != is_binaural {
            self.is_binaural = is_binaural;
            output.control.set_binaural(self.player, is_binaural);
        }
        let lane = output.lane(self.player, is_binaural);
        if self.lane != lane {
            self.lane = lane;
            output.control.set_lane(self.player, lane);
        }
    }
}

impl State {
    pub(crate) fn new(graph: Graph) -> Self {
        Self {
            graph,
            is_attached: false,
            room: Room {
                settings: Settings::default(),
                ear: [0.0; 2],
                listener: Listener::default(),
            },
            pauses: [false; 3],
            paused_at: None,
            voices: Vec::new(),
            tracks: Vec::new(),
            decks: Decks::default(),
            song: String::new(),
            loading: Vec::new(),
            next_song: None,
            serial: 0,
        }
    }

    fn is_paused(&self) -> bool {
        self.paused_at.is_some()
    }

    fn deck(&self) -> usize {
        self.decks.current as usize
    }

    fn is_heard(&self, now: f64) -> bool {
        self.decks.is_playing(now, self.is_paused())
            || self.voices.iter().any(|voice| voice.is_heard(now, false))
    }

    pub(crate) fn next(&self, now: f64) -> Option<f64> {
        if self.is_paused() {
            return None;
        }
        if self.decks.fading || self.voices.iter().any(|voice| voice.fade.is_some()) {
            return Some(now + FRAME_SECONDS);
        }
        let voices = self.voices.iter().filter(|voice| voice.is_active());
        let voices = voices.map(Voice::ends);
        let decks = self.decks.decks.iter().filter(|deck| deck.active);
        let ends = voices.chain(decks.map(|deck| deck.ends));
        ends.filter(|end| end.is_finite()).min_by(f64::total_cmp)
    }

    pub(crate) fn waiting(
        &mut self,
    ) -> impl Iterator<Item = (Player, Option<usize>, &mut Option<Wait>)> {
        let voices = self.voices.iter_mut();
        let voices = voices.map(|voice| (voice.player, voice.lane, &mut voice.wait));
        let tracks = self.tracks.iter_mut();
        voices.chain(tracks.map(|track| (track.player, None, &mut track.wait)))
    }

    pub(crate) fn players(&self) -> impl Iterator<Item = Player> {
        self.voices.iter().map(|voice| voice.player)
    }

    pub(crate) fn lanes(&self) -> impl Iterator<Item = (usize, [f32; 3])> {
        let voices = self.voices.iter().filter(|voice| voice.is_active());
        let listener = &self.room.listener;
        voices.filter_map(|voice| Some((voice.lane?, listener.direction(voice.point))))
    }
}

impl Session<'_> {
    pub(crate) fn refresh(&mut self) -> f64 {
        let now = self.output.now;
        for voice in &mut self.state.voices {
            if let Some(wait) = &mut voice.wait {
                voice.ends += now - wait.since;
                wait.since = now;
            }
        }
        for (index, track) in self.state.tracks.iter_mut().enumerate() {
            if let Some(wait) = &mut track.wait {
                self.state.decks.delay(index, now - wait.since);
                wait.since = now;
            }
        }
        self.state.paused_at.unwrap_or(now)
    }

    pub(crate) fn needs_output(&mut self) -> bool {
        !self.state.is_paused() && (self.state.decks.fading || self.is_heard())
    }

    fn wait(&mut self, player: Player, lane: Option<usize>, persists: bool) -> Option<Wait> {
        let now = self.output.now;
        let is_playing = self.output.play(player, lane);
        (!is_playing).then_some(Wait {
            began: now,
            persists,
            since: now,
        })
    }

    fn start_voice(&mut self, index: usize) {
        let voice = &self.state.voices[index];
        let (player, lane, loops) = (voice.player, voice.lane, voice.sound.loops);
        self.state.voices[index].wait = self.wait(player, lane, loops);
    }

    fn start_track(&mut self, index: usize) {
        let player = self.state.tracks[index].player;
        self.state.tracks[index].wait = self.wait(player, None, true);
    }

    fn attach(&mut self) -> bool {
        if !self.state.is_attached {
            self.output.control.attach(self.state.graph);
            self.state.is_attached = true;
            self.apply_volumes();
            self.apply_distance();
        }
        self.output.run()
    }

    fn apply_volumes(&mut self) {
        let mut volumes = self.state.room.settings.volumes;
        if self.state.is_paused() {
            volumes.master = 0.0;
        }
        self.output.control.set_volumes(self.state.graph, volumes);
    }

    fn apply_distance(&mut self) {
        let Settings { range, rolloff, .. } = self.state.room.settings;
        let range = if range > 0.0 { range } else { FARTHEST };
        let control = &mut self.output.control;
        control.set_distance(self.state.graph, range, rolloff.max(0.0));
    }

    pub fn settings(&self) -> Settings {
        self.state.room.settings
    }

    pub fn update(&mut self, settings: Settings) {
        let old = std::mem::replace(&mut self.state.room.settings, settings);
        if self.state.is_attached && old.volumes != settings.volumes {
            self.apply_volumes();
        }
        if (old.range, old.rolloff) != (settings.range, settings.rolloff) {
            self.apply_distance();
            self.put_all();
        }
        for voice in &mut self.state.voices {
            if voice.is_active() && voice.sound.is_3d() {
                voice.set_binaural(self.output, settings.is_binaural);
            }
        }
    }

    fn put_all(&mut self) {
        let State { voices, room, .. } = &mut *self.state;
        for voice in voices.iter_mut().filter(|voice| voice.is_active()) {
            voice.put(self.output, room);
        }
    }

    pub fn set_ear(&mut self, ear: [f32; 2]) {
        if self.state.room.ear != ear {
            self.state.room.ear = ear;
            self.put_all();
        }
    }

    pub fn set_listener(&mut self, listener: Listener) {
        if self.state.room.listener != listener {
            self.state.room.listener = listener;
            let control = &mut self.output.control;
            control.set_listener(self.state.graph, listener);
            self.put_all();
        }
    }

    pub fn targets(&self) -> impl Iterator<Item = u64> {
        let voices = self.state.voices.iter().filter(|voice| voice.is_active());
        let loading = self.state.loading.iter().map(|(sound, _)| sound);
        let sounds = voices.map(|voice| &voice.sound).chain(loading);
        sounds.filter_map(|sound| sound.target)
    }

    pub fn follow(&mut self, target: u64, place: Place) {
        let is_3d = matches!(place, Place::Space(_));
        for (sound, _) in &mut self.state.loading {
            if sound.target == Some(target) {
                sound.place = Some(place);
            }
        }
        let State { voices, room, .. } = &mut *self.state;
        for voice in voices.iter_mut().filter(|voice| voice.is_active()) {
            if voice.sound.target == Some(target) && voice.sound.is_3d() == is_3d {
                voice.sound.place = Some(place);
                voice.put(self.output, room);
            }
        }
    }

    fn reap(&mut self, now: f64) {
        if !self.state.is_paused() {
            for voice in &mut self.state.voices {
                if voice.is_active() && !voice.is_heard(now, false) {
                    voice.halt(self.output);
                }
            }
        }
    }

    fn oldest(&self, is_wanted: impl Fn(&Voice) -> bool) -> Option<usize> {
        let voices = self.state.voices.iter().enumerate();
        let voices = voices.filter(|(_, voice)| voice.is_active() && !voice.sound.loops);
        let voices = voices.filter(|(_, voice)| is_wanted(voice));
        let oldest = voices.min_by_key(|(_, voice)| voice.serial);
        oldest.map(|(index, _)| index)
    }

    fn steal(&mut self, victim: usize, kind: Kind) -> Option<usize> {
        self.output.sweep_later();
        let voice = &mut self.state.voices[victim];
        if voice.kind == kind {
            return Some(victim);
        }
        voice.halt(self.output);
        None
    }

    fn acquire(&mut self, kind: Kind, clip: &Arc<Clip>, limit: usize) -> Option<usize> {
        let is_same = |voice: &Voice| {
            let own = voice.clip.as_ref();
            own.is_some_and(|own| Arc::ptr_eq(own, clip)) && !voice.sound.loops
        };
        let same = self.state.voices.iter().filter(|voice| is_same(voice));
        if same.count() >= limit.max(1)
            && let Some(victim) = self.oldest(is_same)
            && let Some(taken) = self.steal(victim, kind)
        {
            return Some(taken);
        }
        let active = self.state.voices.iter().filter(|voice| voice.is_active());
        if active.count() >= self.state.room.settings.voices.min(MOST_VOICES) {
            let victim = self.oldest(|_| true)?;
            if let Some(taken) = self.steal(victim, kind) {
                return Some(taken);
            }
        }
        let mut voices = self.state.voices.iter();
        if let Some(free) = voices.position(|voice| !voice.is_active() && voice.kind == kind) {
            return Some(free);
        }
        let player = self.output.control.add_player(self.state.graph, kind)?;
        self.state.voices.push(Voice::new(player, kind));
        Some(self.state.voices.len() - 1)
    }

    pub fn play(&mut self, clip: &Arc<Clip>, mut sound: Sound) -> bool {
        if !self.attach() {
            return false;
        }
        let now = self.refresh();
        self.reap(now);
        let is_spatial = sound.is_3d() || sound.is_pitched;
        let kind = if is_spatial {
            Kind::Spatial
        } else {
            Kind::Stereo
        };
        let Some(index) = self.acquire(kind, clip, sound.limit) else {
            return false;
        };
        sound.volume = sound.volume.clamp(0.0, 1.0);
        sound.pan = sound.pan.clamp(-1.0, 1.0);
        sound.pitch = sound.pitch.clamp(0.25, 4.0);
        let State {
            voices,
            room,
            serial,
            ..
        } = &mut *self.state;
        let voice = &mut voices[index];
        let rate = if is_spatial { sound.pitch } else { 1.0 };
        voice.ends = now + length(clip) / f64::from(rate) + TAIL_SECONDS;
        if sound.loops {
            voice.ends = f64::INFINITY;
        }
        *serial += 1;
        (voice.serial, voice.gain) = (*serial, 1.0);
        (voice.fade, voice.wait) = (None, None);
        (voice.volume, voice.pan, voice.point) = (-1.0, -2.0, [f32::NAN; 3]);
        voice.clip = Some(clip.clone());
        if is_spatial {
            let is_binaural = sound.is_3d() && room.settings.is_binaural;
            voice.set_binaural(self.output, is_binaural);
            self.output.control.set_rate(voice.player, rate);
        }
        voice.sound = sound;
        voice.load(self.output);
        voice.put(self.output, room);
        if !self.state.is_paused() {
            self.start_voice(index);
        }
        true
    }

    fn stop_voices(&mut self, fade: f64, is_wanted: impl Fn(&Voice) -> bool) {
        let (now, is_paused) = (self.output.now, self.state.is_paused());
        let voices = self.state.voices.iter_mut();
        for voice in voices.filter(|voice| voice.is_active() && is_wanted(voice)) {
            if fade <= 0.0 || is_paused {
                voice.halt(self.output);
                continue;
            }
            voice.sound.loops = false;
            let is_fading = |old: &Fade| old.length >= fade && old.start + old.length <= now + fade;
            if voice.fade.as_ref().is_some_and(is_fading) {
                continue;
            }
            voice.fade = Some(Fade {
                start: now,
                length: fade,
                from: voice.gain,
            });
        }
    }

    pub fn stop(&mut self, key: &str, fade: f64) {
        let loading = &mut self.state.loading;
        loading.retain(|(sound, _)| sound.key != key && sound.name != key);
        self.stop_voices(fade, |voice| voice.is_called(key));
    }

    pub fn stop_all(&mut self, fade: f64) {
        self.state.loading.clear();
        self.stop_voices(fade, |_| true);
    }

    pub fn set(&mut self, key: &str, volume: Option<f32>, pitch: Option<f32>) {
        let loading = self.state.loading.iter_mut().map(|(sound, _)| sound);
        for sound in loading.filter(|sound| sound.key == key) {
            sound.volume = volume.unwrap_or(sound.volume);
            sound.pitch = pitch.unwrap_or(sound.pitch);
        }
        let now = self.refresh();
        let State { voices, room, .. } = &mut *self.state;
        let voices = voices.iter_mut().filter(|voice| voice.is_active());
        for voice in voices.filter(|voice| voice.sound.key == key) {
            if let Some(volume) = volume {
                voice.sound.volume = volume.clamp(0.0, 1.0);
            }
            if let Some(pitch) = pitch {
                let old = voice.sound.pitch;
                voice.sound.pitch = pitch.clamp(0.25, 4.0);
                if voice.kind == Kind::Spatial {
                    let control = &mut self.output.control;
                    control.set_rate(voice.player, voice.sound.pitch);
                    let rest = voice.ends - TAIL_SECONDS - now;
                    if rest > 0.0 {
                        let slower = f64::from(old) / f64::from(voice.sound.pitch);
                        voice.ends = now + rest * slower + TAIL_SECONDS;
                    }
                }
            }
            voice.put(self.output, room);
        }
    }

    pub fn expect(&mut self, sound: Sound) {
        if !sound.key.is_empty() {
            self.stop_voices(0.0, |voice| voice.sound.key == sound.key);
            self.state.loading.retain(|(old, _)| old.key != sound.key);
        }
        self.state.loading.push((sound, self.output.now));
        self.attach();
    }

    pub fn expects(&self, name: &str) -> bool {
        let mut loading = self.state.loading.iter();
        let song = self.state.next_song.as_ref();
        loading.any(|(sound, _)| sound.name == name) || song.is_some_and(|song| song.name == name)
    }

    pub fn arrived(&mut self, name: &str, clip: Option<&Arc<Clip>>) {
        let now = self.output.now;
        let (ready, loading) = std::mem::take(&mut self.state.loading)
            .into_iter()
            .partition(|(sound, _)| sound.name == name);
        self.state.loading = loading;
        let song = self.state.next_song.take_if(|song| song.name == name);
        let Some(clip) = clip else { return };
        for (sound, asked) in ready {
            if !sound.key.is_empty() || now - asked < LATE_SECONDS {
                self.play(clip, sound);
            }
        }
        if let Some(song) = song {
            self.play_song(clip, &song);
        }
    }

    pub fn is_playing(&mut self, key: &str) -> bool {
        let now = self.refresh();
        let is_paused = self.state.is_paused();
        let mut voices = self.state.voices.iter();
        voices.any(|voice| voice.is_called(key) && voice.is_heard(now, is_paused))
            || self.state.song == key && self.state.decks.is_playing(now, is_paused)
    }

    pub fn active_voices(&mut self) -> usize {
        let now = self.refresh();
        let is_paused = self.state.is_paused();
        let voices = self.state.voices.iter();
        voices
            .filter(|voice| voice.is_heard(now, is_paused))
            .count()
    }

    pub fn is_idle(&self) -> bool {
        let state = &self.state;
        let is_late = |asked: f64| self.output.now - asked >= LATE_SECONDS;
        let mut loading = state.loading.iter();
        loading.all(|(sound, asked)| sound.key.is_empty() && is_late(*asked))
            && state.next_song.is_none()
            && !state.voices.iter().any(Voice::is_active)
            && !state.decks.decks.iter().any(|deck| deck.active)
    }

    pub fn is_heard(&mut self) -> bool {
        let now = self.refresh();
        self.state.is_heard(now)
    }

    fn turn_decks(&mut self, turn: impl FnOnce(&mut Decks, bool)) {
        let is_paused = self.state.is_paused();
        turn(&mut self.state.decks, is_paused);
        let State { tracks, decks, .. } = &mut *self.state;
        for (track, deck) in tracks.iter_mut().zip(decks.decks) {
            if track.clip.is_some() && !deck.active {
                (track.clip, track.wait) = (None, None);
                self.output.control.stop(track.player);
                self.output.sweep_later();
            }
            if track.volume != deck.volume {
                track.volume = deck.volume;
                self.output.control.set_volume(track.player, deck.volume);
            }
        }
        if !decks.named {
            self.state.song.clear();
        }
    }

    fn load_track(&mut self, index: usize, loops: bool, offset: f64) {
        let track = &mut self.state.tracks[index];
        let Some(clip) = &track.clip else { return };
        let control = &mut self.output.control;
        control.load(track.player, clip, loops, offset);
        if !self.state.is_paused() {
            self.start_track(index);
        }
    }

    pub fn play_song(&mut self, clip: &Arc<Clip>, song: &Song) {
        if !self.state.room.settings.allows_music {
            return;
        }
        let volume = song.volume.clamp(0.0, 1.0);
        let now = self.refresh();
        self.turn_decks(|decks, is_paused| decks.end_finished(now, is_paused));
        let deck = self.state.decks.decks[self.state.deck()];
        if self.state.song == song.name && deck.active {
            self.turn_decks(|decks, _| decks.again(volume));
            return self.set_song_loops(song.loops);
        }
        if !self.attach() {
            return;
        }
        while self.state.tracks.len() < self.state.decks.decks.len() {
            let control = &mut self.output.control;
            let Some(player) = control.add_player(self.state.graph, Kind::Music) else {
                return;
            };
            self.state.tracks.push(Track {
                player,
                clip: None,
                wait: None,
                volume: 1.0,
            });
        }
        let now = self.refresh();
        self.state.song.clone_from(&song.name);
        self.turn_decks(|decks, _| {
            decks.play(now, song.fade, volume, song.loops, length(clip));
        });
        let deck = self.state.deck();
        self.state.tracks[deck].clip = Some(clip.clone());
        self.load_track(deck, song.loops, 0.0);
    }

    pub fn expect_song(&mut self, song: Song) {
        if self.state.room.settings.allows_music {
            self.state.next_song = Some(song);
            self.attach();
        }
    }

    pub fn set_song_loops(&mut self, loops: bool) {
        if let Some(song) = &mut self.state.next_song {
            song.loops = loops;
        }
        let now = self.refresh();
        self.turn_decks(|decks, is_paused| decks.end_finished(now, is_paused));
        let deck = self.state.deck();
        let track = self.state.tracks.get(deck);
        let Some(length) = track.and_then(|track| track.clip.as_deref().map(length)) else {
            return;
        };
        let mut offset = None;
        self.turn_decks(|decks, _| offset = decks.set_looping(loops, now, length));
        if let Some(offset) = offset {
            self.load_track(deck, loops, offset);
        }
    }

    pub fn stop_song(&mut self, fade: f64) {
        self.state.next_song = None;
        let now = self.refresh();
        self.turn_decks(|decks, is_paused| decks.stop(fade, now, is_paused));
    }

    pub fn song_volumes(&self) -> Vec<f32> {
        let tracks = self.state.tracks.iter();
        tracks.map(|track| track.volume).collect()
    }

    pub fn song(&mut self) -> &str {
        let now = self.refresh();
        let is_playing = self.state.decks.is_playing(now, self.state.is_paused());
        if is_playing { &self.state.song } else { "" }
    }

    pub fn pause(&mut self, reason: Pause, is_paused: bool) {
        self.state.pauses[reason as usize] = is_paused;
        let wants_pause = self.state.pauses.contains(&true);
        if wants_pause == self.state.is_paused() {
            return;
        }
        let now = self.refresh();
        if wants_pause {
            self.reap(now);
            self.turn_decks(|decks, is_paused| decks.step(now, is_paused));
            self.state.paused_at = Some(now);
            for voice in &mut self.state.voices {
                if voice.is_active() {
                    voice.wait = None;
                    self.output.control.pause(voice.player);
                }
            }
            for track in &mut self.state.tracks {
                if track.clip.is_some() {
                    track.wait = None;
                    self.output.control.pause(track.player);
                }
            }
            self.output.sweep_later();
        } else {
            self.resume(self.output.now - now);
        }
        if self.state.is_attached {
            self.apply_volumes();
        }
    }

    fn resume(&mut self, passed: f64) {
        self.state.paused_at = None;
        if self.state.is_attached {
            self.output.run();
        }
        for index in 0..self.state.voices.len() {
            let voice = &mut self.state.voices[index];
            if voice.is_active() {
                voice.ends += passed;
                if let Some(fade) = &mut voice.fade {
                    fade.start += passed;
                }
                self.start_voice(index);
            }
        }
        self.turn_decks(|decks, _| decks.resume(passed));
        for index in 0..self.state.tracks.len() {
            if self.state.tracks[index].clip.is_some() {
                self.start_track(index);
            }
        }
    }

    pub(crate) fn step(&mut self) {
        let now = self.refresh();
        if self.state.is_paused() {
            return;
        }
        let State { voices, room, .. } = &mut *self.state;
        for voice in voices.iter_mut().filter(|voice| voice.is_active()) {
            let Some(fade) = &voice.fade else { continue };
            let passed = (now - fade.start) / fade.length.max(0.001);
            let passed = passed.clamp(0.0, 1.0) as f32;
            voice.gain = fade.from * (1.0 - passed);
            if passed < 1.0 {
                voice.put(self.output, room);
            } else {
                voice.halt(self.output);
            }
        }
        self.reap(now);
        self.turn_decks(|decks, is_paused| decks.step(now, is_paused));
    }

    pub(crate) fn restart(&mut self) {
        if !self.state.is_attached {
            return;
        }
        let now = self.refresh();
        self.turn_decks(|decks, is_paused| decks.end_finished(now, is_paused));
        for index in 0..self.state.voices.len() {
            let voice = &mut self.state.voices[index];
            if !voice.is_active() {
                continue;
            }
            if voice.sound.loops {
                voice.load(self.output);
                if !self.state.is_paused() {
                    self.start_voice(index);
                }
            } else if voice.wait.is_some() {
                voice.load(self.output);
            } else {
                voice.halt(self.output);
            }
        }
        let deck = self.state.deck();
        let Some(track) = self.state.tracks.get(deck) else {
            return;
        };
        let Some(length) = track.clip.as_deref().map(length) else {
            return;
        };
        if !self.state.song.is_empty() {
            let loops = self.state.decks.looping;
            self.turn_decks(|decks, _| decks.restart(now, length));
            self.load_track(deck, loops, 0.0);
        }
    }
}

#[cfg(test)]
mod tests;
