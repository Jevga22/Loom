use super::told::join_value;
use super::{Allowed, Role, ToldRole};

#[derive(Clone, Copy, Debug, Default)]
pub struct HostedPart<'a> {
    pub role: Option<&'a str>,
    pub view_role: Option<ToldRole>,
    pub is_secret: bool,
    pub is_enabled: bool,
    pub offers: Allowed,
    pub label: &'a str,
    pub value: HostedValue<'a>,
}

#[derive(Clone, Copy, Debug, Default)]
pub enum HostedValue<'a> {
    #[default]
    Nothing,
    State(bool),
    Number(i64),
    Text(&'a str),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostedTold {
    pub role: ToldRole,
    pub allowed: Allowed,
    pub on: Option<bool>,
    pub label: String,
    pub value: String,
}

fn hosted_role(name: &str) -> Option<ToldRole> {
    match name {
        "incrementor" => Some(ToldRole::Slider),
        "busyIndicator" | "button" | "checkBox" | "group" | "image" | "link" | "radioButton" | "sensitive" | "slider" | "staticText" => {
            Role::named(name).and_then(ToldRole::plain)
        }
        _ => None,
    }
}

impl HostedPart<'_> {
    pub fn told(&self) -> HostedTold {
        let role = if self.is_secret {
            ToldRole::Secret
        } else {
            self.role.and_then(hosted_role).or(self.view_role).unwrap_or_default()
        };
        let mut told = HostedTold { role, allowed: self.allowed(), label: self.label.into(), ..Default::default() };
        if matches!(role, ToldRole::CheckBox | ToldRole::RadioButton | ToldRole::Toggle) {
            told.on = Some(match self.value {
                HostedValue::State(on) => on,
                HostedValue::Number(n) => n != 0,
                HostedValue::Text(_) | HostedValue::Nothing => false,
            });
        } else if !self.is_secret {
            told.value = match self.value {
                HostedValue::Nothing => String::new(),
                HostedValue::State(on) => on.to_string(),
                HostedValue::Number(n) => n.to_string(),
                HostedValue::Text(text) => text.into(),
            };
        }
        if role == ToldRole::Text { join_value(&mut told.label, &mut told.value); }
        told
    }

    fn allowed(&self) -> Allowed {
        let always = [Allowed::REVEAL];
        let enabled = [Allowed::REVEAL, Allowed::PRESS, Allowed::MENU, Allowed::ADJUST];
        self.offers.only(if self.is_enabled { &enabled } else { &always })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(role: Option<&str>, label: &str, value: HostedValue<'_>) -> (ToldRole, Option<bool>, String, String) {
        let told = HostedPart { role, label, value, is_enabled: true, ..Default::default() }.told();
        (told.role, told.on, told.label, told.value)
    }

    #[test]
    fn a_hosted_part_is_read_by_the_role_its_view_names() {
        for (name, role) in [
            ("busyIndicator", ToldRole::Progress), ("button", ToldRole::Button), ("checkBox", ToldRole::CheckBox),
            ("group", ToldRole::Group), ("image", ToldRole::Image), ("incrementor", ToldRole::Slider), ("link", ToldRole::Link),
            ("radioButton", ToldRole::RadioButton), ("sensitive", ToldRole::Text), ("slider", ToldRole::Slider), ("staticText", ToldRole::Text),
            ("window", ToldRole::Group), ("", ToldRole::Group),
        ] {
            assert_eq!(told(Some(name), "", HostedValue::Nothing).0, role, "{name}");
        }
        let row = HostedPart { view_role: Some(ToldRole::Row), ..Default::default() };
        assert_eq!(row.told().role, ToldRole::Row);
        assert_eq!(HostedPart { role: Some("window"), ..row }.told().role, ToldRole::Row);
        assert_eq!(HostedPart { role: Some("button"), ..row }.told().role, ToldRole::Button);
    }

    #[test]
    fn a_hosted_control_tells_its_state_and_any_other_part_its_value() {
        use HostedValue::{Nothing, Number, State, Text};
        let on = |value| told(Some("checkBox"), "Mute", value);
        for (value, state) in [(State(true), true), (State(false), false), (Number(1), true), (Number(0), false), (Text("1"), false), (Nothing, false)] {
            assert_eq!(on(value), (ToldRole::CheckBox, Some(state), "Mute".into(), String::new()));
        }
        for (value, text) in [(State(true), "true"), (Number(40), "40"), (Text("Loud"), "Loud"), (Nothing, "")] {
            assert_eq!(told(Some("slider"), "Volume", value), (ToldRole::Slider, None, "Volume".into(), text.into()));
        }
    }

    #[test]
    fn a_hosted_text_is_read_once_with_its_value() {
        for (label, value, read) in [("", "Hello", "Hello"), ("Hello", "Hello", "Hello"), ("Name", "Ann", "Name, Ann"), ("Name", "", "Name")] {
            assert_eq!(told(Some("staticText"), label, HostedValue::Text(value)), (ToldRole::Text, None, read.into(), String::new()));
        }
    }

    #[test]
    fn a_secret_hosted_part_tells_no_value() {
        let part = HostedPart { role: Some("staticText"), is_secret: true, label: "Code", value: HostedValue::Text("1234"), ..Default::default() };
        assert_eq!(part.told(), HostedTold { role: ToldRole::Secret, label: "Code".into(), ..Default::default() });
    }

    #[test]
    fn a_disabled_hosted_part_can_only_be_revealed() {
        let all = Allowed(Allowed::PRESS.0 | Allowed::MENU.0 | Allowed::ADJUST.0 | Allowed::REVEAL.0);
        let part = HostedPart { offers: all, is_enabled: true, ..Default::default() };
        assert_eq!(part.told().allowed, all);
        assert_eq!(HostedPart { is_enabled: false, ..part }.told().allowed, Allowed::REVEAL);
        assert_eq!(HostedPart { offers: Allowed(Allowed::FOCUS.0 | Allowed::EDIT.0), ..part }.told().allowed, Allowed::default());
    }
}
