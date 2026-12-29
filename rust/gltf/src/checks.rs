use super::testing::{Accessor, Writer, standard};
use super::{Error, Options, encoded_payload};
use loom_model_payload::Words;

pub const NORMALIZED: &str = r#","normalized":true"#;

impl Writer {
    pub fn typed(
        &mut self,
        bytes: &[u8],
        component: usize,
        count: usize,
        kind: &'static str,
        details: &str,
    ) -> usize {
        let index = self.accessor(bytes, component, count, kind);
        self.details.insert(index, details.into());
        index
    }

    pub fn implicit(&mut self, count: usize, kind: &'static str, details: &str) -> usize {
        self.accessors.push(Accessor {
            view: None,
            component: 5126,
            count,
            kind,
        });
        let index = self.accessors.len() - 1;
        self.details.insert(index, details.into());
        index
    }
}

pub fn instanced(members: &str, attributes: &str) -> String {
    format!(
        r#"{{{members}"extensions":{{"EXT_mesh_gpu_instancing":{{"attributes":{{{attributes}}}}}}}}}"#
    )
}

pub fn floats(words: Words<'_>) -> Vec<f32> {
    words.floats().collect()
}

pub fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

pub fn refusal(data: &[u8], options: Options) -> Error {
    encoded_payload(data, options, None).unwrap_err()
}

#[track_caller]
pub fn assert_malformed(data: &[u8], ending: &str) {
    let error = refusal(data, standard());
    let expected = matches!(&error, Error::Malformed(m) if m.ends_with(ending));
    assert!(expected, "{ending}: {error:?}");
}

#[track_caller]
pub fn assert_limited(data: &[u8], options: Options, ending: &str) {
    let error = refusal(data, options);
    let expected = matches!(&error, Error::LimitExceeded(m) if m.ends_with(ending));
    assert!(expected, "{ending}: {error:?}");
}
