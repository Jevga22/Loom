use loom_spelling::Dictionary;

fn dictionary(affixes: &str, words: &str) -> Dictionary {
    Dictionary::read(affixes.as_bytes(), words.as_bytes()).unwrap()
}

fn english() -> Dictionary {
    dictionary(
        "SET UTF-8
TRY esianrtolcdugmphbyfvkwz'
NOSUGGEST !
KEEPCASE K
FORBIDDENWORD F
ICONV 1
ICONV ’ '
REP 3
REP f ph
REP ^alot$ a_lot
REP shun$ tion
KEY qwertyuiop|asdfghjkl|zxcvbnm
MAP 1
MAP aá

PFX U Y 1
PFX U 0 un .

SFX S Y 4
SFX S y ies [^aeiou]y
SFX S 0 s [aeiou]y
SFX S 0 es [sxzh]
SFX S 0 s [^sxzhy]

SFX D Y 3
SFX D 0 d e
SFX D y ied [^aeiou]y
SFX D 0 ed [^ey]

SFX M N 1
SFX M 0 's .
",
        "17
a
lot
hello
world/SM
station/SM
phone/SDM
tie/USD
party/SM
box/SD
London/M
NASA/M
OpenOffice/M
kPa/K
damn/!
undoubted/F
doubt/USD
café
",
    )
}

fn russian() -> Dictionary {
    dictionary(
        "SET UTF-8
TRY оаитенрсвйлпкьыяудмзшбчгщюжцёхфэъ

SFX A Y 5
SFX A а ы а
SFX A а е а
SFX A а у а
SFX A а ой а
SFX A а 0 [^к]а

SFX V Y 4
SFX V ть л [аеиоуыюя]ть
SFX V ть ла [аеиоуыюя]ть
SFX V ть ю [ая]ть
SFX V ть ет [ая]ть
",
        "10
машина/A
лампа/A
Москва/A
делать/V
гулять/V
привет
кто
то
либо
по-русски
",
    )
}

fn assert_first(dict: &Dictionary, pairs: &[(&str, &str)]) {
    for &(typed, wanted) in pairs {
        assert_eq!(
            dict.suggestions(typed, 8).first().map(String::as_str),
            Some(wanted),
            "{typed}"
        );
    }
}

#[test]
fn one_mistake_plain_words() {
    assert_first(
        &english(),
        &[
            ("wrold", "world"),
            ("helllo", "hello"),
            ("hllo", "hello"),
            ("fone", "phone"),
            ("stashun", "station"),
            ("wprld", "world"),
        ],
    );
    assert_first(&russian(), &[("мошина", "машина"), ("првиет", "привет")]);
}

#[test]
fn one_mistake_affixed_words() {
    assert_first(&english(), &[("partyes", "parties")]);
    assert_first(&russian(), &[("машны", "машины"), ("гуляеет", "гуляет")]);
}

#[test]
fn missing_space() {
    let dict = english();
    assert_eq!(
        dict.suggestions("alot", 8).first().map(String::as_str),
        Some("a lot")
    );
    assert!(
        dict.suggestions("helloworld", 8)
            .iter()
            .any(|word| word == "hello world")
    );
}

#[test]
fn case_of_mistake_stays() {
    assert_first(
        &english(),
        &[
            ("Wrold", "World"),
            ("WROLD", "WORLD"),
            ("lodnon", "London"),
            ("nasa", "NASA"),
        ],
    );
    assert_first(&russian(), &[("масква", "Москва"), ("Првиет", "Привет")]);
}

#[test]
fn two_mistakes_find_nearest_forms() {
    assert!(
        english()
            .suggestions("stasions", 8)
            .iter()
            .any(|word| word == "stations")
    );
    assert!(
        russian()
            .suggestions("мошыной", 8)
            .iter()
            .any(|word| word == "машиной")
    );
}

#[test]
fn hidden_and_forbidden_words_are_not_offered() {
    let dict = english();
    assert!(dict.accepts("damn"));
    assert!(!dict.suggestions("damm", 8).iter().any(|word| word == "damn"));
    assert!(
        !dict
            .suggestions("undoubtedd", 8)
            .iter()
            .any(|word| word == "undoubted")
    );
}

#[test]
fn hyphenated_word_keeps_its_right_part() {
    assert_eq!(
        russian()
            .suggestions("машина-лапма", 8)
            .first()
            .map(String::as_str),
        Some("машина-лампа")
    );
}

#[test]
fn only_a_few_parts_are_corrected() {
    let dict = english();
    assert_eq!(
        dict.suggestions("wrold-hello-helllo", 8)
            .first()
            .map(String::as_str),
        Some("world-hello-hello")
    );
    let long = vec!["wrold"; 20].join("-");
    assert!(dict.suggestions(&long, 8).is_empty());
    assert!(dict.suggestions("wrold--helllo", 8).is_empty());
}

#[test]
fn conversion_that_makes_hyphens_ends() {
    let dict = dictionary("SET UTF-8\nTRY ab\nICONV 1\nICONV a a-a\n", "2\nb\ncab\n");
    assert!(dict.suggestions("ac", 8).is_empty());
    assert_eq!(
        dict.suggestions("cb", 8).first().map(String::as_str),
        Some("b")
    );
}

#[test]
fn similarity_with_a_single_candidate() {
    let dict = dictionary("SET UTF-8\n", "1\nabcdefghijklm\n");
    assert_eq!(dict.suggestions("xbcdefyhijklm", 1), ["abcdefghijklm"]);
    assert!(dict.suggestions("xbcdefyhijkzm", 1).is_empty());
}

#[test]
fn limit_holds() {
    let dict = english();
    assert!(dict.suggestions("wrold", 0).is_empty());
    assert_eq!(dict.suggestions("wrold", 1), ["world"]);
    assert!(dict.suggestions("", 8).is_empty());
}

fn large_try_dictionary() -> Dictionary {
    let alphabet = "-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ'";
    let affixes = format!(
        "SET UTF-8\nTRY {alphabet}\nKEY qwertyuiop|asdfghjkl|zxcvbnm\n\
         PFX U Y 1\nPFX U 0 un .\nSFX S Y 1\nSFX S 0 s .\n"
    );
    let words = "8\nplanet/S\ncreate/US\nsignal/S\nstream/S\nbridge/S\ngarden/S\nGrain\n-rain\n";
    dictionary(&affixes, words)
}

#[test]
fn all_edit_kinds_and_large_try_alphabet_plain_words() {
    let dict = large_try_dictionary();
    assert_first(
        &dict,
        &[
            ("planat", "planet"),
            ("plnet", "planet"),
            ("plannet", "planet"),
            ("palnet", "planet"),
            ("lanetp", "planet"),
            ("Srain", "Grain"),
        ],
    );
    assert!(!dict.suggestions("rain", 8).iter().any(|word| word == "-rain"));
}

#[test]
fn all_edit_kinds_and_large_try_alphabet_affixed_words() {
    let dict = large_try_dictionary();
    assert_first(&dict, &[("uncreats", "uncreates"), ("brdiges", "bridges")]);
}

#[test]
fn map_sharps_double_swap_repeated_bigram_and_splits() {
    let dict = dictionary(
        "SET UTF-8\nCHECKSHARPS\nSUBSTANDARD X\nMAP 2\nMAP eé\nMAP aá\nOCONV 1\nOCONV ' ’\n",
        "9\ncafé\ngroß\nbacd\nebacd\nabx\nice cream\nslang/X\ncan't\nabcdefghijklm\n",
    );
    assert_first(
        &dict,
        &[
            ("cafe", "café"),
            ("GROZ", "GROSS"),
            ("abdc", "bacd"),
            ("abecd", "ebacd"),
            ("ababx", "abx"),
            ("icecream", "ice cream"),
            ("canx't", "can’t"),
        ],
    );
    assert!(!dict.suggestions("slangx", 8).iter().any(|word| word == "slang"));
    assert_eq!(dict.suggestions("xbcdefyhijklm", 1), ["abcdefghijklm"]);
    assert!(dict.suggestions("xbcdefyhijkzm", 1).is_empty());
    let overlong = "a".repeat(65);
    assert!(dict.suggestions(&overlong, 8).is_empty());

    let no_split = dictionary("SET UTF-8\nNOSPLITSUGS\n", "2\nhello\nworld\n");
    assert!(
        !no_split
            .suggestions("helloworld", 8)
            .iter()
            .any(|word| word == "hello world")
    );
}

#[test]
fn doubts_suggest_findings_and_utf16_seam() {
    let affix = dictionary(
        "SET UTF-8\nTRY esianrtolcdugmphbyfvkwz\nSFX S Y 1\nSFX S 0 s .\n",
        "2\nplanet/S\nworld\n",
    );
    assert_eq!(affix.suggestions("plnets", 8), ["planets", "planet"]);
    assert_eq!(affix.suggestions("plnats", 8), ["planets"]);
    assert_eq!(affix.suggestions("planets-wrold", 8), ["planets-world"]);
    let u16_in: Vec<u16> = "plnets".encode_utf16().collect();
    let u16_out: Vec<String> = affix
        .suggestions_utf16(&u16_in, 8)
        .into_iter()
        .map(|item| String::from_utf16_lossy(&item))
        .collect();
    assert_eq!(u16_out, ["planets", "planet"]);
    assert!(affix.suggestions_utf16(&[0xD800, 0x0061, 0xDC00], 8).is_empty());

    let comp = dictionary(
        "SET UTF-8\nTRY abcdefghijklmnopqrstuvwxyz\nCOMPOUNDFLAG C\n",
        "2\nhouse/C\nboat/C\n",
    );
    assert_eq!(comp.suggestions("housebaot", 8), ["houseboat"]);

    let brk = dictionary("SET UTF-8\nBREAK 1\nBREAK /\n", "2\nhello\nworld\n");
    assert_eq!(brk.suggestions("hello/hello-wrold", 8), ["hello/hello-world"]);

    let num = dictionary("SET UTF-8\n", "1\nworld\n");
    assert_eq!(num.suggestions("2026-wrold", 8), ["2026-world"]);

    let dot = dictionary("SET UTF-8\nTRY .\n", "2\nDr.\nworld\n");
    assert_eq!(dot.suggestions("Drx", 8), ["Dr."]);
    assert_eq!(dot.suggestions("Dr.-wrold", 8), ["Dr.-world"]);

    let apos = dictionary("SET UTF-8\n", "2\nd'Arc\nworld\n");
    assert_eq!(apos.suggestions("D'ARC-wrold", 8), ["D'ARC-world"]);

    let sharp1 = dictionary("SET UTF-8\nCHECKSHARPS\n", "2\ngroß\nworld\n");
    assert_eq!(sharp1.suggestions("GROSS-wrold", 8), ["GROSS-world"]);

    let sharp2 = dictionary(
        "SET UTF-8\nCHECKSHARPS\nKEEPCASE K\n",
        "3\ngroß/K\nHaus/K\nworld\n",
    );
    assert_eq!(sharp2.suggestions("Groß-wrold", 8), ["Groß-world"]);
    assert_eq!(sharp2.suggestions("HAUS-wrold", 8), ["HAUS-world"]);

    let forb = dictionary(
        "SET UTF-8\nFORBIDDENWORD F\nBREAK 1\nBREAK /\n",
        "4\nfoo\nbar\nfoo\\/bar/F\nworld\n",
    );
    assert!(!forb.accepts("FOO/BAR"));
    assert!(forb.suggestions("FOO/BAR-wrold", 8).is_empty());

    let expand = dictionary(
        "SET UTF-8\nTRY a\nICONV 2\nICONV z bbbbbbbbbbbbbbbb\nICONV ~ 0\n",
        "1\ncat\n",
    );
    let huge = "z".repeat(200_000);
    assert!(expand.suggestions(&huge, 8).is_empty());
    let stripped = format!("{}ct{}", "~".repeat(200), ".".repeat(200));
    assert_eq!(expand.suggestions(&stripped, 8), ["cat"]);
}
