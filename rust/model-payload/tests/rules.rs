use loom_model_payload::Rule;

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn integers(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn shorts(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

#[test]
fn finite_rejects_infinities_and_every_nan() {
    assert!(Rule::Finite.holds(&[]));
    assert!(Rule::Finite.holds(&floats(&[0.0, -0.0, f32::MAX, f32::MIN, 1e-45])));
    for bad in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN, -f32::NAN] {
        assert!(!Rule::Finite.holds(&floats(&[1.0, bad, 2.0])));
    }
    assert!(!Rule::Finite.holds(&integers(&[0x7f80_0001])));
    assert!(!Rule::Finite.holds(&integers(&[0xffff_ffff])));
}

#[test]
fn within_answers_as_the_absolute_value_comparison() {
    let samples = [
        0.0,
        -0.0,
        1e-45,
        29.999998,
        30.0,
        -30.0,
        30.000002,
        -30.000002,
        1000.0,
        1000.0001,
        1e9,
        -1e9,
        1.0000001e9,
        f32::MAX,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
        -f32::NAN,
    ];
    for bound in [30.0, 1000.0, 1e9] {
        assert!(Rule::Within(bound).holds(&[]));
        for value in samples {
            let expected = value.abs() <= bound;
            assert_eq!(Rule::Within(bound).holds(&floats(&[0.5, value])), expected);
        }
    }
}

#[test]
fn indices_need_a_value_and_stay_below_the_vertex_count() {
    assert!(!Rule::Indices(3).holds(&[]));
    assert!(Rule::Indices(3).holds(&integers(&[0, 1, 2])));
    assert!(!Rule::Indices(3).holds(&integers(&[0, 3, 2])));
    assert!(!Rule::Indices(3).holds(&integers(&[u32::MAX])));
}

#[test]
fn joints_stay_below_the_joint_count() {
    assert!(Rule::Joints(0).holds(&[]));
    assert!(Rule::Joints(2).holds(&shorts(&[0, 1, 1, 0])));
    assert!(!Rule::Joints(2).holds(&shorts(&[0, 2, 1, 0])));
    assert!(!Rule::Joints(0).holds(&shorts(&[0])));
}

#[test]
fn shares_lie_in_range_and_sum_to_one() {
    assert!(Rule::Shares.holds(&floats(&[0.5, 0.5, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0])));
    assert!(!Rule::Shares.holds(&floats(&[0.5, 0.4, 0.0, 0.0])));
    assert!(!Rule::Shares.holds(&floats(&[1.5, -0.5, 0.0, 0.0])));
    assert!(!Rule::Shares.holds(&floats(&[f32::NAN, 1.0, 0.0, 0.0])));
}

#[test]
fn times_ascend_and_end_by_the_duration() {
    assert!(Rule::Times(1.0).holds(&floats(&[0.0, 0.5, 0.5, 1.01])));
    assert!(!Rule::Times(1.0).holds(&floats(&[0.5, 0.25])));
    assert!(!Rule::Times(1.0).holds(&floats(&[0.0, 1.02])));
    assert!(!Rule::Times(1.0).holds(&floats(&[-0.1])));
    assert!(!Rule::Times(1.0).holds(&floats(&[f32::NAN])));
}

#[test]
fn rotations_are_unit_quaternions() {
    assert!(Rule::Rotations.holds(&floats(&[0.0, 0.0, 0.0, 1.0, 0.5, 0.5, 0.5, 0.5])));
    assert!(!Rule::Rotations.holds(&floats(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0])));
    assert!(!Rule::Rotations.holds(&floats(&[0.0, 0.0, 0.0, 2.0])));
}

#[test]
fn within_matches_the_plain_comparison_for_every_bound_and_value() {
    let bounds = [
        30.0,
        1000.0,
        1e9,
        0.0,
        -0.0,
        f32::MIN_POSITIVE,
        f32::MAX,
        f32::INFINITY,
        -1.0,
        -30.0,
        f32::NEG_INFINITY,
        f32::NAN,
        -f32::NAN,
    ];
    for bound in bounds {
        let above = f32::from_bits(bound.abs().to_bits().wrapping_add(1));
        let below = f32::from_bits(bound.abs().to_bits().wrapping_sub(1));
        let values = [
            f32::NAN,
            -f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            bound,
            -bound,
            above,
            -above,
            below,
            -below,
            0.0,
            -0.0,
            1e-45,
            f32::MAX,
            f32::MIN,
        ];
        assert!(Rule::Within(bound).holds(&[]));
        for value in values {
            let plain = [0.0, value].iter().all(|v| v.abs() <= bound);
            let answer = Rule::Within(bound).holds(&floats(&[0.0, value]));
            assert_eq!(answer, plain, "bound {bound} value {value}");
        }
    }
}
