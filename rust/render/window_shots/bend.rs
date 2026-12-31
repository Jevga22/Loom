use super::*;
use std::ops::Range;

const BENDS: &str = ".bendsBottom()";
const BLURRED: &str = ".blur(2)";

fn block(color: &str, height: usize) -> String {
    format!("Rect().fill(\"{color}\").frame(width: 160, height: {height})")
}

fn rows(marked: usize, mark: &str) -> String {
    let rows: Vec<_> = (0..20).map(|at| block(if at % 2 == 0 { "red" } else { "blue" }, 8) + if at == marked { mark } else { "" }).collect();
    format!("VStack(spacing: 0) {{ {} }}", rows.join(" "))
}

fn scroll(content: &str, height: usize, modifier: &str) -> String {
    format!("ScrollView {{ {content} }}.frame(width: 160, height: {height}){modifier}")
}

fn covered(view: &str, height: usize, cover: Option<Range<usize>>) -> Shot {
    let mut body = format!("VStack(spacing: 0) {{ {view} {} }}", block("clear", 100 - height));
    if let Some(cover) = cover {
        body += &format!(" VStack(spacing: 0) {{ {} {} {} }}", block("clear", cover.start), block("red", cover.len()), block("clear", 100 - cover.end));
    }
    Shown::open(&format!("ZStack {{ {body} }}.fillWidth().fillHeight()"), 160., 100., 2.).shot()
}

fn shot(view: &str) -> Shot {
    covered(view, 72, None)
}

fn plain(modifier: &str) -> Shot {
    shot(&scroll(&rows(99, ""), 72, modifier))
}

#[test]
fn only_the_bottom_band_changes() {
    assert_ne!(plain(""), plain(BENDS));
    assert_eq!(plain(BENDS), plain(BENDS));
    let under = |view: &str| covered(view, 72, Some(51..72));
    let list = |modifier: &str| scroll(&rows(99, ""), 72, modifier);
    assert_eq!(under(&list("")), under(&list(BENDS)));
    assert_ne!(under(&list("")), under(&block("clear", 72)));
}

#[test]
fn disabled_horizontal_and_short_scroll_views_stay_flat() {
    assert_eq!(plain(""), plain(".bendsBottom(false)"));
    let sideways = |modifier: &str| shot(&scroll(&rows(99, ""), 72, modifier).replacen("ScrollView", "ScrollView(.horizontal)", 1));
    assert_eq!(sideways(""), sideways(BENDS));
    let short = |modifier: &str| covered(&scroll(&rows(99, ""), 12, modifier), 12, None);
    assert_eq!(short(""), short(BENDS));
}

#[test]
fn nothing_escapes_below_the_viewport() {
    let under = |view: &str| covered(view, 72, Some(0..72));
    let background = under(&block("clear", 72));
    for shadow in ["", ".shadow(radius: 3)"] {
        assert_eq!(under(&scroll(&(rows(99, "") + shadow), 72, BENDS)), background, "{shadow}");
    }
}

#[test]
fn a_blurred_row_keeps_the_edge_flat_only_in_the_band() {
    let marked = |row: usize, modifier: &str| shot(&scroll(&rows(row, BLURRED), 72, modifier));
    assert_eq!(marked(7, ""), marked(7, BENDS));
    assert_ne!(marked(7, ""), plain(""));
    assert_eq!(marked(11, ""), plain(""));
    assert_eq!(marked(11, BENDS), plain(BENDS));
}

#[test]
fn a_shadow_bends_with_its_rows() {
    let cast = |modifier: &str| shot(&scroll(&(rows(99, "") + ".shadow(radius: 3)"), 72, modifier));
    assert_ne!(cast(""), cast(BENDS));
}

#[test]
fn a_blurred_parent_keeps_its_blur() {
    let blurred = |modifier: &str| shot(&format!("VStack(spacing: 0) {{ {} }}.blur(4)", scroll(&rows(99, ""), 72, modifier)));
    assert_eq!(blurred(""), blurred(BENDS));
    assert_ne!(blurred(""), plain(""));
}

#[test]
fn a_rounded_parent_cuts_the_bent_rows_like_corners_of_their_own() {
    let corners = ".cornerRadius(16).clip()";
    let within = |modifier: &str| format!("VStack(spacing: 0) {{ {} }}{corners}", scroll(&rows(99, ""), 72, modifier));
    let inside = |modifier: &str| shot(&within(modifier));
    let twice = |modifier: &str| shot(&format!("VStack(spacing: 0) {{ {} }}.cornerRadius(24).clip()", within(modifier)));
    assert_eq!(inside(BENDS), plain(&format!("{corners}{BENDS}")));
    assert_ne!(inside(BENDS), inside(""));
    assert_ne!(twice(BENDS), twice(""));
    assert_ne!(twice(BENDS), inside(BENDS));
}

#[test]
fn a_bend_inside_the_band_of_another_one_is_kept() {
    let nested = |outer: &str, inner: &str| {
        let content = format!("VStack(spacing: 0) {{ {} {} {} }}", block("red", 40), scroll(&rows(99, ""), 40, inner), block("blue", 40));
        shot(&scroll(&content, 72, outer))
    };
    assert_eq!(nested(BENDS, BENDS), nested("", BENDS));
    assert_ne!(nested("", BENDS), nested("", ""));
}

#[test]
fn text_bends_and_a_row_above_the_band_keeps_its_blend() {
    let text: Vec<_> = (0..20).map(|at| format!("Text(\"Row {at} of the list\").font(size: 8).color(\"#ffffff\").frame(width: 160, height: 8)")).collect();
    let text = |modifier: &str| shot(&scroll(&format!("VStack(spacing: 0) {{ {} }}", text.join(" ")), 72, modifier));
    assert_ne!(text(""), text(BENDS));
    let row = |mark: &str, modifier: &str| shot(&(scroll(&rows(3, mark), 72, modifier) + ".background(\"#336699\")"));
    let (flat, bent) = (row(".blend(\"multiply\")", ""), row(".blend(\"multiply\")", BENDS));
    assert_ne!(flat, bent);
    assert_ne!(bent.rgb(80., 28.), row("", BENDS).rgb(80., 28.));
    for y in 0..56 {
        assert_eq!(flat.rgb(80., f64::from(y)), bent.rgb(80., f64::from(y)), "{y}");
    }
}

#[test]
fn a_row_that_leaves_bends_with_the_others_until_it_is_gone() {
    for kind in ["fade", "slideBottom"] {
        let shown = |modifier: &str, time: f64| {
            let staying: Vec<_> = ["red", "blue"].repeat(4).into_iter().map(|color| block(color, 8)).collect();
            let list = format!("VStack(spacing: 0) {{ {} if visible {{ {}.transition(\"{kind}/0.2/linear|{kind}/0.2/linear\") }} }}", staying.join(" "), block("green", 8));
            let mut page = Shown::open(&format!("state visible = true\non hide() {{ visible = false }}\nZStack {{ VStack(spacing: 0) {{ {} {} }} }}.fillWidth().fillHeight()", scroll(&list, 72, modifier), block("clear", 28)), 160., 100., 2.);
            page.at(1.).shot();
            page.send_at(1., "hide", &[]).shot();
            page.at(1. + time).shot()
        };
        for time in [0.05, 0.1, 0.15] {
            assert_ne!(shown("", time), shown(BENDS, time), "{kind} {time}");
        }
        assert_eq!(distinct(&[0.05, 0.1, 0.15, 0.4].map(|time| shown(BENDS, time))), 4, "{kind}");
    }
}
