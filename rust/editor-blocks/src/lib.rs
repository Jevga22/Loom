//! The document of the block editor and the places in it. Every position counts UTF-16 units over the
//! whole document, as `nodeStart`, `textStart` and `textLength` of the Swift editor do.
#![forbid(unsafe_code)]

mod answer;
mod clipboard;
mod compose;
mod editor;
mod format;
mod keys;
mod media;
mod model;
mod navigate;
mod numbers;
mod places;
mod positions;
mod repair;
mod runs;
mod tables;
mod tree;
mod typing;

pub use answer::Answer;
pub use clipboard::{Clip, ClipMedia};
pub use editor::{Command, Editor};
pub use format::Target;
pub use navigate::{Movement, Offer, Vertical};
pub use tables::{TableAction, TableColumns, TableSelection};

pub use model::{
    Alignment, Block, BlockId, ButtonAlignment, Cell, Color, Direction, Document, Group, GroupKind, Kind, List, Marker,
    Media, MediaKind, Paragraph, ParagraphFormat, Row, Run, Style, Table, VerticalAlignment,
};
pub use numbers::{Attribute, EmptyTexts, Numbers};
pub use places::BlockPlacement;
pub use positions::{Field, Region, length};
