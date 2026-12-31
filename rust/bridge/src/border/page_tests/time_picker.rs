use super::{key_entry::*, *};
use crate::mac_display::Shown as Part;

const NONE: u8 = u8::MAX;
const HANDLED: u8 = 1;
const LEFT: u8 = 8;
const REPORTS: u8 = 32;
const SHIFTED: i64 = 1 << 17;
const TAB: i64 = 48;
const ESCAPE: i64 = 53;
const BACKSPACE: i64 = 51;
const LEFT_ARROW: i64 = 123;
const RIGHT_ARROW: i64 = 124;
const ROW: [i64; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
const KEYPAD: [i64; 10] = [82, 83, 84, 85, 86, 87, 88, 89, 91, 92];

const LOCKED: i64 = 2;
const BUSY: i64 = 3;
const SHOWN: i64 = 4;
const VEILED: i64 = 5;
const REFUSES: i64 = 6;
const SHUTS: i64 = 7;

fn record(fields: &[(&str, i64)]) -> Vec<u8> {
    let mut bytes = vec![7];
    bytes.extend((fields.len() as u32).to_le_bytes());
    for &(name, value) in fields {
        bytes.extend(&string(name)[1..]);
        bytes.extend(int(value));
    }
    bytes
}

fn pair(hours: i64, minutes: i64) -> Vec<u8> { record(&[("hours", hours), ("minutes", minutes)]) }

fn source(value: &str) -> String {
    format!(r#"state log = ""
state time = {value}
state locked = false
state busy = false
state shown = true
state veiled = false
state refuses = false
state shuts = 0
VStack {{
    if shown {{ VStack {{ TimePicker(time: time).disabled(locked).hidden(veiled).id("time").frame(width: 200, height: 30)
        .onChange {{ log = log + "\(newValue.hours):\(newValue.minutes) "; emit("changed", newValue.minutes)
            if !refuses {{ time = newValue }}
            if shuts == 2 {{ locked = true }}; if shuts == 4 {{ shown = false }}; if shuts == 5 {{ veiled = true }} }} }}.busy(busy) }}
    TextField("Name").id("name")
}}"#)
}

const TWO: &str = r#"["hours": 9, "minutes": 5]"#;
const THREE: &str = r#"["hours": 9, "minutes": 5, "seconds": 7]"#;

#[derive(Debug, PartialEq)]
struct Shown {
    values: Vec<i64>,
    frames: Vec<[f64; 4]>,
    focused: Option<u8>,
}

struct Picker {
    page: Page,
    editor: Vec<u8>,
    id: i64,
}

fn identity(page: &Page) -> i64 {
    i64::from_le_bytes(page.ask(&[string("editing")]).unwrap()[12..20].try_into().unwrap())
}

impl Picker {
    fn open(value: &str) -> Self { Self::of(Page::open(&source(value), LAYERS)) }
    fn of(page: Page) -> Self {
        let editor = page.focus("time");
        let id = identity(&page);
        Self { page, editor, id }
    }
    fn send(&self, event: &[Vec<u8>]) -> Vec<u8> { self.page.send(Some(&self.editor), event).unwrap() }
    fn key(&self, code: i64, flags: i64) -> u8 { self.send(&[int(11), int(code), vec![0], int(flags)])[4] }
    fn text(&self, text: &str) -> u8 { self.send(&[int(12), string(text)])[4] }
    fn types(&self, digits: &str) {
        for digit in digits.chars() { self.text(&digit.to_string()); }
    }
    fn select(&self, field: i64) -> u8 { self.send(&[int(18), int(field), int(field + 1)])[4] }
    fn leave(&self) { self.send(&[int(16), int(-1)]); }
    fn refocus(&mut self) {
        assert_eq!(self.page.send(None, &[int(16), int(self.id), int(0)]).unwrap()[4] & HANDLED, HANDLED);
        let editor = self.page.ask(&[string("editing")]).unwrap();
        let lease = u64::from_le_bytes(editor[0..8].try_into().unwrap()) as i64;
        self.editor = list(&[int(self.page.0 as i64), int(self.id), int(lease)]);
    }
    fn state(&self) -> Option<Shown> {
        let data = self.page.ask(&[string("timePicker"), int(self.id)])?;
        let count = u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize;
        assert_eq!(data.len(), 4 + count * 40 + 1);
        let number = |at: usize| f64::from_le_bytes(data[at..at + 8].try_into().unwrap());
        let frame = |at: usize| [number(at), number(at + 8), number(at + 16), number(at + 24)];
        let fields = (0..count).map(|field| 4 + field * 40);
        let values = fields.clone().map(|at| i64::from_le_bytes(data[at..at + 8].try_into().unwrap())).collect();
        let after = 4 + count * 40;
        Some(Shown {
            values,
            frames: fields.map(|at| frame(at + 8)).collect(),
            focused: Some(data[after]).filter(|&field| field != NONE),
        })
    }
    fn values(&self) -> Vec<i64> { self.state().unwrap().values }
    fn focused(&self) -> Option<u8> { self.state().unwrap().focused }
    fn told(&self) -> (Vec<i64>, Option<u8>) {
        let state = self.state().unwrap();
        (state.values, state.focused)
    }
    fn hit(&self, x: f64, y: f64) -> Option<u8> {
        self.page.ask(&[string("timePicker"), int(self.id), real(x), real(y)]).map(|data| {
            assert_eq!(data.len(), 1);
            data[0]
        })
    }
    fn centre(&self, field: usize) -> (f64, f64) {
        let [x, y, width, height] = self.state().unwrap().frames[field];
        (x + width / 2., y + height / 2.)
    }
    fn advance(&self, command: &[Vec<u8>]) -> Vec<u8> {
        let command = [b"LPS1".to_vec(), packed(command)].concat();
        read(loom_page_advance(self.page.0, command.as_ptr(), command.len()))
    }
    fn step_reply(&self, id: i64, field: i64, up: bool) -> Vec<u8> {
        self.advance(&[string("stepTime"), int(id), int(field), flag(up)])
    }
    fn step(&self, field: i64, up: bool) -> u8 { *self.step_reply(self.id, field, up).last().unwrap() }
    fn set(&self, slot: i64, value: Vec<u8>) { self.page.set(slot, value) }
    fn draw(&self, scale: f64) -> Drawn {
        let surface = list(&[int(300), int(480), real(0.1), int(1), int(1), int(LAYERS), vec![0], int(1)]);
        let answer = self.advance(&[string("render"), surface, list(&[])]);
        assert!(!answer.is_empty());
        let at = crate::with_page_snapshot(self.page.0, |s| s.session.instances().iter().position(|item| item.identity.0 as i64 == self.id)).flatten();
        let mut parts = crate::mac_display::shown(self.page.0, scale, at.unwrap() as u32);
        let control = parts.pop().unwrap();
        assert_eq!(control.kind, 13);
        let [left, top, ..] = control.frame;
        for part in &mut parts {
            part.frame[0] -= left;
            part.frame[1] -= top;
        }
        let (labels, fills): (Vec<Part>, Vec<Part>) = parts.into_iter().partition(|part| part.kind == 9);
        assert!(fills.iter().all(|fill| fill.kind == 4));
        Drawn { labels, fills }
    }
    fn token(&self, name: &str) -> [u8; 4] {
        bytes(crate::with_page_snapshot(self.page.0, |s| s.layout.theme.token(name)).unwrap())
    }
}

fn bytes(color: [f64; 4]) -> [u8; 4] { color.map(|part| (part * 255.).round() as u8) }

struct Drawn {
    labels: Vec<Part>,
    fills: Vec<Part>,
}

impl Drawn {
    fn texts(&self) -> Vec<&str> { self.labels.iter().map(|label| label.text.as_str()).collect() }
    fn frames(&self) -> Vec<[f64; 4]> { self.labels.iter().map(|label| label.frame).collect() }
    fn inks(&self) -> Vec<[u8; 4]> { self.labels.iter().map(|label| bytes(label.color)).collect() }
    fn fields(&self) -> Vec<[f64; 4]> {
        self.labels.iter().filter(|label| label.text != ":").map(|label| {
            let [x, y, width, height] = label.frame;
            [x - 3., y - 2., width + 6., height + 4.]
        }).collect()
    }
    fn colons(&self) -> Vec<[f64; 4]> { self.labels.iter().filter(|label| label.text == ":").map(|label| label.frame).collect() }
}

fn narrow(value: &str) -> Picker { Picker::of(Page::open(&source(value).replace("width: 200", "width: 120"), LAYERS)) }

fn holds(bytes: &[u8], name: &str) -> bool {
    bytes.windows(name.len()).any(|part| part == name.as_bytes())
}

#[cfg(target_os = "macos")]
#[test]
fn the_state_tells_values_frames_and_the_focused_field() {
    let two = Picker::open(TWO);
    let state = two.state().unwrap();
    assert_eq!((state.values.as_slice(), state.focused), (&[9, 5][..], Some(0)));
    assert_eq!(state.frames, [[33., 5., 46., 20.], [124., 5., 46., 20.]]);
    two.leave();
    assert_eq!(two.state().unwrap(), Shown { focused: None, ..state });
    let three = Picker::open(THREE).state().unwrap();
    assert_eq!(three.values, [9, 5, 7]);
    assert_eq!(three.frames.iter().map(|frame| frame[0]).collect::<Vec<_>>(), [-14., 77., 168.]);
}

#[cfg(target_os = "macos")]
#[test]
fn a_frame_brings_the_digits_and_the_colons_in_the_legacy_layout() {
    let midnight = narrow(r#"["hours": 0, "minutes": 0, "seconds": nil]"#);
    let first = midnight.draw(1.);
    assert_eq!(first.texts(), ["00", "00", ":"]);
    midnight.set(1, pair(9, 5));
    assert_eq!(midnight.draw(1.).texts(), ["09", "05", ":"]);
    midnight.set(1, pair(0, 0));
    assert_eq!(midnight.draw(1.).frames(), first.frames());

    let two = narrow(TWO);
    let drawn = two.draw(2.);
    assert_eq!(drawn.texts(), ["09", "05", ":"]);
    let fields = drawn.fields();
    assert_eq!(fields, two.state().unwrap().frames);
    let [x, y, width, height] = fields[1];
    assert_eq!((x + width, y), (120. - 30., ((30. - height) / 2.).round()));
    assert_eq!(fields[0][2], 40. + 6.);
    let colon = drawn.colons()[0];
    assert_eq!(colon, [x - colon[2] - 2., ((30. - colon[3]) / 2.).round(), 40., 16.]);

    let three = narrow(r#"["hours": 1, "minutes": 2, "seconds": 3]"#);
    let drawn = three.draw(2.);
    assert_eq!(drawn.texts(), ["01", "02", "03", ":", ":"]);
    let (fields, colons) = (drawn.fields(), drawn.colons());
    assert_eq!(fields, three.state().unwrap().frames);
    let [x, _, width, _] = fields[1];
    assert_eq!(x, ((120. - width) / 2.).round());
    assert_eq!(colons[0][0] + colons[0][2], x - 2.);
    assert_eq!(colons[1][0], x + width + 3.);
    assert_eq!(fields[2][0], x + width + colons[0][2] + 5.);
    assert_eq!(fields[0][0], x - fields[0][2] - colons[0][2] - 5.);

    assert_eq!(Picker::open(TWO).draw(2.).colons(), [[82., 7., 40., 16.]]);
    assert_eq!(Picker::open(THREE).draw(2.).colons().iter().map(|colon| colon[0]).collect::<Vec<_>>(), [35., 126.]);
}

#[cfg(target_os = "macos")]
#[test]
fn the_focused_field_is_filled_with_accent_and_its_digits_take_the_accent_text() {
    let picker = narrow(TWO);
    picker.leave();
    let [text, secondary, accent, accent_text] = ["text", "secondary", "accent", "accentText"].map(|name| picker.token(name));
    let idle = picker.draw(2.);
    assert!(idle.fills.is_empty());
    assert_eq!(idle.inks(), [text, text, secondary]);
    let mut picker = picker;
    picker.refocus();
    let focused = picker.draw(2.);
    assert_eq!(focused.fills.len(), 1);
    let fill = &focused.fills[0];
    assert_eq!((fill.frame, bytes(fill.color)), (focused.fields()[0], accent));
    assert_eq!(focused.inks(), [accent_text, text, secondary]);
    picker.key(TAB, 0);
    let next = picker.draw(2.);
    assert_eq!((next.fills.len(), next.fills[0].frame), (1, next.fields()[1]));
    assert_eq!(next.inks(), [text, accent_text, secondary]);
    picker.key(ESCAPE, 0);
    let left = picker.draw(2.);
    assert!(left.fills.is_empty());
    assert_eq!(left.inks(), [text, text, secondary]);
}

#[cfg(target_os = "macos")]
#[test]
fn the_drawn_digits_are_always_the_time_of_the_app() {
    let picker = narrow(TWO);
    picker.set(REFUSES, flag(true));
    picker.set(1, record(&[("hours", 18), ("minutes", 45), ("seconds", 30)]));
    assert_eq!(picker.draw(2.).texts(), ["18", "45", "30", ":", ":"]);
    picker.types("2");
    assert_eq!(picker.page.log(), "2:45 ");
    assert_eq!(picker.draw(2.).texts(), ["18", "45", "30", ":", ":"]);
}

#[cfg(target_os = "macos")]
#[test]
fn a_new_palette_recolours_the_digits() {
    let picker = narrow(TWO);
    picker.leave();
    let palette = [vec![7, 1, 0, 0, 0], string("text")[1..].to_vec(), list(&[real(1.), real(0.), real(0.), real(1.)])].concat();
    picker.advance(&[string("theme"), palette, vec![0]]);
    assert_eq!(picker.draw(2.).inks()[..2], [[255, 0, 0, 255]; 2]);
}

#[cfg(target_os = "macos")]
#[test]
fn digits_are_smoothed_at_scale_one_and_a_locked_picker_is_not_dimmed() {
    let picker = narrow(TWO);
    for (scale, smooth) in [(1., true), (2., false)] {
        for label in picker.draw(scale).labels {
            assert_eq!(label.label.windows(3).any(|part| part == [145, 0, 2]), smooth);
        }
    }
    picker.leave();
    let open = picker.draw(2.);
    picker.set(LOCKED, flag(true));
    let locked = picker.draw(2.);
    assert_eq!((locked.texts(), locked.inks(), locked.frames()), (open.texts(), open.inks(), open.frames()));
}

#[cfg(target_os = "macos")]
#[test]
fn a_time_that_is_no_record_and_one_with_no_seconds_read_as_in_swift() {
    assert_eq!(Picker::open("600").values(), [0, 0]);
    assert_eq!(Picker::open(r#"["hours": 9, "minutes": 5, "seconds": nil]"#).values(), [9, 5]);
    assert_eq!(Picker::open(r#"["hours": 9, "minutes": 5, "seconds": 40]"#).values(), [9, 5, 40]);
}

#[cfg(target_os = "macos")]
#[test]
fn a_point_names_its_field_unless_the_picker_is_shut() {
    let picker = Picker::open(THREE);
    for field in 0..3 {
        let (x, y) = picker.centre(field);
        assert_eq!(picker.hit(x, y), Some(field as u8));
    }
    let [x, y, width, _] = picker.state().unwrap().frames[0];
    assert_eq!(picker.hit(x + width + 4., y + 3.), Some(NONE));
    let (x, y) = picker.centre(1);
    for slot in [LOCKED, VEILED] {
        picker.set(slot, flag(true));
        assert_eq!(picker.hit(x, y), Some(NONE), "{slot}");
        picker.set(slot, flag(false));
    }
    assert_eq!(picker.hit(x, y), Some(1));
    picker.set(SHOWN, flag(false));
    assert_eq!((picker.hit(x, y), picker.state()), (None, None));
}

#[cfg(target_os = "macos")]
#[test]
fn another_kind_and_an_unknown_picker_give_no_answer() {
    let picker = Picker::open(TWO);
    picker.page.focus("name");
    let name = identity(&picker.page);
    for id in [name, 999_999] {
        assert_eq!(picker.page.ask(&[string("timePicker"), int(id)]), None);
        assert_eq!(picker.page.ask(&[string("timePicker"), int(id), real(1.), real(1.)]), None);
        assert_eq!(picker.step_reply(id, 0, true).last(), Some(&0));
    }
    assert_eq!((picker.values(), picker.page.log()), (vec![9, 5], String::new()));
}

#[cfg(target_os = "macos")]
#[test]
fn typed_digits_fill_the_fields_and_run_the_change_once() {
    let picker = Picker::open(TWO);
    assert_eq!(picker.text("1"), HANDLED | REPORTS);
    assert_eq!(picker.told(), (vec![1, 5], Some(0)));
    picker.text("7");
    assert_eq!(picker.told(), (vec![17, 5], Some(1)));
    picker.types("75");
    assert_eq!(picker.told(), (vec![17, 59], Some(0)));
    picker.types("29");
    assert_eq!(picker.told(), (vec![23, 59], Some(1)));
    assert_eq!(picker.page.log(), "1:5 17:5 17:7 17:59 2:59 23:59 ");
    for text in ["a", "12"] { assert_eq!(picker.text(text), 0, "{text}"); }
}

#[cfg(target_os = "macos")]
#[test]
fn a_leading_zero_is_the_first_digit_of_a_field() {
    let picker = Picker::open(THREE);
    picker.types("090507");
    assert_eq!(picker.told(), (vec![9, 5, 7], Some(0)));
}

#[cfg(target_os = "macos")]
#[test]
fn every_digit_key_of_the_row_and_the_keypad_types_its_digit() {
    let picker = Picker::open(TWO);
    for keys in [ROW, KEYPAD] {
        for (digit, code) in keys.into_iter().enumerate() {
            picker.select(0);
            picker.select(1);
            assert_eq!(picker.key(code, 0), HANDLED | REPORTS, "{code}");
            assert_eq!(picker.told(), (vec![9, digit as i64], Some(1)), "{code}");
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_selected_field_takes_the_digits_and_a_missing_one_is_refused() {
    let picker = Picker::open(TWO);
    assert_eq!(picker.select(1), HANDLED);
    assert_eq!(picker.focused(), Some(1));
    picker.text("3");
    assert_eq!(picker.select(1), HANDLED);
    picker.text("7");
    assert_eq!(picker.told(), (vec![9, 37], Some(0)));
    assert_eq!(picker.select(2), 0);
    assert_eq!(picker.focused(), Some(0));
}

#[cfg(target_os = "macos")]
#[test]
fn tab_and_arrows_stay_in_the_picker_and_wrap() {
    for (value, last) in [(TWO, 1), (THREE, 2)] {
        let picker = Picker::open(value);
        let forward = (1..=last).chain([0]);
        let backward = (0..=last).rev();
        for (code, flags) in [(TAB, 0), (RIGHT_ARROW, 0)] {
            for field in forward.clone() {
                assert_eq!(picker.key(code, flags), HANDLED);
                assert_eq!(picker.focused(), Some(field));
            }
        }
        for (code, flags) in [(TAB, SHIFTED), (LEFT_ARROW, 0)] {
            for field in backward.clone() {
                assert_eq!(picker.key(code, flags), HANDLED);
                assert_eq!(picker.focused(), Some(field));
            }
        }
        assert_eq!(picker.page.log(), "");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn escape_leaves_the_picker_and_focus_by_identity_starts_at_the_first_field() {
    let mut picker = Picker::open(TWO);
    picker.select(1);
    assert_eq!(picker.key(ESCAPE, 0), HANDLED | LEFT);
    assert_eq!(picker.focused(), None);
    assert_eq!(picker.page.send(Some(&picker.editor), &[int(12), string("3")]), None);
    picker.refocus();
    assert_eq!(picker.focused(), Some(0));
    picker.text("3");
    assert_eq!(picker.values(), [3, 5]);
}

#[cfg(target_os = "macos")]
#[test]
fn a_press_on_a_field_focuses_it() {
    let picker = Picker::open(TWO);
    picker.leave();
    let origin = picker.page.ask(&[string("bodyLayout"), string("time")]).unwrap();
    let number = |at: usize| f64::from_le_bytes(origin[at..at + 8].try_into().unwrap());
    let (x, y) = picker.centre(1);
    let press = [int(16), vec![0], real(number(0) + x), real(number(8) + y), int(1), flag(false)];
    assert_eq!(picker.page.send(None, &press).unwrap()[4] & HANDLED, HANDLED);
    assert_eq!(picker.focused(), Some(1));
}

#[cfg(target_os = "macos")]
#[test]
fn keys_without_a_meaning_do_not_start_the_pair_again() {
    let picker = Picker::open(TWO);
    picker.text("1");
    for code in [BACKSPACE, 36, 125, 126] { assert_eq!(picker.key(code, 0), 0, "{code}"); }
    picker.text("7");
    assert_eq!(picker.values(), [17, 5]);
}

#[cfg(target_os = "macos")]
#[test]
fn a_busy_picker_takes_tab_and_escape_but_no_digits_arrows_or_steps() {
    let picker = Picker::open(TWO);
    picker.set(BUSY, flag(true));
    for code in [ROW[1], KEYPAD[1], RIGHT_ARROW, LEFT_ARROW] { assert_eq!(picker.key(code, 0), 0, "{code}"); }
    assert_eq!(picker.text("1"), 0);
    assert_eq!((picker.step(0, true), picker.step(1, false)), (0, 0));
    assert_eq!((picker.told(), picker.page.log()), ((vec![9, 5], Some(0)), String::new()));
    assert_eq!(picker.key(TAB, 0), HANDLED);
    assert_eq!(picker.focused(), Some(1));
    assert_eq!(picker.key(ESCAPE, 0), HANDLED | LEFT);
}

#[cfg(target_os = "macos")]
#[test]
fn a_step_wraps_runs_the_change_once_and_delivers_its_effects_with_or_without_focus() {
    let picker = Picker::open(r#"["hours": 23, "minutes": 0]"#);
    picker.leave();
    let reply = picker.step_reply(picker.id, 0, true);
    assert_eq!(reply.last(), Some(&1));
    assert!(holds(&reply, "changed"));
    assert_eq!(picker.told(), (vec![0, 0], None));
    assert_eq!(picker.step(1, false), 1);
    assert_eq!(picker.step(0, false), 1);
    assert_eq!(picker.values(), [23, 59]);
    assert_eq!(picker.page.log(), "0:0 0:59 23:59 ");
}

#[cfg(target_os = "macos")]
#[test]
fn a_step_of_the_edited_field_starts_its_pair_again_and_one_of_another_does_not() {
    let picker = Picker::open(TWO);
    picker.text("1");
    assert_eq!(picker.step(0, true), 1);
    assert_eq!(picker.told(), (vec![2, 5], Some(0)));
    picker.text("3");
    assert_eq!(picker.values(), [3, 5]);
    picker.select(1);
    picker.select(0);
    picker.text("1");
    assert_eq!(picker.step(1, true), 1);
    picker.text("3");
    assert_eq!(picker.values(), [13, 6]);
}

#[cfg(target_os = "macos")]
#[test]
fn a_refused_step_changes_nothing() {
    let picker = Picker::open(TWO);
    for field in [2, 3, -1, i64::MAX] { assert_eq!(picker.step(field, true), 0, "{field}"); }
    for slot in [LOCKED, BUSY, VEILED] {
        picker.set(slot, flag(true));
        assert_eq!(picker.step(0, true), 0, "{slot}");
        picker.set(slot, flag(false));
    }
    picker.set(SHOWN, flag(false));
    assert_eq!(picker.step(0, true), 0);
    picker.set(SHOWN, flag(true));
    assert_eq!(picker.page.log(), "");
}

#[cfg(target_os = "macos")]
#[test]
fn a_time_of_the_app_starts_the_pair_again_only_in_the_edited_field() {
    let picker = Picker::open(TWO);
    picker.text("1");
    picker.set(1, pair(1, 30));
    picker.text("4");
    assert_eq!(picker.told(), (vec![14, 30], Some(1)));
    picker.select(0);
    picker.text("1");
    picker.set(1, pair(2, 30));
    picker.text("3");
    assert_eq!(picker.values(), [3, 30]);
}

#[cfg(target_os = "macos")]
#[test]
fn losing_the_seconds_moves_the_focus_to_the_minutes_and_starts_them_again() {
    for typed in ["2", "1"] {
        let picker = Picker::open(THREE);
        picker.select(2);
        picker.text(typed);
        picker.set(1, pair(9, 5));
        assert_eq!(picker.told(), (vec![9, 5], Some(1)));
        picker.text("3");
        assert_eq!(picker.told(), (vec![9, 3], Some(1)));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_refused_value_shows_the_time_of_the_app_again_and_starts_the_pair_again() {
    let picker = Picker::open(TWO);
    picker.set(REFUSES, flag(true));
    assert_eq!(picker.text("1"), HANDLED | REPORTS);
    assert_eq!(picker.told(), (vec![9, 5], Some(0)));
    picker.text("2");
    assert_eq!(picker.page.log(), "1:5 2:5 ");
    assert_eq!(picker.step(0, true), 1);
    assert_eq!(picker.told(), (vec![9, 5], Some(0)));
    picker.set(REFUSES, flag(false));
    picker.text("4");
    assert_eq!(picker.values(), [4, 5]);
}

#[cfg(target_os = "macos")]
#[test]
fn a_picker_whose_change_nobody_takes_shows_its_own_time_again() {
    let page = Page::open(r#"state log = ""
TimePicker(time: ["hours": 9, "minutes": 5]).id("time").frame(width: 200, height: 30)"#, LAYERS);
    let picker = Picker::of(page);
    assert_eq!(picker.text("1"), HANDLED | REPORTS);
    assert_eq!(picker.told(), (vec![9, 5], Some(0)));
    assert_eq!(picker.step(0, true), 1);
    assert_eq!(picker.values(), [9, 5]);
}

#[cfg(target_os = "macos")]
#[test]
fn disabling_hiding_or_removing_the_picker_ends_its_focus() {
    for (slot, on) in [(LOCKED, true), (VEILED, true), (SHOWN, false)] {
        let mut picker = Picker::open(TWO);
        picker.set(slot, flag(on));
        assert_eq!(picker.state().and_then(|state| state.focused), None, "{slot}");
        assert_eq!(picker.page.send(Some(&picker.editor), &[int(12), string("3")]), None);
        assert_eq!(picker.page.log(), "");
        picker.set(slot, flag(!on));
        if slot == SHOWN { picker = Picker::of(picker.page); } else { picker.refocus(); }
        assert_eq!(picker.focused(), Some(0));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_change_that_shuts_the_picker_ends_its_focus_and_is_told_once() {
    for (shuts, slot) in [(2, LOCKED), (4, SHOWN), (5, VEILED)] {
        for steps in [false, true] {
            let picker = Picker::open(TWO);
            picker.set(SHUTS, int(shuts));
            if steps { assert_eq!(picker.step(0, true), 1); } else { picker.text("1"); }
            assert_eq!(picker.state().and_then(|state| state.focused), None, "{slot} {steps}");
            assert_eq!(picker.page.log(), if steps { "10:5 " } else { "1:5 " });
            assert_eq!(picker.page.send(Some(&picker.editor), &[int(12), string("3")]), None);
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn native_key_presses_share_focus_and_pending_digits() {
    let picker = Picker::open(TWO);
    picker.select(1);
    assert_eq!(picker.key(ROW[0], 0), HANDLED | REPORTS);
    picker.set(BUSY, flag(true));
    assert_eq!(picker.key(LEFT_ARROW, 0), 0);
    picker.set(BUSY, flag(false));
    assert_eq!(picker.key(KEYPAD[5], 0), HANDLED | REPORTS);
    assert_eq!(picker.told(), (vec![9, 5], Some(0)));
}

#[test]
fn only_a_page_drawn_by_the_mac_tells_and_steps_its_time() {
    for (flags, tells) in [(FRAMES, false), (LAYERS, IS_MAC)] {
        let page = Page::open(&source(TWO), flags);
        let picker = Picker::of(page);
        assert_eq!(picker.state().is_some(), tells);
        assert_eq!(picker.hit(0., 0.).is_some(), tells);
        assert_eq!(picker.key(ROW[1], 0) != 0, tells);
        assert_eq!(picker.select(1) != 0, tells);
        assert_eq!(picker.step(0, true), u8::from(tells));
        assert_eq!(picker.page.log().is_empty(), !tells);
    }
}

const IS_MAC: bool = cfg!(target_os = "macos");

const DIRECT: i64 = 1 << 25;
const SHAPED: u32 = 1 << 7;

fn direct(value: &str) -> Picker {
    let page = Page::open(&source(value), DIRECT);
    let surface = list(&[int(300), int(480), real(0.1), int(1), int(1), int(DIRECT), vec![0], int(1)]);
    let command = [b"LPS1".to_vec(), packed(&[string("render"), surface, list(&[])])].concat();
    assert!(!read(loom_page_advance(page.0, command.as_ptr(), command.len())).is_empty());
    Picker::of(page)
}

fn editable(picker: &Picker) -> usize {
    let reply = picker.page.ask(&[string("editing")]).unwrap();
    u32::from_le_bytes(reply[8..12].try_into().unwrap()) as usize
}

#[test]
fn the_picker_is_an_editor_of_the_direct_page() {
    let picker = direct(TWO);
    assert!(editable(&picker) > 48);
    let reply = picker.page.ask(&[string("editing")]).unwrap();
    assert_eq!(reply[12..20], picker.id.to_le_bytes());
    let body: Vec<u32> = reply[20..48].chunks(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect();
    assert_eq!(body, [0, 0, 0, 0, u32::MAX, u32::MAX, 0]);
    assert!(editable(&Picker::open(TWO)) <= 48);
}

#[test]
fn the_direct_page_types_tabs_and_leaves_commands_alone() {
    let picker = direct(TWO);
    let pressed = |code: i64, letter: &str, flags: i64| picker.send(&[int(11), int(code), string(letter), int(flags)])[4] & HANDLED;
    assert_eq!(pressed(TAB, "\t", 1 << 20), 0);
    assert_eq!(picker.text("1") & HANDLED, HANDLED);
    assert_eq!(pressed(TAB, "\t", 0), HANDLED);
    assert_eq!(picker.text("7") & HANDLED, HANDLED);
    assert_eq!(picker.page.log(), "1:5 1:7 ");
}

#[test]
fn the_direct_page_shapes_the_digits_without_a_host_control() {
    let picker = direct(TWO);
    let at = crate::with_page_snapshot(picker.page.0, |s| s.session.instances().iter().position(|item| item.identity.0 as i64 == picker.id)).flatten();
    let parts = crate::mac_display::shown(picker.page.0, 2., at.unwrap() as u32);
    assert!(parts.iter().all(|part| part.kind != 13));
    let labels: Vec<&Part> = parts.iter().filter(|part| part.kind == 9).collect();
    assert_eq!(labels.iter().map(|label| label.text.as_str()).collect::<Vec<_>>(), ["09", "05", ":"]);
    assert!(labels.iter().all(|label| label.flags & SHAPED != 0));
}

#[test]
fn an_editor_from_an_earlier_focus_types_nothing() {
    let mut picker = direct(TWO);
    let earlier = picker.editor.clone();
    picker.leave();
    picker.refocus();
    picker.page.send(Some(&earlier), &[int(12), string("1")]);
    assert_eq!(picker.page.log(), "");
    picker.text("1");
    assert_eq!(picker.page.log(), "1:5 ");
}

#[test]
fn the_direct_page_moves_between_the_fields_with_the_arrows() {
    let picker = direct(TWO);
    assert_eq!(picker.key(RIGHT_ARROW, 0) & HANDLED, HANDLED);
    picker.text("7");
    assert_eq!(picker.key(LEFT_ARROW, 0) & HANDLED, HANDLED);
    picker.text("1");
    assert_eq!(picker.page.log(), "9:7 1:7 ");
}

#[test]
fn a_click_between_the_fields_keeps_the_focused_field() {
    let picker = direct(TWO);
    let origin = picker.page.ask(&[string("bodyLayout"), string("time")]).unwrap();
    let number = |at: usize| f64::from_le_bytes(origin[at..at + 8].try_into().unwrap());
    let press = |x: f64| picker.page.send(None, &[int(16), vec![0], real(number(0) + x), real(number(8) + 15.), int(1), flag(false)]).unwrap()[4] & HANDLED;
    assert_eq!(press(147.), HANDLED);
    press(100.);
    picker.text("7");
    assert_eq!(picker.page.log(), "9:7 ");
}

#[test]
fn a_resting_picker_of_the_direct_page_asks_for_no_frames() {
    let picker = direct(TWO);
    let schedule = || crate::page::motion_tests::schedule(picker.page.0);
    assert_eq!(schedule(), (false, f64::INFINITY));
    picker.leave();
    assert_eq!(schedule(), (false, f64::INFINITY));
}
