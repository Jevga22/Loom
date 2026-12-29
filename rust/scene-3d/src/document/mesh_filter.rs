use super::{Record, Value};

const MOST_PATTERNS: usize = 64;

pub(crate) struct MeshFilter {
    hide: Vec<String>,
    show: Vec<String>,
}

impl MeshFilter {
    pub(super) fn read(spec: Record<'_>) -> Option<Self> {
        let patterns = |name| match spec.list(name) {
            Some(list) => list.iter()
                .filter_map(|v| if let Value::String(id) = *v { spec.values.string(id).ok() } else { None })
                .take(MOST_PATTERNS)
                .map(str::to_lowercase)
                .collect(),
            None => spec.text(name).map(str::to_lowercase).into_iter().collect::<Vec<_>>(),
        };
        let filter = Self { hide: patterns("hide"), show: patterns("show") };
        (!filter.hide.is_empty() || !filter.show.is_empty()).then_some(filter)
    }

    pub(crate) fn hides(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        let matches = |pattern: &String| {
            pattern == "*" || *pattern == name
                || pattern.strip_suffix(".*").is_some_and(|stem| name.strip_prefix(stem).is_some_and(|rest| rest.is_empty() || rest.starts_with('.')))
        };
        self.hide.iter().any(matches) && !self.show.iter().any(matches)
    }
}
