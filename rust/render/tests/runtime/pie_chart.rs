use super::{Lines, drawing_document};
use loom_render::{
    Frame,
    step_fills::{Label, StepFills},
};
use loom_runtime::{
    display::PieLabels,
    layout::box_model::Size,
    model::Trust,
    page::{Page, Surface},
};
use std::collections::HashSet;

fn labels(
    counts: &[i64],
    text: &str,
    width: f64,
    height: f64,
    check: impl FnOnce(PieLabels<'_>, Frame),
) {
    let items = counts
        .iter()
        .map(|count| format!(r#"["count": {count}]"#))
        .collect::<Vec<_>>()
        .join(", ");
    let source =
        format!(r#"PieChart([{items}], text: "{text}").frame(width: {width}, height: {height})"#);
    let bytes = drawing_document(&source);
    let surface = Surface {
        viewport: Size { width, height },
        reduces_motion: true,
        ..Surface::default()
    };
    let page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut Lines).unwrap();
    let snapshot = page.snapshot().unwrap();
    let scene = snapshot.display.drawing().unwrap();
    let pie = scene
        .commands
        .iter()
        .find_map(|cmd| cmd.pie_labels(snapshot.layout, scene))
        .unwrap();
    check(
        pie,
        Frame {
            width,
            height,
            ..Frame::default()
        },
    );
}

#[test]
fn percentage_labels_skip_small_and_whole_slices() {
    let check = |counts: &[i64], expected: &[&str]| {
        labels(counts, "", 300., 200., |pie, _| {
            let percentages = pie
                .percentages
                .iter()
                .map(|p| p.0.as_str())
                .collect::<Vec<_>>();
            assert_eq!(percentages, expected);
        });
    };
    check(&[3, 97], &["97%"]);
    check(&[4, 96], &["4%", "96%"]);
    check(&[1, 2], &["33%", "66%"]);
    check(&[3], &[]);
}

#[test]
fn wide_digits_keep_their_own_width() {
    for (text, digit_width, expected) in [("42", 6., 16.), ("42", 11., 22.), ("AB", 11., 16.)] {
        labels(&[1], text, 2500., 2500., |pie, frame| {
            assert_eq!(pie.layout.total_limit(), 1000.);
            let mut calibrated = HashSet::new();
            let mut width = None;
            StepFills::rolling_pie(
                pie,
                frame,
                |glyph, size, _, _, _| {
                    assert_eq!(size, 15.);
                    let width = match glyph.as_bytes() {
                        [digit] if digit.is_ascii_digit() && calibrated.insert(*digit) => {
                            digit_width
                        }
                        _ => 8.,
                    };
                    Ok(Label {
                        block: 1,
                        width,
                        height: 20.,
                        ascent: 15.,
                    })
                },
                |total| {
                    assert_eq!(total.cells, [[0., 8.], [8., 8.]]);
                    width = Some(total.width);
                    Ok(None)
                },
            )
            .unwrap();
            assert_eq!(width, Some(expected), "{text}, digit width {digit_width}");
        });
    }
}

#[test]
fn tiny_text_is_cut_and_never_smaller_than_one_point() {
    for (side, limit) in [(100., 40.), (20., 8.)] {
        labels(&[1], "aaaaaaaaaa", side, side, |pie, frame| {
            assert_eq!(pie.layout.total_limit(), limit);
            let mut measured_digits = false;
            let mut tries = Vec::new();
            let mut widths = Vec::new();
            let mut fitted = None;
            StepFills::rolling_pie(
                pie,
                frame,
                |glyph, size, remaining, _, _| {
                    let width = if glyph == "a" {
                        if measured_digits {
                            measured_digits = false;
                            tries.push(size);
                            widths.push(remaining);
                        }
                        f64::from(size)
                    } else {
                        assert!(matches!(glyph.as_bytes(), [b'0'..=b'9']));
                        measured_digits = true;
                        0.
                    };
                    Ok(Label {
                        block: 1,
                        width,
                        height: size.into(),
                        ascent: size.into(),
                    })
                },
                |total| {
                    fitted = Some((total.size, total.width));
                    Ok(None)
                },
            )
            .unwrap();
            let (size, width) = fitted.unwrap();
            if limit == 40. {
                assert_eq!(size, 4.);
                assert_eq!(&widths[widths.len() - 3..], [None, Some(36.), Some(36.)]);
            } else {
                assert_eq!(tries.len(), 15);
                assert_eq!(size, 1.);
                assert_eq!(width, 10.);
            }
        });
    }
}
