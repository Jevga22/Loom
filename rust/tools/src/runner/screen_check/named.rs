use crate::{
    Record, Value, files, json, profile,
    runner::{nearby, screen::Pictures},
};
use loom_motion::MediaSource;
use loom_runtime::{
    display::{Rgba, Theme},
    host::{NamedPicture, PictureLook, PicturePlate, PlateCorner},
};
use loom_vectors::table::Table;
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
};

const EARLIEST: usize = 12;
const SPREAD: u64 = 10;
const ICON_SCALE: f64 = 2.;

#[derive(Default)]
pub(in crate::runner) struct Named {
    folder: PathBuf,
    files: Vec<(String, String)>,
    icons: Icons,
    found: RefCell<HashMap<String, Option<NamedPicture>>>,
    preview_inputs: Option<RefCell<HashSet<PathBuf>>>,
}

#[derive(Default)]
struct Icon {
    file: String,
    tint: Option<String>,
    plate: Option<(String, PicturePlate)>,
    look: PictureLook,
}

impl Icon {
    fn new(entry: &Record) -> Option<Self> {
        let text = |key| match entry.get(key) {
            None | Some(Value::Null) => Some(None),
            Some(value) => value.as_str().map(Some),
        };
        let flag = |key| match entry.get(key) {
            None | Some(Value::Null) => Some(false),
            Some(Value::Bool(flag)) => Some(*flag),
            Some(_) => None,
        };
        let zoom = match entry.get("zoom") {
            None | Some(Value::Null) => None,
            Some(value) => Some(value.as_double()?),
        };
        Some(Self {
            file: text("file")??.to_owned(),
            tint: text("tint")?.and_then(color),
            plate: text("plate")?.and_then(plate),
            look: PictureLook { is_flipped: flag("flip")?, is_mirrored: flag("mirror")?, zoom, ..PictureLook::default() },
        })
    }

    fn look(&self, theme: &Theme) -> PictureLook {
        let packed = |color: Rgba| u32::from_be_bytes(color.map(|channel| (channel.clamp(0., 1.) * 255.).round() as u8));
        PictureLook {
            tint: self.tint.as_ref().map(|name| packed(theme.resolve_color(name).unwrap_or_else(|| theme.token("text")))),
            plate: self.plate.as_ref().map(|(name, plate)| PicturePlate { color: theme.resolve_color(name).map_or(0, packed), ..*plate }),
            ..self.look
        }
    }
}

fn plate(text: &str) -> Option<(String, PicturePlate)> {
    let parts: Vec<_> = text.split(':').filter(|part| !part.is_empty()).collect();
    let [shape, color, inset, side] = parts[..] else { return None };
    let corner = match shape {
        "circle" => PlateCorner::Circle,
        "round" => PlateCorner::Round,
        _ => PlateCorner::Square,
    };
    let plate = PicturePlate { corner, color: 0, inset: inset.parse().ok()?, side: side.parse().ok().filter(|side| *side > 0.)? };
    Some((self::color(color)?, plate))
}

fn color(name: &str) -> Option<String> {
    Theme::color_source(name).map(|_| name.to_owned())
}

fn themed(name: &str) -> Option<Icon> {
    let parts = name.split(':').filter(|part| !part.is_empty()).collect::<Vec<_>>();
    let (file, tint) = match parts[..] {
        ["symbol", symbol, _, tint, ..] => (format!("symbol.{symbol}"), Some(if tint == "gray" { "secondary" } else { tint }.to_owned())),
        ["theme", file, tint, alpha, ..] => (file.to_owned(), Some(format!("{tint}@{alpha}"))),
        ["theme", file, ref tint @ ..] => (file.to_owned(), tint.first().map(|tint| tint.to_string())),
        _ => return None,
    };
    Some(Icon { file: format!("{file}.svg"), tint: tint.as_deref().and_then(color), ..Icon::default() })
}

#[derive(Default)]
enum Icons {
    #[default]
    None,
    Set(Table),
    Folder(PathBuf, HashMap<String, Icon>),
}

impl Named {
    pub(in crate::runner) fn beside(screen: &Path, media: Option<&Path>, icons: Option<&Path>) -> Result<Self, String> {
        let (media, icons) = Self::paths_beside(screen, media, icons);
        Self::load(media.as_deref(), icons.as_deref())
    }

    pub(in crate::runner) fn for_preview(screen: &Path) -> Result<Self, String> {
        let (media, icons) = Self::paths_beside(screen, None, None);
        let local = |path: PathBuf| {
            let base = screen.ancestors().skip(1).find(|base| path.starts_with(base)).ok_or("Asset location is unavailable")?;
            let relative = path.strip_prefix(base).ok().and_then(Path::to_str).ok_or("Asset path is invalid")?;
            let base = if base.as_os_str().is_empty() { Path::new(".") } else { base };
            files::profile_path(base, relative)
        };
        let media = media.map(local).transpose()?;
        let icons = icons.map(local).transpose()?;
        let icon_index = icons.as_ref().map(|path| {
            if !path.is_dir() {
                return Ok(Some(path.clone()));
            }
            let index = path.join("icons.json");
            if index.symlink_metadata().is_ok() {
                return files::profile_path(path, "icons.json").map(Some);
            }
            Ok(None)
        }).transpose()?.flatten();
        let mut named = Self::load(media.as_deref(), icons.as_deref())?;
        named.preview_inputs = Some(RefCell::new(media.into_iter().chain(icon_index).collect()));
        Ok(named)
    }

    pub(in crate::runner) fn preview_inputs(&self) -> Vec<PathBuf> {
        self.preview_inputs.as_ref().map_or_else(Vec::new, |paths| paths.borrow().iter().cloned().collect())
    }

    fn paths_beside(screen: &Path, media: Option<&Path>, icons: Option<&Path>) -> (Option<PathBuf>, Option<PathBuf>) {
        let media = media.map(Path::to_owned).or_else(|| nearby(screen, "media/media.json"));
        let icons = icons.map(Path::to_owned).or_else(|| {
            let folders = screen.ancestors().skip(1).take(4).flat_map(|folder| [folder.join("icons"), folder.join("assets/icons")]);
            folders.into_iter().find(|folder| folder.is_dir()).or_else(|| nearby(screen, "icons.lvt"))
        });
        (media, icons)
    }

    pub(super) fn load(media: Option<&Path>, icons: Option<&Path>) -> Result<Self, String> {
        let mut named = Self::default();
        if let Some(path) = media {
            named.folder = path.parent().unwrap_or(Path::new("")).to_owned();
            let entries = record(path)?;
            for (name, file) in entries.as_record().into_iter().flat_map(|entries| entries.iter()) {
                let file = file.as_str().ok_or_else(|| format!("{}: {name} needs a file", path.display()))?;
                named.files.push((name.to_string(), file.to_owned()));
            }
        }
        named.icons = match icons {
            None => Icons::None,
            Some(path) if path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("lvt")) => {
                Icons::Set(profile::icon_table(path).map_err(|error| format!("{}: {error}", path.display()))?)
            }
            Some(path) => Icons::Folder(path.canonicalize().unwrap_or_else(|_| path.to_owned()), index(path)?),
        };
        Ok(named)
    }

    fn file(&self, name: &str) -> Option<PathBuf> {
        let exact = self.files.iter().find(|(key, _)| key == name);
        let family = || {
            let starts = |key: &str| key.strip_suffix('*').is_some_and(|start| name.starts_with(start));
            self.files.iter().filter(|(key, _)| starts(key)).max_by_key(|(key, _)| key.len())
        };
        let (_, file) = exact.or_else(family)?;
        if self.preview_inputs.is_some() {
            return files::profile_path(&self.folder, file).ok().filter(|path| path.is_file());
        }
        Some(self.folder.join(file))
    }

    fn note_input(&self, path: &Path) {
        if let Some(inputs) = &self.preview_inputs {
            inputs.borrow_mut().insert(path.to_owned());
        }
    }

    pub(in crate::runner) fn source(self: &Rc<Self>) -> Pictures {
        let named = self.clone();
        Box::new(|theme| {
            let theme = theme.clone();
            Rc::new(move |name| named.shown(name, &theme))
        })
    }

    fn shown(&self, name: &str, theme: &Theme) -> Option<NamedPicture> {
        let found = self.find(name)?;
        let NamedPicture::Vector(vector, _) = found else { return Some(found) };
        let look = match &self.icons {
            Icons::Folder(_, index) => index.get(name).map(|icon| icon.look(theme)).or_else(|| Some(themed(name)?.look(theme))).unwrap_or_default(),
            Icons::None | Icons::Set(_) => PictureLook { is_template: true, ..PictureLook::default() },
        };
        Some(NamedPicture::Vector(vector, look))
    }

    pub fn find(&self, name: &str) -> Option<NamedPicture> {
        if let Some(found) = self.found.borrow().get(name) {
            return found.clone();
        }
        let found = self.search(name);
        self.found.borrow_mut().insert(name.to_owned(), found.clone());
        found
    }

    fn search(&self, name: &str) -> Option<NamedPicture> {
        let source = || MediaSource::read(name).and_then(|source| self.file(&source.identity()));
        if let Some(path) = self.file(name).or_else(source) {
            self.note_input(&path);
            return Some(NamedPicture::File { path, scale: 1. });
        }
        match &self.icons {
            Icons::None => None,
            Icons::Set(table) => table.picture_bytes(name).map(|bytes| NamedPicture::Vector(bytes.into(), PictureLook::default())),
            Icons::Folder(folder, index) => {
                let usual = || themed(name).map_or_else(|| format!("{}.svg", name.strip_prefix("icon.").unwrap_or(name)), |icon| icon.file);
                let file = index.get(name).map_or_else(usual, |icon| icon.file.clone());
                let path = folder.join(file).canonicalize().ok().filter(|path| path.starts_with(folder))?;
                self.note_input(&path);
                if !path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("svg")) {
                    return Some(NamedPicture::File { path, scale: ICON_SCALE });
                }
                let limits = loom_svg::Limits::APP;
                let source = String::from_utf8(files::bytes(&path, limits.max_source_bytes, false).ok()?).ok()?;
                let drawing = loom_svg::compile(&source, &limits);
                let drawing = drawing.inspect_err(|error| eprintln!("{}: {error}", path.display())).ok()?;
                Some(NamedPicture::Vector(drawing.vector.encoded().into(), PictureLook::default()))
            }
        }
    }
}

fn record(path: &Path) -> Result<Value, String> {
    let bytes = files::bytes(path, 2 << 20, false).map_err(|error| format!("{}: {error}", path.display()))?;
    json::read(&bytes, 65_536, 24, true)
        .filter(|value| value.as_record().is_some())
        .ok_or_else(|| format!("{}: expected a JSON object", path.display()))
}

fn index(folder: &Path) -> Result<HashMap<String, Icon>, String> {
    let path = folder.join("icons.json");
    if !path.exists() {
        return Ok(HashMap::new());
    }
    let entries = record(&path)?;
    let entries = entries.as_record().into_iter().flat_map(|entries| entries.iter());
    entries
        .map(|(name, entry)| {
            let icon = entry.as_record().and_then(Icon::new);
            Ok((name.to_string(), icon.ok_or_else(|| format!("{}: {name} is not an icon", path.display()))?))
        })
        .collect()
}

pub(super) struct Arrivals {
    named: Rc<Named>,
    frame: Cell<usize>,
    due: RefCell<HashMap<String, usize>>,
}

impl Arrivals {
    pub(super) fn new(named: &Rc<Named>) -> Rc<Self> {
        Rc::new(Self { named: named.clone(), frame: Cell::new(0), due: RefCell::default() })
    }

    pub(super) fn source(self: &Rc<Self>) -> Pictures {
        let arrivals = self.clone();
        Box::new(|theme| {
            let theme = theme.clone();
            Rc::new(move |name| {
                let found = arrivals.named.shown(name, &theme)?;
                if matches!(found, NamedPicture::File { .. }) {
                    let mut due = arrivals.due.borrow_mut();
                    let first = || arrivals.frame.get() + EARLIEST + (order(name) % SPREAD) as usize;
                    if *due.entry(name.to_owned()).or_insert_with(first) > arrivals.frame.get() {
                        return Some(NamedPicture::Waiting);
                    }
                }
                Some(found)
            })
        })
    }

    pub(super) fn at(&self, frame: usize) -> bool {
        self.frame.set(frame);
        self.due.borrow().values().any(|due| *due == frame)
    }
}

fn order(name: &str) -> u64 {
    let mix = |hash: u64, byte| (hash ^ u64::from(byte)).wrapping_mul(1_099_511_628_211);
    name.bytes().fold(0x5EED, mix) >> 33
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_of_a_folder_is_read_once() {
        let folder = std::env::temp_dir().join(format!("loom-icons-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let source = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8"><path d="M0 0H8V8H0Z" fill="#000"/></svg>"##;
        std::fs::write(folder.join("back.svg"), source).unwrap();
        let named = Named::load(None, Some(&folder)).unwrap();
        let first = named.find("icon.back");
        std::fs::remove_dir_all(&folder).unwrap();
        let (Some(NamedPicture::Vector(first, _)), Some(NamedPicture::Vector(second, _))) = (first, named.find("icon.back")) else {
            panic!("no icon");
        };
        assert!(Rc::ptr_eq(&first, &second));
        assert!(named.find("icon.gone").is_none());
    }
}
