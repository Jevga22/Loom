use super::*;
use crate::desktop::{glass, media::fill};

fn play_fill(shader: &str, view: &str, is_software: bool, scale: f32, check: impl FnOnce(&mut Stand)) {
    let _guard = exclusive();
    let source = format!("shader paint \"\"\"\n{shader}\n\"\"\"\n{view}");
    let pages = [r#"Media("list").frame(width: 200, height: 100)"#, &source].map(|source| {
        use loom_compiler::{Options, Trust, libraries::Libraries};
        let options = Options { trust: Trust::App, prelude: None, libraries: &Libraries::standard(), resolver: None, source_id: None, lints: false, pixels: false };
        let document = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
        let config = tests::page_config(scale.into(), 0, &[]);
        let page = loom_bridge::loom_page_open(document.as_ptr(), document.len(), 2, config.as_ptr(), config.len());
        assert_eq!(page.state, 0, "{source}");
        page.id
    });
    HOSTED.set(pages);
    fill::tests::forget();
    let mut stand = Stand::of(draw_hosted, scale);
    glass::ask_renderer(-1., || Some(is_software));
    check(&mut stand);
    drop(stand);
    glass::ask_renderer(-2., || Some(false));
    assert!(HOSTED.take().into_iter().all(|page| loom_bridge::loom_bridge_free(page)));
}

fn uses_the_card() -> bool {
    !glass::loom_renderer_is_software() && glass::loom_glass_supported() && !fill::tests::states().contains(&gpui::EffectState::unsupported())
}

fn show_at(stand: &mut Stand, time: f64) -> Vec<u8> {
    TEST_TIME.set(Some(time));
    stand.repaint();
    stand.cx.run_until_parked();
    stand.pixels()
}

fn furthest(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
}

const WAVES: &str = "LOOM_FILL(paint) { float2 p = position / u.size; float w = 0.5 + 0.5*sin(p.x*6.0 + u.time); return half4(half3(w, p.y, 1.0 - w)*0.8, 0.8); }";

#[test]
fn a_moving_fill_runs_on_the_card_and_looks_the_same() {
    for scale in [1., 2.] {
        let view = "MetalView(\"paint\", animated: true).frame(width: 90, height: 60)";
        let [processor, card] = [true, false].map(|is_software| {
            let (mut shots, mut frames) = (Vec::new(), 0);
            play_fill(WAVES, view, is_software, scale, |stand| {
                for at in 0..3 {
                    shots.push(show_at(stand, 11. + f64::from(at) / 7.));
                    assert_eq!((1..=2).contains(&fill::tests::kept()), uses_the_card() && at > 0, "the processor draws the first picture");
                }
                let staged = STAGED.get();
                for at in 0..24 {
                    stand.pass(12. + f64::from(at) / 60.);
                    shots.push(stand.pixels());
                    assert_eq!((1..=2).contains(&fill::tests::kept()), uses_the_card());
                }
                frames = STAGED.get() - staged;
            });
            (shots, frames)
        });
        assert!(processor.1 > 0 && card.1 <= processor.1, "{} frames on the card, {} on the processor", card.1, processor.1);
        assert!(processor.0[3] != processor.0[26]);
        for (at, (processor, card)) in processor.0.iter().zip(&card.0).enumerate() {
            let far = furthest(card, processor);
            assert!(far <= 2, "{far} levels at {at}, scale {scale}");
        }
    }
}

fn set_shown(shown: bool, time: f64, scale: f32) {
    let [_, page] = HOSTED.get();
    let list = |count: u32| [vec![6], count.to_le_bytes().to_vec()].concat();
    let int = |value: i64| [vec![3], value.to_le_bytes().to_vec()].concat();
    let numbers = [200., 100., time, scale.into(), scale.into()].map(|n: f64| [vec![4], n.to_le_bytes().to_vec()].concat()).concat();
    let packet = [b"LPI1".to_vec(), list(4), list(8), numbers, int(0), vec![0], int(0), list(0), list(1), list(3), int(0), int(0), vec![1 + u8::from(shown)], list(0)].concat();
    assert_eq!(loom_bridge::loom_page_advance(page, packet.as_ptr(), packet.len()).state, 0);
}

fn compare(name: &str, shader: &str, view: &str, scale: f32, changes: bool) {
    let source = format!("state shown = true\n{view}");
    let [processor, card] = [true, false].map(|is_software| {
        let mut shots = Vec::new();
        play_fill(shader, &source, is_software, scale, |stand| {
            for at in 0..3 { show_at(stand, 10.1 + f64::from(at) / 10.); }
            for at in 0..6 {
                let time = 11. + f64::from(at) / 20.;
                if changes && at == 1 { set_shown(false, time - 0.001, scale); }
                shots.push(show_at(stand, time));
                assert!(at != 1 || (fill::tests::kept() > 0) == uses_the_card(), "{name}: {:?}", fill::tests::states());
            }
        });
        shots
    });
    assert!(processor[1] != processor[2], "{name} has to move");
    for (at, (processor, card)) in processor.iter().zip(&card).enumerate() {
        let far = furthest(card, processor);
        assert!(far <= 2, "{name}: {far} levels at {at}, scale {scale}");
    }
}

const FILL: &str = "MetalView(\"paint\", animated: true).frame(width: 60, height: 40)";

#[test]
fn a_fill_on_the_card_looks_the_same_in_every_view() {
    let small = "MetalView(\"paint\", animated: true).frame(width: 20, height: 20)";
    for (name, view) in [
        ("offset", format!("{FILL}.offset(x: 3.3, y: 7.7)")),
        ("round", format!("{FILL}.cornerRadius(12)")),
        ("smooth", format!("{FILL}.cornerRadius(12, curve: \"continuous\")")),
        ("faded", format!("{FILL}.opacity(0.4)")),
        ("clipped", format!("ZStack {{ {FILL}.offset(x: 20, y: 10) }}.frame(width: 60, height: 40).cornerRadius(9).clip()")),
        ("group", format!("ZStack {{ {FILL} Rect().fill(\"#ff8800\").frame(width: 30, height: 30) }}.opacity(0.5)")),
        ("scaled", format!("{FILL}.scale(1.3)")),
        ("turned", format!("{FILL}.rotation(20)")),
        ("deep", format!("{FILL}.rotation3D(40, axis: \"y\")")),
        ("blend", format!("ZStack {{ {FILL} Rect().fill(\"#00ff00\").frame(width: 30, height: 30).blend(\"plusL\") }}")),
        ("mask", format!("{FILL}.mask([\"verticalFade\": [8, 8]])")),
        ("panel", format!("ZStack {{ {FILL} ZStack {{ {small} }}.frame(width: 30, height: 24).glass(radius: 8) }}")),
        ("list", format!("ScrollView {{ VStack(spacing: 0) {{ {FILL} Rect().fill(\"#3390ec\").frame(width: 60, height: 400) }} }}.frame(width: 80, height: 60)")),
        ("blur", format!("{FILL}.blur(3)")),
        ("tiny", "MetalView(\"paint\", animated: true).frame(width: 0.6, height: 30)".to_owned()),
        ("shadow", format!("{FILL}.cornerRadius(8).shadow(radius: 6)")),
        ("covered", format!("ZStack {{ {FILL} {small} }}")),
    ] {
        for scale in [1., 1.5, 2.] {
            compare(name, WAVES, &view, scale, false);
        }
    }
    let costly = "LOOM_FILL(paint) { float2 p = position / u.size; float s = 0; for (int i = 0; i < 400; i++) { s += sin(p.x*float(i % 9) + u.time)*0.01; } return half4(half3(0.5 + 0.1*s, p.y, p.x), 1); }";
    compare("costly", costly, "MetalView(\"paint\", animated: true).frame(width: 160, height: 90)", 2., false);
}

#[test]
fn a_fill_on_the_card_leaves_the_page_the_same_way() {
    for way in [".fade", "\"grow|shrink\"", "\"slideRight/0.3/linear|slideTop/0.3/linear\"", "\"pop/0.3/linear|pop/0.3/linear\""] {
        for scale in [1., 2.] {
            let view = format!("VStack {{ if shown {{ {FILL}.cornerRadius(6).transition({way}).animation(duration: 0.25, curve: \"linear\") }} }}");
            compare(way, WAVES, &view, scale, true);
        }
    }
}

#[test]
fn a_still_fill_goes_to_the_card_when_it_changes() {
    let shader = "LOOM_FILL(paint) { return half4(half3(u.args[0].x, position.y / u.size.y, 0.3), 1); }";
    let view = "state shown = true\nMetalView(\"paint\", shown ? 1 : 0.25).frame(width: 90, height: 60)";
    let [processor, card] = [true, false].map(|is_software| {
        let mut shots = Vec::new();
        play_fill(shader, view, is_software, 2., |stand| {
            for at in 0..3 { shots.push(show_at(stand, 10. + f64::from(at))); }
            assert_eq!((fill::tests::states(), fill::tests::kept()), (Vec::new(), 0));
            for (at, shown) in [false, true, false].into_iter().enumerate() {
                set_shown(shown, 12.5 + at as f64, 2.);
                assert_eq!(fill::tests::kept(), 0);
                shots.push(show_at(stand, 13. + at as f64));
            }
            assert_eq!(fill::tests::kept() > 0, uses_the_card());
            shots.push(show_at(stand, 16.));
            let staged = STAGED.get();
            for at in 0..4 { stand.pass(17. + f64::from(at)); }
            assert_eq!(STAGED.get(), staged, "a fill that stands still asks for no frame");
        });
        shots
    });
    assert!(processor[0] == processor[2] && processor[2] != processor[3] && processor[3] != processor[4] && processor[3] == processor[5] && card[5] == card[6]);
    assert!(processor.iter().zip(&card).all(|(processor, card)| furthest(processor, card) <= 1));
}

#[test]
fn a_fill_the_card_refuses_stays_with_the_processor() {
    let view = "MetalView(\"paint\", animated: true).frame(width: 90, height: 60)";
    let play = |is_software: bool| {
        let mut shots = Vec::new();
        play_fill(WAVES, view, is_software, 2., |stand| {
            for at in 0..5 {
                shots.push(show_at(stand, 11. + f64::from(at) / 7.));
                assert_eq!(fill::tests::kept() > 0, uses_the_card() && (1..=2).contains(&at));
                if at == 1 && uses_the_card() { fill::tests::fail(); }
            }
        });
        shots.split_off(2)
    };
    assert!(play(true) == play(false));
    play_fill(WAVES, view, false, 2., |stand| {
        assert!(!fill::is_ready("fn broken("));
        for at in 0..3 { show_at(stand, 11. + f64::from(at)); }
        if !uses_the_card() { return; }
        let states = fill::tests::states();
        assert!(states.iter().any(|state| matches!(state, gpui::EffectState::Failed(_))) && !fill::is_ready("fn broken("), "{states:?}");
        assert!(states.contains(&gpui::EffectState::Ready) && fill::tests::kept() > 0);
    });
}
