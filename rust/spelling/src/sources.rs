use crate::{Dictionary, Script};
use std::{
    collections::{BTreeMap, HashSet},
    env,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

const MOST_LANGUAGES: usize = 3;

pub struct Surroundings {
    variables: BTreeMap<String, OsString>,
    home: PathBuf,
}

impl Surroundings {
    pub fn new<K: Into<String>, V: Into<OsString>>(
        variables: impl IntoIterator<Item = (K, V)>,
        home: impl Into<PathBuf>,
    ) -> Self {
        Self {
            variables: variables
                .into_iter()
                .map(|(name, value)| (name.into(), value.into()))
                .collect(),
            home: home.into(),
        }
    }

    pub fn current() -> Self {
        let known = [
            "DICPATH",
            "LANG",
            "LANGUAGE",
            "LC_ALL",
            "LC_MESSAGES",
            "LOCALAPPDATA",
            "XDG_DATA_DIRS",
            "XDG_DATA_HOME",
        ];
        let variables = known
            .into_iter()
            .filter_map(|name| Some((name, env::var_os(name)?)));
        Self::new(variables, env::home_dir().unwrap_or_default())
    }

    pub fn folders(&self) -> Vec<PathBuf> {
        let mut folders = self.paths("DICPATH");
        if cfg!(windows) {
            return folders;
        }
        folders.push(self.data_home().join("hunspell"));
        let mut shared = self.paths("XDG_DATA_DIRS");
        shared.retain(|folder| folder.is_absolute());
        if shared.is_empty() {
            shared = vec!["/usr/local/share".into(), "/usr/share".into()];
        }
        for folder in shared {
            folders
                .extend(["hunspell", "myspell", "myspell/dicts"].map(|inner| folder.join(inner)));
        }
        folders
    }

    pub fn dictionaries(&self) -> BTreeMap<String, PathBuf> {
        dictionaries(&self.folders())
    }

    pub fn languages(&self, system: &[String]) -> Vec<String> {
        let text = |name| {
            self.variables
                .get(name)
                .map(|value| value.to_string_lossy())
        };
        let listed = text("LANGUAGE").unwrap_or_default();
        let single: Vec<_> = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(text)
            .collect();
        let names = listed
            .split(':')
            .chain(single.iter().map(|name| &**name))
            .chain(system.iter().map(String::as_str));
        let mut result = Vec::new();
        for name in names {
            let end = name.find(['.', '@']).unwrap_or(name.len());
            let key = name[..end].replace('-', "_");
            if !matches!(&*key, "" | "C" | "POSIX") && !result.contains(&key) {
                result.push(key);
            }
        }
        result
    }

    pub fn learned_words(&self) -> PathBuf {
        let folder = if cfg!(windows) {
            self.variables
                .get("LOCALAPPDATA")
                .map_or_else(|| self.home.clone(), PathBuf::from)
        } else {
            self.data_home()
        };
        folder.join("LoomDesktop").join("spelling.txt")
    }

    fn data_home(&self) -> PathBuf {
        self.variables
            .get("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute())
            .unwrap_or_else(|| self.home.join(".local/share"))
    }

    fn paths(&self, name: &str) -> Vec<PathBuf> {
        let list = self.variables.get(name).map(env::split_paths);
        list.into_iter()
            .flatten()
            .filter(|path| !path.as_os_str().is_empty())
            .collect()
    }
}

pub fn dictionaries(folders: &[PathBuf]) -> BTreeMap<String, PathBuf> {
    let mut result = BTreeMap::new();
    for folder in folders {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Some(key) = name
                .strip_suffix(".dic")
                .filter(|key| !key.is_empty() && !key.starts_with("hyph_"))
            else {
                continue;
            };
            if !result.contains_key(key) && folder.join(format!("{key}.aff")).exists() {
                result.insert(key.to_owned(), folder.join(key));
            }
        }
    }
    result
}

pub fn read_dictionary(file: &Path) -> io::Result<Option<Dictionary>> {
    let part = |extension| {
        let mut path = file.as_os_str().to_owned();
        path.push(extension);
        fs::read(path)
    };
    Ok(Dictionary::read(&part(".aff")?, &part(".dic")?))
}

pub fn choose<'a, T>(
    files: &'a BTreeMap<String, T>,
    script: Script,
    languages: &[String],
) -> Vec<&'a T> {
    let is_ours = |tag: &str| Script::of_tag(tag) == Some(script);
    let best = |wanted: &str| {
        if let Some(file) = files.get(wanted).filter(|_| is_ours(wanted)) {
            return Some(file);
        }
        let own = language(wanted);
        let near = || {
            files
                .iter()
                .filter(|(key, _)| language(key) == own && is_ours(key))
        };
        if let Some((_, file)) =
            near().find(|(key, _)| key.split(['_', '-']).eq(wanted.split(['_', '-'])))
        {
            return Some(file);
        }
        let doubled = format!("{own}_{own}");
        near()
            .find(|(key, _)| {
                let key = key.to_lowercase();
                key == own || key == doubled
            })
            .or_else(|| near().next())
            .map(|(_, file)| file)
    };
    let own: Vec<_> = languages.iter().filter(|tag| is_ours(tag)).collect();
    let first = own.iter().find(|tag| language(tag) != "en");
    if first.is_some_and(|tag| best(tag).is_none()) {
        return Vec::new();
    }
    let mut used = HashSet::new();
    let mut chosen = Vec::new();
    for wanted in own {
        let code = language(wanted);
        let english = code == "en";
        if used.insert(code) && let Some(file) = best(wanted) {
            if english {
                chosen.truncate(MOST_LANGUAGES - 1);
            }
            chosen.push(file);
        }
    }
    let english = || best("en_US");
    if chosen.is_empty() {
        if script == Script::Latin {
            chosen.extend(english());
        } else {
            let mut others: Vec<_> = files
                .keys()
                .filter(|key| is_ours(key))
                .map(|key| language(key))
                .collect();
            others.sort();
            others.dedup();
            chosen.extend(others.iter().filter_map(|wanted| best(wanted)));
        }
    } else if script == Script::Latin
        && !used.contains("en")
        && let Some(english) = english()
    {
        chosen.truncate(MOST_LANGUAGES - 1);
        chosen.push(english);
    }
    chosen.truncate(MOST_LANGUAGES);
    chosen
}

fn language(tag: &str) -> String {
    tag.split(['_', '-'])
        .next()
        .unwrap_or_default()
        .to_lowercase()
}
