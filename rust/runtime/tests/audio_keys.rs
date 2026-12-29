#![forbid(unsafe_code)]

use loom_runtime::layout::page::affects_layout;

#[test]
fn sound_and_audio_props_leave_the_layout_alone() {
    let (sound, audio) = (220, 221);
    assert!(!affects_layout(sound));
    assert!(!affects_layout(audio));
}
