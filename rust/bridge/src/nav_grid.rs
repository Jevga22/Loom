#![forbid(unsafe_code)]

use crate::{DONE, FAILED, LoomBridgeAnswer, REFUSED, bytes, find, keep};
use loom_game::{NavGrid, NavShape, NavShapeKind, Point};
use std::sync::Mutex;

#[repr(C)]
pub struct LoomNavFrame {
    pub(crate) origin_x: f32,
    pub(crate) origin_z: f32,
    pub(crate) size_x: f32,
    pub(crate) size_z: f32,
    pub(crate) cell: f32,
    pub(crate) max_cells: i64,
    pub(crate) shape_cells: i64,
    pub(crate) columns: i64,
    pub(crate) rows: i64,
    pub(crate) state: u32,
}

impl Default for LoomNavFrame {
    fn default() -> Self {
        Self {
            origin_x: 0.0,
            origin_z: 0.0,
            size_x: 0.0,
            size_z: 0.0,
            cell: 0.0,
            max_cells: 0,
            shape_cells: 0,
            columns: 0,
            rows: 0,
            state: FAILED,
        }
    }
}

#[repr(C)]
pub struct LoomNavSegment {
    pub(crate) from_x: f32,
    pub(crate) from_z: f32,
    pub(crate) to_x: f32,
    pub(crate) to_z: f32,
    pub(crate) radius: f32,
}

impl LoomNavSegment {
    fn ends(&self) -> [Point; 2] {
        [[self.from_x, self.from_z], [self.to_x, self.to_z]]
    }
}

#[repr(C)]
pub struct LoomNavAnswer {
    pub(crate) work: i64,
    pub(crate) expanded: i64,
    pub(crate) version: i64,
    pub(crate) updated: i64,
    pub(crate) ignored: i64,
    pub(crate) count: usize,
    pub(crate) x: f32,
    pub(crate) z: f32,
    pub(crate) to_x: f32,
    pub(crate) to_z: f32,
    pub(crate) is_true: bool,
    pub(crate) state: u32,
}

impl Default for LoomNavAnswer {
    fn default() -> Self {
        Self {
            work: 0,
            expanded: 0,
            version: 0,
            updated: 0,
            ignored: 0,
            count: 0,
            x: 0.0,
            z: 0.0,
            to_x: 0.0,
            to_z: 0.0,
            is_true: false,
            state: FAILED,
        }
    }
}

struct Kept {
    grid: NavGrid,
    points: Vec<Point>,
}

fn with<R>(id: u64, work: impl FnOnce(&mut Kept) -> R) -> Option<R> {
    let kept = find::<Mutex<Kept>>(id)?;
    let mut kept = kept.lock().ok()?;
    Some(work(&mut kept))
}

fn ask(id: u64, work: impl FnOnce(&mut Kept, &mut LoomNavAnswer)) -> LoomNavAnswer {
    let answer = with(id, |kept| {
        let mut answer = LoomNavAnswer {
            state: DONE,
            ..Default::default()
        };
        work(kept, &mut answer);
        answer.work = kept.grid.work();
        answer.expanded = kept.grid.last_expanded();
        answer.version = kept.grid.version() as i64;
        answer.updated = kept.grid.last_updated_cells();
        answer.ignored = kept.grid.ignored_shapes() as i64;
        answer
    });
    answer.unwrap_or_default()
}

pub(crate) fn new(frame: &LoomNavFrame) -> LoomBridgeAnswer {
    let grid = || {
        let max_cells = usize::try_from(frame.max_cells).ok()?;
        NavGrid::new(
            [frame.origin_x, frame.origin_z],
            [frame.size_x, frame.size_z],
            frame.cell,
            max_cells,
            usize::try_from(frame.shape_cells).ok(),
        )
    };
    keep(
        |_| 0,
        || {
            Some(Mutex::new(Kept {
                grid: grid()?,
                points: Vec::new(),
            }))
        },
    )
}

pub(crate) fn frame(id: u64) -> LoomNavFrame {
    let frame = with(id, |Kept { grid, .. }| {
        let ([origin_x, origin_z], [size_x, size_z]) = (grid.origin(), grid.size());
        LoomNavFrame {
            origin_x,
            origin_z,
            size_x,
            size_z,
            cell: grid.cell(),
            shape_cells: grid.shape_cell_budget(),
            columns: grid.columns() as i64,
            rows: grid.rows() as i64,
            state: DONE,
            ..Default::default()
        }
    });
    frame.unwrap_or_default()
}

fn shape(&[kind, x, z, half_width, half_depth, degrees]: &[f32; 6]) -> Option<NavShape> {
    if kind == 0.0 {
        NavShape::circle(x, z, half_width)
    } else {
        NavShape::rectangle(x, z, half_width * 2.0, half_depth * 2.0, degrees)
    }
}

pub(crate) fn update(id: u64, shapes: Option<&[f32]>, blocked: usize) -> LoomNavAnswer {
    let read = |numbers: &[f32]| {
        let (shapes, rest) = numbers.as_chunks();
        let shapes: Vec<NavShape> = shapes.iter().map(shape).collect::<Option<_>>()?;
        rest.is_empty().then_some(shapes)
    };
    let shapes = shapes.and_then(read);
    let Some((blocked, open)) = shapes
        .as_ref()
        .and_then(|shapes| shapes.split_at_checked(blocked))
    else {
        return LoomNavAnswer {
            state: REFUSED,
            ..Default::default()
        };
    };
    ask(id, |kept, _| {
        kept.grid.update(blocked, open);
    })
}

pub(crate) fn shapes(id: u64, open: bool) -> LoomBridgeAnswer {
    let numbers = |shape: &NavShape| {
        let kind = f32::from(shape.kind() == NavShapeKind::Box);
        let ([x, z], [half_width, half_depth]) = (shape.center(), shape.half_size());
        [kind, x, z, half_width, half_depth, shape.degrees()].map(f32::to_le_bytes)
    };
    bytes(|| {
        with(id, |Kept { grid, .. }| {
            let shapes = if open { grid.open() } else { grid.blocked() };
            shapes.iter().flat_map(numbers).flatten().collect()
        })
    })
}

fn copy(from: &[f32], to: &mut [f32]) -> bool {
    let is_whole = from.len() == to.len();
    if is_whole {
        to.copy_from_slice(from);
    }
    is_whole
}

pub(crate) fn clearances(id: u64, clearances: &mut [f32]) -> bool {
    with(id, |kept| copy(kept.grid.clearance(), clearances)).unwrap_or(false)
}

pub(crate) fn clearance(id: u64, point: Point) -> LoomNavAnswer {
    ask(id, |kept, answer| answer.x = kept.grid.clearance_at(point))
}

pub(crate) fn path(
    id: u64,
    segment: &LoomNavSegment,
    expanded: i64,
    smoothing: i64,
) -> LoomNavAnswer {
    let [from, to] = segment.ends();
    ask(id, |kept, answer| {
        let Kept { grid, points } = kept;
        let Some(reached) = grid.path_into(from, to, segment.radius, expanded, smoothing, points)
        else {
            answer.state = REFUSED;
            return;
        };
        (answer.count, answer.is_true) = (points.len(), reached);
        if let (Some(first), Some(last)) = (points.first(), points.last()) {
            [answer.x, answer.z] = *first;
            [answer.to_x, answer.to_z] = *last;
        }
    })
}

pub(crate) fn points(id: u64, points: &mut [f32]) -> bool {
    with(id, |kept| copy(kept.points.as_flattened(), points)).unwrap_or(false)
}

pub(crate) fn reachable(id: u64, segment: &LoomNavSegment) -> LoomNavAnswer {
    let [from, to] = segment.ends();
    ask(id, |kept, answer| {
        answer.is_true = kept.grid.reachable(from, to, segment.radius);
    })
}

pub(crate) fn nearest_free(id: u64, point: Point, radius: f32) -> LoomNavAnswer {
    ask(id, |kept, answer| {
        match kept.grid.nearest_free(point, radius) {
            Some([x, z]) => (answer.x, answer.z, answer.is_true) = (x, z, true),
            None => answer.state = REFUSED,
        }
    })
}

pub(crate) fn is_clear(id: u64, segment: &LoomNavSegment, rooms: [f32; 2]) -> LoomNavAnswer {
    let [from, to] = segment.ends();
    ask(id, |kept, answer| {
        answer.is_true = kept.grid.is_clear(from, to, segment.radius, rooms);
    })
}

pub(crate) fn cells(id: u64, corners: &LoomNavSegment, cells: &mut [i32]) -> bool {
    let [low, high] = corners.ends();
    let known = with(id, |kept| kept.grid.cells(low, high));
    let (Some(known), Ok(places)) = (known, <&mut [i32; 4]>::try_from(cells)) else {
        return false;
    };
    *places = known;
    true
}
