use super::{
    Clipboard, Contents,
    format::{
        FILE_NAMES, FILE_URL, HTML, IMAGES, PNG, STRING, URL, charset, contents, link_formats, offered,
        pasteboard_type, text,
    },
    links::{Links, URI_LIST, file_entry, link_contents, parse_links, valid_url_string, web_url},
    locked,
    packed::{FileEntry, QuickState},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

pub(super) const LINK_LIMIT: usize = 1 << 20;
pub(super) const DATA_LIMIT: usize = 1 << 28;

#[derive(Clone, Default)]
struct Copied {
    declared: Vec<String>,
    data: HashMap<String, Vec<u8>>,
    files: Vec<FileEntry>,
}

impl Copied {
    fn is_empty(&self) -> bool {
        self.data.is_empty() && self.files.is_empty()
    }

    fn links(&self) -> Links {
        let web = self
            .data
            .get(URL)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(valid_url_string)
            .into_iter()
            .collect();
        Links { files: self.files.clone(), web }
    }

    fn contents(&self) -> Contents {
        let url = self.data.get(URL).and_then(|bytes| std::str::from_utf8(bytes).ok());
        let mut out = if let Some(web) = url.and_then(web_url) {
            link_contents(&Links { files: self.files.clone(), web: vec![web] })
        } else if !self.files.is_empty() {
            link_contents(&Links { files: self.files.clone(), web: Vec::new() })
        } else if let Some(other) = url.and_then(valid_url_string) {
            vec![(URI_LIST.into(), Arc::from(format!("{other}\r\n").into_bytes()))]
        } else {
            Vec::new()
        };
        for kind in self.declared.iter().filter(|kind| kind.as_str() != URL) {
            out.extend(contents(self.data.get(kind).map(Vec::as_slice), kind));
        }
        out
    }

    fn set(&mut self, value: Option<Vec<u8>>, kind: &str) {
        if !self.declared.iter().any(|existing| existing == kind) {
            self.declared.push(kind.to_owned());
        }
        if kind == FILE_URL {
            self.files = value
                .and_then(|bytes| {
                    let is_directory = bytes.last() == Some(&b'/');
                    let uri = String::from_utf8_lossy(&bytes);
                    file_entry(&uri, is_directory)
                })
                .into_iter()
                .collect();
        } else if let Some(bytes) = value {
            self.data.insert(kind.to_owned(), bytes);
        } else {
            self.data.remove(kind);
        }
    }
}

#[derive(Clone)]
enum Owner {
    App(Copied),
    Other { formats: Vec<String>, links: Option<Links> },
}

struct State {
    owner: Owner,
    count: usize,
    is_scheduled: bool,
}

pub(super) struct Board {
    bus: Arc<dyn Clipboard>,
    schedule: Box<dyn Fn() + Send + Sync>,
    state: Mutex<State>,
    #[cfg(test)]
    on_drop: Option<Box<dyn FnOnce() + Send + Sync>>,
}

#[cfg(test)]
impl Drop for Board {
    fn drop(&mut self) {
        if let Some(cleanup) = self.on_drop.take() {
            cleanup();
        }
    }
}

impl Board {
    pub(super) fn unseeded(bus: Arc<dyn Clipboard>, schedule: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            bus,
            schedule: Box::new(schedule),
            state: Mutex::new(State {
                owner: Owner::Other { formats: Vec::new(), links: None },
                count: 0,
                is_scheduled: false,
            }),
            #[cfg(test)]
            on_drop: None,
        }
    }

    #[cfg(test)]
    pub(super) fn new(bus: Arc<dyn Clipboard>, schedule: impl Fn() + Send + Sync + 'static) -> Self {
        let board = Self::unseeded(bus, schedule);
        board.seed_initial_formats();
        board
    }

    #[cfg(test)]
    fn with_cleanup(
        bus: Arc<dyn Clipboard>,
        schedule: impl Fn() + Send + Sync + 'static,
        cleanup: impl FnOnce() + Send + Sync + 'static,
    ) -> Self {
        let mut board = Self::new(bus, schedule);
        board.on_drop = Some(Box::new(cleanup));
        board
    }

    pub(super) fn seed_initial_formats(&self) {
        let formats = self.bus.formats();
        let mut state = locked(&self.state);
        if state.count == 0 {
            state.owner = Owner::Other { formats, links: None };
        }
    }

    pub(super) fn change_count(&self) -> usize {
        locked(&self.state).count
    }

    pub(super) fn quick_state(&self) -> QuickState {
        let state = locked(&self.state);
        let (has_string, can_read_image) = match &state.owner {
            Owner::App(copied) => (
                copied.data.contains_key(STRING),
                IMAGES.iter().any(|&kind| copied.data.contains_key(kind)),
            ),
            Owner::Other { formats, .. } => (
                !offered(formats, STRING).is_empty(),
                IMAGES.iter().any(|&kind| !offered(formats, kind).is_empty()),
            ),
        };
        QuickState {
            change_count: state.count as i64,
            has_string,
            can_read_image,
        }
    }

    pub(super) fn item_contents(&self) -> (Vec<String>, Vec<FileEntry>) {
        let (owner, turn) = {
            let state = locked(&self.state);
            (state.owner.clone(), state.count)
        };
        match owner {
            Owner::App(copied) => (copied.declared, copied.files),
            Owner::Other { ref formats, .. } => {
                let formats = formats.clone();
                let Some(links) = self.links(owner, turn) else {
                    return (Vec::new(), Vec::new());
                };
                let mut found = Vec::new();
                if !links.files.is_empty() {
                    found.push(FILE_URL.to_owned());
                    found.push(FILE_NAMES.to_owned());
                }
                if !links.web.is_empty() {
                    found.push(URL.to_owned());
                }
                for format in &formats {
                    if let Some(kind) = pasteboard_type(format) {
                        found.push(kind);
                    }
                }
                let mut types = Vec::new();
                for kind in found {
                    if !types.contains(&kind) {
                        types.push(kind);
                    }
                }
                (types, links.files)
            }
        }
    }

    pub(super) fn available_type(&self, types: &[String]) -> Option<usize> {
        let (owner, turn) = {
            let state = locked(&self.state);
            (state.owner.clone(), state.count)
        };
        match owner {
            Owner::App(copied) => types.iter().position(|kind| {
                if kind == FILE_URL || kind == FILE_NAMES {
                    !copied.files.is_empty()
                } else {
                    copied.data.contains_key(kind)
                }
            }),
            Owner::Other { formats, links: mut resolved } => {
                for (index, kind) in types.iter().enumerate() {
                    if kind == FILE_URL || kind == FILE_NAMES || kind == URL {
                        if resolved.is_none() {
                            resolved = self.links(
                                Owner::Other { formats: formats.clone(), links: None },
                                turn,
                            );
                        }
                        let Some(ref resolved) = resolved else {
                            return None;
                        };
                        let present = if kind == URL {
                            !resolved.web.is_empty()
                        } else {
                            !resolved.files.is_empty()
                        };
                        if present {
                            return Some(index);
                        }
                    } else if !offered(&formats, kind).is_empty() {
                        return Some(index);
                    }
                }
                None
            }
        }
    }

    pub(super) fn read_string(&self, kind: &str) -> Option<String> {
        self.read(kind, |url| url, |data, format| text(&data, format))
    }

    pub(super) fn read_data(&self, kind: &str) -> Option<Vec<u8>> {
        self.read(
            kind,
            String::into_bytes,
            |data, format| {
                if (kind == STRING || kind == HTML) && charset(format, &data).is_some() {
                    text(&data, format).map(String::into_bytes)
                } else {
                    Some(data)
                }
            },
        )
    }

    pub(super) fn declare_types(&self, types: Vec<String>) -> usize {
        self.replace(Copied { declared: types, data: HashMap::new(), files: Vec::new() })
    }

    pub(super) fn add_types(&self, types: Vec<String>) -> usize {
        let mut state = locked(&self.state);
        let Owner::App(copied) = &mut state.owner else {
            return 0;
        };
        for kind in types {
            if !copied.declared.contains(&kind) {
                copied.declared.push(kind);
            }
        }
        state.count
    }

    pub(super) fn set_data(&self, data: Option<Vec<u8>>, kind: &str) -> bool {
        let is_owner = {
            let mut state = locked(&self.state);
            if let Owner::App(copied) = &mut state.owner {
                copied.set(data, kind);
                true
            } else {
                false
            }
        };
        if is_owner {
            self.schedule_offer();
        }
        is_owner
    }

    pub(super) fn write_files_and_png(&self, files: Vec<FileEntry>, png: Option<Vec<u8>>) -> bool {
        let mut copied = Copied {
            declared: if files.is_empty() { Vec::new() } else { vec![FILE_URL.to_owned()] },
            data: HashMap::new(),
            files,
        };
        if let Some(png) = png {
            copied.set(Some(png), PNG);
        }
        if copied.is_empty() {
            return false;
        }
        self.replace(copied);
        true
    }

    pub(super) fn offer(&self) -> bool {
        let (source, turn) = {
            let mut state = locked(&self.state);
            state.is_scheduled = false;
            (state.owner.clone(), state.count)
        };
        let Owner::App(copied) = source else {
            return false;
        };
        if copied.is_empty() {
            self.bus.release();
            return true;
        }
        if self.bus.offer(copied.contents()) {
            return true;
        }
        let formats = self.bus.formats();
        let mut state = locked(&self.state);
        if state.count == turn && !state.is_scheduled {
            state.owner = Owner::Other { formats, links: None };
            state.count += 1;
        }
        false
    }

    pub(super) fn taken(&self, formats: Vec<String>) {
        let mut state = locked(&self.state);
        if state.is_scheduled && matches!(&state.owner, Owner::App(copied) if !copied.is_empty()) {
            return;
        }
        state.owner = Owner::Other { formats, links: None };
        state.count += 1;
    }

    fn replace(&self, copied: Copied) -> usize {
        let count = {
            let mut state = locked(&self.state);
            state.owner = Owner::App(copied);
            state.count += 1;
            state.count
        };
        self.schedule_offer();
        count
    }

    fn schedule_offer(&self) {
        let is_first = {
            let mut state = locked(&self.state);
            let first = !state.is_scheduled;
            state.is_scheduled = true;
            first
        };
        if is_first {
            (self.schedule)();
        }
    }

    fn links(&self, owner: Owner, turn: usize) -> Option<Links> {
        let formats = match owner {
            Owner::App(copied) => return Some(copied.links()),
            Owner::Other { links: Some(links), .. } => return Some(links),
            Owner::Other { formats, links: None } => formats,
        };
        let mut result: Option<Links> = None;
        for format in link_formats(&formats) {
            if self.change_count() != turn {
                return None;
            }
            let Some(data) = self.bus.read(format, LINK_LIMIT) else {
                continue;
            };
            let parsed = parse_links(&data, format);
            let non_empty = !parsed.files.is_empty() || !parsed.web.is_empty();
            result = Some(parsed);
            if non_empty {
                break;
            }
        }
        let Some(result) = result else {
            return (self.change_count() == turn).then(Links::default);
        };
        let mut state = locked(&self.state);
        if state.count != turn {
            return None;
        }
        state.owner = Owner::Other { formats, links: Some(result.clone()) };
        Some(result)
    }

    fn read<T>(
        &self,
        kind: &str,
        link: impl FnOnce(String) -> T,
        decode: impl Fn(Vec<u8>, &str) -> Option<T>,
    ) -> Option<T> {
        let (owner, turn) = {
            let state = locked(&self.state);
            (state.owner.clone(), state.count)
        };
        if kind == URL || kind == FILE_URL {
            let links = self.links(owner.clone(), turn)?;
            let found = if kind == URL {
                links.web.first().cloned()
            } else {
                links.files.first().map(FileEntry::url_string)
            };
            if let Some(url) = found {
                return Some(link(url));
            }
        }
        match owner {
            Owner::App(copied) => copied.data.get(kind).and_then(|bytes| decode(bytes.clone(), "")),
            Owner::Other { formats, .. } => {
                for format in offered(&formats, kind) {
                    let value = self.bus.read(format, DATA_LIMIT).and_then(|data| decode(data, format));
                    if self.change_count() != turn {
                        return None;
                    }
                    if let Some(value) = value {
                        return Some(value);
                    }
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::pasteboard::{
        format::CONCEALED,
        links::web_url,
        packed::{pack_items, unpack_files, unpack_strings},
    };
    use std::sync::Weak;

    #[derive(Default)]
    struct FakeState {
        contents: HashMap<String, Vec<u8>>,
        formats: Vec<String>,
        reads: Vec<String>,
        offers: Vec<Contents>,
        releases: usize,
        refuses: bool,
        unavailable: Option<String>,
        during_read: Option<Box<dyn FnOnce() + Send>>,
        observers: Vec<(usize, Weak<Board>)>,
        next_observer: usize,
    }

    #[derive(Default)]
    struct FakeClipboard {
        state: Mutex<FakeState>,
    }

    impl FakeClipboard {
        fn observe(&self, board: &Arc<Board>) -> usize {
            let mut state = locked(&self.state);
            state.next_observer += 1;
            let id = state.next_observer;
            state.observers.push((id, Arc::downgrade(board)));
            id
        }

        fn remove_observer(&self, id: usize) {
            locked(&self.state).observers.retain(|(existing, _)| *existing != id);
        }

        fn observer_count(&self) -> usize {
            locked(&self.state).observers.len()
        }

        fn copy_elsewhere(&self, entries: Vec<(&str, Vec<u8>)>) {
            let (formats, boards) = {
                let mut state = locked(&self.state);
                state.contents = entries.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
                let mut formats: Vec<String> = state.contents.keys().cloned().collect();
                formats.sort();
                state.formats = formats.clone();
                let boards: Vec<Arc<Board>> = state.observers.iter().filter_map(|(_, weak)| weak.upgrade()).collect();
                (formats, boards)
            };
            for board in boards {
                board.taken(formats.clone());
            }
        }

        fn copy_elsewhere_map(&self, contents: HashMap<String, Vec<u8>>) {
            let entries: Vec<(String, Vec<u8>)> = contents.into_iter().collect();
            let (formats, boards) = {
                let mut state = locked(&self.state);
                state.contents = entries.into_iter().collect();
                let mut formats: Vec<String> = state.contents.keys().cloned().collect();
                formats.sort();
                state.formats = formats.clone();
                let boards: Vec<Arc<Board>> = state.observers.iter().filter_map(|(_, weak)| weak.upgrade()).collect();
                (formats, boards)
            };
            for board in boards {
                board.taken(formats.clone());
            }
        }

        fn text(&self, format: &str) -> Option<String> {
            locked(&self.state).contents.get(format).map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        }

        fn raw(&self, format: &str) -> Option<Vec<u8>> {
            locked(&self.state).contents.get(format).cloned()
        }

        fn contents_snapshot(&self) -> HashMap<String, Vec<u8>> {
            locked(&self.state).contents.clone()
        }

        fn reads(&self) -> Vec<String> {
            locked(&self.state).reads.clone()
        }

        fn offers_count(&self) -> usize {
            locked(&self.state).offers.len()
        }

        fn releases(&self) -> usize {
            locked(&self.state).releases
        }

        fn set_refuses(&self, refuses: bool) {
            locked(&self.state).refuses = refuses;
        }

        fn set_unavailable(&self, format: Option<&str>) {
            locked(&self.state).unavailable = format.map(str::to_owned);
        }

        fn set_during_read(&self, hook: impl FnOnce() + Send + 'static) {
            locked(&self.state).during_read = Some(Box::new(hook));
        }
    }

    impl Clipboard for FakeClipboard {
        fn formats(&self) -> Vec<String> {
            locked(&self.state).formats.clone()
        }

        fn read(&self, format: &str, limit: usize) -> Option<Vec<u8>> {
            let (hook, result) = {
                let mut state = locked(&self.state);
                state.reads.push(format.to_owned());
                let hook = state.during_read.take();
                let result = if state.unavailable.as_deref() == Some(format) {
                    None
                } else {
                    state.contents.get(format).filter(|data| data.len() <= limit).cloned()
                };
                (hook, result)
            };
            if let Some(hook) = hook {
                hook();
            }
            result
        }

        fn offer(&self, contents: Contents) -> bool {
            let mut state = locked(&self.state);
            if state.refuses {
                return false;
            }
            state.offers.push(contents.clone());
            state.formats = contents.iter().map(|(format, _)| format.clone()).collect();
            state.contents = contents.into_iter().map(|(format, data)| (format, data.to_vec())).collect();
            true
        }

        fn release(&self) {
            let mut state = locked(&self.state);
            state.releases += 1;
            state.contents.clear();
            state.formats.clear();
        }
    }

    struct Harness {
        clipboard: Arc<FakeClipboard>,
        board: Arc<Board>,
        scheduled: Arc<Mutex<Vec<Weak<Board>>>>,
    }

    impl Harness {
        fn new() -> Self {
            let clipboard = Arc::new(FakeClipboard::default());
            let scheduled: Arc<Mutex<Vec<Weak<Board>>>> = Arc::new(Mutex::new(Vec::new()));
            let slot: Arc<Mutex<Weak<Board>>> = Arc::new(Mutex::new(Weak::new()));
            let queue = Arc::clone(&scheduled);
            let target = Arc::clone(&slot);
            let board = Arc::new(Board::new(Arc::clone(&clipboard) as Arc<dyn Clipboard>, move || {
                locked(&queue).push(locked(&target).clone());
            }));
            *locked(&slot) = Arc::downgrade(&board);
            clipboard.observe(&board);
            Self { clipboard, board, scheduled }
        }

        fn settle(&self) {
            let work = std::mem::take(&mut *locked(&self.scheduled));
            for weak in work {
                if let Some(board) = weak.upgrade() {
                    board.offer();
                }
            }
        }

        fn copy_text(&self, value: &str) -> bool {
            self.board.declare_types(vec![STRING.to_owned()]);
            self.board.set_data(Some(value.as_bytes().to_vec()), STRING)
        }

        fn types(&self) -> Vec<String> {
            self.board.item_contents().0
        }

        fn file_paths(&self) -> Option<Vec<String>> {
            let files = self.board.item_contents().1;
            (!files.is_empty()).then(|| files.iter().map(|file| file.display_path().to_owned()).collect())
        }

        fn file_urls(&self) -> Vec<String> {
            self.board.item_contents().1.iter().map(FileEntry::url_string).collect()
        }

        fn has_string(&self) -> bool {
            self.board.quick_state().has_string
        }

        fn can_read_image(&self) -> bool {
            self.board.quick_state().can_read_image
        }

        fn available_type(&self, types: &[&str]) -> Option<String> {
            let wanted: Vec<String> = types.iter().map(|&t| t.to_owned()).collect();
            self.board.available_type(&wanted).map(|idx| wanted[idx].clone())
        }

        fn assert_text(&self, value: Option<&str>, types: &[&str]) {
            for &kind in types {
                assert_eq!(self.board.read_string(kind).as_deref(), value, "{kind}");
                assert_eq!(self.board.read_data(kind).as_deref(), value.map(str::as_bytes), "{kind}");
            }
        }
    }

    fn picture_without_text(board: &Arc<Board>) -> Option<Box<dyn Fn() -> Option<Vec<u8>>>> {
        let count = board.change_count();
        let text = board.read_string(STRING).unwrap_or_default();
        if !text.chars().all(char::is_whitespace) {
            return None;
        }
        let candidates = [PNG, "public.jpeg", "org.webmproject.webp"];
        let offered: Vec<String> = candidates
            .iter()
            .filter(|&&kind| board.change_count() == count && board.available_type(&[kind.to_owned()]).is_some())
            .map(|&kind| kind.to_owned())
            .collect();
        if offered.is_empty() || board.change_count() != count {
            return None;
        }
        let board = Arc::clone(board);
        Some(Box::new(move || {
            for kind in &offered {
                if board.change_count() != count {
                    return None;
                }
                if let Some(data) = board.read_data(kind) && !data.is_empty() {
                    return Some(data);
                }
            }
            None
        }))
    }

    fn encode_utf16_le(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    fn encode_utf16_be(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_be_bytes).collect()
    }

    fn encode_utf16_with_bom(text: &str) -> Vec<u8> {
        let mut out = vec![0xff, 0xfe];
        out.extend(encode_utf16_le(text));
        out
    }

    #[test]
    fn copied_text_is_offered_once_in_every_text_format() {
        let h = Harness::new();
        assert!(h.copy_text("Привет 👋"));
        assert_eq!(h.board.read_string(STRING).as_deref(), Some("Привет 👋"));
        assert_eq!(h.clipboard.offers_count(), 0);
        h.settle();
        assert_eq!(h.clipboard.offers_count(), 1);
        for format in ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"] {
            assert_eq!(h.clipboard.text(format).as_deref(), Some("Привет 👋"), "{format}");
        }
        assert_eq!(h.clipboard.releases(), 0);
    }

    #[test]
    fn text_is_read_in_the_best_format_another_app_offers() {
        let h = Harness::new();
        let cases: Vec<(Vec<(&str, Vec<u8>)>, Option<&str>)> = vec![
            (vec![("STRING", vec![0x63, 0x61, 0x66, 0xE9]), ("UTF8_STRING", "café".as_bytes().to_vec())], Some("café")),
            (vec![("STRING", vec![0x63, 0x61, 0x66, 0xE9])], Some("café")),
            (vec![("text/plain; charset=\"UTF-8\"", "да".as_bytes().to_vec())], Some("да")),
            (vec![("text/plain;charset=utf8", "да".as_bytes().to_vec())], Some("да")),
            (vec![("text/plain;charset=utf-8;format=flowed", "да".as_bytes().to_vec())], Some("да")),
            (vec![("text/plain; format=flowed; charset = \"UTF8\"", "да".as_bytes().to_vec())], Some("да")),
            (vec![("text/plain;format=flowed;charset=unknown", b"no".to_vec())], None),
            (vec![("text/plain", vec![0xFF, 0xFE, 0x41, 0x00])], Some("A")),
            (vec![("UTF8_STRING", b"end\0".to_vec())], Some("end")),
            (vec![("text/plain;charset=utf-8", vec![0xC3]), ("text/plain", b"next".to_vec())], Some("next")),
            (vec![("text/plain;format=flowed;charset=utf-16le", vec![65, 0])], Some("A")),
            (vec![("text/plain;charset=iso-8859-1;format=flowed", vec![0xE9])], Some("é")),
            (vec![("text/plain", Vec::new())], Some("")),
            (vec![("image/png", b"png".to_vec())], None),
            (vec![], None),
        ];
        for (entries, expected) in cases {
            let label: Vec<&str> = entries.iter().map(|(k, _)| *k).collect();
            h.clipboard.copy_elsewhere(entries);
            assert_eq!(h.board.read_string(STRING).as_deref(), expected, "{label:?}");
            assert_eq!(h.has_string(), expected.is_some(), "{label:?}");
        }
    }

    #[test]
    fn x11_string_returns_latin1_text_and_its_utf8_bytes() {
        let h = Harness::new();
        let cases: Vec<(Vec<(&str, Vec<u8>)>, &str)> = vec![
            (vec![("STRING", vec![0xFF, 0xFE, 9, 0xE9, 10, 0, 0])], "ÿþ\té\n"),
            (vec![("STRING", vec![0xFE, 0xFF, 65, 66])], "þÿAB"),
            (vec![("STRING", vec![99, 97, 102, 0xE9])], "café"),
            (vec![("sTrInG", vec![0xE9])], "é"),
            (vec![("STRING", vec![65, 0, 66, 0])], "A\0B"),
            (vec![("STRING", Vec::new())], ""),
            (vec![("STRING", vec![0xE9]), ("UTF8_STRING", "Привет".as_bytes().to_vec())], "Привет"),
        ];
        for (entries, expected) in cases {
            h.clipboard.copy_elsewhere(entries);
            h.assert_text(Some(expected), &[STRING]);
        }
    }

    #[test]
    fn clipboard_charsets_provide_utf8_text_and_html() {
        let h = Harness::new();
        let value = "Я👋A";
        let with_nul = format!("{value}\0");
        for (charset_name, data) in [
            ("utf-16", encode_utf16_with_bom(&with_nul)),
            ("utf-16le", encode_utf16_le(&with_nul)),
            ("utf-16be", encode_utf16_be(&with_nul)),
        ] {
            let plain_key = format!("text/plain; charset=\"{}\"", charset_name.to_uppercase());
            let html_key = format!("text/html;charset={charset_name}");
            h.clipboard.copy_elsewhere(vec![(&plain_key, data.clone()), (&html_key, data)]);
            assert!(h.has_string());
            assert_eq!(h.types(), [HTML, STRING]);
            h.assert_text(Some(value), &[STRING, HTML]);
        }
        h.clipboard.copy_elsewhere(vec![("text/plain;charset=iso-8859-1", vec![0xFF, 0xFE, 10, 0xE9, 0])]);
        h.assert_text(Some("ÿþ\né"), &[STRING]);
    }

    #[test]
    fn utf16_byte_order_mark_gives_text_and_html_the_same_utf8_bytes() {
        let h = Harness::new();
        let value = "<b>Я👋A</b>";
        let with_nuls = format!("{value}\0\0");
        for (marker, encoded) in [
            (&[0xFF, 0xFE][..], encode_utf16_le(&with_nuls)),
            (&[0xFE, 0xFF][..], encode_utf16_be(&with_nuls)),
        ] {
            let bytes = [marker, &encoded].concat();
            h.clipboard.copy_elsewhere(vec![
                ("text/plain", bytes.clone()),
                ("text/html", bytes.clone()),
                ("image/png", bytes.clone()),
            ]);
            h.assert_text(Some(value), &[STRING, HTML]);
            assert_eq!(h.board.read_data(PNG), Some(bytes));
            h.clipboard.copy_elsewhere(vec![
                ("text/html", [marker, &[65]].concat()),
                ("text/html;charset=utf-8", value.as_bytes().to_vec()),
            ]);
            h.assert_text(Some(value), &[HTML]);
        }
    }

    #[test]
    fn utf16_clipboard_keeps_interior_zeros_and_refuses_unpaired_surrogates() {
        let h = Harness::new();
        let check = |charset_name: &str, data: Vec<u8>, expected: Option<&str>| {
            let plain = format!("text/plain;charset={charset_name}");
            let html = format!("text/html;charset={charset_name}");
            h.clipboard.copy_elsewhere(vec![(&plain, data.clone()), (&html, data)]);
            h.assert_text(expected, &[STRING, HTML]);
        };
        check("utf-16le", vec![65, 0, 0, 0, 66, 0, 0, 0], Some("A\0B"));
        check("utf-16be", vec![0, 65, 0, 0, 0, 66, 0, 0], Some("A\0B"));
        check("utf-16", vec![0xFF, 0xFE, 0x3D, 0xD8, 0, 0xDE, 0, 0], Some("😀"));
        check("utf-16le", vec![0, 0xD8], None);
        check("utf-16be", vec![0xDC, 0], None);
    }

    #[test]
    fn clipboard_prefers_utf8_and_skips_incomplete_utf16() {
        let h = Harness::new();
        h.clipboard.copy_elsewhere(vec![("text/plain;charset=utf-16le", vec![65, 0]), ("UTF8_STRING", b"B".to_vec())]);
        assert_eq!(h.board.read_string(STRING).as_deref(), Some("B"));
        h.clipboard.copy_elsewhere(vec![("text/plain;charset=utf-16le", vec![65]), ("text/plain;charset=iso-8859-1", vec![0xE9])]);
        assert_eq!(h.board.read_data(STRING).as_deref(), Some("é".as_bytes()));
    }

    #[test]
    fn a_picture_is_pasted_only_without_text() {
        let h = Harness::new();
        let mut pictures = Vec::new();
        let paste = || picture_without_text(&h.board).and_then(|load| load());
        for (format, name) in [("image/png", "png"), ("image/jpeg", "jpeg"), ("image/webp", "webp")] {
            h.clipboard.copy_elsewhere(vec![(format, name.as_bytes().to_vec())]);
            pictures.push(paste());
            h.clipboard.copy_elsewhere(vec![(format, name.as_bytes().to_vec()), ("text/plain;charset=utf-8", b" \n".to_vec())]);
            pictures.push(paste());
            h.clipboard.copy_elsewhere(vec![(format, name.as_bytes().to_vec()), ("text/plain;charset=utf-8", b"caption".to_vec())]);
            pictures.push(paste());
        }
        let expected: Vec<Option<Vec<u8>>> = ["png", "jpeg", "webp"]
            .into_iter()
            .flat_map(|name| [Some(name.as_bytes().to_vec()), Some(name.as_bytes().to_vec()), None])
            .collect();
        assert_eq!(pictures, expected);
        h.clipboard.copy_elsewhere(vec![("text/plain;charset=utf-8", b"text".to_vec())]);
        pictures.push(paste());
        assert_eq!(pictures.last(), Some(&None));
    }

    #[test]
    fn picture_loader_stays_with_the_original_copy() {
        let h = Harness::new();
        let (old, next) = (vec![1], vec![2]);
        assert!(picture_without_text(&h.board).is_none());
        h.clipboard.copy_elsewhere(vec![("image/png", old.clone()), ("image/jpeg", next.clone())]);
        let load = picture_without_text(&h.board).unwrap();
        let pending = picture_without_text(&h.board).unwrap();
        assert!(h.clipboard.reads().is_empty());
        assert_eq!(load(), Some(old));
        h.clipboard.copy_elsewhere(vec![("image/png", next.clone())]);
        assert_eq!(pending(), None);
        assert_eq!(load(), None);
        assert_eq!(h.clipboard.reads(), ["image/png"]);
        assert_eq!(picture_without_text(&h.board).unwrap()(), Some(next));
    }

    #[test]
    fn two_copies_of_one_picture_in_a_row_paste_twice() {
        let h = Harness::new();
        let picture = vec![1, 2, 3];
        h.clipboard.copy_elsewhere(vec![("image/png", picture.clone())]);
        let first = picture_without_text(&h.board).unwrap();
        assert_eq!(first(), Some(picture.clone()));
        h.clipboard.copy_elsewhere(vec![("image/png", picture.clone())]);
        assert_eq!(first(), None);
        let second = picture_without_text(&h.board).unwrap();
        assert_eq!([second(), second()], [Some(picture.clone()), Some(picture)]);
    }

    #[test]
    fn picture_selection_stops_when_the_text_owner_changes() {
        let h = Harness::new();
        h.clipboard.copy_elsewhere(vec![("text/plain", vec![32]), ("image/png", vec![1])]);
        let clip = Arc::clone(&h.clipboard);
        h.clipboard.set_during_read(move || clip.copy_elsewhere(vec![("image/png", vec![2])]));
        assert!(picture_without_text(&h.board).is_none());
        assert_eq!(h.clipboard.reads(), ["text/plain"]);
    }

    #[test]
    fn picture_falls_back_only_within_one_copy() {
        let h = Harness::new();
        let (png_fmt, jpeg_fmt, webp_fmt) = ("image/png", "image/jpeg", "image/webp");
        let images = vec![(png_fmt, Vec::new()), (jpeg_fmt, vec![2]), (webp_fmt, vec![3])];
        h.clipboard.copy_elsewhere(images.clone());
        let load = picture_without_text(&h.board).unwrap();
        assert_eq!(load(), Some(vec![2]));
        h.clipboard.set_unavailable(Some(jpeg_fmt));
        assert_eq!(load(), Some(vec![3]));
        assert_eq!(h.clipboard.reads(), [png_fmt, jpeg_fmt, png_fmt, jpeg_fmt, webp_fmt]);
        let clip = Arc::clone(&h.clipboard);
        let copy = images.clone();
        h.clipboard.set_during_read(move || clip.copy_elsewhere(copy));
        assert_eq!(load(), None);
        assert_eq!(h.clipboard.reads(), [png_fmt, jpeg_fmt, png_fmt, jpeg_fmt, webp_fmt, png_fmt]);
        h.clipboard.copy_elsewhere(vec![(png_fmt, Vec::new()), (jpeg_fmt, vec![2])]);
        let failed = picture_without_text(&h.board).unwrap();
        assert_eq!(failed(), None);
    }

    #[test]
    fn files_from_a_file_manager() {
        let h = Harness::new();
        let formats = ["text/uri-list", "text/uri-list;charset=utf-8", "Text/URI-List; charset = \"UTF8\"", "text/uri-list;version=1"];
        for format in formats {
            h.clipboard.copy_elsewhere(vec![(
                format,
                b"# comment\r\nfile:///home/u/a%20b.txt\r\nfile://localhost/home/u/%D1%84/\r\nfile:/home/u/c%23d.txt\r\n".to_vec(),
            )]);
            assert_eq!(h.file_paths().as_deref(), Some(&["/home/u/a b.txt".to_owned(), "/home/u/ф".to_owned(), "/home/u/c#d.txt".to_owned()][..]));
            assert_eq!(h.board.read_string(FILE_URL).as_deref(), Some("file:///home/u/a%20b.txt"));
            assert_eq!(h.types(), [FILE_URL, FILE_NAMES]);
            assert_eq!(h.available_type(&[STRING, FILE_URL]).as_deref(), Some(FILE_URL));
        }
        assert_eq!(h.clipboard.reads(), formats);
        h.clipboard.copy_elsewhere(vec![("text/uri-list;charset=utf-16", b"file:///bad".to_vec())]);
        assert_eq!(h.file_paths(), None);
    }

    #[test]
    fn files_stay_with_the_original_clipboard_during_paste() {
        let h = Harness::new();
        let uri = "text/uri-list";
        h.clipboard.copy_elsewhere(vec![(uri, b"file:///home/u/first.txt\r\n".to_vec()), ("text/plain", b"first".to_vec())]);
        let clip = Arc::clone(&h.clipboard);
        h.clipboard.set_during_read(move || clip.copy_elsewhere(vec![(uri, b"file:///home/u/second.txt\r\n".to_vec())]));
        let (initial_types, initial_files) = h.board.item_contents();
        assert!(initial_types.is_empty() && initial_files.is_empty());
        assert_eq!(h.clipboard.reads(), [uri]);
        let (next_types, next_files) = h.board.item_contents();
        assert_eq!(next_files.iter().map(|f| f.display_path()).collect::<Vec<_>>(), ["/home/u/second.txt"]);
        assert_eq!(next_types, [FILE_URL, FILE_NAMES]);
    }

    #[test]
    fn choosing_a_type_stops_when_the_clipboard_changes() {
        let h = Harness::new();
        let uri = "text/uri-list";
        for fallback in [URL, STRING] {
            h.clipboard.copy_elsewhere(vec![(uri, b"file:///first".to_vec()), ("text/plain", b"first".to_vec())]);
            let count = h.clipboard.reads().len();
            let clip = Arc::clone(&h.clipboard);
            h.clipboard.set_during_read(move || clip.copy_elsewhere(vec![(uri, b"https://example.org/second".to_vec())]));
            assert_eq!(h.available_type(&[FILE_URL, fallback]), None);
            assert_eq!(h.clipboard.reads().len(), count + 1);
            assert_eq!(h.available_type(&[FILE_URL, URL]).as_deref(), Some(URL));
            assert_eq!(h.board.read_string(URL).as_deref(), Some("https://example.org/second"));
        }
    }

    #[test]
    fn link_fallback_stops_when_the_app_copies_during_the_read() {
        let h = Harness::new();
        let next = "https://example.org/second";
        for bytes in [false, true] {
            h.clipboard.copy_elsewhere(vec![("text/uri-list", b"https://example.org/first".to_vec())]);
            let board = Arc::clone(&h.board);
            h.clipboard.set_during_read(move || {
                board.declare_types(Vec::new());
                assert!(board.set_data(Some(next.as_bytes().to_vec()), URL));
            });
            if bytes {
                assert_eq!(h.board.read_data(URL), None);
            } else {
                assert_eq!(h.board.read_string(URL), None);
            }
            assert_eq!(h.board.read_string(URL).as_deref(), Some(next));
            h.settle();
        }
    }

    #[test]
    fn file_fallback_stops_when_another_copy_offers_the_same_formats() {
        let h = Harness::new();
        let (uri, gnome) = ("text/uri-list", "x-special/gnome-copied-files");
        h.clipboard.set_unavailable(Some(uri));
        h.clipboard.copy_elsewhere(vec![(uri, Vec::new()), (gnome, b"copy\nfile:///tmp/first".to_vec())]);
        let clip = Arc::clone(&h.clipboard);
        h.clipboard.set_during_read(move || {
            clip.copy_elsewhere(vec![(uri, Vec::new()), (gnome, b"copy\nfile:///tmp/second".to_vec())]);
        });
        let (types, files) = h.board.item_contents();
        assert!(types.is_empty() && files.is_empty());
        assert_eq!(h.clipboard.reads(), [uri]);
        assert_eq!(h.file_paths().as_deref(), Some(&["/tmp/second".to_owned()][..]));
        assert_eq!(h.clipboard.reads(), [uri, uri, gnome]);
    }

    #[test]
    fn list_keeps_file_paths_and_converts_the_web_host_once() {
        let h = Harness::new();
        h.clipboard.copy_elsewhere(vec![(
            "text/uri-list",
            "file:////tmp/.\nfile:///tmp/a%0Ab\nhttp://[::1%25%A0]/p\nhttp://a\u{a0}b.com/p".as_bytes().to_vec(),
        )]);
        assert_eq!(h.file_urls(), ["file:////tmp/.", "file:///tmp/a%0Ab"]);
        assert_eq!(h.board.read_string(URL).as_deref(), Some("http://a b.com/p"));
    }

    #[test]
    fn web_host_spaces_and_ipv6_zone_escapes() {
        for (uri, expected) in [
            ("http://[::1%C2%A0]/p", Some("http://[::1%25C2%25A0]/p")),
            ("http://[::1%20]/p", Some("http://[::1%2520]/p")),
            ("http://[::1%25%C2%A0]/p", Some("http://[::1%25%C2%A0]/p")),
            ("http://[::1%25e\u{a0}n]/p", Some("http://[::1%2525e%C2%A0n]/p")),
            ("http://[::1\u{a0}]/p", None),
            ("http://a%C2%A0b.com/p", Some("http://a%C2%A0b.com/p")),
            ("http://a\u{a0}b.com/p", Some("http://a b.com/p")),
            ("http://a\u{1680}b.com/p", None),
            ("http://a b.com/p", None),
        ] {
            assert_eq!(web_url(uri).as_deref(), expected, "{uri}");
        }
    }

    #[test]
    fn gnome_files_are_read_without_a_uri_list() {
        let h = Harness::new();
        h.clipboard.copy_elsewhere(vec![("x-special/gnome-copied-files", b"cut\nfile:///tmp/one\nfile:///tmp/two\0".to_vec())]);
        assert_eq!(h.file_paths().as_deref(), Some(&["/tmp/one".to_owned(), "/tmp/two".to_owned()][..]));
    }

    #[test]
    fn unusable_uri_list_falls_back_within_the_same_copy() {
        let h = Harness::new();
        let (uri, gnome) = ("text/uri-list", "x-special/gnome-copied-files");
        let mut bad = b"file:///tmp/".to_vec();
        bad.push(0xff);
        h.clipboard.copy_elsewhere(vec![(uri, bad), (gnome, b"copy\nfile:///tmp/a".to_vec())]);
        assert_eq!(h.file_paths().as_deref(), Some(&["/tmp/a".to_owned()][..]));
        assert_eq!(h.types(), [FILE_URL, FILE_NAMES]);
        assert_eq!(h.clipboard.reads(), [uri, gnome]);
        h.clipboard.copy_elsewhere(vec![(uri, Vec::new()), ("text/x-moz-url", encode_utf16_le("https://telegram.org/\nTitle"))]);
        assert_eq!(h.board.read_string(URL).as_deref(), Some("https://telegram.org/"));
    }

    #[test]
    fn bad_file_bytes_do_not_rename_or_hide_other_files() {
        let h = Harness::new();
        let mut data = b"file:///tmp/a".to_vec();
        data.push(0xff);
        data.extend_from_slice(b"\r\nfile:///tmp/a%2fb\nfile:///tmp/b%252Fc\n");
        h.clipboard.copy_elsewhere(vec![("text/uri-list", data)]);
        assert_eq!(h.file_paths().as_deref(), Some(&["/tmp/b%2Fc".to_owned()][..]));
    }

    #[test]
    fn unsafe_file_addresses_are_ignored() {
        let h = Harness::new();
        let list = [
            "file://server/share",
            "file:///a?b",
            "file:///a#b",
            "file:///a%00b",
            "file:relative",
            "file:localhost/a",
            "file:/bad%00",
            "javascript:alert(1)",
            "/etc/passwd",
            "http://",
        ]
        .join("\r\n");
        h.clipboard.copy_elsewhere(vec![("text/uri-list", list.into_bytes())]);
        assert_eq!(h.file_paths(), None);
        assert_eq!(h.board.read_string(FILE_URL), None);
        assert_eq!(h.board.read_string(URL), None);
        assert!(h.types().is_empty());
    }

    #[test]
    fn a_web_address_is_not_a_file() {
        let h = Harness::new();
        h.clipboard.copy_elsewhere(vec![
            ("text/uri-list", b"https://telegram.org/?a=1\r\n".to_vec()),
            ("Text/URI-List;charset=utf8", b"file:///other".to_vec()),
        ]);
        assert_eq!(h.file_paths(), None);
        assert_eq!(h.board.read_string(URL).as_deref(), Some("https://telegram.org/?a=1"));
        assert_eq!(h.types(), [URL]);
    }

    #[test]
    fn mozilla_links_skip_titles_and_keep_uri_list_priority() {
        let h = Harness::new();
        let (format, url) = ("text/x-moz-url", "https://telegram.org/?a=1");
        let bookmarks = format!("file:///tmp/a\r\nhttps://title.invalid/\r\n{url}\nЗаголовок");
        let bytes = encode_utf16_le(&bookmarks);
        h.clipboard.copy_elsewhere(vec![(format, bytes.clone())]);
        assert_eq!(h.types(), [URL]);
        h.assert_text(Some(url), &[URL]);
        assert_eq!(h.clipboard.reads(), [format]);
        h.clipboard.copy_elsewhere(vec![(format, bytes), ("text/uri-list", b"file:///tmp/report\r\n".to_vec())]);
        assert_eq!(h.file_paths().as_deref(), Some(&["/tmp/report".to_owned()][..]));
        assert_eq!(h.board.read_string(URL), None);
    }

    #[test]
    fn copied_web_link_reaches_mozilla_readers() {
        let h = Harness::new();
        let url = "https://telegram.org/";
        h.board.declare_types(vec![URL.to_owned()]);
        assert!(h.board.set_data(Some(url.as_bytes().to_vec()), URL));
        h.settle();
        assert_eq!(h.clipboard.text("text/uri-list").as_deref(), Some("https://telegram.org/\r\n"));
        assert_eq!(h.clipboard.raw("text/x-moz-url"), Some(encode_utf16_le("https://telegram.org/\n")));
    }

    #[test]
    fn copied_files_reach_both_file_manager_formats() {
        let h = Harness::new();
        let files = vec![
            FileEntry { path: "/tmp/a b".to_owned(), is_directory: false },
            FileEntry { path: "/tmp/c".to_owned(), is_directory: false },
        ];
        assert!(h.board.write_files_and_png(files, None));
        h.settle();
        assert_eq!(h.clipboard.text("text/uri-list").as_deref(), Some("file:///tmp/a%20b\r\nfile:///tmp/c\r\n"));
        assert_eq!(h.clipboard.text("x-special/gnome-copied-files").as_deref(), Some("copy\nfile:///tmp/a%20b\nfile:///tmp/c"));
        assert_eq!(h.file_paths().as_deref(), Some(&["/tmp/a b".to_owned(), "/tmp/c".to_owned()][..]));
        assert!(!h.board.write_files_and_png(Vec::new(), None));
    }

    #[test]
    fn copied_file_and_web_address_survive_an_ownership_change() {
        let h = Harness::new();
        let (file, url) = ("file:///tmp/report.pdf", "https://telegram.org/");
        let reader = Arc::new(Board::new(Arc::clone(&h.clipboard) as Arc<dyn Clipboard>, || {}));
        h.clipboard.observe(&reader);
        h.board.declare_types(vec![FILE_URL.to_owned(), URL.to_owned()]);
        assert!(h.board.set_data(Some(file.as_bytes().to_vec()), FILE_URL));
        assert!(h.board.set_data(Some(url.as_bytes().to_vec()), URL));
        h.settle();
        assert_eq!(h.clipboard.text("text/uri-list").as_deref(), Some("file:///tmp/report.pdf\r\nhttps://telegram.org/\r\n"));
        assert_eq!(h.clipboard.text("x-special/gnome-copied-files").as_deref(), Some("copy\nfile:///tmp/report.pdf"));
        h.clipboard.copy_elsewhere_map(h.clipboard.contents_snapshot());
        let (reader_types, reader_files) = reader.item_contents();
        assert_eq!(reader_files.iter().map(|f| f.display_path()).collect::<Vec<_>>(), ["/tmp/report.pdf"]);
        assert_eq!(reader.read_string(FILE_URL).as_deref(), Some(file));
        assert_eq!(reader.read_string(URL).as_deref(), Some(url));
        assert_eq!(reader_types, [FILE_URL, FILE_NAMES, URL]);
    }

    #[test]
    fn file_address_declared_as_both_url_types_is_offered_once() {
        let h = Harness::new();
        let file = "file:///tmp/report.pdf";
        h.board.declare_types(vec![FILE_URL.to_owned(), URL.to_owned()]);
        assert!(h.board.set_data(Some(file.as_bytes().to_vec()), FILE_URL));
        assert!(h.board.set_data(Some(file.as_bytes().to_vec()), URL));
        h.settle();
        assert_eq!(h.clipboard.text("text/uri-list").as_deref(), Some("file:///tmp/report.pdf\r\n"));
        assert_eq!(h.clipboard.text("x-special/gnome-copied-files").as_deref(), Some("copy\nfile:///tmp/report.pdf"));
    }

    #[test]
    fn an_image_is_offered_with_its_file() {
        let h = Harness::new();
        let file = FileEntry { path: "/tmp/photo.jpg".to_owned(), is_directory: false };
        assert!(h.board.write_files_and_png(vec![file], Some(b"png".to_vec())));
        h.settle();
        assert_eq!(h.clipboard.formats(), ["text/uri-list", "x-special/gnome-copied-files", "image/png"]);
        assert_eq!(h.clipboard.text("image/png").as_deref(), Some("png"));
        assert!(h.can_read_image());
        assert!(h.board.write_files_and_png(Vec::new(), Some(b"png".to_vec())));
        h.settle();
        assert_eq!(h.clipboard.formats(), ["image/png"]);
        assert_eq!(h.file_paths(), None);
        assert!(!h.board.write_files_and_png(Vec::new(), None));
    }

    #[test]
    fn a_copy_that_fails_keeps_the_previous_contents() {
        let h = Harness::new();
        assert!(h.copy_text("text"));
        h.settle();
        let before = h.board.change_count();
        let prepared = Some(b"png".to_vec());
        assert!(!h.board.write_files_and_png(Vec::new(), None));
        h.settle();
        assert_eq!(h.board.change_count(), before);
        assert_eq!(h.board.read_string(STRING).as_deref(), Some("text"));
        assert_eq!(h.clipboard.text("text/plain").as_deref(), Some("text"));
        assert_eq!([h.clipboard.offers_count(), h.clipboard.releases()], [1, 0]);
        assert!(h.board.write_files_and_png(Vec::new(), prepared));
        h.settle();
        assert_eq!(h.clipboard.text("image/png").as_deref(), Some("png"));
    }

    #[test]
    fn image_formats_from_other_apps() {
        let h = Harness::new();
        for (format, kind) in [
            ("image/png", "public.png"),
            ("image/jpeg", "public.jpeg"),
            ("image/webp", "org.webmproject.webp"),
            ("image/gif", "com.compuserve.gif"),
        ] {
            h.clipboard.copy_elsewhere(vec![(format, format.as_bytes().to_vec())]);
            assert!(h.can_read_image(), "{format}");
            assert_eq!(h.types(), [kind]);
            assert_eq!(h.board.read_data(kind).as_deref(), Some(format.as_bytes()));
        }
        h.clipboard.copy_elsewhere(vec![("text/plain", b"text".to_vec())]);
        assert!(!h.can_read_image());
    }

    #[test]
    fn image_copies_keep_their_type_and_bytes() {
        let h = Harness::new();
        let bytes = vec![0, 255, 0, 128];
        for (kind, formats) in [
            ("public.heif", &["image/heif"][..]),
            ("public.svg-image", &["image/svg+xml"][..]),
            ("com.microsoft.ico", &["image/x-icon", "image/vnd.microsoft.icon"][..]),
            ("com.adobe.photoshop-image", &["image/vnd.adobe.photoshop"][..]),
        ] {
            for &format in formats {
                h.clipboard.copy_elsewhere(vec![(format, bytes.clone())]);
                assert!(h.can_read_image(), "{format}");
                assert_eq!(h.available_type(&[PNG, kind]).as_deref(), Some(kind), "{format}");
                assert_eq!(h.types(), [kind], "{format}");
                assert_eq!(h.board.read_data(kind), Some(bytes.clone()), "{format}");
            }
            h.board.declare_types(vec![kind.to_owned()]);
            assert!(h.board.set_data(Some(bytes.clone()), kind));
            h.settle();
            assert_eq!(h.clipboard.formats(), formats);
            for &format in formats {
                assert_eq!(h.clipboard.raw(format), Some(bytes.clone()));
            }
        }
    }

    #[test]
    fn svg_and_heif_follow_requested_type_order() {
        let h = Harness::new();
        let (svg, heif) = ("public.svg-image", "public.heif");
        let (vector, picture) = (b"<svg/>".to_vec(), vec![0, 1, 0, 255]);
        h.clipboard.copy_elsewhere(vec![("image/svg+xml; charset=UTF-8", vector.clone()), ("image/heif", picture.clone())]);
        assert_eq!(h.available_type(&[svg, heif]).as_deref(), Some(svg));
        assert_eq!(h.available_type(&[heif, svg]).as_deref(), Some(heif));
        assert_eq!(h.board.read_data(svg), Some(vector));
        assert_eq!(h.board.read_data(heif), Some(picture));
    }

    #[test]
    fn declared_concealment_marks_the_first_offer_and_ends_with_the_copy() {
        let h = Harness::new();
        h.board.declare_types(vec![STRING.to_owned(), CONCEALED.to_owned()]);
        assert!(h.board.set_data(Some(b"private".to_vec()), STRING));
        h.settle();
        assert_eq!(h.clipboard.text("text/plain").as_deref(), Some("private"));
        assert_eq!(h.clipboard.text("x-kde-passwordManagerHint").as_deref(), Some("secret"));
        assert!(h.copy_text("ordinary"));
        h.settle();
        assert_eq!(h.clipboard.text("text/plain").as_deref(), Some("ordinary"));
        assert_eq!(h.clipboard.text("x-kde-passwordManagerHint"), None);
    }

    #[test]
    fn a_password_is_marked_without_being_repeated_in_the_mark() {
        let h = Harness::new();
        h.board.declare_types(vec![STRING.to_owned(), CONCEALED.to_owned()]);
        assert!(h.board.set_data(Some(b"hunter2".to_vec()), STRING));
        assert!(h.board.set_data(Some(b"hunter2".to_vec()), CONCEALED));
        h.settle();
        assert_eq!(h.clipboard.offers_count(), 1);
        assert_eq!(h.clipboard.text("x-kde-passwordManagerHint").as_deref(), Some("secret"));
        assert_eq!(h.clipboard.text("text/plain").as_deref(), Some("hunter2"));
    }

    #[test]
    fn private_types_survive_a_trip_through_the_clipboard() {
        let h = Harness::new();
        let kind = "Telegram Rich/Text;1";
        h.board.declare_types(Vec::new());
        assert!(h.board.set_data(Some(vec![0, 1, 2]), kind));
        h.settle();
        h.clipboard.copy_elsewhere_map(h.clipboard.contents_snapshot());
        assert_eq!(h.types(), [kind]);
        assert_eq!(h.board.read_data(kind), Some(vec![0, 1, 2]));
    }

    #[test]
    fn clearing_releases_the_clipboard() {
        let h = Harness::new();
        assert!(h.copy_text("text"));
        h.settle();
        h.board.declare_types(Vec::new());
        h.settle();
        assert_eq!(h.clipboard.releases(), 1);
        assert_eq!(h.board.read_string(STRING), None);
        assert!(h.types().is_empty());
    }

    #[test]
    fn changes_after_another_app_copies_are_refused() {
        let h = Harness::new();
        assert!(h.copy_text("ours"));
        h.settle();
        let before = h.board.change_count();
        h.clipboard.copy_elsewhere(vec![("text/plain", b"theirs".to_vec())]);
        assert!(h.board.change_count() > before);
        assert!(!h.board.set_data(Some(b"late".to_vec()), STRING));
        assert_eq!(h.board.add_types(vec![HTML.to_owned()]), 0);
        assert_eq!(h.board.read_string(STRING).as_deref(), Some("theirs"));
        h.settle();
        assert_eq!(h.clipboard.offers_count(), 1);
    }

    #[test]
    fn a_clear_that_has_not_run_does_not_erase_what_another_app_copied() {
        let h = Harness::new();
        assert!(h.copy_text("ours"));
        h.settle();
        h.board.declare_types(Vec::new());
        h.clipboard.copy_elsewhere(vec![("text/plain", b"theirs".to_vec())]);
        h.settle();
        assert_eq!(h.clipboard.releases(), 0);
        assert_eq!(h.board.read_string(STRING).as_deref(), Some("theirs"));
    }

    #[test]
    fn a_new_copy_wins_over_an_earlier_one_elsewhere() {
        let h = Harness::new();
        assert!(h.copy_text("ours"));
        h.clipboard.copy_elsewhere(vec![("text/plain", b"theirs".to_vec())]);
        h.settle();
        assert_eq!(h.board.read_string(STRING).as_deref(), Some("ours"));
        assert_eq!(h.clipboard.text("text/plain").as_deref(), Some("ours"));
    }

    #[test]
    fn a_refused_offer_shows_what_the_clipboard_still_holds() {
        let h = Harness::new();
        h.clipboard.copy_elsewhere(vec![("text/plain", b"theirs".to_vec())]);
        h.clipboard.set_refuses(true);
        assert!(h.copy_text("ours"));
        let before = h.board.change_count();
        h.settle();
        assert_eq!(h.board.read_string(STRING).as_deref(), Some("theirs"));
        assert!(h.board.change_count() > before);
    }

    #[test]
    fn data_is_dropped_when_the_clipboard_changes_during_the_read() {
        let h = Harness::new();
        h.clipboard.copy_elsewhere(vec![
            ("text/plain", b"old".to_vec()),
            ("text/uri-list", b"file:///old\r\n".to_vec()),
        ]);
        let _ = h.board.change_count();
        let clip = Arc::clone(&h.clipboard);
        h.clipboard.set_during_read(move || clip.copy_elsewhere(vec![("text/plain", b"new".to_vec())]));
        assert_eq!(h.board.read_string(STRING), None);
        assert_eq!(h.board.read_string(STRING).as_deref(), Some("new"));
        h.clipboard.copy_elsewhere(vec![("text/uri-list", b"file:///old\r\n".to_vec())]);
        let clip = Arc::clone(&h.clipboard);
        h.clipboard.set_during_read(move || clip.copy_elsewhere(vec![("text/plain", b"new".to_vec())]));
        assert_eq!(h.file_paths(), None);
    }

    #[test]
    fn the_observer_is_removed_with_the_pasteboard() {
        let clipboard = Arc::new(FakeClipboard::default());
        let id = Arc::new(Mutex::new(0usize));
        let drop_clip = Arc::clone(&clipboard);
        let drop_id = Arc::clone(&id);
        let board = Arc::new(Board::with_cleanup(
            Arc::clone(&clipboard) as Arc<dyn Clipboard>,
            || {},
            move || drop_clip.remove_observer(*locked(&drop_id)),
        ));
        *locked(&id) = clipboard.observe(&board);
        assert_eq!(clipboard.observer_count(), 1);
        drop(board);
        assert_eq!(clipboard.observer_count(), 0);
    }

    #[test]
    fn oversized_links_are_refused_and_packing_round_trips_newlines() {
        let h = Harness::new();
        let oversized = vec![b'a'; LINK_LIMIT + 1];
        h.clipboard.copy_elsewhere(vec![("text/uri-list", oversized)]);
        assert_eq!(h.file_paths(), None);

        let strings = vec!["public.utf8-plain-text".to_owned(), "Telegram\nRich".to_owned()];
        let mut packed_strings = Vec::new();
        for s in &strings {
            packed_strings.extend_from_slice(&(s.len() as u32).to_le_bytes());
            packed_strings.extend_from_slice(s.as_bytes());
        }
        assert_eq!(unpack_strings(&packed_strings), strings);

        let files = vec![
            FileEntry { path: "/tmp/a\nb".to_owned(), is_directory: false },
            FileEntry { path: "/tmp/dir/".to_owned(), is_directory: true },
        ];
        let mut packed_files = Vec::new();
        for f in &files {
            packed_files.push(u8::from(f.is_directory));
            packed_files.extend_from_slice(&(f.path.len() as u32).to_le_bytes());
            packed_files.extend_from_slice(f.path.as_bytes());
        }
        assert_eq!(unpack_files(&packed_files), files);

        let items = pack_items(&strings, &files);
        assert!(!items.is_empty());
    }
}
