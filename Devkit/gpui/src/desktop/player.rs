mod cover;

use super::{
    bus,
    now_playing::{Artwork, LoomPlayerAvailable, LoomPlayerEvent, LoomPlayerEventKind as Kind, LoomPlayerItem, LoomPlayerState, NowPlaying, Position, strip_nul},
};
use cover::Cover;
use safer_ffi::prelude::*;
use std::{
    collections::HashMap,
    env, mem,
    sync::{
        Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc,
    },
    thread,
    time::Instant,
};
use zbus::{
    blocking::{Connection, MessageIterator},
    fdo, interface,
    message::{Flags, Message},
    zvariant::{ObjectPath, OwnedObjectPath, Value},
};

const NAME: &str = "org.mpris.MediaPlayer2.telegram";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SUSPEND: u32 = 4;
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";
const SHUTDOWN: u32 = u32::MAX;
const SCALE: f64 = 1_000_000.0;

impl LoomPlayerAvailable {
    fn allows(self, command: Command) -> bool {
        match command {
            Command::Play | Command::Pause | Command::TogglePlayPause => true,
            Command::NextTrack => self.next,
            Command::PreviousTrack => self.previous,
            Command::Seek(_) => self.seek,
        }
    }
}

#[derive(Clone, Copy)]
struct Listener {
    connection: u32,
    event: extern "C" fn(LoomPlayerEvent),
}

type Fields = HashMap<&'static str, Value<'static>>;

fn ticks(seconds: f64) -> i64 {
    let scaled = (seconds * SCALE).round();
    if !scaled.is_finite() || scaled >= 9_223_372_036_854_775_808.0 {
        i64::MAX
    } else if scaled < i64::MIN as f64 {
        i64::MIN
    } else {
        scaled as i64
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    status: &'static str,
    rate: f64,
    track: String,
    length: Option<i64>,
    title: String,
    artists: Vec<String>,
    next: bool,
    previous: bool,
    seek: bool,
    artwork_version: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Play,
    Pause,
    TogglePlayPause,
    NextTrack,
    PreviousTrack,
    Seek(f64),
}

impl Snapshot {
    fn publication<'a>(&'a self, artwork: &'a str) -> Publication<'a> {
        Publication {
            status: self.status,
            rate: self.rate,
            track: &self.track,
            length: self.length,
            title: &self.title,
            artists: self.artists.clone(),
            artwork,
            next: self.next,
            previous: self.previous,
            seek: self.seek,
        }
    }
}

enum Input<'a> {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
    Seek(i64),
    SetPosition(&'a str, i64),
}

#[derive(Clone, Debug, PartialEq)]
enum Step {
    None,
    Export(u64, Snapshot, Position),
    Update {
        generation: u64,
        snapshot: Snapshot,
        artwork_changed: bool,
        seeked: Option<i64>,
    },
    Withdraw,
}

struct Lifecycle {
    item: Option<NowPlaying>,
    shown: Option<(Snapshot, Position)>,
    published_at: f64,
    track: u64,
    rate: f64,
    generation: u64,
    pending_generation: Option<u64>,
    available: LoomPlayerAvailable,
    is_present: bool,
    artwork_version: u64,
}

impl Default for Lifecycle {
    fn default() -> Self {
        Self {
            item: None,
            shown: None,
            published_at: 0.0,
            track: 0,
            rate: 1.0,
            generation: 0,
            pending_generation: None,
            available: LoomPlayerAvailable::default(),
            is_present: true,
            artwork_version: 0,
        }
    }
}

impl Lifecycle {
    fn is_pending(&self, generation: u64) -> bool {
        self.pending_generation == Some(generation)
    }

    fn bump_artwork(&mut self) -> u64 {
        self.artwork_version = self.artwork_version.wrapping_add(1);
        self.artwork_version
    }

    fn publish(&mut self, item: NowPlaying, now: f64) -> Step {
        if item.is_new_track(self.item.as_ref()) {
            self.track += 1;
        }
        if item.rate > 0.0 {
            self.rate = item.rate;
        }
        self.item = Some(item);
        self.published_at = now;
        self.step(now)
    }

    fn set_available(&mut self, available: LoomPlayerAvailable, now: f64) -> Step {
        self.available = available;
        self.step(now)
    }

    fn withdraw(&mut self, now: f64) -> Step {
        self.item = None;
        self.published_at = now;
        self.step(now)
    }

    #[cfg(test)]
    fn set_present(&mut self, present: bool, now: f64) -> Step {
        self.generation += 1;
        self.is_present = present;
        self.pending_generation = None;
        self.shown = None;
        self.step(now)
    }

    fn position(&self, now: f64) -> i64 {
        self.item.as_ref().map_or(0, |item| ticks(item.current_position(self.published_at, now)))
    }

    fn snapshot(&self, item: &NowPlaying) -> Snapshot {
        let status = match item.state {
            LoomPlayerState::Playing => "Playing",
            LoomPlayerState::Paused => "Paused",
            LoomPlayerState::Stopped => "Stopped",
        };
        let artists = item
            .artist
            .as_deref()
            .map(strip_nul)
            .filter(|artist| !artist.is_empty())
            .into_iter()
            .collect();
        let length = (item.duration > 0.0).then(|| ticks(item.duration));
        Snapshot {
            status,
            rate: self.rate,
            track: format!("/org/telegram/desktop/track/{}", self.track),
            length,
            title: strip_nul(&item.title),
            artists,
            next: self.available.next,
            previous: self.available.previous,
            seek: self.available.seek && item.duration > 0.0,
            artwork_version: item.artwork_version,
        }
    }

    fn step(&mut self, now: f64) -> Step {
        if !self.is_present {
            return Step::None;
        }
        let Some(item) = &self.item else {
            if self.shown.is_some() || self.pending_generation.is_some() {
                self.generation += 1;
                self.pending_generation = None;
                self.shown = None;
                return Step::Withdraw;
            }
            return Step::None;
        };
        if self.pending_generation.is_some() {
            return Step::None;
        }
        let current = item.current_position(self.published_at, now);
        let snapshot = self.snapshot(item);
        let limit = snapshot.length.map(|us| us as f64 / SCALE);
        let position = Position {
            value: current,
            at: now,
            advance: if snapshot.status == "Playing" && limit.is_some() { snapshot.rate } else { 0.0 },
            limit,
        };
        if let Some((last_snapshot, last_position)) = &self.shown {
            let changed = snapshot != *last_snapshot;
            let artwork_changed = snapshot.artwork_version != last_snapshot.artwork_version;
            let same_track = snapshot.track == last_snapshot.track;
            let is_playing = if same_track { last_snapshot.status == "Playing" } else { snapshot.status == "Playing" };
            let jumped = if same_track {
                last_position.jumped(current, now, is_playing)
            } else {
                current.abs() > if is_playing { 0.5 } else { 0.01 }
            };
            let seeked = jumped.then(|| ticks(current));
            self.shown = Some((snapshot.clone(), position));
            if !changed && seeked.is_none() {
                return Step::None;
            }
            Step::Update {
                generation: self.generation,
                snapshot,
                artwork_changed,
                seeked,
            }
        } else {
            let generation = self.generation;
            self.pending_generation = Some(generation);
            Step::Export(generation, snapshot, position)
        }
    }

    fn finish_export(&mut self, generation: u64, snapshot: Snapshot, position: Position, accepted: bool, now: f64) -> Step {
        if self.pending_generation != Some(generation) {
            return Step::None;
        }
        self.pending_generation = None;
        if !accepted {
            self.shown = None;
            return Step::None;
        }
        self.shown = Some((snapshot, position));
        self.step(now)
    }

    fn dispatch(&self, input: Input<'_>, now: f64) -> Option<Command> {
        let item = self.item.as_ref()?;
        let (shown, _) = self.shown.as_ref()?;
        let command = match input {
            Input::Play => Command::Play,
            Input::Pause | Input::Stop => Command::Pause,
            Input::PlayPause => Command::TogglePlayPause,
            Input::Next => Command::NextTrack,
            Input::Previous => Command::PreviousTrack,
            Input::Seek(offset) => {
                if !shown.seek {
                    return None;
                }
                let length = shown.length?;
                let position = ticks(item.current_position(self.published_at, now));
                if offset > length.saturating_sub(position) {
                    Command::NextTrack
                } else {
                    Command::Seek(position.saturating_add(offset).max(0) as f64 / SCALE)
                }
            }
            Input::SetPosition(track_id, position) => {
                if !self.available.seek || item.duration <= 0.0 {
                    return None;
                }
                let expected = format!("/org/telegram/desktop/track/{}", self.track);
                if track_id != expected || position < 0 || position > ticks(item.duration) {
                    return None;
                }
                Command::Seek(position as f64 / SCALE)
            }
        };
        self.available.allows(command).then_some(command)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Content {
    status: String,
    rate: f64,
    track: OwnedObjectPath,
    length: Option<i64>,
    title: String,
    artists: Vec<String>,
    artwork: String,
    next: bool,
    previous: bool,
    seek: bool,
}

impl Default for Content {
    fn default() -> Self {
        let track = ObjectPath::from_static_str_unchecked(NO_TRACK).into();
        Self {
            status: "Stopped".into(),
            rate: 1.0,
            track,
            length: None,
            title: String::new(),
            artists: Vec::new(),
            artwork: String::new(),
            next: false,
            previous: false,
            seek: false,
        }
    }
}

struct Publication<'a> {
    status: &'a str,
    rate: f64,
    track: &'a str,
    length: Option<i64>,
    title: &'a str,
    artists: Vec<String>,
    artwork: &'a str,
    next: bool,
    previous: bool,
    seek: bool,
}

enum Work {
    Export(u32, u64, Snapshot, Position),
    Update(u32, u64, Snapshot, bool, Option<i64>),
    Withdraw(u32),
    Shutdown(mpsc::Sender<()>),
    #[cfg(test)]
    Gate(mpsc::Sender<()>, mpsc::Receiver<()>),
    #[cfg(test)]
    Sync(mpsc::Sender<()>),
}

struct Player {
    connection: Connection,
    listener: Listener,
    start: Instant,
    lifecycle: Lifecycle,
    shown: Content,
    desired_artwork: Option<Artwork>,
    cover: Option<Cover>,
    exported: bool,
    hold: Option<String>,
    holds: u32,
}

static PLAYER_STATE: Mutex<Option<Player>> = Mutex::new(None);
static CONNECTIONS: AtomicU32 = AtomicU32::new(0);
static STOPPED: AtomicBool = AtomicBool::new(false);
static WORKER: OnceLock<mpsc::Sender<Work>> = OnceLock::new();

fn lock() -> MutexGuard<'static, Option<Player>> {
    PLAYER_STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn player<T>(connection: u32, f: impl FnOnce(&mut Player) -> T) -> Option<T> {
    lock().as_mut().filter(|p| p.listener.connection == connection).map(f)
}

impl Player {
    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn follow_sleep(&mut self) {
        if (self.exported && self.shown.status == "Playing") == self.hold.is_some() {
            return;
        }
        report(match self.hold.take() {
            Some(hold) => bus::tell(&self.connection, PORTAL, &hold, "org.freedesktop.portal.Request", "Close"),
            None => self.hold_sleep(),
        });
    }

    fn hold_sleep(&mut self) -> zbus::Result<()> {
        self.holds += 1;
        let token = format!("player{}", self.holds);
        let options = HashMap::from([("handle_token", Value::from(token.as_str())), ("reason", "Telegram".into())]);
        let message = Message::method_call(PORTAL_PATH, "Inhibit")?
            .destination(PORTAL)?
            .interface("org.freedesktop.portal.Inhibit")?
            .with_flags(Flags::NoReplyExpected)?
            .build(&("", SUSPEND, options))?;
        self.connection.send(&message)?;
        let sender = self.connection.unique_name().map(|name| name[1..].replace('.', "_")).unwrap_or_default();
        self.hold = Some(format!("{PORTAL_PATH}/request/{sender}/{token}"));
        Ok(())
    }
}

impl Listener {
    fn send_lost(self) {
        (self.event)(LoomPlayerEvent { kind: Kind::Lost, connection: self.connection, seconds: 0.0 });
    }

    fn send_command(self, command: Command) {
        let (kind, seconds) = match command {
            Command::Play => (Kind::Play, 0.0),
            Command::Pause => (Kind::Pause, 0.0),
            Command::TogglePlayPause => (Kind::TogglePlayPause, 0.0),
            Command::NextTrack => (Kind::NextTrack, 0.0),
            Command::PreviousTrack => (Kind::PreviousTrack, 0.0),
            Command::Seek(seconds) => (Kind::Seek, seconds),
        };
        (self.event)(LoomPlayerEvent { kind, connection: self.connection, seconds });
    }

    fn shown<T: Default>(self, f: impl FnOnce(&Content) -> T) -> T {
        player(self.connection, |p| f(&p.shown)).unwrap_or_default()
    }

    fn dispatch(self, input: Input<'_>) {
        let command = player(self.connection, |p| p.lifecycle.dispatch(input, p.now())).flatten();
        if let Some(command) = command {
            self.send_command(command);
        }
    }
}

fn replace_str(dst: &mut String, src: &str) -> bool {
    if dst == src {
        return false;
    }
    dst.clear();
    dst.push_str(src);
    true
}

impl Content {
    fn metadata(&self) -> Fields {
        let mut fields = Fields::from([("mpris:trackid", Value::from(self.track.clone()))]);
        if let Some(length) = self.length {
            fields.insert("mpris:length", length.into());
        }
        if !self.title.is_empty() {
            fields.insert("xesam:title", self.title.clone().into());
        }
        if !self.artists.is_empty() {
            fields.insert("xesam:artist", self.artists.clone().into());
        }
        if !self.artwork.is_empty() {
            fields.insert("mpris:artUrl", self.artwork.clone().into());
        }
        fields
    }

    fn apply(&mut self, publication: Publication<'_>) -> Fields {
        let Publication {
            status,
            rate,
            track,
            length,
            title,
            artists,
            artwork,
            next,
            previous,
            seek,
        } = publication;
        let mut fields = Fields::new();
        if replace_str(&mut self.status, status) {
            fields.insert("PlaybackStatus", self.status.clone().into());
        }
        if rate.is_finite() && rate > 0.0 && self.rate != rate {
            self.rate = rate;
            fields.extend([
                ("Rate", rate.into()),
                ("MinimumRate", rate.min(1.0).into()),
                ("MaximumRate", rate.max(1.0).into()),
            ]);
        }
        let track_changed = if self.track.as_str() == track {
            false
        } else {
            let parsed = OwnedObjectPath::try_from(track)
                .unwrap_or_else(|_| ObjectPath::from_static_str_unchecked(NO_TRACK).into());
            let changed = parsed != self.track;
            self.track = parsed;
            changed
        };
        let length_changed = self.length != length;
        if length_changed {
            self.length = length;
        }
        let title_changed = replace_str(&mut self.title, title);
        let artists_changed = self.artists != artists;
        self.artists = artists;
        let artwork_changed = replace_str(&mut self.artwork, artwork);
        if track_changed || length_changed || title_changed || artists_changed || artwork_changed {
            fields.insert("Metadata", self.metadata().into());
        }
        for (name, field, value) in [
            ("CanGoNext", &mut self.next, next),
            ("CanGoPrevious", &mut self.previous, previous),
            ("CanSeek", &mut self.seek, seek),
        ] {
            if *field != value {
                *field = value;
                fields.insert(name, value.into());
            }
        }
        fields
    }

    #[cfg(test)]
    fn changes(&self, old: &Content) -> Fields {
        let mut updated = old.clone();
        updated.apply(Publication {
            status: &self.status,
            rate: self.rate,
            track: self.track.as_str(),
            length: self.length,
            title: &self.title,
            artists: self.artists.clone(),
            artwork: &self.artwork,
            next: self.next,
            previous: self.previous,
            seek: self.seek,
        })
    }
}

struct App;

#[interface(name = "org.mpris.MediaPlayer2")]
impl App {
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> &str {
        "Telegram"
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }

    fn raise(&self) {}

    fn quit(&self) {}
}

struct Controls(Listener);

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Controls {
    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.0.shown(|c| c.status.clone())
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        player(self.0.connection, |p| p.shown.rate).unwrap_or(1.0)
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        player(self.0.connection, |p| p.shown.rate.min(1.0)).unwrap_or(1.0)
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        player(self.0.connection, |p| p.shown.rate.max(1.0)).unwrap_or(1.0)
    }

    #[zbus(property)]
    fn metadata(&self) -> Fields {
        self.0.shown(Content::metadata)
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        1.0
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        player(self.0.connection, |p| p.lifecycle.position(p.now())).unwrap_or(0)
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.0.shown(|c| c.next)
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.0.shown(|c| c.previous)
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.0.shown(|c| c.seek)
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }

    fn play(&self) {
        self.0.dispatch(Input::Play);
    }

    fn pause(&self) {
        self.0.dispatch(Input::Pause);
    }

    fn play_pause(&self) {
        self.0.dispatch(Input::PlayPause);
    }

    fn stop(&self) {
        self.0.dispatch(Input::Stop);
    }

    fn next(&self) {
        self.0.dispatch(Input::Next);
    }

    fn previous(&self) {
        self.0.dispatch(Input::Previous);
    }

    fn seek(&self, offset: i64) {
        self.0.dispatch(Input::Seek(offset));
    }

    fn set_position(&self, track: ObjectPath<'_>, position: i64) {
        self.0.dispatch(Input::SetPosition(track.as_str(), position));
    }

    fn open_uri(&self, _uri: &str) -> fdo::Result<()> {
        Err(fdo::Error::NotSupported("OpenUri".into()))
    }
}

fn report(result: zbus::Result<()>) -> bool {
    result.inspect_err(|e| eprintln!("Loom player: {e}")).is_ok()
}

fn connect(connection: Connection, event: extern "C" fn(LoomPlayerEvent)) -> zbus::Result<u32> {
    let messages = MessageIterator::from(&connection);
    let listener = Listener { connection: CONNECTIONS.fetch_add(1, Ordering::Relaxed) + 1, event };
    *lock() = Some(Player {
        connection,
        listener,
        start: Instant::now(),
        lifecycle: Lifecycle::default(),
        shown: Content::default(),
        desired_artwork: None,
        cover: None,
        exported: false,
        hold: None,
        holds: 0,
    });
    let listen = move || {
        messages.take_while(Result::is_ok).for_each(drop);
        let mut state = lock();
        if state.as_ref().is_some_and(|p| p.listener.connection == listener.connection) {
            state.take();
        }
        drop(state);
        listener.send_lost();
    };
    if let Err(error) = thread::Builder::new().name("loom-player".into()).spawn(listen) {
        lock().take();
        return Err(error.into());
    }
    Ok(listener.connection)
}

fn export(connection: &Connection, controls: Controls) -> zbus::Result<()> {
    connection.object_server().at(PATH, App)?;
    connection.object_server().at(PATH, controls)?;
    Ok(())
}

fn withdraw(connection: &Connection) -> zbus::Result<()> {
    connection.object_server().remove::<Controls, _>(PATH)?;
    connection.object_server().remove::<App, _>(PATH)?;
    Ok(())
}

fn name() -> String {
    format!("{NAME}.instance{}", std::process::id())
}

#[must_use]
fn apply_update(connection: u32, generation: u64, snapshot: &Snapshot, artwork_changed: bool, seeked: Option<i64>) -> Option<Cover> {
    let artwork_input = player(connection, |p| {
        if !p.exported || p.lifecycle.generation != generation {
            return None;
        }
        Some(artwork_changed.then(|| p.desired_artwork.clone()))
    })
    .flatten()?;
    let fresh_cover = artwork_input.map(|raw| raw.and_then(|(w, h, pixels)| Cover::new(&env::temp_dir(), w, h, &pixels)));
    let (outdated, changed, seek_bus) = player(connection, |p| {
        if !p.exported || p.lifecycle.generation != generation {
            return None;
        }
        let outdated = fresh_cover.and_then(|cover| mem::replace(&mut p.cover, cover));
        let artwork = p.cover.as_ref().map_or("", Cover::uri);
        let changes = p.shown.apply(snapshot.publication(artwork));
        p.follow_sleep();
        let changed = (!changes.is_empty()).then(|| (p.connection.clone(), changes));
        let seek_bus = seeked.map(|pos| (p.connection.clone(), pos));
        Some((outdated, changed, seek_bus))
    })
    .flatten()?;
    if let Some((bus, changes)) = changed {
        report(bus.emit_signal(None::<&str>, PATH, "org.freedesktop.DBus.Properties", "PropertiesChanged", &(PLAYER, changes, Vec::<&str>::new())));
    }
    if let Some((bus, position)) = seek_bus {
        report(bus.emit_signal(None::<&str>, PATH, PLAYER, "Seeked", &(position,)));
    }
    outdated
}

fn withdraw_now(connection: u32) {
    let withdrawn = player(connection, |p| {
        p.shown = Content::default();
        let exported = mem::take(&mut p.exported);
        p.follow_sleep();
        (p.cover.take(), exported.then(|| p.connection.clone()))
    });
    if let Some((_cover, Some(connection))) = withdrawn {
        report(connection.release_name(name()).map(drop));
        report(withdraw(&connection));
    }
}

fn register(connection: u32) -> bool {
    let Some(fresh) = player(connection, |p| (!mem::replace(&mut p.exported, true)).then(|| (p.connection.clone(), Controls(p.listener)))) else {
        return false;
    };
    let Some((bus, controls)) = fresh else { return true };
    let registered = report(export(&bus, controls).and_then(|()| bus.request_name(name())));
    if registered {
        player(connection, Player::follow_sleep);
    } else {
        player(connection, |p| p.exported = false);
        report(withdraw(&bus));
        withdraw_now(connection);
    }
    registered
}

fn export_now(connection: u32, generation: u64, snapshot: Snapshot, position: Position) {
    if STOPPED.load(Ordering::SeqCst) {
        return;
    }
    let Some(raw_artwork) = player(connection, |p| p.lifecycle.is_pending(generation).then(|| p.desired_artwork.clone())).flatten() else {
        return;
    };
    let cover = raw_artwork.and_then(|(w, h, pixels)| Cover::new(&env::temp_dir(), w, h, &pixels));
    let ready = player(connection, |p| {
        if !p.lifecycle.is_pending(generation) {
            return false;
        }
        p.cover = cover;
        let artwork = p.cover.as_ref().map_or("", Cover::uri);
        p.shown.apply(snapshot.publication(artwork));
        true
    });
    if ready != Some(true) {
        return;
    }
    let accepted = !STOPPED.load(Ordering::SeqCst) && register(connection);
    let follow = player(connection, |p| {
        let now = p.now();
        p.lifecycle.finish_export(generation, snapshot, position, accepted, now)
    });
    if let Some(Step::Update { generation, snapshot, artwork_changed, seeked }) = follow {
        drop(apply_update(connection, generation, &snapshot, artwork_changed, seeked));
    }
}

fn worker() -> &'static mpsc::Sender<Work> {
    WORKER.get_or_init(|| {
        let (send, recv) = mpsc::channel::<Work>();
        let _ = thread::Builder::new().name("loom-player-calls".into()).spawn(move || {
            for work in recv {
                match work {
                    Work::Export(connection, generation, snapshot, position) => export_now(connection, generation, snapshot, position),
                    Work::Update(connection, generation, snapshot, artwork_changed, seeked) => {
                        if !STOPPED.load(Ordering::SeqCst) {
                            drop(apply_update(connection, generation, &snapshot, artwork_changed, seeked));
                        }
                    }
                    Work::Withdraw(connection) => withdraw_now(connection),
                    Work::Shutdown(done) => {
                        let current = lock().as_ref().map(|p| p.listener.connection);
                        if let Some(connection) = current {
                            player(connection, |p| {
                                let now = p.now();
                                p.desired_artwork = None;
                                p.lifecycle.withdraw(now);
                            });
                            withdraw_now(connection);
                        }
                        let _ = done.send(());
                    }
                    #[cfg(test)]
                    Work::Gate(entered, release) => {
                        let _ = entered.send(());
                        let _ = release.recv();
                    }
                    #[cfg(test)]
                    Work::Sync(done) => {
                        let _ = done.send(());
                    }
                }
            }
        });
        send
    })
}

fn enqueue_step(connection: u32, step: Step) -> bool {
    match step {
        Step::None => true,
        Step::Export(generation, snapshot, position) => worker().send(Work::Export(connection, generation, snapshot, position)).is_ok(),
        Step::Update { generation, snapshot, artwork_changed, seeked } => {
            worker().send(Work::Update(connection, generation, snapshot, artwork_changed, seeked)).is_ok()
        }
        Step::Withdraw => worker().send(Work::Withdraw(connection)).is_ok(),
    }
}

#[ffi_export]
pub fn loom_player_connect(event: extern "C" fn(LoomPlayerEvent)) -> u32 {
    if STOPPED.load(Ordering::SeqCst) {
        return 0;
    }
    let current = lock().as_ref().map(|p| p.listener.connection);
    current.unwrap_or_else(|| bus::session().and_then(|connection| connect(connection, event)).unwrap_or(0))
}

#[ffi_export]
pub fn loom_player_publish<'a>(
    connection: u32,
    item: Option<&'a LoomPlayerItem<'a>>,
    available: Option<&'a LoomPlayerAvailable>,
) -> bool {
    if STOPPED.load(Ordering::SeqCst) || connection == 0 {
        return false;
    }
    let item = item.map(LoomPlayerItem::read);
    let available = available.copied();
    let Some(step) = player(connection, |p| {
        let now = p.now();
        if let Some(available) = available {
            p.lifecycle.available = available;
        }
        if let Some((mut item, artwork)) = item {
            if let Some(artwork) = artwork {
                p.desired_artwork = artwork;
                p.lifecycle.bump_artwork();
            }
            item.artwork_version = p.lifecycle.artwork_version;
            p.lifecycle.publish(item, now)
        } else if let Some(available) = available {
            p.lifecycle.set_available(available, now)
        } else {
            Step::None
        }
    }) else {
        return false;
    };
    enqueue_step(connection, step)
}

#[ffi_export]
pub fn loom_player_withdraw(connection: u32) {
    if connection == SHUTDOWN {
        STOPPED.store(true, Ordering::SeqCst);
        let (done_tx, done_rx) = mpsc::channel();
        if worker().send(Work::Shutdown(done_tx)).is_ok() {
            let _ = done_rx.recv();
        }
        return;
    }
    if connection == 0 {
        return;
    }
    let Some(step) = player(connection, |p| {
        let now = p.now();
        p.desired_artwork = None;
        p.lifecycle.withdraw(now)
    }) else {
        return;
    };
    let _ = enqueue_step(connection, step);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::now_playing::{LoomPlayerArtwork, LoomPlayerKind};

    static ONE_PLAYER: Mutex<()> = Mutex::new(());
    static EVENTS: Mutex<Vec<(Kind, f64)>> = Mutex::new(Vec::new());

    extern "C" fn record(event: LoomPlayerEvent) {
        EVENTS.lock().unwrap().push((event.kind, event.seconds));
    }

    extern "C" fn ignored(_: LoomPlayerEvent) {}

    fn item_with_cover<'a>(state: LoomPlayerState, fresh: bool, side: u32, pixels: &'a [u8]) -> LoomPlayerItem<'a> {
        LoomPlayerItem {
            title: b"Song".as_slice().into(),
            artist: b"".as_slice().into(),
            has_artist: false,
            kind: LoomPlayerKind::Audio,
            state,
            duration: 60.0,
            elapsed: 0.0,
            rate: if state == LoomPlayerState::Playing { 1.0 } else { 0.0 },
            track_identity: b"".as_slice().into(),
            has_track_identity: false,
            artwork: LoomPlayerArtwork { fresh, width: side, height: side, pixels: pixels.into() },
        }
    }

    fn item(state: LoomPlayerState) -> LoomPlayerItem<'static> {
        item_with_cover(state, false, 0, &[])
    }

    fn song() -> Content {
        let track = OwnedObjectPath::try_from("/org/telegram/desktop/track/1").unwrap();
        Content { status: "Playing".into(), track, length: Some(60_000_000), title: "Песня".into(), artists: vec!["Artist".into()], next: true, ..Content::default() }
    }

    fn names(fields: Fields) -> Vec<&'static str> {
        let mut names: Vec<_> = fields.into_keys().collect();
        names.sort();
        names
    }

    #[test]
    fn only_changed_properties_are_announced() {
        assert!(names(song().changes(&song())).is_empty());
        assert_eq!(names(song().changes(&Content::default())), ["CanGoNext", "Metadata", "PlaybackStatus"]);
        assert_eq!(names(Content { rate: 2.0, ..song() }.changes(&song())), ["MaximumRate", "MinimumRate", "Rate"]);
        assert_eq!(names(Content { length: None, seek: true, ..song() }.changes(&song())), ["CanSeek", "Metadata"]);
    }

    #[test]
    fn metadata_leaves_out_what_is_unknown() {
        assert_eq!(names(song().metadata()), ["mpris:length", "mpris:trackid", "xesam:artist", "xesam:title"]);
        assert_eq!(names(Content::default().metadata()), ["mpris:trackid"]);
    }

    #[test]
    fn artwork_announces_only_metadata() {
        let first = Content { artwork: "file:///tmp/first%20cover.png".into(), ..song() };
        let second = Content { artwork: "file:///tmp/second.png".into(), ..song() };
        for (old, new) in [(&song(), &first), (&first, &second)] {
            let mut metadata = song().metadata();
            metadata.insert("mpris:artUrl", new.artwork.clone().into());
            assert_eq!(new.changes(old), Fields::from([("Metadata", metadata.into())]));
            assert!(new.changes(new).is_empty());
        }
        assert_eq!(song().changes(&second), Fields::from([("Metadata", song().metadata().into())]));
    }

    fn drain_worker() {
        let (tx, rx) = mpsc::channel();
        worker().send(Work::Sync(tx)).unwrap();
        rx.recv_timeout(bus::PATIENCE * 2).unwrap();
    }

    fn publish_sync(connection: u32, content: LoomPlayerItem<'_>) -> bool {
        if !loom_player_publish(connection, Some(&content), None) {
            return false;
        }
        drain_worker();
        player(connection, |p| p.exported) == Some(true)
    }

    #[test]
    fn a_new_cover_is_announced_before_the_old_one_goes() {
        let _one = ONE_PLAYER.lock().unwrap();
        let (daemon, address) = bus::testing::daemon();
        let desktop = bus::testing::client(&address);
        let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).member("PropertiesChanged").unwrap().build();
        let mut signals = MessageIterator::for_match_rule(rule, &desktop, None).unwrap();
        let mut announced = move || {
            let signal = signals.next().unwrap().unwrap();
            let body = signal.body();
            let (_, mut fields, _): (String, HashMap<String, zbus::zvariant::OwnedValue>, Vec<String>) = body.deserialize().unwrap();
            assert_eq!(fields.keys().collect::<Vec<_>>(), ["Metadata"]);
            let mut metadata = HashMap::<String, zbus::zvariant::OwnedValue>::try_from(fields.remove("Metadata").unwrap()).unwrap();
            metadata.remove("mpris:artUrl").map(|uri| std::path::PathBuf::from(String::try_from(uri).unwrap().strip_prefix("file://").unwrap()))
        };
        let connection = connect(bus::testing::client(&address), ignored).unwrap();
        let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
        assert!(publish_sync(connection, item(LoomPlayerState::Paused)));

        assert!(publish_sync(connection, item_with_cover(LoomPlayerState::Paused, true, 1, &red)));
        let first = announced().unwrap();
        assert!(first.is_file());
        assert!(publish_sync(connection, item(LoomPlayerState::Paused)));

        let (gen_blue, snap_blue) = player(connection, |p| {
            p.desired_artwork = Some((1, 1, blue.to_vec()));
            let version = p.lifecycle.bump_artwork();
            let now = p.now();
            let step = p.lifecycle.publish(NowPlaying::new("Song".into(), None, LoomPlayerKind::Audio, LoomPlayerState::Paused, 60.0, 0.0, 0.0, None, version), now);
            let Step::Update { generation, snapshot, artwork_changed: true, .. } = step else { panic!("expected update") };
            (generation, snapshot)
        })
        .unwrap();
        let outdated = apply_update(connection, gen_blue, &snap_blue, true, None);
        let second = announced().unwrap();
        assert_ne!(first, second);
        assert!(first.is_file() && second.is_file());
        drop(outdated);
        assert!(!first.parent().unwrap().exists() && second.is_file());

        let (gen_clear, snap_clear) = player(connection, |p| {
            p.desired_artwork = None;
            let version = p.lifecycle.bump_artwork();
            let now = p.now();
            let step = p.lifecycle.publish(NowPlaying::new("Song".into(), None, LoomPlayerKind::Audio, LoomPlayerState::Paused, 60.0, 0.0, 0.0, None, version), now);
            let Step::Update { generation, snapshot, artwork_changed: true, .. } = step else { panic!("expected update") };
            (generation, snapshot)
        })
        .unwrap();
        let outdated = apply_update(connection, gen_clear, &snap_clear, true, None);
        assert_eq!(announced(), None);
        assert!(second.is_file());
        drop(outdated);
        assert!(!second.parent().unwrap().exists());

        assert!(publish_sync(connection, item_with_cover(LoomPlayerState::Paused, true, 1, &red)));
        let third = announced().unwrap();
        loom_player_withdraw(connection);
        drain_worker();
        assert!(!third.parent().unwrap().exists());

        assert!(publish_sync(connection, item(LoomPlayerState::Paused)));
        assert!(publish_sync(connection, item_with_cover(LoomPlayerState::Paused, true, 1, &blue)));
        let last = announced().unwrap();
        assert!(last.is_file());
        drop(daemon);
        let deadline = std::time::Instant::now() + bus::PATIENCE;
        while last.parent().unwrap().exists() && std::time::Instant::now() < deadline {
            thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!last.parent().unwrap().exists());
        assert!(!publish_sync(connection, item_with_cover(LoomPlayerState::Paused, true, 1, &red)));
    }

    #[test]
    fn the_computer_stays_awake_while_something_plays() {
        let _one = ONE_PLAYER.lock().unwrap();
        let (_daemon, address) = bus::testing::daemon();
        let desktop = bus::testing::client(&address);
        let calls = MessageIterator::from(&desktop);
        desktop.request_name(PORTAL).unwrap();
        let connection = connect(bus::testing::client(&address), ignored).unwrap();
        for state in [LoomPlayerState::Playing, LoomPlayerState::Playing, LoomPlayerState::Paused, LoomPlayerState::Paused, LoomPlayerState::Playing] {
            assert!(publish_sync(connection, item(state)));
        }
        loom_player_withdraw(connection);
        drain_worker();
        let mut calls = calls.map(Result::unwrap).filter(|call| call.message_type() == zbus::message::Type::MethodCall);
        for token in ["player1", "player2"] {
            let (hold, end) = (calls.next().unwrap(), calls.next().unwrap());
            let sender = hold.header().sender().unwrap()[1..].replace('.', "_");
            assert_eq!(hold.header().path().unwrap().as_str(), PORTAL_PATH);
            let body = hold.body();
            let (window, flags, options): (&str, u32, HashMap<&str, Value<'_>>) = body.deserialize().unwrap();
            assert_eq!((window, flags, options["handle_token"].clone()), ("", SUSPEND, token.into()));
            assert_eq!(end.header().member().unwrap(), "Close");
            assert_eq!(end.header().path().unwrap().as_str(), format!("{PORTAL_PATH}/request/{sender}/{token}"));
        }
        lock().take();
        let controls = Controls(Listener { connection, event: ignored });
        assert_eq!((controls.rate(), controls.minimum_rate(), controls.maximum_rate()), (1.0, 1.0, 1.0));
    }

    #[test]
    fn a_lost_connection_is_refused_and_leaves_the_newer_one_alone() {
        static LOST: Mutex<Vec<(u32, bool)>> = Mutex::new(Vec::new());
        extern "C" fn lost(event: LoomPlayerEvent) {
            match event.kind {
                Kind::Lost => LOST.lock().unwrap().push((event.connection, lock().is_none())),
                _ => panic!("unexpected event {:?}", event.kind),
            }
        }
        let lose = |daemon: bus::testing::Running, count| {
            drop(daemon);
            let deadline = std::time::Instant::now() + bus::PATIENCE;
            while LOST.lock().unwrap().len() < count && std::time::Instant::now() < deadline {
                thread::sleep(std::time::Duration::from_millis(5));
            }
        };

        let _one = ONE_PLAYER.lock().unwrap();
        let (daemon, address) = bus::testing::daemon();
        let old = connect(bus::testing::client(&address), lost).unwrap();
        assert!(publish_sync(old, item(LoomPlayerState::Playing)));
        lose(daemon, 1);
        assert!(!publish_sync(old, item(LoomPlayerState::Playing)));

        let (daemon, address) = bus::testing::daemon();
        let newer = connect(bus::testing::client(&address), lost).unwrap();
        assert_eq!(loom_player_connect(lost), newer);
        assert!(publish_sync(newer, item(LoomPlayerState::Paused)));
        for gone in [old, 0] {
            assert!(!publish_sync(gone, item(LoomPlayerState::Playing)));
            loom_player_withdraw(gone);
        }
        drain_worker();
        assert_eq!(player(newer, |p| (p.exported, p.shown.status.clone())), Some((true, "Paused".into())));
        assert!(publish_sync(newer, item(LoomPlayerState::Playing)));
        lose(daemon, 2);
        assert_eq!(*LOST.lock().unwrap(), [(old, true), (newer, true)]);
    }

    #[test]
    fn a_player_that_got_no_name_shows_nothing() {
        let _one = ONE_PLAYER.lock().unwrap();
        let (_daemon, address) = bus::testing::daemon();
        let other = bus::testing::client(&address);
        other.request_name_with_flags(name(), fdo::RequestNameFlags::DoNotQueue.into()).unwrap();
        let connection = connect(bus::testing::client(&address), ignored).unwrap();
        assert!(!publish_sync(connection, item(LoomPlayerState::Playing)));
        assert!(!publish_sync(connection, item(LoomPlayerState::Paused)));
        assert_eq!(player(connection, |p| (p.exported, p.hold.is_some(), p.shown.clone())), Some((false, false, Content::default())));
        other.release_name(name()).unwrap();
        assert!(publish_sync(connection, item(LoomPlayerState::Playing)));
        loom_player_withdraw(connection);
        drain_worker();
        lock().take();
    }

    #[test]
    fn shutdown_withdraws_the_player_and_refuses_later_connections() {
        let _one = ONE_PLAYER.lock().unwrap();
        let (_daemon, address) = bus::testing::daemon();
        let connection = connect(bus::testing::client(&address), ignored).unwrap();
        assert!(publish_sync(connection, item(LoomPlayerState::Playing)));
        loom_player_withdraw(SHUTDOWN);
        assert_eq!(player(connection, |p| p.exported), Some(false));
        assert_eq!(loom_player_connect(ignored), 0);
        assert!(!loom_player_publish(connection, Some(&item(LoomPlayerState::Playing)), None));
        STOPPED.store(false, Ordering::SeqCst);
        lock().take();
    }

    #[test]
    fn requests_reach_the_app_with_their_values() {
        let _one = ONE_PLAYER.lock().unwrap();
        EVENTS.lock().unwrap().clear();
        let (_daemon, address) = bus::testing::daemon();
        let connection = connect(bus::testing::client(&address), record).unwrap();
        let available = LoomPlayerAvailable { next: true, previous: true, seek: true };
        assert!(loom_player_publish(connection, None, Some(&available)));
        let playing = LoomPlayerItem { elapsed: 12.0, ..item(LoomPlayerState::Paused) };
        assert!(publish_sync(connection, playing));
        let controls = Controls(Listener { connection, event: record });
        assert_eq!(controls.position(), 12_000_000);
        controls.play_pause();
        controls.seek(-5_000_000);
        controls.set_position(ObjectPath::try_from("/org/telegram/desktop/track/1").unwrap(), 7_000_000);
        assert!(controls.open_uri("file:///a").is_err());
        assert_eq!(*EVENTS.lock().unwrap(), [(Kind::TogglePlayPause, 0.0), (Kind::Seek, 7.0), (Kind::Seek, 7.0)]);
        loom_player_withdraw(connection);
        drain_worker();
        lock().take();
    }

    #[test]
    fn apply_reuses_buffers_and_announces_only_changes() {
        let mut content = Content::default();
        content.status.reserve(32);
        content.title.reserve(32);
        let status_ptr = content.status.as_ptr();
        let title_ptr = content.title.as_ptr();
        let stopped = Publication {
            status: "Stopped",
            rate: 1.0,
            track: NO_TRACK,
            length: None,
            title: "",
            artists: Vec::new(),
            artwork: "",
            next: false,
            previous: false,
            seek: false,
        };
        assert!(content.apply(stopped).is_empty());
        assert_eq!(content.status.as_ptr(), status_ptr);
        assert_eq!(content.title.as_ptr(), title_ptr);
        let playing = |track| Publication {
            status: "Playing",
            rate: 1.0,
            track,
            length: Some(42),
            title: "Track",
            artists: vec!["Artist".into()],
            artwork: "",
            next: true,
            previous: false,
            seek: false,
        };
        let track = "/org/telegram/desktop/track/2";
        let changed = content.apply(playing(track));
        assert_eq!(names(changed), ["CanGoNext", "Metadata", "PlaybackStatus"]);
        assert_eq!(content.status.as_ptr(), status_ptr);
        assert_eq!(content.title.as_ptr(), title_ptr);
        assert!(content.apply(playing(track)).is_empty());
        assert!(content.apply(playing("invalid")).contains_key("Metadata"));
        assert_eq!(content.track.as_str(), NO_TRACK);
    }

    #[test]
    fn invalid_rates_are_ignored_and_keep_previous_rate() {
        let mut content = Content::default();
        assert_eq!(content.rate, 1.0);
        let publish = |content: &mut Content, rate| {
            content.apply(Publication {
                status: "Playing",
                rate,
                track: "/org/telegram/desktop/track/1",
                length: Some(60_000_000),
                title: "Track",
                artists: vec!["Artist".into()],
                artwork: "",
                next: false,
                previous: false,
                seek: false,
            })
        };
        assert!(!publish(&mut content, 1.5).is_empty());
        assert_eq!(content.rate, 1.5);
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0, -0.0] {
            assert!(publish(&mut content, invalid).is_empty(), "rate {invalid:?}");
            assert_eq!(content.rate, 1.5, "rate {invalid:?}");
            assert!(publish(&mut content, invalid).is_empty(), "repeat rate {invalid:?}");
            assert_eq!(content.rate, 1.5, "repeat rate {invalid:?}");
        }
        assert_eq!(names(publish(&mut content, 0.5)), ["MaximumRate", "MinimumRate", "Rate"]);
        assert_eq!(content.rate, 0.5);
    }

    struct Harness {
        lifecycle: Lifecycle,
        clock: f64,
        accepts_at_once: bool,
        calls: Vec<String>,
        player: Option<Snapshot>,
        pending: Vec<(u64, Snapshot, Position)>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                lifecycle: Lifecycle::default(),
                clock: 100.0,
                accepts_at_once: true,
                calls: Vec::new(),
                player: None,
                pending: Vec::new(),
            }
        }

        fn run(&mut self, step: Step) {
            match step {
                Step::None => {}
                Step::Export(generation, snapshot, position) => {
                    self.calls.push("export".into());
                    self.player = Some(snapshot.clone());
                    if self.accepts_at_once {
                        let follow = self.lifecycle.finish_export(generation, snapshot, position, true, self.clock);
                        self.run(follow);
                    } else {
                        self.pending.push((generation, snapshot, position));
                    }
                }
                Step::Update { snapshot, seeked, .. } => {
                    if let Some(old) = &self.player {
                        let mut changed = Vec::new();
                        if snapshot.status != old.status { changed.push("PlaybackStatus"); }
                        if snapshot.rate != old.rate { changed.push("Rate"); }
                        if snapshot.track != old.track || snapshot.length != old.length || snapshot.title != old.title || snapshot.artists != old.artists {
                            changed.push("Metadata");
                        }
                        if snapshot.next != old.next { changed.push("CanGoNext"); }
                        if snapshot.previous != old.previous { changed.push("CanGoPrevious"); }
                        if snapshot.seek != old.seek { changed.push("CanSeek"); }
                        changed.sort();
                        if !changed.is_empty() {
                            self.calls.push(format!("update {}", changed.join(",")));
                            self.player = Some(snapshot);
                        }
                    }
                    if let Some(pos) = seeked {
                        self.calls.push(format!("seeked {pos}"));
                    }
                }
                Step::Withdraw => {
                    self.calls.push("withdraw".into());
                }
            }
        }

        fn reply_first(&mut self, accepted: bool) {
            let (generation, snapshot, position) = self.pending.remove(0);
            let follow = self.lifecycle.finish_export(generation, snapshot, position, accepted, self.clock);
            self.run(follow);
        }

        fn publish_full(
            &mut self,
            title: &str,
            artist: Option<&str>,
            state: LoomPlayerState,
            duration: f64,
            elapsed: f64,
            rate: f64,
            identity: Option<&[u8]>,
        ) {
            let item = NowPlaying::new(
                title.into(),
                artist.map(str::to_owned),
                LoomPlayerKind::Audio,
                state,
                duration,
                elapsed,
                rate,
                identity.map(<[u8]>::to_vec),
                0,
            );
            let step = self.lifecycle.publish(item, self.clock);
            self.run(step);
        }

        fn publish_default(&mut self) {
            self.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 0.0, 1.0, None);
        }

        fn clear(&mut self) {
            let step = self.lifecycle.withdraw(self.clock);
            self.run(step);
        }

        fn set_available(&mut self, next: bool, previous: bool, seek: bool) {
            let step = self.lifecycle.set_available(LoomPlayerAvailable { next, previous, seek }, self.clock);
            self.run(step);
        }

        fn set_present(&mut self, present: bool) {
            let step = self.lifecycle.set_present(present, self.clock);
            self.run(step);
        }

        fn position(&self) -> i64 {
            self.lifecycle.position(self.clock)
        }

        fn send(&self, input: Input<'_>) -> Option<Command> {
            self.lifecycle.dispatch(input, self.clock)
        }

        fn take_calls(&mut self) -> Vec<String> {
            mem::take(&mut self.calls)
        }
    }

    #[test]
    fn times_stay_inside_the_item() {
        for (duration, elapsed, rate) in [(f64::INFINITY, f64::NAN, f64::NAN), (-10.0, -5.0, -2.0)] {
            let value = NowPlaying::new("Song".into(), Some("Artist".into()), LoomPlayerKind::Audio, LoomPlayerState::Playing, duration, elapsed, rate, None, 0);
            assert_eq!([value.duration, value.elapsed, value.rate], [0.0, 0.0, 0.0]);
        }
        let clamped = NowPlaying::new("Song".into(), Some("Artist".into()), LoomPlayerKind::Audio, LoomPlayerState::Playing, 60.0, 100.0, 1.5, None, 0);
        assert_eq!(clamped.elapsed, 60.0);
        assert_eq!(clamped.current_position(0.0, 10.0), 60.0);
        let advancing = NowPlaying::new("Song".into(), Some("Artist".into()), LoomPlayerKind::Audio, LoomPlayerState::Playing, 60.0, 12.0, 1.5, None, 0);
        assert_eq!(advancing.current_position(0.0, 10.0), 27.0);
        assert_eq!(advancing.current_position(0.0, 1000.0), 60.0);
        assert_eq!(advancing.current_position(10.0, 5.0), 12.0);
    }

    #[test]
    fn the_first_item_exports_the_player() {
        let mut h = Harness::new();
        h.set_available(true, false, true);
        assert!(h.take_calls().is_empty());
        h.publish_full("So\0ng", Some("Artist"), LoomPlayerState::Playing, 60.0, 1.5, 2.0, None);
        assert_eq!(h.take_calls(), ["export"]);
        let p = h.player.as_ref().unwrap();
        assert_eq!(p.status, "Playing");
        assert_eq!(p.rate, 2.0);
        assert_eq!(p.track, "/org/telegram/desktop/track/1");
        assert_eq!(p.length, Some(60_000_000));
        assert_eq!(p.title, "Song");
        assert_eq!(p.artists, ["Artist"]);
        assert_eq!([p.next, p.previous, p.seek], [true, false, true]);
        assert_eq!(h.position(), 1_500_000);
        h.clock += 2.0;
        assert_eq!(h.position(), 5_500_000);
        h.clock += 1000.0;
        assert_eq!(h.position(), 60_000_000);
    }

    #[test]
    fn pausing_keeps_the_last_rate_and_holds_the_position() {
        let mut h = Harness::new();
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 0.0, 1.5, None);
        h.clock += 2.0;
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Paused, 60.0, 3.0, 0.0, None);
        assert_eq!(h.take_calls(), ["export", "update PlaybackStatus"]);
        assert_eq!(h.player.as_ref().unwrap().rate, 1.5);
        h.clock += 10.0;
        assert_eq!(h.position(), 3_000_000);
    }

    #[test]
    fn non_playing_items_hold_position_with_positive_rate() {
        let mut h = Harness::new();
        for state in [LoomPlayerState::Paused, LoomPlayerState::Stopped] {
            h.publish_full("Song", Some("Artist"), state, 60.0, 8.0, 2.0, None);
            h.clock += 5.0;
            assert_eq!(h.position(), 8_000_000);
            h.set_available(false, false, true);
            assert_eq!(h.send(Input::Seek(2_000_000)), Some(Command::Seek(10.0)));
            h.set_available(false, false, false);
            assert!(!h.take_calls().iter().any(|call| call.starts_with("seeked")));
        }
    }

    #[test]
    fn only_jumps_are_reported_as_seeked() {
        let mut h = Harness::new();
        h.publish_default();
        h.clock += 5.0;
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 5.3, 1.0, None);
        assert_eq!(h.take_calls(), ["export"]);
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 30.0, 1.0, None);
        assert_eq!(h.take_calls(), ["seeked 30000000"]);
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Paused, 60.0, 30.0, 0.0, None);
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Paused, 60.0, 30.2, 0.0, None);
        assert_eq!(h.take_calls(), ["update PlaybackStatus", "seeked 30200000"]);
    }

    #[test]
    fn reaching_the_end_is_not_a_seek() {
        let mut h = Harness::new();
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 59.0, 2.0, None);
        h.clock += 1.0;
        assert_eq!(h.position(), 60_000_000);
        h.set_available(false, false, true);
        h.clock += 3.0;
        h.set_available(false, false, true);
        assert_eq!(h.take_calls(), ["export", "update CanSeek"]);
        h.clock += 1.0;
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Paused, 60.0, 60.0, 0.0, None);
        assert_eq!(h.take_calls(), ["update PlaybackStatus"]);
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 15.0, 2.0, None);
        assert_eq!(h.take_calls(), ["update PlaybackStatus", "seeked 15000000"]);
    }

    #[test]
    fn buffering_is_corrected_once_playback_continues() {
        let mut h = Harness::new();
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 10.0, 1.0, None);
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 10.0, 0.0, None);
        assert_eq!(h.take_calls(), ["export"]);
        h.clock += 4.0;
        assert_eq!(h.position(), 10_000_000);
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 10.0, 1.0, None);
        assert_eq!(h.take_calls(), ["seeked 10000000"]);
    }

    #[test]
    fn a_new_track_gets_its_own_identifier_without_seeked() {
        let mut h = Harness::new();
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 40.0, 1.0, None);
        h.publish_full("Next", Some("Artist"), LoomPlayerState::Playing, 60.0, 0.0, 1.0, None);
        assert_eq!(h.take_calls(), ["export", "update Metadata"]);
        assert_eq!(h.player.as_ref().unwrap().track, "/org/telegram/desktop/track/2");
        h.publish_full("Next", Some("Artist"), LoomPlayerState::Playing, 61.0, 0.0, 1.0, None);
        assert_eq!(h.player.as_ref().unwrap().track, "/org/telegram/desktop/track/2");
    }

    #[test]
    fn identical_metadata_with_different_identities_rejects_the_old_set_position() {
        let mut h = Harness::new();
        h.set_available(false, false, true);
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 0.0, 1.0, Some(b"id-1"));
        let first = h.player.as_ref().unwrap().track.clone();
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 0.0, 1.0, Some(b"id-2"));
        let second = h.player.as_ref().unwrap().track.clone();
        assert_ne!(first, second);
        assert_eq!(h.take_calls(), ["export", "update Metadata"]);
        assert_eq!(h.send(Input::SetPosition(&first, 2_000_000)), None);
        assert_eq!(h.send(Input::SetPosition(&second, 2_000_000)), Some(Command::Seek(2.0)));
    }

    #[test]
    fn explicit_identity_survives_seek_and_metadata_changes() {
        let mut h = Harness::new();
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 0.0, 1.0, Some(b"same-id"));
        let track = h.player.as_ref().unwrap().track.clone();
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 12.0, 1.0, Some(b"same-id"));
        assert_eq!(h.player.as_ref().unwrap().track, track);
        h.publish_full("Renamed", Some("Updated"), LoomPlayerState::Playing, 61.0, 12.0, 1.0, Some(b"same-id"));
        assert_eq!(h.player.as_ref().unwrap().track, track);
        assert_eq!(h.take_calls(), ["export", "seeked 12000000", "update Metadata"]);
    }

    #[test]
    fn a_new_track_that_resumes_partway_reports_its_position() {
        let mut h = Harness::new();
        h.publish_default();
        h.clock += 5.0;
        h.publish_full("Next", Some("Artist"), LoomPlayerState::Playing, 60.0, 30.0, 1.0, None);
        assert_eq!(h.take_calls(), ["export", "update Metadata", "seeked 30000000"]);
        h.clock += 1.0;
        h.publish_full("Third", Some("Artist"), LoomPlayerState::Playing, 60.0, 0.2, 1.0, None);
        assert_eq!(h.take_calls(), ["update Metadata"]);
        h.publish_full("Fourth", Some("Artist"), LoomPlayerState::Paused, 60.0, 12.0, 0.0, None);
        assert_eq!(h.take_calls(), ["update Metadata,PlaybackStatus", "seeked 12000000"]);
    }

    #[test]
    fn an_unknown_length_is_left_out_and_cannot_be_seeked() {
        let mut h = Harness::new();
        h.set_available(false, false, true);
        h.publish_full("Song", Some(""), LoomPlayerState::Playing, f64::INFINITY, 0.0, 1.0, None);
        h.clock += 2.0;
        h.set_available(false, false, true);
        assert_eq!(h.take_calls(), ["export"]);
        let p = h.player.as_ref().unwrap();
        assert_eq!(p.length, None);
        assert!(p.artists.is_empty());
        assert!(!p.seek);
        assert_eq!(h.send(Input::Seek(5)), None);
        assert_eq!(h.send(Input::SetPosition("/org/telegram/desktop/track/1", 0)), None);
    }

    #[test]
    fn playback_methods_become_commands() {
        let mut h = Harness::new();
        assert_eq!(h.send(Input::Play), None);
        h.publish_default();
        assert_eq!(
            [Input::Play, Input::Pause, Input::PlayPause, Input::Stop].into_iter().filter_map(|i| h.send(i)).collect::<Vec<_>>(),
            [Command::Play, Command::Pause, Command::TogglePlayPause, Command::Pause]
        );
        assert!(
            [Input::Next, Input::Previous, Input::Seek(1)].into_iter().filter_map(|i| h.send(i)).next().is_none()
        );
        h.set_available(true, true, false);
        assert_eq!(
            [Input::Next, Input::Previous].into_iter().filter_map(|i| h.send(i)).collect::<Vec<_>>(),
            [Command::NextTrack, Command::PreviousTrack]
        );
    }

    #[test]
    fn relative_seek_starts_at_the_current_position() {
        let mut h = Harness::new();
        h.set_available(true, false, true);
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.0, 10.0, 1.0, None);
        h.clock += 5.0;
        assert_eq!(h.send(Input::Seek(3_000_000)), Some(Command::Seek(18.0)));
        assert_eq!(h.send(Input::Seek(-20_000_000)), Some(Command::Seek(0.0)));
        assert_eq!(h.send(Input::Seek(i64::MIN)), Some(Command::Seek(0.0)));
        assert_eq!(h.send(Input::Seek(i64::MAX)), Some(Command::NextTrack));
        h.set_available(false, false, true);
        assert_eq!(h.send(Input::Seek(60_000_000)), None);
    }

    #[test]
    fn relative_seek_uses_the_advertised_microseconds() {
        let mut h = Harness::new();
        h.set_available(true, false, true);
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 60.3, 57.1, 1.0, None);
        assert_eq!(h.send(Input::Seek(3_200_000)), Some(Command::Seek(60.3)));
        assert_eq!(h.send(Input::Seek(3_200_001)), Some(Command::NextTrack));
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Playing, 10.0, 4.000_000_4, 1.0, None);
        assert_eq!(h.position(), 4_000_000);
        assert_eq!(h.send(Input::Seek(6_000_000)), Some(Command::Seek(10.0)));
        assert_eq!(h.send(Input::Seek(-4_000_000)), Some(Command::Seek(0.0)));
        h.set_available(false, false, true);
        assert_eq!(h.send(Input::Seek(6_000_000)), Some(Command::Seek(10.0)));
        assert_eq!(h.send(Input::Seek(6_000_001)), None);
    }

    #[test]
    fn set_position_ignores_old_tracks_and_positions_outside_the_track() {
        let mut h = Harness::new();
        h.set_available(false, false, true);
        h.publish_default();
        h.publish_full("Next", Some("Artist"), LoomPlayerState::Playing, 60.0, 0.0, 1.0, None);
        let current = "/org/telegram/desktop/track/2";
        assert_eq!(h.send(Input::SetPosition("/org/telegram/desktop/track/1", 1_000_000)), None);
        assert_eq!(h.send(Input::SetPosition(current, -1)), None);
        assert_eq!(h.send(Input::SetPosition(current, 60_000_001)), None);
        assert_eq!(h.send(Input::SetPosition(current, 60_000_000)), Some(Command::Seek(60.0)));
        assert_eq!(h.send(Input::SetPosition(current, 2_500_000)), Some(Command::Seek(2.5)));
    }

    #[test]
    fn changes_during_the_export_follow_its_reply() {
        let mut h = Harness::new();
        h.accepts_at_once = false;
        h.publish_default();
        h.publish_full("Next", Some("Artist"), LoomPlayerState::Playing, 60.0, 0.0, 1.0, None);
        h.set_available(true, false, false);
        assert_eq!(h.take_calls(), ["export"]);
        assert_eq!(h.send(Input::Play), None);
        h.reply_first(true);
        assert_eq!(h.take_calls(), ["update CanGoNext,Metadata"]);
        assert_eq!(h.send(Input::Play), Some(Command::Play));
    }

    #[test]
    fn a_refused_or_late_player_is_not_updated() {
        let mut h = Harness::new();
        h.accepts_at_once = false;
        h.publish_default();
        h.clear();
        h.reply_first(true);
        assert_eq!(h.take_calls(), ["export", "withdraw"]);
        h.publish_default();
        h.reply_first(false);
        assert_eq!(h.take_calls(), ["export"]);
        assert_eq!(h.send(Input::Play), None);
        h.accepts_at_once = true;
        h.publish_full("Song", Some("Artist"), LoomPlayerState::Paused, 60.0, 0.0, 0.0, None);
        assert_eq!(h.take_calls(), ["export"]);
        assert_eq!(h.send(Input::Play), Some(Command::Play));
    }

    #[test]
    fn the_current_item_returns_with_the_bus() {
        let mut h = Harness::new();
        h.publish_default();
        let _ = h.take_calls();
        h.set_present(false);
        assert_eq!(h.send(Input::Play), None);
        h.set_present(true);
        assert_eq!(h.take_calls(), ["export"]);
        h.clear();
        h.clear();
        h.set_present(true);
        assert_eq!(h.take_calls(), ["withdraw"]);
    }

    #[test]
    fn changes_while_disconnected_wait_for_the_bus() {
        let mut h = Harness::new();
        h.publish_default();
        let _ = h.take_calls();
        h.set_present(false);
        h.publish_full("Next", Some("Artist"), LoomPlayerState::Playing, 60.0, 0.0, 1.0, None);
        h.set_available(true, false, false);
        assert!(h.take_calls().is_empty());
        assert_eq!(h.send(Input::Next), None);
        h.set_present(true);
        assert_eq!(h.take_calls(), ["export"]);
        assert_eq!(h.player.as_ref().unwrap().title, "Next");
        assert_eq!(h.send(Input::Next), Some(Command::NextTrack));
    }

    #[test]
    fn metadata_strips_combining_mark_nul() {
        let mut h = Harness::new();
        let raw = LoomPlayerItem {
            title: "T\0\u{0301}itle".as_bytes().into(),
            artist: "A\0\u{0301}rtist".as_bytes().into(),
            has_artist: true,
            ..item(LoomPlayerState::Playing)
        };
        let (parsed, _) = raw.read();
        let step = h.lifecycle.publish(parsed, h.clock);
        h.run(step);
        let p = h.player.as_ref().unwrap();
        assert_eq!(p.title, "T\u{0301}itle");
        assert_eq!(p.artists, ["A\u{0301}rtist"]);
        assert!(!p.title.as_bytes().contains(&0));
        assert!(!p.artists[0].as_bytes().contains(&0));
    }

    #[test]
    fn withdraw_releases_an_active_or_pending_export() {
        static COMMANDS: Mutex<Vec<Kind>> = Mutex::new(Vec::new());
        extern "C" fn record_command(event: LoomPlayerEvent) {
            if event.kind != Kind::Lost {
                COMMANDS.lock().unwrap().push(event.kind);
            }
        }

        let _one = ONE_PLAYER.lock().unwrap();
        for immediate in [true, false] {
            let mut h = Harness::new();
            h.accepts_at_once = immediate;
            h.publish_default();
            h.clear();
            if !immediate {
                h.reply_first(true);
            }
            assert_eq!(h.take_calls(), ["export", "withdraw"]);
            assert_eq!(h.send(Input::Play), None);

            COMMANDS.lock().unwrap().clear();
            let (_daemon, address) = bus::testing::daemon();
            let desktop = bus::testing::client(&address);
            let bus_proxy = zbus::blocking::fdo::DBusProxy::new(&desktop).unwrap();
            let bus_name = zbus::names::BusName::try_from(name()).unwrap();
            let connection = connect(bus::testing::client(&address), record_command).unwrap();
            if immediate {
                assert!(publish_sync(connection, item(LoomPlayerState::Playing)));
                assert!(bus_proxy.name_has_owner(bus_name.clone()).unwrap());
                loom_player_withdraw(connection);
                drain_worker();
            } else {
                let (entered_tx, entered_rx) = mpsc::channel();
                let (release_tx, release_rx) = mpsc::channel();
                worker().send(Work::Gate(entered_tx, release_rx)).unwrap();
                entered_rx.recv_timeout(bus::PATIENCE).unwrap();
                assert!(loom_player_publish(connection, Some(&item(LoomPlayerState::Playing)), None));
                assert_eq!(player(connection, |p| (p.exported, p.lifecycle.pending_generation.is_some())), Some((false, true)));
                loom_player_withdraw(connection);
                assert_eq!(player(connection, |p| p.lifecycle.pending_generation.is_none()), Some(true));
                release_tx.send(()).unwrap();
                drain_worker();
            }
            assert_eq!(
                player(connection, |p| (p.exported, p.lifecycle.shown.is_none(), p.lifecycle.pending_generation.is_none(), p.shown.clone())),
                Some((false, true, true, Content::default()))
            );
            assert!(!bus_proxy.name_has_owner(bus_name).unwrap());
            Controls(Listener { connection, event: record_command }).play();
            assert!(COMMANDS.lock().unwrap().is_empty());
            lock().take();
        }
    }
}
