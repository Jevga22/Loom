use super::pasteboard::windows::file_address;
use icu_segmenter::GraphemeClusterSegmenter;
use image::{
    ImageFormat, Rgba, RgbaImage,
    imageops::{FilterType, resize},
};
use loom_strings::canonical;
use std::{
    collections::{HashMap, HashSet},
    fs,
    hash::{BuildHasher, RandomState},
    mem,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(super) const INPUT: &str = "text";
const DEFAULT_SOUND: &str = "default";
const HEADING_LIMIT: usize = 300;
const BODY_LIMIT: usize = 2800;
const CONTROL_LIMIT: usize = 150;
const SOURCE_LIMIT: usize = 400;
const REPLY_LIMIT: usize = 16 << 10;
const PICTURE_SIDE: u32 = 96;
const LARGEST_SIDE: u32 = 4096;
const LATE_ANSWER: Duration = Duration::from_secs(5);
const SOUND_PAUSE: Duration = Duration::from_millis(500);

#[derive(Clone, Copy)]
pub(super) struct Image<'a> {
    pub width: u32,
    pub height: u32,
    pub premultiplied: &'a [u8],
}

#[derive(Clone, Copy)]
pub(super) struct Reply<'a> {
    pub button: &'a str,
    pub placeholder: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct Request<'a> {
    pub account: Option<i64>,
    pub identifier: &'a str,
    pub title: &'a str,
    pub subtitle: &'a str,
    pub body: &'a str,
    pub sound: Option<&'a str>,
    pub dismiss: Option<&'a str>,
    pub reply: Option<Reply<'a>>,
    pub image: Image<'a>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Opened,
    Dismissed,
    Replied(String),
    Forgotten,
}

pub(super) trait Host {
    fn unrestricted(&self) -> bool;
    fn show(&mut self, xml: &str, tag: &str, group: &str) -> bool;
    fn tags(&self, group: &str) -> Option<HashSet<String>>;
    fn remove(&mut self, tag: &str, group: &str);
    fn clear(&mut self);
    fn play(&mut self, file: &str);
    fn now(&self) -> Instant;
}

#[derive(Clone, Copy)]
enum Action {
    Open,
    Reply,
    Dismiss,
}

impl Action {
    fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Reply => "reply",
            Self::Dismiss => "dismiss",
        }
    }

    fn named(name: &str) -> Option<Self> {
        [Self::Open, Self::Reply, Self::Dismiss].into_iter().find(|action| action.name() == name)
    }
}

fn push(text: &mut String, letter: char, attribute: bool) {
    match letter {
        '&' => text.push_str("&amp;"),
        '<' => text.push_str("&lt;"),
        '>' => text.push_str("&gt;"),
        '"' => text.push_str("&quot;"),
        '\r' => text.push_str("&#13;"),
        '\t' if attribute => text.push_str("&#9;"),
        '\n' if attribute => text.push_str("&#10;"),
        '\t' | '\n' => text.push(letter),
        '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
        _ => text.push(letter),
    }
}

fn escaped(text: &str, limit: usize, attribute: bool) -> String {
    let (mut shown, mut start) = (String::new(), 0);
    for end in GraphemeClusterSegmenter::new().segment_str(text).skip(1) {
        let kept = shown.len();
        text[start..end].chars().for_each(|letter| push(&mut shown, letter, attribute));
        if shown.len() > limit {
            shown.truncate(kept);
            shown.push('…');
            break;
        }
        start = end;
    }
    shown
}

fn markup(request: &Request<'_>, picture: Option<&str>, tag: &str, group: &str, silent: bool) -> String {
    let arguments = |action: Action| format!("{group}.{tag}.{}", action.name());
    let button = |title: &str, action: Action, hint: &str| {
        let title = escaped(title, CONTROL_LIMIT, true);
        format!(r#"<action content="{title}" arguments="{}" activationType="background"{hint}/>"#, arguments(action))
    };
    let mut xml = format!(r#"<toast launch="{}"><visual><binding template="ToastGeneric">"#, arguments(Action::Open));
    for (text, limit) in [(request.title, HEADING_LIMIT), (request.subtitle, HEADING_LIMIT), (request.body, BODY_LIMIT)] {
        let text = escaped(text, limit, false);
        if !text.is_empty() {
            xml.push_str(&format!("<text>{text}</text>"));
        }
    }
    if let Some(source) = picture {
        xml.push_str(&format!(r#"<image placement="appLogoOverride" hint-crop="circle" src="{source}"/>"#));
    }
    xml.push_str("</binding></visual>");
    if request.reply.is_some() || request.dismiss.is_some() {
        xml.push_str("<actions>");
        if let Some(reply) = request.reply {
            let placeholder = escaped(reply.placeholder, CONTROL_LIMIT, true);
            xml.push_str(&format!(r#"<input id="{INPUT}" type="text" placeHolderContent="{placeholder}"/>"#));
            xml.push_str(&button(reply.button, Action::Reply, &format!(r#" hint-inputId="{INPUT}""#)));
        }
        if let Some(title) = request.dismiss {
            xml.push_str(&button(title, Action::Dismiss, ""));
        }
        xml.push_str("</actions>");
    }
    match request.sound {
        Some(sound) if !silent => {
            let sound = if sound == DEFAULT_SOUND { "Default" } else { "IM" };
            xml.push_str(&format!(r#"<audio src="ms-winsoundevent:Notification.{sound}"/>"#));
        }
        _ => xml.push_str(r#"<audio silent="true"/>"#),
    }
    xml.push_str("</toast>");
    xml
}

fn is_file(sound: &str) -> bool {
    let bytes = sound.as_bytes();
    matches!(bytes.first(), Some(b'/' | b'\\')) || bytes.get(1) == Some(&b':')
}

impl Image<'_> {
    pub fn small(&self, limit: u32) -> Option<RgbaImage> {
        let side = self.width.max(self.height);
        if self.width.min(self.height) == 0 || side > LARGEST_SIDE || self.premultiplied.len() != (self.width * self.height * 4) as usize {
            return None;
        }
        let mut image = RgbaImage::from_raw(self.width, self.height, self.premultiplied.to_vec())?;
        if side > limit {
            let scaled = |edge: u32| ((edge * limit + side / 2) / side).max(1);
            image = resize(&image, scaled(self.width), scaled(self.height), FilterType::Triangle);
        }
        for Rgba([color @ .., alpha]) in image.pixels_mut() {
            let alpha = u32::from(*alpha);
            for value in color {
                *value = (u32::from(*value) * 255 + alpha / 2).checked_div(alpha).unwrap_or(0).min(255) as u8;
            }
        }
        Some(image)
    }
}

struct Picture {
    file: PathBuf,
    source: String,
}

impl Picture {
    fn save(folder: &Path, name: &str, image: &Image<'_>) -> Option<Self> {
        let file = folder.join(name).with_extension("png");
        let mut source = String::new();
        file_address(file.to_str()?)?.chars().for_each(|letter| push(&mut source, letter, true));
        if source.len() > SOURCE_LIMIT {
            return None;
        }
        let small = image.small(PICTURE_SIDE)?;
        fs::create_dir_all(folder).ok()?;
        let picture = Self { file, source };
        small.save_with_format(&picture.file, ImageFormat::Png).ok()?;
        Some(picture)
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.file);
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    account: Option<i64>,
    identifier: String,
}

struct Record {
    number: u64,
    replies: bool,
    dismisses: bool,
    picture: Option<Picture>,
    expires: Option<Instant>,
}

impl Record {
    fn tag(&self) -> String {
        self.number.to_string()
    }

    fn offers(&self, action: Action) -> bool {
        match action {
            Action::Open => true,
            Action::Reply => self.replies,
            Action::Dismiss => self.dismisses,
        }
    }
}

pub(super) struct Center<H> {
    host: H,
    group: String,
    folder: PathBuf,
    records: HashMap<Key, Record>,
    last: u64,
    sounded: Option<Instant>,
    begun: bool,
    ended: bool,
}

impl<H: Host> Center<H> {
    pub fn new(host: H, folder: PathBuf) -> Self {
        let group = format!("{:016x}{:016x}", RandomState::new().hash_one(0), RandomState::new().hash_one(1));
        Self { host, group, folder, records: HashMap::new(), last: 0, sounded: None, begun: false, ended: false }
    }

    pub fn clear_earlier(&mut self) {
        if !mem::replace(&mut self.begun, true) {
            self.host.clear();
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    pub fn post(&mut self, request: &Request<'_>) -> Option<u64> {
        if self.ended {
            return None;
        }
        self.clear_earlier();
        let key = Key { account: request.account, identifier: canonical(request.identifier).into_owned() };
        let tone = request.sound.filter(|sound| is_file(sound) && self.host.unrestricted());
        self.last += 1;
        let record = Record {
            number: self.records.get(&key).map_or(self.last, |record| record.number),
            replies: request.reply.is_some(),
            dismisses: request.dismiss.is_some(),
            picture: Picture::save(&self.folder, &format!("{}-{}", self.group, self.last), &request.image),
            expires: None,
        };
        let (number, tag) = (record.number, record.tag());
        let source = record.picture.as_ref().map(|picture| picture.source.as_str());
        let xml = markup(request, source, &tag, &self.group, tone.is_some());
        if !self.host.show(&xml, &tag, &self.group) {
            return None;
        }
        self.records.insert(key, record);
        if let Some(tone) = tone {
            let now = self.host.now();
            if self.sounded.is_none_or(|last| now.saturating_duration_since(last) >= SOUND_PAUSE) {
                self.sounded = Some(now);
                self.host.play(tone);
            }
        }
        Some(number)
    }

    pub fn list(&mut self) -> (Vec<u64>, Vec<u64>) {
        let (shown, now) = (self.host.tags(&self.group), self.host.now());
        let mut forgotten = Vec::new();
        self.records.retain(|_, record| {
            if shown.as_ref().is_some_and(|shown| shown.contains(&record.tag())) {
                record.expires = None;
            } else if record.expires.is_some_and(|expires| expires <= now) {
                forgotten.push(record.number);
                return false;
            } else if record.expires.is_none() && shown.is_some() {
                record.picture = None;
                record.expires = Some(now + LATE_ANSWER);
            }
            true
        });
        let mut listed: Vec<u64> = self.records.values().filter(|record| record.expires.is_none()).map(|record| record.number).collect();
        listed.sort_unstable();
        (listed, forgotten)
    }

    pub fn respond(&mut self, arguments: &str, typed: &str) -> Option<(u64, Answer)> {
        let mut parts = arguments.split('.');
        let (Some(group), Some(tag), Some(action), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return None };
        let action = Action::named(action).filter(|_| group == self.group)?;
        let now = self.host.now();
        let answers = |record: &Record| record.tag() == tag && record.offers(action) && record.expires.is_none_or(|expires| expires > now);
        let key = self.records.iter().find(|(_, record)| answers(record))?.0.clone();
        let number = self.forget(&key)?;
        let answer = match action {
            Action::Open => Answer::Opened,
            Action::Dismiss => Answer::Dismissed,
            Action::Reply if typed.len() <= REPLY_LIMIT && !typed.trim().is_empty() => Answer::Replied(typed.into()),
            Action::Reply => Answer::Forgotten,
        };
        Some((number, answer))
    }

    pub fn remove(&mut self, identifiers: &[&str]) -> Vec<u64> {
        let identifiers: HashSet<_> = identifiers.iter().map(|identifier| canonical(identifier)).collect();
        let keys: Vec<Key> = self.records.keys().filter(|key| identifiers.contains(key.identifier.as_str())).cloned().collect();
        keys.iter().filter_map(|key| self.forget(key)).collect()
    }

    pub fn quit(&mut self) {
        self.ended = true;
        for record in mem::take(&mut self.records).into_values() {
            self.host.remove(&record.tag(), &self.group);
        }
    }

    fn forget(&mut self, key: &Key) -> Option<u64> {
        let record = self.records.remove(key)?;
        self.host.remove(&record.tag(), &self.group);
        Some(record.number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::clipboard::file_path;
    use std::{
        cell::Cell,
        env, process,
        sync::atomic::{AtomicU32, Ordering},
    };
    use windows::{Data::Xml::Dom::XmlDocument, core::HSTRING};

    const TONE: &str = "C:/Users/Someone/AppData/Roaming/Telegram/media/tone";
    const REPLY: Reply<'_> = Reply { button: "Send", placeholder: "Message" };
    const DOT: Image<'_> = Image { width: 1, height: 1, premultiplied: &[1, 2, 3, 255] };

    struct Toast {
        xml: String,
        tag: String,
        group: String,
    }

    struct Fake {
        shown: Vec<Toast>,
        played: Vec<String>,
        questions: Cell<usize>,
        clears: usize,
        unrestricted: bool,
        refuses: bool,
        hides_list: bool,
        now: Instant,
    }

    impl Host for Fake {
        fn unrestricted(&self) -> bool {
            self.questions.set(self.questions.get() + 1);
            self.unrestricted
        }

        fn show(&mut self, xml: &str, tag: &str, group: &str) -> bool {
            if self.refuses {
                return false;
            }
            XmlDocument::new().unwrap().LoadXml(&HSTRING::from(xml)).unwrap();
            assert!(xml.len() <= 5120, "{}", xml.len());
            assert!(tag.len() <= 64 && group.len() <= 64);
            self.remove(tag, group);
            self.shown.push(Toast { xml: xml.into(), tag: tag.into(), group: group.into() });
            true
        }

        fn tags(&self, group: &str) -> Option<HashSet<String>> {
            (!self.hides_list).then(|| self.shown.iter().filter(|toast| toast.group == group).map(|toast| toast.tag.clone()).collect())
        }

        fn remove(&mut self, tag: &str, group: &str) {
            self.shown.retain(|toast| toast.tag != tag || toast.group != group);
        }

        fn clear(&mut self) {
            self.clears += 1;
            self.shown.clear();
        }

        fn play(&mut self, file: &str) {
            self.played.push(file.into());
        }

        fn now(&self) -> Instant {
            self.now
        }
    }

    fn between(xml: &str, open: &str, close: &str) -> Vec<String> {
        let marks = [("&#9;", "\t"), ("&#10;", "\n"), ("&#13;", "\r"), ("&quot;", "\""), ("&gt;", ">"), ("&lt;", "<"), ("&amp;", "&")];
        let plain = |text: &str| marks.iter().fold(text.to_owned(), |text, (mark, letter)| text.replace(mark, letter));
        xml.split(open).skip(1).map(|rest| plain(rest.split(close).next().unwrap())).collect()
    }

    impl Toast {
        fn texts(&self) -> Vec<String> {
            between(&self.xml, "<text>", "</text>")
        }

        fn buttons(&self) -> Vec<String> {
            between(&self.xml, "<action content=\"", "\"")
        }

        fn arguments(&self, button: Option<&str>) -> Option<String> {
            let Some(button) = button else { return between(&self.xml, "<toast launch=\"", "\"").pop() };
            let place = self.buttons().iter().position(|title| title == button)?;
            Some(between(&self.xml, " arguments=\"", "\"").swap_remove(place))
        }

        fn picture(&self) -> Option<PathBuf> {
            let source = between(&self.xml, "<image placement=\"appLogoOverride\" hint-crop=\"circle\" src=\"", "\"").pop()?;
            Some(file_path(source.as_bytes()).unwrap().into())
        }

        fn silent(&self) -> bool {
            self.xml.contains("<audio silent=\"true\"/>")
        }
    }

    impl Center<Fake> {
        fn toast(&self, title: &str) -> &Toast {
            self.host.shown.iter().rfind(|toast| toast.texts().first().is_some_and(|text| text == title)).unwrap()
        }

        fn titles(&self) -> Vec<String> {
            self.host.shown.iter().map(|toast| toast.texts().swap_remove(0)).collect()
        }

        fn dismiss(&mut self, title: &str) {
            self.host.shown.retain(|toast| toast.texts()[0] != title);
        }

        fn click(&mut self, title: &str, button: Option<&str>, typed: &str) -> Option<(u64, Answer)> {
            let arguments = self.toast(title).arguments(button).unwrap();
            self.dismiss(title);
            self.respond(&arguments, typed)
        }

        fn last(&self) -> &Toast {
            self.host.shown.last().unwrap()
        }

        fn files(&self) -> Vec<PathBuf> {
            fs::read_dir(&self.folder).map(|files| files.map(|file| file.unwrap().path()).collect()).unwrap_or_default()
        }
    }

    impl<H> Drop for Center<H> {
        fn drop(&mut self) {
            self.records.clear();
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    fn center_in(folder: PathBuf) -> Center<Fake> {
        let host = Fake {
            shown: Vec::new(),
            played: Vec::new(),
            questions: Cell::new(0),
            clears: 0,
            unrestricted: true,
            refuses: false,
            hides_list: false,
            now: Instant::now(),
        };
        Center::new(host, folder)
    }

    fn center() -> Center<Fake> {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let name = format!("фото {}{}-{}", "&".repeat(24), process::id(), LAST.fetch_add(1, Ordering::Relaxed));
        center_in(env::temp_dir().join(name))
    }

    fn request(identifier: &str) -> Request<'_> {
        Request {
            account: Some(1),
            identifier,
            title: identifier,
            subtitle: "",
            body: "",
            sound: None,
            dismiss: None,
            reply: None,
            image: Image { width: 0, height: 0, premultiplied: &[] },
        }
    }

    #[test]
    fn a_post_is_shown_replaced_and_removed() {
        let mut center = center();
        assert_eq!(center.post(&Request { title: "one", ..request("m1") }), Some(1));
        assert_eq!(center.post(&request("m2")), Some(2));
        assert_eq!(center.post(&Request { title: "two", ..request("m1") }), Some(1));
        assert_eq!(center.titles(), ["m2", "two"]);
        assert_eq!(center.list(), (vec![1, 2], vec![]));
        assert_eq!(center.remove(&["m1", "missing"]), [1]);
        assert_eq!(center.titles(), ["m2"]);
        assert_eq!(center.list(), (vec![2], vec![]));
        assert_eq!(center.post(&request("m1")), Some(4));
    }

    #[test]
    fn the_same_identifier_in_two_accounts_stays_separate() {
        let mut center = center();
        center.post(&Request { title: "first", ..request("m1") });
        center.post(&Request { title: "second", account: Some(2), ..request("m1") });
        assert_eq!(center.titles(), ["first", "second"]);
        assert_eq!(center.click("second", None, ""), Some((2, Answer::Opened)));
        assert_eq!(center.list(), (vec![1], vec![]));
        center.post(&Request { title: "third", account: None, ..request("m1") });
        let mut removed = center.remove(&["m1"]);
        removed.sort_unstable();
        assert_eq!(removed, [1, 3]);
        assert!(center.titles().is_empty());
    }

    #[test]
    fn an_identifier_written_another_way_is_the_same() {
        let mut center = center();
        assert_eq!(center.post(&request("caf\u{e9}")), Some(1));
        assert_eq!(center.post(&request("cafe\u{301}")), Some(1));
        assert_eq!(center.remove(&["cafe\u{301}"]), [1]);
    }

    #[test]
    fn actions_arriving_after_the_toast_leaves_windows_history() {
        let mut center = center();
        let actions = [(None, "", Answer::Opened), (Some("Read"), "", Answer::Dismissed), (Some("Send"), "да", Answer::Replied("да".into()))];
        for delay in [None, Some(1), Some(6)] {
            for (button, typed, expected) in &actions {
                let number = center.post(&Request { reply: Some(REPLY), dismiss: Some("Read"), ..request("m1") }).unwrap();
                let arguments = center.toast("m1").arguments(*button).unwrap();
                center.dismiss("m1");
                if let Some(delay) = delay {
                    assert_eq!(center.list(), (vec![], vec![]));
                    center.host.now += Duration::from_secs(delay);
                }
                let answer = center.respond(&arguments, typed);
                if delay == Some(6) {
                    assert_eq!(answer, None);
                    assert_eq!(center.list(), (vec![], vec![number]));
                } else {
                    let (from, answer) = answer.unwrap();
                    assert_eq!((from, &answer), (number, expected));
                }
                assert_eq!(center.respond(&arguments, typed), None);
                assert_eq!(center.list(), (vec![], vec![]));
            }
        }
    }

    #[test]
    fn an_empty_reply_is_not_sent() {
        let mut center = center();
        for typed in ["", " \n", &"🦋".repeat(4097)] {
            let number = center.post(&Request { reply: Some(REPLY), ..request("m1") }).unwrap();
            assert_eq!(center.click("m1", Some("Send"), typed), Some((number, Answer::Forgotten)));
            assert_eq!(center.list(), (vec![], vec![]));
        }
        center.post(&Request { reply: Some(REPLY), ..request("m1") });
        let longest = "🦋".repeat(4096);
        assert_eq!(center.click("m1", Some("Send"), &longest).unwrap().1, Answer::Replied(longest));
    }

    #[test]
    fn a_replaced_alert_ignores_buttons_no_longer_offered() {
        let mut center = center();
        center.post(&Request { reply: Some(REPLY), dismiss: Some("Read"), ..request("m1") });
        let [reply, dismiss] = ["Send", "Read"].map(|button| center.toast("m1").arguments(Some(button)).unwrap());
        center.post(&request("m1"));
        assert!(center.toast("m1").buttons().is_empty());
        assert_eq!(center.respond(&reply, "late"), None);
        assert_eq!(center.respond(&dismiss, ""), None);
        assert_eq!(center.list(), (vec![1], vec![]));
        assert_eq!(center.click("m1", None, ""), Some((1, Answer::Opened)));
    }

    #[test]
    fn a_click_on_a_replaced_alert_still_opens_it() {
        let mut center = center();
        center.post(&Request { title: "one", ..request("m1") });
        let arguments = center.toast("one").arguments(None).unwrap();
        center.post(&Request { title: "two", ..request("m1") });
        assert_eq!(center.respond(&arguments, ""), Some((1, Answer::Opened)));
        assert!(center.titles().is_empty());
    }

    #[test]
    fn unknown_arguments_are_ignored() {
        let mut center = center();
        center.post(&request("m1"));
        let group = center.group.clone();
        assert_eq!(center.last().arguments(None).unwrap(), format!("{group}.1.open"));
        let unknown =
            [String::from("another.1.open"), format!("{group}.999.open"), format!("{group}.01.open"), format!("{group}.1.delete"), format!("{group}.1.open.open")];
        for arguments in ["", "open", ".."].map(String::from).into_iter().chain(unknown) {
            assert_eq!(center.respond(&arguments, ""), None, "{arguments}");
        }
        assert_eq!(center.list(), (vec![1], vec![]));
    }

    #[test]
    fn alerts_cleared_in_windows_are_forgotten() {
        let mut center = center();
        center.post(&request("m1"));
        center.post(&request("m2"));
        center.dismiss("m1");
        center.host.hides_list = true;
        assert_eq!(center.list(), (vec![1, 2], vec![]));
        center.host.hides_list = false;
        assert_eq!(center.list(), (vec![2], vec![]));
        center.host.now += LATE_ANSWER;
        assert_eq!(center.list(), (vec![2], vec![1]));
        assert_eq!(center.list(), (vec![2], vec![]));
    }

    #[test]
    fn alerts_of_an_earlier_run_are_cleared_once_and_cannot_answer() {
        let mut first = center();
        first.post(&Request { image: DOT, ..request("m1") });
        let arguments = first.last().arguments(None).unwrap();
        let mut second = center_in(first.folder.clone());
        second.host.shown = mem::take(&mut first.host.shown);
        assert_eq!((second.host.clears, second.files().len()), (0, 1));
        second.clear_earlier();
        assert_eq!((second.titles().len(), second.files().len()), (0, 0));
        second.post(&Request { image: DOT, ..request("m2") });
        second.clear_earlier();
        assert_eq!(second.host.clears, 1);
        assert_eq!(second.respond(&arguments, ""), None);
        assert_eq!((second.list(), second.files().len()), ((vec![1], vec![]), 1));
    }

    #[test]
    fn quitting_takes_the_alerts_away_and_none_comes_later() {
        let mut center = center();
        center.post(&Request { image: DOT, ..request("m1") });
        center.post(&Request { account: Some(2), ..request("m2") });
        let arguments = center.toast("m1").arguments(None).unwrap();
        center.quit();
        assert_eq!((center.titles().len(), center.files().len()), (0, 0));
        assert_eq!(center.respond(&arguments, ""), None);
        assert_eq!(center.post(&request("m3")), None);
        assert!(center.titles().is_empty());
        assert_eq!(center.list(), (vec![], vec![]));
    }

    #[test]
    fn a_refused_post_leaves_the_earlier_alert_alone() {
        let mut center = center();
        center.host.refuses = true;
        assert_eq!(center.post(&Request { image: DOT, ..request("m1") }), None);
        assert_eq!((center.list(), center.files().len()), ((vec![], vec![]), 0));
        center.host.refuses = false;
        let number = center.post(&Request { title: "one", image: DOT, ..request("m1") }).unwrap();
        let files = center.files();
        center.host.refuses = true;
        assert_eq!(center.post(&Request { title: "two", image: DOT, ..request("m1") }), None);
        assert_eq!(center.files(), files);
        assert_eq!(center.click("one", None, ""), Some((number, Answer::Opened)));
    }

    #[test]
    fn the_app_plays_a_tone_that_is_a_file_and_windows_plays_the_default() {
        let mut center = center();
        let tones = [Some(TONE), Some("default"), None, Some(r"C:\Sounds\two.mp3"), Some("note"), Some("/Sounds/three.ogg"), Some(r"\\share\tone.ogg"), Some("")];
        for sound in tones {
            center.post(&Request { sound, ..request("m1") });
            center.host.now += SOUND_PAUSE;
            let audio = between(&center.last().xml, "<audio ", "/>").pop().unwrap();
            let expected = match sound {
                Some("default") => "src=\"ms-winsoundevent:Notification.Default\"",
                Some("note" | "") => "src=\"ms-winsoundevent:Notification.IM\"",
                _ => "silent=\"true\"",
            };
            assert_eq!(audio, expected, "{sound:?}");
        }
        assert_eq!(center.host.played, [TONE, r"C:\Sounds\two.mp3", "/Sounds/three.ogg", r"\\share\tone.ogg"]);
        assert_eq!(center.host.questions.get(), 4);
    }

    #[test]
    fn a_sound_name_that_is_not_a_file_plays_the_message_sound_of_windows() {
        let mut center = center();
        for unrestricted in [true, false] {
            center.host.unrestricted = unrestricted;
            for sound in ["", "Default", "ms-appx:///private.wav", "ms-winsoundevent:Notification.private"] {
                center.post(&Request { sound: Some(sound), ..request("m1") });
                let xml = &center.last().xml;
                assert!(xml.contains(r#"<audio src="ms-winsoundevent:Notification.IM"/>"#) && !xml.contains("private"), "{sound:?}");
            }
        }
        assert!(center.host.played.is_empty());
    }

    #[test]
    fn ten_quick_notifications_play_the_tone_once() {
        let mut center = center();
        for identifier in 0..10 {
            center.post(&Request { sound: Some(TONE), ..request(&identifier.to_string()) });
            center.host.now += SOUND_PAUSE / 20;
        }
        assert_eq!(center.host.played, [TONE]);
        assert_eq!(center.host.shown.len(), 10);
        assert!(center.host.shown.iter().all(Toast::silent));
    }

    #[test]
    fn windows_plays_its_own_sound_unless_it_allows_every_notification() {
        let mut center = center();
        center.host.unrestricted = false;
        center.post(&Request { sound: Some(TONE), ..request("m1") });
        assert!(!center.last().silent());
        assert!(center.last().xml.contains("Notification.IM") && !center.last().xml.contains("Someone"));
        assert!(center.host.played.is_empty());
        center.host.unrestricted = true;
        center.post(&Request { sound: Some(TONE), ..request("m1") });
        assert!(center.last().silent() && !center.last().xml.contains("Someone"));
        assert_eq!(center.host.played, [TONE]);
    }

    #[test]
    fn a_toast_that_is_not_shown_plays_nothing() {
        let mut center = center();
        center.host.refuses = true;
        center.post(&Request { sound: Some(TONE), ..request("m1") });
        assert!(center.host.played.is_empty());
    }

    #[test]
    fn every_part_of_a_request_is_mapped() {
        let mut center = center();
        let whole =
            Request { title: "A & B", subtitle: "Group", body: "1 < 2 \"3\"", sound: Some("tone"), reply: Some(REPLY), dismiss: Some("Mark as Read"), ..request("a") };
        center.post(&whole);
        let expected = concat!(
            r#"<toast launch="S.1.open"><visual><binding template="ToastGeneric">"#,
            r#"<text>A &amp; B</text><text>Group</text><text>1 &lt; 2 &quot;3&quot;</text></binding></visual>"#,
            r#"<actions><input id="text" type="text" placeHolderContent="Message"/>"#,
            r#"<action content="Send" arguments="S.1.reply" activationType="background" hint-inputId="text"/>"#,
            r#"<action content="Mark as Read" arguments="S.1.dismiss" activationType="background"/></actions>"#,
            r#"<audio src="ms-winsoundevent:Notification.IM"/></toast>"#
        );
        assert_eq!(center.last().xml.replace(&center.group, "S"), expected);
    }

    #[test]
    fn a_plain_request_is_silent_and_has_no_buttons() {
        let mut center = center();
        center.post(&request("A"));
        let expected = r#"<toast launch="S.1.open"><visual><binding template="ToastGeneric"><text>A</text></binding></visual><audio silent="true"/></toast>"#;
        assert_eq!(center.last().xml.replace(&center.group, "S"), expected);
    }

    #[test]
    fn text_is_shown_as_written() {
        let mut center = center();
        for text in ["<b>&amp;</b>", "Привет 🦋 東京", "שלום \"עולם\"", "one\r\ntwo\tthree", "]]> ' `"] {
            let reply = Some(Reply { button: text, placeholder: text });
            center.post(&Request { title: text, subtitle: text, body: text, reply, dismiss: Some(text), ..request("a") });
            let toast = center.last();
            assert_eq!(toast.texts(), [text, text, text]);
            assert_eq!(toast.buttons(), [text, text]);
            assert_eq!(between(&toast.xml, "placeHolderContent=\"", "\""), [text]);
            assert!(!toast.xml.contains('\r'));
        }
        center.post(&Request { title: "a\tb\nc", dismiss: Some("a\tb\nc"), ..request("a") });
        assert!(center.last().xml.contains("<text>a\tb\nc</text>") && center.last().xml.contains("content=\"a&#9;b&#10;c\""));
    }

    #[test]
    fn characters_that_xml_forbids_do_not_lose_the_alert() {
        let mut center = center();
        let text = "a\u{0}\u{1}b\u{b}\u{1f}c\u{fffe}\u{ffff}";
        let reply = Some(Reply { button: text, placeholder: text });
        center.post(&Request { title: text, subtitle: "\u{1}", body: text, reply, dismiss: Some(text), ..request("a") });
        assert_eq!(center.last().texts(), ["abc", "abc"]);
        assert_eq!(center.last().buttons(), ["abc", "abc"]);
        assert_eq!(between(&center.last().xml, "placeHolderContent=\"", "\""), ["abc"]);
    }

    #[test]
    fn long_text_is_cut_to_fit() {
        let mut center = center();
        let stacked = format!("e{}", "\u{301}".repeat(3000));
        for (piece, count) in [("a", 5000), ("ж", 5000), ("&", 5000), ("\"", 5000), ("🦋", 5000), ("👨‍👩‍👧‍👦", 1000), (stacked.as_str(), 2)] {
            let text = piece.repeat(count);
            let reply = Some(Reply { button: &text, placeholder: &text });
            center.post(&Request { title: &text, subtitle: &text, body: &text, sound: Some("tone"), reply, dismiss: Some(&text), image: DOT, ..request("a") });
            let toast = center.last();
            assert!(toast.picture().is_some());
            assert_eq!((toast.texts().len(), toast.buttons().len()), (3, 2));
            for shown in toast.texts().iter().chain(&toast.buttons()) {
                let kept = shown.strip_suffix('…').unwrap();
                assert!(text.starts_with(kept) && kept.len().is_multiple_of(piece.len()), "{piece}");
            }
        }
        let body = "ж".repeat(1400);
        center.post(&Request { body: &body, ..request("a") });
        assert_eq!(center.last().texts(), ["a", body.as_str()]);
    }

    #[test]
    fn identifiers_and_accounts_stay_local() {
        let mut center = center();
        let secret = format!("secret{}", "0".repeat(100));
        center.post(&Request { account: Some(777_777), title: "A", ..request(&secret) });
        let toast = center.last();
        for value in [&toast.xml, &toast.tag, &toast.group] {
            assert!(!value.contains("secret") && !value.contains("777777"));
        }
    }

    #[test]
    fn the_picture_keeps_its_pixels() {
        let mut center = center();
        let premultiplied = [255, 0, 0, 255, 0, 64, 32, 128, 0, 0, 0, 0, 10, 20, 30, 255];
        center.post(&Request { image: Image { width: 2, height: 2, premultiplied: &premultiplied }, ..request("m1") });
        let saved = image::open(center.last().picture().unwrap()).unwrap().into_rgba8();
        assert_eq!(saved.dimensions(), (2, 2));
        assert_eq!(saved.into_raw(), [255, 0, 0, 255, 0, 128, 64, 128, 0, 0, 0, 0, 10, 20, 30, 255]);
    }

    #[test]
    fn a_large_picture_is_scaled_down() {
        let mut center = center();
        let premultiplied = [40, 80, 120, 255].repeat(300 * 200);
        center.post(&Request { image: Image { width: 300, height: 200, premultiplied: &premultiplied }, ..request("m1") });
        let saved = image::open(center.last().picture().unwrap()).unwrap().into_rgba8();
        assert_eq!(saved.dimensions(), (96, 64));
        assert!(saved.pixels().all(|pixel| pixel.0 == [40, 80, 120, 255]));
    }

    #[test]
    fn a_picture_lives_as_long_as_its_toast() {
        let mut center = center();
        let with_picture = |identifier| Request { image: DOT, ..request(identifier) };
        assert!(center.files().is_empty());
        center.post(&with_picture("m1"));
        let first = center.files();
        assert_eq!(first.len(), 1);
        center.post(&with_picture("m1"));
        assert_eq!(center.files().len(), 1);
        assert_ne!(center.files(), first);
        assert_eq!(center.last().picture().unwrap().file_name(), center.files()[0].file_name());
        center.post(&request("m1"));
        assert!(center.files().is_empty() && center.last().picture().is_none());
        let ends: [fn(&mut Center<Fake>); 4] = [
            |center| _ = center.click("m2", None, ""),
            |center| _ = center.remove(&["m2"]),
            |center| {
                center.dismiss("m2");
                center.list();
            },
            Center::quit,
        ];
        for end in ends {
            center.post(&with_picture("m2"));
            assert_eq!(center.files().len(), 1);
            end(&mut center);
            assert!(center.files().is_empty());
        }
    }

    #[test]
    fn a_picture_that_cannot_be_used_does_not_stop_the_toast() {
        let mut center = center();
        for image in [Image { width: 2, ..DOT }, Image { width: 0, ..DOT }, Image { width: 4097, premultiplied: &[9; 4097 * 4], ..DOT }] {
            assert!(center.post(&Request { image, ..request("m1") }).is_some());
            assert!(center.last().picture().is_none() && center.files().is_empty());
        }
        fs::write(&center.folder, []).unwrap();
        let mut inside_a_file = center_in(center.folder.join("inside a file"));
        assert!(inside_a_file.post(&Request { image: DOT, ..request("m2") }).is_some());
        assert!(inside_a_file.last().picture().is_none());
        fs::remove_file(&center.folder).unwrap();
        let mut too_long = center_in(env::temp_dir().join("ж".repeat(80)));
        assert!(too_long.post(&Request { image: DOT, ..request("m3") }).is_some());
        assert!(too_long.last().picture().is_none() && !too_long.folder.exists());
    }
}
