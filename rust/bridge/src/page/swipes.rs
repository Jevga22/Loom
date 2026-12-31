use super::{frame::Writer, input::*, interaction::scalar};
use loom_runtime::{
    controls::{
        Point,
        actions::Tap,
        batch::{Change, Input as Control, TimedInput},
        reveal::RowIcon,
        row_wheel::RowWheelEvent,
        swipe::Held,
        swipe_wheel::EventPhase,
    },
    display::RowHostState,
    identity::InstanceId,
    layout::tree::Kind,
    page::{Page, Scroll, Snapshot},
    session::{Input, Session},
};

#[derive(Default, PartialEq)]
pub(super) struct Swipes {
    pub rows: Vec<RowHostState>,
    pub held: Option<Held>,
}

pub(super) fn swipes(page: &Page<'_>) -> Swipes {
    Swipes { rows: page.host_swipe_rows(), held: page.held_swipe() }
}

fn place(session: &Session<'_>, instance: u32) -> Option<(InstanceId, u32)> {
    session.instances().get(instance as usize).map(|i| (i.identity, i.node.0))
}

pub(super) struct KeyCall {
    control: (InstanceId, u32),
    does: KeyAct,
}

enum KeyAct {
    Press,
    Pick(i64),
    Adjust(bool),
}

pub(super) fn key_call(session: &Session<'_>, change: &Change) -> Option<KeyCall> {
    let (instance, does) = match *change {
        Change::Activate { instance, .. } => (instance, KeyAct::Press),
        Change::Pick { instance, index } => (instance, KeyAct::Pick(index.try_into().ok()?)),
        Change::Adjust { instance, direction } => (instance, KeyAct::Adjust(direction > 0)),
        _ => return None,
    };
    Some(KeyCall { control: place(session, instance)?, does })
}

pub(super) fn without_argument(control: (InstanceId, u32)) -> KeyCall {
    KeyCall { control, does: KeyAct::Press }
}

pub(super) fn write_keys(w: &mut Writer, calls: Vec<KeyCall>) -> Option<()> {
    w.count(calls.len())?;
    for KeyCall { control, does } in calls {
        w.open(3)?;
        w.place(control)?;
        match does {
            KeyAct::Press => w.byte(0)?,
            KeyAct::Pick(index) => w.whole(index)?,
            KeyAct::Adjust(up) => w.flag(up)?,
        }
    }
    Some(())
}

impl Writer {
    fn open(&mut self, count: usize) -> Option<()> {
        self.byte(6)?;
        self.count(count)
    }

    fn whole(&mut self, n: i64) -> Option<()> {
        self.byte(3)?;
        self.put(&n.to_le_bytes())
    }

    fn real(&mut self, n: f64) -> Option<()> {
        self.byte(4)?;
        self.floats(&[n])
    }

    fn flag(&mut self, on: bool) -> Option<()> {
        self.byte(if on { 2 } else { 1 })
    }

    fn place(&mut self, (identity, node): (InstanceId, u32)) -> Option<()> {
        self.whole(identity.0 as i64)?;
        self.whole(node.into())
    }
}

pub(super) fn write(w: &mut Writer, session: &Session<'_>, Swipes { rows, held }: &Swipes) -> Option<()> {
    let rows: Vec<_> = rows.iter().filter(|row| session.instances().iter().any(|i| i.identity == row.identity)).collect();
    w.count(2)?;
    w.open(rows.len())?;
    for row in rows {
        w.open(6)?;
        w.whole(row.identity.0 as i64)?;
        w.byte(5)?;
        w.string(&row.name)?;
        w.flag(row.active)?;
        w.flag(row.open)?;
        w.open(row.asks.len())?;
        for button in &row.asks {
            w.open(3)?;
            w.byte(5)?;
            w.string(&button.id)?;
            w.open(4)?;
            for component in button.color { w.real(component)?; }
            w.real(button.icon_side)?;
        }
        w.open(row.plays.len())?;
        for &index in &row.plays { w.whole(index as i64)?; }
    }
    match held {
        Some(Held::Row) => w.whole(0),
        Some(Held::Drag) => w.whole(1),
        Some(Held::View) => w.whole(2),
        None => w.byte(0),
    }
}

fn icon(row: Input<'_>) -> Option<Option<RowIcon>> {
    if matches!(row, Input::Null) {
        return Some(None);
    }
    let &[Input::Text(name), width, height, offset, Input::Bool(flipped)] = list(row)? else {
        return None;
    };
    let size = loom_motion::Size { width: scalar(width)?, height: scalar(height)? };
    Some(Some(RowIcon { name: name.into(), size, offset: scalar(offset)?, flipped }))
}

pub(super) fn wheel(page: &mut Page<'_>, event: &[Input<'_>], slide: Option<(u32, f64)>) -> Option<u8> {
    let &[
        x,
        y,
        dx,
        dy,
        phase,
        momentum,
        Input::Bool(horizontal_start),
        Input::Bool(inverted),
        Input::Bool(trailing),
        Input::Bool(leading),
        sampled,
    ] = event
    else {
        return None;
    };
    let point = match x {
        Input::Null => None,
        x => Some(Point { x: scalar(x)?, y: scalar(y)? }),
    };
    let answer = page.wheel_rows(RowWheelEvent {
        point,
        delta: Point { x: scalar(dx)?, y: scalar(dy)? },
        phase: EventPhase(integer(phase)?),
        momentum: EventPhase(integer(momentum)?),
        horizontal_start,
        inverted,
        refused: [trailing, leading],
        sampled: scalar(sampled)?,
    }, slide.map(|(instance, distance)| Scroll { instance, distance })).ok()?;
    let flags = [answer.used, answer.turns, answer.claims, answer.starts, answer.holds, answer.replays, answer.rests];
    Some(flags.into_iter().enumerate().fold(0, |bits, (at, on)| bits | u8::from(on) << at))
}

pub(super) fn write_settles(w: &mut Writer, page: Snapshot<'_, '_>, rows: Vec<loom_runtime::display::RowSettling>) -> Option<()> {
    for row in rows {
        w.floats(&[row.start, row.duration])?;
        w.count(row.offsets.len())?;
        w.floats(&row.offsets)?;
        let layout = page.layout;
        let media: Vec<_> = page.session.instances().iter().enumerate().filter(|(i, item)| {
            item.kind == Kind::Media as u8 && layout.element(*i).is_some_and(|e| e == row.element || layout.is_inside(e, row.element))
        }).map(|(_, item)| item.identity.0).collect();
        w.count(media.len())?;
        for identity in media {
            w.u64(identity)?;
        }
    }
    Some(())
}

pub(super) fn give_icons(live: &mut super::LivePage, icons: &[Input<'_>]) -> Option<()> {
    let icons = icons.iter().map(|&row| icon(row)).collect::<Option<Vec<_>>>()?;
    live.page.give_row_icons(icons, &mut live.metrics).ok()?;
    live.told_swipes.rows.iter_mut().for_each(|row| row.asks.clear());
    Some(())
}

pub(super) fn step_rows(live: &mut super::LivePage, now: f64) -> Option<()> {
    let steps = live.page.take_row_steps();
    let inputs: Vec<_> = steps.into_iter().map(|step| TimedInput { time: now, event: Control::StepRow(step) }).collect();
    step(live, now, &inputs)
}

pub(super) fn close_rows(live: &mut super::LivePage, now: f64, animated: bool, drops: bool) -> Option<bool> {
    let closes = live.page.can_close_rows();
    step(live, now, &[TimedInput { time: now, event: Control::CloseRows { animated, drops } }])?;
    if drops {
        live.page.drop_row_wheel();
    }
    Some(closes)
}

fn step(live: &mut super::LivePage, now: f64, inputs: &[TimedInput<'_>]) -> Option<()> {
    let surface = super::Surface { now, ..live.surface };
    live.page.step_inputs(&[], inputs, surface, &mut live.metrics, |_, _, _| Tap::default()).ok()?;
    live.surface = surface;
    Some(())
}

#[cfg(test)]
mod tests {
    use super::super::{queries::query, stage::{Reply, Stage, within}};
    use loom_runtime::session::Input::*;

    const PAGE: &str = r##"
        ZStack(alignment: .topLeading) {
            Rect().fill(.card).frame(width: 200, height: 62)
                .reveal(leading: [["id": "read", "title": "Read"]], trailing: [["id": "pin", "title": "Pin"], ["id": "archive", "title": "Archive", "fill": true]]) { emit("reveal", action) }.id("row")
        }.fillWidth().fillHeight()
    "##;
    const BEGAN: i64 = 1;
    const CHANGED: i64 = 4;
    const ENDED: i64 = 8;

    struct Row(Stage);

    impl Row {
        fn open() -> Self {
            Self(Stage::ready(PAGE))
        }

        fn wheel(&mut self, dx: f64, dy: f64, phase: i64, momentum: i64) -> (u8, Vec<String>) {
            self.0.time += 0.016;
            let [x, y] = [100., 31.].map(Double);
            let flags = query(self.0.id, &[Text("rowWheel"), x, y, Double(dx), Double(dy), Int(phase), Int(momentum), Bool(false), Bool(true), Bool(false), Bool(false), Double(self.0.time), Null, Double(0.)]).unwrap()[0];
            let emitted = if flags & 2 != 0 { Reply(&self.0.ask(&[Text("stepRows"), Double(self.0.time)])).emitted() } else { Vec::new() };
            (flags, emitted)
        }

        fn shown(&self) -> u8 {
            query(self.0.id, &[Text("openRow")]).unwrap()[0]
        }

        fn swipe(&mut self, distance: f64) -> Vec<String> {
            self.wheel(0., 0., BEGAN, 0);
            for _ in 0..10 {
                self.wheel(distance / 10., 0., CHANGED, 0);
                self.0.time += 0.05;
            }
            self.wheel(0., 0., ENDED, 0).1
        }
    }

    #[test]
    fn the_speed_of_a_swipe_is_taken_from_the_clock_of_its_events() {
        // The same short way, told as a flick and as a slow pull: only the flick opens the row.
        for (step, open) in [(0.016, 4), (0.2, 0)] {
            let mut row = Row::open();
            let mut emitted = Vec::new();
            for (at, (dx, phase)) in [(0., BEGAN), (-10., CHANGED), (-20., CHANGED), (-20., CHANGED), (0., ENDED)].into_iter().enumerate() {
                row.0.time += 0.3;
                let sampled = 100. + at as f64 * step;
                let flags = query(row.0.id, &[Text("rowWheel"), Double(100.), Double(31.), Double(dx), Double(0.), Int(phase), Int(0), Bool(false), Bool(true), Bool(false), Bool(false), Double(sampled), Null, Double(0.)]).unwrap()[0];
                if flags & 2 != 0 {
                    emitted.extend(Reply(&row.0.ask(&[Text("stepRows"), Double(row.0.time)])).emitted());
                }
            }
            assert!(emitted.is_empty(), "{emitted:?}");
            assert_eq!(row.shown() & 4, open, "{step}");
        }
    }

    #[test]
    fn closing_the_rows_cancels_a_drag_of_the_apps_own() {
        let mut row = Row(Stage::ready(&PAGE.replace(r#".reveal(leading: [["id": "read", "title": "Read"]], trailing: [["id": "pin", "title": "Pin"], ["id": "archive", "title": "Archive", "fill": true]]) { emit("reveal", action) }"#, r#".onSwipeDrag(trailing: true) { emit("drag", phase) }"#)));
        row.wheel(0., 0., BEGAN, 0);
        row.wheel(-20., 0., CHANGED, 0);
        assert_eq!(row.wheel(-20., 0., CHANGED, 0).1, ["drag changed"]);
        assert_eq!(row.shown(), 0);
        row.0.time += 0.016;
        assert_eq!(Reply(&row.0.ask(&[Text("closeRows"), Double(row.0.time), Bool(true), Bool(false)])).emitted(), ["drag cancelled"]);
    }

    /// Eight rows of 80 points in a 400 by 330 window, each with a drag of the app's own.
    fn dragged(sides: &str, content: &str) -> Row {
        let source = format!(r#"
            state rows = [1, 2, 3, 4, 5, 6, 7, 8]
            ScrollView {{
                List(spacing: 0) {{
                    for r in rows key r {{
                        VStack(spacing: 0, alignment: .leading) {{ {content} }}.frame(height: 80).fillWidth().background(.card).id("row\(r)")
                            .onSwipeDrag({sides}) {{ emit("drag", r, phase, progress, velocity, translation) }}
                    }}
                }}
            }}.fillWidth().fillHeight()
        "#);
        let mut stage = Stage::open(&source);
        stage.size = [400., 330.];
        stage.draw(0., &[]);
        Row(stage)
    }

    impl Row {
        fn drag(&mut self, at: [f64; 2], dx: f64, phase: i64, momentum: i64) -> (u8, Vec<Vec<String>>) {
            self.0.time += 0.016;
            let [x, y] = at.map(Double);
            let flags = query(self.0.id, &[Text("rowWheel"), x, y, Double(dx), Double(0.), Int(phase), Int(momentum), Bool(false), Bool(true), Bool(false), Bool(false), Double(self.0.time), Null, Double(0.)]).unwrap()[0];
            let emitted = if flags & 2 != 0 { Reply(&self.0.ask(&[Text("stepRows"), Double(self.0.time)])).emitted() } else { Vec::new() };
            (flags, emitted.iter().map(|event| event.split(' ').map(str::to_owned).collect()).collect())
        }

        fn pull(&mut self, at: [f64; 2], dx: f64, lift: bool) -> Vec<Vec<String>> {
            let mut events = self.drag(at, 0., BEGAN, 0).1;
            for _ in 0..3 {
                events.extend(self.drag(at, dx, CHANGED, 0).1);
            }
            if lift {
                events.extend(self.drag(at, 0., ENDED, 0).1);
            }
            self.0.time += 10.;
            events
        }
    }

    const ROW: [f64; 2] = [200., 40.];

    fn phases(events: &[Vec<String>]) -> Vec<&str> {
        events.iter().map(|event| event[2].as_str()).collect()
    }

    fn told(event: &[String], at: usize) -> f64 {
        event[at].parse().unwrap()
    }

    #[test]
    fn a_drag_of_the_apps_own_reports_signed_progress_and_leaves_the_row_in_place() {
        let mut row = dragged("leading: true, trailing: true", "");
        let events = row.pull(ROW, -40., false);
        assert_eq!(phases(&events), ["began", "changed", "changed", "changed"]);
        assert_eq!(events[0][1], "1");
        let last = events.last().unwrap();
        within(told(last, 5), -120., 0.5);
        within(told(last, 3), -120. / 400., 0.002);
        assert!(told(last, 4) < 0.);
        assert_eq!(crate::mac_display::painted_shifts(row.0.id), Vec::<f64>::new());
        assert_eq!(row.shown(), 0);
        let ended = row.drag(ROW, 0., ENDED, 0).1;
        assert_eq!(phases(&ended), ["ended"]);
        within(told(&ended[0], 3), -0.3, 0.002);
        let count: usize = [1, 8].into_iter().map(|momentum| {
            let (flags, events) = row.drag(ROW, -20. / f64::from(momentum), 0, i64::from(momentum));
            assert_eq!(flags & 1, 1, "{momentum}");
            events.len()
        }).sum();
        assert_eq!(count, 0);

        let events = dragged("leading: true, trailing: true", "").pull(ROW, 200., true);
        let changed: Vec<_> = events.iter().filter(|event| event[2] == "changed").collect();
        assert_eq!(told(changed.last().unwrap(), 3), 1.);
        assert!(told(changed[0], 3) > 0.);
        assert_eq!(phases(&events).last(), Some(&"ended"));
    }

    #[test]
    fn a_drag_of_the_apps_own_starts_only_on_an_allowed_side_and_never_over_a_strip() {
        let mut row = dragged("leading: true, trailing: false", "");
        assert!(row.pull(ROW, -40., true).is_empty());
        assert_eq!(phases(&row.pull(ROW, 40., true))[0], "began");

        // A vertical swipe reports nothing.
        let mut row = dragged("leading: true, trailing: true", "");
        for (dx, dy, phase) in [(0., 0., BEGAN), (2., -30., CHANGED), (0., -30., CHANGED), (0., 0., ENDED)] {
            assert_eq!(row.wheel(dx, dy, phase, 0).1, Vec::<String>::new());
        }

        let strip = r#"ScrollView(.horizontal) { HStack(spacing: 0) { for t in range(6) { Rect().fill(.red).frame(width: 150, height: 40) } } }.frame(width: 300, height: 40).id("strip")"#;
        let mut row = dragged("leading: true, trailing: true", strip);
        assert!(row.pull([150., 40.], -40., true).is_empty());
        assert_eq!(phases(&row.pull([350., 70.], -40., true))[0], "began");
    }

    #[test]
    fn a_row_that_closes_at_once_is_painted_back_in_its_place() {
        // Under Reduce Motion the lift ends the swipe in the same step, with no frame on the row's way back.
        let mut row = Row::open();
        row.0.reduces_motion = true;
        row.0.draw(row.0.time, &[]);
        row.0.page(|live| {
            live.surface.renders_frames = false;
            live.page.set_exits(loom_runtime::display::Exits::Hosted);
        });
        crate::page::motion_tests::hosted(row.0.id);
        row.swipe(-130.);
        assert!(crate::mac_display::painted_shifts(row.0.id).contains(&-130.));
        // Back to two points from the place, and let go.
        row.wheel(0., 0., BEGAN, 0);
        row.wheel(64., 0., CHANGED, 0);
        row.0.time += 0.05;
        row.wheel(64., 0., CHANGED, 0);
        assert!(crate::mac_display::painted_shifts(row.0.id).contains(&-2.));
        row.0.time += 0.05;
        row.wheel(0., 0., ENDED, 0);
        assert_eq!(row.shown(), 0);
        assert_eq!(crate::mac_display::painted_shifts(row.0.id), Vec::<f64>::new());
    }

    #[test]
    fn a_swipe_of_another_row_closes_the_open_one() {
        let two = PAGE.replace("ZStack(alignment: .topLeading) {", "ZStack(alignment: .topLeading) { VStack(alignment: .leading, spacing: 0) {")
            .replace(r#".id("row")"#, r#".id("row")
            Rect().fill(.card).frame(width: 200, height: 62).reveal(trailing: [["id": "pin"]]) { emit("reveal", action) } }"#);
        let mut row = Row(Stage::ready(&two));
        let rows = |row: &Row| row.0.page(|live| live.page.swiped_rows().iter().map(|r| r.motion.body().target).collect::<Vec<_>>());
        let swipe = |row: &mut Row, y: f64, step: f64| {
            for (dx, phase) in [(0., BEGAN), (step, CHANGED), (step, CHANGED), (step, CHANGED), (0., ENDED)] {
                row.0.time += 0.05;
                let flags = query(row.0.id, &[Text("rowWheel"), Double(100.), Double(y), Double(dx), Double(0.), Int(phase), Int(0), Bool(false), Bool(true), Bool(false), Bool(false), Double(row.0.time), Null, Double(0.)]).unwrap()[0];
                if flags & 2 != 0 {
                    row.0.ask(&[Text("stepRows"), Double(row.0.time)]);
                }
            }
        };
        swipe(&mut row, 31., -36.);
        assert_eq!(rows(&row).len(), 1);
        assert!(rows(&row)[0] != 0.);
        swipe(&mut row, 93., -20.);
        let targets = rows(&row);
        assert_eq!(targets.len(), 2, "the open row closes with its way instead of being dropped: {targets:?}");
        assert_eq!(targets.iter().filter(|&&target| target == 0.).count(), 1, "{targets:?}");
        row.0.time += 5.;
        row.0.ask(&[Text("stepRows"), Double(row.0.time)]);
        row.0.draw(row.0.time, &[]);
        assert_eq!(rows(&row).len(), 1);
    }

    #[test]
    fn an_open_row_says_whether_it_starts_swipes_at_its_sides_only() {
        for (page, edged) in [(PAGE.to_owned(), 0), (PAGE.replace("]) { emit", "], edge: 150) { emit"), 32)] {
            let mut row = Row(Stage::ready(&page));
            row.swipe(-130.);
            assert_eq!(row.shown() & 39, 1 | 2 | 4 | edged);
        }
    }

    #[test]
    fn a_wheel_swipe_opens_the_row_and_its_momentum_is_swallowed() {
        let mut row = Row::open();
        assert_eq!(row.shown(), 0);
        assert_eq!(row.wheel(0., 0., BEGAN, 0).0, 1 | 16);
        assert_eq!(row.wheel(-30., 0., CHANGED, 0).0, 1 | 2 | 4 | 8);
        assert_eq!(row.shown() & 15, 1 | 2 | 4 | 8);
        for _ in 0..4 {
            row.0.time += 0.05;
            row.wheel(-25., 0., CHANGED, 0);
        }
        row.0.time += 0.2;
        assert!(row.wheel(0., 0., ENDED, 0).1.is_empty());
        assert_eq!(row.shown() & 15, 1 | 2 | 4);
        assert_eq!(row.wheel(-20., 0., 0, BEGAN).0 & 3, 1);
    }

    #[test]
    fn a_vertical_swipe_is_left_to_the_list_and_closes_the_open_row() {
        let mut row = Row::open();
        assert_eq!(row.wheel(0., -12., BEGAN, 0).0 & 3, 0);
        row.swipe(-130.);
        assert_eq!(row.shown() & 7, 1 | 2 | 4);
        row.0.time += 1.;
        assert_eq!(row.wheel(0., -12., BEGAN, 0).0, 2);
        assert_eq!(row.shown() & 4, 0);
    }

    #[test]
    fn a_full_swipe_runs_the_first_action_and_clicks() {
        let mut row = Row::open();
        row.wheel(0., 0., BEGAN, 0);
        for _ in 0..8 {
            row.0.time += 0.05;
            row.wheel(-30., 0., CHANGED, 0);
        }
        assert_eq!(row.shown() & 16, 16);
        row.0.time += 0.2;
        assert_eq!(row.wheel(0., 0., ENDED, 0).1, ["reveal archive"]);
    }

    #[test]
    fn an_open_row_paints_its_titles_for_the_mac() {
        let mut row = Row::open();
        row.swipe(-130.);
        let painted = crate::mac_display::painted_names(row.0.id);
        for (kind, name) in [(9, "Pin"), (9, "Archive")] {
            assert!(painted.contains(&(kind, name.to_owned())), "{name} {painted:?}");
        }
    }

    fn asked(row: &Row, name: &str, question: &'static str, values: &[f64]) -> Vec<f64> {
        let at = row.0.instance(name) as usize;
        let steps = row.0.page(|live| {
            let instances = live.page.session().instances();
            let mut steps = Vec::new();
            let mut next = Some(at);
            while let Some(at) = next {
                let (node, parent) = (instances[at].node.0, instances[at].parent);
                let nth = instances[..at].iter().filter(|item| item.parent == parent && item.node.0 == node).count();
                steps.push([i64::from(node), nth as i64]);
                next = parent.map(|parent| parent as usize);
            }
            steps
        });
        let way: Vec<_> = steps.iter().rev().flat_map(|&[node, nth]| [Int(node), Int(nth), Null]).collect();
        let request: Vec<_> = [Text(question), List(&way)].into_iter().chain(values.iter().map(|&value| Double(value))).collect();
        let answer = query(row.0.id, &request).unwrap();
        answer.chunks_exact(8).map(|bytes| f64::from_le_bytes(bytes.try_into().unwrap())).collect()
    }

    #[test]
    fn the_place_of_a_view_in_a_scrolled_list_of_a_swiped_row_leads_back_to_its_point() {
        let listed = PAGE.replace("Rect().fill(.card)", r#"ZStack { ScrollView { VStack(spacing: 0) { Rect().frame(width: 40, height: 40); Rect().frame(width: 40, height: 20).id("deep"); Rect().frame(width: 40, height: 80) } }.frame(width: 100, height: 62).id("list") }"#);
        let mut row = Row(Stage::ready(&listed));
        let unscrolled = asked(&row, "deep", "elementPlace", &[]);
        let list = row.0.instance("list");
        row.0.page(|live| { live.page.step(&[], &[loom_runtime::page::Scroll { instance: list, distance: 30. }], live.surface, &mut live.metrics).unwrap(); });
        row.wheel(0., 0., BEGAN, 0);
        row.wheel(-40., 0., CHANGED, 0);
        row.wheel(-40., 0., CHANGED, 0);
        let identity = loom_runtime::identity::InstanceId(row.0.identity("row"));
        let offset = row.0.page(|live| live.page.swiped_place(identity).unwrap().0);
        let place = asked(&row, "deep", "elementPlace", &[]);
        assert!(offset != 0. && (place[4] - unscrolled[4] - offset).abs() < 1e-9 && (place[5] - unscrolled[5] + 30.).abs() < 1e-9, "{offset} {unscrolled:?} {place:?}");
        let screen = [place[0] * 7. + place[2] * 9. + place[4], place[1] * 7. + place[3] * 9. + place[5]];
        let back = asked(&row, "deep", "elementPoint", &screen);
        assert!((back[0] - 7.).abs() < 1e-9 && (back[1] - 9.).abs() < 1e-9, "{back:?}");
    }

    #[test]
    fn a_point_is_told_inside_a_swiped_row_and_beside_it() {
        let two = PAGE.replace("ZStack(alignment: .topLeading) {", "ZStack(alignment: .topLeading) { VStack(alignment: .leading, spacing: 0) {")
            .replace("Rect().fill(.card)", r#"ZStack { Rect().frame(width: 40, height: 20).id("leaf") }"#)
            .replace(r#".id("row")"#, r#".id("row")
            Rect().fill(.card).frame(width: 200, height: 62).id("still") }"#);
        let mut row = Row(Stage::ready(&two));
        let local = |row: &Row, name: &str, point: [f64; 2]| asked(row, name, "elementPoint", &point);
        let identity = loom_runtime::identity::InstanceId(row.0.identity("row"));
        let moved = |row: &Row| row.0.page(|live| live.page.swiped_place(identity).unwrap().0);
        let shown = |row: &Row| [("row", [50., 20.]), ("leaf", [90., 30.]), ("still", [50., 80.])].map(|(name, point)| local(row, name, point));
        let resting = shown(&row);
        let after = |offset: f64| [[resting[0][0] - offset, resting[0][1]], [resting[1][0] - offset, resting[1][1]], [resting[2][0], resting[2][1]]];
        let same = |row: &Row, offset: f64| {
            for (got, wanted) in shown(row).iter().zip(after(offset)) {
                assert!((got[0] - wanted[0]).abs() < 1e-9 && (got[1] - wanted[1]).abs() < 1e-9, "{offset}: {got:?} {wanted:?}");
            }
        };
        row.wheel(0., 0., BEGAN, 0);
        row.wheel(-40., 0., CHANGED, 0);
        row.wheel(-40., 0., CHANGED, 0);
        let held = moved(&row);
        assert!(held != 0.);
        same(&row, held);
        row.0.time += 0.2;
        row.wheel(0., 0., ENDED, 0);
        row.0.time += 1. / 60.;
        row.0.draw(row.0.time, &[]);
        let returning = moved(&row);
        assert!(returning != 0. && returning != held, "{held} {returning}");
        same(&row, returning);
    }

    #[test]
    fn a_click_on_a_button_of_the_open_row_runs_it() {
        let mut row = Row::open();
        row.swipe(-130.);
        row.0.time += 2.;
        row.0.draw(row.0.time, &[]);
        let on = |x, y| query(row.0.id, &[Text("onOpenRow"), Double(x), Double(y), Null, Double(0.)]).unwrap()[0];
        assert_eq!([on(110., 31.), on(110., 150.)], [1, 0]);
        let emitted: Vec<_> = [row.0.press([110., 31.]), row.0.release([110., 31.])].concat();
        assert_eq!(emitted, ["reveal pin"]);
    }

    #[test]
    fn a_let_go_row_is_handed_to_the_host_once_and_asks_for_no_frames() {
        let mut row = Row::open();
        // As on a Mac: the window draws no frames of its own, and the host plays the loops.
        row.0.page(|live| {
            live.surface.renders_frames = false;
            live.page.set_exits(loom_runtime::display::Exits::Hosted);
        });
        crate::page::motion_tests::hosted(row.0.id);
        row.swipe(-60.);
        let motion = || {
            let answer = crate::page::motion(row.0.id);
            let bytes = crate::find::<Vec<u8>>(answer.id).unwrap().to_vec();
            assert!(crate::free(answer.id));
            (bytes[0] & 1, f64::from_le_bytes(bytes[1..9].try_into().unwrap()), bytes[0] >> 7)
        };
        let (moving, due, cleans_up) = motion();
        assert_eq!((moving, cleans_up), (0, 1), "{due}");
        assert!(due > row.0.time + 0.2 && due < row.0.time + 5.);
        let tracks = crate::mac_display::painted_tracks(row.0.id);
        for path in [0, 5, 20, 21] {
            assert!(tracks.contains(&path), "{path} {tracks:?}");
        }
        row.0.ask(&[Text("stepRows"), Double(due + 0.01)]);
        assert!(crate::mac_display::painted_tracks(row.0.id).is_empty());
        assert_eq!(row.shown() & 15, 1 | 2 | 4);
    }

    #[test]
    fn a_new_swipe_takes_a_settling_row_from_where_it_is_now() {
        let mut row = Row::open();
        row.swipe(-60.);
        let shown = |row: &Row| row.0.page(|live| live.page.swiped_rows()[0].motion.body().value);
        let lifted = shown(&row);
        row.0.time += 0.1;
        row.wheel(0., 0., BEGAN, 0);
        row.wheel(-1., 0., CHANGED, 0);
        let taken = shown(&row);
        assert!(taken > lifted + 10., "{lifted} {taken}");
    }

    #[test]
    fn a_live_view_in_the_row_is_told_the_way_the_row_settles() {
        let mut row = Row(Stage::ready(&PAGE.replace("Rect().fill(.card).frame(width: 200, height: 62)", r#"ZStack { Media("clip").frame(width: 20, height: 20) }.frame(width: 200, height: 62)"#)));
        row.0.page(|live| {
            live.surface.renders_frames = false;
            live.page.set_exits(loom_runtime::display::Exits::Hosted);
        });
        crate::page::motion_tests::hosted(row.0.id);
        row.swipe(-60.);
        let bytes = query(row.0.id, &[Text("rowSettles")]).unwrap();
        let number = |at: usize| f64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let count = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
        let media = u32::from_le_bytes(bytes[20 + 8 * count..24 + 8 * count].try_into().unwrap());
        assert!(number(8) > 0.2 && count > 24, "{} {count}", number(8));
        assert!(number(20).abs() > 10. && number(12 + 8 * count).abs() < 0.5);
        assert_eq!(media, 1);
    }

    #[test]
    fn the_host_icons_take_the_place_of_the_named_ones() {
        let mut row = Row::open();
        row.swipe(-130.);
        let asked = |row: &Row| query(row.0.id, &[Text("openRow"), Bool(true)]).unwrap().len() > query(row.0.id, &[Text("openRow")]).unwrap().len();
        assert!(asked(&row));
        row.0.ask(&[Text("rowIcons"), List(&[List(&[Text("swipe:1:pin"), Double(40.), Double(40.), Double(0.), Bool(false)]), Null])]);
        assert!(!asked(&row));
        row.0.ask(&[Text("stepRows"), Double(row.0.time)]);
        assert!(crate::mac_display::painted_names(row.0.id).contains(&(10, "swipe:1:pin".to_owned())));
    }

    #[test]
    fn a_pressed_button_fades_its_shade_in() {
        let mut row = Row::open();
        row.0.page(|live| {
            live.surface.renders_frames = false;
            live.page.set_exits(loom_runtime::display::Exits::Hosted);
        });
        crate::page::motion_tests::hosted(row.0.id);
        row.swipe(-130.);
        row.0.ask(&[Text("stepRows"), Double(row.0.time + 3.)]);
        row.0.time += 3.;
        assert!(crate::mac_display::painted_tracks(row.0.id).is_empty());
        row.0.press([110., 31.]);
        row.0.page(|live| {
            live.surface.renders_frames = false;
            live.page.set_exits(loom_runtime::display::Exits::Hosted);
        });
        crate::page::motion_tests::hosted(row.0.id);
        row.0.ask(&[Text("stepRows"), Double(row.0.time)]);
        assert_eq!(crate::mac_display::painted_tracks(row.0.id), [0]);
    }

    #[test]
    fn a_row_that_left_the_page_is_skipped() {
        let mut row = Row::open();
        row.swipe(-130.);
        let mut answer = b"LPI1\x06".to_vec();
        row.0.page(|live| {
            let mut told = super::swipes(&live.page);
            told.rows.extend(super::swipes(&live.page).rows);
            told.rows[0].identity = super::InstanceId(u64::MAX);
            let mut writer = super::Writer(Vec::new());
            super::write(&mut writer, live.page.session(), &told).unwrap();
            answer.append(&mut writer.0);
        });
        super::packet(&answer, |answer| {
            let List([List([List([Int(_), Text("row"), ..])]), Null]) = answer else { panic!("{answer:?}") };
            Some(())
        }).unwrap();
    }

    fn news(row: &Row) -> Option<(Vec<(bool, bool, usize, Vec<i64>)>, Option<i64>)> {
        let answer = crate::page::motion(row.0.id);
        let has_news = crate::find::<Vec<u8>>(answer.id).unwrap()[0] & 8 != 0;
        assert!(crate::free(answer.id));
        has_news.then(|| {
            let answer = [b"LPI1\x06".to_vec(), query(row.0.id, &[Text("swipes")]).unwrap()].concat();
            super::packet(&answer, |answer| {
                let List([List(rows), held]) = answer else { panic!("{answer:?}") };
                let rows = rows.iter().map(|row| {
                    let List([Int(_), Text("row"), Bool(active), Bool(open), List(asks), List(plays)]) = row else { panic!("{row:?}") };
                    let plays = plays.iter().map(|index| if let Int(index) = index { *index } else { panic!("{index:?}") }).collect();
                    (*active, *open, asks.len(), plays)
                }).collect();
                Some((rows, if let Int(held) = held { Some(*held) } else { None }))
            }).unwrap()
        })
    }

    #[test]
    fn the_host_hears_of_a_row_only_when_something_about_it_changes() {
        let mut row = Row::open();
        assert!(news(&row).is_none());
        let mut heard = Vec::new();
        let mut frames = 0;
        let mut listen = |row: &mut Row| {
            frames += 1;
            if let Some(told) = news(row) {
                if told.0.iter().any(|row| row.2 > 0) {
                    let icon = [Text("swipe:1:pin"), Double(24.), Double(24.), Double(0.), Bool(false)];
                    row.0.ask(&[Text("rowIcons"), List(&[List(&icon), Null])]);
                }
                heard.push(told);
            }
        };
        row.wheel(0., 0., BEGAN, 0);
        for _ in 0..10 {
            row.0.time += 0.05;
            row.wheel(-10., 0., CHANGED, 0);
            listen(&mut row);
        }
        row.wheel(0., 0., ENDED, 0);
        let mut rest = |row: &mut Row| for _ in 0..90 {
            row.0.time += 1. / 60.;
            row.0.draw(row.0.time, &[]);
            listen(row);
        };
        rest(&mut row);
        row.0.ask(&[Text("closeRows"), Double(row.0.time), Bool(true), Bool(false)]);
        rest(&mut row);
        assert_eq!(frames, 190);
        let told = |active, open, asks, plays: &[i64]| (vec![(active, open, asks, plays.to_vec())], None);
        assert_eq!(heard, [
            told(true, true, 2, &[]),
            told(true, true, 0, &[0]),
            told(true, false, 0, &[0]),
            told(true, false, 0, &[]),
            (vec![], None),
        ]);
    }

    fn place(row: &Row) -> (f64, bool) {
        let instance = row.0.page(|live| live.page.host_swipe_rows()[0].identity.0) as i64;
        let place = query(row.0.id, &[Text("swipes"), Int(instance)]).unwrap();
        (f64::from_le_bytes(place[..8].try_into().unwrap()), place[8] == 1)
    }

    fn on(row: &Row, x: f64, y: f64) -> bool {
        query(row.0.id, &[Text("onOpenRow"), Double(x), Double(y), Null, Double(0.)]).unwrap() == [1]
    }

    #[test]
    fn a_pressed_button_stays_pressed_and_runs_once() {
        let mut row = Row::open();
        row.swipe(-130.);
        row.0.draw(row.0.time + 2., &[]);
        assert!(!place(&row).1);
        assert!(row.0.press([110., 31.]).is_empty());
        for _ in 0..5 {
            row.0.draw(row.0.time + 0.1, &[]);
            assert!(place(&row).1);
        }
        assert_eq!(row.0.release([110., 31.]), ["reveal pin"]);
        assert!(!place(&row).1);
        assert!(row.0.release([110., 31.]).is_empty());
    }

    #[test]
    fn a_wide_button_takes_the_press_over_the_one_it_covers() {
        for (wide, runs) in [(false, "reveal pin"), (true, "reveal archive")] {
            let mut row = Row(Stage::open(&PAGE.replace("width: 200, height: 62", "width: 300, height: 62")));
            row.0.size = [300., 200.];
            row.0.draw(0., &[]);
            if wide {
                row.wheel(0., 0., BEGAN, 0);
                for dx in [-26.; 10].into_iter().chain([130.]) {
                    row.0.time += 0.05;
                    row.wheel(dx, 0., CHANGED, 0);
                }
                row.0.time += 0.1;
                assert!(row.wheel(0., 0., ENDED, 0).1.is_empty());
                row.0.draw(row.0.time + 1. / 120., &[]);
            } else {
                row.swipe(-130.);
                row.0.draw(row.0.time + 2., &[]);
            }
            assert!(on(&row, 183., 31.));
            assert_eq!(row.0.click([183., 31.]), [runs], "{:?}", place(&row));
        }
    }

    #[test]
    fn an_open_row_takes_a_press_on_itself_on_its_buttons_and_not_beside_it() {
        let mut row = Row(Stage::ready(&PAGE.replace("width: 200, height: 62", "width: 120, height: 62")));
        row.swipe(80.);
        row.0.draw(row.0.time + 2., &[]);
        let offset = place(&row).0;
        assert!(offset > 40. && offset < 70., "{offset}");
        let press = |row: &Row, x: f64, y: f64| row.0.events([x, y], &[&[Int(0), Double(x), Double(y), Int(1)]]).0 & 4 != 0;
        for (x, y, takes) in [(20., 31., true), (100., 31., true), (120. + offset - 2., 31., true), (120. + offset + 2., 31., false), (100., 70., false)] {
            let mut row = Row(Stage::ready(&PAGE.replace("width: 200, height: 62", "width: 120, height: 62")));
            assert!(!on(&row, x, y));
            row.swipe(80.);
            row.0.draw(row.0.time + 2., &[]);
            assert_eq!((on(&row, x, y), press(&row, x, y)), (takes, takes), "{x} {y}");
        }
    }

    #[test]
    fn closing_from_the_host_ends_the_row() {
        let mut row = Row::open();
        row.0.page(|live| live.page.set_exits(loom_runtime::display::Exits::Hosted));
        crate::page::motion_tests::hosted(row.0.id);
        row.wheel(0., 0., BEGAN, 0);
        row.wheel(-30., 0., CHANGED, 0);
        for _ in 0..4 {
            row.wheel(-25., 0., CHANGED, 0);
        }
        row.0.time += 0.2;
        row.wheel(0., 0., ENDED, 0);
        assert_eq!(*row.0.ask(&[Text("closeRows"), Double(row.0.time), Bool(true), Bool(false)]).last().unwrap(), 1);
        assert_eq!(row.shown() & 4, 0);
        row.0.time += 1.;
        row.0.ask(&[Text("stepRows"), Double(row.0.time)]);
        assert_eq!(row.shown() & 4, 0);
    }

    #[test]
    fn closing_rows_reports_false_for_a_closed_or_filling_row() {
        let mut row = Row::open();
        row.0.page(|live| live.page.set_exits(loom_runtime::display::Exits::Hosted));
        crate::page::motion_tests::hosted(row.0.id);
        assert_eq!(*row.0.ask(&[Text("closeRows"), Double(row.0.time), Bool(true), Bool(false)]).last().unwrap(), 0);
        row.wheel(0., 0., BEGAN, 0);
        for _ in 0..8 {
            row.wheel(-30., 0., CHANGED, 0);
        }
        row.wheel(0., 0., ENDED, 0);
        assert_eq!(row.shown() & 16, 16);
        assert_eq!(*row.0.ask(&[Text("closeRows"), Double(row.0.time), Bool(true), Bool(false)]).last().unwrap(), 0);
    }

    #[test]
    fn closing_rows_reports_false_for_a_tracked_row() {
        let mut row = Row::open();
        row.0.page(|live| live.page.set_exits(loom_runtime::display::Exits::Hosted));
        crate::page::motion_tests::hosted(row.0.id);
        row.wheel(0., 0., BEGAN, 0);
        row.wheel(-20., 0., CHANGED, 0);
        assert_eq!(*row.0.ask(&[Text("closeRows"), Double(row.0.time), Bool(true), Bool(false)]).last().unwrap(), 0);
    }
}
