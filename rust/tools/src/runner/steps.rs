use loom_compiler::fixture::COMMANDS;

pub fn validate(name: &str, count: usize, keys: &[&str], unary: bool) -> Result<(), String> {
    let (size, labels): (usize, &[&str]) = if unary {
        (1, &[])
    } else {
        match name {
            "set" => (0, keys),
            "tap" | "menu" => (1, &["x", "y"]),
            "type" | "select" | "swipe" => (2, &[]),
            "advance" | "expect" | "focus" | "key" => (1, &[]),
            "scroll" => (usize::from(!keys.contains(&"to")), &["id", "to"]),
            "handle" => (1, &["args"]),
            "expectCall" | "expectEvent" => (1, &["args", "count"]),
            "move" => {
                return if count == if keys.contains(&"to") { 1 } else { 2 }
                    && keys.iter().all(|&key| key == "to")
                {
                    Ok(())
                } else {
                    Err(BAD_MOVE.into())
                };
            }
            other => {
                return Err(format!(
                    "unknown test command {other}; commands: {}",
                    COMMANDS.join(", ")
                ));
            }
        }
    };
    if count == size && (name == "set" && !unary || keys.iter().all(|key| labels.contains(key))) {
        return Ok(());
    }
    let extra = if labels.is_empty() {
        String::new()
    } else {
        let mut names = labels.to_vec();
        names.sort();
        format!(" and optional {}", names.join(", "))
    };
    Err(format!("{name} expects {size} positional arguments{extra}"))
}

pub const BAD_MOVE: &str = "move takes a row id and its new index: move(\"row-id\", to: 2)";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_shapes_and_errors() {
        assert_eq!(validate("scroll", 0, &["to", "id"], false), Ok(()));
        assert_eq!(validate("scroll", 1, &["id"], false), Ok(()));
        assert_eq!(validate("move", 1, &["to"], false), Ok(()));
        assert_eq!(validate("move", 2, &["to"], false), Err(BAD_MOVE.into()));
        assert_eq!(
            validate("tap", 2, &[], false),
            Err("tap expects 1 positional arguments and optional x, y".into())
        );
        assert_eq!(
            validate("set", 1, &["z", "a"], false),
            Err("set expects 0 positional arguments and optional a, z".into())
        );
        assert!(validate("scenario", 1, &[], true).is_ok());
        assert!(validate("fixture", 0, &[], true).is_err());
        assert!(validate("scenario", 1, &[], false).is_err());
    }
}
