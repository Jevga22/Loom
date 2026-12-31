use super::{Shell, effects::Fields, sparks::Random};
use crate::{model::Frame, values::Result};

const LIFETIME: f64 = 8.;
const GROWTH: f64 = 0.4;
const SIDE: f64 = 10. / 9.;
const OUTSET: f64 = 20.;
const REACH: f64 = 35.;
const MOST_BIRTHS: f64 = 100_000.;
const DAY: f64 = 86_400.;
const STREAM: u64 = 3;
const REVEAL: f64 = 0.3;
const HIDE: f64 = 0.4;
const WAKE: f64 = 1. / 30.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediaDust {
    revealed: bool,
    pub stationary: bool,
    limit: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speck {
    pub x: f64,
    pub y: f64,
    pub side: f64,
    pub alpha: f64,
}

#[derive(Clone)]
pub struct DustLoop {
    pub(super) dust: MediaDust,
    pub(super) frame: Frame,
    pub(super) clip: Frame,
    pub(super) holes: Vec<Shell>,
    pub(super) time: f64,
}

impl DustLoop {
    pub fn reach(&self) -> Frame {
        let (Frame { x, y, width, height }, outset) = (self.frame, self.dust.outset());
        Frame { x: x - outset, y: y - outset, width: width + outset * 2., height: height + outset * 2. }
    }

    pub fn specks(&self, elapsed: f64, draw: impl FnMut(Speck)) {
        self.dust.specks(self.frame, self.time + elapsed, &self.holes, self.clip, draw);
    }
}

#[derive(Default)]
pub(super) struct Clock {
    pub now: f64,
    delay: f64,
    stopped: bool,
}

impl Clock {
    pub fn advance(&mut self, time: f64, runs: bool) {
        if runs && self.stopped {
            self.delay = time - self.now;
        }
        if runs {
            self.now = time - self.delay;
        }
        self.stopped = !runs;
    }

    pub fn wake(&self) -> Option<f64> {
        (!self.stopped).then_some(WAKE)
    }
}

pub(super) struct Fade {
    target: f64,
    start: f64,
    from: f64,
    pub moves: bool,
    pub drawn: bool,
}

impl Fade {
    pub fn new(dust: MediaDust) -> Self {
        Self { target: dust.shown(), start: 0., from: 0., moves: false, drawn: true }
    }

    pub fn follow(&mut self, dust: MediaDust, time: f64) -> f64 {
        let next = dust.shown();
        let length = if self.target == 0. { REVEAL } else { HIDE };
        let t = ((time - self.start) / length).clamp(0., 1.);
        let opacity = if self.moves && t < 1. { self.from + (self.target - self.from) * t } else { self.target };
        if next != self.target {
            (self.start, self.from, self.target) = (time, opacity, next);
        }
        self.moves = opacity != next;
        self.drawn = true;
        opacity
    }
}

fn twinkle(age: f64) -> f64 {
    if age < 0.25 {
        0.
    } else if age < 0.5 {
        (age - 0.25) * 4.
    } else {
        1. - (age - 0.5) * 4.
    }
}

fn covers(hole: &Shell, [x, y]: [f64; 2]) -> bool {
    let Frame { x: left, y: top, width, height } = hole.frame;
    let (right, bottom) = (left + width, top + height);
    if x < left || y < top || x >= right || y >= bottom {
        return false;
    }
    let (is_left, is_top) = (x < left + width / 2., y < top + height / 2.);
    let [tl, tr, br, bl] = hole.radii;
    let radius = match (is_top, is_left) {
        (true, true) => tl,
        (true, false) => tr,
        (false, true) => bl,
        (false, false) => br,
    };
    let dx = (radius - if is_left { x - left } else { right - x }).max(0.);
    let dy = (radius - if is_top { y - top } else { bottom - y }).max(0.);
    dx * dx + dy * dy <= radius * radius
}

impl Speck {
    pub fn media(revealed: bool, stationary: bool, limit: Option<f64>) -> MediaDust {
        MediaDust { revealed, stationary, limit }
    }
}

impl MediaDust {
    pub fn opacity(self, state: Option<([f64; 3], bool)>, time: f64) -> (f64, [f64; 3], bool) {
        let mut fade = match state {
            None => Fade::new(self),
            Some(([target, start, from], moves)) => Fade { target, start, from, moves, drawn: true },
        };
        let opacity = fade.follow(self, time);
        (opacity, [fade.target, fade.start, fade.from], fade.moves)
    }

    pub(super) fn read(fields: &Fields<'_>, limit: Option<f64>) -> Result<Option<Self>> {
        if fields.input("style")?.text() != Some("spoiler") {
            return Ok(None);
        }
        let flag = |key| fields.input(key).map(|value| value.truthy());
        Ok(Some(Self { revealed: flag("revealed")?, stationary: flag("stationary")?, limit }))
    }

    fn outset(self) -> f64 {
        if self.stationary { 0. } else { OUTSET }
    }

    pub(super) fn shown(self) -> f64 {
        if self.revealed { 0. } else { 1. }
    }

    pub fn specks(self, bounds: Frame, time: f64, holes: &[Shell], clip: Frame, mut draw: impl FnMut(Speck)) {
        if bounds.width <= 0. || bounds.height <= 0. {
            return;
        }
        let (outset, density) = (self.outset(), if self.stationary { 0.016 } else { 0.02 });
        let (width, height) = (bounds.width + outset * 2., bounds.height + outset * 2.);
        let births = (width * height * density).min(MOST_BIRTHS).min(self.limit.map_or(f64::INFINITY, |most| most / LIFETIME));
        if births <= 0. || !births.is_finite() || !time.is_finite() {
            return;
        }
        let clock = time % DAY;
        let last = (clock * births).floor() as i64;
        let first = ((clock - LIFETIME) * births).floor() as i64 + 1;
        let middle = [bounds.width / 2., bounds.height / 2.];
        let pulls = [0., 2.4].map(|phase| [
            middle[0] + width * 0.4 * (clock * 0.73 + phase).cos(),
            middle[1] + height * 0.4 * (clock * 0.51 + phase).sin(),
        ]);
        for number in first..=last {
            let mut random = Random::new(STREAM, number);
            let age = clock - number as f64 / births;
            let alpha = (random.spread() + twinkle(age % 1.)).min(1.);
            if alpha <= 0. {
                continue;
            }
            let mut spot = [-outset + random.unit() * width, -outset + random.unit() * height];
            for pull in pulls.iter().filter(|_| !self.stationary) {
                let away = [pull[0] - spot[0], pull[1] - spot[1]];
                let strength = (1. - (away[0] * away[0] + away[1] * away[1]) / (REACH * REACH)).max(0.) * 0.5;
                spot = [spot[0] + away[0] * strength, spot[1] + away[1] * strength];
            }
            if holes.iter().any(|hole| covers(hole, spot)) {
                continue;
            }
            let side = (age / GROWTH).min(1.) * SIDE;
            let [x, y] = spot.map(|at| at - side / 2.);
            let is_inside = side > 0.
                && x >= -outset
                && y >= -outset
                && x + side <= bounds.width + outset
                && y + side <= bounds.height + outset;
            let (x, y) = (bounds.x + x, bounds.y + y);
            let is_near = x < clip.x + clip.width && y < clip.y + clip.height && x + side > clip.x && y + side > clip.y;
            if is_inside && is_near {
                draw(Speck { x, y, side, alpha });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUST: MediaDust = MediaDust { revealed: false, stationary: true, limit: None };
    const AREA: Frame = Frame { x: 10., y: 20., width: 100., height: 80. };

    fn specks(dust: MediaDust, holes: &[Shell]) -> Vec<Speck> {
        let mut found = Vec::new();
        dust.specks(AREA, 40., holes, Frame { x: 0., y: 0., width: 400., height: 400. }, |speck| found.push(speck));
        found
    }

    #[test]
    fn still_dust_stays_on_the_picture_and_moving_dust_passes_its_edge() {
        let is_inside = |speck: &Speck| speck.x >= 10. && speck.y >= 20. && speck.x + speck.side <= 110. && speck.y + speck.side <= 100.;
        let still = specks(DUST, &[]);
        assert!(still.len() > 300 && still.iter().all(is_inside));
        let moving = specks(MediaDust { stationary: false, ..DUST }, &[]);
        assert!(moving.len() > still.len() && !moving.iter().all(is_inside));
        assert!(specks(MediaDust { limit: Some(300.), ..DUST }, &[]).len() < 300);
    }

    #[test]
    fn dust_reaches_as_far_as_its_specks_and_no_farther_when_it_stays_still() {
        let clip = Frame { x: 0., y: 0., width: 400., height: 400. };
        for (stationary, reach) in [(true, AREA), (false, Frame { x: -10., y: 0., width: 140., height: 120. })] {
            let dust = DustLoop { dust: MediaDust { stationary, ..DUST }, frame: AREA, clip, holes: Vec::new(), time: 40. };
            assert_eq!(dust.reach(), reach);
            dust.specks(0., |speck| {
                let [right, bottom] = [speck.x + speck.side - reach.x - reach.width, speck.y + speck.side - reach.y - reach.height];
                assert!(speck.x >= reach.x && speck.y >= reach.y && right <= 1e-9 && bottom <= 1e-9, "{speck:?}");
            });
        }
    }

    #[test]
    fn a_rounded_hole_covers_its_center_and_leaves_the_corner_free() {
        let hole = Shell { frame: Frame { x: 0., y: 0., width: 120., height: 80. }, radii: [20.; 4], smooth: false };
        assert!(!covers(&hole, [1., 1.]));
        assert!(covers(&hole, [60., 40.]));
    }

    #[test]
    fn no_dust_lies_over_a_child_but_its_round_corners_are_free() {
        let hole = Shell { frame: Frame { x: 0., y: 0., width: 100., height: 80. }, radii: [0.; 4], smooth: false };
        assert!(specks(DUST, &[hole]).is_empty());
        let corners = specks(DUST, &[Shell { radii: [40.; 4], ..hole }]);
        assert!(!corners.is_empty() && corners.len() < 100);
    }

    #[test]
    fn dust_leaves_when_it_is_revealed_and_its_clock_stops_with_the_window() {
        let mut fade = Fade::new(DUST);
        assert_eq!(fade.follow(DUST, 1.), 1.);
        let revealed = MediaDust { revealed: true, ..DUST };
        assert_eq!(fade.follow(revealed, 2.), 1.);
        assert!((fade.follow(revealed, 2. + REVEAL / 2.) - 0.5).abs() < 1e-9);
        assert_eq!((fade.follow(revealed, 3.), fade.moves), (0., false));
        let mut clock = Clock::default();
        for (time, runs, now) in [(3., true, 3.), (5., false, 3.), (9., true, 3.), (10., true, 4.)] {
            clock.advance(time, runs);
            assert_eq!(clock.now, now);
        }
    }

    #[test]
    fn dust_starts_as_it_is_and_turns_back_from_where_it_was() {
        let (mut state, mut fading) = (None, false);
        let mut at = |revealed, time| {
            let (opacity, next, moves) = MediaDust { revealed, ..DUST }.opacity(state.map(|state| (state, fading)), time);
            (state, fading) = (Some(next), moves);
            (opacity, moves)
        };
        assert_eq!(at(true, 0.), (0., false));
        assert_eq!(at(false, 1.), (0., true));
        for (time, opacity) in [(1.2, 0.5), (1.35, 0.25)] {
            let (shown, moves) = at(true, time);
            assert!((shown - opacity).abs() < 1e-6 && moves, "{time}: {shown}");
        }
        assert_eq!(at(true, 1.51), (0., false));
        assert_eq!(at(false, 2.).0, 0.);
        assert_eq!(at(false, 2.41), (1., false));
    }

    #[test]
    fn moving_dust_uses_the_margin_and_skips_round_holes() {
        let bounds = Frame { x: 0., y: 0., width: 120., height: 80. };
        let around = Frame { x: -20., y: -20., width: 160., height: 120. };
        let hole = Shell { frame: bounds, radii: [20.; 4], smooth: false };
        assert!(!covers(&hole, [1., 1.]) && covers(&hole, [60., 40.]));
        let inside = |frame: Frame, speck: &Speck| {
            speck.x >= frame.x && speck.y >= frame.y && speck.x + speck.side <= frame.x + frame.width && speck.y + speck.side <= frame.y + frame.height
        };
        let sample = |time, stationary, limit, holes: &[Shell]| {
            let mut found = Vec::new();
            MediaDust { stationary, limit, ..DUST }.specks(bounds, time, holes, around, |speck| found.push(speck));
            found
        };
        let all = sample(1., false, None, &[]);
        assert!(!all.is_empty());
        assert_eq!(all, sample(1., false, None, &[]));
        assert_ne!(all, sample(1.1, false, None, &[]));
        assert!(all.iter().any(|speck| !inside(bounds, speck)));
        assert!(all.iter().all(|speck| inside(around, speck)));
        let uncovered: Vec<_> = all.iter().copied()
            .filter(|speck| {
                let dx = ((speck.x + speck.side / 2. - 60.).abs() - 40.).max(0.);
                let dy = ((speck.y + speck.side / 2. - 40.).abs() - 20.).max(0.);
                dx * dx + dy * dy > 400.
            })
            .collect();
        assert!(!uncovered.is_empty() && uncovered.len() < all.len());
        assert_eq!(sample(1., false, None, &[hole]), uncovered);
        assert!(sample(1., false, Some(300.), &[]).len() <= 300);
        let still = sample(1., true, None, &[]);
        assert!(!still.is_empty() && still.iter().all(|speck| inside(bounds, speck)));
    }

    #[test]
    fn dust_is_born_by_area_and_never_passes_its_limits() {
        let whole = Frame { x: 0., y: 0., width: 5000., height: 5000. };
        let near = Frame { width: 50., height: 50., ..whole };
        let sample = |bounds, clip, stationary, limit| {
            let mut found = Vec::new();
            MediaDust { stationary, limit, ..DUST }.specks(bounds, 40., &[], clip, |speck| found.push(speck));
            found
        };
        for (bounds, clip, stationary, most) in [
            (AREA, whole, true, 100. * 80. * 0.016 * 8.),
            (AREA, whole, false, 140. * 120. * 0.02 * 8.),
            (whole, near, false, 800_000.),
        ] {
            let free = sample(bounds, clip, stationary, None);
            assert!(!free.is_empty());
            assert_eq!(free, sample(bounds, clip, stationary, Some(most + 1.)));
            assert_ne!(free, sample(bounds, clip, stationary, Some(most - 1.)));
        }
    }

    #[test]
    fn dust_grows_for_four_tenths_of_a_second_and_twinkles_once_per_second() {
        assert_eq!([0., 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.].map(twinkle), [0., 0., 0., 0.5, 1., 0.5, 0., -0.5, -1.]);
        let sample = |time| {
            let mut found = Vec::new();
            DUST.specks(AREA, time, &[], AREA, |speck| found.push(speck));
            found
        };
        let pairs = |later: f64| {
            let next = sample(40. + later);
            sample(40.).into_iter().filter_map(|speck| {
                let middle = |speck: &Speck| [speck.x + speck.side / 2., speck.y + speck.side / 2.];
                let [x, y] = middle(&speck);
                next.iter().find(|next| {
                    let at = middle(next);
                    (at[0] - x).abs() < 1e-9 && (at[1] - y).abs() < 1e-9
                }).map(|next| (speck, *next))
            }).collect::<Vec<_>>()
        };
        let grown = pairs(0.1);
        assert!(grown.iter().any(|(speck, _)| speck.side < SIDE * 0.5));
        assert!(grown.iter().all(|(speck, next)| (next.side - (speck.side + SIDE / 4.).min(SIDE)).abs() < 1e-9));
        let twinkled = pairs(1.);
        assert!(twinkled.len() > 100 && twinkled.iter().all(|(speck, next)| (speck.alpha - next.alpha).abs() < 1e-9));
        assert!(pairs(0.5).iter().any(|(speck, next)| (speck.alpha - next.alpha).abs() > 0.4));
    }
}
