use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Placement {
    Detached,
    Parked,
    Page,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sections {
    count: isize,
    selected: isize,
    order: Vec<isize>,
    offset: f64,
    generation: isize,
    parked: Option<isize>,
    stamps: BTreeMap<isize, u64>,
}

impl Sections {
    pub fn new(count: isize, selected: isize) -> Self {
        let count = page_count(count);
        Self {
            count,
            selected: selected.clamp(0, count - 1),
            order: Vec::new(),
            offset: 0.,
            generation: 0,
            parked: None,
            stamps: BTreeMap::new(),
        }
    }

    pub fn count(&self) -> isize {
        self.count
    }

    pub fn selected(&self) -> isize {
        self.selected
    }

    pub fn generation(&self) -> isize {
        self.generation
    }

    pub fn offset(&self) -> f64 {
        self.offset
    }

    pub fn contains(&self, index: isize) -> bool {
        (0..self.count).contains(&index)
    }

    pub fn attached(&self) -> &[isize] {
        &self.order
    }

    pub fn indices(&self, distance: usize) -> impl Iterator<Item = isize> + '_ {
        self.order.iter().copied().filter(move |i| i.abs_diff(self.selected) >= distance)
    }

    pub fn placement(&self, index: isize) -> Placement {
        if !self.order.contains(&index) {
            Placement::Detached
        } else if self.parked == Some(index) {
            Placement::Parked
        } else {
            Placement::Page
        }
    }

    pub fn x(&self, index: isize, width: f64, rtl: bool) -> f64 {
        let delta = index.saturating_sub(self.selected).clamp(-1, 1);
        let x = delta as f64 * width + self.offset;
        if rtl { -x } else { x }
    }

    pub fn position(&self, width: f64) -> f64 {
        let page = self.selected as f64;
        if width > 0. { page - self.offset / width } else { page }
    }

    pub fn neighbor(&self, delta: f64) -> Option<isize> {
        let index = self.selected.checked_add(if delta > 0. { -1 } else { 1 })?;
        self.contains(index).then_some(index)
    }

    pub fn target(&self, width: f64, velocity: f64) -> isize {
        super::target(self.selected as i64, self.offset, width, velocity) as isize
    }

    pub fn slot(&self, index: isize) -> String {
        let stamp = self.stamps.get(&index).copied().unwrap_or_default();
        format!("page:{index}:{stamp}")
    }

    pub fn index_of_slot(&self, name: &str) -> Option<isize> {
        let (index, _) = name.strip_prefix("page:")?.split_once(':')?;
        let index = index.parse().ok()?;
        (self.order.contains(&index) && self.slot(index) == name).then_some(index)
    }

    pub fn replace_content(&mut self, index: isize) {
        if self.contains(index) {
            let stamp = self.stamps.entry(index).or_default();
            *stamp = stamp.wrapping_add(1);
        }
    }

    pub fn attach(&mut self, index: isize, parked: bool) {
        if parked {
            self.parked = Some(index);
        }
        if index != self.selected
            && let Some(at) = self.order.iter().position(|&i| i == self.selected)
        {
            self.order.insert(at, index);
        } else {
            self.order.push(index);
        }
    }

    pub fn detach(&mut self, index: isize) {
        self.order.retain(|&i| i != index);
        if self.parked == Some(index) {
            self.parked = None;
        }
    }

    pub fn interrupt(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn begin_settle(&mut self) -> isize {
        self.interrupt();
        self.parked = None;
        self.generation
    }

    pub fn catch_settle(&mut self, shown: Option<f64>, rtl: bool) {
        self.begin_settle();
        if let Some(x) = shown {
            self.offset = if rtl { -x } else { x };
        }
    }

    pub fn select(&mut self, index: isize) -> bool {
        if index == self.selected {
            return false;
        }
        self.selected = index;
        true
    }

    pub fn center(&mut self) {
        self.offset = 0.;
    }

    pub fn restart(&mut self, count: isize, selected: isize) {
        *self = Self { generation: self.generation, ..Self::new(count, selected) };
    }

    pub fn track(&mut self, delta: f64, width: f64) -> Option<isize> {
        let selected = self.selected as i64;
        self.offset = super::offset(self.offset, delta, selected, self.count as i64, width);
        if let Some(i) = super::neighbor(selected, self.offset)
            && !self.order.contains(&(i as isize))
        {
            return Some(i as isize);
        }
        self.parked = None;
        None
    }
}

pub fn mounts(stack: &mut [usize]) {
    let mut above = usize::MAX;
    for (index, slot) in stack.iter_mut().enumerate().rev() {
        if *slot == 0 {
            *slot = above;
        } else {
            above = index;
            *slot = usize::MAX;
        }
    }
}

pub fn page_count(count: isize) -> isize {
    count.max(1)
}

pub fn content_alpha(parked: bool) -> f64 {
    if parked { 0. } else { 1. }
}

pub fn preserve_animation(detached: bool, running: bool) -> bool {
    !detached && running
}

pub fn accessibility_hit(window: bool, attached: isize) -> bool {
    window && attached > 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(count: isize, selected: isize) -> Sections {
        let mut pages = Sections::new(count, selected);
        pages.attach(pages.selected(), false);
        pages
    }

    #[test]
    fn selection_stays_inside_the_pages() {
        assert_eq!(Sections::new(3, 9).selected(), 2);
        assert_eq!(Sections::new(3, -1).selected(), 0);
        assert_eq!(Sections::new(0, 4).count(), 1);
    }

    #[test]
    fn distant_pages_wait_one_width_away() {
        let model = pages(5, 2);
        let positions = |rtl| [0, 1, 2, 3, 4].map(|i| model.x(i, 400., rtl));
        assert_eq!(positions(false), [-400., -400., 0., 400., 400.]);
        assert_eq!(positions(true), [400., 400., 0., -400., -400.]);
    }

    #[test]
    fn a_neighbor_is_parked_before_the_swipe_shows_it() {
        let mut model = pages(3, 1);
        assert_eq!(model.track(-30., 400.), Some(2));
        model.attach(2, true);
        assert_eq!(model.placement(2), Placement::Parked);
        assert_eq!(model.attached(), [2, 1]);
        assert_eq!(model.track(-60., 400.), None);
        assert_eq!(model.placement(2), Placement::Page);
        assert_eq!(model.x(1, 400., false), -90.);
        assert_eq!(model.x(2, 400., false), 310.);
        assert_eq!(model.x(2, 400., true), -310.);
        assert!((model.position(400.) - 1.225).abs() < 0.0001);
        assert_eq!(model.target(400., 0.), 1);
        assert_eq!(model.track(-150., 400.), None);
        assert_eq!(model.target(400., 0.), 2);
    }

    #[test]
    fn first_and_last_pages_have_nothing_beyond_them() {
        let mut first = pages(2, 0);
        assert_eq!(first.neighbor(5.), None);
        assert_eq!(first.neighbor(-5.), Some(1));
        assert_eq!(first.track(80., 400.), None);
        assert_eq!(first.x(0, 400., false), 0.);
        assert_eq!(pages(2, 1).neighbor(-5.), None);
    }

    #[test]
    fn settling_invalidates_the_old_generation_and_leaves_other_pages_to_detach() {
        let mut model = pages(4, 0);
        model.attach(1, true);
        let old = model.begin_settle();
        assert_eq!(model.placement(1), Placement::Page);
        assert!(model.select(1));
        assert!(!model.select(1));
        assert_eq!(model.indices(1).collect::<Vec<_>>(), [0]);
        assert_ne!(old, model.begin_settle());
        model.detach(0);
        assert_eq!(model.attached(), [1]);
        assert_eq!(model.placement(0), Placement::Detached);
    }

    #[test]
    fn catching_a_settle_keeps_the_page_where_it_is_shown() {
        let mut model = pages(5, 3);
        for i in [0, 2] {
            model.attach(i, false);
        }
        model.catch_settle(Some(120.), false);
        assert_eq!(model.x(3, 400., false), 120.);
        assert_eq!(model.indices(2).collect::<Vec<_>>(), [0]);
        model.catch_settle(Some(120.), true);
        assert_eq!(model.x(3, 400., true), 120.);
        model.catch_settle(None, false);
        assert_eq!(model.x(3, 400., false), -120.);
        model.center();
        assert_eq!(model.x(3, 400., false), 0.);
    }

    #[test]
    fn replaced_content_gets_its_own_slot() {
        let mut model = pages(2, 0);
        let old = model.slot(0);
        assert_eq!(model.index_of_slot(&old), Some(0));
        model.replace_content(0);
        assert_eq!(model.index_of_slot(&old), None);
        assert_eq!(model.index_of_slot(&model.slot(0)), Some(0));
        assert_eq!(model.index_of_slot(&model.slot(1)), None);
        assert_eq!(model.index_of_slot("page:00:1"), None);
    }

    #[test]
    fn restarting_forgets_the_pages_but_not_the_generation() {
        let mut model = pages(3, 2);
        model.interrupt();
        let generation = model.generation();
        model.restart(2, 7);
        assert_eq!(model.selected(), 1);
        assert!(model.attached().is_empty());
        assert_eq!(model.generation(), generation);
    }

    #[test]
    fn a_new_page_mounts_under_the_next_mounted_one() {
        let mut stack = [0, 0, 1, 0, 1, 0];
        mounts(&mut stack);
        let pairs: Vec<_> = stack.into_iter().enumerate().filter(|&(_, above)| above != usize::MAX).collect();
        assert_eq!(pairs, [(0, 2), (1, 2), (3, 4)]);
    }

    #[test]
    fn wheel_tracking_settle_and_rtl_edges() {
        let mut model = pages(3, 1);
        assert_eq!(model.position(0.), 1.);
        assert_eq!(model.neighbor(1.), Some(0));
        assert_eq!(model.neighbor(-1.), Some(2));
        assert_eq!(model.track(-40., 200.), Some(2));
        model.attach(2, true);
        assert_eq!(model.placement(2), Placement::Parked);
        assert_eq!(model.track(-80., 200.), None);
        assert_eq!(model.placement(2), Placement::Page);
        assert_eq!(model.target(200., 0.), 2);
        assert_eq!(model.target(200., 400.), 1);
        model.catch_settle(Some(30.), true);
        assert_eq!(model.offset(), -30.);
        assert_eq!(model.x(1, 200., true), 30.);
        let generation = model.begin_settle();
        model.restart(2, 5);
        assert_eq!(model.generation(), generation);
        assert_eq!(model.selected(), 1);
    }

    #[test]
    fn page_count_and_visibility() {
        assert_eq!(page_count(0), 1);
        assert_eq!(page_count(4), 4);
        assert_eq!(content_alpha(true), 0.);
        assert_eq!(content_alpha(false), 1.);
        assert!(preserve_animation(false, true));
        assert!(!preserve_animation(true, true));
        assert!(accessibility_hit(true, 2));
        assert!(!accessibility_hit(false, 2));
        assert!(!accessibility_hit(true, 1));
    }
}
