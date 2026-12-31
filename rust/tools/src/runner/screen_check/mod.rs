mod data;
mod flashes;
mod named;
mod needless_drawing;
mod rows_jump;
mod set;

use crate::runner::elements::Elements;
use super::{
    Prepared, Screen, compiled,
    drive::{self, theme},
    nearby,
    screen::Surface,
    shot,
    values::{export, reason},
};
use crate::{
    Value,
    check::Environment,
    protocol::{object, printed},
    scenario::Scenario,
};
use loom_compiler::{Document, NodeKind, PropKey};
use loom_render::{list, picture_layer::PictureLayer};
use loom_runtime::{
    controls::Point,
    display::{Display, Ink},
    identity::InstanceId,
    layout::{box_model::Size, tree::Kind},
};
use flashes::Flashes;
use named::Arrivals;
pub(super) use named::Named;
use needless_drawing::NeedlessDrawing;
use rows_jump::RowsJump;
pub(crate) use set::longer;
use set::{Folder, Shot, Variant};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    rc::Rc,
    time::Instant,
};

const DATA: &[&str] = &["mock", "none", "one", "many"];
const STEPS: &[&str] = &["open", "scroll", "resize", "close"];
const KINDS: &[&str] = &[RowsJump::NAME, Flashes::NAME, NeedlessDrawing::NAME];
const FRAME: f64 = 1000. / 60.;
const TOO_MANY_VIEWS: usize = 4_000;

pub(crate) struct Request<'a> {
    pub data: Option<&'a str>,
    pub steps: Option<&'a str>,
    pub find: Option<&'a str>,
    pub size: Option<(f64, f64)>,
    pub scale: Option<f64>,
    pub theme: Option<&'a str>,
    pub media: Option<&'a str>,
    pub icons: Option<&'a str>,
    pub pictures: Option<&'a str>,
    pub paint: &'a shot::Paint<'a>,
}

#[derive(Clone)]
struct Finding {
    kind: &'static str,
    line: i64,
    element: String,
    data: String,
    step: &'static str,
    frame: usize,
    message: String,
    values: Vec<(&'static str, f64)>,
}

impl Finding {
    fn value(&self) -> Value {
        let values = self.values.iter().map(|&(name, value)| (name.into(), Value::Double(value)));
        object([
            ("kind", Value::string(self.kind)),
            ("line", Value::Int(self.line)),
            ("element", Value::string(&self.element)),
            ("data", Value::string(&self.data)),
            ("step", Value::string(self.step)),
            ("frame", Value::Int(self.frame as i64)),
            ("message", Value::string(&self.message)),
            ("values", Value::Record(crate::Record::from_pairs(values))),
        ])
    }
}

struct Run {
    data: String,
    rows: usize,
    size: Size,
    frames: usize,
    seconds: f64,
}

pub(crate) struct Report {
    document: String,
    steps: Vec<&'static str>,
    runs: Vec<Run>,
    findings: Vec<Finding>,
    pictures: Option<Vec<Shot>>,
}

impl Report {
    pub(crate) fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }

    pub(crate) fn text(&self) -> String {
        let file = Path::new(&self.document).file_name().unwrap_or_default().to_string_lossy();
        let line = |finding: &Finding| {
            let Finding { kind, line, element, data, step, frame, message, .. } = finding;
            format!("{file}:{line}: {kind}: {message} ({element}, data {data}, step {step}, frame {frame})")
        };
        self.findings.iter().map(line).collect::<Vec<_>>().join("\n")
    }

    pub(crate) fn saved(&self) -> Option<usize> {
        self.pictures.as_ref().map(Vec::len)
    }

    pub(crate) fn runs(&self) -> impl Iterator<Item = String> + '_ {
        self.runs.iter().map(|Run { data, rows, frames, seconds, .. }| {
            format!("{data}: {rows} rows, {frames} frames, {seconds:.1} s")
        })
    }

    pub(crate) fn json(&self) -> String {
        let steps = Value::list(self.steps.iter().map(|step| Value::string(step)).collect());
        let runs = self.runs.iter().map(|run| {
            let size = [run.size.width, run.size.height].map(|side| Value::Int(side as i64));
            object([
                ("data", Value::string(&run.data)),
                ("rows", Value::Int(run.rows as i64)),
                ("size", Value::list(size.to_vec())),
                ("steps", steps.clone()),
                ("frames", Value::Int(run.frames as i64)),
                ("seconds", Value::Double(run.seconds)),
            ])
        });
        let mut report = object([
            ("document", Value::string(&self.document)),
            ("runs", Value::list(runs.collect())),
            ("findings", Value::list(self.findings.iter().map(Finding::value).collect())),
        ]);
        if let (Value::Record(report), Some(pictures)) = (&mut report, &self.pictures) {
            report.set("pictures", Value::list(pictures.iter().map(Shot::value).collect()));
        }
        printed(&report)
    }
}

struct Item {
    identity: InstanceId,
    kind: NodeKind,
    name: String,
    line: i64,
    origin: Point,
    size: Size,
    parent: Option<usize>,
    scrollers: Vec<InstanceId>,
    is_painted: bool,
    is_row: bool,
    hidden: bool,
    image: Option<String>,
    stamp: u32,
    plays: bool,
}

#[derive(PartialEq)]
struct Picture {
    columns: usize,
    pixels: Vec<u8>,
}

impl Picture {
    fn pixel(&self, x: usize, y: usize) -> Option<[u8; 4]> {
        let at = (x < self.columns).then_some(y * self.columns + x)?;
        self.pixels.as_chunks().0.get(at).copied()
    }
}

struct Lens<'s, 'a> {
    screen: &'s mut Screen<'a>,
    check: &'s Check<'s>,
    taken: &'s mut Option<Rc<Picture>>,
}

impl Lens<'_, '_> {
    fn picture(&mut self) -> Result<Rc<Picture>, String> {
        if let Some(taken) = &*self.taken {
            return Ok(taken.clone());
        }
        let image = self.check.picture(self.screen, false)?;
        let columns = image.area().columns.end - image.area().columns.start;
        let taken = Rc::new(Picture {
            columns: usize::try_from(columns).unwrap_or_default(),
            pixels: image.bgra().to_vec(),
        });
        if taken.pixels.is_empty() {
            return Err("could not take the picture of a frame".into());
        }
        *self.taken = Some(taken.clone());
        Ok(taken)
    }
}

struct Moment<'a> {
    data: &'a str,
    step: &'static str,
    index: usize,
    view: Size,
    items: Vec<Item>,
    scrolled: Option<(InstanceId, Point)>,
    resized: bool,
    rows_changed: bool,
    animating: bool,
}

impl Moment<'_> {
    fn finding(&self, kind: &'static str, item: &Item, message: String, values: &[(&'static str, f64)]) -> Finding {
        Finding {
            kind,
            line: item.line,
            element: item.name.clone(),
            data: self.data.into(),
            step: self.step,
            frame: self.index,
            message,
            values: values.to_vec(),
        }
    }

    fn shows(&self, item: &Item, before: Point) -> bool {
        [before, item.origin].iter().any(|origin| {
            origin.x < self.view.width
                && origin.y < self.view.height
                && origin.x + item.size.width > 0.
                && origin.y + item.size.height > 0.
        })
    }
}

#[derive(Clone, Copy)]
enum Turn {
    Rest,
    Scroll(f64),
    Resize(f64),
}

fn turns(steps: &[&'static str], width: f64) -> Vec<(&'static str, Turn)> {
    use Turn::{Resize, Rest, Scroll};
    let mut turns = Vec::new();
    for &step in steps {
        let mut add = |turn, count| turns.extend(std::iter::repeat_n((step, turn), count));
        match step {
            "open" => add(Rest, 45),
            "scroll" => {
                for (turn, count) in [(Scroll(-40.), 60), (Scroll(40.), 30), (Rest, 20), (Scroll(40.), 30), (Rest, 20)] {
                    add(turn, count);
                }
            }
            "resize" => {
                for width in [width - 60., width + 120., width] {
                    add(Resize(width.max(200.)), 1);
                    add(Rest, 10);
                }
            }
            _ => {}
        }
    }
    turns
}

fn chosen(text: Option<&str>, known: &'static [&'static str], what: &str, all: &str) -> Result<Vec<&'static str>, String> {
    let Some(text) = text else {
        return Ok(known.to_vec());
    };
    text.split(',')
        .filter(|name| !name.is_empty())
        .map(|name| {
            known
                .iter()
                .copied()
                .find(|known| *known == name)
                .ok_or_else(|| format!("unknown {what} {name}; {all}: {}", known.join(", ")))
        })
        .collect()
}

pub(crate) fn prepare_data(name: &str, document: &Document, scenario: &mut Scenario) -> Result<(), String> {
    match name {
        "none" | "many" => {
            data::fill(name, document, scenario, 12);
        }
        "long" => {
            let variant = Variant {
                is_dark: scenario.theme.as_deref() == Some("dark"),
                is_wide: false,
                is_long: true,
                is_rtl: scenario.direction.as_deref() == Some("rtl"),
            };
            let size = (scenario.width, scenario.height);
            *scenario = variant.scenario(scenario, document);
            (scenario.width, scenario.height) = size;
        }
        _ => return Err("expected none, many or long".into()),
    }
    Ok(())
}

pub(crate) fn run(file: &Path, env: &Environment, base: &Scenario, request: &Request<'_>) -> Result<Report, String> {
    let steps = chosen(request.steps, STEPS, "step", "steps")?;
    let data = chosen(request.data, DATA, "data", "data")?;
    let kinds = chosen(request.find, KINDS, "finding", "findings")?;
    let folder = request.pictures.map(|path| Folder::new(Path::new(path))).transpose()?;
    if folder.is_some() && (data.is_empty() || data.iter().collect::<HashSet<_>>().len() != data.len()) {
        return Err("--pictures needs one or more distinct data names".into());
    }
    let source = std::fs::read_to_string(file).map_err(|error| error.to_string())?;
    let (document, libraries) = compiled(file, &source, env, true)?;
    let mut page = drive::located(file, document, &libraries, env, None)?;
    let mut base = base.clone();
    if let Some((width, height)) = request.size {
        (base.width, base.height) = (Some(width), Some(height));
    }
    base.width.get_or_insert(380.);
    base.height.get_or_insert(720.);
    let theme = theme_file(file, request.theme);
    let mut themes = Vec::new();
    for name in std::iter::once(base.theme.clone()).chain(folder.iter().flat_map(|_| ["light", "dark"].map(|name| Some(name.into())))) {
        let mut scenario = Scenario { theme: name, ..Scenario::default() };
        if let (_, Some(decoded)) = load_theme(theme.as_deref(), &mut scenario)? {
            themes.push((scenario.theme.unwrap_or_default(), decoded));
        }
    }
    page.themes = themes.into();
    page.simulate_mocks = true;
    let named = Rc::new(Named::beside(file, request.media.map(Path::new), request.icons.map(Path::new))?);
    let check = Check {
        page: &page,
        base: &base,
        theme: theme.as_deref(),
        named: &named,
        scale: request.scale,
        paint: request.paint,
        steps: &steps,
        kinds: &kinds,
    };
    let mut report = Report {
        document: file.display().to_string(),
        steps: steps.clone(),
        runs: Vec::new(),
        findings: Vec::new(),
        pictures: None,
    };
    let mut seen = HashSet::new();
    for name in &data {
        let (run, findings) = check.data(name)?;
        report.runs.push(run);
        report.findings.extend(findings.into_iter().filter(|finding| seen.insert((finding.kind, finding.line))));
    }
    if let Some(folder) = folder {
        let (document, _) = compiled(file, &source, env, true)?;
        let mut long = drive::located(file, document, &libraries, env, None)?;
        long.themes = page.themes.clone();
        long.simulate_mocks = true;
        let longer = env.strings.iter().map(|(key, text)| (key.clone(), set::longer(text))).collect();
        long.translations = super::Runner::with_strings(env, &longer)?.translations;
        let long = Check { page: &long, ..check };
        let mut shots = Vec::new();
        for name in &data {
            for variant in Variant::all() {
                shots.push(folder.take(if variant.is_long { &long } else { &check }, variant, name)?);
            }
        }
        folder.publish()?;
        report.pictures = Some(shots);
    }
    Ok(report)
}

pub(super) fn theme_file(screen: &Path, given: Option<&str>) -> Option<String> {
    if given.is_some_and(|given| given.to_ascii_lowercase().contains(".json")) {
        return given.map(str::to_owned);
    }
    let Some(path) = nearby(screen, "theme/themes.json") else {
        return given.map(str::to_owned);
    };
    Some(given.into_iter().fold(path.display().to_string(), |path, name| format!("{path}:{name}")))
}

pub(super) type Theme = (Vec<(String, loom_runtime::display::Rgba)>, Option<crate::theme_export::Decoded>);

pub(super) fn load_theme(theme: Option<&str>, scenario: &mut Scenario) -> Result<Theme, String> {
    let usual = if scenario.theme.as_deref() == Some("dark") { "Night" } else { "Day" };
    theme::load(theme.unwrap_or(usual), scenario)
}

fn next_frame(screen: &mut Screen<'_>, arrivals: &Arrivals, index: usize, millis: f64) -> Result<(), String> {
    if arrivals.at(index) {
        screen.viewport.page.remeasure();
        screen.layout()?;
    }
    screen.advance(millis)
}

#[derive(Clone, Copy)]
struct Check<'a> {
    page: &'a Prepared<'a>,
    base: &'a Scenario,
    theme: Option<&'a str>,
    named: &'a Rc<Named>,
    scale: Option<f64>,
    paint: &'a shot::Paint<'a>,
    steps: &'a [&'static str],
    kinds: &'a [&'static str],
}

impl Check<'_> {
    fn picture(&self, screen: &mut Screen<'_>, effects: bool) -> Result<PictureLayer, String> {
        let mut theme = screen.viewport.page.theme.clone();
        let named = self.page.compiled.meta.get("background").and_then(Value::as_str).filter(|name| *name != "clear");
        let ink = named.map_or(Ink::NONE, |name| theme.ink(name, true));
        let background = theme.color(ink, "background").map(|channel| channel as f32);
        let paint = |surface, snapshot: shot::PageSnapshot<'_, '_>| (self.paint)(list::Surface { effects, ..surface }, snapshot, Some(background));
        shot::rasterize_screen(screen, 1., None, paint).map(|(_, image)| image)
    }

    fn open<T>(
        &self,
        data: &str,
        many: usize,
        variant: Option<Variant>,
        play: impl FnOnce(&mut Screen<'_>, usize, &Arrivals) -> Result<T, String>,
    ) -> Result<T, String> {
        let document = &self.page.compiled;
        let mut scenario = variant.map_or_else(|| self.base.clone(), |variant| variant.scenario(self.base, document));
        let rows = data::fill(data, document, &mut scenario, many);
        scenario.validate(document, self.page.registry)?;
        let (palette, _) = load_theme(self.theme, &mut scenario)?;
        let arrivals = Arrivals::new(self.named);
        let surface = Surface {
            scale: if variant.is_some() { Some(1.) } else { self.scale },
            palette: Some(palette),
            pictures: Some(arrivals.source()),
            runs_clocks: true,
            ..Surface::default()
        };
        Screen::run_on(self.page, &scenario, surface, |screen| {
            if !scenario.update.is_empty() {
                screen.set(&scenario.update)?;
            }
            play(screen, rows, &arrivals)
        })
    }

    fn many(&self, name: &str, variant: Option<Variant>) -> Result<usize, String> {
        if name != "many" {
            return Ok(data::MANY);
        }
        let eager = |many| self.open(name, many, variant, |screen, rows, _| Ok((rows, eager_rows(screen))));
        let (rows, before) = eager(data::BUILT / 2)?;
        let grows = rows > 0 && eager(data::BUILT)?.1 >= before + (before / 4).max(4);
        Ok(if grows { data::BUILT } else { data::MANY })
    }

    fn data(&self, name: &str) -> Result<(Run, Vec<Finding>), String> {
        let started = Instant::now();
        let play = |many| self.open(name, many, None, |screen, rows, arrivals| self.play(screen, name, rows, arrivals));
        let played = match play(self.many(name, None)?)? {
            None => play(data::BUILT)?,
            played => played,
        };
        let (mut run, findings) = played.ok_or("the screen builds too many views")?;
        run.seconds = started.elapsed().as_secs_f64();
        Ok((run, findings))
    }

    fn play(
        &self,
        screen: &mut Screen<'_>,
        data: &str,
        rows: usize,
        arrivals: &Arrivals,
    ) -> Result<Option<(Run, Vec<Finding>)>, String> {
        let mut jumps = self.kinds.contains(&RowsJump::NAME).then(RowsJump::default);
        let mut flashes = self.kinds.contains(&Flashes::NAME).then(Flashes::default);
        let mut needless = self.kinds.contains(&NeedlessDrawing::NAME).then(NeedlessDrawing::default);
        let mut findings = Vec::new();
        let mut keys = HashMap::new();
        let mut revision = None;
        let mut scroller = None;
        let mut display = Display::default();
        let mut taken = None;
        let turns = turns(self.steps, screen.viewport.size.width);
        for (index, &(step, turn)) in turns.iter().enumerate() {
            let mut scrolled = None;
            match turn {
                Turn::Rest => {}
                Turn::Scroll(distance) => {
                    let at = scroller.and_then(|id| screen.viewport.page.mounted_instance(id)).map(|at| at as usize);
                    if let Some(at) = at.or_else(|| largest_scroller(screen)) {
                        let id = screen.runtime.instances()[at].identity;
                        scroller = Some(id);
                        scrolled = Some((id, scroll(screen, at, distance)));
                    }
                }
                Turn::Resize(width) => screen.viewport.size.width = width,
            }
            next_frame(screen, arrivals, index, if index == 0 { 0. } else { FRAME })?;
            if screen.draw(&mut display) || arrivals.at(index) {
                taken = None;
            }
            let now = Some(screen.runtime.revision());
            let rows_changed = revision != now && rows_changed(screen, &mut keys)?;
            revision = now;
            let moment = Moment {
                data,
                step,
                index,
                view: screen.viewport.size,
                items: items(screen)?,
                scrolled,
                resized: matches!(turn, Turn::Resize(_)),
                rows_changed,
                animating: screen.seconds() < screen.animated + FRAME / 1000.,
            };
            if index == 0 && rows > data::BUILT && moment.items.len() > TOO_MANY_VIEWS {
                return Ok(None);
            }
            if let Some(jumps) = &mut jumps {
                findings.extend(jumps.see(&moment));
            }
            let mut lens = Lens { screen, check: self, taken: &mut taken };
            if let Some(flashes) = &mut flashes {
                findings.extend(flashes.see(&moment, || lens.picture())?);
            }
            if let Some(needless) = &mut needless {
                findings.extend(needless.see(&moment, &mut lens)?);
            }
        }
        if let Some(jumps) = &mut jumps {
            findings.extend(jumps.finish());
        }
        let run = Run {
            data: data.into(),
            rows,
            size: screen.viewport.size,
            frames: turns.len(),
            seconds: 0.,
        };
        Ok(Some((run, findings)))
    }
}

fn kinds<'a>(screen: &'a Screen<'_>) -> impl Iterator<Item = (usize, NodeKind)> + 'a {
    (0..screen.runtime.instances().len()).filter_map(|at| Some((at, drive::kind_of(screen, at)?)))
}

fn eager_rows(screen: &Screen<'_>) -> usize {
    let page = &screen.viewport.page;
    kinds(screen)
        .filter(|&(_, kind)| kind == NodeKind::ForEach)
        .filter_map(|(at, _)| page.element(at))
        .filter(|&list| !page.layout.tree.is_lazy(list))
        .map(|list| page.layout.tree.children(list).len())
        .sum()
}

fn rows_changed(screen: &mut Screen<'_>, known: &mut HashMap<InstanceId, Vec<Value>>) -> Result<bool, String> {
    let lists = kinds(screen)
        .filter(|&(_, kind)| kind == NodeKind::ForEach)
        .map(|(at, _)| at)
        .collect::<Vec<_>>();
    let mut eager = HashMap::<usize, Vec<Value>>::new();
    for at in 0..screen.runtime.instances().len() {
        let Some(list) = screen.parent(at).filter(|parent| lists.binary_search(parent).is_ok()) else {
            continue;
        };
        let last = screen.runtime.instance_locals(at as u32).and_then(<[_]>::last);
        let key = last.map(|&value| export(screen.runtime.values(), value)).transpose()?;
        eager.entry(list).or_default().push(key.unwrap_or_default());
    }
    let mut changed = false;
    for at in lists {
        let id = screen.runtime.instances()[at].identity;
        let keys = match screen.runtime.lazy_rows(id) {
            Some((count, _)) => screen
                .runtime
                .with_row_keys(id, 0..count, |values, keys| {
                    keys.iter().map(|&key| export(values, key)).collect::<Result<Vec<_>, _>>()
                })
                .map_err(reason)??,
            None => eager.remove(&at).unwrap_or_default(),
        };
        let same = known.get(&id).is_none_or(|before| *before == keys);
        changed |= !same;
        known.insert(id, keys);
    }
    Ok(changed)
}

fn largest_scroller(screen: &Screen<'_>) -> Option<usize> {
    let page = &screen.viewport.page;
    let mut best = (None, 0.);
    for (at, _) in kinds(screen).filter(|(_, kind)| kind.is_scroll()) {
        let Some(element) = page.element(at).filter(|&element| !page.layout.tree.is_pager(element)) else {
            continue;
        };
        let frame = page.layout.tree.n(element).frame;
        let area = frame.width * frame.height;
        if area > best.1 {
            best = (Some(at), area);
        }
    }
    best.0
}

fn scroll(screen: &mut Screen<'_>, at: usize, distance: f64) -> Point {
    let before = screen.viewport.position(at);
    screen.viewport.scroll(at, distance);
    let moved = screen.viewport.position(at) - before;
    let page = &screen.viewport.page;
    if page.element(at).is_some_and(|element| page.layout.tree.n(element).kind == Kind::HScroll) {
        Point { x: moved, y: 0. }
    } else {
        Point { x: 0., y: moved }
    }
}

fn items(screen: &Screen<'_>) -> Result<Vec<Item>, String> {
    struct Place {
        path: String,
        item: Option<usize>,
        scrollers: Vec<InstanceId>,
    }
    let page = &screen.viewport.page;
    let mut items = Vec::<Item>::new();
    let mut places = Vec::<Place>::with_capacity(screen.runtime.instances().len());
    for (at, kind) in kinds(screen) {
        let instance = &screen.runtime.instances()[at];
        let above = screen.parent(at).map(|parent| &places[parent]);
        let mut place = Place {
            path: above.map_or(String::new(), |place| place.path.clone()),
            item: above.and_then(|place| place.item),
            scrollers: above.map_or(Vec::new(), |place| place.scrollers.clone()),
        };
        if let Some(element) = page.element(at).filter(|_| !kind.is_transparent()) {
            let id = screen.property(at, PropKey::Id).map(|id| id.text()).unwrap_or_default();
            place.path = match (id.is_empty(), place.path.is_empty()) {
                (false, _) => id,
                (true, true) => kind.name().into(),
                (true, false) => format!("{}/{}", place.path, kind.name()),
            };
            let row = screen.runtime.instance_locals(at as u32).and_then(<[_]>::last);
            let is_row = place.item.is_some_and(|parent| items[parent].kind == NodeKind::List);
            if is_row
                && let Some(&row) = row
                && let Value::Int(row) = export(screen.runtime.values(), row)?
            {
                place.path += &format!("[{row}]");
            }
            let frame = page.layout.tree.n(element).frame;
            let paint = page.paint(element);
            let site = screen.sites.get(instance.node.0 as usize).and_then(|site| site.place.as_ref()?.as_str());
            items.push(Item {
                identity: instance.identity,
                kind,
                name: place.path.clone(),
                line: site.and_then(|site| site.rsplit(':').nth(1)?.parse().ok()).unwrap_or(0),
                origin: screen.viewport.origin(element),
                size: Size { width: frame.width, height: frame.height },
                parent: place.item,
                scrollers: place.scrollers.clone(),
                is_row,
                hidden: screen.flag(at, PropKey::Hidden),
                image: (kind == NodeKind::Image)
                    .then(|| screen.property(at, PropKey::Image).map(|name| name.text()))
                    .flatten()
                    .filter(|name| !name.is_empty()),
                stamp: page.described(element).map_or(0, |(_, stamp)| stamp),
                plays: page.plays_keyframes(element, screen.seconds()),
                is_painted: !(paint.background.is_none() && paint.border_ink.is_none()),
            });
            place.item = Some(items.len() - 1);
        }
        if kind.is_scroll() {
            place.scrollers.push(instance.identity);
        }
        places.push(place);
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_without_a_picture_is_an_error() {
        let file = std::env::temp_dir().join(format!("loom-check-{}.loom", std::process::id()));
        let source = "Rect().frame(width: 20, height: 20).keyframes(rotation: [0, 360], duration: 1, repeat: true)";
        std::fs::write(&file, source).unwrap();
        let check = |find| {
            let request = Request {
                data: Some("mock"),
                steps: Some("open"),
                find: Some(find),
                size: None,
                scale: None,
                theme: None,
                media: None,
                icons: None,
                pictures: None,
                paint: &|_, _, _| Err("no picture".into()),
            };
            let report = run(&file, &Environment::default(), &Scenario::default(), &request);
            report.map(|report| report.is_clean())
        };
        let results = [RowsJump::NAME, NeedlessDrawing::NAME].map(check);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(results, [Ok(true), Err("no picture".into())]);
    }
}
