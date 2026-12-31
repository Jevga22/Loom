use super::*;

const SIZE: [f64; 2] = [321., 201.];
const LINE: &str = "series: [[\"id\": \"a\", \"name\": \"A\", \"values\": [1.0, 2.0]]], x: [1.0, 2.0], visible: []";

#[derive(Clone, Copy)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Area {
    fn moved(self, x: f64, y: f64) -> Self {
        Self { x: self.x + x, y: self.y + y, ..self }
    }
}

fn open(source: &str, [width, height]: [f64; 2]) -> Shown {
    Shown::open(source, width, height, 1.)
}

fn label(text: &str, look: &str) -> [f64; 2] {
    open(&format!("ZStack {{ Text(\"{text}\"){look}.id(\"label\") }}"), [1000., 100.]).size_of("label").map(|side| (side + 2.).ceil())
}

fn centered([width, height]: [f64; 2], area: [f64; 2]) -> Area {
    Area { x: ((area[0] - width) / 2.).floor(), y: ((area[1] - height) / 2.).floor(), width, height }
}

fn cut(shot: &Shot, area: Area) -> Vec<[u8; 3]> {
    let (x, y) = (area.x as u32, area.y as u32);
    (y..y + area.height as u32).flat_map(|y| (x..x + area.width as u32).map(move |x| shot.rgb(x.into(), y.into()))).collect()
}

fn page(views: &str, area: Area) -> Vec<[u8; 3]> {
    cut(&open(&format!("ZStack(alignment: .topLeading) {{ {views} }}.frame(width: 321, height: 201, alignment: .topLeading).background(\"#ffffff\")"), SIZE).shot(), area)
}

fn fits(chart: &str, views: &str, area: Area) -> bool {
    let expected = page(views, area);
    assert!(expected != page("Rect().frame(width: 1, height: 1)", area), "{chart}");
    page(&format!("{chart}.frame(width: 321, height: 201)"), area) == expected
}

fn drawn(chart: &str, views: &str, area: Area) {
    assert!(fits(chart, views, area), "{chart}");
}

fn text(text: &str, look: &str, area: Area) -> String {
    format!("Text(\"{text}\"){look}.offset(x: {}, y: {})", area.x + 0.5, area.y + 0.5)
}

#[test]
fn an_error_and_a_title_are_drawn_on_whole_points_in_the_middle() {
    let look = ".font(size: 13).color(\"secondary\")";
    let error = centered(label("No data", look), SIZE).moved(0., 1.);
    drawn("Chart(type: .line, series: [], x: [], loading: true, error: \"No data\")", &text("No data", look, error), error);
    let words = "The numbers of this channel cannot be shown before it has one more subscriber";
    let height = label(words, look)[1];
    assert!((250..=289).any(|width| {
        let area = centered([width.into(), height], SIZE).moved(0., 1.);
        fits(&format!("Chart(type: .line, series: [], x: [], error: \"{words}\")"), &text(words, &format!("{look}.lineLimit(1).frame(width: 287, alignment: .leading)"), area), area)
    }));
    for title in ["Growth", "Growth of the channel"] {
        let look = ".font(size: 14, weight: .bold).color(\"text\")";
        let area = centered(label(title, look), [321., 40.]).moved(0., -1.);
        drawn(&format!("Chart(type: .line, {LINE}, title: \"{title}\")"), &text(title, look, area), area);
    }
}

#[test]
fn the_zoom_label_is_drawn_inside_its_button() {
    let (title, look) = ("‹ Zoom Out", ".font(size: 12, weight: .semibold).color(\"accent\")");
    let [width, height] = label(title, look);
    let area = Area { x: 22., y: 7. + ((26. - height) / 2.).floor(), width, height };
    drawn(&format!("Chart(type: .line, {LINE}, title: \" \", style: \"classic\", zoomable: true, zoomed: true)"), &text(title, look, area), area);
}

#[test]
fn the_rim_of_a_hidden_series_has_its_own_opacity() {
    drawn(
        "ChartLegend(series: [[\"id\": \"a\", \"name\": \"Joined\", \"color\": \"#34C75980\"], [\"id\": \"b\", \"name\": \"Left\"]], visible: [\"b\"])",
        "Rect().frame(width: 60, height: 30).border(\"#34C7598C\", 1).offset(x: 16, y: 0)",
        Area { x: 40., y: 0., width: 20., height: 3. },
    );
}

#[test]
fn the_strip_shades_what_is_not_shown_and_frames_what_is() {
    for (style, alpha, radius) in [("classic", 0.4, 6), ("glass", 0.64, 9)] {
        let strip = format!("ChartPreview(type: .line, {LINE}, range: [0.5, 1.0], style: \"{style}\")");
        drawn(&strip, &format!("Rect().fill(\"track\").opacity({alpha}).frame(width: 100, height: 199).offset(x: 16, y: 1)"), Area { x: 40., y: 20., width: 60., height: 10. });
        drawn(&strip, &format!("Rect().frame(width: 144.5, height: 199).border(\"#CAD4DE\", 1.5).cornerRadius({radius}).offset(x: 160.5, y: 1)"), Area { x: 200., y: 0., width: 80., height: 4. });
    }
}

#[test]
fn the_loading_picture_shines_only_when_it_moves() {
    let picture = |animated: bool, now: f64| open(&format!("ZStack {{ Chart(type: .line, series: [], x: [], loading: true, skeletonSeries: 2, animated: {animated}).frame(width: 321, height: 201) }}.background(\"#ffffff\")"), SIZE).shots(&[0., now]);
    let still = picture(false, 0.2);
    assert_ne!(still, picture(true, 0.2));
    assert_ne!(still, picture(true, 1.35));
}

#[test]
fn a_strip_of_grouped_bars_fits_the_shown_stack() {
    let strip = |kind: &str, visible: &str| open(&format!(r##"
        ChartPreview(type: .{kind}, x: [1704067200.0, 1704153600.0, 1704240000.0], visible: [{visible}], series: [
            ["id": "y0", "name": "Joined", "color": "#34C759", "values": [10.0, 50.0, 20.0]],
            ["id": "y1", "name": "Left", "color": "#FF3B30", "values": [20.0, 40.0, 10.0]],
            ["id": "y2", "name": "Banned", "color": "#2481CC", "values": [30.0, 25.0, 30.0]]
        ]).fillWidth()"##), [300., 48.]).shot();
    let [all, some] = [r#""y0", "y1", "y2""#, r#""y0", "y2""#].map(|visible| {
        let bars = strip("bars", visible);
        assert_eq!(bars, strip("stackedBars", visible), "{visible}");
        bars
    });
    assert_ne!(all, some);
}

#[test]
fn the_fills_of_an_area_chart_lie_below_all_its_lines() {
    let picture = open(r##"
        let days = [1704067200, 1704153600, 1704240000, 1704326400]
        let series = [
            ["id": "a", "name": "A", "color": "#00FF00", "darkColor": "#00FF00", "values": [53, 53, 53, 53]],
            ["id": "b", "name": "B", "color": "#FF0000", "darkColor": "#FF0000", "values": [100, 100, 100, 100]]
        ]
        ZStack { Chart(type: "area", series: series, x: days, header: false, animated: false).frame(width: 240, height: 160) }.frame(width: 240, height: 160)"##, [240., 160.]).shot();
    let color = |y: u32| picture.rgb(120., y.into()).map(i32::from);
    let line = (0..160).max_by_key(|&y| color(y)[1] - color(y)[0]).unwrap();
    assert!(color(line)[1] >= 240 && color(line)[0] <= 10, "{:?}", color(line));
    let below = color(line + 4);
    assert!(below[1] > below[0], "{below:?}");
}

const CARD: &str = r##"
    state kind = "KIND"
    state shift = 0.0
    state room = 320
    state tint = "#3497ED"
    state shown = [0.2, 0.8]
    state visible = ["a", "b"]
    on shift() { shift = 7.5 }
    on tint() { tint = "#AF52DE" }
    on room() { room = 170 }
    on shown() { shown = [0.4, 1.0] }
    on visible() { visible = ["b"] }
    on kind() { kind = "step" }
    ZStack(alignment: .topLeading) {
        ZStack(alignment: .topLeading) {
            let days = map(range(90), i => 1704067200 + i * 86400)
            let up = map(days, (d, i) => 100 + i * 3 + i * 37 % 41)
            let down = map(days, (d, i) => 400 - i + i * 53 % 29)
            let series = [["id": "a", "name": "A", "color": tint, "darkColor": tint, "values": up], ["id": "b", "name": "B", "color": "#FF9500", "darkColor": "#FF9500", "values": down]]
            VStack(spacing: 0, alignment: .leading) {
                Chart(type: kind, series: series, x: days, range: shown, visible: visible, dualAxis: kind == "line", animated: false).frame(width: 300, height: 180)
                ChartPreview(type: kind, series: series, x: days, range: shown, visible: visible, animated: false).frame(width: 300, height: 48)
            }.offset(x: shift, y: 0)
        }.frame(width: room, height: 240).clip()
    }.frame(width: 320, height: 240, alignment: .topLeading)"##;

fn card(kind: &str, before: &[&str]) -> Shown {
    let mut shown = open(&CARD.replace("KIND", kind), [320., 240.]);
    for change in before {
        shown.send(change, &[]);
    }
    shown.at(0.1).shot();
    shown
}

#[test]
fn a_chart_follows_its_place_its_range_its_color_and_its_series() {
    let changes = ["shift", "tint", "room", "shown", "visible", "kind"];
    for kind in ["line", "area", "stackedBars"] {
        let mut earlier = card(kind, &[]).at(5.).shot();
        for count in 0..changes.len() {
            let mut changed = card(kind, &changes[..count]);
            changed.send(changes[count], &[]).shot();
            let shot = changed.at(5.).shot();
            assert_eq!(shot, card(kind, &changes[..=count]).at(5.).shot(), "{kind} {}", changes[count]);
            assert_ne!(shot, earlier, "{kind} {}", changes[count]);
            earlier = shot;
        }
    }
}

#[test]
fn a_chart_follows_the_pointer_and_the_theme() {
    let changes: [fn(&mut Shown); 2] = [|shown| { shown.hover(160., 130.); }, |shown| { shown.dark(true); }];
    for kind in ["line", "bars", "stackedBars"] {
        let plain = card(kind, &[]).at(5.).shot();
        for (index, change) in changes.into_iter().enumerate() {
            let mut changed = card(kind, &[]);
            change(&mut changed);
            changed.shot();
            let mut fresh = open(&CARD.replace("KIND", kind), [320., 240.]);
            change(&mut fresh);
            let shot = changed.at(5.).shot();
            assert_eq!(shot, fresh.at(5.).shot(), "{kind} {index}");
            assert_ne!(shot, plain, "{kind} {index}");
        }
    }
}

#[test]
fn a_chart_follows_the_scale_of_its_window() {
    for kind in ["line", "bars", "stackedBars"] {
        let mut changed = card(kind, &[]);
        changed.window = Capture::open(320., 240., 2.).unwrap();
        changed.measure = DesktopMeasurer::new(2.);
        changed.surface.grid.backing = 2.;
        let mut fresh = Shown::open(&CARD.replace("KIND", kind), 320., 240., 2.);
        assert_eq!(changed.at(5.).shot(), fresh.at(5.).shot(), "{kind}");
    }
}

fn pie(items: [&str; 3], [dark, right_to_left]: [bool; 2]) -> Shown {
    let source = format!("state items = [{}]\nZStack {{ PieChart(items, text: \"\").lineWidth(1).borderColor(.background).color(.text).tint(.white).frame(width: 300, height: 200) }}.background(.background)", items.join(", "));
    let mut shown = Shown::directed(&compiled(&source, Trust::App), [300., 200.], 2., 0., Trust::App, right_to_left);
    shown.dark(dark).shot();
    shown.at(3.).shot();
    shown
}

fn hovered(shown: &mut Shown, now: f64, [x, y]: [f64; 2]) -> Shot {
    shown.at(now).hover(x, y).shot();
    shown.shots(&[now + 0.05, now + 1., now + 2.])
}

const A: &str = "[\"id\": \"a\", \"count\": 1, \"color\": \"#ff3b30\"";
const B: &str = "[\"id\": \"b\", \"count\": 1, \"color\": \"#34c759\"";
const C: &str = "[\"id\": \"c\", \"count\": 1, \"color\": \"#007aff\"]";

#[test]
fn a_badge_follows_the_pointer_from_sector_to_sector_and_goes_over_one_without_a_badge() {
    let [on_a, on_b, on_c] = [[172., 160.], [117., 44.], [202., 70.]];
    let first = format!("{A}, \"badge\": [[\"text\": \"33%\", \"weight\": \"medium\"], \"  \", [\"text\": \"1.2 GB\", \"weight\": \"bold\", \"color\": \"#ff3b30\"]]]");
    let second = format!("{B}, \"badge\": [[\"text\": \"33%\", \"weight\": \"medium\"], \"  \", [\"text\": \"900 MB\", \"weight\": \"bold\", \"color\": \"#2481cc\", \"size\": 16]]]");
    let (badges, plain) = ([&*first, &*second, C], [format!("{A}]"), format!("{B}]"), C.to_owned()]);
    let plain = plain.each_ref().map(|item| &**item);
    let mut looks = Vec::new();
    for look in [[false, false], [false, true], [true, false], [true, true]] {
        let mut shown = pie(badges, look);
        for (step, place) in [on_a, on_b, on_c, on_a].into_iter().enumerate() {
            let shot = hovered(&mut shown, 4. + 3. * step as f64, place);
            assert_eq!(shot, hovered(&mut pie(badges, look), 4., place), "{look:?} {place:?}");
            assert_eq!(shot == hovered(&mut pie(plain, look), 4., place), place == on_c, "{look:?} {place:?}");
            looks.push(shot);
        }
    }
    assert_ne!(looks[0], looks[8]);
}

#[test]
fn a_sector_scatters_its_picture() {
    let marked = format!("{A}, \"particle\": \"mark\"]");
    let (plain, second) = (format!("{A}]"), format!("{B}]"));
    let shot = |item: &str, color: [u8; 4], dark: bool| {
        let pictures = Pictures::new().bitmap("mark", [16, 16], 1., |_, _| color);
        pictures.show();
        pie([item, &second, C], [dark, false]).at(5.).shot()
    };
    for dark in [false, true] {
        let [yellow, white] = [[255, 230, 0, 255], [255; 4]].map(|color| shot(&marked, color, dark));
        assert_ne!(yellow, shot(&plain, [255; 4], dark), "{dark}");
        assert_ne!(yellow, white, "{dark}");
    }
}
