//! What the app gives together with the number of an attribute, so that Rust never asks it in the middle of a
//! step. A number holds only what a person chose. What the place of the text gives is not in it: the size,
//! family and weight of a heading, the slant of a pull quote, the bold of a table's header. So a change of
//! paragraph style changes no number.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attribute {
    pub indivisible: bool,
    pub code: bool,
    pub link: u32,
    pub next: u32,
    pub without_link: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EmptyTexts {
    pub paragraph: u32,
    pub code: u32,
    pub quote: u32,
    pub author: u32,
    pub caption: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Numbers {
    attributes: HashMap<u32, Attribute>,
    pub empty: EmptyTexts,
}

impl Numbers {
    pub fn register(&mut self, number: u32, attribute: Attribute) {
        self.attributes.insert(number, attribute);
    }

    pub fn remove(&mut self, number: u32) {
        self.attributes.remove(&number);
    }

    pub fn attribute(&self, number: u32) -> Attribute {
        let unknown = Attribute { next: number, without_link: number, ..Attribute::default() };
        self.attributes.get(&number).copied().unwrap_or(unknown)
    }
}
