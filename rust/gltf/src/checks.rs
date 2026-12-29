use super::testing::{Accessor, Writer, base64, standard};
use super::{Block, Error, Options, Result, encoded_payload, payload_with_pictures_apart};
use loom_model_payload::{Limits, Mesh, Model, Words, decode};
use loom_wire_bytes::encode_png_rows;

pub const NORMALIZED: &str = r#","normalized":true"#;
pub const CORNERS: [f32; 9] = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
pub const TEXTURED: &str =
    r#"{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"material":0}]}"#;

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

    pub fn image(&mut self, data: &[u8]) {
        let view = self.view(data);
        self.textures
            .push(format!(r#"{{"source":{}}}"#, self.images.len()));
        self.images
            .push(format!(r#"{{"bufferView":{view},"mimeType":"image/png"}}"#));
    }

    pub fn external(&self, uri: &str) -> String {
        let embedded = format!("data:application/octet-stream;base64,{}", base64(&self.bin));
        self.document(true).replace(&embedded, uri)
    }
}

pub fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    encode_png_rows(width, height, 0, rgba, true).unwrap()
}

fn sized(block: &Block) -> (usize, Vec<u8>) {
    match block {
        Block::F32(values) => (4, values.iter().flat_map(|v| v.to_le_bytes()).collect()),
        Block::U32(values) => (4, values.iter().flat_map(|v| v.to_le_bytes()).collect()),
        Block::U16(values) => (2, values.iter().flat_map(|v| v.to_le_bytes()).collect()),
        Block::U8(values) => (1, values.clone()),
        Block::Lent { .. } => panic!("the reader copies every block"),
    }
}

pub fn on_a_small_stack(body: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(512 << 10)
        .spawn(body)
        .unwrap()
        .join()
        .unwrap();
}

#[track_caller]
pub fn read(data: &[u8], options: Options) -> Result<Vec<u8>> {
    let whole = encoded_payload(data, options, None);
    let apart = payload_with_pictures_apart(data, options, None);
    match (&whole, apart) {
        (Ok(bytes), Ok((table, pictures, blocks))) => {
            let (words, expected) = decode(bytes, options.limits).unwrap().handed();
            let words: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            assert_eq!(table, words);
            let pictures = pictures.into_iter().map(|p| (1, p.pixels));
            let found: Vec<_> = pictures.chain(blocks.iter().map(sized)).collect();
            assert_eq!(found, expected.iter().map(sized).collect::<Vec<_>>());
        }
        (Err(error), Err(same)) => assert_eq!(*error, same),
        (whole, apart) => panic!("{:?} {:?}", whole.as_ref().err(), apart.err()),
    }
    whole
}

pub fn model(bytes: &[u8]) -> Model<'_> {
    decode(bytes, Limits::STANDARD).unwrap()
}

pub fn indices(mesh: &Mesh<'_>) -> Vec<u32> {
    mesh.indices.integers().collect()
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
    read(data, options).unwrap_err()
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
