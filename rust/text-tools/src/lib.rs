#![forbid(unsafe_code)]

mod changes;
mod edits;
mod field_runs;
mod letters;
mod links;
mod markdown;
mod text_links;
mod unicode;

pub use changes::{
    Kind, Pairs, Run, Window, clusters, composed_sequence, composed_starts, is_space_unit, kind, pairs, pairs_in, seam,
    unit_window, window, word_seam,
};
pub use edits::{TextEdits, TextMark};
pub use field_runs::{FieldRun, FieldTextRuns, Position, WordPart, WordRun, without_spaces};
pub use links::{has_complete_tail, links};
pub use markdown::{
    Link, Mark, Markdown, MarkdownSearch, Template, Unit, each_mark_with_edges, each_run, marks, needs_parsing, parse,
    parse_marked, parse_marked_text, single_bold,
};
pub use text_links::{LinkKinds, may_hold_links, text_links};
pub use unicode::is_word_scalar;
