use crate::find_text::unit;

#[test]
fn only_the_third_click_takes_the_paragraph() {
    let units = |whole| {
        (1..=5)
            .map(|clicks| unit(clicks, whole))
            .collect::<Vec<u8>>()
    };
    assert_eq!(units(false), [0, 1, 2, 1, 1]);
    assert_eq!(units(true), [0, 3, 2, 3, 3]);
}
