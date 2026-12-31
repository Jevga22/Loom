pub(crate) fn merge(matched: &mut [isize], removed: &mut [isize], places: &mut [isize]) -> usize {
    let is_same = |(new, old): (usize, &isize)| *old == new as isize;
    if matched.len() == removed.len() && matched.iter().enumerate().all(is_same) {
        return 0;
    }
    removed.fill(0);
    for old in matched.iter_mut() {
        let row = if *old < -1 { -2 - *old } else { *old };
        match usize::try_from(row).ok().and_then(|row| removed.get_mut(row)) {
            Some(uses @ 0) => *uses = 1,
            _ => *old = -1,
        }
    }
    removed.fill(0);
    for old in subsequence(matched.iter().copied().filter(|&old| old >= 0).collect()) {
        removed[old as usize] = 1;
    }
    for old in matched.iter_mut().filter(|old| **old >= 0) {
        if removed[*old as usize] == 0 {
            *old = -2 - *old;
        }
    }
    let mut count = 0;
    for old in 0..removed.len() {
        if removed[old] == 0 {
            removed[count] = old as isize;
            count += 1;
        }
    }
    if places.len() == matched.len() * 2 {
        place(matched, &removed[..count], places);
    }
    count
}

fn subsequence(mut values: Vec<isize>) -> Vec<isize> {
    let Some(split) = values.windows(2).position(|w| w[0] >= w[1]) else {
        return values;
    };
    let is_first_out = split == 0 || values[split - 1] < values[split + 1];
    let (skipped, kept) = if is_first_out { (split, split + 1) } else { (split + 1, split) };
    if values[split + 2..].iter().try_fold(values[kept], |prev, &v| (prev < v).then_some(v)).is_some() {
        values.remove(skipped);
        return values;
    }
    let mut previous = vec![0; values.len()];
    let mut tails = Vec::<usize>::with_capacity(values.len());
    for (at, &value) in values.iter().enumerate() {
        let len = tails.len();
        let pos = if len == 0 || values[tails[len - 1]] < value {
            len
        } else {
            tails.partition_point(|&i| values[i] < value)
        };
        if pos > 0 {
            previous[at] = tails[pos - 1];
        }
        if pos == len {
            tails.push(at);
        } else {
            tails[pos] = at;
        }
    }
    let mut at = tails.last().copied().unwrap_or_default();
    for place in tails.iter_mut().rev() {
        *place = at;
        at = previous[at];
    }
    tails.into_iter().map(|place| values[place]).collect()
}

#[derive(Clone, Copy, Default)]
struct Change {
    pending: isize,
    shift: isize,
}

fn prefix(tree: &[Change], mut end: usize) -> Change {
    let mut total = Change::default();
    while end > 0 {
        total.pending += tree[end].pending;
        total.shift += tree[end].shift;
        end &= end - 1;
    }
    total
}

fn adjust(tree: &mut [Change], position: usize, pending: isize, shift: isize) {
    let mut index = position + 1;
    while index < tree.len() {
        tree[index].pending += pending;
        tree[index].shift += shift;
        index += index & index.wrapping_neg();
    }
}

fn place(matched: &[isize], removed: &[isize], places: &mut [isize]) {
    let mut moved: Vec<_> = matched.iter().filter(|old| **old < -1).map(|old| -2 - old).collect();
    moved.sort_unstable();
    let kept_before: Vec<_> = removed.iter().enumerate().map(|(i, &old)| old - i as isize).collect();
    let mut tree: Vec<_> =
        (0..=moved.len()).map(|i| Change { pending: (i & i.wrapping_neg()) as isize, shift: 0 }).collect();
    let inserted = matched.iter().enumerate().filter(|(_, old)| **old < 0);
    for (placed, (new, &old)) in inserted.enumerate() {
        let mut from = -1;
        if old < -1 {
            let old = -2 - old;
            let i = moved.partition_point(|&row| row < old);
            let removed_before = removed.partition_point(|&row| row < old);
            from = old + i as isize - removed_before as isize + prefix(&tree, i + 1).shift;
            adjust(&mut tree, i, -1, 0);
            adjust(&mut tree, i + 1, 0, -1);
        }
        let rank = new as isize - placed as isize - 1;
        let predecessor = rank + kept_before.partition_point(|&kept| kept <= rank) as isize;
        let cutoff = moved.partition_point(|&row| row <= predecessor);
        places[new * 2] = new as isize + prefix(&tree, cutoff).pending;
        places[new * 2 + 1] = from;
        adjust(&mut tree, cutoff, 0, 1);
    }
}

#[test]
fn a_merge_tells_which_rows_leave_and_which_only_move() {
    let merged = |matched: &[isize], old_count| {
        let (mut matched, mut removed) = (matched.to_vec(), vec![0; old_count]);
        let count = merge(&mut matched, &mut removed, &mut []);
        (matched, removed[..count].to_vec())
    };
    assert_eq!(merged(&[0, 1, 2], 3), (vec![0, 1, 2], vec![]));
    assert_eq!(merged(&[], 4), (vec![], vec![0, 1, 2, 3]));
    assert_eq!(merged(&[-1, -1], 0), (vec![-1, -1], vec![]));
    assert_eq!(merged(&[0, -1, 1, 2, 3], 4), (vec![0, -1, 1, 2, 3], vec![]));
    assert_eq!(merged(&[2, 0, 1, -1], 4), (vec![-4, 0, 1, -1], vec![2, 3]));
    assert_eq!(merged(&[0, -4, 1], 3), (vec![0, -4, 1], vec![2]));
    assert_eq!(merged(&[1, -2], 2), (vec![1, -2], vec![0]));
}

#[test]
fn a_row_is_matched_once_and_a_wrong_match_is_a_new_row() {
    for wrong in [0, 2, 3, isize::MAX, isize::MIN, -2, -4, -5] {
        let mut matched = [0, 2, wrong, 1];
        let mut removed = [0; 3];
        assert_eq!(merge(&mut matched, &mut removed, &mut []), 1, "{wrong}");
        assert_eq!((matched, removed[0]), ([0, -4, -1, 1], 2), "{wrong}");
    }
}

#[test]
fn a_plan_makes_the_new_list_from_any_old_one() {
    let mut seed = 0x5EED_u64;
    let mut draw = |count: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % count
    };
    for round in 0..4000 {
        let old_count = draw(24);
        let given: Vec<_> = (0..draw(24))
            .map(|_| match draw(if round % 2 == 0 { 40 } else { 6 }) {
                0 => -1,
                1 => -2 - draw(old_count + 1) as isize,
                n => (n - 2) as isize,
            })
            .collect();
        let mut matched = given.clone();
        let mut removed = vec![0; old_count];
        let mut places = vec![-1; given.len() * 2];
        let count = merge(&mut matched, &mut removed, &mut places);
        let removed = &removed[..count];
        let mut wanted = Vec::new();
        for (new, &old) in given.iter().enumerate() {
            let row = if old < -1 { -2 - old } else { old };
            let is_known = row >= 0 && row < old_count as isize && !wanted.contains(&row);
            wanted.push(if is_known { row } else { (old_count + new) as isize });
        }
        let mut rows: Vec<_> = (0..old_count as isize).collect();
        for &old in removed.iter().rev().filter(|&&old| !matched.contains(&(-2 - old))) {
            assert_eq!(rows.remove(old as usize), old);
        }
        for (new, &old) in matched.iter().enumerate() {
            let place = [places[new * 2], places[new * 2 + 1]];
            if old < -1 {
                let row = rows.remove(place[1] as usize);
                assert_eq!(row, -2 - old);
                rows.insert(place[0] as usize, row);
            } else if old == -1 {
                assert_eq!(place[1], -1);
                rows.insert(place[0] as usize, (old_count + new) as isize);
            } else {
                assert_eq!(place, [-1; 2]);
            }
        }
        assert_eq!(rows, wanted, "{given:?}");
        assert!(matched.iter().filter(|old| **old >= 0).is_sorted_by(|a, b| a < b));
    }
}

#[test]
fn a_single_move_leaves_the_other_rows_in_place() {
    for n in 2..40 {
        for to in 0..n - 1 {
            for from in to + 1..n {
                let mut rows: Vec<isize> = (0..n as isize).collect();
                rows[to..=from].rotate_right(1);
                let mut removed = vec![0; n];
                assert_eq!(merge(&mut rows, &mut removed, &mut []), 1);
                assert_eq!((removed[0], rows[to]), (from as isize, -2 - from as isize));
                assert_eq!(rows.iter().filter(|old| **old < 0).count(), 1);
            }
        }
    }
}

#[test]
fn increasing_subsequence_reports_unchanged_rows_and_equal_keys() {
    for values in [&[][..], &[5], &[1, 2, 3, 4]] {
        assert_eq!(subsequence(values.to_vec()), values);
    }
    for values in [&[4, 3, 2, 1][..], &[2, 2, 2]] {
        assert_eq!(subsequence(values.to_vec()).len(), 1);
    }
}

#[test]
fn increasing_subsequence_keeps_input_order() {
    let values = [10, 9, 2, 5, 3, 7, 101, 18];
    let kept = subsequence(values.to_vec());
    assert_eq!(kept.len(), 4);
    assert!(kept.is_sorted_by(|a, b| a < b));
    let mut remaining = values.iter();
    for value in &kept {
        assert!(remaining.any(|item| item == value));
    }
}

#[test]
fn one_moved_or_repeated_row_leaves_the_others_in_place() {
    let kept = |rows: &[isize]| subsequence(rows.to_vec());
    let rows: Vec<isize> = (0..32).collect();
    for from in 0..rows.len() {
        for to in (0..rows.len()).filter(|&to| to != from) {
            let mut moved = rows.clone();
            let row = moved.remove(from);
            moved.insert(to, row);
            let mut expected = rows.clone();
            expected.remove(if from.abs_diff(to) == 1 { from.max(to) } else { from });
            assert_eq!(kept(&moved), expected, "{from} {to}");
        }
        let mut repeated = rows.clone();
        repeated.insert(from, rows[from]);
        assert_eq!(kept(&repeated), rows, "{from}");
    }
    assert_eq!(kept(&[0, 3, 1, 4, 2]), [0, 1, 2]);
    assert_eq!(kept(&[0, 4, 5, 1, 2, 6]), [0, 1, 2, 6]);
    assert_eq!(kept(&[0, 4, 5, 6, 1, 2]), [0, 4, 5, 6]);
    assert_eq!(kept(&[4, 0, 1, 1, 3, 2, 5, 6]), [0, 1, 2, 5, 6]);
}

#[test]
fn repeated_matches_at_the_edges_leave_the_other_occurrence_unmatched() {
    let mut matched = [0, 1, 3, 4];
    let mut removed = [0; 5];
    assert_eq!(merge(&mut matched, &mut removed, &mut []), 1);
    assert_eq!(removed[0], 2);
    assert_eq!(matched, [0, 1, 3, 4]);

    let mut matched = [0, 1, 0, 2, 3];
    assert_eq!(merge(&mut matched, &mut removed[..4], &mut []), 0);
    assert_eq!(matched, [0, 1, -1, 2, 3]);
}

#[test]
fn sorted_insertions_leave_every_matched_row_in_place() {
    let mut removed = [0; 491];
    for count in [0, 1, 2, 3, 4, 8, 16, 30, 31, 32, 64, 125, 200] {
        let expected: Vec<_> = std::iter::repeat_n(-1, count).chain(0..491).collect();
        let mut matched = expected.clone();
        let mut places = vec![-1; 2 * matched.len()];
        assert_eq!(merge(&mut matched, &mut removed, &mut places), 0);
        assert_eq!(matched, expected);
        for (index, pair) in places.chunks_exact(2).take(count).enumerate() {
            assert_eq!(pair, [index as isize, -1]);
        }
    }
}
