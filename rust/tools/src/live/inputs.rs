use super::paths::{native, path_text, resolved_file};
use super::rules::LiveChange;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) const MEBIBYTE: u64 = 1_048_576;

pub fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).map(native).unwrap_or_else(|_| {
        let mut normal = PathBuf::new();
        for part in path.components() {
            match part {
                std::path::Component::ParentDir => {
                    normal.pop();
                }
                std::path::Component::CurDir => {}
                other => normal.push(other.as_os_str()),
            }
        }
        normal
    })
}

pub fn root_path(path: &Path) -> String {
    path_text(&canonical(path))
}

pub fn read_source(root: &Path, path: &Path) -> Option<Vec<u8>> {
    let file = canonical(path);
    if !file.starts_with(root) || file == root {
        return None;
    }
    let info = fs::metadata(&file).ok()?;
    if !info.is_file() || info.len() > MEBIBYTE {
        return None;
    }
    let data = fs::read(&file).ok()?;
    (data.len() as u64 <= MEBIBYTE).then_some(data)
}

#[derive(Default)]
pub struct Inputs {
    previous: BTreeMap<String, Input>,
    notified: BTreeMap<String, Vec<u8>>,
    compilations: BTreeMap<String, u64>,
    pub prelude: Option<Arc<str>>,
}

struct Input {
    bytes: Vec<u8>,
    prelude: Option<Arc<str>>,
    libraries: u64,
    modules: BTreeMap<String, Vec<u8>>,
    imports: bool,
    failed: bool,
}

pub enum Reload {
    Keep,
    Revert,
    Prepare(Pending),
}

pub struct Pending {
    id: String,
    input: Input,
    pub path: PathBuf,
    pub source: String,
    pub check_bundle: Option<PathBuf>,
}

#[derive(Default)]
pub struct CompilerRequest {
    libraries: Vec<u8>,
    bundled: Vec<u8>,
}

fn append(out: &mut Vec<u8>, field: &[u8]) -> Option<()> {
    out.extend_from_slice(&u32::try_from(field.len()).ok()?.to_le_bytes());
    out.extend_from_slice(field);
    Some(())
}

impl CompilerRequest {
    pub fn declarations(&mut self, manifests: &[u8], bundled: &[u8]) -> Option<()> {
        let mut libraries = Vec::with_capacity(manifests.len());
        for manifest in manifests.split(|b| *b == 0).filter(|item| !item.is_empty()) {
            append(&mut libraries, manifest)?;
        }
        append(&mut libraries, &[])?;
        self.libraries = libraries;
        self.bundled = bundled.to_vec();
        Some(())
    }

    pub fn start(&self, pending: &Pending) -> Option<Vec<u8>> {
        let prelude = pending
            .input
            .prelude
            .as_deref()
            .map_or(self.bundled.as_slice(), str::as_bytes);
        let id = pending.source_id();
        let mut out = Vec::with_capacity(
            self.libraries.len() + pending.source.len() + id.len() + prelude.len() + 12,
        );
        out.extend_from_slice(&self.libraries);
        append(&mut out, pending.source.as_bytes())?;
        append(&mut out, id.as_bytes())?;
        append(&mut out, prelude)?;
        Some(out)
    }

    pub fn module(path: &str, importer: &str, id: &str, content: &[u8]) -> Option<Vec<u8>> {
        let mut out =
            Vec::with_capacity(path.len() + importer.len() + id.len() + content.len() + 16);
        for part in [path.as_bytes(), importer.as_bytes(), id.as_bytes(), content] {
            append(&mut out, part)?;
        }
        Some(out)
    }
}

impl Pending {
    pub fn parts(&mut self) -> (&str, &mut BTreeMap<String, Vec<u8>>) {
        (&self.source, &mut self.input.modules)
    }

    pub fn modules(&mut self) -> &mut BTreeMap<String, Vec<u8>> {
        &mut self.input.modules
    }

    pub fn source_id(&self) -> String {
        path_text(&canonical(&self.path))
    }

    pub fn matches_bundle(&self) -> bool {
        let Some(built) = self.check_bundle.as_deref().and_then(Path::parent) else {
            return false;
        };
        let Some(root) = self.path.parent().map(resolved_file) else {
            return false;
        };
        self.input.modules.iter().all(|(file, bytes)| {
            resolved_file(Path::new(file))
                .strip_prefix(&root)
                .ok()
                .and_then(|relative| fs::read(built.join(relative)).ok())
                .as_ref()
                == Some(bytes)
        })
    }
}

impl Inputs {
    pub fn imports(&self, id: &str) -> bool {
        self.previous.get(id).is_some_and(|input| input.imports)
    }

    pub fn importing(&self) -> impl Iterator<Item = &String> {
        self.previous
            .iter()
            .filter_map(|(id, input)| input.imports.then_some(id))
    }

    pub fn compilations(&self, id: &str) -> u64 {
        self.compilations.get(id).copied().unwrap_or(0)
    }

    pub fn notifications(
        &mut self,
        root: &Path,
        paths: &BTreeMap<String, String>,
        change: &LiveChange,
        sources: &[String],
        observed: BTreeSet<String>,
    ) -> Vec<String> {
        observed
            .into_iter()
            .filter(|key| {
                let Some(id) = key.strip_prefix(".source:") else {
                    return false;
                };
                if !change.rescan && !sources.iter().any(|source| source == id) {
                    return false;
                }
                match paths
                    .get(id)
                    .and_then(|path| read_source(root, Path::new(path)))
                {
                    Some(bytes) if self.notified.get(id) == Some(&bytes) => return false,
                    Some(bytes) => {
                        self.notified.insert(id.to_owned(), bytes);
                    }
                    None => {
                        self.notified.remove(id);
                    }
                }
                true
            })
            .collect()
    }

    pub fn prepare(
        &mut self,
        root: &Path,
        id: &str,
        path: Option<&Path>,
        bundled: Option<&Path>,
        libraries: u64,
        retry: bool,
    ) -> Reload {
        let Some(path) = path.filter(|path| path.exists()) else {
            self.previous.remove(id);
            return Reload::Revert;
        };
        let Some(bytes) = read_source(root, path) else {
            return Reload::Keep;
        };
        if let Some(previous) = self.previous.get(id)
            && previous.bytes == bytes
            && previous.prelude == self.prelude
            && previous.libraries == libraries
            && !(previous.failed && retry)
            && previous
                .modules
                .iter()
                .all(|(file, old)| fs::read(file).ok().as_ref() == Some(old))
        {
            return Reload::Keep;
        }
        let source = String::from_utf8_lossy(&bytes).into_owned();
        let imports = source.contains(".loom") && source.contains("import");
        let check_bundle = bundled
            .filter(|file| self.prelude.is_none() && fs::read(file).ok().as_ref() == Some(&bytes));
        let input = Input {
            bytes,
            prelude: self.prelude.clone(),
            libraries,
            modules: BTreeMap::new(),
            imports,
            failed: false,
        };
        if check_bundle.is_some() && !imports {
            self.previous.insert(id.to_owned(), input);
            return Reload::Revert;
        }
        let mut pending = Pending {
            id: id.to_owned(),
            input,
            path: path.to_owned(),
            source,
            check_bundle: check_bundle.map(Path::to_owned),
        };
        if check_bundle.is_none() {
            self.compile(&mut pending);
        }
        Reload::Prepare(pending)
    }

    pub fn compile(&mut self, pending: &mut Pending) {
        pending.modules().clear();
        pending.check_bundle = None;
        *self.compilations.entry(pending.id.clone()).or_default() += 1;
    }

    pub fn finish(&mut self, mut pending: Pending, failed: bool, transient: bool) {
        if transient {
            self.previous.remove(&pending.id);
        } else {
            pending.input.failed = failed;
            self.previous.insert(pending.id, pending.input);
        }
    }
}

#[cfg(test)]
mod request_tests {
    use super::*;

    #[test]
    fn checkout_frames_count_utf8_bytes_and_end_libraries_with_empty_data() {
        let mut compiler = CompilerRequest::default();
        compiler.declarations(b"{}\0[]\0", b"prelude").unwrap();
        assert_eq!(compiler.libraries, b"\x02\0\0\0{}\x02\0\0\0[]\0\0\0\0");
        let module = CompilerRequest::module("a", "", "b", "🌳".as_bytes()).unwrap();
        assert_eq!(
            module,
            b"\x01\0\0\0a\0\0\0\0\x01\0\0\0b\x04\0\0\0\xf0\x9f\x8c\xb3"
        );
        compiler.declarations(&[], b"new").unwrap();
        assert_eq!(compiler.libraries, [0; 4]);
    }
}
