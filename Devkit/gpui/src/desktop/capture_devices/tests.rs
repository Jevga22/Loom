use super::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

const RENDER: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render";
const CAPTURE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Capture";
const A: &str = "{aaaaaaaa-1111-1111-1111-111111111111}";
const B: &str = "{bbbbbbbb-2222-2222-2222-222222222222}";
const C: &str = "{cccccccc-3333-3333-3333-333333333333}";

#[derive(Default)]
struct Fake {
    keys: HashMap<String, Vec<String>>,
    values: HashMap<(String, String), Value>,
    calls: [Option<String>; 2],
    present: HashMap<String, Vec<String>>,
    waves: [Option<String>; 2],
    reads: Cell<usize>,
    watched: RefCell<String>,
}

impl Source for Fake {
    fn keys(&self, path: &str) -> Vec<String> {
        if path.eq_ignore_ascii_case(&self.watched.borrow()) {
            self.reads.set(self.reads.get() + 1);
        }
        self.keys.get(&path.to_lowercase()).cloned().unwrap_or_default()
    }

    fn value(&self, path: &str, name: &str) -> Option<Value> {
        self.values.get(&(path.to_lowercase(), name.to_lowercase())).cloned()
    }

    fn interfaces(&self, class: &str) -> Vec<String> {
        self.present.get(class).cloned().unwrap_or_default()
    }

    fn call_endpoint(&self, capture: bool) -> Option<String> {
        self.calls[usize::from(capture)].clone()
    }

    fn wave_name(&self, capture: bool) -> Option<String> {
        self.waves[usize::from(capture)].clone()
    }
}

impl Fake {
    fn set(&mut self, path: &str, name: &str, value: impl Into<Value>) {
        self.values.insert((path.to_lowercase(), name.to_lowercase()), value.into());
    }

    fn add(&mut self, parent: &str, child: &str) -> String {
        let keys = self.keys.entry(parent.to_lowercase()).or_default();
        if !keys.iter().any(|key| key == child) {
            keys.push(child.to_owned());
        }
        format!(r"{parent}\{child}")
    }

    fn remove(&mut self, parent: &str, child: &str) {
        self.keys.entry(parent.to_lowercase()).or_default().retain(|key| key != child);
    }

    fn endpoint(&mut self, root: &str, guid: &str, state: u32, values: &[(&str, &str)]) -> String {
        let path = self.add(root, guid);
        self.set(&path, "DeviceState", state);
        for (name, text) in values {
            self.set(&format!(r"{path}\Properties"), name, *text);
        }
        path
    }

    fn named(&mut self, root: &str, guid: &str, name: &str) -> String {
        self.endpoint(root, guid, 1, &[(FRIENDLY_NAME, name)])
    }

    fn part(&mut self, root: &str, guid: &str, description: &str, adapter: &str) -> String {
        self.endpoint(root, guid, 1, &[(DESCRIPTION, description), (ADAPTER, adapter)])
    }

    fn camera(&mut self, class: usize, key: &str, instance: &str, is_present: bool) -> String {
        let path = self.add(CAMERA_CLASSES[class], key);
        self.set(&path, "DeviceInstance", instance);
        self.add(&path, "#GLOBAL");
        if is_present {
            let interfaces = self.present.entry(CAMERA_CLASSES[class].to_owned()).or_default();
            interfaces.push(format!(r"{KERNEL}{}\GLOBAL", &key[CLASS.len()..]));
        }
        path
    }

    fn direct_show(&mut self, instance: &str, name: &str, device: Option<&str>) {
        let path = self.add(DIRECT_SHOW, instance);
        self.set(&path, "FriendlyName", name);
        if let Some(device) = device {
            self.set(&path, "DevicePath", device);
        }
    }

    fn lines(&self, kind: &str) -> Vec<(String, String, bool)> {
        listed(self)
            .lines()
            .map(|line| line.split('\t').map(str::to_owned).collect::<Vec<_>>())
            .filter(|fields| fields[0] == kind)
            .map(|fields| (fields[1].clone(), fields[2].clone(), fields[3] == "default"))
            .collect()
    }

    fn ids(&self, kind: &str) -> Vec<String> {
        self.lines(kind).into_iter().map(|line| line.0).collect()
    }

    fn names(&self, kind: &str) -> Vec<String> {
        self.lines(kind).into_iter().map(|line| line.1).collect()
    }

    fn default_of(&self, kind: &str) -> String {
        let marked: Vec<_> = self.lines(kind).into_iter().filter(|line| line.2).map(|line| line.0).collect();
        assert!(marked.len() <= 1);
        marked.into_iter().next().unwrap_or_default()
    }
}

fn render(guid: &str) -> String {
    format!("{{0.0.0.00000000}}.{guid}")
}

fn capture(guid: &str) -> String {
    format!("{{0.0.1.00000000}}.{guid}")
}

fn system_time(words: [u16; 8]) -> Vec<u8> {
    words.into_iter().flat_map(u16::to_le_bytes).collect()
}

#[test]
fn only_active_endpoints_are_listed_with_their_friendly_names() {
    let mut fake = Fake::default();
    fake.part(RENDER, "{4D35F08F-644E-416C-85A7-1CCD4BCDF657}", "Main 1/2", "Minifuse 2");
    fake.named(RENDER, "{68B4F71D-BD0A-443C-9650-A172C77E63FF}", "Studio Monitor (HDMI)");
    for (index, state) in [2u32, 4, 8, 0x1000_0001, 0x1000_0004, 0x2000_0004, 0].into_iter().enumerate() {
        let guid = format!("{{{index:08}-0000-0000-0000-000000000000}}");
        fake.endpoint(RENDER, &guid, state, &[(FRIENDLY_NAME, "Gone")]);
    }
    fake.named(RENDER, "not-a-guid", "Bad");
    fake.part(CAPTURE, "{54F52A99-AB9E-4309-890C-F85D5CE86454}", "Microphone", "HyperX SoloCast");
    fake.part(CAPTURE, "{E50C12A0-7778-4403-A7E7-13687A1D2A29}", "Input 1/2", "Minifuse 2");
    fake.part(CAPTURE, A, "@oem.inf,%name%;Straße", "STRASSE");
    fake.endpoint(CAPTURE, B, 1, &[(DESCRIPTION, "Line")]);
    fake.endpoint(CAPTURE, C, 1, &[(ADAPTER, "Card")]);
    let text = listed(&fake);
    assert_eq!(
        text.lines().filter(|line| line.starts_with("output")).collect::<Vec<_>>(),
        [
            "output\t{0.0.0.00000000}.{4d35f08f-644e-416c-85a7-1ccd4bcdf657}\tMain 1/2 (Minifuse 2)\tdefault\t1854263427",
            "output\t{0.0.0.00000000}.{68b4f71d-bd0a-443c-9650-a172c77e63ff}\tStudio Monitor (HDMI)\t\t1812475706",
        ]
    );
    assert_eq!(fake.names("microphone"), ["Card", "Input 1/2 (Minifuse 2)", "Line", "Microphone (HyperX SoloCast)", "Straße"]);
}

#[test]
fn without_the_communications_device_the_wave_name_then_the_role_then_the_level_chooses() {
    let mut fake = Fake::default();
    let first = fake.part(RENDER, A, "Alpha Output", "Card A");
    let second = fake.part(RENDER, B, "Long Named Speakers", "Ultra High Definition Audio Device");
    let third = fake.part(RENDER, C, "Zeta Output", "Card Z");
    for (path, level) in [(&first, 10u32), (&second, 40), (&third, 50)] {
        fake.set(path, "Level:0", level);
    }
    assert_eq!(fake.default_of("output"), render(C));
    fake.set(&first, "Role:0", system_time([2025, 1, 0, 1, 10, 0, 0, 0]).as_slice());
    fake.set(&second, "Role:0", system_time([2026, 5, 0, 12, 12, 30, 0, 0]).as_slice());
    assert_eq!(fake.default_of("output"), render(B));
    fake.waves[0] = Some("Zeta Output (Card Z)".into());
    assert_eq!(fake.default_of("output"), render(C));
    fake.waves[0] = Some("Long Named Speakers (Ultra High".into());
    assert_eq!(fake.default_of("output"), render(B));
    fake.waves[0] = Some("Alpha Output (Card".into());
    assert_eq!(fake.default_of("output"), render(B));
    for (guid, level) in [(A, 5u32), (B, 20)] {
        let path = fake.named(CAPTURE, guid, guid);
        fake.set(&path, "Level:0", level);
    }
    assert_eq!(fake.default_of("microphone"), capture(B));
    fake.waves[1] = Some(A.into());
    assert_eq!(fake.default_of("microphone"), capture(A));
}

#[test]
fn the_communications_device_wins_over_name_and_role() {
    let mut fake = Fake::default();
    for (root, levels) in [(RENDER, [1u32, 5]), (CAPTURE, [5, 1])] {
        for (guid, level) in [A, B].into_iter().zip(levels) {
            let path = fake.named(root, guid, "USB headset");
            fake.set(&path, "Level:0", level);
        }
    }
    fake.waves = [Some("USB headset".into()), Some("USB headset".into())];
    fake.calls = [Some(render(A)), Some(capture(B).to_uppercase())];
    assert_eq!((fake.default_of("microphone"), fake.default_of("output")), (capture(B), render(A)));
    fake.remove(CAPTURE, B);
    assert_eq!(fake.default_of("microphone"), capture(A));
}

#[test]
fn a_missing_communications_device_falls_back_to_the_first_active_one() {
    let mut fake = Fake::default();
    assert_eq!(fake.default_of("output"), "");
    fake.named(RENDER, A, "First");
    fake.named(RENDER, B, "Second");
    fake.endpoint(RENDER, C, 2, &[(FRIENDLY_NAME, "Disabled")]);
    assert_eq!(fake.default_of("output"), render(A));
    fake.waves[0] = Some("Second".into());
    assert_eq!(fake.default_of("output"), render(B));
    for id in [String::new(), "invalid".into(), capture(B), render(C)] {
        fake.calls[0] = Some(id);
        assert_eq!(fake.default_of("output"), render(A));
    }
}

#[test]
fn a_list_and_its_default_come_from_one_reading_of_the_endpoints() {
    let mut fake = Fake::default();
    fake.named(RENDER, A, "Headset");
    fake.watched = RefCell::new(RENDER.into());
    assert_eq!(fake.default_of("output"), render(A));
    assert_eq!(fake.reads.get(), 1);
}

#[test]
fn the_text_is_the_same_until_a_device_or_a_default_changes() {
    let mut fake = Fake::default();
    fake.part(RENDER, A, "Main 1/2", "Minifuse 2");
    let first = listed(&fake);
    assert_eq!(listed(&fake), first);
    fake.part(RENDER, B, "Monitor", "HDMI");
    let added = listed(&fake);
    assert_ne!(added, first);
    fake.waves[0] = Some("Monitor (HDMI)".into());
    let waved = listed(&fake);
    assert_ne!(waved, added);
    fake.calls[0] = Some(render(A));
    assert_ne!(listed(&fake), waved);
    fake.remove(RENDER, B);
    assert_eq!(listed(&fake), first);
}

#[test]
fn cameras_are_listed_once_with_the_virtual_ones() {
    let mut fake = Fake::default();
    let key = r"##?#USB#VID_046D&PID_082D&MI_00#7&123456&0&0000#{e5323777-f976-4f5b-9b55-b94699c46e44}";
    let video = r"##?#USB#VID_046D&PID_082D&MI_00#7&123456&0&0000#{6994ad05-93ef-11d0-a3cc-00a0c9223196}";
    let instance = r"USB\VID_046D&PID_082D&MI_00\7&123456&0&0000";
    fake.camera(0, key, instance, true);
    fake.set(&format!(r"{ENUM}\{instance}"), "DeviceDesc", "@usbvideo.inf,%usbvideo.devicedesc%;HD Pro Webcam C920");
    fake.camera(1, video, instance, true);
    let unplugged = r"##?#USB#VID_046D&PID_0892&MI_00#7&999999&0&0000#{e5323777-f976-4f5b-9b55-b94699c46e44}";
    fake.camera(0, unplugged, r"USB\VID_046D&PID_0892&MI_00\7&999999&0&0000", false);
    fake.direct_show("{A3FCE0F5-3493-419F-958A-ABA1250EC20B}", "OBS Virtual Camera", None);
    fake.direct_show(
        "{7BBFF097-B3FB-4B26-B685-7A998DE7CEAC}",
        "HD Pro Webcam C920",
        Some(r"\\?\usb#vid_046d&pid_082d&mi_00#7&123456&0&0000#{65e8773d-8f56-11d0-a3b9-00a0c9223196}\global"),
    );
    fake.direct_show(
        "{00000000-0000-0000-0000-000000000001}",
        "Old Disconnected Camera",
        Some(r"\\?\usb#vid_046d&pid_0892&mi_00#7&999999&0&0000#{65e8773d-8f56-11d0-a3b9-00a0c9223196}\global"),
    );
    assert_eq!(fake.names("camera"), ["HD Pro Webcam C920", "OBS Virtual Camera"]);
    assert_eq!(fake.ids("camera"), [r"\\?\usb#vid_046d&pid_082d&mi_00#7&123456&0&0000", "{a3fce0f5-3493-419f-958a-aba1250ec20b}"]);
}

#[test]
fn a_camera_is_listed_when_windows_reports_its_interface_whatever_the_registry_marks() {
    let mut fake = Fake::default();
    let key = "##?#USB#ONE#{e5323777}";
    let path = fake.camera(0, key, r"USB\ONE", false);
    fake.set(&format!(r"{path}\#GLOBAL\Control"), "Linked", 1u32);
    fake.set(&format!(r"{path}\#GLOBAL\Device Parameters"), "FriendlyName", "Camera");
    assert_eq!(listed(&fake), "");
    fake.present.insert(CAMERA_CLASSES[0].to_owned(), vec![r"\\?\usb#one#{e5323777}0\global".into()]);
    assert_eq!(listed(&fake), "");
    fake.present.insert(CAMERA_CLASSES[0].to_owned(), vec![r"\\?\usb#one#{e5323777}\global".into()]);
    assert_eq!(fake.names("camera"), ["Camera"]);
    assert_eq!(camera_link(&fake, r"\\?\usb#one").as_deref(), Some(r"\\?\usb#one#{e5323777}\global"));
}

#[test]
fn the_name_of_a_camera_comes_from_the_nearest_place_that_has_one() {
    let mut fake = Fake::default();
    let instance = r"USB\ONE";
    let path = fake.camera(0, "##?#USB#ONE", instance, true);
    let enumerated = format!(r"{ENUM}\{instance}");
    let reference = format!(r"{path}\#GLOBAL");
    assert_eq!(fake.names("camera"), [instance]);
    for (place, name) in [
        (enumerated.clone(), "DeviceDesc"),
        (enumerated, "FriendlyName"),
        (path, "FriendlyName"),
        (format!(r"{reference}\Device Parameters"), "FriendlyName"),
        (reference, "FriendlyName"),
    ] {
        let text = format!("{name} of {place}");
        fake.set(&place, name, text.as_str());
        assert_eq!(fake.names("camera"), [text]);
    }
}

#[test]
fn without_devices_the_text_is_empty() {
    assert_eq!(listed(&Fake::default()), "");
    assert_eq!(camera_link(&Fake::default(), ""), None);
}

#[test]
fn devices_with_the_same_name_stay_separate_in_the_order_of_their_ids() {
    let mut fake = Fake::default();
    fake.named(RENDER, C, "speakers");
    fake.named(RENDER, B, "Speakers");
    fake.named(RENDER, A, "Speakers");
    fake.named(RENDER, &A.to_uppercase(), "Speakers");
    assert_eq!(fake.ids("output"), [render(A), render(B), render(C)]);
}

#[test]
fn names_are_ordered_without_their_case() {
    let mut fake = Fake::default();
    for (guid, name) in [(A, "zeta"), (B, "Beta"), (C, "alpha")] {
        fake.named(RENDER, guid, name);
    }
    assert_eq!(fake.names("output"), ["alpha", "Beta", "zeta"]);
}

#[test]
fn a_camera_is_listed_once_by_its_stored_id() {
    let mut fake = Fake::default();
    let port = r"\\?\usb#vid_046d&pid_082d&mi_00#6&1a2b3c&0&0000";
    fake.direct_show("{1}", "HD Webcam", Some("Software#{first}"));
    fake.direct_show("{2}", "HD Webcam", Some("SOFTWARE#{second}"));
    fake.camera(0, &format!("##?#{}#{{e5323777}}", &port[4..]), "USB\\ONE", true);
    fake.camera(1, &format!("##?#{}#{{6994ad05}}", &port[4..].to_uppercase()), "USB\\TWO", true);
    assert_eq!(fake.ids("camera"), [port, "software"]);
}

#[test]
fn a_stored_id_finds_the_link_of_its_camera() {
    let mut fake = Fake::default();
    fake.direct_show("{1}", "Camera", Some("Camera-Link#{first}"));
    assert_eq!(camera_link(&fake, "camera-link").as_deref(), Some("Camera-Link#{first}"));
    fake.direct_show("{1}", "Camera", Some("CAMERA-Link#{replugged}"));
    fake.direct_show("{2}", "Camera", Some("Camera-Link#{second}"));
    assert_eq!(camera_link(&fake, "camera-link").as_deref(), Some("CAMERA-Link#{replugged}"));
    fake.camera(0, "##?#USB#VID#{e5323777}", r"USB\VID", true);
    assert_eq!(camera_link(&fake, r"\\?\usb#vid").as_deref(), Some(r"\\?\USB#VID#{e5323777}\GLOBAL"));
}

#[test]
fn an_unknown_id_finds_no_link() {
    let mut fake = Fake::default();
    fake.direct_show("{1}", "Camera", Some("Camera-Link#{first}"));
    for id in ["other-link", "", "camera-link#{first}", "Camera-Link"] {
        assert_eq!(camera_link(&fake, id), None, "{id}");
    }
}

#[test]
fn a_tab_or_line_end_in_a_name_becomes_a_space() {
    let mut fake = Fake::default();
    fake.named(RENDER, A, "\tUSB\theadset\r\nleft\n");
    fake.part(CAPTURE, A, "Line\u{7f}In", "\n");
    fake.direct_show("{1}", "Virtual\nCamera", Some("path\twith\ttabs"));
    assert_eq!(
        listed(&fake),
        format!(
            "camera\tpath with tabs\tVirtual Camera\t\t\nmicrophone\t{}\tLine In\tdefault\t\noutput\t{}\tUSB headset  left\tdefault\t{}\n",
            capture(A),
            render(A),
            number(&render(A))
        )
    );
}

#[test]
fn broken_names_keys_and_times_are_refused() {
    let mut fake = Fake::default();
    fake.named(RENDER, "invalid", "Bad");
    fake.named(RENDER, "{aaaaaaaa-1111-1111-1111-11111111111g}", "Bad");
    fake.direct_show(r"a\b", "Bad", None);
    fake.direct_show("{1}", "  ", None);
    fake.direct_show("{2}", "Bad", Some(r"\\?\gone#{x}"));
    assert_eq!(listed(&fake), "");
    fake.named(RENDER, A, " ");
    assert_eq!(fake.names("output"), [A]);
    fake.set(&format!(r"{RENDER}\{A}"), "DeviceState", "1");
    assert_eq!(listed(&fake), "");
    assert_eq!(description(Some("@usbvideo.inf,%desc%;USB Camera".into())).as_deref(), Some("USB Camera"));
    assert_eq!(description(Some("@usbvideo.inf; ".into())).as_deref(), Some("@usbvideo.inf;"));
    assert_eq!(role_time(&system_time([2026, 13, 0, 1, 0, 0, 0, 0])), 0);
    assert_eq!(role_time(&system_time([2026, 5, 0, 12, 24, 0, 0, 0])), 0);
    assert!(role_time(&system_time([2026, 5, 0, 12, 12, 30, 0, 0])) > 0);
    assert_eq!(role_time(&7u64.to_le_bytes()), 7);
    assert_eq!(role_time(&[1; 15]), 0);
}

fn device_format(tag: u32, rate: u32) -> Vec<u8> {
    [tag, 1, 0x0002_fffe, rate, 0, 0].into_iter().flat_map(u32::to_le_bytes).collect()
}

fn set_format(fake: &mut Fake, guid: &str, format: &[u8]) {
    fake.set(&format!(r"{RENDER}\{guid}\Properties"), FORMAT, format);
}

#[test]
fn only_a_device_format_of_an_output_gives_a_rate() {
    let mut fake = Fake::default();
    let output = render(A);
    assert_eq!(sample_rate(&fake, &output), None);
    set_format(&mut fake, A, &device_format(0x41, 48_000));
    assert_eq!(sample_rate(&fake, &output.to_uppercase()), Some(48_000));
    for id in [capture(A), A.into(), render("invalid"), String::new()] {
        assert_eq!(sample_rate(&fake, &id), None, "{id}");
    }
    for format in [device_format(0, 48_000), device_format(0x41, 100), device_format(0x41, 768_001), device_format(0x41, 48_000)[..15].to_vec()] {
        set_format(&mut fake, A, &format);
        assert_eq!(sample_rate(&fake, &output), None);
    }
}

fn watched(id: &str) -> String {
    let number = number(id);
    format!("{}\t{}", number >> 8, number & 255)
}

#[test]
fn a_rate_of_a_watched_output_that_changes_is_told_once() {
    let mut fake = Fake::default();
    fake.named(RENDER, A, "Watched");
    fake.named(RENDER, B, "Other");
    set_format(&mut fake, A, &device_format(0x41, 44_100));
    set_format(&mut fake, B, &device_format(0x41, 48_000));
    let (watched, output) = (watched(&render(A)), render(A));
    let (first, changed) = rates(&fake, &watched, "");
    assert_eq!((first.as_str(), changed), (format!("{output}\t44100\n").as_str(), false));
    set_format(&mut fake, B, &device_format(0x41, 96_000));
    assert_eq!(rates(&fake, &watched, &first), (first.clone(), false));
    set_format(&mut fake, A, &device_format(0x41, 48_000));
    let (second, changed) = rates(&fake, &watched, &first);
    assert_eq!((second.as_str(), changed), (format!("{output}\t48000\n").as_str(), true));
    assert_eq!(rates(&fake, &watched, &second), (second.clone(), false));
    set_format(&mut fake, A, &[]);
    assert_eq!(rates(&fake, &watched, &second), (second.clone(), false));
    for outputs in ["", "0\t0", "x", "4294967295\t1"] {
        assert_eq!(rates(&fake, outputs, &second), (String::new(), false));
    }
}

#[test]
fn the_real_system_can_be_read() {
    let length = loom_capture_devices();
    let mut buffer = vec![0; length];
    assert_eq!(answer::loom_file_picture_read((&mut buffer[..]).into()), length > 0);
    let text = String::from_utf8(buffer).unwrap();
    println!("{text}");
    let mut ids = HashSet::new();
    for line in text.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), 5, "{line}");
        assert!(ids.insert((fields[0], fields[1])) && !fields[1].is_empty() && !fields[2].is_empty(), "{line}");
    }
    for kind in ["microphone", "output"] {
        let marked = text.lines().filter(|line| line.starts_with(kind) && line.split('\t').nth(3) == Some("default")).count();
        assert_eq!(marked, usize::from(text.lines().any(|line| line.starts_with(kind))));
    }
}
