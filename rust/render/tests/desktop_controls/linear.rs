use crate::{
    desktop_input::{Host, Screen, near},
    pointer::surface,
};
use loom_motion::{Curve, Rect};
use loom_runtime::{
    display::{Effect, LineLoop, Playing, Step},
    layout::{box_model::Size, tree::Kind},
    model::Frame,
    page::Surface,
    session::{Event, Input},
};

const FRAME: f64 = 1. / 60.;
const LINEAR: &str = r#".animation(duration: 0.2, curve: "linear")"#;
const TALL: &str = ".frame(width: width, height: 4)";
const DOT: Size = Size { width: 12., height: 12. };

struct Bar {
    container: Frame,
    progress: Frame,
    fetching: Frame,
    preview: Option<Frame>,
    ranges: Vec<Frame>,
    wait: Option<f64>,
}

fn frame(rect: &Rect) -> Frame {
    Frame { x: rect.min_x(), y: rect.min_y(), width: rect.width(), height: rect.height() }
}

fn at(x: f64, y: f64, width: f64, height: f64) -> Frame {
    Frame { x, y, width, height }
}

fn open_in(slider: &str, state: &str, surface: Surface) -> Screen {
    let source = format!(
        r#"
        state at = 0.25
        {state}
        VStack(spacing: 0) {{ {slider}.frame(width: 200, height: 40).id("bar").onChange {{ at = newValue; emit("change", newValue) }} }}"#
    );
    Screen::open(&source, surface)
}

fn open(slider: &str) -> Screen {
    open_in(slider, "", surface(200., 40.))
}

fn bar(options: &str, modifiers: &str) -> String {
    format!("Slider(at, min: 0, max: 1, lineWidth: 4).linear({options}){modifiers}")
}

fn storage(size: &str, animation: &str, surface: Surface) -> Screen {
    let source = format!(
        r#"
        state progress = 0.2
        state width = 200
        state gone = false
        component StorageUsageBar(width, progress) {{
            Slider(progress, lineWidth: 4).linear(["round": true]).tint("accent@0.8").background("accent@0.2")
                {size}{animation}
                .layoutDirection(.leftToRight).hitThrough().accessibility(role: "none").id("usageProgress")
        }}
        VStack(spacing: 0) {{ StorageUsageBar(width: width, progress: progress).hidden(gone) }}.opacity(0.9)"#
    );
    Screen::open(&source, surface)
}

fn glides() -> Screen {
    storage(TALL, LINEAR, surface(200., 40.))
}

fn scrolled(slider: &str) -> Screen {
    let source = format!(
        r#"
        state progress = 0.2
        VStack(spacing: 0) {{
            ScrollView {{
                VStack(spacing: 0) {{
                    Rect().frame(width: 200, height: 60)
                    {slider}
                    Rect().frame(width: 200, height: 200)
                }}
            }}.frame(width: 200, height: 40).id("page")
        }}"#
    );
    Screen::open(&source, surface(200., 40.))
}

impl Screen {
    fn slider_row(&self) -> usize {
        self.page.session().instances().iter().position(|node| node.kind == Kind::Slider as u8).unwrap()
    }

    fn linear(&self) -> Option<Bar> {
        let identity = self.page.session().instances()[self.slider_row()].identity;
        let shown = self.page.snapshot().unwrap();
        let (parts, ranges, wait) = shown.display.drawing().unwrap().linear_bar(identity)?;
        Some(Bar {
            container: frame(&parts.container),
            progress: frame(&parts.progress),
            fetching: frame(&parts.fetching),
            preview: parts.preview.as_ref().map(frame),
            ranges: ranges.iter().map(frame).collect(),
            wait,
        })
    }

    fn bar(&self) -> Bar {
        self.linear().unwrap()
    }

    fn progress(&self) -> f64 {
        self.bar().progress.width
    }

    fn wait(&self) -> Option<f64> {
        self.bar().wait
    }

    fn scrubber(&self) -> Option<Frame> {
        let shown = self.page.snapshot().unwrap();
        let element = shown.layout.element(self.slider_row()).unwrap();
        shown.display.drawing().unwrap().scrubber_frame(element, DOT)
    }

    fn bar_and_scrubber(&mut self, time: f64) -> [f64; 2] {
        self.frame_at(time);
        [self.progress().round(), self.scrubber().unwrap().x.round()]
    }

    fn check_bar(&mut self, time: f64, width: f64, moves: bool) {
        self.frame_at(time);
        let shown = self.progress();
        assert!(near(shown, width, 1.), "{shown} is not {width} at {time}");
        assert_eq!(self.wait(), moves.then_some(FRAME), "at {time}");
    }

    fn bar_changes(&self) -> Vec<f64> {
        self.events.iter().map(|event| event.strip_prefix("change ").unwrap().parse().unwrap()).collect()
    }

    fn scroll_to(&mut self, y: f64) {
        let by = self.offset("page").y - y;
        self.scroll(crate::desktop_input::at(100., 20.), 0., by, true);
        assert_eq!(self.offset("page").y, y);
    }

    fn set_clock(&mut self, clock: &[(&str, Input<'_>)]) {
        self.set("clock", Input::Record(clock));
    }

    fn width_at(&mut self, time: f64) -> f64 {
        self.frame_at(time);
        self.progress()
    }
}

#[test]
fn every_option_gives_the_rectangles_of_loom_ui() {
    let screen = open(&bar("[:]", ""));
    let plain = screen.bar();
    assert_eq!(plain.container, at(0., 36., 200., 4.));
    assert_eq!(plain.progress, at(0., 0., 50., 4.));
    assert_eq!(plain.fetching.width, 0.);
    assert!(plain.ranges.is_empty() && plain.preview.is_none() && screen.scrubber().is_none());
    assert_eq!(plain.wait, None);
    assert_eq!(open(&bar(r#"["align": "top"]"#, "")).bar().container.y, 0.);
    let padded = open(&bar(r#"["align": "center"]"#, ".padding(leading: 20, trailing: 30)")).bar();
    assert_eq!(padded.container, at(20., 18., 150., 4.));
    assert_eq!(padded.progress.width, 37.);
    let loaded = open(&bar(r#"["fetching": 0.5, "ranges": [[0.2, 0.8], [0.9, 1]], "preview": 0.6]"#, "")).bar();
    assert_eq!(loaded.fetching, at(0., 0., 100., 4.));
    assert_eq!(loaded.ranges.iter().map(|range| range.x).collect::<Vec<_>>(), [40.]);
    assert!(near(loaded.ranges[0].width, 120., 1e-9));
    assert_eq!(loaded.preview, Some(at(0., 0., 120., 4.)));
    assert_eq!(open(&bar(r#"["preview": 0.2]"#, "")).bar().preview, None);
    assert_eq!(open(r#"Slider(0, min: 0, max: 1, lineWidth: 4).linear(["minimum": true])"#).progress(), 4.);
}

#[test]
fn round_and_radius_set_the_corners() {
    let radii = |options: &str| {
        let screen = open(&bar(options, ""));
        let shown = screen.page.snapshot().unwrap();
        let commands = &shown.display.drawing().unwrap().commands;
        let track = commands.iter().find_map(|command| match command.step {
            Step::Group { effect: Effect::Clip(shell), .. } if shell.frame.height == 4. => Some(shell.radii[0]),
            _ => None,
        });
        let progress = screen.fills().iter().find(|(shell, _)| shell.frame.width == 50.).map(|(shell, _)| shell.radii[0]);
        [track.unwrap(), progress.unwrap()]
    };
    assert_eq!(radii("[:]"), [0., 0.]);
    assert_eq!(radii(r#"["round": true]"#), [2., 2.]);
    assert_eq!(radii(r#"["round": true, "radius": 1]"#), [2., 1.]);
}

#[test]
fn the_scrubber_stays_inside_the_bar_except_while_it_plays() {
    let scrubber = |value: u8, playback: &str| {
        open(&format!(r#"Slider({value}, min: 0, max: 1, lineWidth: 4).linear(["scrubber": "dot"]){playback}"#)).scrubber().unwrap()
    };
    assert_eq!(scrubber(0, ""), at(0., 14., 12., 12.));
    assert_eq!(scrubber(1, "").x, 188.);
    assert_eq!(scrubber(1, r#".playback(["duration": 10, "speed": 0])"#).x, -6.);
}

#[test]
fn the_scrubber_follows_the_image_name_including_an_empty_one() {
    use loom_render::{geometry::Affine, page_images::{ImageAsset, PageImages}};

    let mut screen = open_in(&bar(r#"["scrubber": icon]"#, ""), r#"state icon = "dot""#, surface(200., 40.));
    let mut images = PageImages::default();
    for icon in ["dot", "next", "", "missing", "dot"] {
        screen.set("icon", Input::Text(icon));
        screen.settle();
        let page = screen.page.snapshot().unwrap();
        let mut names = Vec::new();
        images.prepare(&page, Affine::IDENTITY, |request| {
            names.push(request.name.to_string());
            let asset = ImageAsset { handle: 1, size: DOT, tint: request.tint_rgba, time: 0., grows: 1., viewport: None };
            Ok((request.name != "missing").then_some(asset))
        }).unwrap();
        let mut pictures = images.placed_pictures().flatten();
        if icon.is_empty() {
            assert!(names.is_empty());
        } else {
            assert_eq!(names, [icon]);
            if icon != "missing" {
                assert_eq!(pictures.next().unwrap().shape.frame, at(44., 14., 12., 12.));
            }
        }
        assert!(pictures.next().is_none());
    }
}

#[test]
fn changing_the_paint_alone_updates_all_four_parts_of_the_bar() {
    let options = r#"["fetching": 0.9, "preview": 0.6, "fetchingColor": fetched, "previewColor": preview]"#;
    let state = r##"state ink = "#ff0000"
        state track = "#00ff00"
        state fetched = "#0000ff"
        state preview = "#ffffff""##;
    let mut screen = open_in(&bar(options, ".tint(ink).background(track)"), state, surface(200., 40.));
    let colors = |screen: &Screen| screen.fills().into_iter().map(|(_, color)| color).collect::<Vec<_>>();
    let red = [1., 0., 0., 1.];
    let green = [0., 1., 0., 1.];
    let blue = [0., 0., 1., 1.];
    let white = [1.; 4];
    assert_eq!(colors(&screen), [green, blue, white, red]);
    screen.set("track", Input::Text("#ff0000"));
    screen.set("fetched", Input::Text("#00ff00"));
    screen.set("preview", Input::Text("#0000ff"));
    screen.set("ink", Input::Text("#ffffff"));
    assert_eq!(colors(&screen), [red, green, blue, white]);
}

#[test]
fn right_to_left_the_bar_is_mirrored() {
    let colored = bar(r#"["align": "center"]"#, ".tint(.red).background(.blue)");
    let mut screen = open_in(&colored, "", Surface { right_to_left: true, ..surface(200., 40.) });
    assert_eq!(screen.bar().progress, at(0., 0., 50., 4.));
    let mut plain = open(&colored).picture();
    plain.pixels.chunks_mut(200).for_each(<[_]>::reverse);
    assert_eq!(screen.picture(), plain);
    screen.click(50., 20.);
    assert_eq!(screen.bar_changes(), [0.75]);
}

#[test]
fn leaving_the_linear_track_resets_its_playback_clock() {
    let mut screen = open_in(&bar("options", r#".playback(["duration": 100])"#), "state options = [:]", surface(200., 40.));
    assert_eq!(screen.width_at(5.), 10.);
    screen.set("options", Input::Null);
    screen.frame_at(10.);
    assert!(screen.linear().is_none());
    screen.set_at(30., "options", Input::Record(&[]));
    assert_eq!(screen.width_at(30.), 0.);
}

#[test]
fn playback_follows_the_media_clock_speed_and_seek_and_stops_at_its_end() {
    use Input::{Double, Int, Null};
    let clock = r#"state clock = ["duration": 100, "begin": 990, "offset": 10, "seek": 1]"#;
    let mut screen = open_in(&bar("[:]", ".playback(clock)"), clock, surface(200., 40.));
    screen.page.align_media(1000.);
    screen.surface.resources += 1;
    let duration = ("duration", Int(100));
    let begin = |at| ("begin", Int(at));
    let offset = |by| ("offset", Double(by));
    let seek = |at| ("seek", Int(at));
    assert_eq!(screen.width_at(0.), 40.);
    assert_eq!(screen.width_at(29.95), 99.);
    screen.set_clock(&[duration, begin(990), offset(10.15), seek(1)]);
    assert_eq!(screen.width_at(29.95), 99.);
    screen.set_clock(&[duration, begin(990), offset(10.15), seek(2)]);
    assert_eq!(screen.width_at(29.95), 100.);
    screen.set_clock(&[duration, begin(1030), offset(20.), ("speed", Int(2)), seek(3)]);
    assert_eq!(screen.width_at(40.), 80.);
    assert_eq!(screen.width_at(500.), 200.);
    assert_eq!(screen.width_at(501.), 200.);
    screen.set_clock(&[duration, offset(25.), ("speed", Int(0))]);
    assert_eq!(screen.width_at(502.), 50.);
    assert_eq!(screen.width_at(600.), 50.);
    screen.set("clock", Null);
    assert_eq!(screen.width_at(601.), 50.);
}

#[test]
fn resizing_a_bar_without_a_begin_keeps_its_clock_even_after_it_finishes() {
    let source = r#"
        state progress = 0
        Slider(progress, lineWidth: 4).linear([:]).playback(["duration": 30])
            .fillWidth().frame(height: 20).id("bar")"#;
    let mut screen = Screen::open(source, surface(200., 20.));
    assert_eq!(screen.width_at(0.), 0.);
    assert_eq!(screen.width_at(6.), 40.);
    screen.surface.viewport.width = 300.;
    assert_eq!(screen.width_at(10.), 100.);
    assert!(screen.wait().is_some());
    for (time, value) in [(31., 0.9), (32., 1.)] {
        screen.set_at(time, "progress", Input::Double(value));
        assert_eq!(screen.width_at(time), 300.);
        assert_eq!(screen.wait(), None);
    }
}

impl Screen {
    fn line(&self) -> Option<(usize, std::sync::Arc<LineLoop>)> {
        let shown = self.page.snapshot().unwrap();
        let scene = shown.display.drawing().unwrap();
        (0..scene.commands.len()).find_map(|at| match scene.playing_at(at) {
            Some((_, _, Playing::Line(line))) => Some((at, line.clone())),
            _ => None,
        })
    }

    fn step(&self, at: usize) -> Step {
        self.page.snapshot().unwrap().display.drawing().unwrap().commands[at].step
    }

    fn page_wake(&self) -> Option<f64> {
        self.page.snapshot().unwrap().display.drawing().unwrap().wake
    }
}

#[test]
fn a_line_that_grows_in_the_window_shows_what_the_page_draws_at_that_moment() {
    for (options, playback) in [
        ("[:]", r#".playback(["duration": 9])"#),
        (r#"["round": true, "align": "center"]"#, r#".playback(["duration": 20, "speed": 2, "offset": 1])"#),
        (r#"["round": true, "radius": 0]"#, r#".playback(["duration": 9]).padding(leading: 7, trailing: 5)"#),
    ] {
        for backing in [1., 1.5, 2.] {
            let mut place = surface(200., 40.);
            place.grid.backing = backing;
            let mut screen = open_in(&bar(options, playback), "", place);
            screen.frame_at(1.);
            let (at, line) = screen.line().unwrap();
            let mut widths = Vec::new();
            for step in 0..200 {
                let later = f64::from(step) * 0.0513;
                screen.frame_at(1. + later);
                let shown = line.sample(later);
                assert_eq!(shown.step, screen.step(at), "{options} at {later}");
                let Step::Fill { shell, .. } = shown.step else { panic!() };
                assert!(shell.frame.width <= line.track.width);
                widths.push(shell.frame.width);
            }
            widths.dedup();
            assert!(widths.len() > 100, "{}", widths.len());
            assert_eq!((widths.last(), line.sample(20.).wait), (Some(&line.track.width), f64::INFINITY));
            assert!(screen.line().is_none() && screen.page_wake().is_none());
        }
    }
}

#[test]
fn a_page_with_a_growing_line_wakes_only_where_something_else_changes() {
    let mut screen = open(&bar(r#"["ranges": [[0.2, 0.4]], "preview": 0.6]"#, r#".playback(["duration": 10])"#));
    for (time, wake) in [(1., 1.), (2., 2.), (4., 2.), (6., 4.), (9., 1.)] {
        screen.frame_at(time);
        assert!(screen.line().is_some());
        assert!(near(screen.page_wake().unwrap(), wake, 1e-9), "{time}: {:?}", screen.page_wake());
        assert!(near(screen.wait().unwrap(), 0.05, 1e-9));
    }
    for (options, modifiers) in [
        (r#"["scrubber": "icon.videoPlayerScrubber"]"#, r#".playback(["duration": 10])"#),
        ("[:]", r#".playback(["duration": 10, "offset": 5, "speed": -1])"#),
    ] {
        let mut screen = open(&bar(options, modifiers));
        screen.frame_at(1.);
        assert!(screen.line().is_none(), "{options}");
        assert_eq!(screen.page_wake(), screen.wait());
    }
    let mut screen = open(&bar(r#"["ranges": [[0.45, 0.9]]]"#, r#".playback(["duration": 9, "offset": 4.05])"#));
    assert!(screen.bar().ranges.is_empty() && screen.page_wake().unwrap() <= 0.045);
    screen.frame_at(0.045);
    assert_eq!(screen.bar().ranges.len(), 1);
    let mut screen = open(&bar("[:]", r#".playback(["duration": 0.5])"#));
    screen.frame_at(0.1);
    assert_eq!(screen.line().unwrap().1.sample(0.).wait, 0.);
}

#[test]
fn a_line_that_stops_playing_glides_from_where_the_window_left_it() {
    let clock = r#"state clock = ["duration": 10]"#;
    let mut screen = open_in(&bar("[:]", &format!(".playback(clock){LINEAR}")), clock, surface(200., 40.));
    screen.frame_at(1.);
    assert!(screen.line().is_some());
    screen.set_at(6., "clock", Input::Null);
    assert_eq!(screen.progress(), 120.);
    screen.frame_at(6.1);
    assert_eq!(screen.progress(), 85.);
    screen.frame_at(6.3);
    assert_eq!(screen.progress(), 50.);

    let state = format!("{clock}\nstate icon = \"\"");
    let mut screen = open_in(&bar(r#"["scrubber": icon]"#, &format!(".playback(clock){LINEAR}")), &state, surface(200., 40.));
    screen.frame_at(1.);
    assert!(screen.line().is_some());
    screen.set_at(6., "clock", Input::Null);
    screen.set_at(6., "icon", Input::Text("dot"));
    assert_eq!(screen.bar_and_scrubber(6.), [120., 114.]);
    assert_eq!(screen.bar_and_scrubber(6.1), [85., 79.]);
    assert_eq!(screen.bar_and_scrubber(6.3), [50., 44.]);
}

#[test]
fn a_playing_bar_updates_the_ranges_and_preview_when_its_value_changes() {
    let mut screen = open(&bar(r#"["ranges": [[0, 0.3]], "preview": 0.5]"#, r#".playback(["duration": 100])"#));
    for (time, ranges, preview) in [(10., 1, true), (20., 1, true), (40., 0, true), (45., 0, true), (60., 0, false)] {
        screen.set_at(time, "at", Input::Double(time / 100.));
        assert_eq!(screen.width_at(time), time * 2.);
        let shown = screen.bar();
        assert_eq!(shown.ranges.len(), ranges);
        assert_eq!(shown.preview.is_some(), preview);
    }
}

#[test]
fn a_paused_bar_keeps_its_offset_when_it_comes_back_on_screen() {
    let mut screen = scrolled(r#"
        Slider(0.8, lineWidth: 4).linear([:]).playback(["duration": 1000, "offset": 100, "speed": 0])
            .frame(width: 200, height: 40).id("bar")"#);
    for (time, offset) in [(1., 60.), (10., 100.), (90., 60.)] {
        screen.scroll_to(offset);
        assert_eq!(screen.width_at(time), 20.);
        assert_eq!(screen.wait(), None);
    }
}

#[test]
fn only_a_playing_bar_on_screen_asks_for_frames() {
    let mut playing = open(&bar("[:]", r#".playback(["duration": 100])"#));
    assert!(near(playing.wait().unwrap(), 0.5, 1e-9));
    playing.surface.grid.backing = 2.;
    playing.frame_at(1.);
    assert!(near(playing.wait().unwrap(), 0.25, 1e-9));
    playing.frame_at(200.);
    assert_eq!(playing.wait(), None);
    assert_eq!(open(&bar("[:]", r#".playback(["duration": 100, "speed": 0])"#)).wait(), None);

    let slider = r#"Slider(0, min: 0, max: 1, lineWidth: 4).linear([:]).playback(["duration": 100]).frame(width: 200, height: 40).id("bar")"#;
    let mut screen = scrolled(slider);
    assert_eq!(screen.wait(), None);
    screen.frame_at(10.);
    for (offset, plays) in [(20., false), (21., true), (30., true), (99., true), (100., false), (120., false)] {
        screen.scroll_to(offset);
        screen.frame_at(10.);
        assert_eq!(screen.wait().is_some(), plays, "{offset}");
        assert_eq!(screen.progress(), 20.);
    }
}

#[test]
fn a_drag_holds_a_playing_bar_under_the_pointer_until_the_release() {
    let mut screen = open(&bar(r#"["live": false]"#, r#".playback(["duration": 100, "begin": 0, "speed": 0]).padding(h: 50)"#));
    assert_eq!(screen.progress(), 0.);
    screen.down(100., 20.);
    screen.frame();
    assert_eq!(screen.progress(), 50.);
    screen.drag_to(125., 20.);
    screen.frame();
    assert_eq!(screen.progress(), 75.);
    assert_eq!(screen.wait(), None);
    assert!(screen.bar_changes().is_empty());
    screen.up(125., 20.);
    screen.frame();
    assert_eq!(screen.bar_changes(), [0.75]);
    assert_eq!(screen.progress(), 0.);
}

#[test]
fn the_bar_of_the_storage_page_glides_to_its_new_length() {
    let mut screen = glides();
    screen.check_bar(0.5, 40., false);
    screen.set_at(1., "progress", Input::Double(0.8));
    screen.check_bar(1., 40., true);
    screen.check_bar(1.1, 100., true);
    screen.check_bar(1.119, 111., true);
    assert_eq!(screen.progress(), 111.);
    screen.check_bar(1.3, 160., false);
    assert_eq!(screen.progress(), 160.);
}

#[test]
fn a_change_in_the_middle_starts_from_the_shown_length() {
    let mut screen = glides();
    screen.set_at(1., "progress", Input::Double(0.8));
    screen.frame_at(1.);
    screen.check_bar(1.05, 70., true);
    screen.set_at(1.1, "progress", Input::Double(0.2));
    screen.check_bar(1.1, 100., true);
    screen.check_bar(1.2, 70., true);
    screen.check_bar(1.4, 40., false);
}

#[test]
fn a_bar_that_also_gets_another_width_glides_once_to_its_final_length() {
    let mut screen = glides();
    let both = [Event::Set(screen.slot("progress"), Input::Double(0.8)), Event::Set(screen.slot("width"), Input::Int(100))];
    screen.surface.now = 1.;
    screen.page.step(&both, &[], screen.surface, &mut Host).unwrap();
    screen.check_bar(1., 40., true);
    screen.check_bar(1.1, 60., true);
    assert_eq!(screen.bar().container.width, 100.);
    screen.check_bar(1.3, 80., false);
    assert_eq!(screen.bar().container.width, 100.);
}

#[test]
fn an_animated_update_moves_a_bar_without_an_animation_of_its_own() {
    let mut screen = storage(TALL, "", surface(200., 40.));
    let events = [Event::Animate(Curve::named("linear", 0.2, 0.)), Event::Set(screen.slot("progress"), Input::Double(0.8))];
    screen.surface.now = 1.;
    screen.page.step(&events, &[], screen.surface, &mut Host).unwrap();
    screen.check_bar(1., 40., true);
    screen.check_bar(1.1, 100., true);
    screen.check_bar(1.3, 160., false);
    screen.set_at(2., "progress", Input::Double(0.5));
    screen.check_bar(2., 100., false);
}

#[test]
fn reduce_motion_a_picture_and_a_new_window_size_place_the_bar_at_once() {
    let room = surface(200., 40.);
    for room in [Surface { reduces_motion: true, ..room }, Surface { rests: true, ..room }] {
        let mut screen = storage(TALL, LINEAR, room);
        screen.set_at(1., "progress", Input::Double(0.8));
        screen.check_bar(1., 160., false);
    }
    let mut resized = storage(".fillWidth().frame(height: 4)", LINEAR, room);
    resized.surface.viewport.width = 100.;
    resized.frame_at(1.);
    assert_eq!(resized.progress(), 20.);
    assert_eq!(resized.wait(), None);
}

#[test]
fn a_bar_that_was_away_does_not_glide_when_it_comes_back() {
    let mut screen = glides();
    screen.set_at(1., "gone", Input::Bool(true));
    screen.frame_at(1.);
    let back = [Event::Set(screen.slot("gone"), Input::Bool(false)), Event::Set(screen.slot("progress"), Input::Double(0.8))];
    screen.surface.now = 2.;
    screen.page.step(&back, &[], screen.surface, &mut Host).unwrap();
    screen.check_bar(2., 160., false);
    screen.set_at(3., "progress", Input::Double(0.2));
    screen.check_bar(3., 160., true);
}

#[test]
fn a_pressed_bar_follows_the_pointer_without_a_glide() {
    let mut screen = open(&bar(r#"["live": false]"#, LINEAR));
    screen.set_at(1., "at", Input::Double(0.75));
    screen.frame_at(1.);
    screen.check_bar(1.1, 100., true);
    screen.down(40., 20.);
    screen.check_bar(1.1, 40., false);
    screen.drag_to(180., 20.);
    screen.check_bar(1.15, 180., false);
    screen.up(180., 20.);
    screen.check_bar(1.2, 180., false);
    assert_eq!(screen.bar_changes(), [0.9]);
}

#[test]
fn a_released_bar_whose_value_stays_goes_back_at_once() {
    let mut screen = open(&format!(r#"Slider(0.25, min: 0, max: 1, lineWidth: 4).linear(["live": false]){LINEAR}"#));
    screen.down(180., 20.);
    screen.check_bar(1., 180., false);
    screen.up(180., 20.);
    screen.check_bar(1.01, 50., false);
    assert_eq!(screen.bar_changes(), [0.9]);
}

#[test]
fn a_bar_that_stops_playing_glides_from_the_place_it_reached() {
    let slider = bar("[:]", &format!(".playback(clock){LINEAR}"));
    let mut screen = open_in(&slider, "state clock = null", surface(200., 40.));
    screen.set_at(1., "clock", Input::Record(&[("duration", Input::Int(100))]));
    screen.frame_at(1.);
    assert_eq!(screen.width_at(41.), 80.);
    screen.set("clock", Input::Null);
    screen.check_bar(41., 80., true);
    screen.check_bar(41.1, 65., true);
    screen.check_bar(41.3, 50., false);
}

#[test]
fn a_gliding_bar_out_of_sight_asks_for_no_frames() {
    let slider = format!(r#"Slider(progress, lineWidth: 4).linear([:]).frame(width: 200, height: 40).id("bar"){LINEAR}"#);
    let mut screen = scrolled(&slider);
    screen.set_at(1., "progress", Input::Double(0.8));
    for time in [1., 1.1] {
        screen.frame_at(time);
        assert_eq!(screen.wait(), None, "at {time}");
    }
    screen.now = 1.15;
    screen.scroll_to(60.);
    screen.check_bar(1.15, 130., true);
}

#[test]
fn the_scrubber_arrives_before_a_slow_bar() {
    let slider = bar(r#"["scrubber": "dot"]"#, r#".animation(duration: 1, curve: "linear")"#);
    let mut screen = open(&slider);
    assert_eq!(screen.bar_and_scrubber(0.), [50., 44.]);
    screen.set("at", Input::Double(0.75));
    assert_eq!(screen.bar_and_scrubber(0.), [50., 44.]);
    assert_eq!(screen.bar_and_scrubber(0.105), [60., 97.]);
    assert_eq!(screen.bar_and_scrubber(0.205), [70., 144.]);
    assert_eq!(screen.bar_and_scrubber(1.), [150., 144.]);
    assert_eq!(screen.wait(), None);
}

#[test]
fn a_scrubber_keeps_moving_after_a_quick_bar_and_turns_from_its_place() {
    let slider = bar(r#"["scrubber": "dot"]"#, r#".animation(duration: 0.1, curve: "linear")"#);
    let mut screen = open(&slider);
    screen.frame_at(0.);
    screen.set("at", Input::Double(1.));
    screen.frame_at(0.);
    assert_eq!(screen.bar_and_scrubber(0.1), [200., 116.]);
    assert_eq!(screen.wait(), Some(FRAME));
    screen.set("at", Input::Double(0.));
    assert_eq!(screen.bar_and_scrubber(0.1), [200., 116.]);
    assert_eq!(screen.bar_and_scrubber(0.2), [0., 58.]);
    assert_eq!(screen.bar_and_scrubber(0.3), [0., 0.]);
    assert_eq!(screen.wait(), None);
}

#[test]
fn arrow_keys_move_a_focused_bar() {
    let mut screen = open(r#"Slider(at, min: 0, max: 1, step: 0.25, lineWidth: 4).linear(["round": true])"#);
    screen.tab();
    for key in ["right", "right", "left"] {
        screen.key(key);
        screen.frame();
    }
    assert_eq!(screen.bar_changes(), [0.5, 0.75, 0.5]);
    assert_eq!(screen.progress(), 100.);
}

#[test]
fn a_slider_without_the_options_keeps_its_knob() {
    for slider in ["Slider(at, min: 0, max: 1, lineWidth: 4)", "Slider(at, min: 0, max: 1).linear([:])"] {
        assert!(open(slider).linear().is_none(), "{slider}");
    }
}

#[test]
fn a_playing_bar_follows_its_clock_into_another_buffered_range() {
    let mut screen = open(&bar(r#"["ranges": [[0, 0.3], [0.4, 0.8]], "preview": 0.5]"#, r#".playback(["duration": 100])"#));
    for (time, range, preview) in [(10., Some(0.), true), (35., None, true), (45., Some(80.), true), (60., Some(80.), false), (90., None, false)] {
        assert_eq!(screen.width_at(time), 2. * time);
        let shown = screen.bar();
        assert_eq!(shown.ranges.first().map(|frame| frame.x), range, "time {time}");
        assert_eq!(shown.ranges.len(), usize::from(range.is_some()), "time {time}");
        assert_eq!(shown.preview.is_some(), preview, "time {time}");
    }
}

#[test]
fn a_playing_bar_paints_the_buffered_range_at_the_media_time() {
    let mut screen = open(&bar(r##"["ranges": [[0, 0.3], [0.4, 0.8]], "preview": 0.5, "fetchingColor": "#0000ff", "previewColor": "#ffffff"]"##, r##".playback(["duration": 100]).tint("#ff0000").background("#00ff00")"##));
    assert_eq!(screen.width_at(45.), 90.);
    let picture = screen.picture();
    assert_eq!(picture.pixels[38 * picture.width + 120], [255, 0, 0, 255]);
}
