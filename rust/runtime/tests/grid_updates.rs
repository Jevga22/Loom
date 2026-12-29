#![forbid(unsafe_code)]

#[path = "layout_support/cells.rs"]
mod cells;
pub mod layout_support;

use cells::Cells;
use layout_support::{all, bytes, hosted, named, open, page, place_host};
use loom_runtime::{
    identity::InstanceId,
    layout::{box_model::Size, page::PageLayout, rows::Rows},
    model::{Frame, SlotId, Trust},
    page::Page,
    session::{Event, HostRows, Input, ListOp, RowFacts, Session},
};

const VIEWPORT: Size = Size { width: 320.0, height: 480.0 };

type Cell = [(&'static str, Input<'static>); 3];

fn cell(id: i64, height: f64, head: bool) -> Cell {
    [("id", Input::Int(id)), ("h", Input::Double(height)), ("head", Input::Bool(head))]
}

fn cells(count: i64) -> Vec<Cell> {
    (0..count).map(|i| cell(i, 50.0, false)).collect()
}

fn records(items: &[Cell]) -> Vec<Input<'_>> {
    items.iter().map(|r| Input::Record(r)).collect()
}

struct Grid {
    page: Box<Page<'static>>,
    list: InstanceId,
    node: u32,
}

impl Grid {
    fn new(code: &str, slot: u32, items: &[Cell], trust: Trust) -> Self {
        let mut grid = Self::initial(code, &[(SlotId(slot), Input::List(&records(items)))], trust);
        grid.realize();
        grid
    }

    fn initial(code: &str, state: &[(SlotId, Input<'_>)], trust: Trust) -> Self {
        let page = hosted(&bytes(code), state, trust);
        let session = page.session();
        let item = session.instances().iter().find(|i| session.lazy_rows(i.identity).is_some()).unwrap();
        let (list, node) = (item.identity, item.node.0);
        Self { page, list, node }
    }

    fn realize(&mut self) {
        let (count, _) = self.page.session().lazy_rows(self.list).unwrap();
        self.window(0..count);
    }

    fn window(&mut self, indices: impl Iterator<Item = u32>) {
        let rows = HostRows::sparse(self.node, indices.collect()).unwrap();
        self.page.project_changes(vec![rows], Some(self.list)).unwrap();
        self.layout();
    }

    fn layout(&mut self) {
        let session = self.page.session();
        let (_, range) = session.lazy_rows(self.list).unwrap();
        let retained = session.retained_rows(self.list).unwrap_or_default().to_vec();
        self.page.set_host_rows(vec![HostRows { node: self.node, range, retained }]);
        place_host(&mut self.page, &mut Cells, VIEWPORT);
    }

    fn view(&self) -> &PageLayout {
        self.page.snapshot().unwrap().layout
    }

    fn element(&self) -> u32 {
        let at = self.page.session().instances().iter().position(|i| i.identity == self.list).unwrap();
        self.view().element(at).unwrap()
    }

    fn rows(&self) -> &Rows {
        self.view().layout.tree.rows(self.element())
    }

    fn facts(&mut self) -> &RowFacts {
        self.page.host_row_facts(self.list).unwrap()
    }

    fn send(&mut self, event: Event<'_>) {
        self.page.with_session(|s| s.step(&[event])).unwrap();
    }

    fn replace(&mut self, items: &[Cell]) {
        self.send(Event::Set(SlotId(0), Input::List(&records(items))));
    }

    fn apply(&mut self, ops: &[ListOp<'_>]) {
        assert!(self.page.with_session(|s| s.apply_list_ops(SlotId(0), None, ops)).unwrap());
    }

    fn edit(&mut self, op: ListOp<'_>) {
        self.apply(&[op]);
        self.layout();
    }

    fn frame(&self, index: usize) -> Frame {
        let tree = &self.view().layout.tree;
        let mut e = self.rows().elements[index];
        while tree.n(e).kind.transparent() {
            e = tree.children(e)[0];
        }
        tree.n(e).frame
    }

    fn frames(&self) -> Vec<Frame> {
        (0..self.rows().count()).map(|i| self.frame(i)).collect()
    }
}

#[test]
fn neighbour_section() {
    for insert in [true, false] {
        let mut items = cells(12);
        let mut grid = Grid::new(NEIGHBOUR_SECTION_PAGE, 0, &items, Trust::App);
        assert_eq!(grid.rows().offsets[4], 48.0);
        items.insert(5, cell(12, 50.0, true));
        if insert {
            grid.edit(ListOp::Insert { at: 5, record: Input::Record(&items[5]) });
        } else {
            grid.replace(&items);
            grid.layout();
        }
        let rows = grid.rows();
        assert_eq!(rows.headers, [4]);
        assert_eq!(rows.offsets[4..6], [96.0, 144.0]);
        assert_eq!(rows.total, 280.0);
        let tree = &grid.view().layout.tree;
        let header = tree.n(tree.children(rows.elements[4])[0]).frame;
        assert_eq!((header.y, header.width), (96.0, 320.0));
    }
}

#[test]
fn column_sizes() {
    for (code, columns) in [(GRID_PAGE, 4), (ADAPTIVE100_PAGE, 3), (ADAPTIVE400_PAGE, 1)] {
        let grid = Grid::new(code, 0, &cells(5), Trust::Untrusted);
        let cells = grid.rows().cells.unwrap();
        assert_eq!(cells.columns, columns);
        if columns == 4 {
            assert_eq!(cells.width, 74.0);
            assert_eq!(cells.x(3), 246.0);
        }
    }
}

#[test]
fn shorter_edits() {
    let mut items = [
        cell(0, 50.0, true),
        cell(1, 80.0, false),
        cell(2, 50.0, false),
        cell(3, 50.0, true),
        cell(4, 120.0, false),
        cell(5, 50.0, false),
    ];
    let mut grid = Grid::new(GRID_PAGE, 0, &items, Trust::Untrusted);
    for (id, height, reflows) in
        [(2, 80.0, false), (1, 40.0, false), (2, 70.0, true), (5, 90.0, false), (5, 130.0, true)]
    {
        let walks = grid.view().layout.list_walks;
        items[id as usize] = cell(id, height, false);
        grid.edit(ListOp::Patch { key: Input::Int(id), fields: &[("h", Input::Double(height))], at: None });
        assert_eq!(grid.view().layout.list_walks > walks, reflows);
        let fresh = Grid::new(GRID_PAGE, 0, &items, Trust::Untrusted);
        assert_eq!(grid.rows().offsets, fresh.rows().offsets);
        assert_eq!(grid.rows().total, fresh.rows().total);
        assert_eq!(grid.frames(), fresh.frames());
    }
}

#[test]
fn incremental_cells() {
    let mut items = cells(10);
    let mut grid = Grid::new(GRID_PAGE, 0, &items, Trust::Untrusted);
    assert_eq!(grid.rows().offsets[8], 124.0);
    grid.replace(&items[1..]);
    grid.realize();
    assert_eq!(grid.rows().offsets, [0.0, 0.0, 0.0, 0.0, 62.0, 62.0, 62.0, 62.0, 124.0]);
    assert_eq!(grid.rows().total, 174.0);
    items[0] = cell(100, 50.0, false);
    grid.replace(&items);
    grid.realize();
    assert_eq!(grid.rows().offsets, [0.0, 0.0, 0.0, 0.0, 62.0, 62.0, 62.0, 62.0, 124.0, 124.0]);
}

#[test]
fn partial_reflows() {
    let heights = [10.0, 22.5, 50.0, 50.0, 50.0, 70.0, 50.0, 50.0, 12.0, 50.0];
    let items: Vec<_> =
        heights.iter().enumerate().map(|(i, &h)| cell(i as i64, h, matches!(i, 2 | 3 | 9))).collect();
    let mut grid = Grid::new(GRID_PAGE, 0, &items, Trust::Untrusted);
    assert!(grid.rows().cells.is_some());
    for (i, height) in heights.into_iter().enumerate() {
        for h in [Input::Int(130), Input::Double(height)] {
            grid.edit(ListOp::Patch { key: Input::Int(i as i64), fields: &[("h", h)], at: Some(i) });
        }
        let rows = grid.rows();
        assert_eq!(rows.offsets, [0.0, 0.0, 34.5, 70.5, 106.5, 106.5, 106.5, 106.5, 188.5, 212.5]);
        assert_eq!(rows.total, 236.5);
    }
}

#[test]
fn uniform_sections() {
    let items: Vec<_> = (0..10).map(|i| cell(i, 50.0, matches!(i, 4 | 5 | 9))).collect();
    let mut grid = Grid::new(UNIFORM_SECTIONS_PAGE, 1, &items, Trust::Untrusted);
    assert_eq!(grid.rows().offsets, [0.0, 0.0, 0.0, 62.0, 124.0, 160.0, 196.0, 196.0, 196.0, 258.0]);
    grid.send(Event::Set(SlotId(0), Input::Int(2)));
    grid.layout();
    let rows = grid.rows();
    assert_eq!(rows.offsets, [0.0, 0.0, 62.0, 62.0, 124.0, 160.0, 196.0, 196.0, 258.0, 320.0]);
    assert_eq!(rows.total, 344.0);
}

#[test]
fn uniform_heights() {
    let grid = Grid::new(UNIFORM_HEIGHTS_PAGE, 0, &cells(3001), Trust::Untrusted);
    let expected: Vec<_> = (0..3001).map(|i| (i / 3) as f64 * 44.0).collect();
    assert_eq!(grid.rows().offsets, expected);
    assert_eq!(grid.rows().total, 1001.0 * 44.0 - 4.0);
}

#[test]
fn margin_badge() {
    let data = bytes(MARGIN_BADGE_PAGE);
    let mut live = hosted(&data, &[], Trust::Untrusted);
    let size = Size { width: 300.0, height: 300.0 };
    place_host(&mut live, &mut Cells, size);
    let badge_size = |p: &PageLayout, s: &Session<'_>| {
        let f = named(p, s, "badge");
        (f.width, f.height)
    };
    let before = badge_size(live.snapshot().unwrap().layout, live.session());
    let dims = [(160.0, 160.0), (120.0, 90.0), (220.0, 140.0), (95.0, 180.0), (40.0, 20.0), (180.0, 180.0)];
    for (index, (w, h)) in dims.into_iter().enumerate() {
        let state = [(SlotId(0), Input::Double(w)), (SlotId(1), Input::Double(h))];
        for (slot, value) in state {
            live.with_session(|s| s.step(&[Event::Set(slot, value)])).unwrap();
        }
        let measures = live.snapshot().unwrap().layout.layout.measure_count;
        place_host(&mut live, &mut Cells, size);
        let placed = live.snapshot().unwrap().layout;
        if index < 4 {
            assert_eq!(badge_size(placed, live.session()), before);
            assert!(placed.layout.measure_count - measures <= 6);
        }
        let mut cold = hosted(&data, &state, Trust::Untrusted);
        place_host(&mut cold, &mut Cells, size);
        assert_eq!(all(placed, live.session()), all(cold.snapshot().unwrap().layout, cold.session()), "{w} x {h}");
    }
}

#[test]
fn mixed_headers() {
    let mut grid =
        Grid::new(MIXED_HEADERS_PAGE, 0, &[cell(0, 50.0, true), cell(1, 50.0, false), cell(2, 50.0, false)], Trust::Untrusted);
    assert_eq!(grid.facts().sticky, [0]);
    assert_eq!(grid.rows().headers, [0, 1]);
    grid.apply(&[ListOp::Patch { key: Input::Int(2), fields: &[("head", Input::Bool(true))], at: None }]);
    grid.realize();
    assert_eq!(grid.facts().sticky, [0, 2]);
    assert_eq!(grid.rows().headers, [0, 1, 2]);
}

#[test]
fn bound_sections() {
    let mut items = cells(4);
    items[1] = cell(1, 50.0, true);
    let mut grid = Grid::new(BOUND_SECTIONS_PAGE, 0, &items, Trust::Untrusted);
    assert_eq!(grid.rows().headers, [1]);
    assert_eq!(grid.frame(1), Frame { x: 0.0, y: 62.0, width: 320.0, height: 24.0 });
    assert_eq!(grid.rows().offsets, [0.0, 62.0, 98.0, 98.0]);
    grid.send(Event::Set(SlotId(1), Input::Bool(false)));
    grid.realize();
    assert!(grid.rows().headers.is_empty());
    assert_eq!(grid.rows().offsets, [0.0; 4]);
    grid.send(Event::Set(SlotId(1), Input::Bool(true)));
    grid.realize();
    assert_eq!(grid.rows().headers, [1]);
    grid.apply(&[ListOp::Patch { key: Input::Int(2), fields: &[("head", Input::Bool(true))], at: None }]);
    grid.realize();
    assert_eq!(grid.rows().headers, [1, 2]);
    assert_eq!(grid.rows().offsets, [0.0, 62.0, 98.0, 134.0]);
}

#[test]
fn conditional_sticky() {
    let mut items = cells(4);
    items[0] = cell(0, 50.0, true);
    let mut grid = Grid::new(CONDITIONAL_STICKY_PAGE, 0, &items, Trust::Untrusted);
    assert_eq!(grid.facts().sticky, [0, 2]);
    assert!(grid.facts().fixed);
    assert_eq!(grid.view().header_at(grid.element(), VIEWPORT, 70.0).unwrap().0, 2);
    grid.apply(&[ListOp::Insert { at: 0, record: Input::Record(&cell(4, 50.0, false)) }]);
    grid.realize();
    assert_eq!(grid.facts().sticky, [0, 2, 4]);
    assert!(!grid.facts().fixed);
    grid.send(Event::Set(SlotId(1), Input::Bool(false)));
    grid.realize();
    assert!(grid.facts().sticky.is_empty());
    assert!(grid.facts().sections.is_empty());
}

#[test]
fn multiple_sections() {
    let mut grid = Grid::initial(MULTIPLE_SECTIONS_PAGE, &[], Trust::App);
    assert_eq!(grid.facts().sticky, [1]);
    assert_eq!(grid.facts().sections, [1, 3]);
}

#[test]
fn bounded_pitch() {
    let mut grid = Grid::new(BOUNDED_PITCH_PAGE, 0, &cells(65), Trust::Untrusted);
    assert_eq!(grid.rows().cells.unwrap().columns, 3);
    grid.send(Event::Set(SlotId(1), Input::Double(1e-30)));
    grid.realize();
    assert_eq!(grid.rows().cells.unwrap().columns, 64);
    assert_eq!(grid.frame(64), Frame { x: 0.0, y: 28.0, width: 5.0, height: 20.0 });
    grid.send(Event::Set(SlotId(1), Input::Int(20)));
    grid.send(Event::Set(SlotId(2), Input::Int(-20)));
    grid.realize();
    assert_eq!(grid.rows().cells.unwrap().columns, 1);
    assert_eq!(grid.frame(1), Frame { x: 0.0, y: 28.0, width: 320.0, height: 20.0 });
}

fn check_cells(codes: [&str; 2], expected: &[(&str, f64, f64, f64, f64)]) {
    for (code, lazy) in codes.into_iter().zip([true, false]) {
        let data = bytes(code);
        let mut session = open(&data, &[], Trust::Untrusted);
        let list = session
            .instances()
            .iter()
            .find_map(|i| session.lazy_rows(i.identity).map(|(n, _)| (i.identity, n)));
        assert_eq!(list.is_some(), lazy);
        if let Some((id, count)) = list {
            session.step(&[Event::Rows(id, 0..count)]).unwrap();
        }
        let mut page = page();
        page.layout(&session, &mut Cells, VIEWPORT).unwrap();
        for &(id, x, y, width, height) in expected {
            assert_eq!(named(&page, &session, id), Frame { x, y, width, height }, "{id}");
        }
    }
}

#[test]
fn height_limits() {
    check_cells(
        [HEIGHT_LIMITS0_PAGE, HEIGHT_LIMITS1_PAGE],
        &[
            ("card", 0.0, 0.0, 158.0, 60.0),
            ("own", 162.0, 0.0, 158.0, 24.0),
            ("limited", 0.0, 64.0, 158.0, 30.0),
            ("half", 162.0, 64.0, 158.0, 30.0),
        ],
    );
}

#[test]
fn percent_columns() {
    check_cells(
        [PERCENT_COLUMNS0_PAGE, PERCENT_COLUMNS1_PAGE],
        &[
            ("half", 0.0, 0.0, 50.0, 20.0),
            ("whole", 110.0, 0.0, 100.0, 20.0),
            ("free", 220.0, 0.0, 100.0, 20.0),
        ],
    );
}

#[test]
fn section_fling() {
    let items: Vec<_> = (0..1000).map(|i| cell(i, 120.0, i % 50 == 0)).collect();
    let mut grid = Grid::initial(GRID_PAGE, &[], Trust::Untrusted);
    grid.replace(&items);
    grid.window(0..12);
    let walks = grid.view().layout.list_walks;
    let mut visible: Vec<_> = (0..12).collect();
    for section in 1..=10 {
        let start = section * 50;
        visible.extend(start..start + 8);
        grid.window(visible.iter().copied());
    }
    assert_eq!(grid.view().layout.list_walks, walks);
    for (i, h) in [(50, 24.0), (500, 24.0), (501, 120.0)] {
        assert_eq!(grid.frame(i).height, h);
    }
}

#[test]
fn aspect_resize() {
    let items: Vec<_> = (0..300).map(|i| cell(i, 50.0, i % 40 == 0)).collect();
    let initial = records(&items);
    let state = (SlotId(0), Input::List(&initial));
    let mut grid = Grid::initial(ASPECT_RESIZE_PAGE, &[state], Trust::Untrusted);
    grid.window(0..60);
    let six = grid.rows().resolved_estimate();
    assert!(six > 45.0);
    grid.send(Event::Rows(grid.list, 30..60));
    grid.send(Event::Set(SlotId(1), Input::Int(14)));
    grid.window(30..90);
    assert!(grid.rows().resolved_estimate() < 25.0);
    assert_eq!(grid.rows().heights[1..30], [0.0; 29]);
    let mut fresh = Grid::initial(ASPECT_RESIZE_PAGE, &[state, (SlotId(1), Input::Int(14))], Trust::Untrusted);
    fresh.window(30..90);
    assert_eq!(grid.rows().offsets, fresh.rows().offsets);
    assert_eq!(grid.rows().total, fresh.rows().total);
    grid.send(Event::Rows(grid.list, 30..60));
    grid.send(Event::Set(SlotId(1), Input::Int(6)));
    grid.layout();
    assert_eq!(grid.rows().resolved_estimate(), six);
    for i in (60..90).filter(|i| i % 40 != 0) {
        assert_eq!(grid.rows().heights[i], 0.0);
    }
}

const NEIGHBOUR_SECTION_PAGE: &str = concat!(
    "4c4f4f4d04000400056974656d7302696404686561640001010600000301010002020003020601000201000302060004",
    "030300041100020b000350c601020010000227010028010101000d00042200030601000310c3000310c500035001010c",
    "000001020300000700",
);

const GRID_PAGE: &str = concat!(
    "4c4f4f4d04000500056974656d7302696401680468656164000101060000040101000202000302020200030302020003",
    "0400081100020b000330c600020013000001001100010b01020013000001020f00012601030201031000022701002801",
    "0101040d00032200030801000310c300031801050c000001060700000700",
);

const ADAPTIVE100_PAGE: &str = concat!(
    "4c4f4f4d04000500056974656d7302696401680468656164000101060000040101000202000302020200030302020003",
    "0400081100020b000330c600020013000001001100010b01020013000001020f00012601030201031000022701002801",
    "0101040d0003c40003c80101000310c300031801050c000001060700000700",
);

const ADAPTIVE400_PAGE: &str = concat!(
    "4c4f4f4d04000500056974656d7302696401680468656164000101060000040101000202000302020200030302020003",
    "0400081100020b000330c600020013000001001100010b01020013000001020f00012601030201031000022701002801",
    "0101040d0003c40003a00601000310c300031801050c000001060700000700",
);

const UNIFORM_SECTIONS_PAGE: &str = concat!(
    "4c4f4f4d0400060004636f6c73056974656d730269640168046865616400020103060206000005010100010101020200",
    "03030202000304020200030500081100020b000330c600020013000001001100010b01030013000001020f0001260104",
    "02010310000227010128010201040d0004220100c500036401000310c300031801050c000001060700000700",
);

const UNIFORM_HEIGHTS_PAGE: &str = concat!(
    "4c4f4f4d04000300056974656d7302696400010106000002010100020200030200041100010b0003ce0f001000022701",
    "0028010101000d00032200030601000308c500035001010c000001020300000700",
);

const MARGIN_BADGE_PAGE: &str = concat!(
    "4c4f4f4d04000d000177016807233333363663630431303025072332323232323203353025072334343434343408696e",
    "66696e697479072366666666666604303a34340562616467650e626f74746f6d547261696c696e670002010390030203",
    "900300020101000101010007110003110005030a0005043400030200110003110005050a0005060b0005060011000311",
    "0005070d0005080f00050800110003110005090a0003100b000310000300020000050a19000316000100050100030604",
    "000308050003046400030a3000050b0203040200030200050c0a01000b010104000102050600000700",
);

const MIXED_HEADERS_PAGE: &str = concat!(
    "4c4f4f4d04000400056974656d7302696404686561640001010600000401010002020003020202000303040200030200",
    "0302060500041100030b000330880102c601030010000227010028010101000d00012200030401010c00000102030000",
    "0700",
);

const BOUND_SECTIONS_PAGE: &str = concat!(
    "4c4f4f4d04000600056974656d7307656e61626c65640269640468656164016800020106000202000601010002020003",
    "0304010102000304060b060202080400033007060200030501020301020200051100020b0104c60105001c0202270102",
    "270103010010000227010028010101010d00032200030801000310c300031801020c000001030400000700",
);

const CONDITIONAL_STICKY_PAGE: &str = concat!(
    "4c4f4f4d04000600056974656d730473686f770269640468656164056669786564000201060002020007010100020200",
    "0303050201000304060400030006050302020101060b0602000304080500050507060002010204010203000a1100020b",
    "000330880105001c0401270104010013000001011100010b0003500013000001030f00012601060202041c0202270102",
    "270103010510000227010028010101060d000001070c000001080900000700",
);

const MULTIPLE_SECTIONS_PAGE: &str = concat!(
    "4c4f4f4d04000500056974656d7306486561646572054f7468657203526f770001010605030003020304030603080004",
    "0101000102000302010003060605030201000302060500090300020000050288000200130000010003000200000503c6",
    "01020013000001020f000126010302010303000200000504c60103001000022701002801010204050d000001060c0000",
    "01070800000700",
);

const BOUNDED_PITCH_PAGE: &str = concat!(
    "4c4f4f4d04000500056974656d73076d696e696d756d0367617002696400030106000203c80103030000040101010101",
    "02010100020200030400041100010b0003280010000227010228010301000d0003c40100010101c300031001010c0000",
    "01020300000700",
);

const HEIGHT_LIMITS0_PAGE: &str = concat!(
    "4c4f4f4d04000b00056974656d73055469746c650550726963650463617264034f776e036f776e076c696d6974656404",
    "48616c66033530250468616c660001010604030003020304030600050101000102000302000003040605030200000302",
    "060503020000030006050012030001000005020003000100000503000000040100030403000308110005043000050402",
    "00011300000102030003000005050b000330300005060013000001041100020f00033c30000507001300000106030003",
    "000005080b0005093000050a0013000001080f0001260102020709130000010a0f000126010302050b130000010c0f00",
    "0126010402030d100002270100280101010e0d00032200030401000308c5000378010f0c000001101100000700",
);

const HEIGHT_LIMITS1_PAGE: &str = concat!(
    "4c4f4f4d04000b00056974656d73055469746c650550726963650463617264034f776e036f776e076c696d6974656404",
    "48616c66033530250468616c660001010604030003020304030600000008030001000005020003000100000503000000",
    "0401000304030003081100050430000504020001030003000005050b00033030000506001100020f00033c3000050700",
    "030003000005080b0005093000050a000d00032200030401000308c500037804020304050c000001060700000700",
);

const PERCENT_COLUMNS0_PAGE: &str = concat!(
    "4c4f4f4d04000700056974656d73033530250468616c6604313030250577686f6c650466726565000101060303000302",
    "0304000401010001020003020000030206050302000003000605000c1100030a0005020b000328300005030013000001",
    "001100030a0005040b000328300005050013000001021100020b000328300005060013000001040f0001260102020305",
    "13000001060f000126010302010710000227010028010101080d0002220003060100031401090c0000010a0b00000700",
);

const PERCENT_COLUMNS1_PAGE: &str = concat!(
    "4c4f4f4d04000700056974656d73033530250468616c6604313030250577686f6c650466726565000101060303000302",
    "0304000000051100030a0005020b00032830000503001100030a0005040b00032830000505001100020b000328300005",
    "06000d00022200030601000314030001020c000001030400000700",
);

const ASPECT_RESIZE_PAGE: &str = concat!(
    "4c4f4f4d04000600056974656d7307636f6c756d6e7302696404686561640431303025000201060002030c0004010101",
    "0101000202000303020200030400081100020b000330c600020013000001001100020a00050534000302001300000102",
    "0f000126010302010310000227010128010201040d00022201000100030401050c000001060700000700",
);
