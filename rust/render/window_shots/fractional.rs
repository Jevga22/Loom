use super::*;

const RED: [i32; 3] = [208, 32, 32];
const WHITE: [i32; 3] = [255; 3];
const GREEN: [i32; 3] = [160, 224, 192];
const BLUE: [i32; 3] = [48, 96, 208];

fn open(source: &str, scale: f64) -> Shown {
    Shown::open(source, 64., 44., scale as f32)
}

fn sheet(view: &str, alignment: &str, scale: f64) -> Shot {
    open(&format!("ZStack(alignment: .{alignment}) {{ {view} }}.frame(width: 64, height: 44).background(\"#ffffff\")"), scale).shot()
}

fn edges(shot: &Shot, ink: [i32; 3], under: [i32; 3], down: bool, place: f64) -> Vec<f64> {
    let (picture, place) = (&shot.picture, place as u32);
    let channel = (0..3).max_by_key(|&at| (ink[at] - under[at]).abs()).unwrap();
    let line: Vec<f64> = (0..if down { picture.height() } else { picture.width() })
        .map(|at| {
            let pixel = if down { picture.get_pixel(place, at) } else { picture.get_pixel(at, place) }.0;
            let away: [f64; 3] = std::array::from_fn(|part| f64::from(i32::from(pixel[part]) - under[part]));
            let share = away[channel] / f64::from(ink[channel] - under[channel]);
            let between = (0..3).all(|part| (away[part] - share * f64::from(ink[part] - under[part])).abs() < 12.);
            if between { share.clamp(0., 1.) } else { 0. }
        })
        .collect();
    let full = |share: &f64| *share > 0.95;
    let (Some(first), Some(last)) = (line.iter().position(full), line.iter().rposition(full)) else { return Vec::new() };
    let before = first.checked_sub(1).map_or(0., |at| line[at]);
    vec![first as f64 - before, last as f64 + 1. + line.get(last + 1).copied().unwrap_or(0.)]
}

fn sides(shot: &Shot, ink: [i32; 3], under: [i32; 3], [x, y]: [f64; 2]) -> Vec<f64> {
    [edges(shot, ink, under, false, y * shot.scale), edges(shot, ink, under, true, x * shot.scale)].concat()
}

#[test]
fn edges_lie_where_the_mac_draws_them() {
    let plain = "Rect().fill(\"#d02020\").frame(width: 40.796, height: 22.4)";
    let wide = "ZStack(alignment: .topLeading) { Rect().fill(\"#3060d0\").frame(width: 90, height: 60) }.frame(width: 40.796, height: 22.4)";
    let inside = |child: &str| format!("ZStack(alignment: .topLeading) {{ Rect().fill(\"#d02020\").frame(width: 10, height: 10){child}.margin(leading: 3.3, top: 3.3) }}.frame(width: 40.796, height: 22.4).background(\"#a0e0c0\")");
    let whole = [[11.602, 52.398, 10.8, 33.2]; 3];
    let clip = [[11.841, 52.396, 10.961, 33.198], [11.762, 52.399, 10.905, 33.201], [11.684, 52.399, 10.92, 33.198]];
    let child = [[14.604, 24.604, 13.802, 23.802], [14.934, 24.934, 14.132, 24.132], [15.102, 25.102, 14.299, 24.299]];
    let grown = [[13.604, 25.604, 12.802, 24.802], [13.934, 25.934, 13.132, 25.132], [14.102, 26.102, 13.299, 25.299]];
    let (middle, corner) = ([32., 22.], [20., 19.]);
    for (view, ink, under, at, mac) in [
        (plain.to_owned(), RED, WHITE, middle, whole),
        (format!("{plain}.cornerRadius(7)"), RED, WHITE, middle, whole),
        (format!("{wide}.clip()"), BLUE, WHITE, middle, clip),
        (format!("{wide}.cornerRadius(7).clip()"), BLUE, WHITE, middle, clip),
        (inside(".pixelSnap(false)"), RED, GREEN, corner, [[14.901, 24.901, 14.099, 24.099], [14.903, 24.903, 14.101, 24.101], [14.901, 24.901, 14.099, 24.099]]),
        (inside(""), RED, GREEN, corner, child),
        (inside(".rotation(90)"), RED, GREEN, corner, child),
        (inside(".scale(1.2)"), RED, GREEN, corner, grown),
    ] {
        for (scale, places) in [1., 1.5, 2.].into_iter().zip(mac) {
            let drawn = |modifier: &str| sides(&sheet(&format!("{view}{modifier}"), "center", scale), ink, under, at);
            let found = drawn(".pixelSnap(false)");
            assert_eq!(found.len(), 4, "{view} at {scale}");
            assert!(found.iter().zip(places).all(|(found, place)| (found - place * scale).abs() <= 0.15), "{view} at {scale}: {found:?} {places:?}");
            if under == WHITE {
                assert!(drawn("").iter().all(|edge| (edge - edge.round()).abs() <= 0.02), "{view} at {scale}");
            }
        }
    }
}

#[test]
fn a_child_keeps_its_distance_to_the_drawn_parent() {
    for (scale, tie) in [(1., 3.5), (1.25, 2.8)] {
        let holder = format!("ZStack(alignment: .topLeading) {{ Rect().fill(\"#d02020\").frame(width: 12, height: 12).pixelSnap(false).margin(leading: 3.25, top: 3.25) }}.frame(width: 28, height: 24).background(\"#3060d0\").margin(leading: {tie}, top: {tie})");
        let card = format!("ZStack(alignment: .topLeading) {{ {holder} }}.frame(width: 50, height: 36).background(\"#a0e0c0\").pixelSnap(false).margin(leading: 4.25, top: 4.25)");
        for (view, under) in [(holder, WHITE), (card, GREEN)] {
            let shown = sheet(&view, "topLeading", scale);
            for down in [false, true] {
                let parent = edges(&shown, BLUE, under, down, 26. * scale)[0];
                let child = edges(&shown, RED, BLUE, down, 13. * scale)[0];
                assert!((child - parent - 3.25 * scale).abs() <= 0.02, "{scale} {view}: {parent} {child}");
            }
        }
    }
}

fn center(shot: &Shot) -> [f64; 2] {
    let [x, y, all] = shot.picture.enumerate_pixels().fold([0.; 3], |[x, y, all], (column, row, pixel)| {
        let weight = f64::from(765 - pixel.0[..3].iter().map(|&part| u32::from(part)).sum::<u32>());
        [x + weight * f64::from(column), y + weight * f64::from(row), all + weight]
    });
    [x / all, y / all]
}

#[test]
fn content_moves_by_parts_of_a_pixel() {
    let letters = "ZStack(alignment: .topLeading) { Text(\"Hi\").font(size: 12).color(\"#000000\") }";
    for view in [
        "Text(\"Hamburg\").font(size: 13).color(\"#000000\")".to_owned(),
        "Text(\"Hi! Привет שלום\").font(size: 7).color(\"#000000\")".to_owned(),
        "Path(\"M0 0 L20 0 L10 10 Z\").fill(\"#208040\").frame(width: 20, height: 12)".to_owned(),
        "Svg(\"\"\"<svg viewBox=\"0 0 10 10\"><circle cx='5' cy='5' r='4' fill='#0000ff'/></svg>\"\"\").frame(width: 20, height: 20)".to_owned(),
        format!("{letters}.frame(width: 30, height: 20).cornerRadius(6).clip().background(\"#a0e0c0\")"),
        format!("ZStack(alignment: .topLeading) {{ {letters}.margin(leading: 3) }}.frame(width: 30, height: 20).background(\"#a0e0c0\")"),
    ] {
        for scale in [1., 1.25, 1.5, 2., 2.5].into_iter().filter(|scale| ![1.25, 2.5].contains(scale) || view.starts_with("Text")) {
            let place = |x: f64, y: f64, modifier: &str| center(&sheet(&format!("{view}{modifier}.margin(leading: {x}, top: {y})"), "topLeading", scale));
            let (whole, moved) = (place(4., 8., ".pixelSnap(false)"), place(4. + 0.3 / scale, 8. + 0.4 / scale, ".pixelSnap(false)"));
            let plain = place(4., 8., "");
            for (axis, way) in [0.3, 0.4].into_iter().enumerate() {
                assert!((moved[axis] - whole[axis] - way).abs() <= 0.06, "{view} at {scale}: {whole:?} {moved:?}");
                assert!((whole[axis] - plain[axis]).abs() <= 0.001, "{view} at {scale}: {whole:?} {plain:?}");
            }
        }
    }
}

#[test]
fn views_without_the_modifier_stay_as_they_were() {
    let views = "ZStack(alignment: .topLeading) {
        Text(\"Ham\").font(size: 13).color(\"#000000\").margin(leading: 3.3, top: 2.4)
        Rect().fill(\"#d02020\").frame(width: 10.4, height: 10.3).cornerRadius(3).margin(leading: 33.3, top: 3.3)
        ZStack { Rect().fill(\"#3060d0\").frame(width: 90, height: 60) }.frame(width: 20.6, height: 11.3).cornerRadius(4).clip().margin(leading: 6.7, top: 24.4)
    }";
    for scale in [1., 1.25, 1.5, 2.] {
        let shown = |modifier: &str| sheet(&format!("{views}; Rect().fill(\"#ffffff\").frame(width: 4, height: 4){modifier}.margin(leading: 58, top: 38)"), "topLeading", scale);
        assert_eq!(shown(".pixelSnap(false)"), shown(""), "{scale}");
    }
}

#[test]
fn a_moved_view_leaves_no_traces() {
    let source = |x: f64| format!("state x = {x}\non move(to) {{ x = to }}\nZStack(alignment: .topLeading) {{ ZStack(alignment: .topLeading) {{ Text(\"Hi\").font(size: 12).color(\"#000000\") Rect().fill(\"#d02020\").frame(width: 8.5, height: 8.5).margin(leading: 16.3, top: 3.3) }}.frame(width: 30.5, height: 17.3).background(\"#a0e0c0\").pixelSnap(false).margin(leading: x, top: 5 + x / 2) }}.frame(width: 64, height: 44).background(\"#ffffff\")");
    for scale in [1., 1.5, 2.] {
        let mut stage = open(&source(2.3), scale);
        stage.shot();
        for (step, x) in (1..).zip([9.8, 3.1, 20.45, 7.75, 12.6]) {
            stage.send_at(f64::from(step) / 60., "move", &[StateInput::Double(x)]).shot();
        }
        assert_eq!(stage.shot(), open(&source(12.6), scale).shot(), "{scale}");
        assert_ne!(stage.shot(), open(&source(12.4), scale).shot(), "{scale}");
    }
}

#[test]
fn scrolled_rows_look_like_painted_ones() {
    let source = "ScrollView { VStack(spacing: 3.3) { for i in range(20) key i {
        HStack(spacing: 4) {
            Text(\"Row \" + i).font(size: 11).color(\"#000000\").pixelSnap(false)
            ZStack { Rect().fill(\"#d02020\").frame(width: 9.5, height: 7.4).pixelSnap(false) }.frame(width: 12, height: 10)
        }.padding(2).background(\"#a0e0c0\")
    } } }.frame(width: 64, height: 44).background(\"#ffffff\")";
    for scale in [1., 1.5, 2.] {
        let scrolled = |reuses: bool| {
            let mut stage = open(source, scale);
            stage.page.list_children(true, reuses);
            stage.shot();
            let steps = (0..13).map(|step| {
                stage.at(f64::from(step + 1) / 60.);
                stage.scroll(20., 20., if step % 5 == 4 { 3.7 } else { -6.3 }).shot()
            });
            steps.collect::<Vec<_>>()
        };
        let (kept, painted) = (scrolled(true), scrolled(false));
        assert_eq!(kept, painted, "{scale}");
        assert!(distinct(&kept) > 10);
    }
}
