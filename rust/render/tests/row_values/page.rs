use loom_compiler::{Options, PropKey, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    environment::Environment,
    identity::InstanceId,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
    },
    model::{SlotId, Trust, Value},
    session::{Event, HostRows, Input, ListOp, Session},
};
use std::collections::{HashMap, HashSet};

pub use loom_compiler::NodeKind;

pub struct Cells;

impl TextHost for Cells {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
        let width = (item.text.chars().count() as f64 * 7.).min(width);
        TextAnswer { size: Size { width, height: 17. }, reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    Null,
    Bool(bool),
    Int(i64),
    Double(f64),
    Text(String),
    List(Vec<Data>),
    Record(Vec<(String, Data)>),
}

impl From<bool> for Data {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<i64> for Data {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<&str> for Data {
    fn from(value: &str) -> Self {
        Self::Text(value.into())
    }
}

impl From<Vec<Data>> for Data {
    fn from(value: Vec<Data>) -> Self {
        Self::List(value)
    }
}

impl Data {
    pub fn record<const N: usize>(fields: [(&str, Data); N]) -> Self {
        Self::Record(fields.map(|(name, value)| (name.into(), value)).into())
    }

    pub fn items(&self) -> &[Data] {
        match self {
            Self::List(items) => items,
            other => panic!("{other:?}"),
        }
    }

    pub fn id(&self) -> i64 {
        let Self::Record(fields) = self else { panic!("{self:?}") };
        match fields.iter().find(|(name, _)| name == "id") {
            Some((_, Self::Int(id))) => *id,
            other => panic!("{other:?}"),
        }
    }

    fn input(&self) -> Input<'static> {
        match self {
            Self::Null => Input::Null,
            Self::Bool(value) => Input::Bool(*value),
            Self::Int(value) => Input::Int(*value),
            Self::Double(value) => Input::Double(*value),
            Self::Text(value) => Input::Text(value.clone().leak()),
            Self::List(items) => Input::List(items.iter().map(Self::input).collect::<Vec<_>>().leak()),
            Self::Record(fields) => Input::Record(inputs(fields)),
        }
    }
}

fn inputs(fields: &[(String, Data)]) -> &'static [(&'static str, Input<'static>)] {
    let fields = fields.iter().map(|(name, value)| (&*name.clone().leak(), value.input()));
    fields.collect::<Vec<_>>().leak()
}

#[derive(Clone, Debug)]
pub enum Edit {
    Insert(i64, Data),
    Update(Data, Data),
    Patch(Data, Data),
    Remove(Data),
    Move(Data, i64),
}

impl Edit {
    fn op(&self, at: Option<usize>) -> ListOp<'static> {
        match self {
            Self::Insert(to, record) => ListOp::Insert { at: *to, record: record.input() },
            Self::Update(key, record) => ListOp::Update { key: key.input(), record: record.input(), at },
            Self::Patch(key, Data::Record(fields)) => ListOp::Patch { key: key.input(), fields: inputs(fields), at },
            Self::Patch(_, other) => panic!("{other:?}"),
            Self::Remove(key) => ListOp::Remove { key: key.input(), at },
            Self::Move(key, to) => ListOp::Move { key: key.input(), to: *to, from: at },
        }
    }
}

pub fn compiled(source: &str) -> &'static [u8] {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document.encoded().unwrap().leak()
}

fn slots(document: &[u8], state: &[(&str, Data)]) -> Vec<(SlotId, Input<'static>)> {
    let document = decode(document, DecodeProfile::Bundled).unwrap();
    let slot = |name| document.slots.iter().position(|slot| document.constants.string(slot.name) == Some(name)).unwrap();
    state.iter().map(|(name, value)| (SlotId(slot(name) as u32), value.input())).collect()
}

pub struct Rows {
    pub session: Session<'static>,
    pub layout: PageLayout,
    shown: Option<u64>,
    names: HashMap<InstanceId, u64>,
    next: u64,
}

impl Rows {
    pub fn new(source: &str) -> Self {
        Self::open(compiled(source), &[])
    }

    pub fn open(document: &'static [u8], state: &[(&str, Data)]) -> Self {
        let state = slots(document, state);
        Self::with(Session::open_with_state(decode(document, DecodeProfile::Bundled).unwrap(), Trust::App, &state).unwrap())
    }

    pub fn untrusted(document: &'static [u8], state: &[(&str, Data)]) -> Self {
        Self::restricted(document, state, Environment::default()).unwrap()
    }

    pub fn limited(source: &str, limit: usize) -> Option<Self> {
        Self::restricted(compiled(source), &[], Environment::default().with_element_limit(limit).unwrap())
    }

    pub fn restricted(document: &'static [u8], state: &[(&str, Data)], environment: Environment<'static>) -> Option<Self> {
        let state = slots(document, state);
        Session::open_restricted_with_environment(document, Trust::Untrusted, &state, &[], environment).ok().map(Self::with)
    }

    fn with(session: Session<'static>) -> Self {
        let mut layout = PageLayout::default();
        layout.row_keep = Some(100.);
        let mut rows = Self { session, layout, shown: None, names: HashMap::new(), next: 0 };
        rows.flush();
        rows
    }

    fn slot(&self, name: &str) -> SlotId {
        let document = self.session.document();
        let slot = document.slots.iter().position(|slot| document.constants.string(slot.name) == Some(name));
        SlotId(slot.unwrap() as u32)
    }

    pub fn set(&mut self, name: &str, value: impl Into<Data>) {
        let slot = self.slot(name);
        self.session.step(&[Event::Set(slot, value.into().input())]).unwrap();
    }

    pub fn change<const N: usize>(&mut self, values: [(&str, Data); N]) {
        for (name, value) in values {
            self.set(name, value);
        }
        self.flush();
    }

    pub fn edit(&mut self, name: &str, edits: &[Edit]) -> bool {
        let edits: Vec<_> = edits.iter().map(|edit| (edit.clone(), None)).collect();
        self.edit_at(name, &edits)
    }

    pub fn edit_at(&mut self, name: &str, edits: &[(Edit, Option<usize>)]) -> bool {
        let ops: Vec<_> = edits.iter().map(|(edit, at)| edit.op(*at)).collect();
        self.session.apply_list_ops(self.slot(name), None, &ops).unwrap()
    }

    pub fn flush(&mut self) {
        let origins = self.session.previous_elements(self.shown);
        self.session.host_changes(self.shown);
        let mut names = HashMap::new();
        for (at, instance) in self.session.instances().iter().enumerate() {
            let origin = origins.as_ref().map_or(instance.identity, |ids| ids[at]);
            let name = self.names.get(&origin).copied().unwrap_or_else(|| {
                self.next += 1;
                self.next
            });
            assert!(names.insert(instance.identity, name).is_none());
        }
        assert_eq!(names.values().collect::<HashSet<_>>().len(), names.len());
        self.names = names;
        self.shown = Some(self.session.revision());
    }

    pub fn read(&self, name: &str) -> Data {
        self.data(self.session.state()[self.slot(name).0 as usize])
    }

    pub fn data(&self, value: Value) -> Data {
        let values = self.session.values();
        match value {
            Value::Null => Data::Null,
            Value::Bool(value) => Data::Bool(value),
            Value::Int(value) => Data::Int(value),
            Value::Double(value) => Data::Double(value),
            Value::String(_) => Data::Text(values.text(value).unwrap()),
            Value::List(range) => Data::List(values.list(range).unwrap().iter().map(|&item| self.data(item)).collect()),
            Value::Record(record) => {
                let (names, items) = values.record(record).unwrap();
                let name = |id| values.text(Value::String(id)).unwrap();
                Data::Record(names.iter().zip(items).map(|(&id, &item)| (name(id), self.data(item))).collect())
            }
            other => panic!("{other:?}"),
        }
    }

    pub fn kind(&self, at: usize) -> NodeKind {
        let kind = self.session.instances()[at].kind;
        *NodeKind::ALL.iter().find(|item| **item as u8 == kind).unwrap()
    }

    pub fn all(&self, kind: NodeKind) -> Vec<usize> {
        (0..self.session.instances().len()).filter(|&at| self.kind(at) == kind).collect()
    }

    pub fn first(&self, kind: NodeKind) -> usize {
        self.all(kind)[0]
    }

    pub fn list(&self) -> usize {
        self.first(NodeKind::ForEach)
    }

    pub fn id(&self, at: usize) -> InstanceId {
        self.session.instances()[at].identity
    }

    pub fn is_lazy(&self, list: usize) -> bool {
        self.session.lazy_rows(self.id(list)).is_some()
    }

    pub fn children(&self, parent: usize) -> Vec<usize> {
        let items = self.session.instances().iter().enumerate();
        items.filter(|(_, item)| item.parent == Some(parent as u32)).map(|(at, _)| at).collect()
    }

    pub fn within(&self, root: usize) -> Vec<usize> {
        let mut found = vec![root];
        for child in self.children(root) {
            found.extend(self.within(child));
        }
        found
    }

    pub fn name(&self, at: usize) -> u64 {
        self.names[&self.id(at)]
    }

    pub fn names(&self, list: usize) -> Vec<u64> {
        self.children(list).into_iter().map(|row| self.name(row)).collect()
    }

    pub fn row(&self, list: usize, index: u32) -> usize {
        let rows = self.children(list);
        rows.into_iter().find(|&row| self.session.instances()[row].row_index == Some(index)).unwrap()
    }

    pub fn key(&self, at: usize) -> Data {
        self.session.instances()[at].row_key.map_or(Data::Null, |key| self.data(key))
    }

    pub fn keys(&self, list: usize) -> Vec<Data> {
        self.children(list).into_iter().map(|row| self.key(row)).collect()
    }

    pub fn all_keys(&mut self, list: usize) -> Vec<Data> {
        let id = self.id(list);
        let (count, _) = self.session.lazy_rows(id).unwrap();
        self.session
            .with_row_keys(id, 0..count, |values, keys| {
                keys.iter().map(|&key| Data::Text(values.text(key).unwrap())).collect()
            })
            .unwrap()
    }

    pub fn locals(&self, at: usize) -> Vec<Data> {
        self.session.instance_locals(at as u32).unwrap().iter().map(|&value| self.data(value)).collect()
    }

    fn property(&self, at: usize, key: PropKey) -> Option<loom_runtime::session::EvaluatedProperty> {
        let properties = self.session.instances()[at].properties.slice(self.session.properties()).unwrap();
        properties.iter().find(|property| property.key == key as u16).copied()
    }

    pub fn text(&self, at: usize) -> String {
        match self.property(at, PropKey::Text).map(|property| self.data(property.value)) {
            Some(Data::Text(text)) => text,
            Some(other) => panic!("{other:?}"),
            None => String::new(),
        }
    }

    pub fn is_hidden(&self, at: usize) -> bool {
        self.property(at, PropKey::Hidden).is_some_and(|property| self.data(property.value) == Data::Bool(true))
    }

    pub fn has_tap(&self, at: usize) -> bool {
        self.property(at, PropKey::OnTap).is_some_and(|property| property.action.is_some())
    }

    pub fn tap(&mut self, at: usize) {
        self.session.step(&[Event::Activate { instance: at as u32, property: PropKey::OnTap as u16 }]).unwrap();
    }

    pub fn texts(&self, root: usize) -> Vec<String> {
        self.within(root).into_iter().filter(|&at| self.kind(at) == NodeKind::Text).map(|at| self.text(at)).collect()
    }

    pub fn count(&self, list: usize) -> u32 {
        self.session.lazy_rows(self.id(list)).unwrap().0
    }

    pub fn built(&self, list: usize) -> Vec<u32> {
        self.children(list).into_iter().map(|row| self.session.instances()[row].row_index.unwrap()).collect()
    }

    pub fn show(&mut self, list: usize, rows: impl IntoIterator<Item = u32>) {
        let node = self.session.instances()[list].node.0;
        let rows = HostRows::sparse(node, rows.into_iter().collect()).unwrap();
        let id = self.id(list);
        self.session.step(&[Event::RowsWith(id, rows.range, &rows.retained)]).unwrap();
        self.flush();
    }

    pub fn build(&mut self, list: usize, index: u32) {
        let mut rows = self.built(list);
        if !rows.contains(&index) {
            rows.push(index);
            self.show(list, rows);
        }
    }

    pub fn release(&mut self, list: usize, index: u32) {
        let rows = self.built(list);
        if rows.contains(&index) {
            self.show(list, rows.into_iter().filter(|&row| row != index));
        }
    }

    pub fn build_all(&mut self) {
        loop {
            let lists = self.all(NodeKind::ForEach).into_iter();
            let Some(list) = lists.filter(|&list| self.is_lazy(list)).find(|&list| self.built(list).len() < self.count(list) as usize) else { break };
            self.show(list, 0..self.count(list));
        }
    }

    pub fn move_row(&mut self, list: usize, from: u32, to: u32, held: bool) {
        let id = self.id(list);
        self.session.step(&[Event::Reorder { instance: list as u32, from, to }]).unwrap();
        if !held {
            self.session.release_display_order(id);
        }
        self.flush();
    }

    pub fn drop_row(&mut self, list: usize, from: i64, to: i64) {
        let arguments = [Input::Int(from), Input::Int(to)];
        self.session.step(&[Event::ActivateWith { instance: list as u32, property: PropKey::OnMove as u16, arguments: &arguments }]).unwrap();
    }

    pub fn call(&mut self, handler: &str) {
        self.session.step(&[Event::Handler(handler, &[])]).unwrap();
        self.flush();
    }

    pub fn refresh(&mut self) {
        self.session.step(&[Event::Refresh]).unwrap();
        self.flush();
    }

    pub fn translate(&mut self, strings: &[(&'static str, &'static str)]) {
        self.session.refresh_environment(Environment::new(strings, &[]).unwrap()).unwrap();
        self.flush();
    }

    pub fn is_ordered(&self, list: usize) -> bool {
        self.session.display_order(self.id(list)).is_some()
    }

    pub fn lay_out(&mut self, width: f64, height: f64) {
        self.layout.show(&mut self.session, &mut Cells, Size { width, height }).unwrap();
        self.flush();
    }

    pub fn places(&self) -> Vec<String> {
        let place = |at: usize| {
            let frame = self.layout.layout.tree.n(self.layout.element(at)?).frame;
            Some(format!("{} {frame:?}", self.text(at)))
        };
        self.within(0).into_iter().filter_map(place).collect()
    }

    pub fn describe(&self) -> Vec<String> {
        let line = |at| format!("{} {:?} {}", self.kind(at).name(), self.key(at), self.text(at));
        self.within(0).into_iter().map(line).collect()
    }
}

pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    fn even(&mut self, count: u64) -> usize {
        let mut wide = u128::from(self.next()) * u128::from(count);
        while (wide as u64) < count.wrapping_neg() % count {
            wide = u128::from(self.next()) * u128::from(count);
        }
        (wide >> 64) as usize
    }

    pub fn shuffled<T: Clone>(&mut self, items: &[T]) -> Vec<T> {
        let mut items = items.to_vec();
        for at in 0..items.len().saturating_sub(1) {
            let other = at + self.even((items.len() - at) as u64);
            items.swap(at, other);
        }
        items
    }
}
