use super::{super::{field, window}, Input, Page};
use loom_bridge::{ElementKind, KeyChord, keyboard, with_page};

const UNSET: u32 = u32::MAX;
const GAME_FRAME: f64 = 1. / 60.;

#[derive(Clone, Copy)]
pub enum Mouse {
    Moved,
    Pressed,
    Released,
    Dragged,
}

fn keystroke(name: &str) -> String {
    let Some(chord) = KeyChord::parse(name) else { return name.to_owned() };
    let held = [(keyboard::CONTROL, "ctrl"), (keyboard::OPTION, "alt"), (keyboard::SHIFT, "shift"), (keyboard::COMMAND, "cmd")];
    let held = held.into_iter().filter(|(flag, _)| chord.modifiers & flag != 0).map(|(_, name)| name);
    let key = match &*chord.key {
        "return" => "enter",
        "delete" => "backspace",
        "forwarddelete" => "delete",
        key => key,
    };
    held.chain([key]).collect::<Vec<_>>().join("-")
}

impl Page {
    pub fn mouse(&self, mouse: Mouse, at: [f64; 2], is_secondary: bool, clicks: u32) {
        let [x, y] = at.map(|side| side as f32);
        window::loom_host_send_mouse(mouse as u32, x, y, is_secondary, clicks);
    }

    pub fn click(&self, at: [f64; 2], is_secondary: bool) {
        for mouse in [Mouse::Moved, Mouse::Pressed, Mouse::Released] {
            self.mouse(mouse, at, is_secondary, 1);
        }
    }

    pub fn drop_files(&self, at: [f64; 2], paths: &[String], is_released: bool) {
        let [x, y] = at.map(|side| side as f32);
        if let Some(paths) = field::sanitized_c_box(&paths.join("\n")) {
            window::loom_host_send_files(x, y, paths.as_ref(), is_released);
        }
    }

    pub fn wheel_by(&self, at: [f64; 2], by: [f64; 2]) {
        let [[x, y], [dx, dy]] = [at, by].map(|pair| pair.map(|side| side as f32));
        window::loom_host_send_scroll(x, y, dx, dy);
    }

    pub fn swipe(&self, at: [f64; 2], by: f64) {
        window::loom_host_send_swipe(at[0] as f32, at[1] as f32, by as f32);
    }

    pub fn zoom(&self, at: [f64; 2], scale: f64) {
        window::loom_host_send_pinch(at[0] as f32, at[1] as f32, scale as f32);
    }

    pub fn compose(&self, text: &str, selected: Option<[u32; 2]>) {
        let [start, end] = selected.unwrap_or([UNSET; 2]);
        if let Some(text) = field::sanitized_c_box(text) {
            window::loom_host_send_text(1, text.as_ref(), start, end);
        }
    }

    pub fn commit(&self, text: &str) {
        if let Some(text) = field::sanitized_c_box(text) {
            window::loom_host_send_text(0, text.as_ref(), UNSET, UNSET);
        }
    }

    pub fn type_character(&self, character: &str) {
        if let Some(text) = field::sanitized_c_box(character) {
            window::loom_host_send_key(text.as_ref(), true, false);
        }
    }

    pub fn press_key(&self, name: &str, is_held: bool) -> bool {
        field::sanitized_c_box(&keystroke(name)).is_some_and(|name| window::loom_host_send_key(name.as_ref(), false, is_held))
    }

    pub fn lift_key(&self, name: &str) -> bool {
        field::sanitized_c_box(&keystroke(name)).is_some_and(|name| window::loom_host_send_key_up(name.as_ref()))
    }

    pub fn fill(&self, id: &str, text: &str) -> bool {
        let field = with_page(self.0.id, |page| {
            let instance = page.named_instance(id)?;
            Some(page.snapshot().ok()?.session.instances().get(instance as usize)?.identity.0)
        });
        let Some(field) = field.flatten() else { return false };
        let place = [Input::Int(self.0.id as i64), Input::Int(field as i64)];
        let is_done = self.command(&[Input::Text("writeField"), Input::List(&place), Input::Text(text)]);
        self.changed();
        is_done
    }

    pub fn scroll_first(&self, distance: f64) {
        with_page(self.0.id, |page| {
            let instances = page.snapshot().ok()?.session.instances();
            let first = instances.iter().find(|item| item.kind == ElementKind::Scroll as u8)?.identity;
            page.scroll_by_key(first, distance, false)
        });
        self.changed();
    }

    pub fn play(&self, seconds: f64) -> f64 {
        let is_running = || self.ask(&[Input::Text("gameRunning")]).is_some_and(|answer| answer.first() == Some(&1));
        let passed = if seconds > GAME_FRAME && is_running() { GAME_FRAME } else { seconds };
        self.wait(passed);
        passed
    }
}
