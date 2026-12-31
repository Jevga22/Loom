use super::{Page, Surface};
use crate::{
    access::{self, AccessHost},
    controls::{
        Point,
        characters::Characters,
        hit::HitWalk,
        input_keys::{digit, navigation},
        keyboard::{COMMAND, CONTROL, SHIFT},
        pickers::{TimeKey, TimePicker, TimeValue, time_key},
        typing::{Outcome, Report, Typed},
    },
    identity::InstanceId,
    layout::{page::TextHost, tree::Kind},
    model::Frame,
    session::{Event, Session},
    values::{Error, Result},
};

const ON_CHANGE: u16 = 36;
const BINDING: u16 = 37;

pub struct TimeState {
    pub fields: Vec<(i64, Frame)>,
    pub focused: Option<usize>,
}

impl Page<'_> {
    fn hosted_time(&mut self, id: InstanceId) -> Option<u32> {
        self.layout.ensure_by_identity();
        let instance = self.layout.instance_of(self.layout.live(id)?);
        (self.host_holds_focus() && self.is_time(instance)).then_some(instance)
    }

    pub fn time_state(&mut self, id: InstanceId, host: &mut impl TextHost) -> Result<Option<TimeState>> {
        let Some(instance) = self.hosted_time(id) else { return Ok(None) };
        let Some(layout) = access::time_layout(&self.session, &self.layout, instance, host)? else { return Ok(None) };
        let values = access::shown_time(&self.session, instance)?.fields();
        Ok(Some(TimeState {
            fields: values.zip(layout.fields).collect(),
            focused: self.layout.time_field(instance).filter(|_| self.focus() == Some(instance)),
        }))
    }

    pub fn time_field_at(&mut self, id: InstanceId, point: Point, host: &mut impl TextHost) -> Result<Option<Option<usize>>> {
        let Some(instance) = self.hosted_time(id) else { return Ok(None) };
        if !self.tab_visible(instance) {
            return Ok(Some(None));
        }
        let layout = access::time_layout(&self.session, &self.layout, instance, host)?;
        Ok(Some(layout.and_then(|layout| layout.field(point))))
    }

    pub fn step_time(
        &mut self,
        id: InstanceId,
        field: usize,
        up: bool,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
    ) -> Result<bool> {
        self.session.step(&[])?;
        Session::project_with(self, |page| &mut page.session, |page| {
            page.catch_up(surface, host)?;
            let Some(instance) = page.hosted_time(id).filter(|&instance| page.tab_visible(instance)) else { return Ok(false) };
            let Some(time) = page.stepped_time(instance, field, up)? else { return Ok(false) };
            page.commit_time(instance, time, surface, host)?;
            Ok(true)
        })
    }

    fn stepped_time(&mut self, instance: u32, field: usize, up: bool) -> Result<Option<TimeValue>> {
        let busy = self.is_busy(instance)?;
        let shown = access::shown_time(&self.session, instance)?;
        let mut idle = TimePicker::default();
        let is_edited = self.layout.time_field(instance).is_some();
        let picker = match self.layout.time_entry() {
            Some(entry) if is_edited => entry,
            _ => &mut idle,
        };
        picker.show(shown);
        Ok(picker.step(field, up, busy, true))
    }

    fn is_busy(&self, instance: u32) -> Result<bool> {
        let targets = self.interaction.as_ref().ok_or(Error::PageFault)?.view.targets();
        Ok(targets.get(instance as usize).is_some_and(|target| target.control.busy))
    }

    pub fn types_time(&self) -> bool {
        self.focus().is_some_and(|instance| self.layout.time_field(instance).is_some())
    }

    pub fn time_frame(&mut self) -> Option<Frame> {
        let instance = self.focus().filter(|&instance| self.layout.time_field(instance).is_some())?;
        Some(self.control_frame(instance).unwrap_or_default())
    }

    pub(super) fn is_time(&self, instance: u32) -> bool {
        self.session.instances().get(instance as usize).is_some_and(|node| node.kind == Kind::TimePicker as u8)
    }

    pub(super) fn time_part(
        &mut self,
        instance: u32,
        point: Point,
        host: &mut impl TextHost,
    ) -> Result<Option<usize>> {
        let state = self.interaction.as_mut().ok_or(Error::PageFault)?;
        let scene = state.view.scene().ok_or(Error::PageFault)?;
        if scene.targets.get(instance as usize).is_none_or(|target| target.control.disabled) {
            return Ok(None);
        }
        let Some(point) = HitWalk::default().local_point(&scene.tree, scene.root, instance, point) else {
            return Ok(None);
        };
        Ok(access::time_layout(&self.session, &self.layout, instance, host)?.and_then(|layout| layout.field(point)))
    }

    pub(super) fn aim_time(
        &mut self,
        part: usize,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
    ) -> Result<Outcome<'static>> {
        if self.layout.time_entry().is_some_and(|entry| entry.select(part)) {
            self.show_time(surface, host)?;
        }
        Ok(Outcome { handled: true, ..Outcome::default() })
    }

    pub(super) fn type_time(
        &mut self,
        instance: u32,
        input: Typed<'_>,
        rules: &impl Characters,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
    ) -> Result<Outcome<'static>> {
        let busy = self.is_busy(instance)?;
        let host_holds = self.host_holds_focus();
        let mut outcome = Outcome::default();
        let Some(entry) = self.layout.time_entry() else { return Ok(outcome) };
        let typed = match input {
            Typed::Key { code, flags, .. } if navigation(code) != Some("escape") && flags & (COMMAND | CONTROL) != 0 => None,
            Typed::Key { code, flags, .. } if digit(code).is_none() || host_holds => {
                match time_key(code, flags & SHIFT != 0, busy, true) {
                    TimeKey::Digit(digit) => entry.type_digit(digit, busy, true),
                    TimeKey::Move(right) => {
                        outcome.handled = true;
                        if entry.select(entry.neighbor(right)) {
                            self.show_time(surface, host)?;
                        }
                        None
                    }
                    TimeKey::Leave => {
                        self.move_focus(None, surface, host)?;
                        (outcome.handled, outcome.left) = (true, true);
                        None
                    }
                    TimeKey::Ignore => None,
                }
            }
            Typed::Select([field, _]) if host_holds && entry.time.field(field).is_some() => {
                return self.aim_time(field, surface, host);
            }
            Typed::Text(text) | Typed::Paste(text) => entry.type_text(text, busy, true, rules).map_err(|_| Error::InvalidReference)?,
            _ => None,
        };
        let Some(time) = typed else { return Ok(outcome) };
        outcome.handled = true;
        outcome.reports.push((instance as usize, Report::Time(time)));
        if !self.reports_edits {
            self.commit_time(instance, time, surface, host)?;
        }
        Ok(outcome)
    }

    fn commit_time(
        &mut self,
        instance: u32,
        time: TimeValue,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
    ) -> Result<()> {
        let state = self.interaction.as_mut().ok_or(Error::PageFault)?;
        let captured = state.controls.capture(&mut self.session);
        let identity = self.session.instances()[instance as usize].identity;
        self.change_time(instance, time)?;
        let stays = self.session.instances().get(instance as usize).is_some_and(|node| node.identity == identity);
        if !self.host_holds_focus() && stays && access::shown_time(&self.session, instance)? != time {
            self.host_changed = true;
            return Ok(());
        }
        self.present_with_field(surface, host, false, None, Some(captured))?;
        self.leave_unseen_focus(host)
    }

    fn change_time(&mut self, instance: u32, time: TimeValue) -> Result<()> {
        let node = self.session.instances().get(instance as usize).ok_or(Error::InvalidReference)?;
        let props = node.properties.slice(self.session.properties()).ok_or(Error::InvalidReference)?;
        let binding = props.iter().find(|p| p.key == BINDING).and_then(|p| p.binding);
        let changes = props.iter().any(|p| p.key == ON_CHANGE && p.action.is_some());
        time.with_record(|value| {
            let value = [value];
            let set = binding.map(|slot| Event::Set(slot, value[0]));
            let change = changes.then_some(Event::ActivateWith { instance, property: ON_CHANGE, arguments: &value });
            let events: Vec<_> = set.into_iter().chain(change).collect();
            if events.is_empty() {
                return Ok(());
            }
            self.session.step_with_more(&mut self.layout, &events).map(|_| ())
        })
    }

    fn show_time(&mut self, surface: Surface, host: &mut (impl TextHost + AccessHost)) -> Result<()> {
        self.layout.redraw();
        let state = self.interaction.as_ref();
        let captured = state.map(|state| state.controls.capture_instances(self.session.instances()));
        self.present_with_field(surface, host, false, None, captured)
    }
}
