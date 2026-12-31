use super::now_playing::{Artwork, LoomPlayerAvailable, LoomPlayerEventKind as Kind, LoomPlayerKind, LoomPlayerState, NowPlaying, Position, strip_nul};
use windows::Media::SystemMediaTransportControlsButton as Button;

const TICKS: f64 = 10_000_000.0;
const REFRESH: f64 = 5.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Changes {
    pub playback: bool,
    pub display: bool,
    pub buttons: bool,
    pub timeline: bool,
}

impl Changes {
    pub const ALL: Self = Self { playback: true, display: true, buttons: true, timeline: true };
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Track {
    pub state: LoomPlayerState,
    pub rate: f64,
    pub kind: LoomPlayerKind,
    pub title: String,
    pub artist: String,
    pub next: bool,
    pub previous: bool,
    pub seek: bool,
    pub position: i64,
    pub end: i64,
    advance: f64,
    cover: u64,
}

impl Track {
    pub fn seek_range(&self) -> (i64, i64) {
        if self.seek { (0, self.end) } else { (self.position, self.position) }
    }

    fn at_end(&self) -> bool {
        self.position >= self.end
    }

    fn changes(&self, last: &Self, position: Position, value: f64, now: f64) -> Changes {
        let moves = self.advance > 0.0;
        let playback = self.state != last.state || self.rate != last.rate;
        let renamed = self.kind != last.kind || self.title != last.title || self.artist != last.artist;
        let resized = self.end != last.end || self.at_end() != last.at_end() || self.seek != last.seek || self.advance != last.advance;
        let stale = moves && value != position.value && now - position.at >= REFRESH;
        Changes {
            playback,
            display: renamed || self.cover != last.cover,
            buttons: self.next != last.next || self.previous != last.previous,
            timeline: playback || renamed || resized || stale || position.jumped(value, now, moves),
        }
    }
}

pub(super) trait Panel {
    fn show(&mut self, track: &Track, changes: Changes, artwork: Option<&Artwork>) -> bool;
    fn clear(&mut self);
}

fn ticks(seconds: f64) -> i64 {
    (seconds * TICKS).round() as i64
}

pub(super) struct Session {
    item: Option<NowPlaying>,
    artwork: Option<Artwork>,
    cover: u64,
    available: LoomPlayerAvailable,
    published_at: f64,
    rate: f64,
    shown: Option<(Track, Position)>,
}

impl Session {
    pub fn new() -> Self {
        Self { item: None, artwork: None, cover: 0, available: LoomPlayerAvailable::default(), published_at: 0.0, rate: 1.0, shown: None }
    }

    pub fn publish(&mut self, item: NowPlaying, artwork: Option<Option<Artwork>>, at: f64) {
        if let Some(artwork) = artwork {
            self.artwork = artwork;
            self.cover += 1;
        }
        if item.rate > 0.0 {
            self.rate = item.rate;
        }
        self.item = Some(item);
        self.published_at = at;
    }

    pub fn set_available(&mut self, available: LoomPlayerAvailable) {
        self.available = available;
    }

    pub fn withdraw(&mut self) {
        self.item = None;
        self.artwork = None;
    }

    pub fn sync(&mut self, now: f64, panel: &mut impl Panel) {
        let Some(item) = &self.item else {
            if self.shown.take().is_some() {
                panel.clear();
            }
            return;
        };
        let value = item.current_position(self.published_at, now);
        let track = self.track(item, value);
        let changes = self.shown.as_ref().map_or(Changes::ALL, |(last, position)| track.changes(last, *position, value, now));
        if changes == Changes::default() {
            return;
        }
        let position = match &self.shown {
            Some((_, position)) if !changes.timeline => *position,
            _ => Position { value, at: now, advance: if track.at_end() { 0.0 } else { track.advance }, limit: None },
        };
        let artwork = self.artwork.as_ref().filter(|_| changes.display);
        self.shown = panel.show(&track, changes, artwork).then_some((track, position));
    }

    pub fn deadline(&self) -> Option<f64> {
        let (track, position) = self.shown.as_ref()?;
        (track.advance > 0.0 && !track.at_end()).then_some(position.at + REFRESH)
    }

    pub fn press(&self, button: Button) -> Option<Kind> {
        let (kind, allowed) = match button {
            Button::Play => (Kind::Play, true),
            Button::Pause | Button::Stop => (Kind::Pause, true),
            Button::Next => (Kind::NextTrack, self.available.next),
            Button::Previous => (Kind::PreviousTrack, self.available.previous),
            _ => return None,
        };
        (allowed && self.item.is_some() && self.shown.is_some()).then_some(kind)
    }

    pub fn seek(&self, position: i64) -> Option<f64> {
        let duration = self.item.as_ref()?.duration;
        let inside = duration > 0.0 && (0..=ticks(duration)).contains(&position);
        (inside && self.available.seek && self.shown.is_some()).then(|| duration.min(position as f64 / TICKS))
    }

    fn track(&self, item: &NowPlaying, value: f64) -> Track {
        Track {
            state: item.state,
            rate: self.rate,
            kind: item.kind,
            title: strip_nul(&item.title),
            artist: item.artist.as_deref().map(strip_nul).unwrap_or_default(),
            next: self.available.next,
            previous: self.available.previous,
            seek: self.available.seek && item.duration > 0.0,
            position: ticks(value),
            end: ticks(item.duration),
            advance: if item.state == LoomPlayerState::Playing { item.rate } else { 0.0 },
            cover: self.cover,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERYTHING: &str = "playback display buttons timeline";

    #[derive(Default)]
    struct Shown {
        calls: Vec<String>,
        track: Option<Track>,
        covers: Vec<Option<Artwork>>,
        refuses: bool,
    }

    impl Panel for Shown {
        fn show(&mut self, track: &Track, changes: Changes, artwork: Option<&Artwork>) -> bool {
            let parts = [(changes.playback, "playback"), (changes.display, "display"), (changes.buttons, "buttons"), (changes.timeline, "timeline")];
            let parts: Vec<&str> = parts.into_iter().filter_map(|(changed, name)| changed.then_some(name)).collect();
            self.calls.push(parts.join(" "));
            self.track = Some(track.clone());
            if changes.display {
                self.covers.push(artwork.cloned());
            }
            !self.refuses
        }

        fn clear(&mut self) {
            self.calls.push("clear".into());
            self.track = None;
        }
    }

    struct Player {
        session: Session,
        panel: Shown,
        now: f64,
    }

    fn song(duration: f64, elapsed: f64, rate: f64) -> NowPlaying {
        NowPlaying::new("Song".into(), Some("Artist".into()), LoomPlayerKind::Audio, LoomPlayerState::Playing, duration, elapsed, rate, None, 0)
    }

    impl Player {
        fn new() -> Self {
            Self { session: Session::new(), panel: Shown::default(), now: 100.0 }
        }

        fn sync(&mut self) {
            self.session.sync(self.now, &mut self.panel);
        }

        fn publish(&mut self, item: NowPlaying) {
            self.publish_with(item, None);
        }

        fn publish_with(&mut self, item: NowPlaying, artwork: Option<Option<Artwork>>) {
            self.session.publish(item, artwork, self.now);
            self.sync();
        }

        fn allow(&mut self, next: bool, previous: bool, seek: bool) {
            self.session.set_available(LoomPlayerAvailable { next, previous, seek });
            self.sync();
        }

        fn withdraw(&mut self) {
            self.session.withdraw();
            self.sync();
        }

        fn run(&mut self, seconds: f64) {
            let until = self.now + seconds;
            while let Some(next) = self.session.deadline().filter(|&next| next <= until) {
                self.now = next;
                self.sync();
            }
            self.now = until;
        }

        fn calls(&mut self) -> Vec<String> {
            std::mem::take(&mut self.panel.calls)
        }

        fn shown(&self) -> &Track {
            self.panel.track.as_ref().unwrap()
        }
    }

    #[test]
    fn the_first_item_shows_everything() {
        let mut player = Player::new();
        player.allow(true, false, true);
        assert!(player.calls().is_empty());
        player.publish(NowPlaying { title: "So\0n\0\u{301}g".into(), artist: Some("Ar\0\u{301}tist".into()), ..song(60.0, 1.5, 2.0) });
        assert_eq!(player.calls(), [EVERYTHING]);
        let track = player.shown();
        assert_eq!((track.state, track.rate, track.kind), (LoomPlayerState::Playing, 2.0, LoomPlayerKind::Audio));
        assert_eq!((track.title.as_str(), track.artist.as_str(), track.next, track.previous), ("Son\u{301}g", "Ar\u{301}tist", true, false));
        assert_eq!((track.position, track.end, track.seek_range()), (15_000_000, 600_000_000, (0, 600_000_000)));
        player.publish(NowPlaying { artist: None, kind: LoomPlayerKind::Video, state: LoomPlayerState::Stopped, ..song(60.0, 0.0, 0.0) });
        let track = player.shown();
        assert_eq!((track.state, track.rate, track.kind, track.artist.as_str()), (LoomPlayerState::Stopped, 2.0, LoomPlayerKind::Video, ""));
    }

    #[test]
    fn only_the_changed_parts_are_sent() {
        let mut player = Player::new();
        player.publish(song(60.0, 0.0, 1.0));
        player.calls();
        player.publish(song(60.0, 0.0, 1.0));
        player.allow(false, false, false);
        assert!(player.calls().is_empty());
        player.allow(true, true, false);
        player.allow(true, true, true);
        let next = NowPlaying { title: "Next".into(), ..song(60.0, 0.0, 1.0) };
        player.publish(next.clone());
        player.publish(NowPlaying { state: LoomPlayerState::Paused, rate: 0.0, ..next });
        assert_eq!(player.calls(), ["buttons", "timeline", "display timeline", "playback timeline"]);
        assert_eq!((player.shown().state, player.shown().rate), (LoomPlayerState::Paused, 1.0));
    }

    #[test]
    fn the_timeline_is_refreshed_while_playing() {
        let mut player = Player::new();
        player.publish(song(12.0, 0.0, 1.0));
        player.calls();
        player.run(4.9);
        assert!(player.calls().is_empty());
        player.run(0.2);
        assert_eq!(player.calls(), ["timeline"]);
        assert_eq!(player.shown().position, 50_000_000);
        player.run(60.0);
        assert_eq!(player.calls(), ["timeline", "timeline"]);
        assert_eq!(player.shown().position, 120_000_000);
        assert_eq!(player.session.deadline(), None);
    }

    #[test]
    fn a_button_change_does_not_put_off_the_refresh() {
        let mut player = Player::new();
        player.publish(song(60.0, 0.0, 1.0));
        player.run(4.0);
        player.allow(true, false, false);
        player.calls();
        assert_eq!(player.session.deadline(), Some(105.0));
        player.run(1.0);
        assert_eq!(player.calls(), ["timeline"]);
        assert_eq!(player.session.deadline(), Some(110.0));
    }

    #[test]
    fn nothing_is_refreshed_while_paused_buffering_or_without_a_length() {
        let mut player = Player::new();
        let paused = NowPlaying { state: LoomPlayerState::Paused, ..song(60.0, 10.0, 0.0) };
        for item in [paused, song(60.0, 10.0, 0.0), song(f64::INFINITY, 10.0, 1.0)] {
            player.publish(item);
            assert_eq!(player.session.deadline(), None);
        }
        player.publish(song(60.0, 0.0, 1.0));
        assert_eq!(player.session.deadline(), Some(105.0));
        player.withdraw();
        assert_eq!(player.session.deadline(), None);
    }

    #[test]
    fn the_timeline_stays_at_the_end_until_replay() {
        let mut player = Player::new();
        for duration in [0.0, 60.0] {
            player.publish(song(duration, duration, 1.0));
            player.calls();
            player.run(1.0);
            player.publish(song(duration, duration, 1.0));
            assert!(player.calls().is_empty());
            player.run(1.0);
            player.allow(true, false, false);
            assert_eq!(player.calls(), ["buttons"]);
            assert_eq!(player.session.deadline(), None);
            player.allow(false, false, false);
        }
        player.publish(song(60.0, 0.0, 1.0));
        assert_eq!(player.calls(), ["buttons", "timeline"]);
        assert_eq!(player.session.deadline(), Some(player.now + REFRESH));
    }

    #[test]
    fn replaying_a_short_track_restarts_timeline_updates() {
        let mut player = Player::new();
        player.publish(song(0.4, 0.4, 1.0));
        assert_eq!(player.session.deadline(), None);
        player.calls();
        player.publish(song(0.4, 0.0, 1.0));
        assert_eq!(player.calls(), ["timeline"]);
        assert_eq!(player.shown().position, 0);
        player.run(5.0);
        assert_eq!(player.shown().position, 4_000_000);
        assert_eq!(player.session.deadline(), None);
    }

    #[test]
    fn frequent_position_updates_keep_the_refresh_and_the_latest_position() {
        let mut player = Player::new();
        player.publish(song(180.0, 0.0, 1.0));
        player.calls();
        for tick in 1..=1200 {
            let time = f64::from(tick) * 0.05;
            player.run(100.0 + time - player.now);
            player.publish(song(180.0, time + 0.05, 1.0));
        }
        let calls = player.calls();
        assert!((11..=12).contains(&calls.len()) && calls.iter().all(|call| call == "timeline"), "{calls:?}");
        assert!((550_000_000..=600_500_000).contains(&player.shown().position));
        player.publish(NowPlaying { state: LoomPlayerState::Paused, ..song(180.0, 60.05, 0.0) });
        assert_eq!((player.shown().position, player.session.deadline()), (600_500_000, None));
    }

    #[test]
    fn only_jumps_move_the_timeline() {
        let mut player = Player::new();
        player.publish(song(60.0, 0.0, 1.0));
        player.calls();
        player.now += 3.0;
        player.publish(song(60.0, 3.3, 1.0));
        assert!(player.calls().is_empty());
        player.publish(song(60.0, 30.0, 1.0));
        assert_eq!(player.calls(), ["timeline"]);
        assert_eq!(player.shown().position, 300_000_000);
        player.publish(song(60.0, 30.0, 0.0));
        player.now += 4.0;
        player.publish(song(60.0, 30.0, 1.0));
        assert_eq!(player.calls(), ["timeline", "timeline"]);
        assert_eq!(player.shown().position, 300_000_000);
    }

    #[test]
    fn buttons_become_commands() {
        let mut player = Player::new();
        assert_eq!(player.session.press(Button::Play), None);
        player.publish(song(60.0, 0.0, 1.0));
        let pressed = |player: &Player, buttons: std::ops::RangeInclusive<i32>| buttons.filter_map(|button| player.session.press(Button(button))).collect::<Vec<_>>();
        assert_eq!(pressed(&player, -1..=100), [Kind::Play, Kind::Pause, Kind::Pause]);
        player.allow(true, true, false);
        assert_eq!(pressed(&player, 3..=100), [Kind::NextTrack, Kind::PreviousTrack]);
        player.withdraw();
        assert!(pressed(&player, -1..=100).is_empty());
    }

    #[test]
    fn a_requested_position_must_be_inside_the_track() {
        let mut player = Player::new();
        player.publish(song(60.0, 0.0, 1.0));
        assert_eq!(player.session.seek(10_000_000), None);
        player.allow(false, false, true);
        assert_eq!([0, 25_000_000, 600_000_000].map(|position| player.session.seek(position)), [Some(0.0), Some(2.5), Some(60.0)]);
        assert_eq!([-1, 600_000_001, i64::MIN, i64::MAX].map(|position| player.session.seek(position)), [None; 4]);
        player.publish(song(f64::INFINITY, 0.0, 1.0));
        assert_eq!((player.session.seek(0), player.shown().end), (None, 0));
    }

    #[test]
    fn an_unseekable_track_has_no_seek_range() {
        let mut player = Player::new();
        player.publish(song(60.0, 10.0, 1.0));
        assert_eq!(player.shown().seek_range(), (100_000_000, 100_000_000));
    }

    #[test]
    fn a_refused_state_is_sent_again_in_full() {
        let mut player = Player::new();
        player.panel.refuses = true;
        player.publish(song(60.0, 0.0, 1.0));
        assert_eq!(player.calls(), [EVERYTHING]);
        assert_eq!((player.session.press(Button::Play), player.session.deadline()), (None, None));
        player.panel.refuses = false;
        player.publish(song(60.0, 0.0, 1.0));
        assert_eq!(player.calls(), [EVERYTHING]);
        assert_eq!(player.session.press(Button::Play), Some(Kind::Play));
    }

    #[test]
    fn refused_artwork_is_sent_again_and_leaves_with_the_item() {
        let mut player = Player::new();
        let red: Artwork = (1, 1, vec![255, 0, 0, 255]);
        player.panel.refuses = true;
        player.publish_with(song(60.0, 0.0, 1.0), Some(Some(red.clone())));
        player.panel.refuses = false;
        player.sync();
        assert_eq!(player.calls(), [EVERYTHING; 2]);
        assert_eq!(player.panel.covers, [Some(red.clone()), Some(red)]);
        player.withdraw();
        assert!(player.session.artwork.is_none());
    }

    #[test]
    fn artwork_follows_the_track_without_touching_its_timeline() {
        let mut player = Player::new();
        let (red, blue): (Artwork, Artwork) = ((1, 1, vec![255, 0, 0, 255]), (1, 1, vec![0, 0, 255, 255]));
        let paused = |title: &str| NowPlaying { title: title.into(), state: LoomPlayerState::Paused, ..song(60.0, 0.0, 1.0) };
        player.publish(song(60.0, 0.0, 1.0));
        player.publish_with(song(60.0, 0.0, 1.0), Some(Some(red.clone())));
        player.publish(song(60.0, 0.0, 1.0));
        player.publish(paused("Song"));
        player.publish_with(paused("Song"), Some(Some(blue.clone())));
        player.publish_with(paused("Next"), Some(None));
        player.publish_with(paused("Last"), Some(Some(red.clone())));
        player.publish(paused("Same cover"));
        assert_eq!(player.calls(), [EVERYTHING, "display", "playback timeline", "display", "display timeline", "display timeline", "display timeline"]);
        assert_eq!(player.panel.covers, [None, Some(red.clone()), Some(blue), None, Some(red.clone()), Some(red)]);
        player.withdraw();
        assert!(player.session.artwork.is_none());
    }

    #[test]
    fn a_withdrawn_item_is_cleared_once_and_a_new_one_shows_everything() {
        let mut player = Player::new();
        player.withdraw();
        assert!(player.calls().is_empty());
        player.publish(song(60.0, 0.0, 1.0));
        player.withdraw();
        player.withdraw();
        player.publish(song(60.0, 0.0, 1.0));
        assert_eq!(player.calls(), [EVERYTHING, "clear", EVERYTHING]);
    }
}
