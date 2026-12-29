#![forbid(unsafe_code)]

use loom_runtime::display::{PinBounds, PinLayer, PinPlacement};

fn offsets(heights: &[f64]) -> Vec<f64> {
    let mut y = 0.0;
    heights
        .iter()
        .map(|height| {
            let top = y;
            y += height;
            top
        })
        .collect()
}

fn held_away(placement: PinPlacement) -> Option<bool> {
    placement.held.then_some(placement.away)
}

fn none() -> std::iter::Empty<PinBounds> {
    std::iter::empty()
}

#[test]
fn placement_along_a_path_keeps_both_host_formulas() {
    let heights = [20.3, 20.0, 100.0, 45.0, 45.0];
    let tops = offsets(&heights);
    let rule = PinBounds { start: 0.0, end: 0.0, height: 10.0, line: 0.3 };
    let layer = PinLayer::resolve(tops[1], tops[2], heights[2], 0.0, 80.0, 1, 2, false, false, 0, rule).unwrap();
    let mut leaders = [0usize; 1];
    assert_eq!(layer.leaders(&[layer], &mut leaders), 0);
    let pin = layer.bounds;
    let glides: [&[f64]; 5] = [&[], &[0.0], &[0.0, 30.0], &[12.0, -8.0, 0.0], &[400.0]];
    for offset in [-20.0, 0.0, 8.0, 30.3, 70.0, 150.0] {
        let base = pin.along(offset, 2.0, 80.0, none(), &[], true, offset);
        for glide in glides {
            let old = pin.along(offset, 2.0, 80.0, none(), glide, true, offset);
            let mut path = vec![offset];
            path.extend(glide.iter().map(|step| offset + step));
            let along = pin.along(offset, 2.0, 80.0, none(), &path, false, offset);
            assert_eq!(along.top, old.top);
            assert_eq!(along.shift, old.shift);
            assert_eq!(along.leader, old.leader);
            assert_eq!(held_away(along), held_away(old));
        }
        let ways: [Vec<f64>; 3] = [vec![], vec![offset], vec![offset, offset + 20.0, offset + 80.0]];
        for way in ways {
            let end = way.last().copied().unwrap_or(offset);
            let old = if way.is_empty() {
                base
            } else {
                let glide: Vec<f64> = way.iter().map(|y| y - end).collect();
                pin.along(end, 2.0, 80.0, none(), &glide, true, end)
            };
            let path = if way.is_empty() { vec![offset] } else { way };
            let along = pin.along(offset, 2.0, 80.0, none(), &path, false, end);
            assert_eq!(along.top, base.top);
            assert_eq!(along.shift, base.shift);
            assert_eq!(along.leader, base.leader);
            assert_eq!(held_away(along), held_away(old));
        }
    }
    assert_eq!(held_away(pin.along(0.0, 2.0, 80.0, none(), &[0.0, 70.0], false, 0.0)), Some(false));
    assert_eq!(held_away(pin.along(0.0, 2.0, 80.0, none(), &[0.0, 70.0], false, 70.0)), Some(true));
    assert_eq!(held_away(pin.along(0.0, 2.0, 80.0, none(), &[0.0], false, 0.0)), None);
    assert_eq!(pin.along(0.0, 2.0, 80.0, none(), &[], true, 0.0).leader, -1);
}

#[test]
fn a_scroll_counts_only_reader_movement() {
    assert!(PinLayer::moved(0.0, 1700.0, 50.0, 1700.0, true));
    assert!(PinLayer::moved(50.0, 1700.0, 90.0, 1700.0, true));
    assert!(!PinLayer::moved(0.0, 1700.0, 0.0, 2200.0, true));
    assert!(!PinLayer::moved(0.0, 1700.0, 50.0, 1750.0, true));
    assert!(PinLayer::moved(0.0, 1750.0, 50.0, 1750.0, true));
    assert!(PinLayer::moved(50.0, 1750.0, 80.0, 1750.0, true));
    assert!(!PinLayer::moved(0.0, 1700.0, 100.0, 1700.0, false));
    assert!(!PinLayer::moved(100.0, 1700.0, 100.0, 1700.0, true));
    assert!(PinLayer::moved(100.0, 1700.0, 150.0, 1700.0, true));
}

#[test]
fn rows_added_above_keep_the_rows_the_reader_saw() {
    let base = offsets(&[50.0; 40]);
    let prepended = offsets(&[50.0; 41]);
    let seen = PinBounds::rows(&base, &[50.0; 40], 0.0, 0.0, 300.0, None);
    assert_eq!(seen.start, 0);
    assert!(seen.end >= 6);
    for row in seen {
        assert!(PinLayer::keeps(0.0, prepended[row + 1], 0.0, base[row], 50.0));
    }
    let later = PinBounds::rows(&prepended, &[50.0; 41], 0.0, 50.0, 350.0, None);
    assert!(later.start >= 1);
    assert!(later.end > later.start);
    for row in later {
        assert!(!PinLayer::keeps(0.0, base[row - 1], 0.0, prepended[row], 30.0));
    }
}
