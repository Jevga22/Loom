#[cfg(test)]
use super::{Options, Result, encoded_payload};
#[cfg(test)]
use loom_model_payload::Limits;

#[derive(Clone)]
pub struct Accessor {
    pub view: Option<usize>,
    pub component: usize,
    pub count: usize,
    pub kind: &'static str,
}

#[derive(Default)]
pub struct Writer {
    pub nodes: Vec<String>,
    pub meshes: Vec<String>,
    pub materials: Vec<String>,
    pub textures: Vec<String>,
    pub images: Vec<String>,
    pub animations: Vec<String>,
    pub accessors: Vec<Accessor>,
    pub views: Vec<(usize, usize)>,
    pub scene_nodes: Vec<usize>,
    pub extra: Vec<String>,
    pub bin: Vec<u8>,
    pub details: std::collections::BTreeMap<usize, String>,
    pub strides: std::collections::BTreeMap<usize, usize>,
    pub targets: std::collections::BTreeMap<usize, u32>,
}

pub fn components(kind: &str) -> usize {
    match kind {
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" | "MAT2" => 4,
        "MAT3" => 9,
        "MAT4" => 16,
        _ => 1,
    }
}

pub fn base64(data: &[u8]) -> String {
    let symbols = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let mut word = [0; 4];
        word[1..1 + chunk.len()].copy_from_slice(chunk);
        let n = u32::from_be_bytes(word);
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                char::from(symbols[(n >> (18 - 6 * i) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

pub fn list<T: ToString>(values: &[T]) -> String {
    let parts: Vec<_> = values.iter().map(T::to_string).collect();
    format!("[{}]", parts.join(","))
}

impl Writer {
    pub fn view(&mut self, bytes: &[u8]) -> usize {
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        self.views.push((self.bin.len(), bytes.len()));
        self.bin.extend_from_slice(bytes);
        self.views.len() - 1
    }

    pub(crate) fn accessor(
        &mut self,
        bytes: &[u8],
        component: usize,
        count: usize,
        kind: &'static str,
    ) -> usize {
        let view = Some(self.view(bytes));
        self.accessors.push(Accessor {
            view,
            component,
            count: count / components(kind),
            kind,
        });
        self.accessors.len() - 1
    }

    pub fn bounded(&mut self, values: &[f32], kind: &'static str) -> usize {
        let index = self.floats(values, kind);
        let width = components(kind);
        let mut ranges = [0.; 32];
        let ranges = &mut ranges[..width * 2];
        write_bounds(&values[..values.len() / width * width], ranges);
        let (lo, hi) = ranges.split_at(width);
        self.targets.insert(self.views.len() - 1, 34962);
        self.details.insert(
            index,
            format!(
                r#","min":{},"max":{}"#,
                list(&lo.iter().copied().map(f64::from).collect::<Vec<_>>()),
                list(&hi.iter().copied().map(f64::from).collect::<Vec<_>>())
            ),
        );
        index
    }

    pub fn floats(&mut self, values: &[f32], kind: &'static str) -> usize {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        self.accessor(&bytes, 5126, values.len(), kind)
    }

    pub fn shorts(&mut self, values: &[u16]) -> usize {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        self.accessor(&bytes, 5123, values.len(), "SCALAR")
    }

    #[cfg(test)]
    pub fn triangle(indices: bool) -> Self {
        let mut w = Self::default();
        let positions = w.floats(&[0., 0., 0., 1., 0., 0., 0., 1., 0., 1., 1., 0.], "VEC3");
        let extra = if indices {
            format!(r#","indices":{}"#, w.shorts(&[0, 1, 2]))
        } else {
            String::new()
        };
        w.meshes = vec![format!(
            r#"{{"primitives":[{{"attributes":{{"POSITION":{positions}}}{extra}}}]}}"#
        )];
        w.nodes = vec![r#"{"mesh":0}"#.into()];
        w.scene_nodes = vec![0];
        w
    }

    pub fn document(&self, uri: bool) -> String {
        let generator = if self.targets.is_empty() {
            ""
        } else {
            r#","generator":"Loom GLTFWriter""#
        };
        let mut out = format!(
            r#"{{"asset":{{"version":"2.0"{generator}}},"scene":0,"scenes":[{{"nodes":{}}}]"#,
            list(&self.scene_nodes)
        );
        let accessors: Vec<_> = self
            .accessors
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let details = self.details.get(&i).map_or("", String::as_str);
                let view = a
                    .view
                    .map_or(String::new(), |v| format!(r#""bufferView":{v},"#));
                format!(
                    r#"{{{view}"componentType":{},"count":{},"type":"{}"{details}}}"#,
                    a.component, a.count, a.kind
                )
            })
            .collect();
        let views: Vec<_> = self
            .views
            .iter()
            .enumerate()
            .map(|(i, (at, len))| {
                let target = self
                    .targets
                    .get(&i)
                    .map_or_else(String::new, |t| format!(r#","target":{t}"#));
                let stride = self
                    .strides
                    .get(&i)
                    .map_or_else(String::new, |s| format!(r#","byteStride":{s}"#));
                format!(r#"{{"buffer":0,"byteOffset":{at},"byteLength":{len}{target}{stride}}}"#)
            })
            .collect();
        for (key, values) in [
            ("nodes", &self.nodes),
            ("meshes", &self.meshes),
            ("materials", &self.materials),
            ("textures", &self.textures),
            ("images", &self.images),
            ("animations", &self.animations),
            ("accessors", &accessors),
            ("bufferViews", &views),
        ] {
            if !values.is_empty() {
                out += &format!(r#","{key}":{}"#, list(values));
            }
        }
        for member in &self.extra {
            out += &format!(",{member}");
        }
        if !self.bin.is_empty() {
            let uri = if uri {
                format!(
                    r#","uri":"data:application/octet-stream;base64,{}""#,
                    base64(&self.bin)
                )
            } else {
                String::new()
            };
            out += &format!(r#","buffers":[{{"byteLength":{}{uri}}}]"#, self.bin.len());
        }
        out + "}"
    }

    pub fn glb(&self) -> Vec<u8> {
        write_glb(self.document(false).as_bytes(), &self.bin).unwrap_or_default()
    }
}

pub fn write_bounds(values: &[f32], output: &mut [f32]) -> bool {
    let width = output.len() / 2;
    if !(1..=16).contains(&width) || output.len() != width * 2 {
        return false;
    }
    let (lo, hi) = output.split_at_mut(width);
    lo.fill(f32::MAX);
    hi.fill(f32::MIN);
    for row in values.chunks(width) {
        for (i, &v) in row.iter().enumerate() {
            lo[i] = lo[i].min(v);
            hi[i] = hi[i].max(v);
        }
    }
    true
}

pub fn write_glb(json: &[u8], body: &[u8]) -> Option<Vec<u8>> {
    let text = u32::try_from(json.len()).ok()?.checked_next_multiple_of(4)?;
    let bin = u32::try_from(body.len()).ok()?.checked_next_multiple_of(4)?;
    let total = text.checked_add(if bin == 0 { 20 } else { 28 })?.checked_add(bin)?;
    let mut out = Vec::new();
    out.try_reserve_exact(total as usize).ok()?;
    out.extend(b"glTF");
    for word in [2, total, text] {
        out.extend(word.to_le_bytes());
    }
    out.extend(b"JSON");
    out.extend_from_slice(json);
    out.resize(20 + text as usize, b' ');
    if bin != 0 {
        out.extend(bin.to_le_bytes());
        out.extend(b"BIN\0");
        out.extend_from_slice(body);
        out.resize(total as usize, 0);
    }
    Some(out)
}

#[test]
fn generated_chunks_have_the_declared_lengths_and_padding() {
    let plain = write_glb(b"{}", &[]).unwrap();
    assert_eq!(&plain[20..], b"{}  ");
    assert_eq!(&plain[8..12], &24u32.to_le_bytes());
    let data = write_glb(b"{}", &[1, 2, 3]).unwrap();
    assert_eq!(&data[8..12], &36u32.to_le_bytes());
    assert_eq!(&data[24..28], &4u32.to_le_bytes());
    assert_eq!(&data[28..], b"BIN\0\x01\x02\x03\0");
    let mut ranges = [0.; 4];
    assert!(write_bounds(&[3., 2., -1., 0., 5.], &mut ranges));
    assert_eq!(ranges, [-1., 0., 5., 2.]);
    assert!(!write_bounds(&[], &mut []));
    assert!(!write_bounds(&[], &mut [0.; 3]));
}

#[cfg(test)]
pub fn standard() -> Options {
    Limits::STANDARD.into()
}

#[cfg(test)]
pub fn payload(data: &[u8]) -> Result<Vec<u8>> {
    encoded_payload(data, standard(), None)
}
