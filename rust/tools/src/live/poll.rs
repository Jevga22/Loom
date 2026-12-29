use super::paths::{directory_of, enumerate, path_text};
use super::rules::LiveRules;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Clone, PartialEq)]
struct FileStamp {
    number: Option<u64>,
    size: u64,
    date: Option<SystemTime>,
}

impl FileStamp {
    fn of(path: &str) -> Option<Self> {
        let facts = fs::metadata(path).ok()?;
        #[cfg(unix)]
        let number = {
            use std::os::unix::fs::MetadataExt;
            Some(facts.ino())
        };
        #[cfg(not(unix))]
        let number = None;
        Some(Self {
            number,
            size: facts.len(),
            date: facts.modified().ok(),
        })
    }
}

#[derive(Default)]
pub struct Watch {
    polled_files: BTreeMap<String, FileStamp>,
    poll_shared: Vec<String>,
    pending_paths: BTreeSet<String>,
    pending_rescan: bool,
    pending_since: Option<Duration>,
    pub flush_at: Option<Duration>,
}

impl Watch {
    pub fn configure(&mut self, rules: &LiveRules, localization: Option<&str>) {
        let localizations: Vec<PathBuf> = localization
            .and_then(|directory| fs::read_dir(directory).ok())
            .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
            .unwrap_or_default();
        let families: Vec<String> = rules
            .prelude_families_directory
            .as_ref()
            .map(|directory| {
                let mut names: Vec<String> = fs::read_dir(directory)
                    .map(|entries| {
                        entries
                            .flatten()
                            .map(|entry| entry.file_name().to_string_lossy().into_owned())
                            .collect()
                    })
                    .unwrap_or_default();
                names.retain(|name| LiveRules::has_suffix(name, ".loom"));
                names.sort();
                names
                    .into_iter()
                    .map(|name| format!("{directory}{name}"))
                    .collect()
            })
            .unwrap_or_default();
        let strings = localizations
            .iter()
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "lproj")
            })
            .map(|path| path_text(&path.join("Localizable.strings")));
        self.poll_shared = [&rules.theme_path, &rules.prelude_path]
            .into_iter()
            .flatten()
            .cloned()
            .chain(families)
            .chain(rules.libraries_path.clone())
            .chain(strings)
            .collect();
    }

    pub fn poll<'a>(&mut self, sources: impl Iterator<Item = (&'a str, bool)>) -> Vec<String> {
        let mut files: BTreeSet<String> = self.poll_shared.iter().cloned().collect();
        let mut directories = BTreeSet::new();
        for (path, imports) in sources {
            files.insert(path.to_owned());
            if imports {
                directories.insert(directory_of(path));
            }
        }

        for directory in &directories {
            enumerate(Path::new(directory), &mut |path, _| {
                if path
                    .extension()
                    .is_some_and(|extension| extension == "loom")
                {
                    files.insert(path_text(path));
                }
            });
        }
        let mut next = BTreeMap::new();
        for path in &files {
            if let Some(stamp) = FileStamp::of(path) {
                next.insert(path.clone(), stamp);
            }
        }
        let known: BTreeSet<&String> = next.keys().chain(self.polled_files.keys()).collect();
        let changes: Vec<String> = known
            .into_iter()
            .filter(|path| next.get(*path) != self.polled_files.get(*path))
            .cloned()
            .collect();
        self.polled_files = next;
        changes
    }

    pub fn deliver(
        &mut self,
        rules: &LiveRules,
        paths: &[String],
        rescan: bool,
        now: Duration,
        debounce: Duration,
        longest: Duration,
    ) -> Option<Duration> {
        let mut relevant = paths
            .iter()
            .map(|path| path_text(Path::new(path)))
            .filter(|path| rules.is_watched(path))
            .peekable();
        if !rescan && relevant.peek().is_none() {
            return None;
        }
        self.pending_paths.extend(relevant);
        self.pending_rescan |= rescan;
        let first = *self.pending_since.get_or_insert(now);
        self.flush_at = Some(
            now.saturating_add(debounce)
                .min(first.saturating_add(longest.max(debounce))),
        );
        self.flush_at
    }

    pub fn take(&mut self) -> (BTreeSet<String>, bool) {
        self.pending_since = None;
        self.flush_at = None;
        (
            std::mem::take(&mut self.pending_paths),
            std::mem::take(&mut self.pending_rescan),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bursts_have_a_deadline_and_take_resets_the_batch() {
        let mut watch = Watch::default();
        let rules = LiveRules::default();
        let ms = Duration::from_millis;
        let deliver = |watch: &mut Watch, path: &str, rescan: bool, now| {
            watch.deliver(&rules, &[path.to_owned()], rescan, ms(now), ms(50), ms(100))
        };
        assert_eq!(deliver(&mut watch, "a.txt", false, 1), None);
        assert_eq!(deliver(&mut watch, "a.loom", false, 20), Some(ms(70)));
        assert_eq!(deliver(&mut watch, "b.loom", false, 60), Some(ms(110)));
        assert_eq!(deliver(&mut watch, "a.txt", true, 80), Some(ms(120)));
        assert_eq!(deliver(&mut watch, "a.txt", false, 90), None);
        assert_eq!(watch.flush_at, Some(ms(120)));
        let paths = BTreeSet::from(["a.loom".to_string(), "b.loom".to_string()]);
        assert_eq!(watch.take(), (paths, true));
        assert_eq!(watch.flush_at, None);
        assert_eq!(deliver(&mut watch, "c.loom", false, 200), Some(ms(250)));
        assert_eq!(watch.take(), (BTreeSet::from(["c.loom".to_string()]), false));
    }
}
