use super::{Fixed, InstanceId, Kind, Meta, PageLayout, SIZE, Session, Trust, Value, compile};

const JOURNEY: [usize; 8] = [0, 137, 1000, 7600, 3311, 3290, 911, 0];

#[derive(Debug, Clone, Copy, PartialEq)]
enum ListKind {
    List,
    Horizontal,
    Cells,
}
use ListKind::*;
const LINES: [ListKind; 3] = [List, Horizontal, Cells];

fn margin_page(shape: ListKind, meta: &str, change: Option<(&str, Meta)>) -> Vec<u8> {
    let source = match shape {
        List => {
            "ScrollView { List(spacing: 0) { for i in range(400) key i { Rect().frame(height: 20).fillWidth() } } }.fillWidth().fillHeight()"
        }
        Horizontal => {
            "ScrollView(.horizontal) { List(.horizontal, spacing: 0) { for i in range(400) key i { Rect().frame(width: 20, height: 40) } } }.fillWidth().fillHeight()"
        }
        Cells => {
            "ScrollView { LazyGrid(columns: 4, spacing: 0, rowSpacing: 0, cellHeight: 20) { for i in range(1600) key i { Rect().fillWidth() } } }.fillWidth().fillHeight()"
        }
    };
    compile(&format!("{meta}\n{source}"), change)
}

struct MarginList<'a> {
    page: PageLayout,
    session: Session<'a>,
    rows: u32,
    columns: usize,
}

impl<'a> MarginList<'a> {
    fn open(shape: ListKind, bytes: &'a [u8]) -> Self {
        let mut session = Session::open_restricted(bytes, Trust::Untrusted, &[], &[]).unwrap();
        let mut page = PageLayout::default();
        page.layout.scale = 2.;
        page.show(&mut session, &mut Fixed, SIZE).unwrap();
        let i = session.instances().iter().position(|i| session.lazy_rows(i.identity).is_some()).unwrap();
        let rows = page.element(i).unwrap();
        Self { page, session, rows, columns: if shape == Cells { 4 } else { 1 } }
    }

    fn lines(&self) -> Vec<usize> {
        self.page
            .layout
            .tree
            .children(self.rows)
            .iter()
            .step_by(self.columns)
            .map(|&row| {
                let at = self.page.instance(row).unwrap();
                let Some(Value::Int(index)) = self.session.instance_locals(at).unwrap().last() else {
                    panic!("missing row index")
                };
                *index as usize / self.columns
            })
            .collect()
    }

    fn identities(&self) -> Vec<InstanceId> {
        self.page
            .layout
            .tree
            .children(self.rows)
            .iter()
            .map(|&e| self.session.instances()[self.page.instance(e).unwrap() as usize].identity)
            .collect()
    }

    fn scroll_to(&mut self, offset: usize) -> Vec<usize> {
        let scroll = self.page.root();
        let tree = &mut self.page.layout.tree;
        let horizontal = tree.n(scroll).kind == Kind::HScroll;
        let point = &mut tree.own_scroll(scroll).offset;
        if horizontal {
            point.x = offset as f64;
        } else {
            point.y = offset as f64;
        }
        self.page.show(&mut self.session, &mut Fixed, SIZE).unwrap();
        self.lines()
    }
}

fn lines(shape: ListKind, meta: &str) -> Vec<usize> {
    MarginList::open(shape, &margin_page(shape, meta, None)).lines()
}

#[test]
fn default_margins_create_and_release_the_same_rows() {
    for shape in LINES {
        let bytes = margin_page(shape, "", None);
        let mut s = MarginList::open(shape, &bytes);
        assert_eq!(s.lines(), Vec::from_iter(0..=30));
        assert_eq!(s.scroll_to(1000), Vec::from_iter((20..=30).chain(40..=80)));
        assert_eq!(s.scroll_to(1600), Vec::from_iter(50..=110));
        assert_eq!(s.scroll_to(1000), Vec::from_iter(40..=100));
    }
}

#[test]
fn the_document_sets_the_margin() {
    for shape in LINES {
        for (margin, last) in [("0.25", 25), ("0.5", 30), ("1", 40), ("3", 80)] {
            let actual = lines(shape, &format!("meta lazyMargin = {margin}"));
            assert_eq!(actual, Vec::from_iter(0..=last), "{shape:?} {margin}");
        }
    }
    assert_eq!(
        MarginList::open(List, &margin_page(List, "meta lazyMargin = 1", None)).scroll_to(4000),
        Vec::from_iter(180..=240)
    );
}

#[test]
fn grid_margin_wins_only_in_grids() {
    let both = "meta lazyMargin = 0.25\nmeta lazyGridMargin = 3";
    let grid = "meta lazyGridMargin = 0.25";
    assert_eq!(lines(Cells, both), Vec::from_iter(0..=80));
    assert_eq!(lines(Cells, grid), Vec::from_iter(0..=25));
    for shape in [List, Horizontal] {
        assert_eq!(lines(shape, both), Vec::from_iter(0..=25));
        assert_eq!(lines(shape, grid), Vec::from_iter(0..=30));
    }
}

#[test]
fn zero_still_keeps_a_quarter_viewport() {
    for shape in LINES {
        assert_eq!(lines(shape, "meta lazyMargin = 0"), Vec::from_iter(0..=25));
    }
}

#[test]
fn every_visible_line_exists_in_order_in_both_directions() {
    for shape in LINES {
        for margin in ["0", "0.25", "3"] {
            let bytes = margin_page(shape, &format!("meta lazyMargin = {margin}"), None);
            let mut s = MarginList::open(shape, &bytes);
            for y in JOURNEY {
                let lines = s.scroll_to(y);
                let mut visible = y / 20..(y + 400).div_ceil(20).min(400);
                assert!(visible.all(|i| lines.contains(&i)), "{shape:?} {margin} {y}");
                assert!(lines.is_sorted());
            }
        }
    }
}

#[test]
fn idle_and_small_steps_keep_prefetched_rows() {
    for shape in LINES {
        for margin in ["0", "0.25", "1", "3"] {
            let bytes = margin_page(shape, &format!("meta lazyMargin = {margin}"), None);
            let mut s = MarginList::open(shape, &bytes);
            for y in JOURNEY {
                let lines = s.scroll_to(y);
                let ids = s.identities();
                let revision = s.session.revision();
                assert_eq!(s.scroll_to(y), lines);
                assert_eq!(s.identities(), ids);
                assert_eq!(s.session.revision(), revision);
            }
            let before = s.identities();
            s.scroll_to(40);
            s.scroll_to(0);
            let after = s.identities();
            assert!(before.iter().all(|i| after.contains(i)));
        }
    }
}

#[test]
fn invalid_margins_fall_back_to_the_default() {
    for value in [
        Meta::Double(f64::NAN),
        Meta::Double(f64::INFINITY),
        Meta::Double(-0.5),
        Meta::String("wide".into()),
        Meta::Null,
    ] {
        for (shape, name) in [(List, "lazyMargin"), (Cells, "lazyMargin"), (Cells, "lazyGridMargin")] {
            assert_eq!(
                MarginList::open(shape, &margin_page(shape, "", Some((name, value.clone())))).lines(),
                Vec::from_iter(0..=30),
                "{shape:?} {name} {value:?}"
            );
        }
    }
}
