use super::{Theme, unpacked};
use std::borrow::Cow;

const COLORS: &[(&str, u32, u32)] = &[
    ("highlight", 0xf0f0f3ff, 0x323236ff),
    ("grayIcon", 0x9e9ea3ff, 0x7d7d82ff),
    ("storyUnreadStart", 0x34c76fff, 0x34c76fff),
    ("storyUnreadEnd", 0x3da1fdff, 0x3da1fdff),
    ("storyRead", 0xd8d8e1ff, 0x55555aff),
];

const DERIVED: &[(&str, &str)] = &[
    ("link", "accent"),
    ("chatName", "text"),
    ("chatListHover", "highlight"),
    ("sidebar", "background"),
    ("sidebarSelected", "clear"),
    ("sidebarIcon", "text"),
    ("sidebarText", "text"),
    ("sidebarIconSelected", "accent"),
    ("sidebarTextSelected", "accent"),
    ("sidebarBadge", "accent"),
    ("sidebarBadgeMuted", "grayIcon"),
    ("searchField", "surface"),
    ("searchFieldFocused", "surface"),
    ("searchFieldBorder", "separator"),
    ("onlineDot", "accent"),
    ("accentIcon", "accent"),
    ("delivery", "accentIcon"),
    ("draftLabel", "red"),
    ("chatListService", "secondary"),
    ("chatListPreview", "secondary"),
    ("chatListDate", "secondary"),
    ("chatListArchiveName", "text"),
    ("sectionBar", "surface"),
    ("sectionBarText", "secondary"),
    ("accentFill", "accent"),
    ("panelBackground", "card"),
    ("boxTitle", "text"),
    ("rowText", "text"),
    ("controlOff", "grayIcon"),
    ("toggleOff", "track"),
    ("disabledTrack", "track"),
    ("buttonHover", "highlight"),
    ("buttonRipple", "highlight"),
    ("dangerHover", "highlight"),
    ("divider", "background"),
    ("shadowLine", "separator"),
    ("tooltip", "background"),
    ("tooltipText", "text"),
    ("tooltipBorder", "separator"),
    ("toast", "background"),
    ("toastText", "text"),
    ("filledButton", "accent"),
    ("accentHighlight", "accent"),
    ("filledButtonHover", "accentHighlight"),
    ("filledButtonText", "accentText"),
];

impl Theme {
    pub fn with_desktop_defaults(mut self) -> Self {
        self.tokens.reserve(COLORS.len() + DERIVED.len());
        for &(name, day, night) in COLORS {
            self.tokens
                .entry(Cow::Borrowed(name))
                .or_insert_with(|| unpacked(if self.dark { night } else { day }));
        }
        for &(name, source) in DERIVED {
            if let Some(&color) = self.tokens.get(source) {
                self.tokens.entry(Cow::Borrowed(name)).or_insert(color);
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn desktop_strokes_resolve_alpha_and_derived_colors_follow_host_overrides() {
        for (dark, gray) in [(false, 0x9e9ea3ff), (true, 0x7d7d82ff)] {
            let accent = [0.25, 0.5, 0.75, 1.];
            let link = [0.5, 0.4, 0.3, 1.];
            let theme = Theme::standard(dark)
                .with_palette(&HashMap::from([
                    ("accent".into(), accent),
                    ("link".into(), link),
                ]))
                .with_desktop_defaults();
            let mut color = unpacked(gray);
            color[3] = 0.4;
            assert_eq!(theme.resolve_color("grayIcon@0.4"), Some(color));
            assert_eq!(theme.token("filledButtonHover"), accent);
            assert_eq!(theme.token("link"), link);
            assert_eq!(theme.token("sidebarBadgeMuted"), unpacked(gray));
        }
    }
}
