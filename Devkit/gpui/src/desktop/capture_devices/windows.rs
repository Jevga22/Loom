use super::answer;
use loom_win32_shell::devices::{communications_endpoint, contains_ignoring_case, name_order, present_interfaces, wave_name};
use safer_ffi::prelude::*;
use std::collections::HashSet;
use windows_registry::{LOCAL_MACHINE, Type, Value};

const AUDIO: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio";
const CAMERA_CLASSES: [&str; 2] = [
    r"SYSTEM\CurrentControlSet\Control\DeviceClasses\{e5323777-f976-4f5b-9b55-b94699c46e44}",
    r"SYSTEM\CurrentControlSet\Control\DeviceClasses\{6994ad05-93ef-11d0-a3cc-00a0c9223196}",
];
const ENUM: &str = r"SYSTEM\CurrentControlSet\Enum";
const DIRECT_SHOW: &str = r"SOFTWARE\Classes\CLSID\{860BB310-5D01-11d0-BD3B-00A0C911CE86}\Instance";
const FRIENDLY_NAME: &str = "{a45c254e-df1c-4efd-8020-67d146a850e0},14";
const DESCRIPTION: &str = "{a45c254e-df1c-4efd-8020-67d146a850e0},2";
const ADAPTER: &str = "{b3f8fa53-0004-438e-9003-51a46e139bfc},6";
const FORMAT: &str = "{f19f064d-082c-4e27-bc73-6882a1bb8e4c},0";
const KERNEL: &str = r"\\?\";
const CLASS: &str = "##?#";

trait Source {
    fn keys(&self, path: &str) -> Vec<String>;
    fn value(&self, path: &str, name: &str) -> Option<Value>;
    fn interfaces(&self, class: &str) -> Vec<String>;
    fn call_endpoint(&self, capture: bool) -> Option<String>;
    fn wave_name(&self, capture: bool) -> Option<String>;

    fn text(&self, path: &str, name: &str) -> Option<String> {
        let value = self.value(path, name).filter(|value| matches!(value.ty(), Type::String | Type::ExpandString) && value.len() >= 2)?;
        let units: Vec<u16> = value.as_wide().iter().copied().take_while(|unit| *unit != 0).collect();
        Some(String::from_utf16_lossy(&units))
    }

    fn number(&self, path: &str, name: &str) -> u32 {
        let value = self.value(path, name).filter(|value| value.ty() == Type::U32);
        value.and_then(|value| value.first_chunk().copied()).map_or(0, u32::from_le_bytes)
    }

    fn time(&self, path: &str, name: &str) -> u64 {
        self.value(path, name).filter(|value| value.ty() == Type::Bytes).map_or(0, |value| role_time(&value))
    }
}

struct Registry;

impl Source for Registry {
    fn keys(&self, path: &str) -> Vec<String> {
        open(path).and_then(|key| key.keys().ok().map(Iterator::collect)).unwrap_or_default()
    }

    fn value(&self, path: &str, name: &str) -> Option<Value> {
        open(path)?.get_value(name).ok().filter(|value| value.len() <= 65_536)
    }

    fn interfaces(&self, class: &str) -> Vec<String> {
        class.rsplit('\\').next().map(present_interfaces).unwrap_or_default()
    }

    fn call_endpoint(&self, capture: bool) -> Option<String> {
        communications_endpoint(capture)
    }

    fn wave_name(&self, capture: bool) -> Option<String> {
        wave_name(capture)
    }
}

fn open(path: &str) -> Option<windows_registry::Key> {
    const QUERY_ENUMERATE_64_BIT: u32 = 0x0001 | 0x0008 | 0x0100;
    LOCAL_MACHINE.options().access(QUERY_ENUMERATE_64_BIT).open(path).ok()
}

fn sorted_keys(source: &impl Source, path: &str) -> Vec<String> {
    let mut keys = source.keys(path);
    keys.sort();
    keys
}

fn plain(text: &str) -> String {
    text.replace(|letter: char| letter.is_ascii_control(), " ")
}

fn trim(text: &str) -> &str {
    text.trim_matches(|letter: char| letter.is_whitespace() || letter == '\u{200b}')
}

fn clean(raw: Option<String>) -> Option<String> {
    let text = plain(&raw?);
    let text = trim(&text);
    (!text.is_empty()).then(|| text.to_owned())
}

fn description(raw: Option<String>) -> Option<String> {
    let text = clean(raw)?;
    let resource = text.starts_with('@').then(|| text.rsplit_once(';')).flatten();
    Some(resource.and_then(|(_, name)| clean(Some(name.to_owned()))).unwrap_or(text))
}

fn guid(raw: &str) -> Option<String> {
    let text = trim(raw);
    let groups = text.strip_prefix('{')?.strip_suffix('}')?.split('-');
    let is_guid = groups.clone().map(str::len).eq([8, 4, 4, 4, 12]) && groups.flat_map(str::chars).all(|letter| letter.is_ascii_hexdigit());
    is_guid.then(|| text.to_lowercase())
}

fn role_time(data: &[u8]) -> u64 {
    if let Ok(bytes) = data.try_into() {
        return u64::from_le_bytes(bytes);
    }
    let (words, rest) = data.as_chunks::<2>();
    let (8, true) = (words.len(), rest.is_empty()) else { return 0 };
    let [year, month, _, day, hour, minute, second, millisecond] = std::array::from_fn(|index| u64::from(u16::from_le_bytes(words[index])));
    let valid = (1601..=9999).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day);
    if !valid || hour >= 24 || minute >= 60 || second >= 60 || millisecond >= 1000 {
        return 0;
    }
    ((year * 13 + month) * 32 + day) * 100_000_000 + ((hour * 60 + minute) * 60 + second) * 1000 + millisecond
}

struct Endpoint {
    id: String,
    name: String,
    rank: ([u64; 3], [u32; 3]),
}

fn audio_name(source: &impl Source, properties: &str) -> Option<String> {
    if let Some(name) = clean(source.text(properties, FRIENDLY_NAME)) {
        return Some(name);
    }
    match (description(source.text(properties, DESCRIPTION)), clean(source.text(properties, ADAPTER))) {
        (Some(name), Some(adapter)) if !contains_ignoring_case(&name, &adapter) => Some(format!("{name} ({adapter})")),
        (name, adapter) => name.or(adapter),
    }
}

fn endpoints(source: &impl Source, capture: bool) -> Vec<Endpoint> {
    let (folder, flow) = if capture { ("Capture", 1) } else { ("Render", 0) };
    let root = format!(r"{AUDIO}\{folder}");
    let mut seen = HashSet::new();
    let mut endpoints: Vec<_> = sorted_keys(source, &root)
        .iter()
        .filter_map(|key| {
            let guid = guid(key)?;
            let path = format!(r"{root}\{key}");
            let id = format!("{{0.0.{flow}.00000000}}.{guid}");
            if source.number(&path, "DeviceState") != 1 || !seen.insert(id.clone()) {
                return None;
            }
            let name = audio_name(source, &format!(r"{path}\Properties")).unwrap_or(guid);
            let rank = (
                std::array::from_fn(|role| source.time(&path, &format!("Role:{role}"))),
                std::array::from_fn(|role| source.number(&path, &format!("Level:{role}"))),
            );
            Some(Endpoint { id, name, rank })
        })
        .collect();
    endpoints.sort_by(|left, right| name_order(&left.name, &right.name).then_with(|| left.id.cmp(&right.id)));
    endpoints
}

fn chosen(source: &impl Source, capture: bool, endpoints: &[Endpoint]) -> usize {
    if endpoints.is_empty() {
        return 0;
    }
    if let Some(id) = source.call_endpoint(capture) {
        return endpoints.iter().position(|endpoint| id.is_ascii() && endpoint.id.eq_ignore_ascii_case(&id)).unwrap_or(0);
    }
    let best = |eligible: &dyn Fn(&Endpoint) -> bool| {
        let eligible = endpoints.iter().enumerate().filter(|(_, endpoint)| eligible(endpoint));
        eligible.max_by(|(_, left), (_, right)| left.rank.cmp(&right.rank).then_with(|| right.id.cmp(&left.id))).map(|found| found.0)
    };
    let waved = clean(source.wave_name(capture)).and_then(|wave| {
        let cut = |name: &str| String::from_utf16_lossy(&name.encode_utf16().take(31).collect::<Vec<_>>());
        best(&|endpoint| endpoint.name == wave)
            .or_else(|| (wave.encode_utf16().count() >= 31).then(|| best(&|endpoint| cut(&endpoint.name) == wave)).flatten())
    });
    waved.or_else(|| best(&|endpoint| endpoint.rank != Default::default())).unwrap_or(0)
}

struct Camera {
    link: String,
    name: String,
}

impl Camera {
    fn id(&self) -> String {
        self.link.split_once("#{").map_or(self.link.as_str(), |(id, _)| id).to_lowercase()
    }
}

fn is_kernel_link(text: &str) -> bool {
    text.starts_with(KERNEL) || text.starts_with(CLASS)
}

fn camera_key(raw: &str) -> String {
    let lower = trim(raw).to_lowercase();
    let path = lower.strip_prefix(KERNEL).or_else(|| lower.strip_prefix(CLASS)).unwrap_or(&lower);
    path.split_once("#{").map_or(path, |(key, _)| key).replace('#', r"\")
}

fn physical_cameras(source: &impl Source, seen: &mut HashSet<String>) -> Vec<Camera> {
    let mut cameras = Vec::new();
    for class in CAMERA_CLASSES {
        let mut present = source.interfaces(class);
        present.sort();
        for device in sorted_keys(source, class) {
            let path = format!(r"{class}\{device}");
            let Some(rest) = device.strip_prefix(CLASS) else { continue };
            let base = format!("{KERNEL}{rest}").to_lowercase();
            let interface = present.iter().find_map(|link| {
                let lower = link.to_lowercase();
                let tail = lower.strip_prefix(&base)?;
                let reference = if tail.is_empty() { "" } else { tail.strip_prefix('\\')? };
                Some((link.clone(), format!(r"{path}\#{reference}")))
            });
            let Some((link, reference)) = interface else { continue };
            let instance = clean(source.text(&path, "DeviceInstance"));
            let fallback = instance.as_deref().unwrap_or(&device);
            let key = camera_key(fallback);
            if key.is_empty() || !seen.insert(key) {
                continue;
            }
            let of_instance = |name| instance.as_ref().and_then(|instance| source.text(&format!(r"{ENUM}\{instance}"), name));
            let name = description(source.text(&reference, "FriendlyName"))
                .or_else(|| description(source.text(&format!(r"{reference}\Device Parameters"), "FriendlyName")))
                .or_else(|| description(source.text(&path, "FriendlyName")))
                .or_else(|| description(of_instance("FriendlyName")))
                .or_else(|| description(of_instance("DeviceDesc")))
                .unwrap_or_else(|| fallback.to_owned());
            cameras.push(Camera { link, name });
        }
    }
    cameras
}

fn virtual_cameras(source: &impl Source, physical: &HashSet<String>) -> Vec<Camera> {
    let mut seen = HashSet::new();
    let mut cameras = Vec::new();
    for instance in sorted_keys(source, DIRECT_SHOW) {
        if instance.is_empty() || instance.contains(['\0', '\\']) {
            continue;
        }
        let path = format!(r"{DIRECT_SHOW}\{instance}");
        let Some(name) = clean(source.text(&path, "FriendlyName")) else { continue };
        let (link, key) = match clean(source.text(&path, "DevicePath")) {
            Some(device) => {
                let key = camera_key(&device);
                if key.is_empty() || physical.contains(&key) || is_kernel_link(&device.to_lowercase()) {
                    continue;
                }
                (device, key)
            }
            None => (instance.to_lowercase(), instance.to_lowercase()),
        };
        if seen.insert(key) {
            cameras.push(Camera { link, name });
        }
    }
    cameras
}

fn cameras(source: &impl Source) -> Vec<Camera> {
    let mut seen = HashSet::new();
    let mut physical = physical_cameras(source, &mut seen);
    let mut others = virtual_cameras(source, &seen);
    for list in [&mut physical, &mut others] {
        list.sort_by(|left, right| name_order(&left.name, &right.name).then_with(|| left.link.cmp(&right.link)));
    }
    physical.append(&mut others);
    physical
}

fn camera_link(source: &impl Source, id: &str) -> Option<String> {
    cameras(source).into_iter().find(|camera| camera.id() == id).map(|camera| camera.link)
}

pub(super) fn link_of_camera(id: &str) -> Option<String> {
    camera_link(&Registry, id)
}

fn number(id: &str) -> u32 {
    id.bytes().fold(2_166_136_261, |number, byte| (number ^ u32::from(byte)).wrapping_mul(16_777_619))
}

fn listed(source: &impl Source) -> String {
    let mut text = String::new();
    let mut line = |kind: &str, id: &str, name: &str, card: &str, device: &str| {
        text += &format!("{kind}\t{}\t{}\t{card}\t{device}\n", plain(id), plain(name));
    };
    let mut seen = HashSet::new();
    for camera in cameras(source) {
        let id = camera.id();
        if seen.insert(id.clone()) {
            line("camera", &id, &camera.name, "", "");
        }
    }
    for (kind, capture) in [("microphone", true), ("output", false)] {
        let endpoints = endpoints(source, capture);
        let chosen = chosen(source, capture, &endpoints);
        for (index, endpoint) in endpoints.iter().enumerate() {
            let device = if capture { String::new() } else { number(&endpoint.id).to_string() };
            line(kind, &endpoint.id, &endpoint.name, if index == chosen { "default" } else { "" }, &device);
        }
    }
    text
}

#[ffi_export]
pub fn loom_capture_devices() -> usize {
    answer::opened(listed(&Registry).into_bytes())
}

fn sample_rate(source: &impl Source, output: &str) -> Option<u32> {
    let guid = guid(output.to_lowercase().strip_prefix("{0.0.0.00000000}.")?)?;
    let format = source.value(&format!(r"{AUDIO}\Render\{guid}\Properties"), FORMAT).filter(|value| value.ty() == Type::Bytes)?;
    if format.first_chunk() != Some(&0x41u32.to_le_bytes()) {
        return None;
    }
    let rate = u32::from_le_bytes(*format.get(12..)?.first_chunk()?);
    (8_000..=768_000).contains(&rate).then_some(rate)
}

fn rates(source: &impl Source, outputs: &str, known: &str) -> (String, bool) {
    let listed = endpoints(source, false);
    let of = |output: &str| {
        let (card, device) = output.split_once('\t')?;
        let wanted = card.parse::<u32>().ok()?.checked_mul(256)?.checked_add(device.parse().ok()?)?;
        listed.iter().find(|endpoint| number(&endpoint.id) == wanted)
    };
    let mut changed = false;
    let text = outputs
        .lines()
        .filter_map(of)
        .filter_map(|output| {
            let mut lines = known.lines().filter_map(|line| line.split_once('\t'));
            let before = lines.find(|line| line.0 == output.id).and_then(|line| line.1.parse::<u32>().ok());
            let rate = sample_rate(source, &output.id);
            changed |= before.is_some() && rate.is_some() && before != rate;
            rate.or(before).map(|rate| format!("{}\t{rate}\n", output.id))
        })
        .collect();
    (text, changed)
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoomSoundRates {
    length: usize,
    changed: bool,
}

#[ffi_export]
pub fn loom_sound_rates(outputs: char_p::Ref<'_>, known: char_p::Ref<'_>) -> LoomSoundRates {
    let (text, changed) = rates(&Registry, outputs.to_str(), known.to_str());
    LoomSoundRates { length: answer::opened(text.into_bytes()), changed }
}

#[cfg(test)]
mod tests;
