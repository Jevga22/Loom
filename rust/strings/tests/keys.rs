use loom_strings::key_order;

#[test]
fn shared_prefixes_keep_the_whole_number_and_all_tie_breaks() {
    for prefix in ["settings.notifications.", "настройки.", &"field.".repeat(21)] {
        for (left, right) in [
            ("18446744073709551616", "1844674407370955161"),
            ("00009", "00010"),
            ("007", "0007"),
            ("v2a", "v2A"),
            ("v2", "v2.more"),
            ("é1", "ê0"),
        ] {
            let (a, b) = (format!("{prefix}{left}"), format!("{prefix}{right}"));
            assert!(key_order(&a, &b).is_lt(), "{a} and {b}");
            assert!(key_order(&b, &a).is_gt());
            assert!(key_order(&a, &a).is_eq());
        }
    }
}

#[test]
fn keys_are_written_in_the_order_of_swift() {
    let blank = ["", "\u{1}", "\u{1f}", "\u{7f}", "\t", "\n", "\r", " "];
    let marks = "_ - , ; : ! ? . ' \" ( ) [ ] { {0} } @ * / \\ & # % ` ^ + < = > | ~ $ $a";
    let numbers = "18446744073709551616 1 01 1a 1A 01a 2 02 10 18446744073709551615";
    let names = "a A a_b a-b a1 a01 A1 a2 a10 ab aB Ab AB b x1y2 x1y02 x01y2 x01y02 z";
    let shown = [marks, numbers, names].into_iter().flat_map(|keys| keys.split(' '));
    let keys: Vec<&str> = blank.into_iter().chain(shown).collect();
    for (place, key) in keys.iter().enumerate() {
        for (other, next) in keys.iter().enumerate() {
            assert_eq!(key_order(key, next), place.cmp(&other), "{key:?} {next:?}");
        }
    }
}

#[test]
fn non_ascii_keys_sort_after_ascii_in_utf8_byte_order() {
    let keys = [
        "7T",
        "7é49aΩdé2c5",
        "a",
        "a2",
        "a10",
        "aé",
        "Aé",
        "e\u{301}",
        "i",
        "I",
        "order",
        "tab",
        "z",
        "Z",
        "Æ",
        "É",
        "Ö",
        "ß",
        "é",
        "é/ü",
        "é1",
        "é01",
        "é2",
        "é10",
        "ð",
        "İ",
        "Ω",
        "Ключ",
        "Я",
        "ключ",
        "я",
        "ぱ",
        "中",
        "🇮🇷",
        "💬",
    ];
    for (place, key) in keys.iter().enumerate() {
        for (other, next) in keys.iter().enumerate() {
            assert_eq!(key_order(key, next), place.cmp(&other), "{key:?} {next:?}");
        }
    }
}

#[test]
fn shortcut_catalog_keypad_keys_have_names_distinct_from_return() {
    use loom_strings::{Keys, key_label};

    for (symbol, name) in [("⌅", "Num Enter"), ("⌧", "Num Clear"), ("↩", "Enter")] {
        let shortcut = format!("⌘{symbol}");
        let label = format!("Ctrl+{name}");
        assert_eq!(key_label(symbol, Keys::Names, name.len()).as_deref(), Some(name));
        assert_eq!(key_label(&shortcut, Keys::Names, label.len()).as_deref(), Some(label.as_str()));
        assert_eq!(key_label(&shortcut, Keys::Names, label.len() - 1), None);
        assert_eq!(key_label(&shortcut, Keys::Symbols, 0).as_deref(), Some(shortcut.as_str()));
    }
}

#[test]
fn key_labels_preserve_graphemes_and_byte_limits() {
    use loom_strings::{key_label, Keys};
    use std::borrow::Cow;

    for unchanged in ["Настройки", "搜索", "⇨ Вперёд", "⌘\u{301}", "💬"] {
        assert!(matches!(key_label(unchanged, Keys::Names, 0), Some(Cow::Borrowed(s)) if s == unchanged));
    }
    let source = "إشعار 👩‍👧 ⌘⇧N";
    let expected = "إشعار 👩‍👧 Ctrl+Shift+N";
    assert_eq!(key_label(source, Keys::Names, expected.len()).as_deref(), Some(expected));
    assert_eq!(key_label(source, Keys::Names, expected.len() - 1), None);
    assert_eq!(key_label("搜索（⌘K）", Keys::Touch, 0).as_deref(), Some("搜索"));
    for (key, label) in [
        ("⌘", "Ctrl"), ("⌃", "Ctrl"), ("⌥", "Alt"), ("⇧", "Shift"), ("↩", "Enter"),
        ("⌤", "Enter"), ("⌫", "Backspace"), ("⌦", "Delete"), ("⎋", "Esc"), ("⇥", "Tab"),
        ("⎵", "Space"), ("⇪", "Caps Lock"), ("⇞", "Page Up"), ("⇟", "Page Down"),
        ("↖", "Home"), ("↘", "End"),
    ] {
        assert_eq!(key_label(key, Keys::Names, label.len()).as_deref(), Some(label));
    }
}

#[test]
fn chords_and_sentences_name_their_keys_and_phones_drop_the_hint() {
    use loom_strings::{key_label, Keys};

    for (text, label) in [
        ("⌘K", "Ctrl+K"), ("⇧⌘F", "Ctrl+Shift+F"), ("⌃⌘⌥D", "Ctrl+Alt+D"), ("⌘ + ?", "Ctrl + ?"),
        ("⌘+K or ESC", "Ctrl+K or ESC"), ("⌘+", "Ctrl++"), ("⌘↑ / ⌘↓", "Ctrl+↑ / Ctrl+↓"), ("⌘,", "Ctrl+,"),
        ("Stop (⌘.)", "Stop (Ctrl+.)"), ("⇧⌘↩", "Ctrl+Shift+Enter"), ("Add ⌘, ⌃ or ⌥ to the key.", "Add Ctrl, Ctrl or Alt to the key."),
        ("⌘B / **", "Ctrl+B / **"), ("Привет → é", "Привет → é"), ("", ""),
    ] {
        assert_eq!(key_label(text, Keys::Names, 64).as_deref(), Some(label));
    }
    for (text, label) in [
        ("Search (⌘K)", "Search"), ("Search", "Search"), ("Photos (12)", "Photos (12)"), ("⌘C", "Ctrl+C"),
        ("Send with ⌘ + Enter", "Send with Ctrl + Enter"),
    ] {
        assert_eq!(key_label(text, Keys::Touch, 64).as_deref(), Some(label));
    }
}
