use super::{guard, lend};
use crate::{FAILED_ANSWER, LoomBridgeAnswer, bytes};
#[cfg(not(feature = "language-server"))]
#[path = "../../../tools/src/elements/query/selector.rs"]
mod selector;
#[cfg(feature = "language-server")]
use loom_tools::elements::query::selector;
use selector::{Comparison, Filter, Subject};

fn text(packet: &mut Vec<u8>, value: &str) {
    packet.extend((value.len() as u32).to_le_bytes());
    packet.extend(value.as_bytes());
}

fn predicates(source: &str) -> Vec<u8> {
    let mut packet = Vec::new();
    let filters = match selector::parse(source) {
        Err(error) => {
            text(&mut packet, &error);
            return packet;
        }
        Ok(filters) => filters,
    };
    text(&mut packet, "");
    packet.extend((filters.len() as u32).to_le_bytes());
    for filter in filters {
        match filter {
            Filter::Side(axis, comparison, number) => {
                text(&mut packet, "frame");
                packet.push(axis as u8);
                packet.push(comparison.code());
                packet.extend(number.to_le_bytes());
            }
            Filter::Row(subject, comparison, target) => {
                let (kind, field) = match subject {
                    Subject::Ancestor => ("ancestor", ""),
                    Subject::Parent => ("parent", ""),
                    Subject::Component => ("component", ""),
                    Subject::Overlaps => ("overlaps", ""),
                    Subject::Field(name) => ("field", name),
                    Subject::Style(name) => ("style", name),
                    Subject::Flag(name) => ("flag", name),
                    Subject::Clipped => ("flag", "clipped"),
                    Subject::Truncated => ("flag", "truncated"),
                };
                text(&mut packet, kind);
                text(&mut packet, field);
                text(&mut packet, comparison.sign());
                text(&mut packet, target);
            }
        }
    }
    packet
}

control_calls! {
    fn loom_inspection_selector(input:*const u8, length:usize) -> LoomBridgeAnswer = FAILED_ANSWER,
        bytes(|| {
            if length > selector::MAX_LENGTH {
                let mut packet = Vec::new();
                text(&mut packet, selector::TOO_LONG);
                return Some(packet);
            }
            lend(input, length, |input| Some(predicates(std::str::from_utf8(input?).ok()?)))
        });
    fn loom_inspection_compare(op:u8, actual:f64, target:f64) -> bool = false,
        Comparison::ALL.get(op as usize).is_some_and(|(_, op)| op.of(actual, target));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(values: &[&str]) -> Vec<u8> {
        let mut data = vec![0, 0, 0, 0, 1, 0, 0, 0];
        for value in values {
            text(&mut data, value);
        }
        data
    }

    #[test]
    fn names_flags_and_quoted_targets_reach_the_inspector() {
        for (selector, fields) in [
            ("ancestor=pane", ["ancestor", "", "=", "pane"]),
            ("parent!=button", ["parent", "", "!=", "button"]),
            ("component=title", ["component", "", "=", "title"]),
            ("overlaps", ["overlaps", "", "=", "true"]),
            (
                "text~\"one and two\"",
                ["field", "text", "~", "one and two"],
            ),
            ("state.disabled", ["flag", "disabled", "=", "true"]),
            ("state.clipped=false", ["flag", "clipped", "=", "false"]),
            ("truncated", ["flag", "truncated", "=", "true"]),
            ("color=#A0A0A0", ["style", "foreground", "=", "#A0A0A0"]),
            ("style.filled=1", ["style", "filled", "=", "1"]),
        ] {
            assert_eq!(predicates(selector), encoded(&fields));
        }
    }

    #[test]
    fn numeric_comparisons_round_trip_with_their_axis() {
        for (op, expected) in [
            ("=", [false, true, false]),
            ("!=", [true, false, true]),
            ("<", [true, false, false]),
            ("<=", [true, true, false]),
            (">", [false, false, true]),
            (">=", [false, true, true]),
        ] {
            for (i, name) in ["x", "y", "width", "height"].iter().enumerate() {
                let data = predicates(&format!("{name} {op} -0.25"));
                assert!(data.starts_with(&encoded(&["frame"])));
                assert_eq!(usize::from(data[17]), i);
                assert_eq!(data[19..], (-0.25f64).to_le_bytes());
                assert_eq!(
                    [-1., -0.25, 0.].map(|x| loom_inspection_compare(data[18], x, -0.25)),
                    expected
                );
            }
        }
        assert!(!loom_inspection_compare(255, 1., 1.));
    }

    #[test]
    fn limits_and_errors_use_the_query_parser() {
        for (input, message) in [
            ("role<name", "Unsupported comparison role<name"),
            ("state.role=x", "Unknown selector state.role=x"),
            ("id=x=y", "Invalid comparison id=x=y"),
            ("width~3", "Expected a number after width"),
            ("height=nan", "Expected a number after height"),
            (&["visible"; 17].join(" and "), "Selector too long"),
            (&"é".repeat(1025), "Selector too long"),
        ] {
            let mut expected = Vec::new();
            text(&mut expected, message);
            assert_eq!(predicates(input), expected);
        }
        assert_eq!(
            &predicates(&["visible"; 16].join(" and "))[4..8],
            &16u32.to_le_bytes()
        );
    }
}
