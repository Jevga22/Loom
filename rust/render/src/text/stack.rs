use super::line_fit::{Cluster, Shaped};
use loom_runtime::layout::text::LineGrid;

const STANDARD: u8 = 0;
const COMPACT: u8 = 1;
pub const SINGLE: u8 = 3;

pub const WHOLE: u32 = 1;
pub const LAST: u32 = 2;
pub const FIT: u32 = 3;

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Stack {
    pub limit: isize,
    pub mode: u8,
    pub wraps: bool,
}

impl Stack {
    fn standard(self) -> bool {
        self.mode == STANDARD && !self.wraps
    }

    pub fn stacking(self, alignment: u8, height: f64, spacing: f64, lift: f64) -> Stacking {
        let grid = LineGrid::new(height, spacing, if self.mode == COMPACT { 0. } else { lift });
        let (ltr, rtl) = match alignment {
            1 => (0.5, 0.5),
            2 => (1., 1.),
            3 => (0., 1.),
            4 => (1., 0.),
            _ => (0., 0.),
        };
        let (ends_at, end) = if self.mode == SINGLE {
            (1, WHOLE)
        } else if self.mode != COMPACT && !self.wraps {
            (self.limit, LAST)
        } else {
            (self.limit, FIT)
        };
        Stacking {
            ends_at,
            end,
            composes: self.mode != COMPACT,
            advance: grid.advance(),
            first: grid.baseline(0),
            ltr,
            rtl,
            contains_at: if self.standard() { self.limit } else { 0 },
            skip_leading: self.standard() && alignment != 4,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Stacking {
    pub ends_at: isize,
    pub end: u32,
    pub composes: bool,
    pub advance: f64,
    pub first: f64,
    pub ltr: f64,
    pub rtl: f64,
    pub contains_at: isize,
    pub skip_leading: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Cut {
    End,
    Middle,
    Start,
}

pub fn edges<T: Cluster>(clusters: &[T], room: f64, cut: Cut) -> (usize, usize) {
    let share = if cut == Cut::Middle { room / 2. } else { room };
    let (mut head, mut tail) = (0, clusters.len());
    if cut != Cut::Start {
        let mut left = share;
        while head < tail && clusters[head].width() <= left {
            left -= clusters[head].width();
            head += 1;
        }
        while head > 0 && clusters[head - 1].whitespace() {
            head -= 1;
        }
    }
    if cut != Cut::End {
        let mut left = share;
        while tail > head && clusters[tail - 1].width() <= left {
            tail -= 1;
            left -= clusters[tail].width();
        }
        while tail < clusters.len() && clusters[tail].whitespace() {
            tail += 1;
        }
    }
    (head, tail)
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clip {
    pub head: usize,
    pub tail: usize,
    pub level: isize,
}

pub fn clip(clusters: &[Shaped], levels: &[isize], room: f64, truncation: u8, rtl: bool) -> Clip {
    let cut = match truncation {
        1 => Cut::Middle,
        2 => Cut::Start,
        _ => Cut::End,
    };
    let (head, tail) = edges(clusters, room, cut);
    if levels.is_empty() || levels.len() != clusters.len() {
        return Clip { head, tail, level: 0 };
    }
    let hidden = &clusters[head..tail];
    let adjacent = if tail == clusters.len() {
        hidden.iter().position(|c| !c.whitespace()).map(|i| head + i)
    } else if head > 0 && levels[tail] % 2 == 0 {
        Some(tail)
    } else if head > 0 && rtl && levels[head - 1] == 2 {
        Some(head - 1)
    } else {
        hidden.iter().rposition(|c| !c.whitespace()).map(|i| head + i)
    };
    let level = levels[adjacent.unwrap_or_else(|| head.saturating_sub(1))];
    Clip { head, tail, level }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_runtime::layout::text::BaselineFont;

    fn lift(height: f64, spacing: f64, cap: f64, reference_height: f64, reference_cap: f64) -> f64 {
        let font = |line_height, cap_height| BaselineFont { name: "", monospaced: false, line_height, cap_height };
        font(height, cap).lift(height, spacing, Some(font(reference_height, reference_cap)))
    }

    fn rows(mode: u8, limit: isize, wraps: bool) -> Stack {
        Stack { mode, limit, wraps }
    }

    #[test]
    fn only_a_wrapped_last_line_that_leaves_text_needs_fitting() {
        let ends = |stack: Stack| {
            let stacking = stack.stacking(0, 17., 2., 1.);
            (stacking.ends_at, stacking.end, stacking.composes)
        };
        assert_eq!(ends(rows(STANDARD, 2, false)), (2, LAST, true));
        assert_eq!(ends(rows(COMPACT, 2, false)), (2, FIT, false));
        assert_eq!(ends(rows(STANDARD, 2, true)), (2, FIT, true));
        assert_eq!(ends(rows(COMPACT, 0, false)), (0, FIT, false));
        assert_eq!(ends(rows(SINGLE, 1, true)), (1, WHOLE, true));
        assert_eq!(ends(rows(SINGLE, 0, false)), (1, WHOLE, true));
    }

    #[test]
    fn the_last_natural_line_uses_all_runs_unless_it_wraps_first() {
        let lifted = rows(STANDARD, 0, false).stacking(0, 15., 1., lift(15., 1., 9., 20., 14.));
        assert_eq!((lifted.first, lifted.first + lifted.advance), (11., 27.));
        let natural = rows(STANDARD, 3, false).stacking(3, 17., 2., 1.);
        assert_eq!((natural.ltr, natural.rtl, natural.contains_at), (0., 1., 3));
        assert!(natural.skip_leading);
        let trailing = rows(STANDARD, 3, false).stacking(4, 17., 2., 1.);
        assert_eq!((trailing.ltr, trailing.rtl), (1., 0.));
        assert!(!trailing.skip_leading);
        let wrapped = rows(STANDARD, 3, true).stacking(3, 17., 2., 1.);
        assert_eq!(wrapped.contains_at, 0);
        assert!(!wrapped.skip_leading);
    }

    #[test]
    fn a_label_uses_the_page_grid_and_matching_cap_heights() {
        let aligned = rows(STANDARD, 0, false).stacking(1, 17., 2., 1.);
        assert_eq!((aligned.ltr, aligned.rtl), (0.5, 0.5));
        assert_eq!((aligned.first, aligned.advance), (14., 19.));
        let compact = rows(COMPACT, 0, false).stacking(2, 17., 2., 1.);
        assert_eq!(compact.first, 13.);
        assert_eq!((compact.ltr, compact.rtl), (1., 1.));
        assert_eq!(lift(17., 2., 10., 17., 10.), 0.);
        assert_eq!(lift(17., 2., 12., 17., 10.), 1.);
        assert_eq!(lift(17., 1., 8., 17., 10.), -1.);
    }

    fn glyphs(advances: &[f64]) -> Vec<Shaped> {
        advances.iter().map(|&advance| Shaped { advance, ..Default::default() }).collect()
    }

    #[test]
    fn the_mark_drops_spaces_on_both_sides_without_reordering_the_clusters() {
        let mut cs = glyphs(&[6., 2., 8., 2., 6.]);
        cs[1].whitespace = 1;
        cs[3].whitespace = 1;
        assert_eq!(edges(&cs, 8., Cut::End), (1, 5));
        assert_eq!(edges(&cs, 16., Cut::Middle), (1, 4));
        assert_eq!(edges(&cs, 8., Cut::Start), (0, 4));
        assert_eq!(edges(&cs, -1., Cut::Middle), (0, 5));
        assert_eq!(edges(&cs, 100., Cut::Middle), (5, 5));
    }

    #[test]
    fn the_ellipsis_takes_the_adjacent_direction_in_mixed_text() {
        let cs = glyphs(&[5.; 5]);
        assert_eq!(clip(&cs, &[0, 1, 1, 1, 0], 10., 1, true), Clip { head: 1, tail: 4, level: 0 });
        assert_eq!(clip(&cs, &[2, 1, 1, 1, 1], 10., 1, true).level, 2);
        assert_eq!(clip(&cs, &[2, 1, 1, 1, 1], 10., 1, false).level, 1);
        assert_eq!(clip(&cs, &[0, 1, 2, 3, 4], 5., 0, false).level, 1);
        assert_eq!(clip(&cs, &[0, 1, 2, 3, 4], 5., 2, false).level, 3);
    }

    #[test]
    fn zero_width_and_negative_advances_stay_in_logical_order() {
        let cs = glyphs(&[6., 0., -2., 2., 8.]);
        assert_eq!(edges(&cs, 6., Cut::End), (4, 5));
        assert_eq!(edges(&cs, 10., Cut::Start), (0, 1));
        assert_eq!(edges(&cs, 10., Cut::Middle), (0, 5));
        assert_eq!(clip(&[], &[], 10., 1, true), Clip::default());
    }
}
