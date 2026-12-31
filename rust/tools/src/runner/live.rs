use super::{
    drive::theme, elements::Reader, menus, mocks::Mocks, nearby, prepare, registry, screen_check::Named,
    surroundings::{Called, environment}, values::lasting_inputs, viewport::LayoutHost,
};
use crate::{
    Value,
    driver::{loading::Loaded, options::Options},
    files::runtime_trust,
};
use loom_runtime::{display::{Rgba, Theme}, environment::Environment, host::{NamedBinding, PictureSource, TextStyles}, model::Trust, session::Input};
use std::{collections::BTreeMap, rc::Rc, sync::Arc};

pub type Palette = Vec<(String, Rgba)>;

pub struct Live {
    pub bytes: &'static [u8],
    pub trust: Trust,
    pub is_dark: bool,
    pub is_right_to_left: bool,
    pub state: Vec<(&'static str, Input<'static>)>,
    pub update: Vec<(&'static str, Input<'static>)>,
    pub functions: Vec<NamedBinding<'static, 'static>>,
    pub environment: Environment<'static>,
    pub pictures: Rc<dyn Fn(bool) -> PictureSource>,
    pub fonts: Option<TextStyles>,
    pub scripts: &'static BTreeMap<String, Value>,
    pub palettes: Option<Rc<[Palette; 2]>>,
    pub menu: Rc<dyn Fn(bool) -> Result<Environment<'static>, String>>,
    pub elements: Reader,
}

fn lasting<T>(value: T) -> &'static T {
    Box::leak(Box::new(value))
}

impl Loaded {
    pub fn open(self, options: &Options, host: &mut dyn LayoutHost) -> Result<Live, String> {
        let Self { file, setup, mut scenario, document, sites, missing, .. } = self;
        let name = options.theme_name(scenario.theme.as_deref());
        let themes = options.theme.clone().or_else(|| nearby(&file, "theme/themes.json"));
        let named = |name: &str| themes.as_ref().map_or_else(|| name.to_owned(), |path| format!("{}:{name}", path.display()));
        let night = if options.follows_system(scenario.theme.as_deref()) {
            let mut dark = scenario.clone();
            theme::load(&named("Night"), &mut dark).ok().map(|loaded| (loaded, dark))
        } else {
            None
        };
        let day = theme::load(&named(name), &mut scenario);
        let nights = night.as_ref().map(|((palette, _), _)| palette.clone());
        let days = day.as_ref().ok().map(|(palette, _)| palette.clone());
        let (palette, theme) = match night {
            Some((loaded, dark)) if options.is_dark => {
                scenario = dark;
                loaded
            }
            _ => day?,
        };
        let palettes = days.zip(nights).map(|(day, night)| Rc::new([day, night]));
        let worn = palettes.clone().unwrap_or_else(|| Rc::new([palette.clone(), palette.clone()]));
        let named = Rc::new(Named::beside(&file, options.media.as_deref(), options.icons.as_deref())?);
        let fonts = theme.and_then(|theme| theme.fonts);
        let elements = Reader::new(&document, fonts.as_ref(), sites);
        host.set_text_styles(fonts.as_ref());
        let (env, scenario) = (lasting(setup.env), lasting(scenario));
        let libraries = lasting(registry(&file, env)?);
        let page = lasting(prepare(document, libraries, env, Default::default())?);
        let is_dark = scenario.theme.as_deref() == Some("dark");
        let mut values = scenario.state.values().chain(scenario.update.values()).collect::<Vec<_>>();
        let called = Called::new(page, scenario, &mut values, true, false);
        let inputs = lasting_inputs(&values)?;
        let functions = page.host_functions.as_ref();
        let scripts = called.scripts(inputs).filter(|(name, _)| !name.starts_with("audio.") || scenario.libraries.contains_key(*name));
        let mocks = Mocks::new(scripts, None, host.text_queries(), host.image_dimensions(), is_dark, functions).live();
        let strings = scenario.strings.iter().filter_map(|(key, text)| Some((key.as_str(), text.as_str()?)));
        let strings = strings.collect::<Vec<_>>();
        let counted = Arc::new(strings.iter().map(|&(key, text)| (key.into(), text.into())).collect());
        let symbols = host.symbols().map(|draws| lasting(move |name: &str| draws(name, is_dark)) as &(dyn Fn(&str) -> bool + Sync));
        let names = scenario.state.keys().chain(scenario.update.keys()).map(String::as_str);
        let mut state = names.zip(inputs.iter().copied()).collect::<Vec<_>>();
        let update = state.split_off(scenario.state.len());
        let mut environment = environment(page, &strings, Some(&counted), lasting(mocks), symbols, Some(&palette))?;
        if let Some(missing) = missing {
            environment = environment.with_translation_lookup(move |key| {
                if key.contains('.') {
                    missing("string", key);
                }
                None
            });
        }
        let tints = worn.clone();
        Ok(Live {
            bytes: &page.bytes,
            trust: runtime_trust(page.trust),
            is_dark,
            is_right_to_left: scenario.direction.as_deref() == Some("rtl"),
            state,
            update,
            functions: called.bindings(),
            environment,
            pictures: Rc::new(move |is_dark| {
                let palette = tints[usize::from(is_dark)].iter().cloned().collect();
                let pictures = named.source()(&Theme::standard(is_dark).with_palette(&palette));
                Rc::new(move |name| {
                    let found = pictures(name);
                    if let (None, Some(missing)) = (&found, missing) {
                        missing("image", name);
                    }
                    found
                })
            }),
            fonts,
            scripts: &scenario.libraries,
            menu: Rc::new(move |is_dark| menus::environment(&worn[usize::from(is_dark)])),
            palettes,
            elements,
        })
    }
}
