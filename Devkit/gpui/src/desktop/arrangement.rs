use safer_ffi::prelude::*;
use std::array::from_fn;

const DPI: f64 = 96.;
const OVERLAP: f64 = 0.01;
const RATE: u32 = 60;
const MOST_RATE: u32 = 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub start: [i32; 2],
    pub end: [i32; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Monitor {
    pub id: u64,
    pub path: String,
    pub device: Option<usize>,
    pub bounds: Rect,
    pub work: Rect,
    pub dpi: u32,
    pub refresh: u32,
    pub primary: bool,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomScreen {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub work_x: f64,
    pub work_y: f64,
    pub work_width: f64,
    pub work_height: f64,
    pub scale: f64,
    pub id: u32,
    pub rate: u32,
    pub active: bool,
}

pub struct Arrangement {
    monitors: Vec<Monitor>,
    corners: Vec<[f64; 2]>,
    screens: Vec<LoomScreen>,
}

fn pixels(from: i32, to: i32) -> f64 {
    f64::from(to) - f64::from(from)
}

impl Rect {
    fn shared(self, other: Self) -> Self {
        Self { start: from_fn(|axis| self.start[axis].max(other.start[axis])), end: from_fn(|axis| self.end[axis].min(other.end[axis])) }
    }

    pub fn sides(self) -> [f64; 2] {
        from_fn(|axis| pixels(self.start[axis], self.end[axis]).max(0.))
    }

    pub fn area(self) -> f64 {
        self.sides().into_iter().product()
    }

    fn has_origin(self) -> bool {
        (0..2).all(|axis| (self.start[axis]..self.end[axis]).contains(&0))
    }
}

impl Monitor {
    pub fn scale(&self) -> f64 {
        if self.dpi == 0 { 1. } else { f64::from(self.dpi) / DPI }
    }

    fn size(&self) -> [f64; 2] {
        self.bounds.sides().map(|side| side / self.scale())
    }

    fn step(&self, other: &Self) -> Option<([f64; 2], bool)> {
        let (here, there) = (self.bounds, other.bounds);
        (0..2).find_map(|axis| {
            let across = 1 - axis;
            let along = if here.end[axis] == there.start[axis] {
                self.size()[axis]
            } else if here.start[axis] == there.end[axis] {
                -other.size()[axis]
            } else {
                return None;
            };
            let shift = pixels(here.start[across], there.start[across]);
            let mut step = [along; 2];
            step[across] = shift / if shift < 0. { other.scale() } else { self.scale() };
            let shared = here.shared(there);
            let edge = pixels(shared.start[across], shared.end[across]);
            (edge >= 0.).then_some((step, edge > 0.))
        })
    }

    fn gap(&self, other: &Self) -> f64 {
        let (here, there) = (self.bounds, other.bounds);
        let [x, y] = from_fn(|axis| pixels(there.end[axis], here.start[axis]).max(pixels(here.end[axis], there.start[axis])).max(0.));
        x.hypot(y)
    }

    fn beyond_the_gap(&self, other: &Self) -> [f64; 2] {
        from_fn(|axis| {
            let [start, end] = [other.bounds.start, other.bounds.end].map(|side| pixels(self.bounds.start[axis], side[axis]) / self.scale());
            if end <= 0. { end - other.size()[axis] } else { start }
        })
    }
}

fn ordered(mut monitors: Vec<Monitor>) -> Vec<Monitor> {
    monitors.retain(|monitor| monitor.bounds.area() > 0.);
    monitors.sort_by(|a, b| (a.bounds.start, &a.path).cmp(&(b.bounds.start, &b.path)));
    let primary = monitors.iter().position(|monitor| monitor.primary).or_else(|| monitors.iter().position(|monitor| monitor.bounds.has_origin()));
    if let Some(primary) = primary {
        monitors[..=primary].rotate_right(1);
    }
    monitors
}

fn placed(monitors: &[Monitor]) -> Vec<[f64; 2]> {
    let mut corners = vec![None; monitors.len()];
    let mut reached = Vec::new();
    let mut next = (!monitors.is_empty()).then_some((0, [0.; 2]));
    while let Some((index, corner)) = next {
        corners[index] = Some(corner);
        reached.push((index, corner));
        let waiting = || (0..monitors.len()).filter(|index| corners[*index].is_none());
        let touching = |by_edge: bool| {
            reached.iter().find_map(|(from, corner)| {
                waiting().find_map(|index| {
                    let (step, is_edge) = monitors[*from].step(&monitors[index])?;
                    (is_edge == by_edge).then(|| (index, from_fn(|axis| corner[axis] + step[axis])))
                })
            })
        };
        let nearest = || {
            let gap = |index: &usize| monitors[0].gap(&monitors[*index]);
            let index = waiting().min_by(|a, b| gap(a).total_cmp(&gap(b)))?;
            Some((index, monitors[0].beyond_the_gap(&monitors[index])))
        };
        next = touching(true).or_else(|| touching(false)).or_else(nearest);
    }
    corners.into_iter().flatten().collect()
}

fn separated(monitors: &[Monitor], mut corners: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let mut is_moving = true;
    while is_moving {
        is_moving = false;
        for (first, a) in monitors.iter().enumerate() {
            for (second, b) in monitors.iter().enumerate() {
                let end = |monitor: &Monitor, corner: [f64; 2]| -> [f64; 2] { from_fn(|axis| corner[axis] + monitor.size()[axis]) };
                let (near, far) = (end(a, corners[first]), end(b, corners[second]));
                let depth: [f64; 2] = from_fn(|axis| near[axis] - corners[second][axis]);
                if (0..2).any(|axis| depth[axis].min(far[axis] - corners[first][axis]) <= OVERLAP) {
                    continue;
                }
                let follows = (0..2).filter(|axis| a.bounds.end[*axis] <= b.bounds.start[*axis]);
                if let Some(axis) = follows.min_by(|x, y| depth[*x].total_cmp(&depth[*y])) {
                    corners[second][axis] = near[axis];
                    is_moving = true;
                }
            }
        }
    }
    let main = corners.first().copied().unwrap_or_default();
    corners.into_iter().map(|corner| from_fn(|axis| corner[axis] - main[axis])).collect()
}

fn numbers(monitors: &[Monitor]) -> Vec<u32> {
    let mut order: Vec<_> = (0..monitors.len()).collect();
    order.sort_by_key(|index| &monitors[*index].path);
    let mut numbers = vec![None; monitors.len()];
    for index in order {
        let path = monitors[index].path.to_lowercase();
        let mut number = path.bytes().fold(2_166_136_261, |number: u32, byte| (number ^ u32::from(byte)).wrapping_mul(16_777_619));
        while numbers.contains(&Some(number)) {
            number = number.wrapping_add(1);
        }
        numbers[index] = Some(number);
    }
    numbers.into_iter().flatten().collect()
}

impl Arrangement {
    pub fn new(monitors: Vec<Monitor>) -> Self {
        let monitors = ordered(monitors);
        let corners = separated(&monitors, placed(&monitors));
        let mut arrangement = Self { monitors, corners, screens: Vec::new() };
        let numbered = arrangement.monitors.iter().zip(numbers(&arrangement.monitors)).enumerate();
        arrangement.screens = numbered.map(|(index, (monitor, id))| arrangement.screen(index, monitor, id)).collect();
        arrangement
    }

    fn screen(&self, index: usize, monitor: &Monitor, id: u32) -> LoomScreen {
        let work = Some(monitor.work.shared(monitor.bounds)).filter(|work| work.area() > 0.).unwrap_or(monitor.bounds);
        let [x, y, width, height] = self.frame(index, monitor.bounds);
        let [work_x, work_y, work_width, work_height] = self.frame(index, work);
        let rate = if monitor.refresh > 1 { monitor.refresh.min(MOST_RATE) } else { RATE };
        LoomScreen { x, y, width, height, work_x, work_y, work_width, work_height, scale: monitor.scale(), id, rate, active: false }
    }

    fn frame(&self, index: usize, rect: Rect) -> [f64; 4] {
        let (monitor, corner) = (&self.monitors[index], self.corners[index]);
        let [left, bottom] = [(0, rect.start[0]), (1, rect.end[1])].map(|(axis, side)| corner[axis] + pixels(monitor.bounds.start[axis], side) / monitor.scale());
        let [width, height] = rect.sides().map(|side| side / monitor.scale());
        [left, self.top() - bottom, width, height]
    }

    pub fn top(&self) -> f64 {
        self.monitors.first().map_or(0., |main| main.size()[1])
    }

    pub fn has_one_scale(&self) -> bool {
        self.monitors.windows(2).all(|pair| pair[0].scale() == pair[1].scale())
    }

    pub fn is_like(&self, other: &Self) -> bool {
        self.screens == other.screens
    }

    pub fn placed(&self) -> impl Iterator<Item = (&Monitor, &LoomScreen)> {
        self.monitors.iter().zip(&self.screens)
    }

    pub fn screens(&self, front: Option<u64>) -> Vec<LoomScreen> {
        let active = self.monitors.iter().position(|monitor| Some(monitor.id) == front).unwrap_or(0);
        self.screens.iter().enumerate().map(|(index, screen)| LoomScreen { active: index == active, ..*screen }).collect()
    }

    pub fn window(&self, window: Rect) -> Option<[f64; 4]> {
        let shared = self.monitors.iter().map(|monitor| monitor.bounds.shared(window).area()).enumerate().filter(|(_, area)| *area > 0.);
        let (index, _) = shared.reduce(|most, next| if next.1 > most.1 { next } else { most })?;
        Some(self.frame(index, window))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect([x, y, width, height]: [i32; 4]) -> Rect {
        Rect { start: [x, y], end: [x + width, y + height] }
    }

    fn side(path: &str, bounds: [i32; 4], dpi: u32) -> Monitor {
        Monitor { path: path.into(), bounds: rect(bounds), work: rect(bounds), dpi, ..Default::default() }
    }

    fn main(bounds: [i32; 4], dpi: u32) -> Monitor {
        Monitor { primary: true, ..side("main", bounds, dpi) }
    }

    fn taskbar(height: i32, mut monitor: Monitor) -> Monitor {
        monitor.work.end[1] -= height;
        monitor
    }

    fn frame(screen: &LoomScreen) -> [f64; 4] {
        [screen.x, screen.y, screen.width, screen.height]
    }

    fn work(screen: &LoomScreen) -> [f64; 4] {
        [screen.work_x, screen.work_y, screen.work_width, screen.work_height]
    }

    fn frames(monitors: &[Monitor]) -> Vec<[f64; 4]> {
        Arrangement::new(monitors.to_vec()).screens.iter().map(frame).collect()
    }

    fn ids(monitors: &[Monitor]) -> Vec<u32> {
        Arrangement::new(monitors.to_vec()).screens.iter().map(|screen| screen.id).collect()
    }

    #[test]
    fn a_screen_is_measured_in_logical_pixels_above_its_taskbar() {
        for (dpi, scale) in [(96, 1.), (144, 1.5), (192, 2.)] {
            let screens = Arrangement::new(vec![taskbar(72, main([0, 0, 3840, 2160], dpi))]).screens;
            assert_eq!(screens.len(), 1);
            assert_eq!(screens[0].scale, scale);
            assert_eq!(frame(&screens[0]), [0., 0., 3840. / scale, 2160. / scale]);
            assert_eq!(work(&screens[0]), [0., 72. / scale, 3840. / scale, 2088. / scale]);
        }
    }

    #[test]
    fn a_taskbar_on_another_screen_has_the_scale_of_that_screen() {
        let first = main([0, 0, 1920, 1080], 96);
        for (dpi, height, expected) in [(144, 0, [-2560., -360., 2560., 1440.]), (144, 72, [-2560., -312., 2560., 1392.]), (192, 72, [-1920., 36., 1920., 1044.])] {
            let left = taskbar(height, side("left", [-3840, 0, 3840, 2160], dpi));
            assert_eq!(work(&Arrangement::new(vec![left, first.clone()]).screens[1]), expected);
        }
    }

    #[test]
    fn screens_of_different_scales_keep_touching() {
        let right = side("right", [1920, 0, 3840, 2160], 192);
        let left = side("left", [-2560, 0, 2560, 1440], 144);
        let expected = [[0., 0., 1920., 1080.], [-2560. / 1.5, 120., 2560. / 1.5, 960.], [1920., 0., 1920., 1080.]];
        assert_eq!(frames(&[right, left, main([0, 0, 1920, 1080], 96)]), expected);
    }

    #[test]
    fn a_screen_that_starts_first_measures_the_shift_with_its_own_scale() {
        let above = side("above", [-640, -2160, 3840, 2160], 192);
        assert_eq!(frames(&[main([0, 0, 1920, 1080], 96), above])[1], [-320., 1080., 1920., 1080.]);
        let left = side("left", [-1920, 540, 1920, 1080], 96);
        assert_eq!(frames(&[main([0, 0, 3840, 2160], 192), left])[1], [-1920., -270., 1920., 1080.]);
    }

    #[test]
    fn a_row_of_screens_is_placed_from_neighbor_to_neighbor() {
        let row = [main([0, 0, 3840, 2160], 192), side("middle", [3840, 0, 1920, 1080], 96), side("far", [5760, 0, 2880, 1620], 144)];
        assert_eq!(frames(&row), [0., 1920., 3840.].map(|x| [x, 0., 1920., 1080.]));
    }

    #[test]
    fn neighbors_behind_a_gap_keep_their_shared_edge() {
        let far = side("far", [5920, 0, 2880, 1620], 144);
        let arrangement = Arrangement::new(vec![far.clone(), main([0, 0, 3840, 2160], 192), side("middle", [4000, 0, 1920, 1080], 96)]);
        assert_eq!(arrangement.screens.iter().map(|screen| screen.x).collect::<Vec<_>>(), [0., 2000., 3920.]);
        assert_eq!(arrangement.window(far.bounds), Some([3920., 0., 1920., 1080.]));
    }

    #[test]
    fn gaps_to_the_left_and_above_stay_outside_the_primary_screen() {
        let left = side("left", [-2080, 0, 1920, 1080], 96);
        let far = side("far", [-4960, 0, 2880, 1620], 144);
        let above = side("above", [0, -1240, 1920, 1080], 96);
        let arrangement = Arrangement::new(vec![far.clone(), left.clone(), main([0, 0, 3840, 2160], 192), above.clone()]);
        assert_eq!(arrangement.window(left.bounds), Some([-2000., 0., 1920., 1080.]));
        assert_eq!(arrangement.window(far.bounds), Some([-3920., 0., 1920., 1080.]));
        assert_eq!(arrangement.window(above.bounds), Some([0., 1160., 1920., 1080.]));
    }

    #[test]
    fn screens_stacked_beside_a_scaled_primary_do_not_overlap() {
        let upper = side("upper", [3840, 0, 1920, 1080], 96);
        let lower = side("lower", [3840, 1080, 1920, 1080], 96);
        let stacked = frames(&[lower, main([0, 0, 3840, 2160], 192), upper]);
        assert_eq!(stacked[1..], [[1920., 0., 1920., 1080.], [1920., -1080., 1920., 1080.]]);
    }

    #[test]
    fn screens_side_by_side_below_a_scaled_primary_do_not_overlap() {
        let left = side("left", [0, 2160, 1920, 1080], 96);
        let right = side("right", [1920, 2160, 1920, 1080], 96);
        let row = frames(&[main([0, 0, 3840, 2160], 192), left, right]);
        assert_eq!(row[1..], [[0., -1080., 1920., 1080.], [1920., -1080., 1920., 1080.]]);
    }

    #[test]
    fn rounding_does_not_move_a_touching_screen_away() {
        let left = side("left", [-3840, -360, 3840, 2160], 144);
        let lower = side("lower", [-2560, 1800, 2560, 1600], 144);
        let found = frames(&[main([0, 0, 2560, 1440], 96), left, lower]);
        let expected = [-2560. / 1.5, 240. - 1600. / 1.5, 2560. / 1.5, 1600. / 1.5];
        assert_eq!(found[1], [-2560., 240., 2560., 1440.]);
        assert!(found[2].iter().zip(expected).all(|(found, expected)| (found - expected).abs() < 0.001), "{found:?}");
    }

    #[test]
    fn a_shared_edge_counts_before_a_corner_of_the_primary_screen() {
        let right = side("right", [3840, 0, 1920, 2160], 96);
        let below = side("below", [3840, 2160, 1920, 1080], 96);
        let found = frames(&[below, main([0, 0, 3840, 2160], 192), right]);
        assert_eq!(found[1..], [[1920., -1080., 1920., 2160.], [1920., -2160., 1920., 1080.]]);
        let right = side("right", [1920, 0, 1920, 1080], 192);
        let below = side("below", [1920, 1080, 1920, 1080], 96);
        assert_eq!(frames(&[main([0, 0, 1920, 1080], 96), right, below])[2], [1920., -540., 1920., 1080.]);
    }

    #[test]
    fn a_screen_leaves_another_by_the_shortest_way() {
        let below = side("below", [0, 1440, 3840, 2160], 96);
        let far = side("far", [4000, 3700, 1920, 1080], 96);
        let found = frames(&[main([0, 0, 2560, 1440], 192), below, far]);
        assert_eq!(found[1..], [[0., -2160., 3840., 2160.], [2000., -3240., 1920., 1080.]]);
    }

    #[test]
    fn a_screen_that_shares_only_a_corner_still_touches() {
        let above = side("above", [-1920, -1080, 1920, 1080], 96);
        assert_eq!(frames(&[main([0, 0, 3840, 2160], 192), above])[1], [-1920., 1080., 1920., 1080.]);
        let right = side("right", [3840, 0, 1920, 1080], 96);
        let far = side("far", [5760, 1080, 1920, 1080], 96);
        assert_eq!(frames(&[main([0, 0, 3840, 2160], 192), right, far])[2], [3840., -1080., 1920., 1080.]);
    }

    #[test]
    fn the_primary_screen_comes_first_in_any_order() {
        let [left, right] = [("left", -1920), ("right", 1920)].map(|(path, x)| side(path, [x, 0, 1920, 1080], 96));
        let mut monitors = [left.clone(), main([0, 0, 1920, 1080], 96), right];
        let expected = Arrangement::new(monitors.to_vec());
        assert_eq!(expected.screens.iter().map(|screen| screen.x).collect::<Vec<_>>(), [0., -1920., 1920.]);
        monitors.reverse();
        assert!(Arrangement::new(monitors.to_vec()).is_like(&expected));
        let unmarked = side("unmarked", [0, 0, 1920, 1080], 96);
        for second in [left, main([1920, 0, 1920, 1080], 96)] {
            assert_eq!(frames(&[unmarked.clone(), second]).iter().map(|frame| frame[0]).collect::<Vec<_>>(), [0., -1920.]);
        }
    }

    #[test]
    fn a_window_belongs_to_the_screen_with_most_of_its_pixels() {
        let arrangement = Arrangement::new(vec![main([0, 0, 1920, 1080], 96), side("right", [1920, 0, 3840, 2160], 192)]);
        assert_eq!(arrangement.window(rect([1520, 100, 1000, 600])), Some([1720., 730., 500., 300.]));
        assert_eq!(arrangement.window(rect([1320, 100, 1000, 600])), Some([1320., 380., 1000., 600.]));
        assert_eq!(arrangement.window(rect([1420, 0, 1000, 100])), Some([1420., 980., 1000., 100.]));
        for unseen in [[9000, 0, 100, 100], [-32000, -32000, 160, 28], [100, 100, 0, 200]] {
            assert_eq!(arrangement.window(rect(unseen)), None);
        }
    }

    #[test]
    fn a_window_follows_the_scale_of_its_screen() {
        let window = rect([100, 50, 800, 600]);
        let on = |dpi| Arrangement::new(vec![main([0, 0, 1920, 1080], dpi)]).window(window);
        assert_eq!((on(96), on(192)), (Some([100., 430., 800., 600.]), Some([50., 215., 400., 300.])));
    }

    #[test]
    fn a_screen_keeps_its_number_when_it_is_plugged_in_again() {
        let (first, second) = (main([0, 0, 1920, 1080], 96), side("side", [1920, 0, 1920, 1080], 96));
        let both = ids(&[first.clone(), second.clone()]);
        assert_ne!(both[0], both[1]);
        assert_eq!(ids(std::slice::from_ref(&first)), both[..1]);
        assert_eq!(ids(&[second, first.clone()]), both);
        assert_eq!(ids(&[first.clone(), side("SIDE", [-1920, 0, 1920, 1080], 96)]), both);
        let twins = ids(&[first, side("main", [1920, 0, 1920, 1080], 96)]);
        assert_eq!(twins, [both[0], both[0] + 1]);
        assert_eq!(ids(&[side("a", [0, 0, 1920, 1080], 96)]), [0xe40c_292c]);
    }

    #[test]
    fn missing_values_have_defaults() {
        for (refresh, rate) in [(0, 60), (1, 60), (59, 59), (144, 144), (240, 240), (5000, 1000)] {
            let monitor = Monitor { refresh, work: Rect::default(), ..main([0, 0, 1920, 1080], 0) };
            let screens = Arrangement::new(vec![monitor]).screens;
            assert_eq!((screens[0].rate, screens[0].scale), (rate, 1.));
            assert_eq!((frame(&screens[0]), work(&screens[0])), ([0., 0., 1920., 1080.], [0., 0., 1920., 1080.]));
        }
        assert!(frames(&[]).is_empty());
        assert!(frames(&[main([0, 0, 0, 0], 96)]).is_empty());
        assert_eq!(Arrangement::new(Vec::new()).window(rect([0, 0, 10, 10])), None);
    }

    #[test]
    fn the_screen_in_front_is_active_or_else_the_primary_one() {
        let monitors = [Monitor { id: 1, ..main([0, 0, 1920, 1080], 96) }, Monitor { id: 2, ..side("side", [1920, 0, 1920, 1080], 96) }];
        let arrangement = Arrangement::new(monitors.to_vec());
        for (front, expected) in [(Some(1), [true, false]), (Some(2), [false, true]), (Some(3), [true, false]), (None, [true, false])] {
            assert_eq!(arrangement.screens(front).iter().map(|screen| screen.active).collect::<Vec<_>>(), expected);
        }
        assert!(Arrangement::new(Vec::new()).screens(Some(1)).is_empty());
    }

    #[test]
    fn a_new_handle_is_no_change_but_a_taskbar_scale_or_rate_is() {
        let first = main([0, 0, 1920, 1080], 96);
        let arrangement = Arrangement::new(vec![first.clone()]);
        let like = |monitor: Monitor| Arrangement::new(vec![monitor]).is_like(&arrangement);
        assert!(like(Monitor { id: 7, ..first.clone() }));
        assert!(!like(taskbar(48, first.clone())));
        assert!(!like(Monitor { dpi: 144, ..first.clone() }));
        assert!(!like(Monitor { refresh: 144, ..first.clone() }));
        assert!(!Arrangement::new(vec![first, side("side", [1920, 0, 1920, 1080], 96)]).is_like(&arrangement));
    }

    #[test]
    fn only_different_scales_need_an_arrangement() {
        let (first, second) = (main([0, 0, 1920, 1080], 96), |dpi| side("side", [1920, 0, 1920, 1080], dpi));
        assert!(Arrangement::new(vec![first.clone(), second(96)]).has_one_scale() && Arrangement::new(vec![first.clone(), second(0)]).has_one_scale());
        assert!(!Arrangement::new(vec![first, second(120)]).has_one_scale());
    }
}
