use super::{
    Site,
    drive::{Reach, drawn_reach, drawn_tree},
    run::Redactor,
    values::export,
    profile,
    screen::Drawn,
    viewport::{self, LayoutHost},
};
use crate::Value;
use loom_compiler::{Document, NodeKind, PropKey};
use loom_runtime::{
    host::TextStyles,
    controls::{Point, code_entry::CodeCells},
    layout::{box_model::Size, page::{self, PageLayout, TextItem}, tree::Kind},
    model::Frame,
    page::{Page, Snapshot},
    session::{EvaluatedProperty, Session},
};
use std::{cell::RefCell, collections::BTreeSet};

pub(super) struct Advice {
    pub outside: &'static str,
    pub clipped: &'static str,
}

pub(super) trait Elements {
    fn runtime(&self) -> &Session<'_>;
    fn page(&self) -> &PageLayout;
    fn size(&self) -> Size;
    fn sites(&self) -> &[Site];
    fn styles(&self) -> Option<&TextStyles>;
    fn focused(&self) -> Option<usize>;
    fn is_active(&self, index: usize) -> bool;
    fn redactor(&self) -> Redactor;
    fn lines(&self, index: usize, text: &str, width: f64) -> Option<(f64, usize)>;

    fn prop(&self, index: usize, key: PropKey) -> Option<&EvaluatedProperty> {
        super::steps::property(self.runtime(), index, key)
    }
    fn fonts(&self, index: usize) -> impl Iterator<Item = (PropKey, Value)> {
        const KEYS: [PropKey; 8] = [
            PropKey::Font,
            PropKey::FontSize,
            PropKey::FontWeight,
            PropKey::FontDesign,
            PropKey::Monospaced,
            PropKey::FontFeatures,
            PropKey::LineHeight,
            PropKey::LineHeightPoints,
        ];
        self.runtime().instances()[index]
            .properties
            .slice(self.runtime().properties())
            .into_iter()
            .flatten()
            .filter_map(|p| {
                let key = KEYS.into_iter().find(|k| *k as u16 == p.key)?;
                Some((key, export(self.runtime().values(), p.value).ok()?))
            })
    }
    fn property(&self, index: usize, key: PropKey) -> Option<Value> {
        export(self.runtime().values(), self.prop(index, key)?.value).ok()
    }
    fn text(&self, index: usize) -> String {
        self.page()
            .content(self.runtime(), index as u32)
            .map(|(text, _)| text)
            .unwrap_or_default()
    }
    fn parent(&self, index: usize) -> Option<usize> {
        self.runtime().instances()[index].parent.map(|i| i as usize)
    }
    fn control_value(&self, i: usize) -> Value {
        self.property(i, PropKey::Binding)
            .or_else(|| self.property(i, PropKey::Value))
            .unwrap_or_default()
    }
    fn flag(&self, index: usize, key: PropKey) -> bool {
        self.prop(index, key)
            .is_some_and(|p| self.runtime().values().truth(p.value).unwrap_or(false))
    }
    fn hidden(&self, index: usize) -> bool {
        self.flag(index, PropKey::Hidden)
            || self
                .prop(index, PropKey::Opacity)
                .and_then(|prop| self.runtime().values().double(prop.value))
                .is_some_and(|v| v.is_finite() && v <= 0.)
    }
    fn ancestors(&self, index: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(Some(index), |i| self.parent(*i))
    }
    fn is_shown(&self, index: usize) -> bool {
        viewport::active(self.page(), index)
    }
    fn scrollable(&self, index: usize) -> bool {
        viewport::scrollable(self.page(), index)
    }
    fn secure_slots(&self) -> BTreeSet<usize> {
        (0..self.runtime().instances().len())
            .filter(|&i| self.flag(i, PropKey::Secure))
            .filter_map(|i| {
                let slot = [PropKey::Binding, PropKey::Text].iter().find_map(|&key| self.prop(i, key)?.binding)?;
                Some(slot.0 as usize)
            })
            .collect()
    }
    fn obstacle(&self, i: usize, reach: &Reach, advice: &Advice) -> Option<String> {
        if reach.visible.is_some() && !self.ancestors(i).any(|j| self.hidden(j)) {
            return None;
        }
        if let Some(ancestor) = self.ancestors(i).find(|&j| self.hidden(j)) {
            let who = if ancestor == i {
                "it".into()
            } else {
                let name = self
                    .property(ancestor, PropKey::Id)
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .filter(|s| !s.is_empty());
                format!(
                    "{} around it",
                    name.map(|s| format!("#{s}"))
                        .unwrap_or_else(|| "a view".into())
                )
            };
            return Some(format!(
                "{who} is hidden or fully transparent"
            ));
        }
        let frame = reach.frame;
        let whole = |v: f64| {
            if v.is_finite() {
                v.clamp(-1_000_000., 1_000_000.) as i64
            } else {
                0
            }
        };
        let place = format!(
            "x {}, y {}, {}×{}",
            whole(frame.x),
            whole(frame.y),
            whole(frame.width),
            whole(frame.height)
        );
        if !(frame.width > 0. && frame.height > 0.) {
            return Some(format!("it has no size ({place})"));
        }
        let Size { width: vw, height: vh } = self.size();
        if !(vw > 0.
            && vh > 0.
            && frame.x < vw
            && frame.y < vh
            && frame.x + frame.width > 0.
            && frame.y + frame.height > 0.)
        {
            return Some(format!(
                "it is outside the {}×{} viewport ({place}); {}",
                whole(vw),
                whole(vh),
                advice.outside,
            ));
        }
        if let Some((ancestor, scrolls)) = reach.clipped_by {
            let name = ancestor
                .and_then(|j| self.property(j, PropKey::Id))
                .and_then(|v| v.as_str().map(str::to_owned))
                .filter(|s| !s.is_empty())
                .map(|s| format!("#{s}"))
                .unwrap_or_else(|| {
                    if scrolls {
                        "its scroll view".into()
                    } else {
                        "a clipping view around it".into()
                    }
                });
            return Some(format!(
                "it is clipped by {name} ({place}); {}",
                advice.clipped,
            ));
        }
        Some(format!("it is not visible ({place})"))
    }
}

pub(super) const NO_TAPS: &str =
    "it does not respond to taps; give it .onTap { … }, or tap the Button, Toggle or other control itself";
const ADVICE: Advice = Advice {
    outside: "scroll to it with --scroll or choose a larger --size",
    clipped: "scroll to it with --scroll",
};

struct Opened<'p> {
    host: Option<RefCell<&'p mut dyn LayoutHost>>,
    snapshot: Snapshot<'p, 'p>,
    focused: Option<usize>,
    reader: &'p Reader,
}

impl Elements for Opened<'_> {
    fn runtime(&self) -> &Session<'_> {
        self.snapshot.session
    }
    fn page(&self) -> &PageLayout {
        self.snapshot.layout
    }
    fn size(&self) -> Size {
        self.snapshot.viewport
    }
    fn sites(&self) -> &[Site] {
        &self.reader.sites
    }
    fn styles(&self) -> Option<&TextStyles> {
        self.reader.fonts.as_ref()
    }
    fn focused(&self) -> Option<usize> {
        self.focused
    }
    fn is_active(&self, _index: usize) -> bool {
        false
    }
    fn text(&self, index: usize) -> String {
        let session = self.runtime();
        let node = &session.instances()[index];
        if [PropKey::Binding, PropKey::Text].iter().any(|&key| self.prop(index, key).is_some_and(|prop| prop.binding.is_some())) {
            return self.page().content(session, index as u32).map(|(text, _)| text).unwrap_or_default();
        }
        let kind = Kind::from_code(node.kind).unwrap_or(Kind::Group);
        let props = node.properties.slice(session.properties()).unwrap_or_default();
        page::content(session.values(), kind, props).map(|(text, _)| text).unwrap_or_default()
    }
    fn redactor(&self) -> Redactor {
        let slots = self.secure_slots().into_iter().chain(self.reader.secrets.iter().copied());
        Redactor { typed: true, ..Redactor::from_slots(self.runtime().values(), self.runtime().state(), slots) }
    }
    fn lines(&self, index: usize, text: &str, width: f64) -> Option<(f64, usize)> {
        let item = TextItem { text, line_limit: 0, instance: index as u32 };
        self.host.as_ref()?.borrow_mut().lines(item, width, self.runtime())
    }
}

#[derive(Default)]
pub struct Reader {
    secrets: BTreeSet<usize>,
    fonts: Option<TextStyles>,
    sites: Vec<Site>,
}

impl Reader {
    pub(super) fn new(document: &Document, fonts: Option<&TextStyles>, sites: Vec<Site>) -> Self {
        Self { secrets: profile::secret_slots(document), fonts: fonts.cloned(), sites }
    }

    fn opened<'p>(&'p self, page: &'p mut Page<'_>, host: Option<&'p mut dyn LayoutHost>) -> Result<(Opened<'p>, Vec<Drawn>), String> {
        let count = page.snapshot().map_err(super::values::reason)?.session.instances().len();
        let drawn = (0..count as u32).map(|instance| Drawn {
            frame: page.inspected_frame(instance).unwrap_or_default(),
            interactive: page.answers(instance),
        });
        let drawn = drawn.collect();
        let focused = page.focused_identity();
        let snapshot = page.snapshot().map_err(super::values::reason)?;
        let focused = focused.and_then(|identity| snapshot.session.instances().iter().position(|item| item.identity == identity));
        Ok((Opened { host: host.map(RefCell::new), snapshot, focused, reader: self }, drawn))
    }

    pub fn tree(&self, page: &mut Page<'_>, host: &mut dyn LayoutHost) -> Result<String, String> {
        host.set_text_styles(self.fonts.as_ref());
        let (opened, drawn) = self.opened(page, Some(host))?;
        Ok(drawn_tree(&opened, &drawn))
    }

    pub fn visible(&self, page: &mut Page<'_>, id: &str) -> Result<Frame, String> {
        let index = page.named_instance(id).ok_or("no element has this id")? as usize;
        let (opened, drawn) = self.opened(page, None)?;
        let reach = drawn_reach(&opened, index, |i| drawn[i].frame, |_| {});
        match opened.obstacle(index, &reach, &ADVICE) {
            Some(reason) => Err(reason),
            None => reach.visible.ok_or_else(|| "it is not visible".into()),
        }
    }

    pub fn tap_point(&self, page: &mut Page<'_>, id: &str) -> Result<[f64; 2], String> {
        let visible = self.visible(page, id)?;
        let index = page.named_instance(id).ok_or("no element has this id")? as usize;
        let (opened, drawn) = self.opened(page, None)?;
        if !drawn[index].interactive && !opened.ancestors(index).any(|i| opened.flag(i, PropKey::Disabled)) {
            return Err(NO_TAPS.into());
        }
        let mut point = Point { x: visible.x + visible.width / 2., y: visible.y + visible.height / 2. };
        if opened.runtime().instances()[index].kind == NodeKind::CodeField as u8 {
            let count = opened.property(index, PropKey::Columns).and_then(|count| count.as_finite_double()).map_or(1., |count| count.max(1.));
            if CodeCells::new(drawn[index].frame, count as u8).index(point).is_none() {
                point.x += CodeCells::GAP;
            }
        }
        Ok([point.x, point.y])
    }
}
