use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub size: f64,
    pub weight: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Appearance {
    pub colors: Option<BTreeMap<String, String>>,
    pub fonts: Option<BTreeMap<String, Font>>,
}

impl Appearance {
    fn decode(bytes: &[u8]) -> Option<Self> {
        use loom_compiler::Value;
        let Value::Record(root) = loom_compiler::json::read(bytes, usize::MAX, 512, false)? else {
            return None;
        };
        let colors = match root.get("colors") {
            None | Some(Value::Null) => None,
            Some(Value::Record(record)) => {
                let mut colors = BTreeMap::new();
                for (key, value) in record.iter() {
                    let Value::String(text) = value else {
                        return None;
                    };
                    colors.insert(key.to_string(), text.to_string());
                }
                Some(colors)
            }
            Some(_) => return None,
        };
        let fonts = match root.get("fonts") {
            None | Some(Value::Null) => None,
            Some(Value::Record(record)) => {
                let mut fonts = BTreeMap::new();
                for (key, value) in record.iter() {
                    let Value::Record(font) = value else {
                        return None;
                    };
                    let size = match font.get("size")? {
                        Value::Int(number) => *number as f64,
                        Value::Double(number) => *number,
                        _ => return None,
                    };
                    let Value::String(weight) = font.get("weight")? else {
                        return None;
                    };
                    fonts.insert(
                        key.to_string(),
                        Font {
                            size,
                            weight: weight.to_string(),
                        },
                    );
                }
                Some(fonts)
            }
            Some(_) => return None,
        };
        Some(Self { colors, fonts })
    }
}

impl Appearance {
    pub fn read(path: Option<&Path>) -> Option<Self> {
        match path.filter(|path| path.exists()) {
            Some(path) => Self::decode(&std::fs::read(path).ok()?),
            None => Some(Self::default()),
        }
    }

    pub fn refresh(&mut self, path: Option<&str>) -> bool {
        let Some(next) = Self::read(path.map(Path::new)).filter(|next| next != self) else {
            return false;
        };
        *self = next;
        true
    }

    pub fn rgba(text: &str) -> Option<u32> {
        let digits = text.strip_prefix('#')?;
        let value = u32::from_str_radix(digits, 16).ok()?;
        match digits.len() {
            6 => Some(value << 8 | 255),
            8 => Some(value),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_accept_optional_trailing_alpha() {
        assert_eq!(Appearance::rgba("#FaAb00"), Some(0xfaab00ff));
        assert_eq!(Appearance::rgba("#00112280"), Some(0x00112280));
        for invalid in ["#fff", "#abcdefg", "#0011223", "112233", "#123456789"] {
            assert_eq!(Appearance::rgba(invalid), None);
        }
    }

    #[test]
    fn bad_font_records_invalidate_the_whole_edit() {
        let valid = Appearance::decode(
            br#"{"colors":{"ink":"red"},"fonts":{"body":{"size":12.5,"weight":"bold"}}}"#,
        )
        .unwrap();
        assert_eq!(valid.colors.unwrap()["ink"], "red");
        assert_eq!(valid.fonts.unwrap()["body"].size, 12.5);
        assert!(Appearance::decode(br#"{"fonts":{"body":{"weight":"bold"}}}"#).is_none());
        assert!(Appearance::decode(br#"{"fonts":{"body":{"weight":2,"size":14}}}"#).is_none());
        assert!(Appearance::decode(br#"{"colors":{"ink":3}}"#).is_none());
        assert_eq!(Appearance::read(None), Some(Appearance::default()));
    }
}
