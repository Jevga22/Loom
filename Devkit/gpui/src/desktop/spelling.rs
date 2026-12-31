use loom_bridge::{Surroundings, SystemChecker};
use safer_ffi::prelude::*;
use std::sync::Arc;

#[cfg(target_os = "windows")]
mod windows_checker {
    use loom_bridge::SystemChecker;
    use loom_win32_shell::spelling::{Desk, System};
    use std::{sync::LazyLock, time::Duration};
    use windows::System::UserProfile::GlobalizationPreferences;
    use windows_registry::CURRENT_USER;

    const PATIENCE: Duration = Duration::from_secs(5);
    const REST: Duration = Duration::from_secs(60);
    const SETTINGS: &str = r"Software\Microsoft\TabletTip\1.7";

    static DESK: LazyLock<Desk<System>> = LazyLock::new(|| Desk::new(PATIENCE, REST));

    pub struct Windows;

    impl SystemChecker for Windows {
        fn preferred(&self) -> Vec<String> {
            GlobalizationPreferences::Languages().map(|names| names.into_iter().map(|name| name.to_string()).collect()).unwrap_or_default()
        }

        fn supported(&self) -> Vec<String> {
            let marks_words = CURRENT_USER.open(SETTINGS).and_then(|settings| settings.get_u32("EnableSpellchecking")).map_or(true, |on| on != 0);
            if marks_words { DESK.languages() } else { Vec::new() }
        }

        fn mistakes(&self, languages: &[String], words: &[String]) -> Option<Vec<bool>> {
            DESK.mistakes(languages.to_vec(), words.to_vec())
        }

        fn suggestions(&self, language: &str, word: &str, limit: usize) -> Vec<String> {
            DESK.suggestions(language.to_owned(), word.to_owned(), limit)
        }

        fn learn(&self, language: &str, word: &str) -> bool {
            DESK.learn(language.to_owned(), word.to_owned())
        }
    }

    #[test]
    fn windows_knows_the_languages_of_the_user() {
        assert!(!Windows.preferred().is_empty());
    }

    #[test]
    #[ignore = "needs the English spell checker of Windows"]
    fn a_text_is_checked_by_windows() {
        let surroundings = loom_bridge::Surroundings::new([("LANG", "en_US")], "");
        let found = loom_bridge::spelling_report("👍🏽 I cannot beleive it, wrold-wide", surroundings, Some(std::sync::Arc::new(Windows))).unwrap();
        assert_eq!(found.mistakes[0], "beleive: believe");
        assert!(found.mistakes[1].starts_with("wrold"));
        assert_eq!(found.mistakes.len(), 2);
    }
}

fn system() -> Option<Arc<dyn SystemChecker>> {
    #[cfg(target_os = "windows")]
    return Some(Arc::new(windows_checker::Windows));
    #[cfg(not(target_os = "windows"))]
    None
}

#[ffi_export]
pub fn loom_host_speller() -> u64 {
    loom_bridge::open_speller(system())
}

pub fn spell(text: &str, verbose: bool) -> i32 {
    match loom_bridge::spelling_report(text, Surroundings::current(), system()) {
        Ok(found) => {
            if verbose && !found.dictionaries.is_empty() {
                eprintln!("LoomDesktop: dictionaries: {}", found.dictionaries.join(", "));
            }
            for mistake in &found.mistakes {
                println!("{mistake}");
            }
            i32::from(!found.mistakes.is_empty())
        }
        Err(fault) => {
            eprintln!("LoomDesktop: {fault}");
            2
        }
    }
}
