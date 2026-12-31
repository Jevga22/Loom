use std::borrow::Cow;
use super::page::{BINDING, ID};
use crate::{controls::field_label::SECRET_FIELD, identity::InstanceId, model::Value, session::EvaluatedProperty, values::Values};

const ON_CHANGE: u16 = 36;

#[derive(PartialEq)]
pub struct Draft {
    pub field: DraftField,
    pub text: String,
    pub search_binding: Option<String>,
    pub search_binding_stale: bool,
}

#[derive(PartialEq)]
pub enum DraftField<Name = String> {
    Named(Name),
    Nameless(InstanceId),
    Private(InstanceId, Name),
}

fn name<'a>(values: Values<'a>, value: Value) -> Option<Cow<'a, str>> {
    let text = match value {
        Value::String(id) => Cow::Borrowed(values.string(id).ok()?),
        _ => Cow::Owned(values.text(value).ok()?),
    };
    (!text.is_empty()).then_some(text)
}

impl DraftField {
    pub(crate) fn secret_name<'a>(values: Values<'a>, props: &[EvaluatedProperty]) -> Option<Cow<'a, str>> {
        let named = props.iter().rev().find(|p| p.key == SECRET_FIELD && p.action.is_none())?;
        name(values, named.value)
    }

    pub(super) fn key<'a>(values: Values<'a>, identity: InstanceId, props: &[EvaluatedProperty]) -> DraftField<Cow<'a, str>> {
        match Self::secret_name(values, props) {
            Some(name) => DraftField::Private(identity, name),
            None => Self::open_key(values, identity, props),
        }
    }

    pub(super) fn open_key<'a>(values: Values<'a>, identity: InstanceId, props: &[EvaluatedProperty]) -> DraftField<Cow<'a, str>> {
        let mut id = None;
        let mut kept = false;
        for prop in props.iter().rev() {
            match prop.key {
                ID if id.is_none() => id = Some(prop.value),
                BINDING if prop.binding.is_some() => kept = true,
                ON_CHANGE if prop.action.is_some() => kept = true,
                SECRET_FIELD if prop.action.is_some() => kept = true,
                _ => {}
            }
        }
        if !kept && let Some(label) = id.and_then(|value| name(values, value)) {
            DraftField::Named(label)
        } else {
            DraftField::Nameless(identity)
        }
    }

    pub fn of(values: Values<'_>, identity: InstanceId, props: &[EvaluatedProperty]) -> Self {
        match Self::key(values, identity, props) {
            DraftField::Named(name) => Self::Named(name.into_owned()),
            DraftField::Nameless(id) => Self::Nameless(id),
            DraftField::Private(id, name) => Self::Private(id, name.into_owned()),
        }
    }

    pub(super) fn matches(&self, key: &DraftField<Cow<'_, str>>) -> bool {
        match (self, key) {
            (Self::Named(a), DraftField::Named(b)) => a == b,
            (Self::Nameless(a), DraftField::Nameless(b)) => a == b,
            (Self::Private(i, a), DraftField::Private(j, b)) => i == j && a == b,
            _ => false,
        }
    }
}
