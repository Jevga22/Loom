use loom_runtime::{
    binary::DecodeProfile,
    document::{Document, decode},
};
use loom_strings::canonical;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Read,
    path::Path,
};

fn runtime_truthy(
    constants: &loom_runtime::binary::Constants<'_>,
    value: loom_runtime::model::Value,
) -> bool {
    use loom_runtime::model::Value as Runtime;
    match value {
        Runtime::Null | Runtime::Spans(_) => false,
        Runtime::Bool(b) => b,
        Runtime::Int(i) => i != 0,
        Runtime::Double(d) => d != 0.0,
        Runtime::String(id) => constants.string(id).is_some_and(|s| !s.is_empty()),
        Runtime::List(range) => range.count > 0,
        Runtime::Record(id) => constants
            .record(id)
            .is_some_and(|(keys, _)| !keys.is_empty()),
    }
}

pub(crate) fn sensitive(doc: &Document<'_>) -> bool {
    match doc.meta {
        Some(loom_runtime::model::Value::Record(id)) => doc
            .constants
            .record(id)
            .and_then(|(keys, values)| {
                keys.iter()
                    .zip(values)
                    .find(|(key, _)| doc.constants.string(**key) == Some("sensitive"))
                    .map(|(_, value)| runtime_truthy(&doc.constants, *value))
            })
            .unwrap_or(false),
        _ => false,
    }
}

pub(crate) fn missing<'a, 'b>(
    required: impl Iterator<Item = &'a str>,
    supplied: impl Iterator<Item = &'b str>,
) -> Option<String> {
    let names = supplied.map(canonical).collect::<BTreeSet<_>>();
    let absent = required
        .filter(|name| !names.contains(&canonical(name)))
        .collect::<Vec<_>>();
    (!absent.is_empty()).then(|| format!("missing state: {}", absent.join(", ")))
}

struct Contract {
    bytes: Vec<u8>,
    slots: Vec<String>,
    sensitive: bool,
}

impl Contract {
    fn decode(bytes: Vec<u8>) -> Option<Self> {
        let document = decode(&bytes, DecodeProfile::Bundled).ok()?;
        let slots = document
            .slots
            .iter()
            .map(|slot| document.constants.string(slot.name).map(str::to_owned))
            .collect::<Option<_>>()?;
        let sensitive = sensitive(&document);
        drop(document);
        Some(Self {
            bytes,
            slots,
            sensitive,
        })
    }
}

#[derive(Default)]
pub struct Baselines(BTreeMap<String, Contract>);

impl Baselines {
    fn read(&mut self, id: &str, source: &Path) -> Option<&Contract> {
        const MAX_BYTES: u64 = 16 << 20;
        let file = File::open(source.with_extension("loomb")).ok()?;
        let info = file.metadata().ok()?;
        if !info.is_file() || info.len() > MAX_BYTES {
            return None;
        }
        let mut bytes = Vec::with_capacity(info.len() as usize);
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > MAX_BYTES {
            return None;
        }
        if !self.0.get(id).is_some_and(|old| old.bytes == bytes) {
            self.0.insert(id.to_owned(), Contract::decode(bytes)?);
        }
        self.0.get(id)
    }

    pub fn problem<'a>(
        &mut self,
        id: &str,
        source: &Path,
        names: impl Iterator<Item = &'a str>,
        protected: bool,
    ) -> Option<String> {
        let Some(contract) = self.read(id, source) else {
            self.0.remove(id);
            return None;
        };
        missing(contract.slots.iter().map(String::as_str), names).or_else(|| {
            (contract.sensitive && !protected)
                .then(|| "the bundled document requires sensitive metadata".to_owned())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_compiler::{Options, Trust, compile, libraries::Libraries};

    #[test]
    fn compares_live_slots_in_order_and_refreshes_a_changed_baseline() {
        let path = std::env::temp_dir().join(format!(
            "live-{}-{:?}.loom",
            std::process::id(),
            std::thread::current().id()
        ));
        let file = path.with_extension("loomb");
        let options = Options {
            libraries: &Libraries::default(),
            trust: Trust::App,
            prelude: None,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let store = |source| {
            let bytes = compile(source, &options)
                .unwrap()
                .document
                .encoded()
                .unwrap();
            std::fs::write(&file, bytes).unwrap();
        };
        let mut cache = Baselines::default();
        store("meta sensitive = true\nstate z = 1\nstate a = 2\nText(\"Hello\")");
        assert_eq!(
            cache.problem("x", &path, [].into_iter(), false).as_deref(),
            Some("missing state: z, a")
        );
        assert_eq!(
            cache
                .problem("x", &path, ["a", "z"].into_iter(), false)
                .as_deref(),
            Some("the bundled document requires sensitive metadata")
        );
        assert_eq!(
            cache.problem("x", &path, ["a", "z"].into_iter(), true),
            None
        );
        store("state b = 1\nText(\"Hello\")");
        assert_eq!(
            cache
                .problem("x", &path, ["z"].into_iter(), true)
                .as_deref(),
            Some("missing state: b")
        );
        std::fs::write(&file, b"bad").unwrap();
        assert_eq!(cache.problem("x", &path, [].into_iter(), false), None);
        assert!(cache.0.is_empty());
        std::fs::remove_file(file).unwrap();
        assert_eq!(cache.problem("x", &path, [].into_iter(), false), None);
        assert_eq!(
            missing(["café"].into_iter(), ["cafe\u{301}"].into_iter()),
            None
        );
    }
}
