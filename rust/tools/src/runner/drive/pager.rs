use crate::runner::elements::Elements;
use crate::{Value, runner::Screen};
use loom_compiler::PropKey;
use loom_runtime::{controls::paging, identity::InstanceId, layout::tree::bit};

const REST_MILLIS: f64 = 250.;

pub(in crate::runner) struct Turn {
    at: usize,
    pager: InstanceId,
    pub due: f64,
}

struct Place {
    selected: usize,
    offset: f64,
    width: f64,
    mirrored: bool,
}

impl Place {
    fn position(&self) -> f64 {
        self.selected as f64 - self.offset / self.width
    }

    fn distance(&self, offset: f64) -> f64 {
        if self.mirrored { offset - self.offset } else { self.offset - offset }
    }
}

impl Screen<'_> {
    fn pager_place(&mut self, i: usize) -> Option<(Place, usize)> {
        let e = self.viewport.page.element(i)?;
        let tree = &mut self.viewport.page.layout.tree;
        let count = tree.laid(e).len();
        let selected = tree.selected_page(e);
        let state = tree.scroll(e)?;
        let width = state.content.width / count.max(1) as f64;
        let mirrored = tree.n(e).has(bit::RTL);
        (width > 0.).then_some((Place { selected, offset: state.pager_offset, width, mirrored }, count))
    }

    pub(super) fn turn_pager(&mut self, i: usize, distance: f64) -> Result<(), String> {
        let Some((place, count)) = self.pager_place(i) else {
            return Ok(());
        };
        let delta = if place.mirrored { distance } else { -distance };
        let offset = paging::offset(place.offset, delta, place.selected as i64, count as i64, place.width);
        let pager = self.runtime.instances()[i].identity;
        self.viewport.scroll(i, place.distance(offset));
        self.layout()?;
        let Some(i) = self.follow(i, pager) else {
            return Ok(());
        };
        self.turn = Some(Turn {
            at: i,
            pager,
            due: self.seconds() * 1000. + REST_MILLIS,
        });
        let position = Place { offset, ..place }.position();
        self.report_page(i, Value::Double(position), false)
    }

    pub(in crate::runner) fn rest_pager(&mut self, turn: Turn) -> Result<(), String> {
        let Some(i) = self.follow(turn.at, turn.pager) else {
            return Ok(());
        };
        let Some((place, _)) = self.pager_place(i) else {
            return Ok(());
        };
        let target = paging::target(place.selected as i64, place.offset, place.width, 0.);
        self.viewport.scroll(i, place.distance(0.));
        if target != place.selected as i64 {
            self.enter(i, PropKey::Binding, Value::Int(target))?;
        }
        if let Some(i) = self.follow(i, turn.pager) {
            self.report_page(i, Value::Int(target), true)?;
        }
        self.layout()
    }

    fn report_page(&mut self, i: usize, position: Value, animated: bool) -> Result<(), String> {
        match self.prop(i, PropKey::OnPage).and_then(|property| property.action) {
            Some(_) => self.activate(i, PropKey::OnPage, &[position, Value::Bool(animated)]),
            None => Ok(()),
        }
    }
}
