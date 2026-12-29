use crate::{Block, Error, Reader, Rule, SignedLimits, read};
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub start: usize,
    pub end: usize,
    pub size: usize,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Default)]
pub(crate) struct Notes(Mutex<(Vec<Place>, Option<usize>)>);

impl Notes {
    fn open(&self) -> MutexGuard<'_, (Vec<Place>, Option<usize>)> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn place(&self, start: usize, end: usize, size: usize) -> usize {
        let mut notes = self.open();
        notes.0.push(Place {
            start,
            end,
            size,
            rules: Vec::new(),
        });
        notes.0.len() - 1
    }

    pub(crate) fn miss(&self, at: usize) {
        self.open().1 = Some(at)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Lent<'a> {
    pub(crate) notes: &'a Notes,
    pub(crate) place: usize,
    pub(crate) words: usize,
}

impl Lent<'_> {
    pub(crate) fn record(self, rule: Rule) -> bool {
        if let Some(place) = self.notes.open().0.get_mut(self.place) {
            place.rules.push(rule)
        }
        true
    }
}

#[derive(Debug)]
pub(crate) struct Window {
    pub(crate) start: usize,
    pub(crate) bytes: Vec<u8>,
}

pub enum Step {
    Need(u64, u64),
    Done(Vec<u32>, Vec<Block>),
}

pub struct Walk {
    base: u64,
    total: usize,
    limits: SignedLimits,
    windows: Vec<Window>,
    asked: Option<(usize, usize)>,
    steps: usize,
}

impl Walk {
    pub const WINDOW: usize = 64 << 10;

    pub fn new(base: u64, total: usize, limits: SignedLimits) -> Option<Self> {
        base.checked_add(u64::try_from(total).ok()?)?;
        Some(Self {
            base,
            total,
            limits,
            windows: Vec::new(),
            asked: None,
            steps: 0,
        })
    }

    pub fn steps(&self) -> usize {
        self.steps
    }

    pub fn kept_bytes(&self) -> usize {
        self.windows.iter().map(|w| w.bytes.len()).sum()
    }

    pub fn step(&mut self, window: &[u8]) -> Result<Step, Error> {
        match self.asked.take() {
            Some((start, end)) if window.len() == end - start => match self.windows.last_mut() {
                Some(last) if last.start + last.bytes.len() == start => {
                    last.bytes.extend_from_slice(window)
                }
                _ => self.windows.push(Window {
                    start,
                    bytes: window.to_vec(),
                }),
            },
            None if window.is_empty() => {}
            _ => return Err(Error::Malformed),
        }
        self.steps += 1;
        let notes = Notes::default();
        let answer = read(Reader::lent(&self.windows, self.total, &notes), self.limits);
        let missing = notes.open().1;
        match (answer, missing) {
            (_, Some(at)) => {
                let end = at + Self::WINDOW.min(self.total - at);
                self.asked = Some((at, end));
                Ok(Step::Need(self.base + at as u64, self.base + end as u64))
            }
            (Ok(model), None) => {
                let places = std::mem::take(&mut notes.open().0);
                let (table, blocks) = model.lent(places, self.base);
                Ok(Step::Done(table, blocks))
            }
            (Err(error), None) => Err(error),
        }
    }
}
