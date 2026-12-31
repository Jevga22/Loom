use crate::{Value, files, json};
use loom_model_payload::Limits;
use std::{path::Path, sync::Arc};

const MOST_MODELS: usize = 64;
const MANIFEST_LIMIT: usize = 1 << 20;
const MOST_BYTES: usize = 128 << 20;
const LONGEST_NAME: usize = 200;

pub type Models = Vec<(String, Arc<[u8]>)>;

fn read(file: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let problem = |_| format!("--models expected a nonempty file of at most {limit} bytes at {}", file.display());
    files::bytes(file, limit, false).map_err(problem)
}

pub fn read_models(manifest: &Path) -> Result<Models, String> {
    let names = || format!("--models expected a JSON map of names to files at {}", manifest.display());
    let map = json::read(&read(manifest, MANIFEST_LIMIT)?, 65_536, 24, true).ok_or_else(names)?;
    let map = map.as_record().ok_or_else(names)?;
    if map.len() > MOST_MODELS {
        return Err(format!("--models accepts at most {MOST_MODELS} models"));
    }
    let mut left = MOST_BYTES;
    let mut model = |name: &str, path: &Value| {
        if !(1..=LONGEST_NAME).contains(&name.len()) {
            return Err(format!("--models requires names of 1 to {LONGEST_NAME} bytes"));
        }
        let data = read(&manifest.with_file_name(path.as_str().ok_or_else(names)?), left)?;
        if loom_model_payload::decode(&data, Limits::STANDARD).is_err() {
            return Err(format!("--models expected a LoomModelPayload for {name}"));
        }
        left -= data.len();
        Ok((name.to_string(), data.into()))
    };
    map.iter().map(|(name, path)| model(name, path)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_manifest_names_the_models_and_refuses_other_files() {
        let folder = std::env::temp_dir().join(format!("loom-models-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let one = 1f32.to_bits();
        let words = [0x334d4754, 1, 1, 0, 1, one, 0, 0, one, 0, 0.5f32.to_bits(), u32::MAX, 1, 1, 3, 1, 0, 0];
        let corners = [-1f32, -1., 0., 1., -1., 0., 0., 1., 0.].map(f32::to_bits);
        let payload = [&words[..], &corners, &[0, 1, 2]].concat().into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>();
        fs::write(folder.join("hero.tgm3"), &payload).unwrap();
        fs::write(folder.join("wrong.tgm3"), "wrong").unwrap();
        let manifest = folder.join("models.json");
        let read = |text: &str| {
            fs::write(&manifest, text).unwrap();
            read_models(&manifest)
        };
        let models = read(r#"{"hero.glb":"hero.tgm3"}"#).unwrap();
        assert_eq!(models, [("hero.glb".to_owned(), Arc::from(payload))]);
        assert_eq!(read(r#"{"hero.glb":"wrong.tgm3"}"#).unwrap_err(), "--models expected a LoomModelPayload for hero.glb");
        assert!(read(r#"{"hero.glb":"absent.tgm3"}"#).unwrap_err().starts_with("--models expected a nonempty file of at most "));
        assert_eq!(read(r#"{"":"hero.tgm3"}"#).unwrap_err(), "--models requires names of 1 to 200 bytes");
        let long = |length: usize| read(&format!(r#"{{"{}":"hero.tgm3"}}"#, "a".repeat(length)));
        assert!(long(1).is_ok() && long(200).is_ok());
        assert_eq!(long(201).unwrap_err(), "--models requires names of 1 to 200 bytes");
        fs::File::create(folder.join("large.tgm3")).unwrap().set_len((128 << 20) + 1).unwrap();
        assert!(read(r#"{"hero.glb":"large.tgm3"}"#).unwrap_err().starts_with("--models expected a nonempty file of at most 134217728 bytes at "));
        let many = (0..65).map(|n| format!(r#""{n}":"hero.tgm3""#)).collect::<Vec<_>>().join(",");
        assert_eq!(read(&format!("{{{many}}}")).unwrap_err(), "--models accepts at most 64 models");
        assert!(read("[]").is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
