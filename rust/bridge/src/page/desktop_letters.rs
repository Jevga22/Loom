use super::stage::{Stage, within};
use loom_runtime::{display::ShownLetters, session::Input::{Double, List, Record}};

fn page(source: &str) -> Stage {
    let mut stage = Stage::open(source);
    stage.size = [120., 60.];
    stage
}

fn letters(stage: &Stage) -> Option<ShownLetters> {
    let element = stage.element("t");
    stage.page(|live| live.page.snapshot().unwrap().layout.letters(element).cloned())
}

#[test]
fn a_text_track_draws_every_string_in_the_box_of_the_text_and_ends_with_the_text() {
    let mut stage = page(r##"ZStack(alignment: .topLeading) {
        Text("WWW").font(size: 20).color("#ff0000").textAlign(.center).padding(4).frame(width: 90, height: 40)
            .keyframes(text: ["A", "Bg", "", "D"], duration: 0.4, since: 1).id("t")
    }.fillWidth().fillHeight()"##);
    for (time, text) in [(1., "A"), (1.05, "A"), (1.15, "Bg"), (1.25, ""), (1.35, "D")] {
        assert!(stage.draw(time, &[]).is_some());
        assert_eq!(&*letters(&stage).unwrap().text, text, "{time}");
    }
    assert_eq!(stage.draw(1.5, &[]), None);
    assert_eq!(letters(&stage), None);
}

#[test]
fn a_shown_string_is_whole_and_the_text_after_it_keeps_its_glyph_range() {
    use super::host::{lettered, shown_element};
    let mut stage = page(r#"ZStack(alignment: .topLeading) {
        Text("Whole").glyphRange(3, 4).keyframes(text: ["A", "B"], duration: 1, since: 1).id("t")
    }.fillWidth().fillHeight()"#);
    for (time, shows_string) in [(1.2, true), (2.5, false)] {
        stage.draw(time, &[]);
        assert_eq!(letters(&stage).is_some(), shows_string);
        let instance = stage.instance("t");
        let shown = if shows_string { lettered(instance, 0).unwrap() } else { instance };
        let bytes = stage.page(|live| shown_element(&live.page.snapshot().unwrap(), shown, &[]).unwrap());
        assert_eq!(bytes.windows(2).any(|key| key == 272u16.to_le_bytes()), !shows_string);
    }
}

#[test]
fn times_and_repeats_step_the_strings() {
    let mut stage = page(r#"ZStack(alignment: .topLeading) {
        Text("x").keyframes(text: ["A", "B", "C"], times: [0, 0.5, 0.9], duration: 1, since: 1, repeat: true).id("t")
    }.fillWidth().fillHeight()"#);
    for (time, text) in [(1., "A"), (1.49, "A"), (1.51, "B"), (1.89, "B"), (1.95, "C"), (2.1, "A"), (3.6, "B")] {
        assert!(stage.draw(time, &[]).is_some());
        assert_eq!(&*letters(&stage).unwrap().text, text, "{time}");
    }
}

#[test]
fn reduced_motion_shows_the_plain_text() {
    let mut stage = page(r#"ZStack(alignment: .topLeading) {
        Text("x").keyframes(text: ["A", "B"], duration: 1, since: 1).id("t")
    }.fillWidth().fillHeight()"#);
    stage.reduces_motion = true;
    assert_eq!(stage.draw(1.2, &[]), None);
    assert_eq!(letters(&stage), None);
}

fn line(keys: &[f64], values: &[f64], at: f64) -> f64 {
    let next = keys.partition_point(|key| *key <= at);
    if next == 0 {
        return values[0];
    }
    if next == keys.len() {
        return values[next - 1];
    }
    values[next - 1] + (values[next] - values[next - 1]) * (at - keys[next - 1]) / (keys[next] - keys[next - 1])
}

#[test]
fn a_timeline_moves_its_sampled_descendants_and_cuts_them_short() {
    let keys = [0., 0.1, 0.3, 0.45, 0.7, 1.];
    let opacity = [0., 0.3, 1., 0.2, 0.9, 1.];
    let y = [0., 4., 8., 2., 6., 0.];
    let mut stage = page(&format!(r#"state line = ["since": 1, "from": 0, "to": 2, "duration": 2]
        ZStack(alignment: .topLeading) {{
            ZStack(alignment: .topLeading) {{
                Text("").frame(width: 10, height: 10).opacity(0.25).keyframes(text: ["", "A", "B", "C", "D", ""], opacity: {opacity:?}, y: {y:?}, times: {keys:?}, duration: 2, curve: "linear", since: 1, sampled: true).id("t")
                Rect().frame(width: 10, height: 10).keyframes(opacity: {opacity:?}, times: {keys:?}, duration: 2, curve: "linear", since: 1).id("free")
            }}.frame(width: 100, height: 50).keyframes(sampled: true, timeline: line)
        }}.fillWidth().fillHeight()"#));
    for time in [1., 1.3, 1.5] {
        assert!(stage.draw(time, &[]).is_some());
        let shown = stage.look("t");
        within(shown.opacity, line(&keys, &opacity, (time - 1.) / 2.), 1e-6);
        within(shown.offset[1], line(&keys, &y, (time - 1.) / 2.), 1e-6);
    }
    assert_eq!(&*letters(&stage).unwrap().text, "A");
    let mapped = keys.map(|key| {
        let v = (key * 2. - 0.5) / 1.5;
        if v <= 0. {
            return 0.;
        }
        if v >= 1. {
            return 1.;
        }
        let k = 1. - 2. * v;
        0.5 - (k.atan2((1. - k * k).sqrt()) / 3.).sin()
    });
    let curve = [0.333333, 0., 0.666667, 1.].map(Double);
    stage.set("line", Record(&[("since", Double(1.5)), ("from", Double(0.5)), ("to", Double(2.)), ("duration", Double(0.2)), ("curve", List(&curve))]));
    for time in [1.5, 1.53, 1.6, 1.65, 1.69] {
        assert!(stage.draw(time, &[]).is_some());
        let at = (time - 1.5) / 0.2;
        let shown = stage.look("t");
        within(shown.opacity, line(&mapped, &opacity, at), 1e-4);
        within(shown.offset[1], line(&mapped, &y, at), 1e-3);
        within(stage.look("free").opacity, line(&keys, &opacity, (time - 1.) / 2.), 1e-6);
    }
    assert!(stage.draw(1.8, &[]).is_some());
    assert_eq!(letters(&stage), None);
    within(stage.look("t").opacity, 0.25, 1e-6);
    stage.set("line", Record(&[("since", Double(2.)), ("from", Double(0.)), ("to", Double(2.)), ("duration", Double(4.))]));
    assert!(stage.draw(2.5, &[]).is_some());
    assert_eq!(letters(&stage), None);
    assert_eq!(stage.draw(3.1, &[]), None);
}

#[test]
fn a_timeline_longer_than_the_track_keeps_it_running() {
    let mut stage = page(r#"ZStack(alignment: .topLeading) {
        ZStack(alignment: .topLeading) {
            Text("").frame(width: 10, height: 10).keyframes(text: ["A", "B"], opacity: [0, 1], duration: 1, curve: "linear", since: 1, sampled: true).id("t")
        }.keyframes(sampled: true, timeline: ["since": 1, "from": 0, "to": 1, "duration": 4])
    }.fillWidth().fillHeight()"#);
    assert!(stage.draw(1., &[]).is_some());
    assert!(stage.draw(4., &[]).is_some());
    within(stage.look("t").opacity, 0.75, 1e-6);
    assert_eq!(&*letters(&stage).unwrap().text, "B");
    assert_eq!(stage.draw(5.1, &[]), None);
}

#[test]
fn copies_draw_what_separate_texts_draw() {
    let keys = [0., 0.2, 0.5, 0.8, 1.];
    let y = [10., 4., 6., 9., 10.];
    let spacing = [0., 6., 4., 2., 0.];
    let counts = [0, 4, 3, 2, 0];
    let alpha = [0., 1., 0.8, 0.5, 0.];
    let weights = [vec![0.8], vec![0.8], vec![0.8, 0.], vec![0.8, 0.9, 0.], vec![0.8, 1.1, 0.3, 0.]];
    let strings = ["", "A", "B", "C", ""];
    let opacity = alpha.map(|value| value * 0.8);
    let source = |sampled: bool| {
        let offset = if sampled { ".offset(y: 10)" } else { "" };
        let sample = if sampled { "sampled: true," } else { "" };
        format!(r#"ZStack(alignment: .topLeading) {{
            Text("").font(size: 20).frame(width: 40, height: 30){offset}.opacity(0)
            .keyframes(text: {strings:?}, y: {y:?}, opacity: {opacity:?}, times: {keys:?}, duration: 1, curve: "linear", since: 1, {sample}
                copies: ["count": 3, "spacing": {spacing:?}, "counts": {counts:?}, "alpha": {alpha:?}, "weights": {weights:?}, "color": "secondary"]).id("t")
        }}.fillWidth().fillHeight()"#)
    };
    for at in [0.1, 0.25, 0.4, 0.65, 0.9] {
        let mut stage = page(&source(true));
        stage.draw(1. + at, &[]);
        let shown = letters(&stage).unwrap();
        assert_eq!(&*shown.text, strings[keys.partition_point(|key| *key <= at) - 1]);
        within(stage.look("t").offset[1], line(&keys, &y, at), 1e-6);
        within(shown.opacity, line(&keys, &opacity, at), 1e-6);
        assert_eq!(shown.copies.len(), 2);
        for (index, [offset, fade]) in shown.copies.into_iter().enumerate() {
            let offsets = std::array::from_fn::<_, 5, _>(|i| {
                if counts[i] > 1 { -spacing[i] * ((index + 1) as f64 / (counts[i] - 1) as f64).min(1.) } else { 0. }
            });
            let fades = std::array::from_fn::<_, 5, _>(|i| {
                if counts[i] > index + 1 { alpha[i] * weights[counts[i]][index + 1] } else { 0. }
            });
            within(offset, line(&keys, &offsets, at), 1e-6);
            within(fade, line(&keys, &fades, at).min(1.), 1e-6);
        }
    }
    let mut plain = page(&source(false));
    plain.draw(1.25, &[]);
    assert_eq!(letters(&plain).unwrap().copies.len(), 0);
}
