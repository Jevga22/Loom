use crate::number::{max, min};
use crate::{CurveKind, Phase, Preset, Rect, slide_curve};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageMetrics {
    pub keep_left: f64,
    pub keep_in: bool,
    pub inset_left: f64,
    pub full_slide: bool,
    pub opaque: bool,
}
impl Default for PageMetrics {
    fn default() -> Self {
        Self { keep_left: 0., keep_in: false, inset_left: 0., full_slide: false, opaque: true }
    }
}
impl PageMetrics {
    pub fn kept_left(self, width: f64) -> f64 {
        if self.keep_left == width { 0. } else { self.keep_left }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct StageGeometry {
    pub width: f64,
    pub exit_x: f64,
    pub leading: f64,
    pub trailing: f64,
    pub depth: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransitionPlan {
    pub incoming_from: f64,
    pub incoming_to: f64,
    pub outgoing_from: f64,
    pub outgoing_to: f64,
}
impl StageGeometry {
    pub fn new(width: f64) -> Self {
        Self { width, exit_x: width, leading: 0., trailing: 0., depth: 3. }
    }
    pub fn slot_width(self) -> f64 {
        self.width - self.leading - self.trailing
    }
    pub fn scaled(self, base: f64) -> f64 {
        base * (1. + max(0., self.leading) / max(1., self.width))
    }
    pub fn page_x(self, x: f64, width: f64, rtl: bool) -> f64 {
        if rtl { self.width - x - width } else { x }
    }
    pub fn retreat(self, full: bool, shift: Option<f64>) -> f64 {
        let w = self.slot_width();
        if full {
            -w
        } else if let Some(v) = shift {
            -min(w, v)
        } else {
            0. - (w / self.depth).round()
        }
    }
    pub fn transition(
        self,
        push: bool,
        incoming: PageMetrics,
        outgoing: PageMetrics,
        from: f64,
        interactive: Option<f64>,
        shift: Option<f64>,
    ) -> TransitionPlan {
        let reserve = incoming.kept_left(self.width);
        let pinned = outgoing.kept_left(self.width) > 0.;
        let back = self.retreat(if push { incoming } else { outgoing }.full_slide, shift);
        TransitionPlan {
            incoming_from: interactive.unwrap_or(if push {
                self.width
            } else if pinned {
                0.
            } else {
                back
            }),
            incoming_to: incoming.inset_left + if push { reserve } else { 0. },
            outgoing_from: from,
            outgoing_to: if !push {
                self.width
            } else if pinned {
                self.exit_x
            } else if reserve > 0. {
                0.
            } else {
                back
            },
        }
    }
    pub fn swipe(self, delta: f64, active: f64, previous: f64, full: bool) -> SwipeFrame {
        let d = max(0., delta);
        let progress = min(1., d / max(1., self.width));
        let active_x = min(active + d, self.width);
        SwipeFrame {
            active_x,
            previous_x: min(previous + d / if full { 1. } else { self.depth }, 0.),
            active_opacity: (1. - min(1., progress * if full { 1. } else { 2. })) as f32,
            travelled: active_x - active,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipeFrame {
    pub active_x: f64,
    pub previous_x: f64,
    pub active_opacity: f32,
    pub travelled: f64,
}
pub struct SwipeBackPlan {
    pub active_rest_x: f64,
    pub covers_previous: bool,
    stage: StageGeometry,
    previous_start: f64,
    previous_inset: f64,
    full: bool,
}
impl SwipeBackPlan {
    pub fn new(stage: StageGeometry, active: PageMetrics, previous: PageMetrics, shift: Option<f64>) -> Self {
        let kept = active.kept_left(stage.width);
        Self {
            stage,
            active_rest_x: kept + active.inset_left,
            covers_previous: kept == 0.,
            previous_start: if kept > 0. { 0. } else { stage.retreat(active.full_slide, shift) },
            previous_inset: previous.inset_left,
            full: active.full_slide,
        }
    }
    pub fn previous_rest_x(&self) -> f64 {
        self.previous_start + self.previous_inset
    }
    pub fn frame(&self, delta: f64) -> SwipeFrame {
        let mut f = self.stage.swipe(delta, self.active_rest_x, self.previous_start, self.full);
        f.previous_x += self.previous_inset;
        f
    }
    pub fn removes_previous(&self, completed: bool, hidden: bool) -> bool {
        completed && self.covers_previous && hidden
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Incoming,
    Outgoing,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Staging {
    pub incoming_backdrop: Option<f32>,
    pub outgoing_backdrop: Option<f32>,
    pub fade: (Page, f32, f64),
}
impl Staging {
    pub fn new(push: bool, interactive: bool, duration: f64) -> Self {
        Self {
            incoming_backdrop: (!interactive).then_some(if push { 0. } else { 1. }),
            outgoing_backdrop: (!interactive).then_some(1.),
            fade: if push { (Page::Incoming, 1., duration / 3.) } else { (Page::Outgoing, 0., duration / 3.) },
        }
    }
    pub fn parks_before_attach(self, attached: bool) -> bool {
        self.fade.0 == Page::Incoming && !attached
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Keep,
    Place,
    Animate,
}
pub fn frame_step(current: Rect, target: Rect, animated: bool, layer: bool) -> Step {
    if current == target {
        Step::Keep
    } else if animated && layer {
        Step::Animate
    } else {
        Step::Place
    }
}
pub fn frame_change(y: f64, shown: Rect, placed_y: f64, placed: Rect) -> (Option<f64>, Option<Rect>) {
    ((y != placed_y).then_some(y), (shown.size != placed.size).then_some(shown))
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StageChange {
    Run(f64, f64, f64),
    Stop,
    Keep,
}
pub fn change(
    model: f64,
    target: f64,
    running: bool,
    shown: impl FnOnce() -> Option<f64>,
    duration: f64,
    animated: bool,
) -> StageChange {
    let from = if running { shown().unwrap_or(model) } else { model };
    let timed = animated && duration.is_finite() && duration > 0.;
    if timed && from.is_finite() && target.is_finite() && from != target {
        StageChange::Run(from, target, duration)
    } else if running && (!timed || target != model) {
        StageChange::Stop
    } else {
        StageChange::Keep
    }
}
#[derive(Default)]
pub struct HeaderRows {
    reserved: f64,
    bottom: f64,
}
impl HeaderRows {
    pub fn overflow(&self) -> f64 {
        max(0., self.bottom - self.reserved)
    }
    pub fn add(&mut self, height: f64, real: f64) -> f64 {
        let top = max(self.reserved, self.bottom);
        self.bottom = top + real;
        self.reserved += height;
        top
    }
    pub fn dismissal(top: f64, height: f64) -> Option<f64> {
        let travel = height + top;
        (travel != 0.).then_some(travel)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Direction {
    Back,
    Forward,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SwipePhase {
    Began,
    Changed,
    Committed,
    Cancelled,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scroll {
    pub phase: Phase,
    pub x: f64,
    pub y: f64,
    pub time: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipeTracker {
    pub direction: Direction,
    pub distance: f64,
    pub phase: SwipePhase,
    pub velocity: f64,
    last_time: f64,
}
impl SwipeTracker {
    pub const COMMIT_FRACTION: f64 = 0.25;
    pub const FLING_WINDOW: f64 = 0.08;
    pub const FLING_MINIMUM_DISTANCE: f64 = 36.;
    pub const FLING_MINIMUM_VELOCITY: f64 = 600.;
    pub const FLING_PROJECTION: f64 = 0.1;
    pub fn finger_delta(x: f64, inverted: bool, rtl: bool) -> f64 {
        if inverted == rtl { -x } else { x }
    }
    pub fn is_consumed<T>(ancestors: impl IntoIterator<Item = T>, consumes: impl FnMut(T) -> bool) -> bool {
        ancestors.into_iter().any(consumes)
    }
    pub fn begins(x: f64, y: f64) -> bool {
        y == 0. && x != 0.
    }
    pub fn begin(event: Scroll, inverted: bool, rtl: bool) -> Option<Self> {
        (event.phase == Phase::BEGAN && Self::begins(event.x, event.y))
            .then(|| Self::new(Self::finger_delta(event.x, inverted, rtl), event.time))
    }
    pub fn new(delta: f64, time: f64) -> Self {
        Self {
            direction: if delta > 0. { Direction::Back } else { Direction::Forward },
            distance: 0.,
            phase: SwipePhase::Began,
            velocity: 0.,
            last_time: time,
        }
    }
    pub fn advanced(
        mut self,
        event: Option<Scroll>,
        inverted: bool,
        rtl: bool,
        width: f64,
        flings: bool,
    ) -> Option<Self> {
        let Some(e) = event else { return Some(self.aborted()) };
        match e.phase {
            Phase::ENDED | Phase::CANCELLED => Some(self.ending(width, e.time, e.phase == Phase::CANCELLED, flings)),
            Phase::CHANGED => {
                self.track(Self::finger_delta(e.x, inverted, rtl), e.time);
                Some(self)
            }
            _ => None,
        }
    }
    pub fn moved(self) -> bool {
        self.phase != SwipePhase::Began
    }
    fn active(self) -> bool {
        matches!(self.phase, SwipePhase::Began | SwipePhase::Changed)
    }
    fn signed(self, d: f64) -> f64 {
        if self.direction == Direction::Back { d } else { -d }
    }
    pub fn track(&mut self, delta: f64, time: f64) {
        if !self.active() {
            return;
        }
        if self.moved() {
            self.distance += self.signed(delta)
        } else {
            self.phase = SwipePhase::Changed;
            self.distance = 0.
        }
        if time > self.last_time {
            let dt = time - self.last_time;
            let sample = delta / max(1. / 120., dt);
            self.velocity = if dt < 0.1 { (self.velocity + sample) / 2. } else { 0. }
        }
        self.last_time = time;
    }
    pub fn settle(&mut self, available: f64) {
        if self.active() {
            self.distance = available
        }
    }
    pub fn aborted(self) -> Self {
        Self { phase: SwipePhase::Cancelled, ..self }
    }
    pub fn ending(mut self, width: f64, time: f64, cancelled: bool, flings: bool) -> Self {
        if self.active() {
            self.phase = if self.should_commit(width, time, cancelled, flings) {
                SwipePhase::Committed
            } else {
                SwipePhase::Cancelled
            }
        }
        self
    }
    pub fn should_commit(self, width: f64, time: f64, cancelled: bool, flings: bool) -> bool {
        if !width.is_finite() || width <= 0. || !self.distance.is_finite() {
            return false;
        }
        let threshold = width * Self::COMMIT_FRACTION;
        if !flings {
            return self.distance.abs() > threshold;
        }
        if cancelled || self.distance <= 0. {
            return false;
        }
        let speed = self.signed(self.velocity);
        self.distance > threshold
            || (time - self.last_time < Self::FLING_WINDOW
                && self.distance >= Self::FLING_MINIMUM_DISTANCE
                && speed > Self::FLING_MINIMUM_VELOCITY
                && self.distance + speed * Self::FLING_PROJECTION > threshold)
    }
}
pub fn timing(name: &str) -> Option<CurveKind> {
    Some(match name {
        "spring" => slide_curve(0.5).kind,
        "easeInEaseOut" => CurveKind::Preset(Preset::EaseInOut),
        _ => CurveKind::Preset(Preset::named(name)?),
    })
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectionMotion {
    pub duration: f64,
    pub timing: CurveKind,
    pub shift: Option<f64>,
}
impl SectionMotion {
    pub fn new(duration: f64, timing: CurveKind, shift: Option<f64>) -> Self {
        Self { duration: max(0., duration), timing, shift: shift.map(|x| max(0., x)) }
    }
    pub fn header() -> Self {
        Self::new(0.2, CurveKind::Preset(Preset::EaseOut), None)
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DisplayTurn {
    pub number: u64,
    pub locked: bool,
}

#[repr(C)]
#[derive(Default)]
pub struct TurnStatus {
    pub current: bool,
    pub left: bool,
    pub locked_after_arrival: bool,
}

impl DisplayTurn {
    pub fn begin(number: u64) -> Self {
        Self { number: number.wrapping_add(1), locked: true }
    }
    pub fn status(self, turn: u64, showing: bool, previous: bool) -> TurnStatus {
        TurnStatus {
            current: self.number == turn && showing,
            left: !previous,
            locked_after_arrival: self.locked && self.number != turn,
        }
    }
}

pub fn insertion(index: isize, count: usize) -> usize {
    (index.max(0) as usize).min(count)
}

pub fn truncation(count: usize, keep: usize) -> usize {
    count.saturating_sub(keep)
}

pub fn can_pop(count: usize) -> bool {
    count > 1
}

#[derive(Clone, Copy)]
pub struct Turn<T> {
    number: u64,
    pub screen: T,
    pub previous: T,
}
pub struct ScreenNavigation<T> {
    screens: Vec<T>,
    pub displayed: T,
    pub locked: bool,
    number: u64,
}
impl<T: Eq + Copy> ScreenNavigation<T> {
    pub fn new(root: T) -> Self {
        Self { screens: vec![root], displayed: root, locked: false, number: 0 }
    }
    pub fn screens(&self) -> &[T] {
        &self.screens
    }
    pub fn previous(&self) -> Option<T> {
        self.screens.iter().rev().nth(1).copied()
    }
    pub fn begin(&mut self, screen: T) -> Turn<T> {
        let turn = DisplayTurn::begin(self.number);
        self.number = turn.number;
        self.locked = turn.locked;
        Turn { number: self.number, screen, previous: self.displayed }
    }
    fn status(&self, t: Turn<T>) -> TurnStatus {
        DisplayTurn { number: self.number, locked: self.locked }
            .status(t.number, self.displayed == t.screen, self.displayed == t.previous)
    }
    pub fn show(&mut self, t: Turn<T>) {
        self.displayed = t.screen
    }
    pub fn has_left(&self, t: Turn<T>) -> bool {
        self.status(t).left
    }
    pub fn is_current(&self, t: Turn<T>) -> bool {
        self.status(t).current
    }
    pub fn unlock(&mut self, t: Turn<T>) {
        self.locked = self.status(t).locked_after_arrival
    }
    pub fn insert(&mut self, screen: T, index: isize) {
        self.remove(screen);
        self.screens.insert(insertion(index, self.screens.len()), screen)
    }
    pub fn remove(&mut self, screen: T) -> bool {
        if let Some(i) = self.screens.iter().position(|v| *v == screen) {
            self.screens.remove(i);
            true
        } else {
            false
        }
    }
    pub fn truncate(&mut self, count: usize) -> Vec<T> {
        if truncation(self.screens.len(), count) == 0 { Vec::new() } else { self.screens.split_off(count) }
    }
    pub fn pop(&mut self) -> Option<T> {
        if can_pop(self.screens.len()) { self.screens.pop() } else { None }
    }
    pub fn replace(&mut self, screen: T, root: T) -> Vec<T> {
        let removed = self.screens.iter().copied().filter(|&v| v != root && v != screen).collect();
        self.screens.clear();
        self.screens.push(root);
        if root != screen {
            self.screens.push(screen)
        }
        removed
    }
}
#[derive(Default)]
#[repr(C)]
pub struct SectionSelection {
    pub select: usize,
    pub insert: usize,
    pub remove: usize,
}

impl SectionSelection {
    pub fn at(count: usize, selected: usize, i: usize) -> Self {
        Self {
            select: if i < count { i } else { selected },
            insert: selected.saturating_add(usize::from(count > 0 && i <= selected)),
            remove: (selected - usize::from(i < selected)).min(count.saturating_sub(2)),
        }
    }
}

#[derive(Default)]
pub struct SectionStack<T> {
    items: Vec<T>,
    selected: usize,
}
impl<T: Eq + Copy> SectionStack<T> {
    pub fn items(&self) -> &[T] {
        &self.items
    }
    pub fn selected(&self) -> usize {
        self.selected
    }
    pub fn select(&mut self, i: usize) {
        self.selected = SectionSelection::at(self.items.len(), self.selected, i).select
    }
    pub fn insert(&mut self, item: T, i: usize) {
        if i > self.items.len() {
            return;
        }
        self.selected = SectionSelection::at(self.items.len(), self.selected, i).insert;
        self.items.insert(i, item)
    }
    pub fn remove(&mut self, i: usize) -> Option<T> {
        if i >= self.items.len() {
            return None;
        }
        self.selected = SectionSelection::at(self.items.len(), self.selected, i).remove;
        Some(self.items.remove(i))
    }
    pub fn replace(&mut self, i: usize, item: T) {
        if let Some(v) = self.items.get_mut(i) {
            *v = item
        }
    }
    pub fn move_item(&mut self, from: usize, to: usize) {
        if from >= self.items.len() || to >= self.items.len() {
            return;
        }
        let selected = self.items[self.selected];
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.selected = self.items.iter().position(|&v| v == selected).unwrap_or(0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fade {
    Ignore,
    Set { opacity: f32, stop: bool },
    Animate { from: f64, to: f64, duration: f64 },
}
pub fn fade(
    model: f32,
    value: f32,
    layer: bool,
    running: bool,
    shown: impl FnOnce() -> Option<f64>,
    duration: f64,
    animated: bool,
) -> Fade {
    if !value.is_finite() || !layer {
        return Fade::Ignore;
    }
    let opacity = value.clamp(0., 1.);
    match change(model as f64, opacity as f64, running, shown, duration, animated) {
        StageChange::Run(from, to, duration) => Fade::Animate { from, to, duration },
        StageChange::Stop => Fade::Set { opacity, stop: true },
        StageChange::Keep if !animated || model != opacity => Fade::Set { opacity, stop: false },
        StageChange::Keep => Fade::Ignore,
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slide {
    pub target: f64,
    pub offset: Option<f64>,
    pub stop: bool,
}
pub fn slide(
    model: f64,
    target: f64,
    layer: bool,
    running: bool,
    shown: impl FnOnce() -> Option<f64>,
    duration: f64,
    animated: bool,
) -> Option<Slide> {
    if !target.is_finite() {
        return None;
    }
    let step = if layer { change(model, target, running, shown, duration, animated) } else { StageChange::Keep };
    let offset = if let StageChange::Run(from, to, _) = step { Some(from - to) } else { None };
    Some(Slide { target, offset, stop: step == StageChange::Stop })
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Departure {
    Remove { stop: bool },
    Slide { travel: f64, turn: u64 },
}
#[derive(Default)]
pub struct HeaderDepartures {
    leaving: std::collections::HashMap<u64, u64>,
    number: u64,
}
impl HeaderDepartures {
    pub fn keep(&mut self, id: u64) -> bool {
        self.leaving.remove(&id).is_some()
    }
    pub fn dismiss(&mut self, id: u64, top: f64, height: f64, animated: bool, duration: f64, layer: bool) -> Departure {
        if let Some(travel) = HeaderRows::dismissal(top, height).filter(|_| animated && duration > 0. && layer) {
            self.number = self.number.wrapping_add(1);
            self.leaving.insert(id, self.number);
            Departure::Slide { travel, turn: self.number }
        } else {
            Departure::Remove { stop: self.keep(id) }
        }
    }
    pub fn completed(&mut self, id: u64, turn: u64) -> bool {
        self.leaving.get(&id) == Some(&turn) && self.keep(id)
    }
}
pub fn page_motion(stage: StageGeometry, base: f64, section: Option<SectionMotion>) -> (f64, Option<CurveKind>) {
    section.map_or_else(|| (stage.scaled(base), None), |s| (s.duration, Some(s.timing)))
}
pub fn animation(duration: f64, curve: Option<CurveKind>, timing: Option<CurveKind>) -> crate::Curve {
    crate::Curve::new(timing.or(curve).unwrap_or_else(|| slide_curve(duration).kind), duration, 0.)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavigationMetrics {
    pub depth: f64,
    pub shadow_opacity: f64,
    pub shadow_radius: f64,
}
impl NavigationMetrics {
    pub fn tokens(depth: Option<i64>, opacity: Option<i64>, radius: Option<i64>) -> Self {
        Self {
            depth: depth.unwrap_or(3) as f64,
            shadow_opacity: opacity.unwrap_or(26) as f64 / 100.,
            shadow_radius: radius.unwrap_or(20) as f64,
        }
    }
    pub fn stage(self, width: f64) -> StageGeometry {
        StageGeometry { depth: self.depth, ..StageGeometry::new(width) }
    }
}
impl Default for NavigationMetrics {
    fn default() -> Self {
        Self::tokens(None, None, None)
    }
}
impl<T: Eq + Copy> ScreenNavigation<T> {
    pub fn push_all(&mut self, pages: &[T]) -> Option<T> {
        for &page in pages {
            self.insert(page, isize::MAX)
        }
        pages.last().copied()
    }
}
