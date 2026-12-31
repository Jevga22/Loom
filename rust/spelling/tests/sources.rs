use loom_spelling::{
    Script, Surroundings, choose, dictionaries, keep_word, learned_words, read_dictionary,
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process,
};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("loom-spelling-{name}-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn write(&self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let file = self.0.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, text).unwrap();
        file
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn surroundings(variables: &[(&str, &str)]) -> Surroundings {
    Surroundings::new(variables.iter().copied(), "/home/user")
}

fn chosen<'a>(files: &[&'a str], script: Script, languages: &[&str]) -> Vec<&'a str> {
    let files: BTreeMap<_, _> = files
        .iter()
        .map(|name| ((*name).to_owned(), *name))
        .collect();
    let languages: Vec<_> = languages.iter().map(|&name| name.to_owned()).collect();
    choose(&files, script, &languages)
        .into_iter()
        .copied()
        .collect()
}

#[cfg(unix)]
#[test]
fn the_folders_of_the_user_come_before_those_of_the_system() {
    let folders = |variables: &[(&str, &str)]| surroundings(variables).folders();
    let paths = |paths: &[&str]| paths.iter().map(PathBuf::from).collect::<Vec<_>>();
    assert_eq!(
        folders(&[]),
        paths(&[
            "/home/user/.local/share/hunspell",
            "/usr/local/share/hunspell",
            "/usr/local/share/myspell",
            "/usr/local/share/myspell/dicts",
            "/usr/share/hunspell",
            "/usr/share/myspell",
            "/usr/share/myspell/dicts",
        ])
    );
    assert_eq!(
        folders(&[
            ("DICPATH", ":/first::/second:"),
            ("XDG_DATA_HOME", "/data"),
            ("XDG_DATA_DIRS", "relative:/shared"),
        ]),
        paths(&[
            "/first",
            "/second",
            "/data/hunspell",
            "/shared/hunspell",
            "/shared/myspell",
            "/shared/myspell/dicts",
        ])
    );
    let relative = [("XDG_DATA_HOME", "data"), ("XDG_DATA_DIRS", "shared:")];
    assert_eq!(folders(&relative), folders(&[]));
}

#[cfg(unix)]
#[test]
fn learned_words_live_in_the_data_folder_of_the_user() {
    let file = |variables: &[(&str, &str)]| surroundings(variables).learned_words();
    let home = Path::new("/home/user/.local/share/LoomDesktop/spelling.txt");
    assert_eq!(file(&[]), home);
    assert_eq!(file(&[("XDG_DATA_HOME", "data")]), home);
    assert_eq!(
        file(&[("XDG_DATA_HOME", "/data")]),
        Path::new("/data/LoomDesktop/spelling.txt")
    );
}

#[test]
fn languages_keep_their_order_and_come_once() {
    let languages = surroundings(&[
        ("LANG", "de_DE.UTF-8"),
        ("LC_MESSAGES", "uk-UA"),
        ("LC_ALL", "sr_RS@latin"),
        ("LANGUAGE", "fr:C::de-DE:POSIX"),
    ])
    .languages(&["ru-RU".into(), "fr".into(), "C.UTF-8".into()]);
    assert_eq!(languages, ["fr", "de_DE", "sr_RS", "uk_UA", "ru_RU"]);
    assert!(
        surroundings(&[("LANG", "C.UTF-8")])
            .languages(&[])
            .is_empty()
    );
}

#[test]
fn dictionaries_follow_the_languages_of_the_user() {
    let files = ["de_AT", "de_DE", "en_GB", "en_US", "ru_RU", "uk_UA", "fr"];
    let latin = |languages: &[&str]| chosen(&files, Script::Latin, languages);
    let cyrillic = |languages: &[&str]| chosen(&files, Script::Cyrillic, languages);
    assert_eq!(latin(&["de_AT"]), ["de_AT", "en_US"]);
    assert_eq!(
        latin(&["de", "fr", "pl", "it", "de_DE"]),
        ["de_DE", "fr", "en_US"]
    );
    assert_eq!(
        latin(&["de", "fr_CA", "en", "de_DE"]),
        ["de_DE", "fr", "en_GB"]
    );
    assert_eq!(latin(&["ru_RU"]), ["en_US"]);
    assert_eq!(latin(&[]), ["en_US"]);
    assert_eq!(cyrillic(&["ru_RU"]), ["ru_RU"]);
    assert_eq!(cyrillic(&["uk", "be", "uk_UA"]), ["uk_UA"]);
    assert_eq!(cyrillic(&["en_US"]), ["ru_RU", "uk_UA"]);
    assert!(chosen(&files, Script::Greek, &["en_US"]).is_empty());
}

#[test]
fn a_regional_dictionary_matches_the_locale_across_separators() {
    let files = BTreeMap::from([("en-GB".into(), "British"), ("en-US".into(), "American")]);
    let languages = surroundings(&[("LANG", "en_US.UTF-8")]).languages(&[]);
    assert_eq!(choose(&files, Script::Latin, &languages), [&"American"]);
    let latin = |files: &[&'static str], tag| chosen(files, Script::Latin, &[tag]);
    assert_eq!(latin(&["en_GB", "en_US"], "en-US"), ["en_US"]);
    assert_eq!(latin(&["en-US", "en_US"], "en_US"), ["en_US"]);
}

#[test]
fn a_first_language_without_a_dictionary_marks_nothing() {
    let files = ["de_DE", "en_US", "ru_RU"];
    for languages in [&["pl_PL"][..], &["en", "pl_PL"], &["pl", "de", "en"]] {
        assert!(chosen(&files, Script::Latin, languages).is_empty());
    }
    assert!(chosen(&files, Script::Cyrillic, &["be_BY"]).is_empty());
}

#[test]
fn at_most_three_dictionaries_are_used_and_english_keeps_its_place() {
    let files = ["de_DE", "en_US", "es_ES", "fr_FR", "it_IT"];
    let languages = ["de", "fr", "it", "es"];
    assert_eq!(
        chosen(&files, Script::Latin, &languages),
        ["de_DE", "fr_FR", "en_US"]
    );
    assert_eq!(
        chosen(&files[2..], Script::Latin, &["fr", "it", "es"]),
        ["fr_FR", "it_IT", "es_ES"]
    );
}

#[test]
fn listing_english_fourth_does_not_drop_it_from_spell_checking() {
    let files = ["de_DE", "fr_FR", "it_IT", "en_US", "en_GB"];
    let latin = |languages: &[&str]| chosen(&files, Script::Latin, languages);
    assert_eq!(latin(&["de", "fr", "it"]), ["de_DE", "fr_FR", "en_US"]);
    assert_eq!(latin(&["de", "fr", "it", "en_GB"]), ["de_DE", "fr_FR", "en_GB"]);
    assert_eq!(latin(&["de", "en_GB", "it", "fr"]), ["de_DE", "en_GB", "it_IT"]);
}

#[test]
fn a_dictionary_of_another_script_is_not_near() {
    let files = ["sr_Latn_RS", "sr_RS"];
    assert_eq!(chosen(&files, Script::Latin, &["sr_Latn"]), ["sr_Latn_RS"]);
    assert_eq!(chosen(&files, Script::Cyrillic, &["sr"]), ["sr_RS"]);
}

#[test]
fn a_tag_names_its_script() {
    for (tag, script) in [
        ("ru-RU", Some(Script::Cyrillic)),
        ("sr-Latn-RS", Some(Script::Latin)),
        ("sr-Cyrl-RS", Some(Script::Cyrillic)),
        ("uz-Cyrl-UZ", Some(Script::Cyrillic)),
        ("pa-Arab-PK", Some(Script::Arabic)),
        ("mn-Mong-CN", None),
        ("KO", Some(Script::Hangul)),
        ("zh-CN", None),
        ("nb_NO", Some(Script::Latin)),
        ("_el", Some(Script::Greek)),
        ("", None),
        ("-", None),
    ] {
        assert_eq!(Script::of_tag(tag), script, "{tag}");
    }
}

#[test]
fn only_pairs_of_files_are_dictionaries_and_the_first_folder_wins() {
    let folder = Folder::new("pairs");
    for name in [
        "first/en_US.aff",
        "first/en_US.dic",
        "first/fr.dic",
        "first/hyph_de.aff",
        "first/hyph_de.dic",
        "first/.aff",
        "first/.dic",
        "second/en_US.aff",
        "second/en_US.dic",
        "second/ru_RU.aff",
        "second/ru_RU.dic",
    ] {
        folder.write(name, "");
    }
    let [first, second, missing] = ["first", "second", "missing"].map(|name| folder.0.join(name));
    let found = dictionaries(&[first.clone(), missing, second.clone()]);
    let expected = [
        ("en_US", first.join("en_US")),
        ("ru_RU", second.join("ru_RU")),
    ];
    assert_eq!(
        found,
        expected.map(|(name, file)| (name.into(), file)).into()
    );
}

#[test]
fn a_dictionary_is_read_from_its_two_files() {
    let folder = Folder::new("read");
    folder.write("en_US.aff", "SET UTF-8\n");
    folder.write("en_US.dic", "1\nhello\n");
    folder.write("broken.aff", "SET KLINGON\n");
    folder.write("broken.dic", "1\nhello\n");
    folder.write("de.x.aff", "SET UTF-8\n");
    let read = |name| read_dictionary(&folder.0.join(name));
    assert_eq!(read("en_US").unwrap().unwrap().word_count(), 1);
    assert!(read("broken").unwrap().is_none());
    assert!(read("de.x").is_err());
}

#[test]
fn learned_words_are_added_to_the_file_that_is_there() {
    let folder = Folder::new("learned");
    let old = b"\xEF\xBB\xBFloomish\r\n gpui\t\r\n\n\xFF\nwayland";
    let file = folder.write("LoomDesktop/spelling.txt", old);
    let words = ["loomish", "gpui", "\u{FFFD}", "wayland"];
    assert_eq!(learned_words(&file), words);
    keep_word("vulkan", &file).unwrap();
    keep_word("metal", &file).unwrap();
    assert_eq!(
        fs::read(&file).unwrap(),
        [&old[..], b"\nvulkan\nmetal\n"].concat()
    );
    assert_eq!(learned_words(&file)[4..], ["vulkan", "metal"]);
}

#[test]
fn the_first_learned_word_makes_the_file() {
    let folder = Folder::new("first");
    let file = folder.0.join("new/LoomDesktop/spelling.txt");
    assert!(learned_words(&file).is_empty());
    keep_word("слово", &file).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "слово\n");
    assert!(keep_word("word", &file.join("inner")).is_err());
}
