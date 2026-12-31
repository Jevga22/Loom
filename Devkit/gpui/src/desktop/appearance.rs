use safer_ffi::prelude::*;
use std::sync::{Mutex, PoisonError};
use windows::{
    Foundation::TypedEventHandler,
    UI::{
        Color,
        ViewManagement::{UIColorType, UISettings},
    },
    core::Result,
};

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomAppearance {
    accent: u32,
    pub dark: bool,
    pub animations: bool,
    pub transparency: bool,
    pub known: bool,
}

static WATCHED: Mutex<Option<UISettings>> = Mutex::new(None);

fn is_light(color: Color) -> bool {
    5 * u32::from(color.G) + 2 * u32::from(color.R) + u32::from(color.B) > 8 * 128
}

fn abgr(color: Color) -> u32 {
    u32::from_be_bytes([color.A, color.B, color.G, color.R])
}

fn describe(settings: &UISettings) -> Result<LoomAppearance> {
    Ok(LoomAppearance {
        accent: abgr(settings.GetColorValue(UIColorType::Accent)?),
        dark: is_light(settings.GetColorValue(UIColorType::Foreground)?),
        animations: settings.AnimationsEnabled()?,
        transparency: settings.AdvancedEffectsEnabled()?,
        known: true,
    })
}

fn watch(changed: extern "C" fn()) -> Result<UISettings> {
    let settings = UISettings::new()?;
    settings.ColorValuesChanged(&TypedEventHandler::new(move |_, _| {
        changed();
        Ok(())
    }))?;
    settings.AdvancedEffectsEnabledChanged(&TypedEventHandler::new(move |_, _| {
        changed();
        Ok(())
    }))?;
    let _ = settings.AnimationsEnabledChanged(&TypedEventHandler::new(move |_, _| {
        changed();
        Ok(())
    }));
    Ok(settings)
}

#[ffi_export]
pub fn loom_appearance_state() -> LoomAppearance {
    UISettings::new().and_then(|settings| describe(&settings)).unwrap_or_default()
}

#[ffi_export]
pub fn loom_appearance_observe(changed: extern "C" fn()) {
    let mut watched = WATCHED.lock().unwrap_or_else(PoisonError::into_inner);
    if watched.is_none() {
        *watched = watch(changed).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_sorted_and_packed() {
        assert!(is_light(Color { A: 255, R: 255, G: 255, B: 255 }));
        assert!(!is_light(Color { A: 255, R: 0, G: 0, B: 0 }));
        assert_eq!(abgr(Color { A: 0xff, R: 0x12, G: 0x34, B: 0x56 }), 0xff56_3412);
    }

    #[test]
    fn windows_answers_and_accepts_an_observer() {
        extern "C" fn changed() {}
        let state = loom_appearance_state();
        println!("{state:?}");
        assert!(state.known);
        assert_eq!(state.accent >> 24, 0xff);
        loom_appearance_observe(changed);
        assert!(WATCHED.lock().unwrap().is_some());
    }
}
