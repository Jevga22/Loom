pub trait Cluster: Copy {
    fn position(self, index: usize) -> isize;
    fn width(self) -> f64;
    fn hard(self) -> bool;
    fn whitespace(self) -> bool;
    fn blank(self) -> bool;
    fn tab(self) -> bool;
    fn allowed(self) -> bool;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Shaped {
    pub location: isize,
    pub length: isize,
    pub style: isize,
    pub advance: f64,
    pub whitespace: u8,
    pub tab: u8,
    pub token: u8,
    pub color: u8,
    pub hard: u8,
    pub blank: u8,
    pub allowed: u8,
    pub joins: u8,
}

impl Cluster for Shaped {
    fn position(self, _: usize) -> isize { self.location }
    fn width(self) -> f64 { self.advance }
    fn hard(self) -> bool { self.hard != 0 }
    fn whitespace(self) -> bool { self.whitespace != 0 }
    fn blank(self) -> bool { self.blank != 0 }
    fn tab(self) -> bool { self.tab != 0 }
    fn allowed(self) -> bool { self.allowed != 0 }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Scalar {
    pub value: u32,
    pub opens: u8,
    pub closes: u8,
}

pub fn hard_break(value: u32) -> bool {
    matches!(value, 0x0a..=0x0d | 0x85 | 0x2028 | 0x2029)
}

pub fn kept_space(value: u32) -> bool {
    matches!(value, 0xa0 | 0x2007 | 0x202f)
}

impl Scalar {
    fn ideograph(self) -> bool {
        matches!(self.value, 0x3040..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff |
            0xf900..=0xfaff | 0x20000..=0x3ffff)
    }

    fn joiner(self) -> bool {
        matches!(self.value, 0xa0 | 0x202f | 0x2060 | 0xfeff)
    }

    fn nonstarter(self) -> bool {
        matches!(self.value, 0x21 | 0x2c | 0x2e | 0x3a | 0x3b | 0x3f | 0x2025 | 0x2026 |
            0x3001 | 0x3002 | 0x3005 | 0x309d | 0x309e | 0x30fb | 0x30fd | 0x30fe |
            0xff01 | 0xff0c | 0xff0e | 0xff1a | 0xff1b | 0xff1f)
    }

    fn allows_break(self, whitespace: bool, next: Option<&Self>) -> bool {
        if whitespace {
            return !kept_space(self.value);
        }
        if self.value == 0x2d && next.is_some_and(|s| (0x30..=0x39).contains(&s.value)) {
            return false;
        }
        if matches!(self.value, 0x2d | 0xad | 0x200b | 0x2010 | 0x2013 | 0x2014) {
            return true;
        }
        let Some(next) = next else { return self.ideograph() };
        (self.ideograph() || next.ideograph()) && self.opens == 0 && !self.joiner()
            && next.closes == 0 && !next.joiner() && !next.nonstarter()
    }
}

pub fn prepare(
    clusters: &mut [Shaped],
    kept: usize,
    units: &[u16],
    offset: isize,
    breaks: &[isize],
    fallback: &[Scalar],
) -> Option<bool> {
    if kept > clusters.len() || offset < 0 || !fallback.is_empty() && fallback.len() != clusters.len() {
        return None;
    }
    let mut tabs = false;
    let mut next = 0;
    for (i, c) in clusters.iter_mut().enumerate() {
        let end = c.location.checked_add(c.length)?;
        if c.length <= 0 || c.location < 0 {
            return None;
        }
        if i >= kept {
            let first = *units.get((c.location - offset) as usize)?;
            let last = *units.get((end - offset - 1) as usize)?;
            c.hard = hard_break(last.into()) as u8;
            c.blank = (c.whitespace() && !kept_space(first.into())) as u8;
        }
        tabs |= c.tab();
        if let Some(scalar) = fallback.get(i) {
            c.allowed = scalar.allows_break(c.whitespace(), fallback.get(i + 1)) as u8;
        } else {
            while breaks.get(next).is_some_and(|&b| b < end) {
                next += 1;
            }
            c.allowed = (breaks.get(next) == Some(&end)) as u8;
        }
    }
    Some(tabs)
}

#[inline]
fn stop(x: f64) -> f64 {
    x.max(((x / 28.).floor() + 1.).min(12.) * 28.)
}

fn tab_space<C: Cluster>(x: f64, rest: &[C], rtl: bool) -> f64 {
    let space = stop(x) - x;
    if !rtl { return space; }
    let word = rest.iter().take_while(|c| !c.tab()).fold(0., |total, c| total + c.width());
    if word <= space { space - word } else { space }
}

pub fn resolve_tabs(clusters: &mut [Shaped], rtl: bool) {
    resolve_tabs_from(clusters, rtl, 0.);
}

pub fn resolve_tabs_from(clusters: &mut [Shaped], rtl: bool, mut x: f64) {
    for i in 0..clusters.len() {
        if clusters[i].tab() {
            clusters[i].advance += tab_space(x, &clusters[i + 1..], rtl);
        }
        x += clusters[i].advance;
    }
}

#[inline]
pub fn advance<C: Cluster>(x: f64, cluster: &C) -> f64 {
    (if cluster.tab() { stop(x) } else { x }) + cluster.width()
}

#[derive(Default)]
struct Cursor {
    x: f64,
    word: Option<(f64, f64, f64)>,
}

impl Cursor {
    #[inline]
    fn add<C: Cluster>(&mut self, c: C, rtl: bool) {
        if rtl && c.tab() {
            let end = stop(self.x) + c.width();
            self.word = Some((self.x + c.width(), end, 0.));
            self.x = end;
        } else if rtl && let Some((start, end, width)) = &mut self.word {
            *width += c.width();
            self.x = if *width <= *end - *start { *end } else { *end + *width };
        } else {
            self.x = advance(self.x, &c);
        }
    }
}

pub fn held<C: Cluster>(line: &[C], rtl: bool) -> f64 {
    let mut x = 0.;
    let mut held = 0_f64;
    for (i, &cluster) in line.iter().enumerate() {
        if cluster.tab() {
            x += tab_space(x, &line[i + 1..], rtl);
        }
        x += cluster.width();
        if !cluster.blank() && cluster.width() != 0. {
            held = held.max(x);
        }
    }
    held
}

#[derive(Debug, PartialEq)]
struct Fit {
    end: usize,
    check_tabs: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub end: isize,
    pub level: isize,
    pub paragraph: isize,
}

impl Reading {
    pub fn right_to_left(parts: &[Self], at: isize) -> bool {
        parts.get(parts.partition_point(|p| p.end <= at)).is_some_and(|p| p.paragraph == 1)
    }

    pub fn levels(parts: &[Self], clusters: &[Shaped], levels: &mut [isize]) -> bool {
        let Some(first) = clusters.first() else { return levels.is_empty() };
        let mut part = parts.partition_point(|p| p.end <= first.location);
        for (level, cluster) in levels.iter_mut().zip(clusters) {
            while let Some(entry) = parts.get(part) {
                if entry.end > cluster.location { break }
                part += 1;
            }
            let Some(entry) = parts.get(part) else { return false };
            *level = entry.level;
        }
        levels.len() == clusters.len()
    }
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct LineRange {
    pub first: usize,
    pub end: usize,
    pub length: isize,
    pub recheck: bool,
}

pub fn splits(cs: &[Shaped], index: usize) -> bool {
    index > 0 && cs.get(index - 1..=index).is_some_and(|pair| {
        pair[0].joins != 0 && !pair[0].allowed() && !pair[0].whitespace() && !pair[1].whitespace()
    })
}

pub fn index_at(cs: &[Shaped], location: isize) -> usize {
    cs.partition_point(|c| c.location.saturating_add(c.length) <= location)
}

pub fn line_range(cs: &[Shaped], parts: &[Reading], length: isize, start: isize, width: f64, wrap: bool, limit: usize) -> LineRange {
    if start >= length || wrap && !(width > 0.) {
        return LineRange::default();
    }
    let first = index_at(cs, start);
    if first >= cs.len() {
        return LineRange { length: if wrap { length.saturating_sub(start) } else { 0 }, ..Default::default() };
    }
    let Fit { end, check_tabs } = fit(cs, first, width, Reading::right_to_left(parts, start), wrap);
    let end = if end <= limit { end } else { retreat(cs, first, limit.saturating_add(1)) };
    let cluster = cs[end.max(first + 1) - 1];
    let length = cluster.location.saturating_add(cluster.length).saturating_sub(start);
    LineRange { first, end, length, recheck: check_tabs || splits(cs, first) || splits(cs, end) }
}

fn scan<C: Cluster, const CONTIGUOUS: bool>(cs: &[C], start: usize, width: f64, rtl: bool, wrap: bool) -> Fit {
    let mut cursor = Cursor::default();
    let mut last_break = start;
    let mut hanging = false;
    let mut end = cs.len();
    for (i, &c) in cs.iter().enumerate().skip(start) {
        if c.hard() {
            end = i + usize::from(wrap);
            break;
        }
        cursor.add(c, rtl);
        if cursor.x > width {
            if !wrap || hanging && (!c.whitespace() || c.tab()) {
                end = i;
                break;
            }
            if !hanging && !c.blank() {
                end = if last_break > start { last_break } else { i.max(start + 1) };
                break;
            }
            hanging = true;
        } else if CONTIGUOUS {
            hanging = false;
        }
        if wrap && c.allowed() {
            last_break = i + 1;
        }
    }
    Fit { end: end.max(start.saturating_add(1)).min(cs.len()), check_tabs: cursor.word.is_some() }
}

#[inline]
pub fn next<C: Cluster>(cs: &[C], start: usize, width: f64, rtl: bool) -> usize {
    scan::<_, false>(cs, start, width, rtl, true).end
}

#[inline]
pub fn fitting<C: Cluster>(cs: &[C], start: usize, width: f64) -> usize {
    scan::<_, false>(cs, start, width, false, false).end
}

fn fit(cs: &[Shaped], start: usize, width: f64, rtl: bool, wrap: bool) -> Fit {
    scan::<_, true>(cs, start, width, rtl, wrap)
}

pub fn retreat<C: Cluster>(cs: &[C], start: usize, end: usize) -> usize {
    if start >= end || end > cs.len() {
        return start;
    }
    cs[start..end - 1].iter().rposition(|c| c.allowed()).map_or(end - 1, |i| start + i + 1)
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Widths {
    pub lower: f64,
    pub upper: f64,
}

#[derive(Default)]
struct Row {
    x: f64,
    widest: f64,
    after_blank: bool,
}

impl Row {
    fn add(&mut self, c: impl Cluster) -> Option<f64> {
        if c.tab() || !(c.width() >= 0.) {
            return None;
        }
        let before = self.x;
        self.x += c.width();
        self.after_blank = c.whitespace() && (self.after_blank || c.blank());
        if !self.after_blank {
            self.widest = self.widest.max(self.x);
        }
        Some(before)
    }
}

pub fn widths<C: Cluster>(cs: &[C], mut end: usize, ends: &[isize], width: f64) -> Option<Widths> {
    if end > cs.len() {
        return None;
    }
    let mut lower = f64::from_bits(1);
    let mut upper = f64::INFINITY;
    for &limit in ends {
        let mut row = Row::default();
        let mut held: f64 = 0.;
        while let Some(&c) = cs.get(end).filter(|c| c.position(end) < limit) {
            let before = row.add(c)?;
            end += 1;
            if !c.blank() {
                if c.whitespace() && row.x > width {
                    upper = upper.min(before);
                } else {
                    held = held.max(row.x);
                }
            }
        }
        let continues = end > 0 && end < cs.len() && !cs[end - 1].hard();
        lower = lower.max(if continues && cs[end].whitespace() { row.x } else { held });
        if !continues {
            continue;
        }
        if !cs[end - 1].allowed() {
            if !cs[end - 1].whitespace() {
                return None;
            }
            upper = upper.min(if row.x > width { row.x } else { row.x + cs[end].width() });
            continue;
        }
        row.after_blank = false;
        for (i, &c) in cs.iter().enumerate().skip(end) {
            let held_space = row.after_blank && c.whitespace() && !c.blank();
            let before = row.add(c)?;
            if held_space && before <= width && row.x > width {
                lower = lower.max(before);
                row.widest = row.x;
                break;
            }
            if c.allowed() || i + 1 == cs.len() || cs[i + 1].hard() {
                break;
            }
            if row.after_blank && !cs[i + 1].whitespace() {
                if row.x > width {
                    break;
                }
                lower = lower.max(row.x);
            }
        }
        upper = upper.min(row.widest);
    }
    (lower <= width && width < upper).then_some(Widths { lower, upper })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_runs_keep_utf16_boundaries_and_unshaped_tails() {
        let parts = [Reading { end: 2, level: 0, paragraph: 0 }, Reading { end: 3, level: 1, paragraph: 1 }];
        let cs = shaped("😀א", None);
        let mut levels = [0; 2];
        assert!(Reading::levels(&parts, &cs, &mut levels));
        assert_eq!(levels, [0, 1]);
        assert!(Reading::right_to_left(&parts, 2));
        assert_eq!(line_range(&cs, &parts, 3, 0, 10., true, cs.len()).length, 2);
        assert_eq!(line_range(&cs, &parts, 7, 3, 10., true, cs.len()).length, 4);
        assert_eq!(line_range(&cs, &parts, 7, 3, 10., false, cs.len()).length, 0);
        assert_eq!(line_range(&[], &[], 4, 1, 10., true, 0).length, 3);
    }

    fn shaped(text: &str, breaks: Option<&[isize]>) -> Vec<Shaped> {
        let units: Vec<_> = text.encode_utf16().collect();
        let mut offset = 0;
        let mut clusters: Vec<_> = text.chars().map(|ch| {
            let length = ch.len_utf16() as isize;
            let cluster = Shaped {
                location: offset,
                length,
                advance: if ch == '\t' { 0. } else { 10. },
                tab: (ch == '\t') as u8,
                whitespace: ch.is_whitespace() as u8,
                ..Default::default()
            };
            offset += length;
            cluster
        }).collect();
        let scalars: Vec<_> = text.chars().map(|ch| Scalar {
            value: ch.into(),
            opens: (ch == '（') as u8,
            closes: (ch == '）') as u8,
        }).collect();
        let fallback = if breaks.is_some() { &[][..] } else { &scalars };
        prepare(&mut clusters, 0, &units, 0, breaks.unwrap_or_default(), fallback).unwrap();
        clusters
    }

    #[test]
    fn native_breaks_must_end_at_a_whole_utf16_cluster() {
        let cs = shaped("A🙂bc", Some(&[2, 3]));
        assert_eq!(cs.iter().map(|c| c.allowed()).collect::<Vec<_>>(), [false, true, false, false]);
        assert_eq!(next(&cs, 0, 30., false), 2);
        assert_eq!(fitting(&cs, 0, 30.), 3);
        assert_eq!(retreat(&cs, 0, 4), 2);
        assert_eq!(retreat(&cs, 2, 4), 3);
        assert_eq!(next(&cs, 1, 0., false), 2);
        assert_eq!(next(&cs, 4, 10., false), 4);
        assert_eq!(next(&shaped("中中中", Some(&[])), 0, 20., false), 2);
    }

    #[test]
    fn a_bounded_line_ends_at_the_break_before_its_bound() {
        let cs = shaped("A🙂bc", Some(&[2, 3]));
        let end = |limit| line_range(&cs, &[], 5, 0, 100., true, limit).end;
        assert_eq!([end(usize::MAX), end(4), end(3), end(2), end(1), end(0)], [4, 4, 2, 2, 1, 0]);
        assert_eq!(line_range(&cs, &[], 5, 0, 100., true, 3).length, 3);
    }

    #[test]
    fn growing_text_updates_the_breaks_of_the_reused_prefix() {
        let mut cs = shaped("ab 🙂", Some(&[1, 3]));
        cs.push(Shaped { location: 5, length: 1, tab: 1, ..Default::default() });
        assert!(!cs[1].allowed());
        assert_eq!(prepare(&mut cs, 4, &[9], 5, &[1, 2, 3, 6], &[]), Some(true));
        assert!(cs[1].allowed() && cs[4].allowed());
        assert_eq!(prepare(&mut cs, 5, &[], 6, &[1, 3, 6], &[]), Some(true));
        assert!(!cs[1].allowed() && cs[4].allowed());
        assert!(prepare(&mut cs, 6, &[], 6, &[], &[]).is_none());
    }

    #[test]
    fn fallback_keeps_punctuation_with_ideographs_and_digits_with_hyphens() {
        let breaks = |s: &str| shaped(s, None).into_iter().filter(|c| c.allowed())
            .map(|c| c.location + c.length).collect::<Vec<_>>();
        assert_eq!(breaks("春（天）𠀀。中"), [1, 4, 7, 8]);
        assert_eq!(breaks("1-2 ab-c\u{ad}d\u{200b}"), [4, 7, 9, 11]);
        assert_eq!(breaks("中\u{2060}中\u{feff}文"), [5]);
    }

    #[test]
    fn an_overflowing_blank_hangs_but_a_held_space_or_a_second_tab_does_not() {
        assert_eq!(next(&shaped("a   b", None), 0, 10., false), 4);
        for space in ['\u{a0}', '\u{2007}', '\u{202f}'] {
            let cs = shaped(&format!("a{space}b"), None);
            assert!(!cs[1].blank() && !cs[1].allowed());
            assert_eq!(next(&cs, 0, 10., false), 1);
        }
        let cs = shaped("a\t\tb", None);
        assert_eq!(next(&cs, 0, 10., false), 2);
        assert_eq!(fitting(&cs, 0, 10.), 1);
    }

    #[test]
    fn right_to_left_tabs_hold_a_word_only_while_it_fits_before_the_stop() {
        let cs = shaped("x\tab", None);
        assert_eq!(fit(&cs, 0, 28., true, false), Fit { end: 3, check_tabs: true });
        assert_eq!(fit(&cs, 0, 28., false, false), Fit { end: 2, check_tabs: false });
        assert_eq!(fit(&cs, 0, 47., true, true).end, 2);
        assert_eq!(fit(&cs, 0, 48., true, true).end, 4);
        assert_eq!(fit(&cs, 2, 10., true, true).check_tabs, false);
    }

    #[test]
    fn forced_breaks_belong_to_the_wrapped_row_but_not_to_the_fitted_ink() {
        for separator in ['\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'] {
            let cs = shaped(&format!("a{separator}b"), None);
            assert_eq!(next(&cs, 0, 100., false), 2);
            assert_eq!(fitting(&cs, 0, 100.), 1);
            assert_eq!(fitting(&cs, 1, 0.), 2);
        }
    }

    #[test]
    fn reuse_interval_is_half_open_and_excludes_tabs_and_unstable_advances() {
        let mut cs = shaped("aa bb", None);
        let expected = Widths { lower: 20., upper: 50. };
        assert_eq!(widths(&cs, 0, &[3, 5], 20.), Some(expected));
        assert_eq!(widths(&cs, 0, &[3, 5], 49.).unwrap().upper, 50.);
        assert!(widths(&cs, 0, &[3, 5], 50.).is_none());
        assert!(widths(&cs, 0, &[3, 5], 19.).is_none());
        assert!(widths(&cs, 0, &[1, 5], 10.).is_none());
        cs[4].advance = -1.;
        assert!(widths(&cs, 0, &[3, 5], 30.).is_none());
        assert!(widths(&shaped("a\tb", None), 0, &[3], 40.).is_none());
    }

    fn ends(cs: &[Shaped], width: f64) -> Vec<isize> {
        let total = cs.last().map_or(0, |c| c.location + c.length);
        let (mut start, mut ends) = (0, Vec::new());
        while start < total {
            start += line_range(cs, &[], total, start, width.max(f64::from_bits(1)), true, cs.len()).length;
            ends.push(start);
        }
        ends
    }

    fn keeping(cs: &[Shaped], width: f64) -> Option<(f64, f64)> {
        widths(cs, 0, &ends(cs, width), width).map(|w| (w.lower, w.upper))
    }

    #[test]
    fn a_text_names_the_widths_that_keep_its_breaks() {
        let named = |text: &str, width| keeping(&shaped(text, None), width);
        assert_eq!(named("one two three four", 75.), Some((70., 100.)));
        assert_eq!(named("one two three four", 180.), Some((180., f64::INFINITY)));
        assert_eq!(named("one two\nthree", 75.), Some((70., f64::INFINITY)));
        assert_eq!(named("one two-three", 100.), Some((80., 130.)));
        assert_eq!(named("one two three", 45.), None);
        assert_eq!(named("one\ttwo three", 100.), None);
        assert_eq!(named("a b b\u{a0}", 80.), Some((60., f64::INFINITY)));
        assert_eq!(named("a b b \u{a0} ", 80.), Some((70., f64::INFINITY)));
        assert_eq!(named("a b b ", 80.), Some((50., f64::INFINITY)));
        let mut cs = shaped("a bcd", Some(&[2, 5]));
        for (cluster, advance) in cs.iter_mut().zip([10., 10., -12., 8., 6.]) {
            cluster.advance = advance;
        }
        assert_eq!([ends(&cs, 21.), ends(&cs, 14.)], [vec![2, 5], vec![2, 5]]);
        assert_eq!(keeping(&cs, 21.), None);
        let texts: [(&str, Option<&[isize]>); 7] = [
            ("one two three four five six", None),
            ("one  two\n\nthree - four-five", None),
            ("日本語、テキスト one 日本", None),
            ("שלום one two עולם", None),
            ("a bc def ghij klmno pq r", None),
            ("one two :) a bc  ! def ... gh", Some(&[4, 11, 13, 19, 27, 29])),
            ("( a ) bc / d", Some(&[6, 11, 12])),
        ];
        for (text, breaks) in texts {
            let cs = shaped(text, breaks);
            let all: Vec<_> = (0..=300).map(|width| (f64::from(width), ends(&cs, f64::from(width)))).collect();
            for (width, kept) in &all {
                let Some(range) = widths(&cs, 0, kept, *width) else { continue };
                for (other, made) in &all {
                    let holds = *other >= range.lower && *other < range.upper;
                    if holds || breaks.is_none() {
                        assert_eq!(holds, made == kept, "{text} {width} {other}");
                    }
                }
                if range.upper < f64::INFINITY {
                    assert_ne!(&ends(&cs, range.upper), kept, "{text} {width}");
                }
            }
        }
    }

    #[test]
    fn lines_kept_for_other_widths_are_the_lines_of_a_fresh_layout() {
        const SAMPLES: [&str; 36] = [
            "word",
            "a",
            "и",
            "דג",
            "7",
            "12",
            "https://t.me/a/2",
            "a/b-c",
            "кто-то",
            "בן-אדם",
            "f(x)$",
            "$(5)",
            "天气",
            "。",
            "👍",
            ":)",
            "...",
            "!",
            "( a )",
            "(",
            "->",
            "-v",
            "№5",
            "\u{a0}",
            "\u{202f}",
            "\u{2007}",
            "\u{ad}",
            "co\u{ad}op",
            "\u{200b}",
            "\u{3000}",
            "\u{2009}",
            "\t",
            "\n",
            "\r\n",
            "a\u{a0}",
            " \u{a0} ",
        ];
        let mut state = 5_u64;
        let mut random = move |count: u64| {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mixed = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            (mixed ^ (mixed >> 31)) % count
        };
        let mut served = 0;
        for _ in 0..4000 {
            let text: String = (0..1 + random(9))
                .map(|_| {
                    let sample = SAMPLES[random(SAMPLES.len() as u64) as usize];
                    [sample, ["", "", " ", " ", "  "][random(5) as usize]].concat()
                })
                .collect();
            let mut cs = shaped(&text, None);
            for cluster in cs.iter_mut().filter(|cluster| cluster.tab == 0) {
                cluster.advance = 3. + random(1000) as f64 / 100.;
            }
            let width = 1. + random(25900) as f64 / 100.;
            let made = ends(&cs, width);
            let Some(range) = widths(&cs, 0, &made, width) else { continue };
            served += 1;
            let last = range.upper.next_down().min(range.lower + 400.);
            let others = (0..12).map(|_| range.lower + (last - range.lower) * random(1_000_001) as f64 / 1_000_000.);
            for other in [range.lower, last].into_iter().chain(others.collect::<Vec<_>>()) {
                assert_eq!(ends(&cs, other), made, "{text:?} {width} {other}");
            }
        }
        assert!(served > 1000, "{served}");
    }
}
