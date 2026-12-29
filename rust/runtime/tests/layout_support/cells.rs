use loom_runtime::layout::{
    box_model::Size,
    engine::TextAnswer,
    page::{TextHost, TextItem},
};

pub struct Cells;

impl TextHost for Cells {
    fn text(&mut self, item: TextItem<'_>, limit: f64) -> TextAnswer {
        let width = item.text.chars().count() as f64 * 7.0;
        let size = if width > limit && limit > 0.0 {
            Size { width: limit, height: 16.0 * (width / limit).ceil() }
        } else {
            Size { width, height: 16.0 }
        };
        TextAnswer { size, reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size { width: 20.0, height: 20.0 }
    }
}
