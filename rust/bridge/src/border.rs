#![allow(unsafe_code)]

use crate::audio;
use crate::mac_display::fits::{self, BitmapInfo, Placement};
use crate::vectors::LoomVectorPoint;
use loom_vectors::geometry::Rect as LoomVectorRect;
use crate::{
    DONE, FAILED, FAILED_ANSWER, LoomBridgeAnswer, REFUSED, REFUSED_ANSWER,
    asset_values::{self, LoomAssetLimits},
    bytes, clock, find, free, gltf,
    pixels, read, shader, shapes, signatures, spelling, split, svg, text_tools,
    wire_bytes,
};
use loom_asset_values::document::{Limits, read as read_document};
use loom_physics_2d::Kernels;
#[cfg(target_os = "macos")]
use crate::core_text;
#[cfg(target_os = "macos")]
use std::ffi::c_void;
use std::{
    mem::forget,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr::NonNull,
    slice,
};

const LONGEST_INPUT: usize = 64 * 1024 * 1024;

trait Number: Copy {}

macro_rules! numbers {
    ($($number:ty)*) => { $(impl Number for $number {})* };
}

numbers!(usize u8 u16 u32 u64 i8 i16 i32 i64 f32 f64);

use crate::reels::{self, LoomReel, LoomReelAsk};

fn guard<R>(failed: R, work: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|payload| {
        forget(payload);
        failed
    })
}

fn is_whole<T>(data: *const T, length: usize) -> bool {
    !data.is_null() && data.is_aligned() && length <= isize::MAX as usize / size_of::<T>()
}

fn lend<T: Number, R>(data: *const T, length: usize, work: impl FnOnce(Option<&[T]>) -> R) -> R {
    if length == 0 {
        work((!data.is_null()).then_some(&[]))
    } else {
        work(is_whole(data, length).then(|| unsafe { slice::from_raw_parts(data, length) }))
    }
}

fn lend_mut<T: Number, R>(
    data: *mut T,
    length: usize,
    work: impl FnOnce(Option<&mut [T]>) -> R,
) -> R {
    if length != 0 && is_whole(data, length) {
        unsafe { data.write_bytes(0, length) };
    }
    lend_written(data, length, work)
}

fn lend_written<T: Number, R>(
    data: *mut T,
    length: usize,
    work: impl FnOnce(Option<&mut [T]>) -> R,
) -> R {
    if length == 0 {
        work((!data.is_null()).then_some(&mut []))
    } else {
        work(is_whole(data, length).then(|| unsafe { slice::from_raw_parts_mut(data, length) }))
    }
}

fn overlaps<I, O>(input: *const I, count: usize, output: *mut O, length: usize) -> bool {
    let end = |start: usize, count: usize, size| start.saturating_add(count.saturating_mul(size));
    let ends =
        end(input.addr(), count, size_of::<I>()).min(end(output.addr(), length, size_of::<O>()));
    input.addr().max(output.addr()) < ends
}

fn fill<I: Number, O: Number>(
    input: *const I,
    count: usize,
    output: *mut O,
    length: usize,
    work: impl FnOnce(&[I], &mut [O]) -> bool,
) -> u32 {
    fill_from_two(
        (input, count),
        (no_input(), 0),
        (output, length),
        |input, _, output| work(input, output),
    )
}

fn no_input() -> *const u8 {
    NonNull::dangling().as_ptr()
}

fn fill_from_two<I: Number, J: Number, O: Number>(
    first: (*const I, usize),
    second: (*const J, usize),
    output: (*mut O, usize),
    work: impl FnOnce(&[I], &[J], &mut [O]) -> bool,
) -> u32 {
    let work = |first: &[I], second: &[J], _: &[u8], _: [&[u8]; 0], output: &mut [O]| work(first, second, output);
    pass(first, second, (no_input(), 0), [], output, true, work)
}

fn change<I: Number, J: Number, K: Number, O: Number>(
    first: (*const I, usize),
    second: (*const J, usize),
    third: (*const K, usize),
    output: (*mut O, usize),
    work: impl FnOnce(&[I], &[J], &[K], &mut [O]) -> bool,
) -> u32 {
    let work = |first: &[I], second: &[J], third: &[K], _: [&[u8]; 0], output: &mut [O]| {
        work(first, second, third, output)
    };
    pass(first, second, third, [], output, false, work)
}

fn pass<I: Number, J: Number, K: Number, O: Number, const N: usize>(
    (first, count): (*const I, usize),
    (second, second_count): (*const J, usize),
    (third, third_count): (*const K, usize),
    buffers: [(*const u8, usize); N],
    (output, length): (*mut O, usize),
    empties: bool,
    work: impl FnOnce(&[I], &[J], &[K], [&[u8]; N], &mut [O]) -> bool,
) -> u32 {
    guard(FAILED, || {
        if overlaps(first, count, output, length)
            || overlaps(second, second_count, output, length)
            || overlaps(third, third_count, output, length)
            || buffers
                .iter()
                .any(|&(p, n)| !is_whole(p, n) || overlaps(p, n, output, length))
        {
            return REFUSED;
        }
        lend(first, count, |first| {
            lend(second, second_count, |second| {
                lend(third, third_count, |third| {
                    let (Some(first), Some(second), Some(third)) = (first, second, third) else {
                        return REFUSED;
                    };
                    let slices = buffers.map(|(p, n)| {
                        if n == 0 {
                            &[][..]
                        } else {
                            unsafe { slice::from_raw_parts(p, n) }
                        }
                    });
                    let finish = |output: Option<&mut [O]>| {
                        let is_done =
                            output.is_some_and(|output| work(first, second, third, slices, output));
                        if is_done { DONE } else { REFUSED }
                    };
                    if empties {
                        lend_mut(output, length, finish)
                    } else {
                        lend_written(output, length, finish)
                    }
                })
            })
        })
    })
}

fn short_answer(data: Option<Vec<u8>>, out: *mut u8, capacity: usize) -> LoomBridgeAnswer {
    let Some(data) = data else { return REFUSED_ANSWER };
    let length = data.len();
    if length > capacity { return crate::bytes(|| Some(data)) }
    lend_mut(out, capacity, |out| {
        let Some(dest) = out.and_then(|v| v.get_mut(..length)) else { return FAILED_ANSWER };
        dest.copy_from_slice(&data);
        LoomBridgeAnswer { length, ..LoomBridgeAnswer::empty(DONE) }
    })
}

fn lend_short<R>(data: *const u8, length: usize, work: impl FnOnce(Option<&[u8]>) -> R) -> R {
    match length {
        0 => work(Some(&[])),
        1..=LONGEST_INPUT => lend(data, length, work),
        _ => work(None),
    }
}

#[macro_export]
macro_rules! border {
    ($(answer $name:ident = $work:expr;)*) => {
        $(#[unsafe(no_mangle)]
        extern "C" fn $name(id: u64, input: *const u8, count: usize) -> $crate::LoomBridgeAnswer {
            unsafe { $crate::answer(id, (input, count), $work) }
        })*
    };
    ($(fill $name:ident = $work:expr;)*) => {
        $(#[unsafe(no_mangle)]
        extern "C" fn $name(
            id: u64,
            input: *const u8,
            count: usize,
            output: *mut u8,
            length: usize,
        ) -> u32 {
            unsafe { $crate::answer_into(id, (input, count), (output, length), $work) }
        })*
    };
}

#[doc(hidden)]
pub unsafe fn answer(
    id: u64,
    (input, count): (*const u8, usize),
    work: impl FnOnce(u64, &[u8]) -> LoomBridgeAnswer,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(input, count, |input| {
            input.map_or(REFUSED_ANSWER, |input| work(id, input))
        })
    })
}

#[doc(hidden)]
pub unsafe fn answer_into(
    id: u64,
    (input, count): (*const u8, usize),
    (output, length): (*mut u8, usize),
    work: impl FnOnce(u64, &[u8], &mut [u8]) -> bool,
) -> u32 {
    fill(input, count, output, length, |input, output| {
        work(id, input, output)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_bridge_read(id: u64, buffer: *mut u8, length: usize) -> bool {
    guard(false, || {
        if crate::page::host::is_fast_id(id) {
            return crate::page::host::with_fast_request(id, |bytes| {
                bytes.len() == length
                    && fill(bytes.as_ptr(), bytes.len(), buffer, length, read) == DONE
            })
            .unwrap_or(false);
        }
        crate::with::<Vec<u8>, _>(id, |bytes| {
            bytes.len() == length && fill(bytes.as_ptr(), bytes.len(), buffer, length, read) == DONE
        })
        .unwrap_or(false)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_bridge_read_numbers(id: u64, buffer: *mut u32, count: usize) -> bool {
    guard(false, || {
        crate::with::<Vec<u8>, _>(id, |bytes| {
            bytes.len() / 4 == count
                && fill(
                    bytes.as_ptr(),
                    bytes.len(),
                    buffer,
                    count,
                    crate::read_numbers,
                ) == DONE
        })
        .unwrap_or(false)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_bridge_free(id: u64) -> bool {
    guard(false, || free(id))
}

crate::border! {
    fill loom_color_parse = crate::page::color::parse;
    fill loom_markdown_parse = crate::markdown::parse;
    fill loom_markdown_runs = crate::markdown::runs;
}

crate::border! {
    answer loom_page_fill = crate::page::fill;
    answer loom_compiler_highlight = crate::compiler::highlight;
    answer loom_code_literal = crate::code_editor::literal;
    answer loom_cli_move = crate::language_server::plan_move;
    answer loom_cli_request = crate::language_server::request;
    answer loom_completion_index = crate::compiler::editor::index;
    answer loom_doc_index = crate::compiler::documentation::index;
    answer loom_doc_query = crate::compiler::documentation::query;
    answer loom_shader_source = crate::shader::metal_source;
    answer loom_shader_diagnostic = crate::shader::metal_diagnostic;
    answer loom_page_compile_plan = crate::page::compile_plan;
    answer loom_color_transform = crate::page::color::transform;
    answer loom_markdown_rich = crate::markdown::rich;
    answer loom_spans_parse = crate::page::spans::parse;
    answer loom_text_feature_tags = crate::page::fonts::features;
    answer loom_text_weights = crate::page::fonts::weights;
    answer loom_markdown_template = crate::markdown::template;
    answer loom_markdown_insert = crate::markdown::insert;
    answer loom_markdown_substitute = crate::markdown::substitute;
}

#[unsafe(no_mangle)]
extern "C" fn loom_compiler_run(call: Option<crate::page::host::Call>) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || compiler_call(call, crate::compiler::request))
}

crate::border! {
    answer loom_screen_inputs = crate::compiler::screens::inputs;
}

fn compiler_call(
    call: Option<crate::page::host::Call>,
    run: impl FnOnce(&[u8], &dyn Fn(u32, Vec<u8>) -> Option<Vec<u8>>) -> Option<Vec<u8>>,
) -> LoomBridgeAnswer {
    crate::bytes(|| {
        let host = crate::page::host::Asker::new(0, call?);
        let input = host.ask_with(0, &mut Vec::new(), |bytes| Some(bytes.to_vec()))?;
        run(&input, &|kind, mut request| {
            host.ask_with(kind, &mut request, |bytes| Some(bytes.to_vec()))
        })
    })
}

crate::border! {
    answer loom_editor_open = crate::text_editor::open;
    answer loom_editor_lay = crate::text_editor::lay;
    answer loom_editor_frames = crate::text_editor::frames;
}

crate::border! {
    fill loom_code_colors = crate::code_editor::colors;
    fill loom_code_images = crate::code_editor::images;
    fill loom_cli_run = crate::language_server::run;
}

#[unsafe(no_mangle)]
extern "C" fn loom_markdown_plain_runs(
    id: u64,
    text: *const u8,
    length: usize,
    marked: bool,
    emphasize: bool,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(text, length, |text| {
            crate::markdown::plain_runs(id, text, marked, emphasize)
        })
    })
}

use loom_wire_bytes::sha256;

#[unsafe(no_mangle)]
extern "C" fn loom_wire_sha256_digest(
    bytes: *const u8,
    count: usize,
    output: *mut u8,
    length: usize,
) -> u32 {
    fill(bytes, count, output, length, |bytes, output| {
        wire_bytes::write_digest(output, || sha256::digest(bytes))
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_wire_sha256_hmac(
    key: *const u8,
    key_length: usize,
    bytes: *const u8,
    count: usize,
    output: *mut u8,
    length: usize,
) -> u32 {
    fill_from_two(
        (key, key_length),
        (bytes, count),
        (output, length),
        |key, bytes, output| wire_bytes::write_digest(output, || sha256::hmac(key, bytes)),
    )
}

#[unsafe(no_mangle)]
extern "C" fn loom_audio_files_open(
    path: *const u8,
    length: usize,
    is_found: bool,
    starts: bool,
    most_bytes: usize,
    advice: *const u8,
    advice_length: usize,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(path, length, |path| {
            lend(advice, advice_length, |advice| {
                path.map_or(REFUSED_ANSWER, |path| {
                    audio::open(path, is_found, starts, most_bytes, advice.unwrap_or_default())
                })
            })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_wire_bytes_unpack_into(
    kind: u32,
    input: *const u8,
    count: usize,
    output: *mut u8,
    length: usize,
) -> u32 {
    fill(input, count, output, length, |input, output| {
        wire_bytes::unpack_into(kind, input, output)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_wire_bytes_json(
    input: *const u8,
    count: usize,
    nodes: usize,
    depth: usize,
    unique_keys: bool,
    is_strict: bool,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        let limits = Limits { nodes, depth, unique_keys, is_strict };
        lend(input, count, |input| bytes(|| read_document(input?, limits)))
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_asset_values_json(
    input: *const u8,
    length: usize,
    limits: LoomAssetLimits,
    requires_record: bool,
    unique_keys: bool,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(input, length, |input| {
            asset_values::json(input, limits, requires_record, unique_keys)
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_asset_answer(message: *const u8, length: usize) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(message, length, asset_values::answer)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_asset_values_check(
    payload: *const u8,
    length: usize,
    limits: LoomAssetLimits,
) -> bool {
    guard(false, || {
        lend(payload, length, |payload| {
            asset_values::check(payload, limits)
        })
    })
}

fn state(done: Option<()>) -> u32 {
    done.map_or(REFUSED, |()| DONE)
}

#[unsafe(no_mangle)]
extern "C" fn loom_mixer_clip(ticket: u64, bytes: *const u8, count: usize) -> bool {
    guard(false, || {
        lend(bytes, count, |bytes| {
            crate::sounds::deliver(ticket, bytes.unwrap_or_default())
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_mixer_sources(places: *mut f32, count: usize) -> usize {
    guard(0, || {
        lend_mut(places, count, |places| {
            crate::sounds::sources(places.unwrap_or_default())
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_mixer_render(source: usize, samples: *mut f32, count: usize) -> bool {
    guard(false, || {
        lend_mut(samples, count, |samples| {
            samples.is_some_and(|samples| crate::sounds::render(source, samples))
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_vector_scaling(text: *const u8, length: usize, scaling: *mut u8) -> u32 {
    fill(text, length, scaling, 1, crate::vectors::scaling)
}

use crate::vectors::{LoomVectorPlan, LoomVectorSample, LoomVectorTableEntry};
use loom_vectors::text_path::{self, Cluster, Glyph, Layout, Pen, TextBox, TextPath};

numbers!(Cluster Glyph Layout Pen LoomVectorSample);

#[unsafe(no_mangle)]
extern "C" fn loom_vector_table_open(bytes: *const u8, length: usize) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(bytes, length, crate::vectors::table_open)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_vector_table_names(
    table: u64,
    bytes: *const u8,
    length: usize,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(bytes, length, |bytes| {
            crate::vectors::table_names(table, bytes)
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_vector_table_lookup(
    table: u64,
    bytes: *const u8,
    length: usize,
    name: *const u8,
    name_length: usize,
) -> LoomVectorTableEntry {
    guard(LoomVectorTableEntry::default(), || {
        lend(bytes, length, |bytes| {
            lend(name, name_length, |name| {
                crate::vectors::table_lookup(table, bytes, name)
            })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_vector_table_is_valid_name(name: *const u8, length: usize) -> bool {
    guard(false, || {
        lend(name, length, crate::vectors::table_is_valid_name)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_vector_table_encode(input: *const u8, length: usize) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(input, length, crate::vectors::table_encode)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_vector_layouts(
    text: TextBox,
    pens: *const Pen,
    pen_count: usize,
    glyphs: *const Glyph,
    count: usize,
    tracking: f64,
    output: *mut Layout,
    length: usize,
) -> usize {
    guard(0, || {
        let mut written = 0;
        fill_from_two(
            (pens, pen_count),
            (glyphs, count),
            (output, length),
            |pens, glyphs, out| {
                if out.len() != glyphs.len() {
                    return false;
                }
                let layouts = text_path::layouts(&text, pens, glyphs, 1, tracking);
                out[..layouts.len()].copy_from_slice(&layouts);
                written = layouts.len();
                true
            },
        );
        written
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_vector_plan(
    path: TextPath,
    clusters: *const Cluster,
    count: usize,
    animate: bool,
    carried: f64,
    output: *mut LoomVectorSample,
    length: usize,
) -> LoomVectorPlan {
    guard(
        LoomVectorPlan {
            state: FAILED,
            ..Default::default()
        },
        || {
            let mut result = LoomVectorPlan::default();
            result.state = fill(clusters, count, output, length, |clusters, output| {
                if let Some(plan) = crate::vectors::plan(path, clusters, animate, carried, output) {
                    result = plan;
                    true
                } else {
                    false
                }
            });
            result
        },
    )
}

numbers!(LoomVectorPoint LoomVectorRect);

use crate::vectors::{LoomVectorEncoded, LoomVectorHead, LoomVectorNode, LoomVectorRead, Parts};
use loom_vectors::vector::Limits as LoomVectorLimits;

numbers!(LoomVectorNode);

#[unsafe(no_mangle)]
extern "C" fn loom_vector_open(
    bytes: *const u8,
    length: usize,
    start: usize,
    limits: LoomVectorLimits,
    is_checked: bool,
    output: *mut u32,
    count: usize,
) -> LoomVectorRead {
    guard(LoomVectorRead::failed(), || {
        let mut read = LoomVectorRead::failed();
        change(
            (bytes, length),
            (no_input(), 0),
            (no_input(), 0),
            (output, count),
            |bytes, _, _, output| {
                read = crate::vectors::open(bytes, start, &limits, is_checked, output);
                true
            },
        );
        read
    })
}

type VectorFloats = *const [u8; 4];

numbers!([u8; 4]);

fn vector_parts(
    head: &LoomVectorHead,
    verbs: *const u8,
    points: VectorFloats,
    [transforms, dashes]: [VectorFloats; 2],
    nodes: *const LoomVectorNode,
    words: *const u32,
    output: (*mut u8, usize),
    work: impl FnOnce(Parts, &mut [u8]) -> bool,
) -> u32 {
    let floats = |data: VectorFloats, count: usize| (data.cast(), count.saturating_mul(4));
    pass(
        (points, head.points),
        (nodes, head.clip_nodes.saturating_add(head.nodes)),
        (words, head.words),
        [
            (verbs, head.verbs),
            floats(transforms, head.transforms),
            floats(dashes, head.dashes),
        ],
        output,
        false,
        |points, nodes, words, [verbs, transforms, dashes], output| {
            let parts = Parts {
                head,
                verbs,
                points,
                transforms: transforms.as_chunks().0,
                dashes: dashes.as_chunks().0,
                nodes,
                words,
            };
            work(parts, output)
        },
    )
}

#[unsafe(no_mangle)]
extern "C" fn loom_vector_encode(
    head: LoomVectorHead,
    verbs: *const u8,
    points: VectorFloats,
    transforms: VectorFloats,
    dashes: VectorFloats,
    nodes: *const LoomVectorNode,
    words: *const u32,
    output: *mut u8,
    length: usize,
    start: usize,
) -> LoomVectorEncoded {
    guard(LoomVectorEncoded::failed(), || {
        let mut encoded = LoomVectorEncoded::default();
        let floats = [transforms, dashes];
        let output = (output, length);
        encoded.state = vector_parts(
            &head,
            verbs,
            points,
            floats,
            nodes,
            words,
            output,
            |parts, output| {
                let answer = output
                    .get_mut(start..)
                    .and_then(|output| parts.encode(output));
                answer.map(|answer| encoded = answer).is_some()
            },
        );
        encoded
    })
}

use loom_render::text::paint;

impl Number for paint::Range {}

impl Number for paint::Line {}
impl Number for paint::LinePaint {}

#[unsafe(no_mangle)]
extern "C" fn loom_text_steps(
    plan: paint::Paint, output: *mut u32, capacity: usize, lines: *const paint::Line, count: usize,
    colors: *const paint::Range, inks: usize, ops: *mut paint::LinePaint,
) -> usize {
    guard(0, || {
        let mixed = overlaps(lines, count, ops, count) || overlaps(colors, inks, ops, count)
            || overlaps(lines, count, output, capacity) || overlaps(colors, inks, output, capacity)
            || overlaps(ops.cast_const(), count, output, capacity);
        if mixed { return 0 }
        lend(lines, count, |lines| lend(colors, inks, |colors| lend_mut(ops, count, |ops| lend_mut(output, capacity, |out| {
            let lines = if count == 0 { &[] } else { lines? };
            let colors = if inks == 0 { &[] } else { colors? };
            let out = out?;
            let mut used = 0;
            plan.walk(|step| {
                if let Some(slot) = out.get_mut(used) { *slot = step as u32; }
                used += 1;
            });
            if used > capacity { return None }
            if count != 0 {
                for (op, line) in ops?.iter_mut().zip(lines) { *op = line.paint(colors); }
            }
            Some(used)
        })))).unwrap_or(0)
    })
}

#[test]
fn text_paint_plans_the_steps_and_every_line_in_one_call() {
    let plan = paint::Paint { strikes: true, underlined: true, ..Default::default() };
    let mut expected = Vec::new();
    plan.walk(|step| expected.push(step as u32));
    let line = |top: f64, drifts| paint::Line {
        span: paint::Range { start: 0, length: 4 },
        top,
        bottom: top + 10.,
        min_y: 0.,
        max_y: 50.,
        drifts,
        ..Default::default()
    };
    let lines = [line(-20., false), line(5., false), line(5., true), line(60., false)];
    let colors = [paint::Range { start: 0, length: 4 }];
    let mut steps = [0; 12];
    let mut ops = [paint::LinePaint { mode: paint::Mode::Split, index: 7, save: true }; 4];
    let used = loom_text_steps(plan, steps.as_mut_ptr(), steps.len(), lines.as_ptr(), lines.len(), colors.as_ptr(), colors.len(), ops.as_mut_ptr());
    assert_eq!(used, expected.len());
    assert_eq!(&steps[..used], expected);
    assert_eq!(ops, lines.map(|line| line.paint(&colors)));
    assert_eq!((ops[0].mode, ops[3].mode), (paint::Mode::Skip, paint::Mode::Skip));
    assert!(ops[1].save && !ops[2].save);
    let used = loom_text_steps(plan, steps.as_mut_ptr(), steps.len(), lines.as_ptr(), lines.len(), std::ptr::null(), 0, ops.as_mut_ptr());
    assert_eq!(used, expected.len());
    assert_eq!(ops.map(|op| op.mode), [paint::Mode::Skip, paint::Mode::Line, paint::Mode::Runs, paint::Mode::Skip]);
    let hosted = paint::Paint { hosted: true, ..Default::default() };
    assert_eq!(loom_text_steps(hosted, steps.as_mut_ptr(), steps.len(), std::ptr::null(), 0, std::ptr::null(), 0, std::ptr::null_mut()), 4);
    assert_eq!(loom_text_steps(plan, steps.as_mut_ptr(), 2, lines.as_ptr(), lines.len(), colors.as_ptr(), colors.len(), ops.as_mut_ptr()), 0);
    assert_eq!(loom_text_steps(plan, steps.as_mut_ptr(), steps.len(), std::ptr::null(), 4, colors.as_ptr(), colors.len(), ops.as_mut_ptr()), 0);
    assert_eq!(loom_text_steps(plan, steps.as_mut_ptr(), steps.len(), lines.as_ptr(), lines.len(), colors.as_ptr(), colors.len(), std::ptr::null_mut()), 0);
    assert_eq!(loom_text_steps(plan, steps.as_mut_ptr(), steps.len(), ops.as_ptr().cast(), 1, colors.as_ptr(), colors.len(), ops.as_mut_ptr()), 0);
}

#[unsafe(no_mangle)]
extern "C" fn loom_text_image_place(
    frame: paint::Bounds, width: usize, height: usize, image_scale: f64, scale: f64, shown: bool, only: bool, spoiler: bool,
) -> paint::Bounds {
    guard(Default::default(), || frame.image([width, height], image_scale, scale, shown, only, spoiler))
}

#[unsafe(no_mangle)]
extern "C" fn loom_text_playback(visible: bool, foreground: bool, covered: bool, background: bool, hosts: usize) -> paint::Playback {
    guard(Default::default(), || paint::playback(visible, foreground, covered, background, hosts))
}

#[unsafe(no_mangle)]
extern "C" fn loom_text_start(playing: bool, playable: bool, leaves: bool, since: f64, now: f64, dwell: f64, budget: isize) -> paint::Start {
    guard(Default::default(), || paint::start(playing, playable, leaves, since, now, dwell, budget))
}

impl Number for text_tools::LoomPieceGlyph {}
impl Number for text_tools::LoomPieceSpan {}

#[unsafe(no_mangle)]
extern "C" fn loom_text_piece_spans(
    glyphs: *const text_tools::LoomPieceGlyph,
    count: usize,
    start: i64,
    end: i64,
    slabs: bool,
    token: bool,
    edge: f64,
    spans: *mut text_tools::LoomPieceSpan,
) -> usize {
    guard(0, || {
        let mut used = 0;
        let state = fill(glyphs, count, spans, count, |glyphs, spans| {
            used = text_tools::piece(glyphs, start..end, slabs, token, edge, spans);
            true
        });
        if state == DONE { used } else { 0 }
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_text_piece_clip(
    left: f64, right: f64, edge: f64, origin: f64, scale: f64, offset: f64,
    inverse: f64, underline: bool, y: f64, height: f64,
) -> text_tools::LoomPieceClip {
    guard(text_tools::LoomPieceClip::default(), || {
        text_tools::piece_clip(left, right, edge, origin, scale, offset, inverse, underline, y, height)
    })
}

fn compare_text(
    old: *const u16,
    old_count: usize,
    new: *const u16,
    new_count: usize,
    compare: impl FnOnce(&[u16], &[u16]) -> loom_text_tools::Window,
) -> text_tools::LoomTextWindow {
    lend(old, old_count, |old| {
        lend(new, new_count, |new| match (old, new) {
            (Some(a), Some(b)) => compare(a, b).into(),
            _ => text_tools::LoomTextWindow::default(),
        })
    })
}

use crate::text_morph::{
    self, LoomTextMorphCell, LoomTextMorphChange, LoomTextMorphEdit, LoomTextMorphFill,
    LoomTextMorphLayer, LoomTextMorphLetter, LoomTextMorphLine, LoomTextMorphPlan,
    LoomTextMorphRaster, LoomTextMorphSize,
};

numbers!(LoomTextMorphLine LoomTextMorphLetter LoomTextMorphCell LoomTextMorphFill LoomTextMorphLayer);

#[unsafe(no_mangle)]
extern "C" fn loom_page_text_slides(id: u64, instance: u32) -> bool {
    guard(false, || crate::with_page_snapshot(id, |s| {
        s.layout.element(instance as usize).is_some_and(|e| s.layout.slides(e))
    }).unwrap_or(false))
}

#[unsafe(no_mangle)]
extern "C" fn loom_text_morph_edit(
    units: *const u16,
    count: usize,
    lines: *const LoomTextMorphLine,
    line_count: usize,
    size: LoomTextMorphSize,
) -> LoomTextMorphEdit {
    guard(LoomTextMorphEdit::default(), || {
        lend(units, count, |units| {
            lend(lines, line_count, |lines| text_morph::edit(units?, lines?, size))
        })
        .unwrap_or_default()
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_text_morph_tracks(
    units: *const u16,
    count: usize,
    lines: *const LoomTextMorphLine,
    line_count: usize,
    carets: *const f64,
    caret_count: usize,
    size: LoomTextMorphSize,
    old: LoomTextMorphRaster,
    new: LoomTextMorphRaster,
    letters: *const LoomTextMorphLetter,
    letter_count: usize,
    cells: *const LoomTextMorphCell,
    cell_count: usize,
    fills: *const LoomTextMorphFill,
    fill_count: usize,
    old_is_hosted: bool,
    motion: LoomTextMorphChange,
    output: *mut LoomTextMorphLayer,
    capacity: usize,
) -> LoomTextMorphPlan {
    guard(LoomTextMorphPlan::default(), || {
        lend(units, count, |units| {
            lend(lines, line_count, |lines| {
                lend(carets, caret_count, |carets| {
                    lend(letters, letter_count, |letters| {
                        lend(cells, cell_count, |cells| {
                            lend(fills, fill_count, |fills| {
                                lend_mut(output, capacity, |output| {
                                    let texts = text_morph::Texts {
                                        units: units?,
                                        lines: lines?,
                                        carets: carets?,
                                        size,
                                        rasters: [old, new],
                                        letters: letters?,
                                        cells: cells?,
                                        fills: fills?,
                                        old_is_hosted,
                                    };
                                    text_morph::layers(&texts, motion, output?)
                                })
                            })
                        })
                    })
                })
            })
        })
        .unwrap_or_default()
    })
}

fn lend_optional<T: Number, R>(
    data: *const T,
    length: usize,
    work: impl FnOnce(Option<&[T]>) -> R,
) -> R {
    if length == 0 {
        work(Some(&[]))
    } else {
        lend(data, length, work)
    }
}

#[unsafe(no_mangle)]
extern "C" fn loom_field_text_runs(
    text: *const u8,
    length: usize,
    starts: *const i64,
    count: usize,
    backwards: *const i64,
    backwards_count: usize,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        crate::bytes(|| {
            lend_optional(text, length, |text| {
                lend_optional(starts, count, |starts| {
                    lend_optional(backwards, backwards_count, |backwards| {
                        text_tools::field_runs(text?, starts?, backwards?)
                    })
                })
            })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_text_glyph_count(text: *const u8, length: usize) -> isize {
    guard(-1, || {
        shown_string(text, length, loom_runtime::glyph_count).map_or(-1, |count| count as isize)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_text_link_batch(
    text: *const u8,
    length: usize,
    kinds: u32,
    system: *const u32,
    known: usize,
    answer: *mut u32,
    count: usize,
) -> usize {
    guard(0, || {
        if overlaps(text, length, answer, count) || overlaps(system, known, answer, count) {
            return 0;
        }
        lend(text, length, |text| {
            let Some(text) = text else { return 0 };
            lend(system, known, |system| {
                lend_mut(answer, count, |answer| {
                    answer.map_or(0, |answer| {
                        text_tools::link_batch(text, kinds, system, answer)
                    })
                })
            })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_svg_compile(
    source: *const u8,
    length: usize,
    limits: *const u64,
    count: usize,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(source, length, |source| {
            lend(limits, count, |limits| svg::compile(source, limits))
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_signatures_verify(
    signature: *const u8,
    signature_length: usize,
    digest: *const u8,
    digest_length: usize,
    certificate: *const u8,
    certificate_length: usize,
) -> bool {
    guard(false, || {
        lend(signature, signature_length, |signature| {
            lend(digest, digest_length, |digest| {
                lend(certificate, certificate_length, |certificate| {
                    signatures::verify(signature, digest, certificate)
                })
            })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_signatures_record(message: *const u8, length: usize) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || lend(message, length, signatures::record))
}

pub fn loom_page_open(
    document: *const u8,
    length: usize,
    trust: u32,
    config: *const u8,
    config_length: usize,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(document, length, |doc| {
            lend(config, config_length, |settings| {
                crate::page::open(doc, trust, settings)
            })
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_page_open_hosted(
    document: *const u8,
    length: usize,
    trust: u32,
    config: *const u8,
    config_length: usize,
    host: u64,
    call: Option<extern "C" fn(u64, u32, u64, usize)>,
) -> crate::LoomPageOpening {
    guard(crate::LoomPageOpening::without_page(FAILED_ANSWER), || {
        let Some(call) = call else {
            return crate::LoomPageOpening::without_page(REFUSED_ANSWER);
        };
        let asker = crate::page::host::Asker::new(host, call);
        lend(document, length, |doc| {
            lend(config, config_length, |settings| {
                crate::page::open_with_facts(doc, trust, settings, asker)
            })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_expression_evaluate(
    program: *const u8,
    program_length: usize,
    expr: u32,
    app: bool,
    input: *const u8,
    length: usize,
    call: Option<extern "C" fn(u64, u32, u64, usize)>,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        let Some(call) = call else { return REFUSED_ANSWER; };
        lend(program, program_length, |code| {
            lend(input, length, |args| {
                crate::page::expression::evaluate(
                    code,
                    expr,
                    app,
                    args,
                    crate::page::host::Asker::new(0, call),
                )
            })
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_page_answer(request: u64, answer: *const u8, length: usize) -> bool {
    guard(false, || {
        lend(answer, length, |bytes| {
            crate::page::host::answer(request, bytes)
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_page_element_into(
    id: u64,
    instance: u32,
    buffer: *mut u8,
    capacity: usize,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend_written(buffer, capacity, |dst| {
            dst.map_or(REFUSED_ANSWER, |dst| crate::page::element_into(id, instance, dst))
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_ca_scene_asset(id: u64, width: usize, height: usize, input: *const u8, count: usize) -> bool {
    guard(false, || count <= 128 << 20 && lend(input, count, |data| {
        data.is_some_and(|data| crate::scene_files::deliver(id, width, height, data)
            || crate::mac_display::panels::deliver(id, width, height, data)
            || id == crate::mac_display::scene_letters::FONT && crate::mac_display::scene_letters::deliver(width, height, data))
    }))
}

#[unsafe(no_mangle)]
extern "C" fn loom_ca_open_direct() -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || crate::mac_display::open_with_controls(true))
}

#[unsafe(no_mangle)]
pub(crate) extern "C" fn loom_ca_present(handle: u64, page: u64, scale: f64, context: usize, sink: Option<crate::mac_display::Sink>, now: f64) -> u32 {
    guard(FAILED, || {
        use crate::page::host::DISPLAY_TICK;
        let Some(sink) = sink else { return FAILED };
        let present = || crate::mac_display::present(handle, page, scale, context, sink).unwrap_or(FAILED);
        if now == 0. { return present() }
        if !now.is_finite() || now < 0. || !scale.is_finite() || scale <= 0. || DISPLAY_TICK.replace(true) { return FAILED }
        let result = guard(FAILED, || {
            if crate::page::advance_display(page, now).is_none() { return FAILED }
            present()
        });
        DISPLAY_TICK.set(false);
        result
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_ca_bitmap_info(handle: u64, page: u64, element: u32, width: usize, height: usize) -> BitmapInfo {
    guard(BitmapInfo::default(), || fits::bitmap_info(handle, page, element, [width, height]).unwrap_or_default())
}

#[unsafe(no_mangle)]
extern "C" fn loom_ca_pattern_fit(width: f64, height: f64, w: usize, h: usize, flags: u32) -> fits::PatternFit {
    guard(fits::PatternFit::default(), || fits::pattern_fit(width, height, [w, h], flags).unwrap_or_default())
}

#[unsafe(no_mangle)]
extern "C" fn loom_ca_path_fit(x: f64, y: f64, width: f64, height: f64, w: f64, h: f64) -> Placement {
    guard(Placement::default(), || fits::path_fit([x, y, width, height], [w, h]))
}

#[unsafe(no_mangle)]
extern "C" fn loom_ca_raise_in_scrolls(handle: u64, enabled: bool) -> bool {
    guard(false, || crate::mac_display::raise_in_scrolls(handle, enabled).is_some())
}

#[unsafe(no_mangle)]
extern "C" fn loom_ca_route(handle: u64, page: u64, index: u32, node: u32, ordinal: u32) -> bool {
    guard(false, || {
        let element = (node != u32::MAX).then_some((node, ordinal));
        crate::mac_display::route(handle, page, index as usize, element).is_some()
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_ca_letters(handle: u64, page: u64, node: u32, ordinal: u32) -> u64 {
    guard(0, || crate::mac_display::letters(handle, page, node, ordinal).unwrap_or(0))
}

#[unsafe(no_mangle)]
extern "C" fn loom_page_model_pixels(id: u64, w: f32, h: f32, width: usize, height: usize, data: *const u8, length: usize) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || lend(data, length, |payload| crate::bytes(|| {
        crate::page::with_page_snapshot(id, |s| {
            loom_render::scene_pictures::model_pixels(&s, [w, h], [width, height], payload?)
        })?
    })))
}

#[unsafe(no_mangle)]
extern "C" fn loom_page_scene_call(id: u64, data: *const u8, length: usize) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || lend_short(data, length, |b| crate::page::scene_call(id, b)))
}

#[unsafe(no_mangle)]
extern "C" fn loom_page_scene_fixed(id: u64, now: f64) -> f64 {
    guard(0., || crate::with_page_snapshot(id, |s| s.session.scene_fixed(now)).flatten().unwrap_or(0.))
}

#[unsafe(no_mangle)]
extern "C" fn loom_page_scene_pointer(id: u64, phase: u32, x: f64, y: f64) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || crate::page::scene_pointer(id, phase, x, y))
}

#[unsafe(no_mangle)]
extern "C" fn loom_page_scene_clock(id: u64, tick: bool) -> f64 {
    guard(0., || crate::with_page_snapshot(id, |s| {
        if tick && !s.session.has_scene() {
            s.display.drawing()?.take_physics_tick()
        } else {
            s.session.scene_clock(tick)
        }
    }).flatten().unwrap_or(0.))
}

#[unsafe(no_mangle)]
extern "C" fn loom_page_audio(session: u64, changed: bool, allowed: bool, visible: bool) -> bool {
    guard(false, || crate::sounds::watch(session, changed, allowed, visible))
}

#[unsafe(no_mangle)]
extern "C" fn loom_ca_last(handle: u64, page: u64, scroll: u32) -> u64 {
    guard(0, || crate::mac_display::last_layer(handle, page, scroll).unwrap_or(0))
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_page_motion(id: u64) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || crate::page::motion(id))
}

#[unsafe(no_mangle)]
extern "C" fn loom_ca_slide(
    handle: u64,
    page: u64,
    moves: *const crate::mac_display::SlideMove,
    count: usize,
    slid: u32,
    shown: f64,
    scale: f64,
    now: f64,
    context: usize,
    sink: Option<crate::mac_display::Sink>,
) -> crate::mac_display::SlideTurn {
    guard(crate::mac_display::SlideTurn::RENDER, || {
        let render = crate::mac_display::SlideTurn::RENDER;
        if count > 16384 { return render; }
        let work = |moves: Option<&[crate::mac_display::SlideMove]>| {
            moves.zip(sink).map_or(render, |(moves, sink)| crate::mac_display::turn(handle, page, moves, (slid, shown), scale, now, context, sink))
        };
        if count == 0 { work(Some(&[])) } else { lend(moves, count, work) }
    })
}

impl Number for crate::mac_display::SlideMove {}

#[unsafe(no_mangle)]
extern "C" fn loom_ca_inside(handle: u64, page: u64, node: u32, ordinal: u32, context: usize, sink: Option<crate::mac_display::Sink>) -> bool {
    guard(false, || sink.and_then(|sink| crate::mac_display::inside(handle, page, node, ordinal, context, sink)).is_some())
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_page_accessibility_action(
    id: u64,
    revision: u64,
    row: u32,
    action: u32,
    data: *const u8,
    length: usize,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(data, length, |input| {
            crate::page::interaction::accessibility_action(id, revision, row, action, input)
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_page_observe(id: u64, request: *const u8, length: usize) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(request, length, |data| crate::page::observe(id, data))
    })
}

fn loom_page_accessibility(id: u64) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || crate::page::accessibility(id))
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_page_told(id: u64, sensitive: bool, x: f64, y: f64, width: f64, height: f64, recited: *const u32, count: usize) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(recited, count, |recited| {
            crate::page::accessibility_in(id, sensitive, loom_runtime::model::Frame { x, y, width, height }, recited.unwrap_or_default())
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_page_input(id: u64, commands: *const u8, length: usize) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(commands, length, |data| {
            crate::page::interaction::dispatch(id, data)
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_page_advance(id: u64, commands: *const u8, length: usize) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(commands, length, |data| {
            crate::page::step(id, data, crate::page::Output::Advance)
        })
    })
}

#[cfg(target_arch = "x86_64")]
pub fn physics_2d_kernels() -> Kernels {
    if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
        unsafe { Kernels::fused() }
    } else {
        Kernels::default()
    }
}

#[cfg(not(target_arch = "x86_64"))]
pub fn physics_2d_kernels() -> Kernels {
    Kernels::default()
}

pub fn physics_kernels() -> loom_physics::Kernels {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx") && is_x86_feature_detected!("fma") {
        return unsafe { loom_physics::Kernels::fused() };
    }
    loom_physics::Kernels::default()
}

use loom_runtime::display::physics_plans::{Budget, BudgetInput};

#[unsafe(no_mangle)]
extern "C" fn loom_page_physics_budget(page: u64, enabled: bool, limits: Budget, input: BudgetInput) -> bool {
    guard(false, || crate::page::physics_budget(page, enabled.then_some(limits), input).is_some())
}

#[unsafe(no_mangle)]
extern "C" fn loom_blur_frames(width: f64, height: f64, shown: f64, edge: f64, top: bool) -> shapes::LoomBlurFrames {
    guard(Default::default(), || shapes::blur_frames(width, height, shown, edge, top))
}

#[unsafe(no_mangle)]
extern "C" fn loom_blur_stops(output: *mut f64, length: usize) -> u32 {
    guard(FAILED, || {
        if length != 180 {
            return REFUSED;
        }
        fill(no_input(), 0, output, length, |_, out| shapes::blur_stops(out))
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_pixels_draw(
    program: *const f64,
    count: usize,
    images: *const u8,
    image_length: usize,
    mask: *const f32,
    mask_count: usize,
    pixels: *mut u8,
    length: usize,
) -> u32 {
    change(
        (program, count),
        (images, image_length),
        (mask, mask_count),
        (pixels, length),
        pixels::draw,
    )
}

numbers!(pixels::LoomPixelBlur);

#[unsafe(no_mangle)]
pub(super) extern "C" fn loom_pixels_blur(
    pixels: *mut u8,
    length: usize,
    width: usize,
    height: usize,
    stride: usize,
    passes: *const pixels::LoomPixelBlur,
    count: usize,
) -> u32 {
    change(
        (passes, count),
        (no_input(), 0),
        (no_input(), 0),
        (pixels, length),
        |passes, _, _, pixels| pixels::blur(pixels, width, height, stride, passes),
    )
}

use crate::terrain_particles::rules::{
    self, LoomParticleArea, LoomParticleCellRates, LoomParticleFade, LoomParticleKeyframe,
    LoomParticleRate,
};

const _: () = {
    assert!(size_of::<LoomParticleCellRates>() == 3 * size_of::<f64>());
    assert!(size_of::<LoomParticleKeyframe>() == 5 * size_of::<f64>());
    assert!(size_of::<LoomParticleRate>() == 2 * size_of::<f64>());
};

numbers!(LoomParticleCellRates LoomParticleKeyframe LoomParticleRate);

#[unsafe(no_mangle)]
extern "C" fn loom_particle_area(
    width: f64,
    height: f64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> LoomParticleArea {
    guard(LoomParticleArea::default(), || {
        rules::area(width, height, x, y, w, h)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_particle_radians(degrees: f64) -> f64 {
    guard(0.0, || rules::radians(degrees))
}

#[unsafe(no_mangle)]
extern "C" fn loom_sprite_emitter(rate: f64, life: f64, count: usize, limit: usize, strength: f64) -> rules::LoomSpriteEmitter {
    guard(Default::default(), || rules::sprite_emitter(rate, life, count, limit, strength))
}

#[unsafe(no_mangle)]
extern "C" fn loom_sprite_change(playing: bool, next: bool, count: usize, requested: f64, archive: bool, rate: f64) -> rules::LoomSpriteChange {
    guard(Default::default(), || rules::sprite_change(playing, next, count, requested, archive, rate))
}

#[unsafe(no_mangle)]
extern "C" fn loom_particle_duration(value: f64) -> f64 {
    guard(0.0, || rules::duration(value))
}

#[unsafe(no_mangle)]
extern "C" fn loom_particle_clamp_cells(
    input: *const LoomParticleCellRates,
    count: usize,
    max_duration: f64,
    has_max_life: bool,
    max_life: f64,
    output: *mut LoomParticleCellRates,
) -> u32 {
    fill(input, count, output, count, |cells, output| {
        rules::clamp_cells(
            cells,
            max_duration,
            has_max_life.then_some(max_life),
            output,
        )
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_particle_cell_rate_scale(
    input: *const LoomParticleRate,
    count: usize,
    limit: f64,
) -> f64 {
    guard(0.0, || {
        lend(input, count, |rates| {
            rates.map_or(0.0, |rates| rules::cell_rate_scale(rates, limit))
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_particle_keyframes(
    input: *const LoomParticleKeyframe,
    count: usize,
    has_times: bool,
    output: *mut LoomParticleKeyframe,
) -> u32 {
    fill(input, count, output, count, |frames, output| {
        rules::keyframes(has_times, frames, output)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_particle_fade(
    input: *const LoomParticleKeyframe,
    count: usize,
    lifetime: f64,
) -> LoomParticleFade {
    guard(LoomParticleFade::default(), || {
        lend(input, count, |frames| {
            frames.map_or_else(LoomParticleFade::default, |frames| {
                rules::fade(frames, lifetime)
            })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_pose_robot(binary: bool) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || crate::bytes(|| Some(loom_gltf::robot(binary))))
}

#[unsafe(no_mangle)]
extern "C" fn loom_pose_demo() -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || crate::bytes(|| Some(loom_render::scene_pictures::demo_model(false))))
}

use crate::shader::{LoomGlyphCell, LoomGlyphGrid, LoomGlyphMeasure};

numbers!(LoomGlyphMeasure LoomGlyphCell);

#[unsafe(no_mangle)]
pub(super) extern "C" fn loom_shader_glyph_plan(
    input: *const LoomGlyphMeasure,
    count: usize,
    outlines: bool,
    scale: f64,
    output: *mut LoomGlyphCell,
    capacity: usize,
) -> LoomGlyphGrid {
    guard(LoomGlyphGrid::default(), || {
        if count > 256 || capacity != count {
            return LoomGlyphGrid::default();
        }
        let mut grid = None;
        fill(input, count, output, capacity, |input, output| {
            grid = shader::glyph_plan(input, outlines, scale, output);
            grid.is_some()
        });
        grid.unwrap_or_default()
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_shader_program(
    words: *const u64,
    count: usize,
    name: *const u8,
    length: usize,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        let named = name.is_null()
            || lend(name, length, |name| {
                name.and_then(|name| str::from_utf8(name).ok())
                    .is_some_and(loom_shader_program::Program::valid_name)
            });
        if !named {
            return crate::bytes(|| None);
        }
        lend(words, count, shader::program)
    })
}

fn edit<I: Number, O: Number>(
    input: *const I,
    count: usize,
    output: *mut O,
    length: usize,
    work: impl FnOnce(&[I], &mut [O]) -> bool,
) -> u32 {
    edit_from_two(
        (input, count),
        (no_input(), 0),
        (output, length),
        |input, _, out| work(input, out),
    )
}

fn edit_from_two<I: Number, J: Number, O: Number>(
    first: (*const I, usize),
    second: (*const J, usize),
    output: (*mut O, usize),
    work: impl FnOnce(&[I], &[J], &mut [O]) -> bool,
) -> u32 {
    if output.1 == 0 {
        return REFUSED;
    }
    change(first, second, (no_input(), 0), output, |a, b, _, out| {
        work(a, b, out)
    })
}

#[cfg(target_os = "macos")]
numbers!(core_text::Found);

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
unsafe extern "C" fn loom_label_stacked(
    text: *const c_void,
    ellipsis: *const c_void,
    filler: *const c_void,
    attributes: *const c_void,
    font_key: *const c_void,
    font: *const c_void,
    token_key: *const c_void,
    token_value: *const c_void,
    colour_key: *const c_void,
    colours: *const c_void,
    starts: *const isize,
    count: usize,
    ask: core_text::Ask,
    found: *mut core_text::Found,
) -> *const c_void {
    guard(std::ptr::null(), || {
        if overlaps(starts, count, found, 1) {
            return std::ptr::null();
        }
        fn held<'a, K>(object: &'a *const c_void) -> Option<&'a system::Object<K>> {
            unsafe { system::Object::lent(object) }
        }
        lend(starts, count, |starts| {
            lend_written(found, 1, |found| {
                let colours = held(&colour_key).zip(held(&colours)).zip(starts);
                let marks = core_text::Marks {
                    ellipsis: held(&ellipsis)?,
                    filler: held(&filler)?,
                    attributes: held(&attributes)?,
                    font: (held(&font_key)?, held(&font)?),
                    styled: held(&token_key).zip(held(&token_value)),
                    colours: colours.map(|((key, values), starts)| core_text::Colours {
                        key,
                        values,
                        starts,
                    }),
                };
                let (lines, answer) = core_text::stack(held(&text)?, &marks, ask)?;
                *found?.first_mut()? = answer;
                Some(lines.into_raw())
            })
        })
        .unwrap_or(std::ptr::null())
    })
}

#[cfg(target_os = "macos")]
pub(crate) mod system {
    use std::{ffi::c_void, marker::PhantomData, ptr};

    type Raw = *const c_void;
    const FLOAT64: isize = 6;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Span {
        location: isize,
        length: isize,
    }

    #[repr(C)]
    struct ArrayCallbacks {
        version: isize,
        retain: Raw,
        release: Raw,
        description: Raw,
        equal: Raw,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeArrayCallBacks: ArrayCallbacks;
        fn CFRetain(object: Raw) -> Raw;
        fn CFRelease(object: Raw);
        fn CFAttributedStringGetLength(text: Raw) -> isize;
        fn CFAttributedStringGetString(text: Raw) -> Raw;
        fn CFAttributedStringGetAttributes(text: Raw, at: isize, effective: *mut Span) -> Raw;
        fn CFAttributedStringCreate(allocator: Raw, string: Raw, attributes: Raw) -> Raw;
        fn CFAttributedStringCreateWithSubstring(allocator: Raw, text: Raw, span: Span) -> Raw;
        fn CFAttributedStringCreateMutableCopy(allocator: Raw, longest: isize, text: Raw) -> Raw;
        fn CFAttributedStringReplaceAttributedString(text: Raw, span: Span, replacement: Raw);
        fn CFStringGetCharacters(string: Raw, span: Span, into: *mut u16);
        fn CFStringGetLineBounds(
            string: Raw,
            span: Span,
            begin: *mut isize,
            end: *mut isize,
            contents_end: *mut isize,
        );
        fn CFStringGetRangeOfComposedCharactersAtIndex(string: Raw, at: isize) -> Span;
        fn CFDictionaryCreateMutableCopy(allocator: Raw, capacity: isize, source: Raw) -> Raw;
        fn CFDictionarySetValue(dictionary: Raw, key: Raw, value: Raw);
        fn CFNumberCreate(allocator: Raw, kind: isize, value: Raw) -> Raw;
        fn CFArrayCreate(
            allocator: Raw,
            values: *const Raw,
            count: isize,
            callbacks: *const ArrayCallbacks,
        ) -> Raw;
        fn CFArrayGetCount(array: Raw) -> isize;
        fn CFArrayGetValueAtIndex(array: Raw, at: isize) -> Raw;
    }

    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        static kCTKernAttributeName: Raw;
        fn CTTypesetterCreateWithAttributedString(text: Raw) -> Raw;
        fn CTTypesetterSuggestLineBreak(typesetter: Raw, start: isize, width: f64) -> isize;
        fn CTTypesetterSuggestClusterBreak(typesetter: Raw, start: isize, width: f64) -> isize;
        fn CTTypesetterCreateLineWithOffset(typesetter: Raw, span: Span, offset: f64) -> Raw;
        fn CTLineCreateWithAttributedString(text: Raw) -> Raw;
        fn CTLineCreateTruncatedLine(line: Raw, width: f64, kind: u32, token: Raw) -> Raw;
        fn CTLineGetTypographicBounds(
            line: Raw,
            ascent: *mut f64,
            descent: *mut f64,
            leading: *mut f64,
        ) -> f64;
        fn CTLineGetTrailingWhitespaceWidth(line: Raw) -> f64;
    }

    pub enum Text {}
    pub enum Chars {}
    pub enum Attributes {}
    pub enum Value {}
    pub enum List {}
    pub enum Typesetter {}
    pub enum Line {}

    #[repr(transparent)]
    pub struct Object<K>(ptr::NonNull<c_void>, PhantomData<K>);

    impl<K> Object<K> {
        fn created(object: Raw) -> Option<Self> {
            ptr::NonNull::new(object.cast_mut()).map(|held| Self(held, PhantomData))
        }

        pub(super) unsafe fn retained(object: Raw) -> Option<Self> {
            (!object.is_null()).then(|| unsafe { CFRetain(object) }).and_then(Self::created)
        }

        pub(super) unsafe fn lent(object: &Raw) -> Option<&Self> {
            (!object.is_null()).then(|| unsafe { &*ptr::from_ref(object).cast() })
        }

        fn raw(&self) -> Raw {
            self.0.as_ptr()
        }

        pub(super) fn into_raw(self) -> Raw {
            std::mem::ManuallyDrop::new(self).raw()
        }
    }

    impl<K> Clone for Object<K> {
        fn clone(&self) -> Self {
            unsafe { CFRetain(self.raw()) };
            Self(self.0, PhantomData)
        }
    }

    impl<K> Drop for Object<K> {
        fn drop(&mut self) {
            unsafe { CFRelease(self.raw()) }
        }
    }

    impl Object<Text> {
        pub fn len(&self) -> isize {
            unsafe { CFAttributedStringGetLength(self.raw()) }
        }

        pub fn characters(&self, start: isize, into: &mut [u16]) -> bool {
            let length = into.len() as isize;
            if start < 0 || length > self.len() - start {
                return false;
            }
            let span = Span { location: start, length };
            unsafe {
                CFStringGetCharacters(
                    CFAttributedStringGetString(self.raw()),
                    span,
                    into.as_mut_ptr(),
                )
            };
            true
        }

        pub fn composed_length(&self, at: isize) -> Option<isize> {
            (0..self.len()).contains(&at).then(|| unsafe {
                let string = CFAttributedStringGetString(self.raw());
                CFStringGetRangeOfComposedCharactersAtIndex(string, at).length
            })
        }

        pub fn line_bounds(&self, at: isize) -> Option<(isize, isize)> {
            (0..self.len()).contains(&at).then(|| {
                let (mut end, mut contents_end) = (0, 0);
                let span = Span { location: at, length: 0 };
                unsafe {
                    CFStringGetLineBounds(
                        CFAttributedStringGetString(self.raw()),
                        span,
                        ptr::null_mut(),
                        &mut end,
                        &mut contents_end,
                    )
                };
                (contents_end, end)
            })
        }

        pub fn attributes(&self, at: isize) -> Option<Object<Attributes>> {
            if !(0..self.len()).contains(&at) {
                return None;
            }
            unsafe {
                Object::retained(CFAttributedStringGetAttributes(self.raw(), at, ptr::null_mut()))
            }
        }

        pub fn new(string: &Object<Chars>, attributes: &Object<Attributes>) -> Option<Self> {
            Self::created(unsafe {
                CFAttributedStringCreate(ptr::null(), string.raw(), attributes.raw())
            })
        }

        pub fn prefix(&self, count: isize) -> Option<Self> {
            if !(0..=self.len()).contains(&count) {
                return None;
            }
            let span = Span { location: 0, length: count };
            Self::created(unsafe {
                CFAttributedStringCreateWithSubstring(ptr::null(), self.raw(), span)
            })
        }

        pub fn followed_by(&self, tail: &Self) -> Option<Self> {
            let joined = Self::created(unsafe {
                CFAttributedStringCreateMutableCopy(ptr::null(), 0, self.raw())
            })?;
            let span = Span { location: self.len(), length: 0 };
            unsafe { CFAttributedStringReplaceAttributedString(joined.raw(), span, tail.raw()) };
            Some(joined)
        }
    }

    impl Object<Attributes> {
        pub fn with(&self, key: &Object<Chars>, value: &Object<Value>) -> Option<Self> {
            self.set(key.raw(), value.raw())
        }

        pub fn with_kern(&self, kern: f64) -> Option<Self> {
            let number = Object::<Value>::created(unsafe {
                CFNumberCreate(ptr::null(), FLOAT64, (&raw const kern).cast())
            })?;
            self.set(unsafe { kCTKernAttributeName }, number.raw())
        }

        fn set(&self, key: Raw, value: Raw) -> Option<Self> {
            let copy = Self::created(unsafe {
                CFDictionaryCreateMutableCopy(ptr::null(), 0, self.raw())
            })?;
            unsafe { CFDictionarySetValue(copy.raw(), key, value) };
            Some(copy)
        }
    }

    impl Object<List> {
        pub fn of<'a>(lines: impl Iterator<Item = &'a Object<Line>>) -> Option<Self> {
            let values: Vec<Raw> = lines.map(Object::raw).collect();
            Self::created(unsafe {
                CFArrayCreate(
                    ptr::null(),
                    values.as_ptr(),
                    values.len() as isize,
                    &raw const kCFTypeArrayCallBacks,
                )
            })
        }

        pub fn value(&self, at: usize) -> Option<Object<Value>> {
            let at = isize::try_from(at).ok()?;
            if at >= unsafe { CFArrayGetCount(self.raw()) } {
                return None;
            }
            unsafe { Object::retained(CFArrayGetValueAtIndex(self.raw(), at)) }
        }
    }

    pub struct Setter {
        held: Object<Typesetter>,
        length: isize,
    }

    impl Setter {
        pub fn new(text: &Object<Text>) -> Option<Self> {
            let held = Object::created(unsafe { CTTypesetterCreateWithAttributedString(text.raw()) })?;
            Some(Self { held, length: text.len() })
        }

        pub fn suggest_line(&self, start: isize, width: f64) -> Option<isize> {
            (0..self.length)
                .contains(&start)
                .then(|| unsafe { CTTypesetterSuggestLineBreak(self.held.raw(), start, width) })
        }

        pub fn suggest_cluster(&self, start: isize, width: f64) -> Option<isize> {
            (0..self.length)
                .contains(&start)
                .then(|| unsafe { CTTypesetterSuggestClusterBreak(self.held.raw(), start, width) })
        }

        pub fn line(&self, start: isize, count: isize, offset: f64) -> Option<Object<Line>> {
            if start < 0 || count <= 0 || count > self.length - start {
                return None;
            }
            let span = Span { location: start, length: count };
            Object::created(unsafe {
                CTTypesetterCreateLineWithOffset(self.held.raw(), span, offset)
            })
        }
    }

    impl Object<Line> {
        pub fn new(text: &Object<Text>) -> Option<Self> {
            Self::created(unsafe { CTLineCreateWithAttributedString(text.raw()) })
        }

        pub fn truncated(&self, width: f64, kind: u32, mark: &Self) -> Option<Self> {
            Self::created(unsafe { CTLineCreateTruncatedLine(self.raw(), width, kind, mark.raw()) })
        }

        pub fn width(&self) -> f64 {
            let none = ptr::null_mut();
            unsafe { CTLineGetTypographicBounds(self.raw(), none, none, none) }
        }

        pub fn trailing(&self) -> f64 {
            unsafe { CTLineGetTrailingWhitespaceWidth(self.raw()) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{bytes, keep};
    use std::{
        panic::panic_any,
        ptr::{null, null_mut, without_provenance},
    };

    #[test]
    fn scroll_offsets_and_end_anchors() {
        use loom_runtime::layout::request::Anchor;
        let offset = |value, content: f64, viewport: f64| loom_motion::clamped(value, (content - viewport).max(0.));
        assert_eq!(offset(-10., 200., 100.), 0.);
        assert_eq!(offset(150., 200., 100.), 100.);
        assert_eq!(offset(10., 50., 100.), 0.);
        for name in ["bottom", "trailing", "end"] {
            assert_eq!(Anchor::named(name), Anchor::End, "{name}");
        }
        assert_ne!(Anchor::named("leading"), Anchor::End);
    }

    #[test]
    fn a_finished_scroll_flight_has_no_time_left() {
        assert_eq!(loom_scroll_displayed(0., 0., 0., 10., 12.).remaining, 0.);
    }

    #[test]
    fn a_pager_keeps_the_leading_offset_in_a_right_to_left_strip() {
        use loom_runtime::{layout::{box_model::Size, request::{Anchor, Seen, element_offset}, tree::Point}, model::Frame};
        let cell = Frame { x: 150., y: 0., width: 40., height: 20. };
        let view = Seen {
            viewport: Frame { x: 0., y: 0., width: 100., height: 50. },
            size: Size { width: 100., height: 50. },
            offset: Point { x: 20., y: 0. },
            insets: [0., 0.],
        };
        let target = |pager: bool| element_offset(cell, view, true, !pager, Anchor::named("leading"), 8.).unwrap();
        assert_eq!(target(false), 102.);
        assert_eq!(target(true), 178.);
    }

    #[test]
    fn span_plan_rejects_aliasing_short_buffers_and_invalid_lengths() {
        let mark = SpanFields { start: 1, length: 1, slots: [1, 2, 3, 4, 5, 6] };
        let mut output = [mark; 4];
        let ptr = output.as_mut_ptr();
        assert_eq!(loom_span_plan(3, ptr, 1, ptr, 3), 0);
        assert_eq!(loom_span_plan(3, &mark, 1, ptr, 2), 0);
        assert_eq!(loom_span_plan(3, &mark, usize::MAX, ptr, 3), 0);
        assert_eq!(loom_span_plan(3, &mark, 1, ptr, usize::MAX), 0);
        assert_eq!(loom_span_plan(3, &mark, 1, null_mut(), 3), 0);
        assert_eq!(loom_span_plan(3, null(), 1, ptr, 3), 0);
        assert_eq!(loom_span_plan(3, &mark, 0, ptr, 1), 1);
        assert_eq!(output[0], SpanFields { length: 3, ..Default::default() });
        assert_eq!(loom_span_plan(3, &mark, 1, ptr, 3), 3);
        assert_eq!(output[1], mark);
        assert_eq!(output[3], mark);
    }

    #[test]
    fn reel_calls_leave_refused_buffers_untouched() {
        let mut output = [17u64, 42];
        let numbers = output.as_mut_ptr();
        let bytes = numbers.cast::<u8>().wrapping_add(3);
        assert_eq!(loom_reel_show(1, bytes, 8, 4, 4, true, false, numbers, 2).count, 0);
        assert_eq!(output, [17, 42]);
        assert!(!loom_reel_delivered(1, 4, bytes, 8, numbers, 2));
        assert_eq!(output, [17, 42]);
    }

    #[test]
    fn page_navigation_matches_the_swift_recording() {
        nav::replay::compare(loom_nav_swipe);
    }

    #[test]
    fn editing_an_initialized_buffer_keeps_the_background_and_checks_both_ranges() {
        let mut out = [4u32, 9];
        let at = out.as_mut_ptr();
        let blend = |a: &[u32], b: &mut [u32]| {
            b[0] += a[0];
            true
        };
        let src = [2u32];
        assert_eq!(edit(at, 1, at, 2, blend), REFUSED);
        assert_eq!(edit(null(), 1, at, 2, blend), REFUSED);
        assert_eq!(edit(src.as_ptr(), 1, null_mut(), 2, blend), REFUSED);
        assert_eq!(
            edit(src.as_ptr(), 1, at.wrapping_byte_add(1), 1, blend),
            REFUSED
        );
        assert_eq!(edit(src.as_ptr(), 1, at, usize::MAX, blend), REFUSED);
        assert_eq!(edit(src.as_ptr(), 1, at, 2, |_, _| panic!("test")), FAILED);
        assert_eq!(edit(src.as_ptr(), 1, at, 2, blend), DONE);
        assert_eq!(out, [6, 9]);
    }

    #[test]
    fn path_data_returns_the_exact_prefix_and_required_space() {
        let text = b"M-0 0.9007199254740993 2 3 A0 5 0 014 5L6";
        let mut output = [0.; 9];
        let parse = |values: &mut [f64]| loom_path_data(text.as_ptr(), text.len(), Default::default(), values.as_mut_ptr(), values.len());
        let size = parse(&mut output[..8]);
        assert_eq!((size.length, size.whole), (9, false));
        assert!(!parse(&mut output).whole);
        assert_eq!(output.map(f64::to_bits), [0., -0., 0.9007199254740993, 1., 2., 3., 1., 4., 5.].map(f64::to_bits));
        let out = output.as_mut_ptr();
        assert_eq!(loom_path_data(out.cast(), 8, Default::default(), out, 9).length, 0);
    }

    #[test]
    fn path_data_produces_layer_curves_and_placed_mask_commands() {
        let text = b"M0 0 Q3 6 6 0 Z";
        let read = |target, values: &mut [f64]| loom_path_data(text.as_ptr(), text.len(), target, values.as_mut_ptr(), values.len());
        let mut out = [0.; 13];
        let target = PathTarget { kind: 1, ..Default::default() };
        let size = read(target, &mut out);
        assert_eq!((size.whole, size.length), (true, 11));
        assert_eq!(&out[..11], &[0., 0., 0., 3., 2., 4., 4., 4., 6., 0., 4.]);
        let target = PathTarget { kind: 2, x: 1., y: 20., width: 12., height: 12., box_width: 6., box_height: 6. };
        assert_eq!(read(target, &mut out[..4]).length, 13);
        assert!(read(target, &mut out).whole);
        assert_eq!(out, [0., 3., 0., 1., 20., 2., 5., 12., 9., 12., 13., 20., 3.]);
        assert!(loom_pixels::bounds(&out).unwrap().is_some());
        assert!(!read(PathTarget { box_width: 0., ..target }, &mut out).whole);
    }

    #[test]
    fn path_data_limits_the_whole_string_instead_of_one_coordinate() {
        let mut text = format!("M1.{} 1", "0".repeat(loom_vectors::path::MAX_BYTES - 5));
        let mut values = [0.; 3];
        let mut parse = |s: &str| loom_path_data(s.as_ptr(), s.len(), Default::default(), values.as_mut_ptr(), values.len());
        assert!(parse(&text).whole);
        text.push(' ');
        assert_eq!(parse(&text).length, 0);
        assert_eq!(values, [0., 1., 1.]);
    }

    #[test]
    fn path_data_keeps_finished_commands_and_reads_numbers_as_their_text() {
        let mut values = vec![0.; 100_000];
        let mut parse = |s: &str| {
            let size = loom_path_data(s.as_ptr(), s.len(), Default::default(), values.as_mut_ptr(), values.len());
            (size.whole, values[..size.length].to_vec())
        };
        for tail in ["!", " L7", " A1 2 0 0", " C1 2 3 4 5", "\0L7 8"] {
            let (whole, found) = parse(&format!("M-0 1 2 3 A0 5 0 014 5{tail}"));
            assert!(!whole, "{tail:?}");
            assert_eq!(found, [0., -0., 1., 1., 2., 3., 1., 4., 5.], "{tail:?}");
            assert_eq!(found[1].to_bits(), (-0f64).to_bits());
        }
        let (whole, found) = parse(&format!("M0 0{}", "h1".repeat(32_766)));
        assert!(whole && found.len() == 3 * 32_767);
        assert_eq!(found[found.len() - 2..], [32_766., 0.]);
        let mut seed = 7u64;
        let mut next = |limit: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % limit
        };
        let mut numbers: Vec<String> = ["0", "-0", "+0", "-0.0", "00012.50", "5.", ".5", "-.25", "+7", "0.1", "53.3888407", "1000000000",
            "999999999.999999", "123456789.123456", "123456789.1234567", "0.000000000000001", "0.12345678901234567890",
            "000000000000000000001", "900719.9254740992", "900719.9254740993", "0.9007199254740993", "0.0000000000000000001",
            "0.00000000000000000001", "1e3", "9E-1", "9.5", "91", "-2.5E-3", "1e-320"].map(String::from).into();
        for _ in 0..4_000 {
            let mut number = ["", "-", "+"][next(3) as usize].to_string();
            for _ in 0..1 + next(9) { number += &next(10).to_string(); }
            if next(2) == 0 {
                number.push('.');
                for _ in 0..next(19) { number += &next(10).to_string(); }
            }
            if next(8) == 0 { number += &format!("e-{}", next(100)); }
            numbers.push(number);
        }
        for number in &numbers {
            let expected: f64 = number.parse().unwrap();
            assert_eq!(parse(&format!("M{number} 1")).1[1].to_bits(), expected.to_bits(), "{number}");
        }
        for number in ["1000000001", "-1000000000.01", "999999999999999", "1e10", "1000000000000000000000", "-", ".", "1e400"] {
            assert!(!parse(&format!("M{number} 1")).0, "{number}");
        }
    }

    #[test]
    fn shader_handles_are_typed_and_a_run_is_bounded_before_execution() {
        const L: u64 = 1 << 32;
        let words = [
            3,
            L,
            L,
            L + 1,
            2 * L + 5,
            0,
            L,
            48,
            L + 1,
            L + 2,
            3,
            L + 3,
            13,
            48,
            L + 2,
            0,
            1,
        ];
        let program = |words: *const u64, count| loom_shader_program(words, count, null(), 0);
        assert_eq!(program(null(), 1).state, REFUSED);
        for n in 0..words.len() {
            assert_eq!(program(words.as_ptr(), n).state, REFUSED);
        }
        for name in [&b""[..], b"1s", b"a b", &[0xff]] {
            let refused = loom_shader_program(words.as_ptr(), words.len(), name.as_ptr(), name.len());
            assert_eq!((refused.state, refused.length), (REFUSED, 0));
        }
        let named = loom_shader_program(words.as_ptr(), words.len(), b"s".as_ptr(), 1);
        assert_eq!((named.state, named.length), (DONE, 0));
        assert!(free(named.id));
        let p = program(words.as_ptr(), words.len());
        assert_eq!((p.state, p.length), (DONE, 0));
        let text = |s: &str| [&[5], &(s.len() as u32).to_le_bytes()[..], s.as_bytes()].concat();
        let int = |n: u64| [&[3], &n.to_le_bytes()[..]].concat();
        let list = |items: &[Vec<u8>]| {
            [&[6], &(items.len() as u32).to_le_bytes()[..], &items.concat()].concat()
        };
        let library = |blocks: &[Vec<u8>]| {
            let input = [b"LPI1".to_vec(), list(&[text("a.loom"), list(blocks)])].concat();
            let answer = loom_shader_source(0, input.as_ptr(), input.len());
            let bytes = find::<Vec<u8>>(answer.id).unwrap().to_vec();
            assert!(free(answer.id));
            bytes
        };
        let block = |id: u64, name: &str| list(&[int(3), int(id), text(name)]);
        let empty = library(&[]);
        let made = library(&[block(p.id, "s")]);
        let line = b"#line 3 \"a.loom\"\n";
        assert!(made[empty.len()..].starts_with(line));
        let source = str::from_utf8(&made[empty.len() + line.len()..]).unwrap();
        assert!(source.starts_with("LOOM_FILL(s)"));
        let given = list(&[int(3), text(source.strip_suffix('\n').unwrap())]);
        assert_eq!(library(&[given]), made);
        assert_eq!(library(&[block(p.id, "a b"), block(0, "s")]), empty);
        let source_bytes = bytes(|| Some(made));
        assert_eq!(source_bytes.state, DONE);
        assert_eq!(library(&[block(source_bytes.id, "s")]), empty);
        assert!(free(source_bytes.id));
        assert!(free(p.id));
        assert_eq!(library(&[block(p.id, "s")]), empty);
        assert!(!free(p.id));
    }

    #[test]
    fn a_pointer_between_two_elements_is_refused() {
        let (text, numbers) = ([0x61, 0x62], [1.0, 2.0]);
        for shift in 0..=8 {
            let number = numbers.as_ptr().wrapping_byte_add(shift);
            let first = lend::<f64, _>(number, 1, |numbers| numbers.map(|numbers| numbers[0]));
            assert_eq!(first.is_some(), shift % 8 == 0);
        }
    }

    #[test]
    fn digest_requires_an_exact_output_buffer() {
        let mut output = [0; 33];
        for length in [31, 33, 32] {
            let status = loom_wire_sha256_digest(b"abc".as_ptr(), 3, output.as_mut_ptr(), length);
            assert_eq!(status, if length == 32 { DONE } else { REFUSED });
            if length != 32 {
                assert_eq!(output, [0; 33]);
            }
        }
        assert_eq!(output[..32], sha256::digest(b"abc"));
        assert_eq!(output[32], 0);
    }

    #[test]
    fn time_in_the_window_follows_the_glide_in_both_directions() {
        let edges = loom_motion::Edges { furthest: 20_000., length: 400., bounces_at_start: false, bounces_at_end: false };
        for velocity in [12_000., -12_000.] {
            let plan = GlidePlan::new(50., 10_000., velocity, edges, 2., None);
            let handle = crate::keep(|_| 0, || Some(plan));
            let stay = |top, now| loom_course_time(handle.id, 0., 0., top, top + 100., 400., now);
            let mut travel = 500.;
            while travel < (plan.rest() - 10_000.).abs() - 500. {
                let top = 10_000. + velocity.signum() * travel;
                let (entry, exit) = if velocity > 0. { (top - 400., top + 100.) } else { (top + 100., top - 400.) };
                let enters = plan.time_reaching(entry);
                let leaves = plan.time_reaching(exit);
                assert!((loom_glide_offset(handle.id, enters) - entry).abs() <= 2.);
                assert!((loom_glide_offset(handle.id, leaves) - exit).abs() <= 2.);
                assert!((stay(top, 50.) - (leaves - enters)).abs() <= 1e-9);
                assert_eq!(stay(top, leaves + 0.01), 0.);
                travel += 700.;
            }
            assert_eq!(stay(plan.rest(), 50.), f64::INFINITY);
            assert_eq!(stay(plan.rest() + velocity.signum() * 2000., 50.), f64::INFINITY);
            assert!(loom_bridge_free(handle.id));
        }
    }

    #[test]
    fn a_call_writes_straight_into_a_buffer() {
        let double = |input: &[u16], output: &mut [f32]| {
            assert!(input != [0], "a panic on purpose");
            let is_whole = input.len() == output.len();
            for (place, &number) in output.iter_mut().zip(input).filter(|_| is_whole) {
                *place = f32::from(number) * 2.0;
            }
            is_whole
        };
        let (input, mut output) = ([1, 2, 3], [7.0; 3]);
        let place = output.as_mut_ptr();
        assert_eq!(fill(input.as_ptr(), 3, place, usize::MAX, double), REFUSED);
        assert_eq!(fill(null(), 3, place, 3, double), REFUSED);
        assert_eq!(fill(input.as_ptr(), 3, null_mut(), 3, double), REFUSED);
        assert_eq!(output, [7.0; 3]);
        let place = output.as_mut_ptr();
        assert_eq!(fill([0].as_ptr(), 1, place, 1, double), FAILED);
        assert_eq!(output, [0.0, 7.0, 7.0]);
        assert_eq!(
            fill(input.as_ptr(), 2, output.as_mut_ptr(), 3, double),
            REFUSED
        );
        assert_eq!(output, [0.0; 3]);
        assert_eq!(
            fill(input.as_ptr(), 3, output.as_mut_ptr(), 3, double),
            DONE
        );
        assert_eq!(output, [2.0, 4.0, 6.0]);
    }

    #[test]
    fn an_input_and_an_output_that_overlap_are_refused() {
        let mut shared = [1u32, 2, 3, 4];
        let start = shared.as_mut_ptr();
        for (shift, count, expected) in
            [(0, 2, REFUSED), (2, 1, REFUSED), (4, 2, DONE), (0, 0, DONE)]
        {
            let input = start.cast::<u16>().wrapping_add(shift);
            assert_eq!(fill(input, count, start, 2, |_, _| true), expected);
        }
        let input = start.cast::<u16>().wrapping_add(3);
        assert_eq!(
            fill(input, 2, start.wrapping_add(2), 2, |_, _| true),
            REFUSED
        );
        assert_eq!(fill(input, 1, start.wrapping_add(2), 2, |_, _| true), DONE);
        assert_eq!(shared, [0; 4]);
    }

    #[test]
    fn a_buffer_that_was_never_written_is_filled_before_the_call() {
        let mut buffer = Box::<[u32; 4]>::new_uninit();
        let sum = |_: &[u8], output: &mut [u32]| {
            output[0] = output.iter().sum::<u32>() + 1;
            true
        };
        assert_eq!(
            fill([1].as_ptr(), 1, buffer.as_mut_ptr().cast(), 4, sum),
            DONE
        );
        assert_eq!(*unsafe { buffer.assume_init() }, [1, 0, 0, 0]);
    }

    #[test]
    fn a_document_is_refused_without_its_bytes_and_past_its_limits() {
        let text = b"{\"b\":[1],\"a\":\"\\n\"}";
        let read = |text, count, nodes| {
            let answer = loom_wire_bytes_json(text, count, nodes, 2, true, false);
            assert!(answer.state == REFUSED || free(answer.id));
            (answer.state, answer.length)
        };
        assert_eq!(read(null(), text.len(), 9), (REFUSED, 0));
        assert_eq!(read(text.as_ptr(), text.len() - 1, 9), (REFUSED, 0));
        assert_eq!(read(text.as_ptr(), text.len(), 3), (REFUSED, 0));
        assert_eq!(read(text.as_ptr(), text.len(), 4), (DONE, 47));
    }

    #[test]
    fn each_of_two_inputs_is_checked() {
        let (words, mut shared) = ([1u16, 2], [3u32, 4, 5, 6]);
        let (start, free) = (shared.as_mut_ptr(), (words.as_ptr(), 2));
        let add = |words: &[u16], numbers: &[u32], output: &mut [u32]| {
            output[0] = u32::from(words[1]) + numbers[1];
            true
        };
        let ask = |first, second| fill_from_two(first, second, (start, 2), add);
        assert_eq!(ask(free, (start.wrapping_add(1).cast_const(), 2)), REFUSED);
        assert_eq!(
            ask((start.cast_const().cast(), 2), (start.wrapping_add(2), 2)),
            REFUSED
        );
        assert_eq!(ask(free, (null(), 2)), REFUSED);
        assert_eq!(
            ask(free, (start.wrapping_add(2).wrapping_byte_add(1), 1)),
            REFUSED
        );
        assert_eq!(ask(free, (start.wrapping_add(2), usize::MAX)), REFUSED);
        assert_eq!(shared, [3, 4, 5, 6]);
        let start = shared.as_mut_ptr();
        let second = (start.wrapping_add(2).cast_const(), 2);
        assert_eq!(fill_from_two(free, second, (start, 2), add), DONE);
        assert_eq!(shared, [8, 0, 5, 6]);
    }

    #[test]
    fn values_of_assets_need_a_whole_input_and_known_limits() {
        let limits = |nodes| LoomAssetLimits {
            input_bytes: 64 << 10,
            nodes,
            depth: 24,
        };
        let request =
            b"\0\0\0\x02LAS1\0\x01\x01\0\0\0\0\x03\0\0\0\0\0\0\0\x01\0\0\0\0\0\0\0\x01\0\0\0\0[]";
        let states = |input, length| {
            [
                loom_asset_values_json(input, length, limits(8192), false, false),
                loom_asset_answer(input, length),
            ]
            .map(|answer| {
                assert_eq!(loom_bridge_free(answer.id), answer.state == DONE);
                answer.state
            })
        };
        assert_eq!(states(request.as_ptr(), request.len()), [REFUSED, DONE]);
        assert_eq!(states(b"[]".as_ptr(), 2), [DONE, REFUSED]);
        let answer = loom_asset_values_json(b"[]".as_ptr(), 2, limits(8191), false, false);
        assert_eq!(answer.state, REFUSED);
        for (input, length) in [
            (null(), 0),
            (null(), 2),
            (without_provenance(1), 0),
            (request.as_ptr(), usize::MAX),
        ] {
            assert_eq!(states(input, length), [REFUSED; 2]);
            assert!(!loom_asset_values_check(input, length, limits(8192)));
        }
        let answer = loom_asset_values_json(b"[]".as_ptr(), 2, limits(8192), false, false);
        let reply = find::<Vec<u8>>(answer.id).unwrap();
        assert!(loom_bridge_free(answer.id));
        let check = |nodes| loom_asset_values_check(reply.as_ptr(), reply.len(), limits(nodes));
        assert!(check(8192));
        assert!(!check(8193));
    }

    #[test]
    fn a_change_keeps_the_numbers_in_the_buffer() {
        let (words, bytes, floats, mut shared) = ([1u16, 2], [3u8, 4], [0.5f32], [5u32, 6, 7]);
        let start = shared.as_mut_ptr();
        let add = |words: &[u16], bytes: &[u8], floats: &[f32], output: &mut [u32]| {
            assert_ne!(bytes[0], 0, "a panic on purpose");
            output[0] += u32::from(words[1]) + u32::from(bytes[1]);
            output[0] = (output[0] as f32 * floats[0]) as u32;
            floats.len() == 1
        };
        let (first, second, third) = (
            (words.as_ptr(), 2),
            (bytes.as_ptr(), 2),
            (floats.as_ptr(), 1),
        );
        let output = (start, 2);
        let overlap = start.cast_const().wrapping_add(1);
        assert_eq!(
            change((overlap.cast(), 2), second, third, output, add),
            REFUSED
        );
        assert_eq!(
            change(first, (overlap.cast(), 2), third, output, add),
            REFUSED
        );
        assert_eq!(
            change(first, second, (overlap.cast(), 1), output, add),
            REFUSED
        );
        assert_eq!(change(first, second, (null(), 1), output, add), REFUSED);
        assert_eq!(change(first, second, third, (null_mut(), 2), add), REFUSED);
        assert_eq!(change(first, ([0].as_ptr(), 1), third, output, add), FAILED);
        assert_eq!(shared, [5, 6, 7]);
        let output = (shared.as_mut_ptr(), 2);
        assert_eq!(change(first, second, third, output, add), DONE);
        assert_eq!(shared, [5, 6, 7]);
        let output = (shared.as_mut_ptr(), 2);
        assert_eq!(
            change(first, second, ([1.0].as_ptr(), 1), output, add),
            DONE
        );
        assert_eq!(shared, [11, 6, 7]);
    }

    #[test]
    fn each_part_of_a_signature_is_checked() {
        let (bytes, free) = ([0x30u8, 0], without_provenance(1));
        let check = |first, second, third| loom_signatures_verify(first, 2, second, 2, third, 2);
        for part in [bytes.as_ptr(), null()] {
            assert!(!check(part, bytes.as_ptr(), bytes.as_ptr()));
            assert!(!check(bytes.as_ptr(), part, bytes.as_ptr()));
            assert!(!check(bytes.as_ptr(), bytes.as_ptr(), part));
        }
        assert!(!loom_signatures_verify(free, 0, free, 0, free, 0));
        for (message, length) in [
            (bytes.as_ptr(), 2),
            (null(), 2),
            (free, 0),
            (free, usize::MAX),
        ] {
            assert_eq!(loom_signatures_record(message, length).state, REFUSED);
        }
    }

    #[test]
    fn a_length_of_0_never_reads_the_pointer() {
        let empty = bytes(|| Some(Vec::new()));
        assert_eq!((empty.length, empty.state), (0, DONE));
        assert!(!loom_bridge_read(empty.id, null_mut(), 0));
        assert!(loom_bridge_read(empty.id, std::ptr::dangling_mut(), 0));
        assert!(loom_bridge_free(empty.id));
    }

    #[test]
    fn short_inputs_reject_null_and_oversized_buffers() {
        assert!(lend_short(null(), 1, |input| input.is_none()));
        assert!(lend_short(null(), LONGEST_INPUT + 1, |input| input.is_none()));
        let data = [0u8; 1];
        assert!(lend_short(data.as_ptr(), LONGEST_INPUT + 1, |input| input.is_none()));
    }

    #[test]
    fn an_empty_first_input_does_not_hide_an_overlap() {
        let mut result = [7_f32; 4];
        let out = result.as_mut_ptr();
        assert_eq!(
            fill_from_two((no_input(), 0), (out.cast_const(), 1), (out, 4), |_, _, _| true),
            REFUSED
        );
        assert_eq!(result, [7.; 4]);
    }

    #[test]
    fn an_answer_goes_only_into_a_whole_buffer_until_it_is_freed() {
        let answer = bytes(|| Some(vec![0, 0, 0, 0, 2, 0, 0, 0]));
        let mut buffer = [7; 9];
        assert_eq!(answer.length, 8);
        assert!(!loom_bridge_read(answer.id, null_mut(), 8));
        for length in [0, 7, 9, isize::MAX as usize + 1, usize::MAX] {
            assert!(!loom_bridge_read(answer.id, buffer.as_mut_ptr(), length));
        }
        assert_eq!(buffer, [7; 9]);
        assert!(loom_bridge_read(answer.id, buffer.as_mut_ptr(), 8));
        assert_eq!(buffer, [0, 0, 0, 0, 2, 0, 0, 0, 7]);
        assert!(loom_bridge_free(answer.id));
        assert!(!loom_bridge_free(answer.id));
        assert!(!loom_bridge_read(answer.id, buffer.as_mut_ptr(), 8));
    }

    #[test]
    fn an_answer_is_read_as_its_whole_little_endian_numbers() {
        let pattern = [0xff, 0x00, 0x80, 0x01, 0x7f, 0xfe, 0x00];
        for length in 0..=1025 {
            let sent = (0..length)
                .map(|at| pattern[at % 7] ^ (at / 7) as u8)
                .collect::<Vec<u8>>();
            let expected = (0..length / 4)
                .map(|at| {
                    (0..4).fold(0, |number, byte| {
                        number | u32::from(sent[at * 4 + byte]) << (8 * byte)
                    })
                })
                .collect::<Vec<u32>>();
            let answer = bytes(|| Some(sent));
            let count = expected.len();
            let mut numbers = vec![7; count + 1];
            let start = numbers.as_mut_ptr();
            assert!(!loom_bridge_read_numbers(answer.id, null_mut(), count));
            for other in [count + 1, count.wrapping_sub(1), usize::MAX] {
                assert!(!loom_bridge_read_numbers(answer.id, start, other));
            }
            assert!(numbers.iter().all(|&number| number == 7));
            assert!(loom_bridge_read_numbers(
                answer.id,
                numbers.as_mut_ptr(),
                count
            ));
            assert_eq!(numbers[..count], expected);
            assert_eq!(numbers[count], 7);
            assert!(loom_bridge_free(answer.id));
            assert!(!loom_bridge_read_numbers(
                answer.id,
                numbers.as_mut_ptr(),
                count
            ));
        }
    }

    #[test]
    fn a_buffer_that_overlaps_the_answer_is_refused() {
        let answer = bytes(|| Some(vec![1, 2, 3, 4]));
        let kept = find::<Vec<u8>>(answer.id).unwrap();
        let start = kept.as_ptr().cast_mut();
        assert!(!loom_bridge_read(answer.id, start, 4));
        assert!(loom_bridge_free(answer.id));
    }

    #[test]
    fn a_panic_becomes_an_error() {
        struct Fragile;
        impl Drop for Fragile {
            fn drop(&mut self) {
                panic!("a panic on purpose");
            }
        }
        let failed = guard(FAILED_ANSWER, || bytes(|| panic!("a panic on purpose")));
        assert_eq!(failed, FAILED_ANSWER);
        assert_eq!(guard(FAILED, || panic_any(Fragile)), FAILED);
        let fragile = keep(|_| 0, || Some(Fragile));
        assert!(!loom_bridge_free(fragile.id));
        assert!(find::<Fragile>(fragile.id).is_none());
        assert_eq!(bytes(|| Some(vec![1, 2])).state, DONE);
    }

    #[test]
    fn all_extra_buffers_are_checked_before_writing() {
        let mut output = [9u8; 4];
        let start = output.as_mut_ptr();
        let input = [7u8; 4];
        let ask = |buffers| {
            pass(
                ([1u32].as_ptr(), 1),
                ([1f32].as_ptr(), 1),
                (no_input(), 0),
                buffers,
                (start, 4),
                true,
                |_, _, _, parts, out| {
                    assert_eq!(parts, [&input[..]; 6]);
                    out.copy_from_slice(parts[5]);
                    true
                },
            )
        };
        let valid = [(input.as_ptr(), 4); 6];
        for i in 0..6 {
            for bad in [
                (null(), 0),
                (null(), 1),
                (input.as_ptr(), usize::MAX),
                (start.wrapping_add(3).cast_const(), 1),
            ] {
                let mut buffers = valid;
                buffers[i] = bad;
                assert_eq!(ask(buffers), REFUSED);
                assert_eq!(output, [9; 4]);
            }
        }
        assert_eq!(ask(valid), DONE);
        assert_eq!(output, [7; 4]);
        let failed = pass(
            ([1u32].as_ptr(), 1),
            ([1f32].as_ptr(), 1),
            (no_input(), 0),
            valid,
            (output.as_mut_ptr(), 4),
            true,
            |_, _, _, _, _| panic!("a panic on purpose"),
        );
        assert_eq!(failed, FAILED);
        assert_eq!(output, [0; 4]);
    }
}

#[cfg(test)]
mod page_tests {
    use super::*;

    fn document() -> Vec<u8> {
        let hex = "4c4f4f4d040004000473697a6507236666303030300467726f770001010328000201010003010000030a06000101000001011100030a01000b00031411000502000001030000000700";
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    fn list(items: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = vec![6];
        bytes.extend_from_slice(&(items.len() as u32).to_le_bytes());
        for item in items {
            bytes.extend_from_slice(item);
        }
        bytes
    }

    fn int(n: i64) -> Vec<u8> {
        let mut b = vec![3];
        b.extend_from_slice(&n.to_le_bytes());
        b
    }
    fn packet(events: Vec<u8>, slots: Vec<u8>) -> Vec<u8> {
        let surface = list(&[
            int(100),
            int(80),
            int(0),
            int(1),
            int(1),
            int(0),
            vec![0],
            int(0),
        ]);
        let mut bytes = b"LPI1".to_vec();
        bytes.extend(list(&[surface, list(&[]), events, slots]));
        bytes
    }
    fn read(answer: LoomBridgeAnswer) -> Vec<u8> {
        assert_eq!(answer.state, DONE);
        let mut bytes = vec![0; answer.length];
        assert!(loom_bridge_read(answer.id, bytes.as_mut_ptr(), bytes.len()));
        assert!(loom_bridge_free(answer.id));
        bytes
    }
    fn frame(answer: LoomBridgeAnswer) -> Vec<u8> {
        let bytes = read(answer);
        assert!(bytes.starts_with(b"LPF1"));
        bytes
    }

    fn packed(fields: &[Vec<u8>]) -> Vec<u8> {
        [b"LPI1".to_vec(), list(fields)].concat()
    }

    mod selection;
    mod code_field;
    mod people;
    mod key_entry;
    mod search_field;
    mod search_focus;
    mod time_picker;

    #[test]
    fn glass_press_answers_include_the_pressed_pane_and_its_frame() {
        let id = crate::page::motion_tests::test_page(r##"state taps = 0
        ZStack {
            if true { Rect().frame(width: 40, height: 30).glass(interactive: true, ancestorPress: true) }
        }.frame(width: 90, height: 60).ripple("#00000000").onTap { taps += 1 }.onLongPress { taps += 10 }"##);
        let send = |event, time| {
            let input = packed(&[b"\x05\x12\0\0\0pointerWithRipples".to_vec(), event, int(170), int(680), int(0), int(time), vec![2], int(3), int(0)]);
            let packet = [b"LPS1".to_vec(), input].concat();
            read(crate::page::step(id, Some(&packet), crate::page::Output::Advance))
        };
        let down = || list(&[int(0), int(170), int(680), int(1)]);
        let up = || list(&[int(1), int(170), int(680), vec![0], vec![1]]);
        let answer = send(down(), 1);
        let pane = &answer[answer.len() - 41..];
        assert_eq!(pane[0], 1);
        for (i, expected) in [190., 665., 40., 30.].into_iter().enumerate() {
            let at = 9 + i * 8;
            assert_eq!(f64::from_le_bytes(pane[at..at + 8].try_into().unwrap()), expected);
        }
        let changed = |reply: Vec<u8>| u32::from_le_bytes(reply[12..16].try_into().unwrap());
        send(list(&[int(7)]), 1);
        assert_eq!(changed(send(up(), 1)), 0);
        send(down(), 2);
        assert_eq!(changed(send(list(&[int(12), int(170), int(680)]), 3)), 1);
        assert_eq!(changed(send(up(), 3)), 0);
        send(down(), 4);
        assert_eq!(changed(send(up(), 4)), 1);
        assert!(crate::free(id));
    }

    #[test]
    fn a_notice_of_the_host_is_read_back_until_its_time_is_over() {
        let doc = document();
        let surface = list(&[int(100), int(80), int(0), int(1), int(1), int(8), vec![0], int(0)]);
        let config = packed(&[surface, list(&[]), list(&[]), list(&[])]);
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, config.as_ptr(), config.len());
        assert_eq!(page.state, DONE);
        let silent = b"LPA1\0\0\0\0\0".to_vec();
        assert_eq!(read(crate::page::speech(page.id, 1, 1., false)), silent);
        assert!(crate::page::announce(page.id, "Sent").is_some());
        let told = [b"LPA1\x01\0\0\0\xfe\xff\xff\xff\x04\0\0\0Sent\x01".as_slice(), &4f64.to_le_bytes()].concat();
        assert_eq!(read(crate::page::speech(page.id, 2, 2., false)), told);
        assert_eq!(read(crate::page::speech(page.id, 3, 4., false)), silent);
        assert!(loom_bridge_free(page.id));
        assert_ne!(crate::page::speech(page.id, 4, 5., false).state, DONE);
        assert!(!crate::page::announce(page.id, "Late").is_some());
    }

    #[test]
    fn accessibility_rejects_held_rows_after_a_sibling_reorders_or_removes_them() {
        use loom_runtime::session::{Input, packet::page};
        let doc = crate::page::motion_tests::test_document(r#"
            state rows = [1,2]
            state count = 0
            VStack(spacing: 0) {
                for row in rows key row {
                    Text("Same").frame(width: 100, height: 40).accessibilityAction(["Swap", "Hide", "Choose"]) {
                        if action == 0 { rows = [2,1] } else if action == 1 { rows = [1] } else { count += row }
                    }
                }
                Text("private").accessibility(role: "sensitive")
                Spacer()
            }"#);
        let id = crate::page::host::tests::hosted_document(&doc, 1);
        let exposes = |sensitive| read(loom_page_told(id, sensitive, 0., 0., 200., 100., std::ptr::null(), 0)).windows(7).any(|s| s == b"private");
        assert!(exposes(true));
        assert!(!exposes(false));
        let rows = || {
            let data = read(loom_page_told(id, false, 0., 0., 200., 54., std::ptr::null(), 0));
            let revision = u64::from_le_bytes(data[..8].try_into().unwrap());
            let items = page(&data[12..], |packet| {
                let Input::List(rows) = packet else { panic!() };
                rows.iter().filter_map(|&row| {
                    let Input::List(fields) = row else { panic!() };
                    let (Input::Int(id), Input::Int(0), Input::Double(height), Input::Text("Same")) =
                        (fields[0], fields[1], fields[10], fields[12]) else { return None };
                    Some((id, height))
                }).collect::<Vec<_>>()
            }).unwrap();
            (revision, items)
        };
        let press = |revision, identity, command| {
            let query = packed(&[int(identity), vec![1], int(command)]);
            loom_page_accessibility_action(id, revision, 0, 15, query.as_ptr(), query.len())
        };
        let (first, original) = rows();
        let [(a, 40.), (b, 14.)] = original[..] else { panic!("{original:?}") };
        assert_ne!(a, b);
        read(press(first, a, 0));
        let stale = press(first, b, 2);
        assert_eq!((stale.state, stale.reason), (REFUSED, 3));
        let (next, swapped) = rows();
        assert_eq!(swapped, [(b, 40.), (a, 14.)]);
        read(press(next, a, 1));
        assert_eq!(press(next, b, 2).reason, 3);
        let (last, remaining) = rows();
        assert_eq!(remaining, [(a, 40.)]);
        read(press(last, a, 2));
        assert_eq!(crate::with_page_snapshot(id, |s| s.session.state()[1]), Some(loom_runtime::model::Value::Int(1)));
        assert!(loom_bridge_free(id));
    }

    #[test]
    fn native_pointer_key_and_accessibility_share_the_live_page() {
        let doc = [
            76, 79, 79, 77, 4, 0, 4, 0, 4, 116, 97, 112, 115, 8, 80, 114, 101, 115, 115, 32, 109,
            101, 3, 104, 105, 116, 0, 1, 1, 3, 0, 0, 1, 3, 1, 0, 0, 3, 2, 6, 0, 1, 1, 0, 0, 0, 1,
            17, 0, 5, 10, 0, 3, 160, 1, 11, 0, 3, 140, 1, 35, 3, 0, 49, 0, 5, 2, 48, 0, 5, 3, 0, 0,
            0, 0, 7, 0,
        ];
        let surface = list(&[
            int(350),
            int(660),
            int(0),
            int(1),
            int(1),
            int(8),
            int(4),
            int(0),
        ]);
        let cfg = packed(&[surface.clone(), list(&[]), list(&[]), list(&[])]);
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        assert_eq!(page.state, DONE);
        let ax = read(loom_page_accessibility(page.id));
        assert_eq!(&ax[..4], b"LPX1");
        assert_eq!(&ax[20..24], &1u32.to_le_bytes());
        assert!(ax.windows(8).any(|s| s == b"Press me"));
        let send = |events: &[Vec<u8>]| {
            let cfg = packed(&[
                surface.clone(),
                list(&[]),
                list(&[int(40), int(35), int(0)]),
                list(events),
            ]);
            loom_page_input(page.id, cfg.as_ptr(), cfg.len())
        };
        let count = || crate::with_page_snapshot(page.id, |s| s.session.state()[0]).unwrap();
        let event = |entries: &[i64]| list(&entries.iter().copied().map(int).collect::<Vec<_>>());
        assert_eq!(
            send(&[event(&[0, 40, 35, 1]), event(&[200])]).state,
            REFUSED
        );
        let down = event(&[0, 40, 35, 1]);
        let up = list(&[int(1), int(40), int(35), vec![0], vec![1]]);
        let hover = list(&[int(2), int(40), int(35), vec![0], vec![1]]);
        assert!(read(send(&[hover, down, up])).starts_with(b"LPU1"));
        assert_eq!(count(), loom_runtime::model::Value::Int(1));
        let mut key = vec![5, 6, 0, 0, 0];
        key.extend(b"return");
        read(send(&[list(&[int(5), vec![2]]), list(&[int(4), key])]));
        assert_eq!(count(), loom_runtime::model::Value::Int(2));
        read(send(&[list(&[
            int(3),
            int(40),
            int(35),
            int(0),
            int(-1),
            int(4),
            int(0),
            vec![2],
            int(0),
            vec![1],
        ])]));
        let coords = packed(&[int(40), int(35), int(40), int(35)]);
        let revision = crate::with_page_snapshot(page.id, |s| s.revision).unwrap();
        let activate =
            |rev| loom_page_accessibility_action(page.id, rev, 0, 0, coords.as_ptr(), coords.len());
        let stale = activate(revision - 1);
        assert_eq!(stale.state, REFUSED);
        assert_eq!(stale.reason, 3);
        assert_eq!(count(), loom_runtime::model::Value::Int(2));
        assert!(read(activate(revision)).starts_with(b"LPF1"));
        assert_eq!(count(), loom_runtime::model::Value::Int(3));
        assert!(loom_bridge_free(page.id));
        assert_eq!(loom_page_accessibility(page.id).state, REFUSED);
    }

    #[test]
    fn a_sign_is_drawn_by_the_next_step_and_a_wrong_one_is_refused() {
        use loom_runtime::display::{Effect, Step};
        let hex = include_str!("../../runtime/tests/fixtures/press-answers.txt").trim();
        let doc: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let packed = |fields: &[Vec<u8>]| [b"LPI1".to_vec(), list(fields)].concat();
        let surface = list(&[100, 280, 0, 1, 1, 8, 4, 0].map(int));
        let cfg = packed(&[surface, list(&[]), list(&[]), list(&[])]);
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        assert_eq!(page.state, DONE);
        let text = |s: &str| [&[5], &(s.len() as u32).to_le_bytes()[..], s.as_bytes()].concat();
        let ask = |signs: &[Vec<u8>]| {
            let time = [&[4][..], &0.5f64.to_le_bytes()].concat();
            let data = packed(&[time, list(signs)]);
            let answer = loom_page_advance(page.id, data.as_ptr(), data.len());
            assert_eq!((answer.id, answer.length), (0, 0));
            answer.state
        };
        let shown = || {
            let motion = loom_page_motion(page.id);
            let mut bytes = vec![0; motion.length];
            assert!(loom_bridge_read(motion.id, bytes.as_mut_ptr(), bytes.len()));
            assert!(loom_bridge_free(motion.id));
            let faded = crate::with_page_snapshot(page.id, |s| {
                let commands = &s.display.drawing().unwrap().commands;
                commands.iter().filter(|c| matches!(c.step, Step::Group { effect: Effect::Opacity(_), .. })).count()
            });
            let due = f64::from_le_bytes(bytes[1..9].try_into().unwrap());
            (bytes[0] == 1, due.is_finite(), faded.unwrap())
        };
        let advance = |time: f64| {
            let idle = [&b"LPI0"[..], &time.to_le_bytes()].concat();
            assert_eq!(loom_page_advance(page.id, idle.as_ptr(), idle.len()).state, DONE);
        };
        let gone = || text("gone");
        for wrong in [
            vec![],
            vec![list(&[int(0), gone(), text("now")])],
            vec![list(&[int(1), gone(), int(1)])],
            vec![list(&[int(2), int(1), int(1)])],
            vec![list(&[int(3), gone()]), list(&[int(4), gone()])],
            vec![list(&[int(3), gone()]); 33],
        ] {
            assert_eq!(ask(&wrong), REFUSED);
        }
        assert_eq!(shown(), (false, false, 0));
        let signs = [
            list(&[int(0), gone(), int(0)]),
            list(&[int(1), text("nobody"), vec![2]]),
            list(&[int(2), gone(), int(0)]),
            list(&[int(3), gone()]),
        ];
        assert_eq!(ask(&signs), DONE);
        assert_eq!(shown(), (false, true, 1));
        advance(0.5);
        assert_eq!(shown(), (false, true, 1));
        advance(1.);
        assert_eq!(shown(), (false, false, 0));
        assert!(loom_bridge_free(page.id));
        assert_eq!(ask(&signs), REFUSED);
    }

    #[test]
    fn named_actions_are_told_and_performed_by_their_place() {
        let hex = include_str!("../../runtime/tests/fixtures/named-actions.txt").trim();
        let doc: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let packed = |fields: &[Vec<u8>]| [b"LPI1".to_vec(), list(fields)].concat();
        let read = |answer: LoomBridgeAnswer| {
            assert_eq!(answer.state, DONE);
            let mut bytes = vec![0; answer.length];
            assert!(loom_bridge_read(answer.id, bytes.as_mut_ptr(), bytes.len()));
            assert!(loom_bridge_free(answer.id));
            bytes
        };
        let surface = list(&[350, 660, 0, 1, 1, 8, 4, 0].map(int));
        let cfg = packed(&[surface, list(&[]), list(&[]), list(&[])]);
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        assert_eq!(page.state, DONE);
        let tree = read(loom_page_accessibility(page.id));
        let told = |actions: &[(u32, &str)]| {
            let mut bytes = (actions.len() as u32).to_le_bytes().to_vec();
            for (index, name) in actions {
                bytes.push(3);
                bytes.extend(index.to_le_bytes());
                bytes.extend((name.len() as u32).to_le_bytes());
                bytes.extend(name.as_bytes());
            }
            tree.windows(bytes.len()).any(|part| part == bytes)
        };
        assert!(told(&[(1, "Ann")]) && told(&[(0, "Reset")]) && told(&[(1, "Second")]));
        assert!(told(&[(0, "Call"), (1, "Write")]) && !told(&[(0, ""), (1, "Ann")]));
        let perform = |action, fields: &[Vec<u8>]| {
            let data = packed(fields);
            let revision = crate::with_page_snapshot(page.id, |s| s.revision).unwrap();
            loom_page_accessibility_action(page.id, revision, 0, action, data.as_ptr(), data.len())
        };
        let chosen = || {
            crate::with_page_snapshot(page.id, |s| s.session.values().text(s.session.state()[0]))
                .unwrap()
                .unwrap()
        };
        for (action, fields) in [
            (3, vec![int(0)]),
            (3, vec![int(2)]),
            (3, vec![int(-1)]),
            (3, vec![int(1); 4]),
            (3, vec![]),
            (0, vec![int(1)]),
            (4, vec![int(1)]),
            (5, vec![int(0)]),
            (5, vec![int(2)]),
            (6, vec![int(0)]),
        ] {
            assert_eq!(perform(action, &fields).state, REFUSED);
        }
        assert_eq!(chosen(), "");
        assert!(read(perform(3, &[int(1)])).starts_with(b"LPF1"));
        assert_eq!(chosen(), "card 1");
        assert!(loom_bridge_free(page.id));
    }

    #[test]
    fn moves_swipes_and_names_are_told_in_their_order_and_performed() {
        let hex = include_str!("../../runtime/tests/fixtures/row-actions.txt").trim();
        let doc: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let packed = |fields: &[Vec<u8>]| [b"LPI1".to_vec(), list(fields)].concat();
        let read = |answer: LoomBridgeAnswer| {
            assert_eq!(answer.state, DONE);
            let mut bytes = vec![0; answer.length];
            assert!(loom_bridge_read(answer.id, bytes.as_mut_ptr(), bytes.len()));
            assert!(loom_bridge_free(answer.id));
            bytes
        };
        let surface = list(&[350, 660, 0, 1, 1, 8, 4, 0].map(int));
        let cfg = packed(&[surface, list(&[]), list(&[]), list(&[])]);
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        assert_eq!(page.state, DONE);
        let tree = read(loom_page_accessibility(page.id));
        let mut told = 4u32.to_le_bytes().to_vec();
        for (action, index, name) in [(5, 1u32, "Move Down"), (4, 0, "Pin"), (4, 2, "Delete"), (3, 1, "Open")] {
            told.push(action);
            told.extend(index.to_le_bytes());
            told.extend((name.len() as u32).to_le_bytes());
            told.extend(name.as_bytes());
        }
        assert!(tree.windows(told.len()).any(|part| part == told));
        let perform = |action, index| {
            let data = packed(&[int(index)]);
            let revision = crate::with_page_snapshot(page.id, |s| s.revision).unwrap();
            loom_page_accessibility_action(page.id, revision, 0, action, data.as_ptr(), data.len())
        };
        for (action, index) in [(3, 0), (4, 1), (4, 3), (5, 0)] {
            assert_eq!(perform(action, index).state, REFUSED);
        }
        for (action, index, log) in [(3, 1, "named 1"), (4, 2, "delete"), (5, 1, "0 1")] {
            assert!(read(perform(action, index)).starts_with(b"LPF1"));
            let shown = crate::with_page_snapshot(page.id, |s| s.session.values().text(s.session.state()[0]));
            assert_eq!(shown.unwrap().unwrap(), log);
        }
        assert!(loom_bridge_free(page.id));
    }

    #[test]
    fn the_links_of_a_text_are_told_and_opened() {
        let hex = include_str!("../../runtime/tests/fixtures/text-links.txt").trim();
        let doc: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let packed = |fields: &[Vec<u8>]| [b"LPI1".to_vec(), list(fields)].concat();
        let read = |answer: LoomBridgeAnswer| {
            assert_eq!(answer.state, DONE);
            let mut bytes = vec![0; answer.length];
            assert!(loom_bridge_read(answer.id, bytes.as_mut_ptr(), bytes.len()));
            assert!(loom_bridge_free(answer.id));
            bytes
        };
        let surface = list(&[350, 660, 0, 1, 1, 8, 4, 0].map(int));
        let text = |words: &str| [&[5][..], &(words.len() as u32).to_le_bytes(), words.as_bytes()].concat();
        let texts = [(1, "See [the **rules**](rules) or [help](help)"), (2, "[Site](site)")];
        let measured = [350, 90].map(|width| {
            texts.map(|(instance, words)| {
                list(&[int(0), int(instance), text(words), int(0), int(width), int(90), int(16), vec![2]])
            })
        });
        let cfg = packed(&[surface, list(&measured.concat()), list(&[]), list(&[])]);
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        assert_eq!(page.state, DONE);
        let tree = read(loom_page_accessibility(page.id));
        let told = |links: &[(u32, &str, &str)], is_answered: u8| {
            let mut bytes = (links.len() as u32).to_le_bytes().to_vec();
            for (start, text, target) in links {
                bytes.extend(start.to_le_bytes());
                bytes.extend((text.len() as u32).to_le_bytes());
                for part in [text, target] {
                    bytes.extend((part.len() as u32).to_le_bytes());
                    bytes.extend(part.as_bytes());
                }
                bytes.push(is_answered);
            }
            tree.windows(bytes.len()).any(|part| part == bytes)
        };
        assert!(told(&[(4, "the rules", "rules"), (17, "help", "help")], 1));
        assert!(told(&[(0, "Site", "site")], 0));
        let perform = |row, action, fields: &[Vec<u8>]| {
            let data = packed(fields);
            let revision = crate::with_page_snapshot(page.id, |s| s.revision).unwrap();
            loom_page_accessibility_action(page.id, revision, row, action, data.as_ptr(), data.len())
        };
        let at = [0; 4].map(int);
        for (row, action, fields) in [(0, 6, &[int(2)][..]), (1, 6, &[int(0)]), (1, 0, &at), (0, 6, &at)] {
            assert_eq!(perform(row, action, fields).state, REFUSED);
        }
        for (index, target) in [(1, "help"), (0, "rules")] {
            assert!(read(perform(0, 6, &[int(index)])).starts_with(b"LPF1"));
            let shown = crate::with_page_snapshot(page.id, |s| s.session.values().text(s.session.state()[0]));
            assert_eq!(shown.unwrap().unwrap(), target);
        }
        assert!(loom_bridge_free(page.id));
    }

    #[test]
    fn the_segments_of_a_row_are_told_and_selected() {
        let hex = "4c4f4f4d0400040003746162014101420001010300000000011a000341000602050205032502000a00039003000000000700";
        let doc: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let packed = |fields: &[Vec<u8>]| [b"LPI1".to_vec(), list(fields)].concat();
        let read = |answer: LoomBridgeAnswer| {
            assert_eq!(answer.state, DONE);
            let mut bytes = vec![0; answer.length];
            assert!(loom_bridge_read(answer.id, bytes.as_mut_ptr(), bytes.len()));
            assert!(loom_bridge_free(answer.id));
            bytes
        };
        let surface = list(&[350, 660, 0, 1, 1, 8, 4, 0].map(int));
        let cfg = packed(&[surface, list(&[]), list(&[]), list(&[])]);
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        assert_eq!(page.state, DONE);
        let tells = |selected: usize| {
            let mut told = (1u32 << 5 | 1 << 12).to_le_bytes().to_vec();
            told.extend(2u32.to_le_bytes());
            for (index, title) in [b'A', b'B'].into_iter().enumerate() {
                told.extend(1u32.to_le_bytes());
                told.extend([title, u8::from(index == selected), 0]);
            }
            assert!(read(loom_page_accessibility(page.id)).ends_with(&told));
        };
        let select = |index| {
            let data = packed(&[int(index)]);
            let revision = crate::with_page_snapshot(page.id, |s| s.revision).unwrap();
            loom_page_accessibility_action(page.id, revision, 0, 7, data.as_ptr(), data.len())
        };
        tells(0);
        assert_eq!(select(2).state, REFUSED);
        assert!(read(select(1)).starts_with(b"LPF1"));
        tells(1);
        assert!(loom_bridge_free(page.id));
    }

    #[test]
    fn host_palette_reaches_the_open_page_and_refreshes_in_place() {
        let doc = document();
        let palette = |red| {
            let mut record = vec![7, 1, 0, 0, 0, 7, 0, 0, 0];
            record.extend(b"surface");
            record.extend(list(&[int(red), int(0), int(1), int(1)]));
            let mut bytes = packet(list(&[]), list(&[]));
            bytes[5..9].copy_from_slice(&5u32.to_le_bytes());
            bytes.extend(record);
            bytes
        };
        let open = palette(0);
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, open.as_ptr(), open.len());
        assert_eq!(page.state, DONE);
        let colors = || {
            crate::with_page_snapshot(page.id, |s| {
                (
                    s.resources,
                    s.layout.theme.token("surface"),
                    s.layout.theme.token("background"),
                )
            })
            .unwrap()
        };
        let (revision, first, background) = colors();
        assert_eq!(first, [0., 0., 1., 1.]);
        assert_eq!(background, [1.; 4]);
        let invalid = palette(2);
        assert_eq!(
            crate::page::refresh_environment(page.id, Some(&invalid)).state,
            REFUSED
        );
        assert_eq!(colors().0, revision);
        let refresh = palette(1);
        frame(crate::page::refresh_environment(page.id, Some(&refresh)));
        assert_eq!(colors(), (revision + 1, [1., 0., 1., 1.], background));
        assert!(loom_bridge_free(page.id));
    }

    #[test]
    fn opening_source_answers_follow_arguments_and_notify_the_document() {
        let doc = [
            76, 79, 79, 77, 4, 0, 6, 0, 6, 112, 101, 114, 105, 111, 100, 5, 116, 105, 99, 107, 115,
            4, 115, 101, 101, 110, 8, 116, 105, 109, 101, 46, 110, 111, 119, 6, 99, 104, 97, 110,
            103, 101, 0, 3, 1, 3, 2, 2, 3, 0, 3, 3, 0, 1, 4, 3, 1, 1, 0, 3, 2, 0, 0, 5, 2, 6, 5, 1,
            1, 1, 1, 1, 7, 1, 1, 0, 2, 2, 0, 1, 17, 0, 2, 10, 0, 3, 60, 11, 0, 3, 60, 0, 0, 1, 5,
            1, 0, 1, 1, 0, 1, 0, 7, 0,
        ];
        let name = |s: &str| {
            let mut bytes = vec![5];
            bytes.extend((s.len() as u32).to_le_bytes());
            bytes.extend(s.as_bytes());
            bytes
        };
        let binding = list(&[name("time.now"), int(2), int(0), int(0), int(1)]);
        let answer = |period, value| {
            list(&[
                name("source"),
                name("time.now"),
                list(&[int(period)]),
                int(value),
            ])
        };
        let cfg = packet(list(&[binding]), list(&[answer(2, 32), answer(1, 19)]));
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        assert_eq!(page.state, DONE);
        let state = || crate::with_page_snapshot(page.id, |s| s.session.state().to_vec()).unwrap();
        let turn = |event| {
            let batch = packet(list(&[event]), list(&[]));
            frame(crate::page::step(page.id, Some(&batch), crate::page::Output::Display));
        };
        use loom_runtime::model::Value::Int;
        assert_eq!(state(), [Int(1), Int(19), Int(19)]);
        turn(list(&[int(0), int(0), int(2)]));
        assert_eq!(state(), [Int(2), Int(19), Int(19)]);
        turn(list(&[int(4), int(1), int(2), int(42)]));
        assert_eq!(state(), [Int(2), Int(42), Int(42)]);
        assert!(loom_bridge_free(page.id));
    }

    #[test]
    fn list_deltas_and_source_handlers_cross_the_same_page_turn() {
        let doc = [
            76, 79, 79, 77, 6, 0, 6, 0, 4, 114, 111, 119, 115, 4, 114, 101, 115, 116, 4, 116, 105,
            99, 107, 8, 116, 105, 109, 101, 46, 110, 111, 119, 8, 114, 101, 99, 101, 105, 118, 101,
            100, 1, 1, 2, 0, 2, 1, 8, 0, 6, 0, 3, 3, 0, 1, 4, 1, 1, 2, 0, 1, 1, 4, 5, 1, 0, 1, 17,
            0, 2, 10, 0, 3, 60, 11, 0, 3, 60, 0, 0, 1, 5, 1, 0, 1, 1, 0, 0, 7, 0, 0,
        ];
        let string = |s: &str| {
            let mut v = vec![5];
            v.extend((s.len() as u32).to_le_bytes());
            v.extend(s.as_bytes());
            v
        };
        let binding = list(&[string("time.now"), int(2), int(0), int(0), int(2)]);
        let cfg = packet(list(&[binding]), list(&[]));
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        let generation = crate::with_page_snapshot(page.id, |s| match s.session.effects()[0] {
            loom_runtime::host::Effect::Subscribe { generation, .. } => generation as i64,
            _ => panic!("expected subscription"),
        })
        .unwrap();
        let delta = |ops: &[Vec<u8>]| list(&[int(7), int(0), string("rest"), vec![0], list(ops)]);
        let handler = |n| list(&[int(8), int(1), int(n), string("received"), list(&[int(42)])]);
        let send = |events: &[Vec<u8>]| {
            let commands = packet(list(events), list(&[]));
            crate::page::step(page.id, Some(&commands), crate::page::Output::Display)
        };
        let insert = list(&[int(0), int(0), string("row")]);
        let invalid = list(&[int(2), string("row"), int(0), vec![0]]);
        assert_eq!(send(&[delta(&[insert.clone(), invalid])]).state, REFUSED);
        let result = frame(send(&[delta(&[insert]), handler(generation)]));
        assert!(result.windows(8).any(|s| s == b"received"));
        let state = crate::with_page_snapshot(page.id, |s| {
            let values = s.session.values();
            let loom_runtime::model::Value::Record(id) = s.session.state()[0] else {
                panic!()
            };
            let (_, fields) = values.record(id).unwrap();
            let loom_runtime::model::Value::List(rows) = fields[0] else {
                panic!()
            };
            values
                .list(rows)
                .unwrap()
                .iter()
                .map(|&v| values.text(v).unwrap())
                .collect::<Vec<_>>()
        })
        .unwrap();
        assert_eq!(state, ["row"]);
        let stale = send(&[handler(generation + 1)]);
        assert_eq!((stale.id, stale.state), (0, DONE));
        let packet = [b"LPS1".to_vec(), packed(&[string("send"), int(1), handler(generation + 1)])].concat();
        let stale = crate::page::step(page.id, Some(&packet), crate::page::Output::Advance);
        assert_eq!((stale.id, stale.state, stale.reason), (0, REFUSED, 3));
        assert!(loom_bridge_free(page.id));
    }

    #[test]
    fn a_host_turn_returns_only_scheduling_and_effects_and_reuses_an_idle_frame() {
        let doc = [
            76, 79, 79, 77, 4, 0, 4, 0, 5, 99, 111, 117, 110, 116, 12, 115, 99, 114, 101, 101, 110,
            82, 101, 115, 117, 108, 116, 4, 115, 105, 122, 101, 0, 1, 1, 3, 40, 0, 2, 1, 1, 0, 1,
            2, 0, 1, 2, 0, 0, 1, 4, 2, 1, 0, 1, 17, 0, 2, 10, 1, 0, 11, 0, 3, 40, 0, 0, 1, 3, 1, 0,
            0, 7, 0,
        ];
        let cfg = packet(list(&[]), list(&[]));
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        let read = |answer: LoomBridgeAnswer| {
            assert_eq!(answer.state, DONE);
            let mut bytes = vec![0; answer.length];
            assert!(loom_bridge_read(answer.id, bytes.as_mut_ptr(), bytes.len()));
            assert!(loom_bridge_free(answer.id));
            bytes
        };
        let initial = read(crate::page::step(page.id, Some(&[]), crate::page::Output::Host));
        assert!(initial.starts_with(b"LPH1"));
        assert_eq!(&initial[28..], &[0; 6]);
        let mut handler = vec![5, 4, 0, 0, 0];
        handler.extend(b"size");
        let turn = packet(
            list(&[list(&[int(1), handler, list(&[int(52)])])]),
            list(&[]),
        );
        let next = read(crate::page::step(page.id, Some(&turn), crate::page::Output::Host));
        let mut effects = vec![1, 0, 0, 0, 3, 12, 0, 0, 0];
        effects.extend(b"screenResult");
        effects.extend(1u32.to_le_bytes());
        effects.extend(int(52));
        assert_eq!(&next[30..], effects);
        let display = frame(crate::page::frame(page.id));
        assert_eq!(&display[4..30], &next[4..30]);
        let mut idle = b"LPI0".to_vec();
        idle.extend(0f64.to_le_bytes());
        let idle = crate::page::step(page.id, Some(&idle), crate::page::Output::Host);
        assert_eq!((idle.id, idle.length, idle.state), (0, 0, DONE));
        assert!(loom_bridge_free(page.id));
    }

    #[test]
    fn a_host_action_changes_the_live_session_before_the_next_display() {
        let doc = document();
        let cfg = packet(list(&[]), list(&[list(&[int(0), int(40)])]));
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        let transact = |args: &[Vec<u8>]| {
            let mut data = b"LPS1LPI1".to_vec();
            data.extend(list(args));
            let result = loom_page_advance(page.id, data.as_ptr(), data.len());
            assert_eq!(result.state, DONE);
            let mut bytes = vec![0; result.length];
            assert!(loom_bridge_read(result.id, bytes.as_mut_ptr(), bytes.len()));
            assert!(loom_bridge_free(result.id));
            bytes
        };
        let label = |word: &[u8; 4]| [b"\x05\x04\0\0\0".as_slice(), word].concat();
        let read = || transact(&[label(b"read"), int(0)]);
        let send = |event| transact(&[label(b"send"), int(1), event]);
        let revision = || crate::with_page_snapshot(page.id, |s| s.revision).unwrap();
        let first = revision();
        assert_eq!(read(), int(40));
        let changed = send(list(&[int(9), int(0), list(&[])]));
        assert_eq!(&changed[12..], &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let next = read();
        assert_ne!(next, int(40));
        assert_eq!(revision(), first);
        let unchanged = send(list(&[int(0), int(0), next.clone()]));
        assert_eq!(&unchanged[12..], &[0; 8]);
        let empty = packet(list(&[]), list(&[]));
        frame(crate::page::step(page.id, Some(&empty), crate::page::Output::Display));
        assert_ne!(revision(), first);
        assert_eq!(next, read());
        assert!(loom_bridge_free(page.id));
    }

    #[test]
    fn page_replies_separate_a_miss_busy_stale_malformed_and_empty() {
        let doc = document();
        let cfg = packet(list(&[]), list(&[]));
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        let ask = |p: &[u8]| loom_page_observe(page.id, p.as_ptr(), p.len());
        let refused = |answer: LoomBridgeAnswer, reason| {
            assert_eq!((answer.state, answer.reason, answer.id, answer.length), (REFUSED, reason, 0, 0));
        };
        let empty = packed(&[b"\x05\x0a\0\0\0glideOwner".to_vec()]);
        let scope = packed(&[b"\x05\x05\0\0\0scope".to_vec()]);
        let original = read(ask(&scope));
        let step = |data: &[u8]| crate::page::step(page.id, Some(&data), crate::page::Output::Display);
        crate::with_page_snapshot(page.id, |_| {
            refused(ask(&empty), 2);
            refused(step(&cfg), 2);
        }).unwrap();
        let mut edit = packet(list(&[list(&[int(0), int(0), int(91)])]), list(&[]));
        edit.push(0);
        refused(step(&edit), 5);
        refused(step(&[b"LPI0".as_slice(), &f64::NAN.to_le_bytes()].concat()), 5);
        assert_eq!(read(ask(&scope)), original);
        assert!(read(ask(&empty)).is_empty());
        refused(ask(&packed(&[b"\x05\x05\0\0\0frame".to_vec(), b"\x05\x04\0\0\0gone".to_vec()])), 1);
        assert!(loom_bridge_free(page.id));
        refused(ask(&scope), 3);
        refused(step(&cfg), 3);
    }

    #[test]
    fn host_observations_share_the_frame_revision_and_preserve_page_state() {
        let doc = document();
        let cfg = packet(list(&[]), list(&[list(&[int(0), int(40)])]));
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        let observe = |slots: &[Vec<u8>]| {
            let mut request = b"LPI1".to_vec();
            request.extend(list(&[vec![2], list(slots)]));
            loom_page_observe(page.id, request.as_ptr(), request.len())
        };
        let read = || {
            let ans = observe(&[int(0)]);
            assert_eq!(ans.state, DONE);
            let mut data = vec![0; ans.length];
            assert!(loom_bridge_read(ans.id, data.as_mut_ptr(), data.len()));
            assert!(loom_bridge_free(ans.id));
            data
        };
        let first = read();
        assert!(first.starts_with(b"LPO1"));
        assert!(first.ends_with(&int(40)));
        assert_eq!(observe(&[int(-1)]).state, REFUSED);
        assert_eq!(read(), first);
        let update = packet(list(&[list(&[int(0), int(0), int(51)])]), list(&[]));
        frame(crate::page::step(page.id, Some(&update), crate::page::Output::Display));
        let next = read();
        assert!(next.ends_with(&int(51)));
        assert_ne!(first[4..12], next[4..12]);
        assert!(loom_bridge_free(page.id));
        assert_eq!(observe(&[]).state, REFUSED);
    }

    #[test]
    fn pages_share_a_language_table_and_can_switch_independently() {
        let doc = [
            76, 79, 79, 77, 4, 0, 3, 0, 4, 110, 97, 109, 101, 5, 84, 105, 116, 108, 101, 0, 1, 1,
            5, 2, 0, 1, 2, 1, 0, 9, 13, 1, 0, 1, 17, 0, 1, 48, 1, 0, 0, 0, 0, 0, 7, 0,
        ];
        let table = |translation: &str| {
            let mut bytes = b"LPI1".to_vec();
            bytes.extend_from_slice(&[7, 1, 0, 0, 0, 5, 0, 0, 0]);
            bytes.extend_from_slice(b"Title");
            bytes.push(5);
            bytes.extend_from_slice(&(translation.len() as u32).to_le_bytes());
            bytes.extend_from_slice(translation.as_bytes());
            let answer = crate::page::translations(Some(&bytes));
            assert_eq!(answer.state, DONE);
            answer.id
        };
        let table_id = table("Chats");
        let mut cfg = packet(list(&[]), list(&[]));
        cfg[5..9].copy_from_slice(&7u32.to_le_bytes());
        cfg.extend(list(&[]));
        cfg.extend(list(&[]));
        cfg.extend(int(table_id as i64));
        let open = || loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        let first = open();
        let second = open();
        assert_eq!((first.state, second.state), (DONE, DONE));
        assert!(loom_bridge_free(table_id));
        assert_eq!(open().state, REFUSED);
        let in_language = |id, expected: &[u8]| {
            frame(crate::page::frame(id))
                .windows(expected.len())
                .any(|w| w == expected)
        };
        assert!(in_language(first.id, b"Chats"));
        let other = table("Discussions");
        let mut refresh = packet(list(&[]), list(&[]));
        refresh[5..9].copy_from_slice(&5u32.to_le_bytes());
        refresh.extend(int(other as i64));
        let updated = frame(crate::page::refresh_environment(first.id, Some(&refresh)));
        assert!(updated.windows(11).any(|w| w == b"Discussions"));
        assert!(loom_bridge_free(other));
        assert!(in_language(second.id, b"Chats"));
        assert!(loom_bridge_free(first.id) && loom_bridge_free(second.id));
    }

    #[test]
    fn native_number_fields_survive_open_and_can_be_supplied_with_a_state_change() {
        let doc = [
            0x4c, 0x4f, 0x4f, 0x4d, 7, 0, 2, 0, 1, 0x6e, 0, 0, 1, 1, 3, 0x8e, 0xda, 0x96, 1, 0, 1,
            2, 1, 0, 9, 55, 1, 0, 1, 17, 0, 1, 48, 1, 0, 0, 0, 0, 0, 7, 0, 0,
        ];
        let format_row = |n, value: &str| {
            let mut text = vec![5];
            text.extend_from_slice(&(value.len() as u32).to_le_bytes());
            text.extend_from_slice(value.as_bytes());
            list(&[int(55), list(&[int(n)]), list(&[text])])
        };
        let extended = |events, formats| {
            let mut bytes = packet(events, list(&[]));
            bytes[5..9].copy_from_slice(&6u32.to_le_bytes());
            bytes.extend(list(&[]));
            bytes.extend(formats);
            bytes
        };
        let cfg = extended(list(&[]), list(&[]));
        let req = crate::page::requirements(Some(&doc), 2, Some(&cfg));
        assert_eq!(req.state, DONE);
        let mut query = vec![0; req.length];
        assert!(loom_bridge_read(req.id, query.as_mut_ptr(), query.len()));
        assert!(loom_bridge_free(req.id));
        let mut expected = b"LPB1\x01\0\0\0\x37\x01\0\0\0".to_vec();
        expected.extend(int(1234567));
        assert_eq!(query, expected);
        let cfg = extended(list(&[]), list(&[format_row(1234567, "1,234,567")]));
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        assert_eq!(page.state, DONE);
        drop(cfg);
        let initial = frame(crate::page::frame(page.id));
        assert!(initial.windows(9).any(|v| v == b"1,234,567"));
        let set = list(&[list(&[int(0), int(0), int(7654321)])]);
        let row = format_row(7654321, "7,654,321");
        let invalid = extended(set.clone(), list(&[row.clone(), row.clone()]));
        let rejected = crate::page::step(page.id, Some(&invalid), crate::page::Output::Display);
        assert_eq!(rejected.state, REFUSED);
        assert_eq!(initial, frame(crate::page::frame(page.id)));
        let update = extended(set, list(&[row]));
        let changed = frame(crate::page::step(page.id, Some(&update), crate::page::Output::Display));
        assert!(changed.windows(9).any(|v| v == b"7,654,321"));
        let refreshed = packet(list(&[]), list(&[format_row(7654321, "7.654.321")]));
        let refreshed = frame(crate::page::refresh_environment(page.id, Some(&refreshed)));
        assert!(refreshed.windows(9).any(|v| v == b"7.654.321"));
        assert!(!refreshed.windows(9).any(|v| v == b"7,654,321"));
        assert!(loom_bridge_free(page.id));
    }

    #[test]
    fn a_preparation_batch_can_supply_a_native_library_reply() {
        let hex = "4c4f4f4d09000600086d656173757265640c746578742e6d65617375726501330473697a6507236666303030300000010100010202080005030003160c01040d000200030004000302060d040005030003160c01040d00020101000001011100040a01000b000318110005050b070000000000070000";
        let doc: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let surface = list(&[
            int(90),
            int(60),
            int(0),
            int(1),
            int(1),
            int(0),
            vec![0],
            int(0),
        ]);
        let base = [surface, list(&[]), list(&[]), list(&[])];
        let packed = |fields: &[Vec<u8>]| {
            let mut data = b"LPI1".to_vec();
            data.extend(list(fields));
            data
        };
        let answer = |cfg: &[u8]| {
            let answer =
                crate::page::requirements(Some(&doc), 2, Some(&cfg));
            assert_eq!(answer.state, DONE);
            let mut bytes = vec![0; answer.length];
            assert!(loom_bridge_read(answer.id, bytes.as_mut_ptr(), bytes.len()));
            assert!(loom_bridge_free(answer.id));
            bytes
        };
        let request = answer(&packed(&base));
        assert_eq!(&request[..8], b"LPQ1\x01\x00\x00\x00");
        let mut fields = base.to_vec();
        let mut name = vec![5];
        name.extend(&request[8..24]);
        let mut args = vec![6];
        args.extend(&request[24..]);
        fields.push(list(&[list(&[
            name,
            args,
            list(&[int(12), int(15), int(1)]),
        ])]));
        let cfg = packed(&fields);
        assert_eq!(answer(&cfg), b"LPM1\0\0\0\0");
        let page = loom_page_open(doc.as_ptr(), doc.len(), 2, cfg.as_ptr(), cfg.len());
        assert_eq!(page.state, DONE);
        drop(cfg);
        assert!(
            crate::with_page_snapshot(page.id, |s| {
                assert!(matches!(
                    s.session.state()[0],
                    loom_runtime::model::Value::List(_)
                ));
                assert_eq!(crate::page::frame(page.id).state, REFUSED);
                assert!(crate::with_page_snapshot(page.id, |_| ()).is_none());
            })
            .is_some()
        );
        assert!(loom_bridge_free(page.id));
        assert!(crate::with_page_snapshot(page.id, |_| ()).is_none());
    }

    #[test]
    fn a_c_page_keeps_its_state_across_events_and_rejects_bad_packets() {
        for access in [0, 2] {
            let config = packet(list(&[]), list(&[]));
            let doc = document();
            let page = loom_page_open(
                doc.as_ptr(),
                doc.len(),
                access,
                config.as_ptr(),
                config.len(),
            );
            assert_eq!(page.state, DONE);
            let vectors = crate::page::vectors(page.id);
            assert_eq!(vectors.state, DONE);
            let mut table = vec![0; vectors.length];
            assert!(loom_bridge_read(
                vectors.id,
                table.as_mut_ptr(),
                table.len()
            ));
            assert_eq!(table, b"LPV1\0\0\0\0");
            assert!(loom_bridge_free(vectors.id));
            drop(doc);
            let first = frame(crate::page::frame(page.id));
            let mut idle = b"LPI0".to_vec();
            idle.extend_from_slice(&0f64.to_le_bytes());
            let same = crate::page::step(page.id, Some(&idle), crate::page::Output::Display);
            assert_eq!((same.id, same.length, same.state), (0, 0, DONE));
            let change = packet(list(&[list(&[int(0), int(0), int(36)])]), list(&[]));
            assert_eq!(
                crate::page::step(page.id, Some(&change[..change.len() - 1]), crate::page::Output::Display).state,
                REFUSED
            );
            let next = frame(crate::page::step(page.id, Some(&change), crate::page::Output::Display));
            assert_eq!(first[4..12], next[4..12]);
            assert_ne!(first[12..20], next[12..20]);
            assert_ne!(first[30..], next[30..]);
            assert_eq!(next, frame(crate::page::frame(page.id)));
            let change = packet(list(&[list(&[int(0), int(0), int(47)])]), list(&[]));
            let advanced = loom_page_advance(page.id, change.as_ptr(), change.len());
            assert_eq!((advanced.id, advanced.length, advanced.state), (0, 0, DONE));
            assert_eq!(
                crate::with_page_snapshot(page.id, |s| s.session.state()[0]),
                Some(loom_runtime::model::Value::Int(47))
            );
            assert!(loom_bridge_free(page.id));
            assert_eq!(crate::page::frame(page.id).state, REFUSED);
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_quote_slice(
    width: usize,
    height: usize,
    w: f64,
    h: f64,
    radius: f64,
    line: f64,
    title: f64,
    fill: u32,
    header: u32,
    tint: u32,
    secondary: u64,
    tertiary: u64,
    x: f64, y: f64, wide: f64, tall: f64,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || crate::bytes(|| {
        crate::picture::quote_slice(width, height, [w, h], radius, line, title, fill, header, tint, secondary, tertiary, [x, y, wide, tall])
    }))
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_vector(
    width: usize,
    height: usize,
    current: u32,
    tint: u64,
    placement: crate::picture::VectorPlacement,
    vector: *const u8,
    length: usize,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(vector, length, |source| {
            crate::bytes(|| placement.vector(width, height, current, tint, source?))
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_png(
    rows: crate::picture::Rows,
    rgba: bool,
    pixels: *const u8,
    length: usize,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(pixels, length, |data| {
            crate::bytes(|| {
                loom_wire_bytes::encode_png_rows(
                    u32::try_from(rows.width).ok()?,
                    u32::try_from(rows.height).ok()?,
                    rows.stride,
                    data?,
                    rgba,
                )
            })
        })
    })
}

fn readable_empty<T>(data: *const T, count: usize) -> *const T {
    if count == 0 {
        NonNull::dangling().as_ptr()
    } else {
        data
    }
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_read(id: u64, output: *mut u8, length: usize) -> bool {
    guard(false, || {
        crate::picture_layer::read(id, |pixels| {
            pixels.len() == length && fill(pixels.as_ptr(), length, output, length, read) == DONE
        })
    })
}

#[cfg(test)]
mod picture_tests {
    use super::*;
    use loom_render::picture::{PictureBitmap, PictureClip, PictureImage};

    #[test]
    fn immediate_pictures_write_padded_rows_and_refuse_aliases() {
        let mut result = [9; 16];
        let draw = |source: *const u8, count, output, length| {
            fill(source, count, output, length, |source, cleared| {
                let image = PictureImage::new(source, 1, 2, 8);
                PictureBitmap::draw_into(
                    [1, 2],
                    8,
                    source.is_empty(),
                    &[],
                    image.as_slice(),
                    cleared,
                )
                .is_ok()
            })
        };
        assert_eq!(draw(no_input(), 0, result.as_mut_ptr(), 16), DONE);
        assert_eq!(
            result,
            [0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255]
        );
        assert_eq!(draw(result.as_ptr(), 16, result.as_mut_ptr(), 16), REFUSED);
        assert_eq!(draw(no_input(), 0, result.as_mut_ptr(), 8), REFUSED);
        let bgra = [5; 16];
        assert_eq!(draw(bgra.as_ptr(), 16, result.as_mut_ptr(), 16), DONE);
        assert_eq!(result, [0; 16]);
    }

    #[test]
    fn joined_picture_masks_preserve_fractional_edges_and_winding() {
        let place = [1., 0., 0., 1., 0., 0.];
        let mut shape = Vec::from(place);
        shape.extend(place);
        shape.push(0.);
        shape.extend([0.25, 0., 1.75, 1.]);
        assert_eq!(
            PictureBitmap::coverage([2, 1], false, &shape).unwrap(),
            [0.75, 1.]
        );
        shape.extend_from_within(..);
        assert_eq!(
            PictureBitmap::coverage([2, 1], true, &shape).unwrap(),
            [0., 0.]
        );
        assert!(loom_pixels::coverage(&shape, 2, 1, false, &mut [0.; 1]).is_err());
        assert!(PictureBitmap::coverage([2, 1], false, &shape[..5]).is_err());
        assert_eq!(
            PictureBitmap::coverage([2, 1], false, &[]).unwrap(),
            [0., 0.]
        );
    }

    #[test]
    fn incremental_paint_preserves_the_source_and_checks_mask_bounds() {
        let original = [0, 0, 0, 255, 0, 0, 0, 255];
        let start = PictureBitmap::from_bgra(2, 1, 8, original.to_vec()).unwrap();
        let mut program = vec![0., 1., 1., 1., 1., 0., 0., 1.];
        for _ in 0..2 {
            program.extend([1., 0., 0., 1., 0., 0.]);
        }
        program.extend([0., 0., 0., 2., 1.]);
        let mask = [1.0, 0.5];
        let paint = |count| {
            let clip = PictureClip {
                columns: 1..2,
                rows: 0..1,
                is_crisp: true,
                mask: Some(&mask[..count]),
            };
            start.painted(false, &program, &[], &clip)
        };
        assert!(paint(1).is_err());
        let painted = paint(2).unwrap();
        assert_eq!(start.bgra(), original);
        assert_eq!(painted.bgra(), [0, 0, 0, 255, 128, 0, 0, 255]);
    }

    #[test]
    fn pictures_have_typed_lifetimes_and_packed_rows() {
        let bgra = [3, 2, 1, 4, 9, 9, 7, 6, 5, 8, 9, 9];
        let mut bytes = vec![0; 8];
        let program = [1., 2., 4., 0., 0., 1., 0., 2., 0., 0., 5., 6.];
        assert!(pixels::draw(&program, &bgra, &[], &mut bytes));
        let length = |bitmap: &PictureBitmap| bitmap.bgra().len();
        let image = crate::keep(length, || PictureBitmap::from_bgra(1, 2, 4, bytes).ok());
        assert_eq!((image.state, image.length), (DONE, 8));
        let mut packed = [0; 8];
        assert!(loom_picture_read(
            image.id,
            packed.as_mut_ptr(),
            packed.len()
        ));
        assert_eq!(packed, [3, 2, 1, 4, 7, 6, 5, 8]);
        let draw = || {
            crate::keep(length, || {
                let source = find::<PictureBitmap>(image.id)?;
                PictureBitmap::draw([1, 1], true, &[], &[source.image()], None).ok()
            })
        };
        let blank = draw();
        assert_eq!(blank.state, DONE);
        assert!(loom_bridge_free(image.id));
        assert!(!loom_picture_read(
            image.id,
            packed.as_mut_ptr(),
            packed.len()
        ));
        assert_eq!(draw().state, REFUSED);
        assert!(!loom_picture_read(
            blank.id,
            packed.as_mut_ptr(),
            packed.len()
        ));
        assert!(loom_picture_read(blank.id, packed.as_mut_ptr(), 4));
        assert_eq!(&packed[..4], &[0, 0, 0, 255]);
        assert!(loom_bridge_free(blank.id));
        assert!(PictureBitmap::draw([8193, 1], false, &[], &[], None).is_err());
    }
}

const EMPTY_HOST_RECT: crate::picture_layer::Rect = crate::picture_layer::Rect {
    x: 0., y: 0., width: 0., height: 0.,
};

#[unsafe(no_mangle)]
extern "C" fn loom_picture_host_frame(
    frame: crate::picture_layer::Rect,
    ax: f64,
    ay: f64,
    transform: crate::picture_layer::Transform,
    dx: f64,
    dy: f64,
    played: crate::picture_layer::Rect,
) -> crate::picture_layer::Rect {
    guard(EMPTY_HOST_RECT, || {
        loom_render::picture_layer::host::motion(frame.into(), [ax, ay], transform.into(), [dx, dy], played.into()).1.into()
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_host_view(
    own: crate::picture_layer::Rect,
    frame: crate::picture_layer::Rect,
    ax: f64,
    ay: f64,
    transform: crate::picture_layer::Transform,
    transforms: bool,
    played: crate::picture_layer::Rect,
    pressed: crate::picture_layer::Rect,
    slot: crate::picture_layer::Transform,
    follows: bool,
) -> crate::picture_layer::Rect {
    guard(crate::picture_layer::Rect { width: 1., height: 1., ..EMPTY_HOST_RECT }, || {
        loom_render::picture_layer::host::HostPose {
            own: own.into(),
            frame: frame.into(),
            anchor: [ax, ay],
            transform: transform.into(),
            transforms,
            played: played.into(),
            pressed: pressed.into(),
            slot: follows.then(|| slot.into()),
        }.offset_and_scale().into()
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_host_fit(
    picture: loom_render::picture_layer::host::Picture,
    width: f64,
    height: f64,
    scale: f64,
) -> crate::picture_layer::host::Placement {
    guard(Default::default(), || {
        let frame = picture.frame(width, height);
        crate::picture_layer::host::Placement {
            frame: frame.into(),
            nearest: picture.nearest(frame, scale),
        }
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_host_align(frame: crate::picture_layer::Rect, scale: f64) -> crate::picture_layer::Rect {
    guard(EMPTY_HOST_RECT, || {
        loom_render::picture_layer::host::whole(frame.into(), scale).into()
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_host_area(
    host: u64,
    read: crate::picture_layer::host::Read,
    snapshot: bool,
    visible: crate::picture_layer::Rect,
    scale: f64,
) -> crate::picture_layer::host::Area {
    guard(Default::default(), || {
        crate::picture_layer::host::area(host, read, snapshot, visible, scale)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_host_draw(
    host: u64,
    read: crate::picture_layer::host::Read,
    draw: crate::picture_layer::host::Draw,
    canvas: u64,
    placement: crate::picture_layer::Rect,
    scale: f64,
    opacity: f32,
    capture: bool,
    snapshot: bool,
) -> bool {
    guard(false, || {
        crate::picture_layer::host::draw(host, read, draw, canvas, placement, scale, opacity, capture, snapshot)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_tiles_open() -> LoomBridgeAnswer {
    guard(REFUSED_ANSWER, crate::picture_layer::tiles::open)
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_tiles_stale(id: u64) -> bool {
    guard(false, || crate::picture_layer::tiles::with(id, |t| t.stale()))
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_tiles_invalidate(id: u64, whole: bool, rect: crate::picture_layer::Rect) {
    guard((), || crate::picture_layer::tiles::with(id, |t| t.invalidate((!whole).then(|| rect.into()))))
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_tiles_prepare(id: u64, width: f64, height: f64, scale: f64, planned: bool, view: crate::picture_layer::Rect) {
    guard((), || crate::picture_layer::tiles::with(id, |t| t.prepare([width, height], scale, planned.then(|| view.into()))))
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_tiles_next(id: u64) -> crate::picture_layer::tiles::Tile {
    guard(Default::default(), || crate::picture_layer::tiles::next(id))
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_tiles_painted(id: u64, canvas: u64) {
    guard((), || crate::picture_layer::tiles::painted(id, canvas))
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_tiles_read(id: u64, key: u64, out: *mut u8, length: usize) -> u32 {
    fill(no_input(), 0, out, length, |_, out| {
        crate::picture_layer::tiles::with(id, |t| t.read(key, out))
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_context_render(packet: *const u8, length: usize) -> LoomBridgeAnswer {
    guard(REFUSED_ANSWER, || {
        lend(packet, length, |bytes| {
            bytes.map_or(REFUSED_ANSWER, crate::context::render)
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_layer_open(frame: crate::picture_layer::Rect, requested: f64, fit: bool) -> crate::picture_layer::Canvas {
    guard(None, || crate::picture_layer::open(frame, fit.then_some(requested))).unwrap_or_default()
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_layer_border(
    id: u64,
    transform: crate::picture_layer::Transform,
    outer: crate::picture_layer::Corners,
    width: f64,
    color: crate::picture_layer::Pixel,
) -> bool {
    guard(false, || {
        crate::picture_layer::border(id, transform, outer, width, color)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_layer_gradient(
    id: u64,
    transform: crate::picture_layer::Transform,
    clip: crate::picture_layer::Corners,
    line: crate::picture_layer::GradientLine,
    rgba: *const f32,
    components: usize,
    places: *const f64,
    stops: usize,
) -> bool {
    guard(false, || {
        lend(readable_empty(rgba, components), components, |colors| {
            lend(readable_empty(places, stops), stops, |places| {
                colors.zip(places).is_some_and(|(colors, places)| {
                    crate::picture_layer::gradient(id, transform, clip, line, colors, places)
                })
            })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_layer_path(
    id: u64,
    transform: crate::picture_layer::Transform,
    style: crate::picture_layer::PathStyle,
    program: *const f64,
    count: usize,
) -> bool {
    guard(false, || {
        lend(readable_empty(program, count), count, |program| {
            program.is_some_and(|p| crate::picture_layer::path(id, transform, style, p))
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_layer_ink_state(id: u64, operation: u32, value: f64, color: crate::picture_layer::Pixel) -> bool {
    guard(false, || crate::picture_layer::context::state(id, operation, value, color))
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_layer_ink_transform(id: u64, transform: crate::picture_layer::Transform) -> bool {
    guard(false, || crate::picture_layer::context::transform(id, transform))
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_layer_ink_bounds(id: u64) -> crate::picture_layer::context::Bounds {
    guard(Default::default(), || crate::picture_layer::context::bounds(id))
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_layer_ink_shape(
    id: u64,
    operation: u32,
    kind: u32,
    frame: crate::picture_layer::Rect,
    width: f64,
    numbers: *const f64,
    count: usize,
) -> bool {
    guard(false, || {
        lend(readable_empty(numbers, count), count, |path| {
            path.is_some_and(|path| crate::picture_layer::context::shape(id, operation, kind, frame, width, path))
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_layer_pixels(
    id: u64,
    rows: crate::picture::Rows,
    pixels: *const u8,
    length: usize,
    frame: crate::picture_layer::Rect,
    transform: crate::picture_layer::Transform,
    flags: u32,
    tint: crate::picture_layer::Pixel,
    clip: crate::picture_layer::Corners,
    opacity: f32,
) -> bool {
    guard(false, || {
        lend(pixels, length, |bytes| {
            bytes
                .and_then(|data| {
                    loom_pixels::Image::new(data, rows.width, rows.height, rows.stride)
                })
                .is_some_and(|image| {
                    crate::picture_layer::image_pixels(
                        id, image, frame, transform, flags, tint, clip, opacity,
                    )
                })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_picture_layer_ink_image(
    id: u64,
    rows: crate::picture::Rows,
    pixels: *const u8,
    length: usize,
    operation: u32,
    frame: crate::picture_layer::Rect,
) -> bool {
    guard(false, || {
        lend(pixels, length, |bytes| {
            bytes
                .and_then(|data| {
                    loom_pixels::Image::new(data, rows.width, rows.height, rows.stride)
                })
                .is_some_and(|image| {
                    crate::picture_layer::context::image(id, image, operation, frame)
                })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_clock_timeline_step(
    handle: u64, input: *const u8, count: usize, output: *mut u8, length: usize,
) -> u32 {
    change((input, count), (no_input(), 0), (no_input(), 0), (output, length), |input, _, _, output| {
        clock::step(handle, input, output)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_reel_show(element: u64, name: *const u8, length: usize, width: u32, height: u32, is_shown: bool, is_reduced: bool, numbers: *mut u64, count: usize) -> LoomReel {
    guard(LoomReel::default(), || {
        if count == 0 || overlaps(name, length, numbers, count) {
            return LoomReel::default();
        }
        lend(name, length, |name| {
            lend_mut(numbers, count, |numbers| {
                let (Some(Ok(name)), Some(numbers)) = (name.map(std::str::from_utf8), numbers) else { return LoomReel::default() };
                reels::show(element, name, width, height, is_shown, is_reduced, numbers)
            })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_reel_forget(element: u64) {
    guard((), || reels::forget(element));
}

#[unsafe(no_mangle)]
extern "C" fn loom_reel_take_ask(key: *mut u8, length: usize) -> LoomReelAsk {
    guard(LoomReelAsk::default(), || lend_mut(key, length, |key| key.map(reels::take_ask).unwrap_or_default()))
}

#[unsafe(no_mangle)]
extern "C" fn loom_reel_opened(request: u64, key: *const u8, length: usize, width: u32, height: u32, frames: usize, rate: u32, tintable: bool) {
    guard((), || {
        lend(key, length, |key| {
            let info = (frames > 0).then_some(loom_motion::FrameInfo { width, height, frames, rate, tintable });
            if let Some(key) = key {
                reels::opened(request, key, info);
            }
        })
    });
}

#[unsafe(no_mangle)]
extern "C" fn loom_reel_delivered(request: u64, row_bytes: usize, bytes: *const u8, length: usize, numbers: *mut u64, count: usize) -> bool {
    guard(false, || {
        if count == 0 || overlaps(bytes, length, numbers, count) {
            return false;
        }
        lend(bytes, length, |bytes| {
            lend_mut(numbers, count, |numbers| {
                let (Some(bytes), Some(numbers)) = (bytes, numbers) else { return false };
                reels::delivered(request, row_bytes, bytes, numbers)
            })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_reel_failed(request: u64) {
    guard((), || reels::failed(request));
}

#[unsafe(no_mangle)]
extern "C" fn loom_reel_released(numbers: *mut u64, count: usize) -> usize {
    guard(0, || lend_mut(numbers, count, |numbers| numbers.map(reels::released).unwrap_or_default()))
}

#[unsafe(no_mangle)]
extern "C" fn loom_gltf_read(
    model: *const u8,
    length: usize,
    numbers: *const u64,
    count: usize,
    files: *const u8,
    files_length: usize,
) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(model, length, |model| {
            lend(numbers, count, |numbers| {
                lend(files, files_length, |files| {
                    gltf::read(model, numbers, files)
                })
            })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_model_summary(payload: *const u8, length: usize, numbers: *const u64, count: usize) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || {
        lend(payload, length, |payload| {
            lend(numbers, count, |numbers| gltf::summary(payload, numbers))
        })
    })
}

use crate::scroll::{self, GlideResult, ScrollEdges};
use loom_motion::{GlidePlan, GlideSamples};
use loom_runtime::controls::scroll::Scroller;

macro_rules! control_calls {
    ($(fn $name:ident($($arg:ident:$ty:ty),*) -> $output:ty = $fallback:expr, $work:expr;)*) => {
        $(#[unsafe(no_mangle)]
        extern "C" fn $name($($arg:$ty),*) -> $output {
            guard($fallback, || $work)
        })*
    };
}

#[repr(C)]
#[derive(Default)]
struct PathSize {
    length: usize,
    whole: bool,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct PathTarget {
    kind: u32,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    box_width: f64,
    box_height: f64,
}

struct PathOutput<'a> {
    values: &'a mut [f64],
    length: usize,
    count: usize,
    cubic: bool,
    place: Option<loom_render::geometry::Affine>,
    start: [f64; 2],
    last: [f64; 2],
}

impl PathOutput<'_> {
    fn put<const N: usize>(&mut self, command: [f64; N]) {
        self.count += 1;
        let end = self.length + N;
        if let Some(out) = self.values.get_mut(self.length..end) {
            out.copy_from_slice(&command);
        }
        self.length = end;
    }

    fn point(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        self.place.map_or([x, y], |t| t.apply(x, y).into())
    }
}

impl loom_vectors::path::PathSink for PathOutput<'_> {
    const IS_RUNTIME: bool = true;
    const MAX_NUMBER_BYTES: usize = loom_vectors::path::MAX_BYTES;

    fn coordinate_count(&self) -> usize { 0 }
    fn move_to(&mut self, p: [f64; 2]) {
        self.start = p;
        self.last = p;
        let [x, y] = self.point(p);
        self.put([0., x, y]);
    }
    fn line_to(&mut self, p: [f64; 2]) {
        self.last = p;
        let [x, y] = self.point(p);
        self.put([1., x, y]);
    }
    fn quad_to(&mut self, control: [f64; 2], p: [f64; 2]) {
        if !self.cubic {
            self.put([2., control[0], control[1], p[0], p[1]]);
            return;
        }
        let third = |from: [f64; 2]| std::array::from_fn(|i| {
            if self.place.is_some() {
                (from[i] + control[i] * 2.) / 3.
            } else {
                from[i] + (control[i] - from[i]) * 2. / 3.
            }
        });
        self.cubic_to(third(self.last), third(p), p);
    }
    fn cubic_to(&mut self, first: [f64; 2], second: [f64; 2], p: [f64; 2]) {
        self.last = p;
        let [a, b] = self.point(first);
        let [c, d] = self.point(second);
        let [x, y] = self.point(p);
        self.put([if self.place.is_some() { 2. } else { 3. }, a, b, c, d, x, y]);
    }
    fn continue_arc(&mut self) {}
    fn close(&mut self) {
        if self.place.is_some() {
            self.last = self.start;
            self.put([3.]);
        } else {
            self.put([4.]);
        }
    }
}

control_calls! {
    fn loom_path_data(text:*const u8,length:usize,target:PathTarget,output:*mut f64,capacity:usize) -> PathSize = Default::default(), {
        if length > loom_vectors::path::MAX_BYTES || target.kind > 2 || overlaps(text, length, output, capacity) {
            return PathSize::default();
        }
        lend(text, length, |text| lend_written(output, capacity, |output| {
            let place = if target.kind == 2 {
                if !(target.box_width > 0. && target.box_height > 0.) { return None; }
                Some(loom_render::geometry::Affine {
                    a: target.width / target.box_width, d: -(target.height / target.box_height),
                    tx: target.x, ty: target.y, ..loom_render::geometry::Affine::IDENTITY
                })
            } else { None };
            let mut path = PathOutput {
                values: output?, length: if place.is_some() { 2 } else { 0 }, count: 0,
                cubic: target.kind != 0, place, start: [0.; 2], last: [0.; 2],
            };
            let whole = loom_vectors::path::read(text?, [0.; 2], usize::MAX, &mut path).is_some();
            if place.is_some() && path.values.len() >= 2 {
                path.values[0] = 0.;
                path.values[1] = path.count as f64;
            }
            Some(PathSize { length: path.length, whole })
        })).unwrap_or_default()
    };
}

control_calls! {
    fn loom_compiler_build(call:Option<crate::page::host::Call>) -> LoomBridgeAnswer = FAILED_ANSWER,
        compiler_call(call, crate::compiler::screens::build);
}

use crate::surface_menu;

control_calls! {
    fn loom_surface_menu(source:loom_motion::Rect,destination:loom_motion::Rect,radius:f64,count:isize,reduced:bool,height:f64,inset:loom_motion::Size) -> surface_menu::Status = surface_menu::Status::failed(),
        surface_menu::create(source,destination,radius,count,reduced,height,inset);
    fn loom_surface_menu_step(id:u64,presented:bool,delta:f64,copy:bool) -> surface_menu::Status = surface_menu::Status::failed(),
        surface_menu::step(id,presented,delta,copy);
}

use crate::code_editor as code;
use loom_code_editor::sheet::{SheetCell, SheetGrid};

numbers!(SheetCell);

control_calls! {
    fn loom_code_sheet(cells:*mut SheetCell,count:usize) -> SheetGrid = Default::default(),
        lend_written(cells, count, |cells| cells.and_then(SheetGrid::layout).unwrap_or_default());
    fn loom_code_sheet_fits(width:f64,height:f64,scale:f64,used:i64) -> bool = false,
        SheetGrid::fits(loom_code_editor::Size::new(width, height), scale, used);
}


fn code_text<R>(text: *const u8, length: usize, failed: R, work: impl FnOnce(&str) -> R) -> R {
    lend(text, length, |text| match text.map(str::from_utf8) {
        Some(Ok(text)) => work(text),
        _ => failed,
    })
}

use crate::language_server::clock as mock_clock;

crate::border! {
    answer loom_mock_bind = mock_clock::bind;
}

control_calls! {
    fn loom_live_open(debounce:f64,longest:f64) -> LoomBridgeAnswer = FAILED_ANSWER, crate::language_server::live::open(debounce, longest);
    fn loom_mock_open() -> LoomBridgeAnswer = FAILED_ANSWER, mock_clock::open();
    fn loom_mock_schedule(id:u64,time:f64,delay:f64,repeats:bool) -> u64 = 0, mock_clock::schedule(id, time, delay, repeats);
    fn loom_mock_cancel(id:u64,token:u64) -> () = (), mock_clock::cancel(id, token);
    fn loom_mock_pick(id:u64,key:*const u8,length:usize,count:usize,repeat:u8) -> usize = 0,
        code_text(key, length, 0, |key| mock_clock::pick(id, key, count, repeat != 0));
    fn loom_mock_empty(key:*const u8,length:usize) -> u8 = 0, code_text(key, length, 0, mock_clock::empty);
    fn loom_mock_reset(id:u64,scripts:u8) -> () = (), mock_clock::reset(id, scripts != 0);
    fn loom_mock_report(id:u64,key:*const u8,length:usize) -> u8 = 0,
        code_text(key, length, 0, |key| u8::from(mock_clock::report(id, key)));
    fn loom_mock_sleep(millis:f64) -> f64 = 0., mock_clock::sleep(millis);
    fn loom_mock_next(id:u64,start:f64,millis:f64,delivered:usize) -> mock_clock::Due = Default::default(), mock_clock::next(id, start, millis, delivered);
    fn loom_code_chrome(dark:bool) -> LoomBridgeAnswer = FAILED_ANSWER, code::chrome(dark);
    fn loom_code_format_hex(r:f64,g:f64,b:f64,alpha:f64) -> LoomBridgeAnswer = FAILED_ANSWER, code::format_hex(r,g,b,alpha);
    fn loom_code_lines(text:*const u8,length:usize,starts:*mut usize,count:usize) -> code::LineInfo = Default::default(),
        if overlaps(text, length, starts, count) { Default::default() } else {
            code_text(text, length, Default::default(), |s| lend_mut(starts, count, |a| code::line_starts(s, a.unwrap_or_default())))
        };
    fn loom_code_lines_edit(starts:*mut usize,count:usize,old:usize,range:code::Span,text:*const u8,length:usize,new:usize) -> code::LineInfo = Default::default(),
        if overlaps(text, length, starts, count) { Default::default() } else {
            code_text(text, length, Default::default(), |s| lend_written(starts, count, |a| code::line_edit(a.unwrap_or_default(), old, range, s, new)))
        };
    fn loom_code_lines_locate(starts:*const usize,count:usize,length:usize,offset:usize) -> usize = 1,
        lend(starts, count, |a| loom_code_editor::LineOffsetIndex::locate(a.unwrap_or_default(), length, offset));
    fn loom_code_typing(syntax:u8,action:u8,text:*const u16,count:usize,location:isize,length:isize,typed:*const u8,size:usize) -> code::Edit = code::NO_EDIT,
        code_text(typed, size, code::NO_EDIT, |typed| lend(text, count, |text| {
            text.map_or(code::NO_EDIT, |text| code::typing(syntax, action, text, (location, length), typed))
        }));
    fn loom_code_typing_brackets(text:*const u16,count:usize,caret:isize,search:code::Brackets,ignored:bool) -> code::Brackets = code::NO_BRACKETS,
        lend(text, count, |text| code::text_brackets(text.unwrap_or_default(), caret, search, ignored));
    fn loom_code_snippet_caret(snippet:*const u8,length:usize) -> isize = -1,
        code_text(snippet, length, -1, |snippet| loom_code_editor::CodeTyping::caret_in_inserted(snippet).map_or(-1, |caret| caret as isize));
}

control_calls! {
    fn loom_binary_limits() -> loom_runtime::binary::DecodeLimits = loom_runtime::binary::LIMITS, loom_runtime::binary::LIMITS;
    fn loom_binary_prefix(input:*const u8,len:usize,limits:loom_runtime::binary::ReadLimits) -> crate::page::document::tables::Read = crate::page::document::tables::INVALID,
        lend(input,len,|data|data.map_or(crate::page::document::tables::INVALID,|d|crate::page::document::tables::prefix(d,limits)));
    fn loom_document_validate(input:*const u8,len:usize,limits:loom_runtime::binary::ReadLimits,vectors:LoomVectorLimits,names:bool) -> crate::page::document::tables::Read = crate::page::document::tables::INVALID,
        lend(input,len,|data|data.map_or(crate::page::document::tables::INVALID,|d|crate::page::document::tables::validate(d,limits,vectors,names)));
    fn loom_handler_arguments(parameters:usize,supplied:usize) -> crate::page::document::Arguments = crate::page::document::arguments(0,0), crate::page::document::arguments(parameters,supplied);
    fn loom_document_async(exclusive:bool,actions:u32) -> bool = true, crate::page::document::asynchronous(exclusive,actions);
    fn loom_binary_version(requested:u16,uses:crate::page::document::Uses,asynchronous:bool,shapes:bool,vectors:bool) -> u16 = requested, crate::page::document::version(requested,uses,asynchronous,shapes,vectors);
    fn loom_host_blur_limit(trust:u8) -> f64 = 0.0, crate::page::library::blur_limit(trust);
    fn loom_host_reason(code:u8) -> LoomBridgeAnswer = FAILED_ANSWER, crate::page::library::sensitive_reason(code);
    fn loom_host_allows(trust:u8,access:u8) -> bool = false, crate::page::library::allows(trust,access);
    fn loom_host_restricted(access:u8) -> bool = true, crate::page::library::restricted(access);
    fn loom_host_grants(kind:u8,access:u8,sensitive:bool) -> u64 = u64::MAX, crate::page::library::grants(kind,access,sensitive);
    fn loom_shape_policy() -> crate::page::merge::ShapePolicy = Default::default(), crate::page::merge::shape_policy();
    fn loom_shape_plan(count:usize,size:usize,next:u32) -> crate::page::merge::ShapePlan = Default::default(), crate::page::merge::shape_plan(count,size,next);
    fn loom_shape_recent(count:usize) -> usize = 0, crate::page::merge::recent_slot(count);
    fn loom_shape_pair_slot(occupied:usize,id:u32) -> usize = 0, crate::page::merge::pair_slot(occupied,id);
    fn loom_list_merge(matched:*mut isize,count:usize,removed:*mut isize,old:usize,places:*mut isize,length:usize) -> usize = 0, {
        if overlaps(matched,count,removed,old) || overlaps(matched,count,places,length) || overlaps(removed,old,places,length) { return 0; }
        lend_written(matched,count,|m|lend_written(removed,old,|r|lend_written(places,length,|p|Some(crate::page::merge::merge(m?,r?,p?))))).unwrap_or_default()
    };
    fn loom_color_short(mode:u64,head:u64,tail:u64,len:usize) -> u64 = u64::MAX, crate::page::color::short(mode,head,tail,len);
    fn loom_color_hex(value:u32) -> crate::page::color::Hex = Default::default(), crate::page::color::hex(value);
    fn loom_style_features(input:*const u8,len:usize) -> u16 = 0, lend(input,len,|b| b.map_or(0,crate::page::style::features));
    fn loom_style_feature_names(id:u16) -> LoomBridgeAnswer = FAILED_ANSWER, crate::page::style::feature_names(id);
    fn loom_style_inherited(font:crate::page::style::Font) -> crate::page::style::Inherited = Default::default(), crate::page::style::inherited(font);
    fn loom_style_line_height(value:f64,points:bool,positive:bool) -> u16 = 0, crate::page::style::line_height(value,points,positive);
    fn loom_style_read_height(bits:u16,points:bool) -> f64 = f64::NAN, crate::page::style::read_height(bits,points);
    fn loom_color_pack(c:crate::page::color::Components) -> u32 = 0, loom_runtime::environment::pack_components(c.0);
    fn loom_style_edges(id:u16,n:f64,sides:crate::page::style::Edges) -> crate::page::style::Edges = Default::default(), crate::page::style::edges(id,n,sides);
    fn loom_style_count(id:u16,n:isize,present:bool) -> isize = 0, crate::page::style::count(id,present.then_some(n));
    fn loom_style_crossfade(seconds:f64,present:bool,boolean:bool) -> f64 = 0., crate::page::style::crossfade(seconds,present,boolean);
    fn loom_style_markdown(enabled:bool,links:bool,custom:bool) -> u8 = 0, crate::page::style::markdown(enabled,links,custom);
    fn loom_style_scalar(id:u16,n:f64) -> f64 = f64::NAN, crate::page::style::scalar(id,n);
    fn loom_style_choice(id:u16,text:*const u8,len:usize) -> u8 = 0, code_text(text,len,0,|s|crate::page::style::choice(id,s));
    fn loom_style_short_choice(id:u16,head:u64,tail:u64,len:usize) -> u8 = 0, crate::page::style::short_text(head,tail,len,|name|crate::page::style::choice(id,name));
    fn loom_style_invalidate(subtree:bool,root:bool) -> crate::page::style::Invalidation = crate::page::style::invalidate(true,true), crate::page::style::invalidate(subtree,root);
    fn loom_style_place_child(kind:u8,hidden:bool) -> u8 = 0, crate::page::style::place_child(kind,hidden);
    fn loom_style_page_distance(height:f64,top:f64,bottom:f64) -> f64 = 1.0, (height-top-bottom-24.0).max(1.0);
    fn loom_style_scrolls(kind:u8,pager:bool,disabled:bool,width:f64,height:f64,content_width:f64,content_height:f64) -> bool = false, crate::page::style::scrolls(kind,pager,disabled,width,height,content_width,content_height);
    fn loom_style_page_index(value:f64,count:usize) -> usize = 0, loom_runtime::layout::tree::Tree::page_index(value,count);
    fn loom_style_order_rows(indices:*const i64,count:usize,order:*mut usize) -> bool = false, {
        if overlaps(indices,count,order,count) { return false; }
        lend(indices,count,|data|lend_written(order,count,|out|Some(crate::page::style::order_rows(data?,out?)))).unwrap_or(false)
    };
    fn loom_style_rtl_align(value:u8,natural:bool) -> u8 = value, crate::page::style::rtl_align(value,natural);
    fn loom_style_toggle(key:u16,missing:bool,enabled:bool) -> bool = false, crate::page::style::toggle(key,missing,enabled);
    fn loom_style_layers(enabled:bool,in_scroll:bool) -> u8 = 0, crate::page::style::layers(enabled,in_scroll);
    fn loom_style_radius(numeric:bool,value:f64,missing:bool,truth:bool) -> f64 = -1.0, crate::page::style::radius(numeric,value,missing,truth);
    fn loom_style_extent(text:*const u8,len:usize) -> crate::page::style::Extent = Default::default(), code_text(text,len,Default::default(),crate::page::style::extent);
    fn loom_style_short_extent(head:u64,tail:u64,len:usize) -> crate::page::style::Extent = Default::default(), crate::page::style::short_text(head,tail,len,crate::page::style::extent);
    fn loom_style_coordinate(value:f64,length:bool) -> f64 = f64::NAN, crate::page::style::coordinate(value,length);
    fn loom_style_drop_kinds(input:*const u8,len:usize) -> u8 = 7, lend(input,len,|b| b.map_or(7,crate::page::style::drop_kinds));
    fn loom_style_node(name:*const u8,len:usize) -> u8 = u8::MAX, code_text(name,len,u8::MAX,crate::page::style::node);
    fn loom_style_property(name:*const u8,len:usize) -> u16 = u16::MAX, code_text(name,len,u16::MAX,crate::page::style::property);
    fn loom_style_kind_flags(id:u8) -> u16 = 0, crate::page::style::kind_flags(id);
    fn loom_style_property_flags(id:u16) -> u8 = 0, crate::page::style::property_flags(id);
    fn loom_style_anchor(name:*const u8,len:usize,rtl:bool) -> u8 = 5, code_text(name,len,5,|s|crate::page::style::anchor(s,rtl));
}

#[cfg(test)]
mod callers;
#[cfg(test)]
mod markdown;
#[cfg(test)]
mod portable_png;
#[cfg(test)]
mod text_selection;
mod frame_clock;
mod inline_media;
mod image_cache;
mod ink;
mod inspection;
mod matrix;
mod prelude;
#[cfg(test)]
mod sections;
use crate::clock::ParsedCurve;

control_calls! {
    fn loom_overlay_path(flight:crate::overlay::LoomOverlayFlight) -> crate::overlay::LoomOverlayPath = Default::default(), crate::overlay::path(flight);
    fn loom_dust_clock(state:dust_native::Clock,now:f64,frozen:bool) -> dust_native::Clock = state, state.sample(now,frozen);
    fn loom_dust_emitter(width:f64,height:f64) -> crate::dust::Emitter = Default::default(), crate::dust::emitter(width,height);
    fn loom_dust_words(state:dust_native::Update,words:*const DustWord,count:usize,rects:*const ControlRect,length:usize,rate:f64,clock:dust_native::Clock,out:*mut DustWord,capacity:usize) -> dust_native::Update = dust_native::Update { changed: false, ..state }, {
        lend(readable_empty(words,count),count,|prior| lend(readable_empty(rects,length),length,|rects| lend_mut(out,capacity,|out| {
            let (Some(prior),Some(rects),Some(out)) = (prior,rects,out) else {
                return dust_native::Update { changed: false, ..state };
            };
            state.replace(prior, rects.iter().map(|r| [r.x,r.y,r.width,r.height]), rate, clock, out)
        })))
    };
    fn loom_overlay_pose(flight:crate::overlay::LoomOverlayFlight,progress:f64,interpolated:bool) -> crate::overlay::LoomOverlayPose = Default::default(), {
        crate::overlay::pose(flight, progress, interpolated)
    };
    fn loom_overlay_plan(input:*const u8,count:usize,start:crate::scroll::ControlRect,target:crate::scroll::ControlRect,flies:bool,rtl:bool) -> crate::overlay::LoomOverlayPlan = Default::default(), {
        lend(input, count, |input| crate::overlay::prepare(input?, start, target, flies, rtl)).unwrap_or_default()
    };
    fn loom_overlay_limit(app:bool) -> usize = 0, {
        crate::overlay::limit(app)
    };
    fn loom_layer_tracks(input:*const u8,count:usize,surface:loom_runtime::display::layer_tracks::LayerSurface,out:*mut u8,capacity:usize) -> LoomBridgeAnswer = FAILED_ANSWER, {
        short_answer(lend(input, count, |input| crate::page::keyframes::tracks(input?, surface)), out, capacity)
    };
    fn loom_host_keyframes(input:*const u8,count:usize,out:*mut u8,capacity:usize) -> LoomBridgeAnswer = FAILED_ANSWER, {
        short_answer(lend(input, count, |input| crate::page::keyframes::frames(input?)), out, capacity)
    };
    fn loom_clock_timeline_new() -> u64 = 0, clock::create();
    fn loom_clock_timeline_free(handle:u64) -> bool = false, clock::destroy(handle);
    fn loom_timing_value(a:f64,b:f64,c:f64,d:f64,progress:f64) -> f64 = 0.,
        loom_motion::TimingCurve::new([a,b,c,d]).value(progress);
    fn loom_host_spring(omega:f64,damping:f64) -> loom_motion::SpringCurve = loom_motion::SpringCurve::new(0.,1.), loom_motion::SpringCurve::new(omega,damping);
    fn loom_host_settling_spring(mass:f64,stiffness:f64,damping:f64,duration:f64) -> loom_motion::SpringCurve = loom_motion::SpringCurve::new(0.,1.),
        loom_motion::SpringCurve::settling_in(mass,stiffness,damping,duration);
    fn loom_host_spring_remaining(spring:loom_motion::SpringCurve,time:f64) -> f64 = 0., spring.remaining(time);
    fn loom_curve_name(text:*const u8,count:usize,timing:bool) -> ParsedCurve = ParsedCurve::default(),
        lend_optional(text, count, |bytes| ParsedCurve::name(bytes, timing));
    fn loom_curve_value(data:*const u8,count:usize) -> ParsedCurve = ParsedCurve::default(),
        lend_optional(data, count, ParsedCurve::value);
    fn loom_curve_continue(curve:ParsedCurve,distance:f64,remaining:f64,next:f64) -> ParsedCurve = ParsedCurve::default(),
        curve.continuing(distance, remaining, next);
}

control_calls! {
    fn loom_inline_band(left:f64,right:f64,ascent:f64,descent:f64,x:f64,y:f64,emoji:bool,height:f64,fixed:bool,font_height:f64)
        -> paint::Bounds = paint::Bounds::default(), {
            use loom_render::inline::Band;
            Band { origin: [x, y], ascent, descent }.placement(left, right, emoji, fixed.then_some(height), font_height)
        };
}

use loom_runtime::controls::{editing, input_keys};
use std::ffi::{CStr, c_char};

#[repr(C)]
#[derive(Default)]
struct FieldKey {
    command: editing::FieldCommand,
    key: *const c_char,
}

control_calls! {
    fn loom_editor_command(mac:bool, windows:bool, code:u16, letter:u8, flags:u32) -> *const c_char = std::ptr::null(), {
        let system = if mac { input_keys::System::Mac } else if windows { input_keys::System::Windows } else { input_keys::System::Linux };
        let byte = [letter];
        input_keys::editor_selector(system, code, std::str::from_utf8(&byte).ok(), flags)
            .map_or(std::ptr::null(), CStr::as_ptr)
    };
    fn loom_field_key(selector:*const c_char,length:usize) -> FieldKey = FieldKey::default(),
        shown_string(selector.cast(), length, |name| Some(FieldKey {
            command: editing::FieldCommand::named(name),
            key: editing::FIELD_KEYS.iter().find(|(selector, _)| selector.to_bytes() == name.as_bytes())
                .map_or(std::ptr::null(), |(_, key)| key.as_ptr()),
        })).unwrap_or_default();
}

mod field_edit {
    mod geometry { include!("field_probe.rs"); }
    use super::{code_text, find, guard, lend, LoomBridgeAnswer, FAILED_ANSWER};
    use crate::page::interaction::field_rules;
    use loom_runtime::controls::field::{EditKind, EditResult, FieldEditor, FieldInput};
    use std::sync::{Arc, Mutex};

    type Editor = Mutex<Arc<FieldEditor>>;

    fn saved(id: u64) -> Option<Arc<FieldEditor>> {
        Some(find::<Editor>(id)?.lock().ok()?.clone())
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Input {
        action: u32,
        multiline: bool,
        checked: bool,
        session: u64,
        limit: usize,
        start: i64,
        end: i64,
        position: i64,
        count: i64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Output {
        text: LoomBridgeAnswer,
        anchor: usize,
        caret: usize,
        start: usize,
        end: usize,
        undo: usize,
        commits: u64,
        batch: usize,
        session: u64,
        typing: bool,
        deleting: bool,
        redo: bool,
        revertible: bool,
        accepted: bool,
        changed: bool,
        selected: bool,
        marked: bool,
        committed: bool,
        rejected: bool,
    }

    const FAILED: Output = Output {
        text: FAILED_ANSWER, anchor: 0, caret: 0, start: 0, end: 0, undo: 0, commits: 0, batch: 0, session: 0,
        typing: false, deleting: false, redo: false, revertible: false, accepted: false,
        changed: false, selected: false, marked: false, committed: false, rejected: true,
    };

    fn open(id: u64, text: &str, session: u64, context: u64) -> LoomBridgeAnswer {
        crate::keep(|_| 0, || {
            let load = |key, value: &str| {
                if key == 0 { Some(Arc::new(FieldEditor::new(value, false, 0, session))) }
                else { saved(key) }
            };
            let mut editor = load(id, text)?;
            if context != u64::MAX {
                let mut base = load(context, "")?;
                Arc::make_mut(&mut base).edit = Arc::unwrap_or_clone(editor).edit;
                editor = base;
            }
            Some(Mutex::new(editor))
        })
    }

    fn command(id: u64, input: Input, text: &str, allowed: &str, pairs: &[usize]) -> Option<Output> {
        let object = find::<Editor>(id)?;
        let mut state = object.lock().ok()?;
        let editor = Arc::make_mut(&mut state);
        let rules = field_rules(None);
        editor.edit.limit = input.limit;
        editor.edit.multiline = input.multiline;
        if editor.edit.allow != allowed {
            allowed.clone_into(&mut editor.edit.allow);
        }
        let previous = editor.edit.shared_text();
        let Input { start, end, position, count, session, action, .. } = input;
        let index = |x: i64| x.max(0) as usize;
        let range = || index(start)..index(end);
        let target = || (end >= 0).then(range);
        let mut accepted = true;
        let mut result = EditResult::default();
        match action {
            1 => editor.edit.select(index(start), index(end)),
            2 => editor.edit.reset(text),
            3..=5 => {
                let kind = [EditKind::Typing, EditKind::Deleting, EditKind::Other][(action - 3) as usize];
                accepted = editor.edit.replace_range(&rules, target(), text, kind).ok()?;
            }
            6 => accepted = editor.edit.drop_text(&rules, text, index(position), target()).ok()?,
            7 => editor.edit.mark_range(target(), text, (count >= 0).then(|| index(position)..index(count))),
            8 => editor.edit.compose(&rules, range()).ok()?,
            9 => editor.edit.unmark(&rules).ok()?,
            10 => editor.edit.cancel(),
            11 => editor.edit.delete(&pairs.chunks_exact(2).map(|p| p[0]..p[1]).collect::<Vec<_>>()),
            12 => editor.edit.undo(),
            13 => editor.edit.redo(),
            14 => editor.begin_session(&rules, session).ok()?,
            _ => {
                let event = match action {
                    15 => FieldInput::BeginBatch,
                    16 => FieldInput::EndBatch,
                    17 => FieldInput::Reset(text),
                    18 => FieldInput::Select { start, end },
                    19 => FieldInput::Compose { text, cursor: position },
                    20 => FieldInput::Commit { text, cursor: position },
                    21 => FieldInput::ComposeRegion { start, end },
                    22 => FieldInput::Replace { start, end, text, cursor: position },
                    23 | 24 => FieldInput::DeleteSurrounding { before: start, after: end, keeping_composition: action == 23 },
                    25 => FieldInput::DeleteCodePoints { before: start, after: end },
                    26 => FieldInput::FinishComposition,
                    27 => FieldInput::EndSession,
                    28 => FieldInput::Undo,
                    29 => FieldInput::Redo,
                    _ => return None,
                };
                result = editor.event(&rules, input.checked.then_some(session), event).ok()?;
            }
        }
        let edit = &editor.edit;
        let text = if previous.as_ref() == edit.text() {
            LoomBridgeAnswer::empty(crate::DONE)
        } else {
            crate::bytes(|| Some(edit.text().as_bytes().to_vec()))
        };
        let mark = edit.marked().unwrap_or(usize::MAX..usize::MAX);
        Some(Output {
            text, anchor: edit.anchor(), caret: edit.caret(), start: mark.start, end: mark.end,
            undo: edit.undo_depth(), commits: editor.commit_count, batch: editor.batch_depth(), session: editor.session,
            typing: edit.is_typing(), deleting: edit.is_deleting(), redo: edit.can_redo(), revertible: edit.revertible(),
            accepted, changed: result.text_changed, selected: result.selection_changed, marked: result.marked_changed,
            committed: result.committed, rejected: result.rejected,
        })
    }

    fn equal(a: u64, b: u64, full: bool) -> Option<bool> {
        let (first, second) = (saved(a)?, saved(b)?);
        Some(if full { first == second } else { first.edit == second.edit })
    }

    control_calls! {
        fn loom_field_edit_open(id: u64, text: *const u8, len: usize, session: u64, context: u64) -> LoomBridgeAnswer = FAILED_ANSWER,
            code_text(text, len, FAILED_ANSWER, |s| open(id, s, session, context));
        fn loom_field_edit_equal(a: u64, b: u64, full: bool) -> bool = false, a == b || equal(a, b, full).unwrap_or(false);
        fn loom_field_edit_committed(id: u64) -> LoomBridgeAnswer = FAILED_ANSWER,
            crate::bytes(|| Some(saved(id)?.edit.committed_text().as_bytes().to_vec()));
        fn loom_field_edit(id: u64, request: Input, text: *const u8, len: usize, allow: *const u8, size: usize, pairs: *const usize, count: usize) -> Output = FAILED,
            code_text(text, len, FAILED, |s| code_text(allow, size, FAILED, |a| lend(pairs, count, |p|
                p.and_then(|p| command(id, request, s, a, p)).unwrap_or(FAILED))));
    }
}

mod token_renderer {
    use super::{ControlRect, Number, fill_from_two, guard, readable_empty};
    use loom_runtime::controls::token_input::{self, Label, PreviousPart};

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Slot {
        part: u32,
        frame: ControlRect,
        title: ControlRect,
        clear: ControlRect,
    }

    numbers!(PreviousPart Label Slot);

    #[repr(C)]
    #[derive(Default)]
    struct Strip {
        input: ControlRect,
        height: f64,
        last: u32,
        added: bool,
    }

    #[repr(C)]
    #[derive(Default)]
    struct Scroll {
        overflow: f64,
        origin: f64,
        reveal: f64,
    }

    control_calls! {
        fn loom_chip_strip(previous: *const PreviousPart, before: usize, labels: *const Label, count: usize,
                           last: u32, width: f64, mirrored: bool, output: *mut Slot, capacity: usize)
            -> Strip = Strip::default(), {
                if capacity != count { return Strip::default(); }
                let mut strip = Strip::default();
                let out = if count == 0 { std::ptr::NonNull::dangling().as_ptr() } else { output };
                fill_from_two((readable_empty(previous, before), before), (readable_empty(labels, count), count),
                              (out, capacity), |previous, labels, output| {
                    let placed = token_input::render_strip(previous, labels, last, width, mirrored, |i, part, frame, title, clear| {
                        output[i] = Slot { part, frame: frame.into(), title: title.into(), clear: clear.into() };
                    });
                    strip = Strip { input: placed.input.into(), height: placed.height, last: placed.last, added: placed.added };
                    true
                });
                strip
            };
        fn loom_chip_scroll(height: f64, padding: f64, top: f64, visible: f64, offset: f64, y: f64)
            -> Scroll = Scroll::default(), {
                let (offset, overflow) = token_input::scroll(height, padding, visible, offset);
                Scroll { overflow, origin: top - offset, reveal: token_input::reveal(offset, overflow, top, y, visible) }
            };
    }
}

control_calls! {
    fn loom_text_commit_window(old: *const u16, old_count: usize, new: *const u16, new_count: usize, start: usize, length: usize)
        -> text_tools::LoomTextWindow = text_tools::LoomTextWindow::default(), {
            let mark = (start != isize::MAX as usize).then_some(start..start.saturating_add(length));
            compare_text(old, old_count, new, new_count, |a, b| loom_text_tools::unit_window(a, b, mark))
        };
    fn loom_text_mark_ranges(total: usize, start: isize, length: isize, fallback: usize, count: usize, inserted: usize, clause: isize, span: isize)
        -> text_tools::LoomTextWindow = text_tools::LoomTextWindow::default(),
        text_tools::mark_ranges(total, (start, length), (fallback, count), inserted, (clause, span));
}


control_calls! {
    fn loom_glass_group_update(existing:f64,present:bool,spacing:f64,factory:bool,host:bool) -> loom_glass::group::Update = Default::default(),
        loom_glass::group::update(present.then_some(existing), spacing, factory, host);
}

use loom_runtime::span_storage::{SpanFields, span_plan};

numbers!(SpanFields);

control_calls! {
    fn loom_span_clip(from:isize,count:isize,location:isize,length:isize) -> loom_runtime::span_storage::SpanPart = loom_runtime::span_storage::SpanPart::default(),
        loom_runtime::span_storage::SpanPart { start: from, length: count }.clipped(location, length);
    fn loom_span_region(start:isize,length:isize,end:isize,limit:isize) -> u8 = 0,
        loom_runtime::span_storage::SpanPart { start, length }.action(end, limit);
    fn loom_markdown_marker(byte:u8) -> bool = false, loom_runtime::span_storage::marker(byte);
    fn loom_markdown_needs(text:*const u8,length:usize,bold:bool) -> bool = false,
        code_text(text,length,false,|text| loom_text_tools::needs_parsing(text, bold));
    fn loom_markdown_may_hold(text:*const u8,length:usize,rich:bool,bold:bool) -> bool = false,
        lend(text,length,|bytes| bytes.is_some_and(|bytes| crate::markdown::may_hold(bytes,rich,bold)));
    fn loom_span_plan(length:isize, marks:*const SpanFields, count:usize, output:*mut SpanFields, capacity:usize) -> usize = 0, {
        let mut written = None;
        let status = fill(marks, count, output, capacity, |marks, output| {
            written = span_plan(length, marks, output);
            written.is_some()
        });
        if status == DONE { written.unwrap_or(0) } else { 0 }
    };
}

control_calls! {
    fn loom_wheel_distance(x:f64,y:f64,precise:bool,strip:bool,offset:f64,limit:f64,horizontal_only:bool,passes:bool,rtl:bool,pager:bool) -> f64 = 0., scroll::distance(x,y,precise,strip,offset,limit,horizontal_only,passes,rtl,pager);
    fn loom_stretch_advance(id:u64,tick:scroll::StretchTick) -> scroll::StretchStep = scroll::StretchStep::EMPTY, scroll::advance(id,tick);
    fn loom_stretch_settling(id:u64) -> bool = false, scroll::settling(id);
    fn loom_glide_new(time:f64,anchor:f64,velocity:f64,edges:ScrollEdges,scale:f64,phase:f64,period:f64) -> GlideResult = GlideResult::MISSING, scroll::glide(time,anchor,velocity,edges,scale,phase,period);
    fn loom_glide_offset(id:u64,time:f64) -> f64 = 0., crate::with::<GlidePlan,_>(id,|p|p.offset(time)).unwrap_or_default();
    fn loom_glide_speed(id:u64,time:f64) -> f64 = 0., crate::with::<GlidePlan,_>(id,|p|p.speed(time)).unwrap_or_default();
    fn loom_bar_strength(age:f64,hold:f64,fade:f64) -> f64 = 0., Scroller::strength(age,hold,fade);
}

#[unsafe(no_mangle)]
extern "C" fn loom_glide_read(id: u64, times: *mut f64, offsets: *mut f64, count: usize) -> bool {
    guard(false, || {
        let Some(s) = find::<GlideSamples>(id) else {
            return false;
        };
        if count != s.times.len()
            || count != s.offsets.len()
            || overlaps(times, count, offsets, count)
        {
            return false;
        }
        lend_written(times, count, |t| {
            lend_written(offsets, count, |o| {
                let (Some(t), Some(o)) = (t, o) else {
                    return false;
                };
                t.copy_from_slice(&s.times);
                o.copy_from_slice(&s.offsets);
                true
            })
        })
    })
}

#[cfg(test)]
mod drop_rules;
#[cfg(test)]
mod glide;
#[cfg(test)]
mod press_rules;
#[cfg(test)]
mod scroller;

mod glass_touch {
    use super::guard;
    use loom_runtime::controls::{Point, tab_feedback::Stretch};

    #[repr(C)]
    struct Pull {
        scale_x: f64,
        scale_y: f64,
        tx: f64,
        ty: f64,
    }

    const REST: Pull = Pull { scale_x: 1., scale_y: 1., tx: 0., ty: 0. };

    fn pull(stretch: Stretch) -> Pull {
        Pull {
            scale_x: stretch.scale.x,
            scale_y: stretch.scale.y,
            tx: stretch.translation.x,
            ty: stretch.translation.y,
        }
    }

    control_calls! {
        fn loom_glass_touch_stretch(width:f64, height:f64, x:f64, y:f64, lift:f64) -> Pull = REST,
            pull(Stretch::tracking(Point { x: width, y: height }, Point { x, y }, lift));
    }

    #[cfg(test)]
    mod tests {
        use super::loom_glass_touch_stretch;

        #[test]
        fn a_still_touch_lifts_evenly_and_a_sideways_drag_widens() {
            let still = loom_glass_touch_stretch(200., 50., 0., 0., 4.);
            assert_eq!([still.scale_x, still.scale_y, still.tx, still.ty], [1.02, 1.02, 0., 0.]);
            let right = loom_glass_touch_stretch(200., 50., 40., 0., 4.);
            assert!(right.scale_x > 1.02 && right.scale_y < 1.02 && right.tx > 0. && right.ty == 0.);
            let down = loom_glass_touch_stretch(200., 50., 0., 40., 4.);
            assert!(down.scale_x < 1.02 && down.scale_y > 1.02 && down.tx == 0. && down.ty > 0.);
        }

        #[test]
        fn stretch_has_uniform_scale_at_zero_delta() {
            let still = loom_glass_touch_stretch(200., 40., 0., 0., 4.);
            assert!((still.scale_x - 1.02).abs() <= 0.0001);
            assert!((still.scale_y - 1.02).abs() <= 0.0001);
            assert!(still.tx.abs() <= 0.0001);
            assert!(still.ty.abs() <= 0.0001);
        }

        #[test]
        fn stretch_follows_horizontal_and_vertical_drags() {
            let right = loom_glass_touch_stretch(100., 50., 40., 0., 4.);
            assert!(right.scale_x > right.scale_y);
            assert!(right.tx > 0.);
            assert!(right.ty.abs() <= 0.0001);

            let down = loom_glass_touch_stretch(100., 50., 0., 40., 4.);
            assert!(down.scale_y > down.scale_x);
            assert!(down.tx.abs() <= 0.0001);
            assert!(down.ty > 0.);
        }

        #[test]
        fn stretch_clamps_zero_size() {
            let still = loom_glass_touch_stretch(0., 0., 0., 0., 4.);
            assert!((still.scale_x - 5.).abs() <= 0.0001);
            assert!((still.scale_y - 5.).abs() <= 0.0001);
        }
    }
}

use loom_glass::{
    Size as GlassSize,
    segments::{SegmentSize, SegmentedLayout},
};

fn segment_named(bytes: &[u8]) -> Option<SegmentSize> {
    std::str::from_utf8(bytes).ok().and_then(SegmentSize::from_name)
}

control_calls! {
    fn loom_glass_segment_control(name:*const u8, length:usize, advances:*const f64, count:usize) -> GlassSize = GlassSize::default(), lend(name, length, |name| lend_optional(advances, count, |advances| {
        match (name.and_then(segment_named), advances) {
            (Some(size), Some(advances)) => SegmentedLayout::new(advances, size).control_size,
            _ => GlassSize::default(),
        }
    }));
}

#[cfg(test)]
mod segment_size_tests {
    use super::loom_glass_segment_control;

    fn height(name: &str) -> f64 {
        loom_glass_segment_control(name.as_ptr(), name.len(), std::ptr::null(), 0).height
    }

    #[test]
    fn a_control_without_labels_has_a_height_only_for_a_known_size() {
        for name in ["xl", "extraLarge", "x-large", "unified", "l", "large", "expanded", "r", "Regular", "compact", "unifiedCompact"] {
            assert!(height(name) > 0.0, "{name}");
        }
        for name in ["", "small", "mini", "xxl"] {
            assert_eq!(height(name), 0.0, "{name}");
        }
    }
}

use crate::{page::navigation, scroll::ControlRect};

control_calls! {
    fn loom_scroll_clamped(offset:f64,limit:f64) -> f64 = 0., loom_motion::clamped(offset,limit);
}

use crate::menu;
mod text_checking {
    use super::{FAILED_ANSWER, LoomBridgeAnswer, guard, lend, lend_optional, lend_written, spelling};
    use crate::{page::spelling as field, text_editor};
    use loom_runtime::controls::text_checking::{self as checking, CORRECTION, DASH, QUOTE, REPLACEMENT, Span};

    #[repr(C)]
    #[derive(Default)]
    struct Flags { marked: bool, pending: bool, next: Span }

    #[repr(C)]
    #[derive(Default)]
    struct TypingRequest { kinds: u32, range: Span }

    fn flags(editor: u64, scope: Span, rows: &mut [isize], caret: Option<isize>, length: isize, selection: Span, pending: bool) -> Flags {
        let (count, skipped) = checking::classify(rows, caret, length);
        if selection.location >= 0 {
            let words = rows[..count * 4].as_chunks::<4>().0.iter().filter(|row| row[0] == checking::SPELLING);
            let next = checking::next(words.map(|row| Span::new(row[1], row[2])), selection);
            return Flags { marked: false, pending, next: next.unwrap_or_default() };
        }
        let marked = editor != 0 && text_editor::edit(editor, |editor| {
            if let Some(skipped) = skipped {
                editor.checking.skipped = Some(skipped);
            }
            editor.marks.checked(scope.clamp(length), &rows[..count * 4]);
            !editor.marks.runs().is_empty()
        });
        Flags { marked, pending, next: Span::default() }
    }

    control_calls! {
        fn loom_checking_clamp(range:Span,length:isize) -> Span = Span::default(), range.clamp(length);
        fn loom_checking_record(editor:u64,reset:bool,track:bool,edited:Span,delta:isize,length:isize) -> bool = false, {
            editor != 0 && text_editor::edit(editor, |editor| {
                if reset {
                    editor.checking.reset();
                } else {
                    let old = Span::new(edited.location, edited.length.saturating_sub(delta)).clamp(length.saturating_sub(delta));
                    editor.marks.replace(old, delta, 0);
                    if length == 0 { editor.corrections.forget_places() }
                    if track { editor.checking.record(edited, delta, length) }
                }
                !editor.marks.runs().is_empty()
            })
        };
        fn loom_checking_rechecks(editor:u64,pending:bool,composing:bool,selection:Span) -> Span = Span::new(checking::NOT_FOUND, 0), {
            text_editor::edit(editor, |editor| {
                if pending {
                    editor.checking.take_pending(composing)
                } else {
                    editor.checking.take_skipped(selection)
                }
            }).unwrap_or(Span::new(checking::NOT_FOUND, 0))
        };
        fn loom_checking_classify(editor:u64,scope:Span,speller:u64,rows:*mut isize,count:usize,typing:bool,caret:isize,length:isize,selection:Span) -> Flags = Flags::default(), {
            let typed = typing.then_some(caret);
            if speller == 0 {
                lend_written(rows, count.saturating_mul(4), |rows| flags(editor, scope, rows.unwrap_or_default(), typed, length, selection, false))
            } else {
                text_editor::checked(editor, speller, scope, typed)
                    .map(|(mut rows, pending)| flags(editor, scope, &mut rows, typed, length, selection, pending))
                    .unwrap_or_default()
            }
        };
        fn loom_checking_mark(editor:u64,index:isize) -> text_editor::Mark = text_editor::Mark::default(), text_editor::mark(editor, index);
        fn loom_editor_spelling_frames(editor:u64,x:f64,y:f64) -> LoomBridgeAnswer = FAILED_ANSWER, text_editor::spelling_frames(editor,x,y);
        fn loom_spelling_accept(speller:u64,word:*const u16,length:usize,keeps:bool) -> usize = 0,
            lend(word, length, |word| word.and_then(|word| spelling::accept(speller, word, keeps)).unwrap_or_default());
        fn loom_page_spell(page:u64,speller:u64,revision:usize,waits:bool,focused:bool,lookup:bool,offset:usize)
            -> field::Progress = field::Progress::default(),
            field::check(page, speller, revision, waits, focused, lookup.then_some(offset)).unwrap_or_default();
        fn loom_typing_kinds(editor:u64,caret:usize,quote:bool,separator:bool,quotes:bool,dashes:bool,corrections:bool,replacements:bool) -> TypingRequest = TypingRequest::default(), {
            let settings = [(quotes, QUOTE), (dashes, DASH), (corrections, CORRECTION), (replacements, REPLACEMENT)];
            let kinds = checking::typing_kinds(quote, separator, settings.iter().filter(|kind| kind.0).fold(0, |all, kind| all | kind.1));
            let range = if kinds != 0 && editor != 0 { text_editor::typed_range(editor, caret) } else { Span::default() };
            TypingRequest { kinds, range }
        };
        fn loom_typing_plan(rows:*const isize,count:usize,caret:isize,typed:isize,order:*mut usize) -> usize = 0,
            lend_optional(rows, count.saturating_mul(3), |rows| lend_written(order, count, |order| {
                Some(checking::plan(rows?, caret, typed, order?))
            })).unwrap_or(0);
        fn loom_editor_completed_word(editor:u64,caret:usize,typed:bool,speller:u64) -> text_editor::Proposal = text_editor::Proposal::NONE,
            text_editor::completed(editor, caret, typed, speller);
        fn loom_editor_correction(editor:u64,token:u64,speller:u64,caret:usize,start:usize,length:usize) -> LoomBridgeAnswer = FAILED_ANSWER,
            text_editor::correction(editor, token, speller, caret, start..start.saturating_add(length));
        fn loom_typing_caret(caret:isize,rows:*const isize,count:usize,length:isize,editor:u64,token:u64) -> isize = caret,
            lend_optional(rows, count.saturating_mul(3), |rows| rows.map(|rows| {
                if token != 0 && let [start, length, _] = rows {
                    text_editor::corrected(editor, token, *start as usize..start.saturating_add(*length) as usize)
                }
                checking::adjusted_caret(caret, rows, length)
            })).unwrap_or(caret);
        fn loom_typing_substitutions(letters:*const u16,count:usize,shift:usize,quotes:bool,dashes:bool,marks:*const u16,marks_count:usize)
            -> LoomBridgeAnswer = FAILED_ANSWER, lend(letters, count, |letters| lend_optional(marks, marks_count, |marks| {
                spelling::substitutions(letters, shift, quotes, dashes, marks)
            }));
    }

    #[test]
    fn page_spelling_rejects_invalid_handles() {
        let empty = loom_page_spell(0, 0, 9, true, true, true, usize::MAX);
        assert_eq!(empty, field::Progress::default());
        let speller = spelling::given(b"SET UTF-8\n", b"1\nhello\n");
        assert_ne!(speller.id, 0);
        assert_eq!(loom_page_spell(speller.id, speller.id, 1, false, true, false, 0), empty);
        assert!(crate::free(speller.id));
    }

    #[test]
    fn a_word_is_accepted_through_the_border_and_a_null_word_is_refused() {
        let speller = spelling::given(b"SET UTF-8\n", b"1\nhello\n").id;
        let word: Vec<u16> = "wrold".encode_utf16().collect();
        assert_eq!(loom_spelling_accept(speller, std::ptr::null(), 1, true), 0);
        let accepted = loom_spelling_accept(speller, word.as_ptr(), word.len(), false);
        assert!(accepted > 0);
        assert!(loom_spelling_accept(speller, word.as_ptr(), word.len(), true) > accepted);
        assert!(crate::free(speller));
    }

    #[test]
    fn rows_are_read_in_place_and_null_buffers_only_count() {
        let editor = crate::text_editor::tests::opened("one two\nthree 👍 four\n", 200.);
        let mut rows = [1, 0, 2, 3, 2, 10, 1, 2, 1, 0, 30, 4, 7, 7, 7, 7];
        let found = loom_checking_classify(editor, Span::new(0, 20), 0, rows.as_mut_ptr(), 3, true, 31, 20, Span::new(-1, 0));
        assert!(found.marked);
        assert_eq!(rows[..8], [1, 2, 3, 0, 2, 11, 2, 0]);
        assert_eq!(rows[12..], [7, 7, 7, 7]);
        assert_eq!(loom_checking_rechecks(editor, false, false, Span::new(31, 0)), Span::new(checking::NOT_FOUND, 0));
        assert_eq!(loom_checking_rechecks(editor, false, false, Span::new(0, 0)), Span::new(30, 4));
        let empty = loom_checking_classify(0, Span::default(), 0, std::ptr::null_mut(), 2, false, 0, 20, Span::default());
        assert_eq!((empty.marked, empty.next), (false, Span::default()));
        let dots = |places: &mut [f64]| checking::dots([10., 30.], 14., [0., 20.], 0., 0., places);
        let (y, count) = dots(&mut []);
        let mut places = [0.; 6];
        let filled = dots(&mut places);
        assert_eq!((count, y, checking::DOT), (5, 26., 2.5));
        assert_eq!((filled.1, places), (5, [0., 4., 8., 12., 16., 0.]));
        let mut words = [1, 0, 5, 3, 1, 0, 15, 1];
        let wrap = loom_checking_classify(0, Span::default(), 0, words.as_mut_ptr(), 2, false, 0, 20, Span::new(18, 2));
        assert_eq!(wrap.next, Span::new(5, 3));
        let mut order = [9; 3];
        let plan = [2, 0, 4, 0, 4, 1, 1, 2, 2];
        assert_eq!(loom_typing_plan(plan.as_ptr(), 3, 5, 1, order.as_mut_ptr()), 2);
        assert_eq!(order, [1, 0, 9]);
        assert_eq!(loom_typing_plan(std::ptr::null(), 3, 5, 1, order.as_mut_ptr()), 0);
        assert_eq!(loom_typing_caret(10, [0, 3, 5, 10, 2, 9].as_ptr(), 2, 99, 0, 0), 19);
        let typed = loom_typing_kinds(editor, 16, false, true, true, true, true, false);
        assert_eq!((typed.kinds, typed.range), (6, Span::new(8, 8)));
        assert!(crate::free(editor));
    }
}

mod search_field {
    use super::{guard, lend_optional};
    use loom_runtime::controls::search::CaretMove;

    #[repr(C)]
    struct Movement { location: usize, length: usize, head: usize, anchor: isize, moving: isize }

    control_calls! {
        fn loom_search_step(text:*const u8,count:usize) -> u8 = 0, lend_optional(text, count, |bytes| {
            let step = bytes.and_then(|b| std::str::from_utf8(b).ok()).and_then(CaretMove::step);
            step.map_or(0, |(right, extending)| 1 + u8::from(right) + 2 * u8::from(extending))
        });
        fn loom_search_move(start:usize,length:usize,anchor:isize,forward:bool,extending:bool,neighbor:isize) -> Movement = Movement { location: start, length, head: start, anchor, moving: -1 }, {
            let mut moving = -1;
            let step = CaretMove::new(start..start.saturating_add(length), anchor.try_into().ok(), forward, extending, |index| {
                moving = index as isize;
                neighbor.try_into().ok()
            });
            Movement {
                location: step.selection.start, length: step.selection.len(), head: step.head,
                anchor: step.anchor.map_or(-1, |a| a as isize), moving,
            }
        };
    }
}

control_calls! {
    fn loom_menu_route(stack:u64,code:u32,context:menu::Context,interacted:bool) -> menu::Route = menu::Route::default(), crate::menu_stack::route(stack,code,context,interacted);
    fn loom_menu_monitor(same:bool,drag:bool,up:bool) -> u32 = 0, menu::monitor(same,drag,up);
}

fn menu_rows<T>(rows: *const u8, count: usize, missing: T, work: impl FnOnce(&[u8]) -> T) -> T {
    if count > 200_000 { return missing; }
    lend(rows, count, |data| data.map_or(missing, work))
}

#[unsafe(no_mangle)]
extern "C" fn loom_menu_press(key: menu::Key, text: *const u8, size: usize, lengths: *const u32, count: usize) -> menu::Action {
    guard(menu::Action::PASS, || {
        if count > 3 * 65536 + 3 { return menu::Action::PASS; }
        shown_string(text, size, |s| {
            lend(lengths, count, |lengths| menu::press(key, s, lengths?))
        }).unwrap_or(menu::Action::PASS)
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_menu_size(width: f64, height: f64, min: f64, max: f64, screen_width: f64, screen_height: f64, limits: *const f64, count: usize) -> menu::Dimensions {
    guard(menu::Dimensions::default(), || {
        if count > 200_000 { return menu::Dimensions::default(); }
        lend(limits, count, |data| menu::size(width, height, min, max, screen_width, screen_height, data.unwrap_or_default()))
    })
}

mod menu_exports {
    use super::{LoomBridgeAnswer, Number, guard, lend, lend_mut, shown_string};
    use crate::menu_stack::{self, Arrival, Opening, PointerEvent, PointerSpot, RowText, Step, Stroke};
    use loom_runtime::controls::Point;

    numbers!(RowText PointerSpot);

    control_calls! {
        fn loom_menu_stack_rows(stack: u64, level: usize, parent: isize, submenus: bool, from: bool, x: f64, y: f64, keyboard: bool, rows: *const RowText, count: usize, text: *const u8, size: usize) -> Step = Step::NONE, {
            if count > 65536 { return Step::NONE; }
            let opening = Opening { level, parent, submenus, from: from.then_some(Point { x, y }), keyboard };
            shown_string(text, size, |text| {
                lend(rows, count, |rows| Some(menu_stack::rows(stack, opening, rows?, text)))
            }).unwrap_or(Step::NONE)
        };
        fn loom_menu_stack_select(stack: u64, level: usize, row: isize, reveals: bool) -> Step = Step::NONE, menu_stack::select(stack, level, row, reveals);
        fn loom_menu_stack_pointer(stack: u64, level: usize, event: PointerEvent) -> Step = Step::NONE, menu_stack::pointer(stack, level, event);
        fn loom_menu_stack_exited(stack: u64, level: usize, handles: bool, leaves: bool, inside: bool) -> Step = Step::NONE, menu_stack::exited(stack, level, handles, leaves, inside);
        fn loom_menu_stack_due(stack: u64, spots: *const PointerSpot, count: usize, path: *mut usize, room: usize) -> Step = Step::NONE, {
            if count > 65536 || room > 65536 { return Step::NONE; }
            lend(spots, count, |spots| lend_mut(path, room, |path| Some(menu_stack::due(stack, spots?, path?)))).unwrap_or(Step::NONE)
        };
        fn loom_menu_stack_activate(stack: u64, level: usize, row: usize, mouse: bool, path: *mut usize, room: usize) -> Step = Step::NONE, {
            if room > 65536 { return Step::NONE; }
            lend_mut(path, room, |path| Some(menu_stack::activate(stack, level, row, mouse, path?))).unwrap_or(Step::NONE)
        };
        fn loom_menu_stack_shortcut(stack: u64, level: usize, row: usize) -> Step = Step::NONE, menu_stack::shortcut(stack, level, row);
        fn loom_menu_stack_key(stack: u64, stroke: Stroke, text: *const u8, size: usize) -> Step = Step::NONE, {
            shown_string(text, size, |text| Some(menu_stack::key(stack, stroke, text))).unwrap_or(Step::NONE)
        };
        fn loom_menu_stack_child(stack: u64, level: usize, row: isize, empty: bool, can_load: bool, keyboard: bool) -> Step = Step::NONE, menu_stack::child(stack, level, row, empty, can_load, keyboard);
        fn loom_menu_stack_loaded(stack: u64, level: usize, row: isize, arrival: Arrival) -> Step = Step::NONE, menu_stack::loaded(stack, level, row, arrival);
    }
}

mod token_input {
    use super::{ControlRect, guard};
    use loom_runtime::controls::{Point, tokens::{self, Caret}};

    #[repr(C)]
    #[derive(Default)]
    struct Position { x: f64, y: f64, height: f64 }

    #[repr(C)]
    #[derive(Default)]
    struct Character { location: usize, length: usize }

    control_calls! {
        fn loom_token_advance(x:f64,y:f64,item:f64,next:f64,more:bool,width:f64) -> Position = Position::default(), {
            let end = tokens::advance(Point { x, y }, item, more.then_some(next), width);
            Position { x: end.x, y: end.y, height: tokens::content_height(end) }
        };
        fn loom_token_forward(previous:isize,start:usize) -> bool = false, {
            let mut caret = Caret::default();
            caret.moved(usize::try_from(previous).ok().map(|p| p..p), start..start);
            caret.forward
        };
        fn loom_token_character(forward:bool,start:usize,length:usize,focused:bool,count:usize) -> Character = Character::default(), {
            let range = Caret { forward }.character(start..start.saturating_add(length), focused, count);
            Character { location: range.start, length: range.len() }
        };
        fn loom_token_line(text:f64,width:f64,padding:f64) -> f64 = width, Caret::line_width(text, width, padding);
        fn loom_token_offset(character:ControlRect,padding:f64,from:f64,width:f64,line:f64) -> f64 = from, Caret::offset(character.into(), padding, from, width, line);
    }
}

use loom_runtime::controls::shown_text;

#[repr(C)]
#[derive(Clone, Copy)]
struct ShownRange {
    start: isize,
    end: isize,
}

const NO_RANGE: ShownRange = ShownRange { start: -1, end: -1 };

fn shown_string<T>(text: *const u8, length: usize, work: impl FnOnce(&str) -> Option<T>) -> Option<T> {
    if length > 16 * 1024 * 1024 { return None; }
    lend(text, length, |data| work(std::str::from_utf8(data?).ok()?))
}

#[unsafe(no_mangle)]
extern "C" fn loom_shown_range(text: *const u8, count: usize, offset: isize, utf16: bool, paragraph: bool) -> ShownRange {
    guard(NO_RANGE, || code_text(text, count, None, |s| {
        let range = if paragraph {
            shown_text::paragraph(s, offset.max(0) as usize, utf16)
        } else {
            if utf16 && offset < 0 { return None; }
            crate::page::interaction::shown_word(s, offset.max(0) as usize, utf16)?
        };
        Some(ShownRange { start: range.start as isize, end: range.end as isize })
    }).unwrap_or(NO_RANGE))
}

#[unsafe(no_mangle)]
extern "C" fn loom_shown_copy(text: *const u8, count: usize, start: isize, end: isize, utf16: bool) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || crate::bytes(|| shown_string(text, count, |s| {
        let range = usize::try_from(start).ok()?..usize::try_from(end).ok()?;
        Some(shown_text::copy(s, range, utf16)?.as_bytes().to_vec())
    })))
}

use loom_render::text::{block_layout, stack as label_stack};

numbers!(block_layout::Block block_layout::Flow);

control_calls! {
    fn loom_block_begin(options:block_layout::Options, blocks:*const block_layout::Block, count:usize)
        -> block_layout::Flow = block_layout::Flow { done: true, ..Default::default() },
        lend(blocks, count, |items| block_layout::Flow::new(&options, items.unwrap_or_default()));
    fn loom_block_advance(flow:*mut block_layout::Flow, options:block_layout::Options,
                          blocks:*const block_layout::Block, count:usize, length:isize, width:f64, rtl:bool) -> bool = false,
        edit(blocks, count, flow, 1, |items, output| {
            output[0].advance(&options, items, length, width, rtl);
            true
        }) == DONE;
}

control_calls! {
    fn loom_label_line(id:u64, question:line_geometry::Question, letters:*const label::Letter, count:usize,
                       row:*mut label::Row, placed:*mut Placed, places:usize, runs:*mut Run, room:usize)
        -> Found = Found { line: Laid { kept: -1, ..Default::default() }, ..Default::default() }, {
        let rows = usize::from(!row.is_null());
        if !apart(&[span(letters, count)], &[span(row, rows), span(placed, places), span(runs, room)]) {
            Found { line: Laid { kept: -1, ..Default::default() }, ..Default::default() }
        } else {
            lend_optional(letters, count, |letters| lend_optional_written(row, rows, |rows| {
                lend_optional_written(placed, places, |placed| lend_optional_written(runs, room, |runs| {
                    Some(labels::line(id, question, letters?, labels::Buffers { rows: rows?, placed: placed?, runs: runs? }))
                }))
            })).unwrap_or(Found { line: Laid { kept: -1, ..Default::default() }, ..Default::default() })
        }
    };
    fn loom_label_lay(id:u64, ask:label::Ask, mark:labels::Marked, wanted_start:isize, wanted_length:isize,
                      letters:*const label::Letter, count:usize, rows:*mut label::Row, row_room:usize,
                      placed:*mut Placed, places:usize, runs:*mut Run, run_room:usize)
        -> labels::Lay = labels::Lay::default(), {
        if !apart(&[span(letters, count)], &[span(rows, row_room), span(placed, places), span(runs, run_room)]) {
            labels::Lay::default()
        } else {
            let wanted = label::Wanted { start: wanted_start, length: wanted_length };
            lend_optional(letters, count, |letters| lend_optional_written(rows, row_room, |rows| {
                lend_optional_written(placed, places, |placed| lend_optional_written(runs, run_room, |runs| {
                    Some(labels::lay(id, ask, mark, wanted, letters?, labels::Buffers { rows: rows?, placed: placed?, runs: runs? }))
                }))
            })).unwrap_or_default()
        }
    };
}

use loom_render::text::glyph_reuse;
use loom_render::text::label;
use crate::labels;
use loom_render::text::line_geometry::{self, Found, Hit, Laid, Placed, Run};
numbers!(Placed Run label::Letter label::Span label::Look label::Row label::SpotAsk label::Spot);

fn lend_optional_written<T: Number, R>(data: *mut T, length: usize, work: impl FnOnce(Option<&mut [T]>) -> R) -> R {
    if length == 0 {
        work(Some(&mut []))
    } else {
        lend_written(data, length, work)
    }
}

fn span<T>(data: *const T, count: usize) -> std::ops::Range<usize> {
    data.addr()..data.addr().saturating_add(count.saturating_mul(size_of::<T>()))
}

fn apart(inputs: &[std::ops::Range<usize>], outputs: &[std::ops::Range<usize>]) -> bool {
    outputs.iter().enumerate().all(|(i, output)| {
        inputs.iter().chain(&outputs[..i]).all(|other| other.start.max(output.start) >= other.end.min(output.end))
    })
}

control_calls! {
    fn loom_glyph_plain(unit:u16) -> bool = false, glyph_reuse::plain(unit);
    fn loom_glyph_reuse(text:*const u8, length:usize, borders:*const isize, count:usize) -> bool = false,
        lend(text, length, |bytes| lend(borders, count, |edges| {
            bytes.zip(edges).is_some_and(|(bytes, edges)| glyph_reuse::keeps_glyphs(bytes, edges))
        }));
    fn loom_label_spots(id:u64, asks:*const label::SpotAsk, spots:*mut label::Spot, count:usize) -> bool = false, {
        apart(&[span(asks, count)], &[span(spots, count)]) && lend(asks, count, |asks| lend_written(spots, count, |spots| {
            asks.zip(spots).is_some_and(|(asks, spots)| labels::spots(id, asks, spots))
        }))
    };
    fn loom_label_character(id:u64, line:label::LineName, x:f64, fallback:isize) -> Hit = Hit { character: fallback, ..Default::default() },
        labels::character(id, line, x, fallback);
}

#[cfg(test)]
fn held(advances: &[f64], parts: &[line_fit::Reading]) -> labels::Held {
    let units = vec![97u16; advances.len()];
    let letters: Vec<_> = advances.iter().enumerate()
        .map(|(location, &advance)| label::Letter { location: location as isize, length: 1, advance, color: false }).collect();
    let spans = [label::Span { end: advances.len() as isize, style: 0 }];
    let looks = [label::Look { attached: true, ..Default::default() }];
    loom_label_open(0, 0, 0, 0, units.as_ptr(), units.len(), letters.as_ptr(), letters.len(), spans.as_ptr(), 1, looks.as_ptr(), 1,
                    std::ptr::null(), 0, std::ptr::null(), 0, parts.as_ptr(), parts.len())
}

#[cfg(test)]
fn held_line(id: u64, location: isize, length: isize, row: &mut label::Row, placed: &mut [Placed], runs: &mut [Run]) -> Found {
    let question = line_geometry::Question { start: location, count: length, exact: true, ..Default::default() };
    loom_label_line(id, question, std::ptr::null(), 0, row, placed.as_mut_ptr(), placed.len(), runs.as_mut_ptr(), runs.len())
}

#[cfg(test)]
#[test]
fn loom_label_geometry_refuses_missing_and_short_buffers() {
    use loom_render::text::line_geometry::{Caret, Extent};
    let text = held(&[4., 6.], &[]);
    let (mut row, mut placed, mut runs) = (label::Row::default(), [Placed::default(); 2], [Run::default(); 2]);
    assert_eq!(held_line(text.id, 0, 2, &mut row, &mut placed, &mut runs).line.kept, 2);
    assert_eq!((placed[1].x, placed[1].logical), (4., 1));
    assert_eq!((row.glyphs, row.runs, runs[0].max), (2, 1, 10.));
    assert_eq!(held_line(text.id, 0, 2, &mut row, &mut [], &mut []).line.kept, 0);
    assert_eq!(held_line(text.id, 0, 2, &mut row, &mut placed[..1], &mut runs).line.kept, -1);
    assert_eq!(held_line(0, 0, 2, &mut row, &mut placed, &mut runs).line.kept, -1);
    let line = label::LineName { length: 2, ..Default::default() };
    let spot = |id, location, length| {
        let (ask, mut spot) = (label::SpotAsk { line, location, length, ink: true }, label::Spot::default());
        (loom_label_spots(id, &ask, &mut spot, 1), spot)
    };
    let at = |edge| Caret { primary: edge, secondary: edge };
    assert_eq!((spot(text.id, 1, 0).1.from, spot(text.id, 1, 0).1.to), (at(4.), at(4.)));
    assert_eq!((spot(0, 1, 0), spot(u64::MAX, 1, 0)), ((false, label::Spot::default()), (false, label::Spot::default())));
    assert!(!loom_label_spots(text.id, std::ptr::null(), std::ptr::null_mut(), 1));
    assert_eq!((loom_label_character(text.id, line, 9., -1).character, loom_label_character(0, line, 9., -7).character), (2, -7));
    assert_eq!((loom_label_character(text.id, line, 3., -1), loom_label_character(0, line, 3., -7)),
               (Hit { character: 1, location: 0, found: true }, Hit { character: -7, ..Default::default() }));
    assert_eq!(spot(text.id, 0, 2).1.extent, Extent { min: 0., max: 10., found: true });
    assert_eq!(spot(0, 0, 2).1.extent, Extent::default());
    assert!(loom_bridge_free(text.id));
}

#[cfg(test)]
#[test]
fn loom_label_line_uses_only_the_requested_slice() {
    let parts = [line_fit::Reading { end: 4, level: 1, paragraph: 0 }];
    let text = held(&[5., 7., 8., 20.], &parts);
    let (mut row, mut placed, mut runs) = (label::Row::default(), [Placed::default(); 2], [Run::default(); 2]);
    let mut measure = |location, placed: &mut [Placed]| held_line(text.id, location, 2, &mut row, placed, &mut runs);
    assert_eq!(measure(1, &mut placed).line.width, 15.);
    assert_eq!(placed.map(|g| g.advance), [8., 7.]);
    assert_eq!((measure(3, &mut placed).count, measure(3, &mut placed).line.width), (1, 20.));
    assert_eq!((measure(isize::MAX, &mut placed).count, measure(isize::MAX, &mut placed).line.width), (0, 0.));
    assert_eq!(measure(1, &mut placed[..1]).line, Laid { kept: -1, ..Default::default() });
    let mut measured = label::Row::default();
    let found = held_line(text.id, 1, 2, &mut measured, &mut [], &mut []);
    assert_eq!(found.line.width, measure(1, &mut placed).line.width);
    assert_eq!(measured, label::Row { logical: 0, glyphs: 0, runs: 0, ..row });
    let plain = held(&[5., 7., 8., 20.], &[]);
    let found = held_line(plain.id, 0, 2, &mut row, &mut [], &mut []);
    assert_eq!((found.line.width, found.line.kept), (12., 0));
}

#[cfg(test)]
#[test]
fn loom_label_reuse_requires_a_held_text() {
    let text = held(&[7.], &[]);
    let keeps = |id| {
        let question = line_geometry::Question { width: 7., count: 1, exact: true, ..Default::default() };
        loom_label_line(id, question, std::ptr::null(), 0, std::ptr::null_mut(), std::ptr::null_mut(), 0, std::ptr::null_mut(), 0).keeps
    };
    assert_eq!(keeps(0).upper, 0.);
    assert_eq!(keeps(text.id).lower, 7.);
    let line = |limit| {
        let question = line_geometry::Question { width: 100., wraps: true, reshaped: true, limit, ..Default::default() };
        loom_label_line(text.id, question, std::ptr::null(), 0, std::ptr::null_mut(), std::ptr::null_mut(), 0, std::ptr::null_mut(), 0).end
    };
    assert_eq!((line(usize::MAX), line(0)), (1, 0));
}

#[cfg(test)]
#[test]
fn loom_label_lay_refuses_missing_short_and_overlapping_storage() {
    let (text, mark) = (held(&[6., 6.], &[]), held(&[2.], &[]));
    let ask = label::Ask { length: 2, width: 8., ..Default::default() };
    let marked = labels::Marked { id: mark.id, start: 0, length: 1 };
    let (mut rows, mut placed, mut runs) = ([label::Row::default(); 1], [Placed::default(); 3], [Run::default(); 3]);
    let (row, spot, run) = (rows.as_mut_ptr(), placed.as_mut_ptr(), runs.as_mut_ptr());
    let lay = |rows: *mut label::Row, places, letters: *const label::Letter, count| {
        loom_label_lay(text.id, ask, marked, 0, 0, letters, count, rows, 1, spot, places, run, 3)
    };
    let none = std::ptr::null();
    let cut = lay(row, 3, none, 0);
    assert_eq!((cut.laid, cut.lines, cut.glyphs, cut.short), (true, 1, 2, false));
    assert!(!lay(std::ptr::null_mut(), 3, none, 0).laid);
    let short = lay(row, 1, none, 0);
    assert_eq!((short.short, short.glyphs), (true, 2));
    assert!(!lay(row, 3, row.cast_const().cast(), 1).laid);
    assert_eq!((rows[0].cut_start, rows[0].cut_end, rows[0].width, rows[0].logical), (1, 2, 8., 1));
    assert_eq!((placed[1].style, placed[1].token, runs[0].location), (1, true, 0));
    assert!(loom_bridge_free(text.id) && loom_bridge_free(mark.id));
}

#[cfg(test)]
#[test]
fn loom_label_refuses_a_freed_or_foreign_text() {
    let text = held(&[5.], &[]);
    let other = crate::keep(|_| 0, || Some(7u32)).id;
    let (mut row, mut placed, mut runs) = (label::Row::default(), [Placed::default(); 1], [Run::default(); 1]);
    assert_eq!(held_line(text.id, 0, 1, &mut row, &mut placed, &mut runs).line.kept, 1);
    assert!(loom_bridge_free(text.id));
    assert!(!loom_bridge_free(text.id));
    let next = held(&[9.], &[]);
    assert!(next.id != text.id);
    for id in [text.id, other, 0, u64::MAX] {
        row = label::Row::default();
        assert_eq!(held_line(id, 0, 1, &mut row, &mut placed, &mut runs).line.kept, -1);
        let ask = label::Ask { length: -1, width: 100., ..Default::default() };
        let lay = loom_label_lay(id, ask, labels::Marked::default(), 0, 0, std::ptr::null(), 0, &mut row, 1,
                                 placed.as_mut_ptr(), 1, runs.as_mut_ptr(), 1);
        assert_eq!((lay.laid, lay.lines, row.length), (false, 0, 0));
    }
    assert!(loom_bridge_free(next.id) && loom_bridge_free(other));
}

#[cfg(test)]
#[test]
fn loom_label_open_refuses_missing_storage() {
    let units = [9u16];
    let letters = [label::Letter { length: 1, ..Default::default() }];
    let spans = [label::Span { end: 1, style: 0 }];
    let looks = [label::Look::default()];
    let open = |units: *const u16, breaks: *const isize, offset| {
        loom_label_open(0, offset, 0, 0, units, 1, letters.as_ptr(), 1, spans.as_ptr(), 1, looks.as_ptr(), 1, breaks, 1,
                        std::ptr::null(), 0, std::ptr::null(), 0)
    };
    assert_eq!(open(std::ptr::null(), [1].as_ptr(), 0).id, 0);
    assert_eq!(open(units.as_ptr(), std::ptr::null(), 0).id, 0);
    assert_eq!(open(units.as_ptr(), [1].as_ptr(), 1).id, 0);
    assert_eq!(loom_label_open(0, 0, 0, 1, units.as_ptr(), 1, letters.as_ptr(), 1, spans.as_ptr(), 1, looks.as_ptr(), 1, [1].as_ptr(), 1,
                               std::ptr::null(), 0, std::ptr::null(), 0).id, 0);
    let text = open(units.as_ptr(), [1].as_ptr(), 0);
    assert!(text.id != 0 && text.tabs);
    let (mut row, mut placed, mut runs) = (label::Row::default(), [Placed::default()], [Run::default()]);
    assert_eq!(held_line(text.id, 0, 2, &mut row, &mut placed, &mut runs).count, 1);
    assert!(loom_bridge_free(text.id));
}

use crate::navigation as nav;
use loom_motion::pages::StageGeometry;

use loom_runtime::controls::text_drop::{self, Transfer};

control_calls! {
    fn loom_drag_offer(within:bool,editable:bool) -> text_drop::DragOffer = Default::default(), text_drop::offer(within,editable);
    fn loom_drop_hover(index:usize,start:isize,count:usize,same:bool,offer:text_drop::Offer,local:bool,flags:u32) -> text_drop::Hover = Default::default(), {
        let offer = if local { text_drop::Offer::local(flags) } else { offer };
        offer.hover(index, text_tools::dragged(start,count).as_ref(), same)
    };
    fn loom_drop_removed(start:isize,count:usize,moved:bool,length:usize) -> bool = false,
        text_drop::removed(text_tools::dragged(start,count),moved,length).is_some();
    fn loom_editor_follow(positions:text_tools::EditorPositions,delta:isize,length:isize,original:isize,external:bool) -> text_tools::EditorPositions = positions,
        positions.follow(delta,length,original,external);
    fn loom_drop_begin(index:usize,start:isize,count:usize,same:bool,moving:bool,length:usize) -> Transfer = Transfer{finished:true,..Default::default()},
        Transfer::new(index,text_tools::dragged(start,count),same,moving,length);
    fn loom_drop_reply(step:Transfer,accepted:bool) -> Transfer = Transfer{finished:true,..Default::default()}, step.reply(accepted);
    fn loom_text_service(sends:bool,send_ok:bool,returns:bool,return_ok:bool,selected:bool,editable:bool) -> bool = false,
        text_drop::service(sends.then_some(send_ok),returns.then_some(return_ok),selected,editable);
}

control_calls! {
    fn loom_route_duration(stage:nav::Stage,base:f64) -> f64 = base, StageGeometry::from(stage).scaled(base);
    fn loom_route_x(x:f64,width:f64,container:f64,rtl:bool) -> f64 = x, StageGeometry::new(container).page_x(x,width,rtl);
    fn loom_reveal_center(viewport:f64,top:f64,bottom:f64,content:f64,scale:f64,row:f64,height:f64) -> f64 = f64::NAN, nav::center(viewport,top,bottom,content,scale,row,height);
}

use loom_render::text::line_fit;

numbers!(isize line_fit::Shaped line_fit::Scalar line_fit::Reading);

control_calls! {
    fn loom_label_open(earlier:u64, offset:isize, same:usize, first:usize, units:*const u16, length:usize, letters:*const label::Letter, count:usize,
                       spans:*const label::Span, span_count:usize, looks:*const label::Look, look_count:usize,
                       breaks:*const isize, total:usize, fallback:*const line_fit::Scalar, scalars:usize,
                       parts:*const line_fit::Reading, readings:usize) -> labels::Held = labels::Held::default(), {
        lend_optional(units, length, |units| lend_optional(letters, count, |letters| {
            lend_optional(spans, span_count, |spans| lend_optional(looks, look_count, |looks| {
                lend_optional(breaks, total, |breaks| lend_optional(fallback, scalars, |fallback| {
                    lend_optional(parts, readings, |readings| Some(labels::open(earlier, label::Source {
                        offset, same, first, units: units?, letters: letters?, spans: spans?, looks: looks?, breaks: breaks?,
                        fallback: fallback?, readings: readings?,
                    })))
                }))
            }))
        })).unwrap_or_default()
    };
    fn loom_text_span_font(data:*const u8,count:usize,scalar:bool,out:*mut u32,length:usize) -> usize = 0,
        if overlaps(data,count,out,length) { 0 } else {
            lend(data,count,|data|lend_mut(out,length,|out|data.zip(out).and_then(|(data,out)|crate::page::fonts::merge(data,scalar,out)).unwrap_or(0)))
        };
    fn loom_text_limits() -> loom_runtime::environment::TextLimits = Default::default(), loom_runtime::environment::LIMITS;
    fn loom_text_ink_scale(scale:f64) -> f64 = 0., loom_runtime::environment::ink_scale(scale).unwrap_or(0.);
    fn loom_text_width(width:f64) -> f64 = f64::MAX, loom_runtime::environment::positive_width(width).unwrap_or(f64::MAX);
    fn loom_text_limit(count:i64) -> i64 = 0, loom_runtime::environment::line_limit(count);
    fn loom_text_outline(x:f64,y:f64,width:f64,height:f64,scale:f64) -> loom_runtime::environment::InkBounds = Default::default(),
        loom_runtime::environment::outline(x, y, width, height, scale);
    fn loom_text_measurement(key:*const u8,length:usize,spans:bool,rendered:bool) -> loom_runtime::environment::TextMeasurement = Default::default(),
        code_text(key, length, Default::default(), |name| loom_runtime::environment::TextMeasurement::new(name, spans, rendered).unwrap_or_default());
    fn loom_text_answer_width(plan:loom_runtime::environment::TextMeasurement,width:f64,height:f64,lines:i64) -> f64 = -1.,
        plan.width(width, height, lines).unwrap_or(-1.);
    fn loom_text_font_size(n:f64) -> f64 = 13., crate::page::fonts::size(n);
    fn loom_text_font(n:f64,kern:f64,name:usize,style:usize,markdown:usize,design:*const u8,d:usize,truncation:*const u8,t:usize)
        -> crate::page::fonts::Font = Default::default(),
        lend(design,d,|a|lend(truncation,t,|b|crate::page::fonts::font(n,kern,name,style,markdown,a.unwrap_or_default(),b.unwrap_or_default())));
}

use crate::find_text;

control_calls! {
    fn loom_shown_unit(clicks:isize,whole:bool) -> u8 = 0, find_text::unit(clicks,whole);
    fn loom_shown_extend(start:isize,end:isize,index:isize) -> ShownRange = NO_RANGE, if index < 0 {ShownRange{start,end}} else {ShownRange{start:start.min(index),end:end.max(index)}};
}

use crate::flight;

use loom_render::word_dust::{HostedWord as DustWord, native as dust_native};
const _: () = assert!(size_of::<DustWord>() == 8 * size_of::<u64>());
numbers!(ControlRect DustWord);

control_calls! {
    fn loom_scroll_turn(view:scroll::Viewport,direction:u8) -> f64 = f64::NAN, view.turn(direction);
    fn loom_scroll_move(view:scroll::Viewport,delta:f64) -> scroll::ScrollPlacement = scroll::ScrollPlacement::UNCHANGED, view.motion(delta);
    fn loom_scroll_bottom(value:f64,limit:f64) -> bool = false, value>=limit-0.5;
}
control_calls! {
    fn loom_wheel_autoscroll(rendered:bool,limit:f64,y:f64,top:f64,height:f64) -> f64 = 0., scroll::autoscroll(rendered,limit,y,top,height);
}

control_calls! {
    fn loom_scroll_spring(duration:f64) -> ControlRect = ControlRect::default(), {
        match loom_motion::NavigationPlan::spring(duration).kind {
            loom_motion::CurveKind::Spring { stiffness, damping, .. } => ControlRect { x: stiffness, y: damping, ..Default::default() },
            _ => ControlRect::default(),
        }
    };
    fn loom_scroll_leading(value:f64,limit:f64,horizontal:bool,rtl:bool,pager:bool) -> f64 = value, if horizontal && rtl && !pager {limit-value} else {value};
}

control_calls! {
    fn loom_indicator_width(style:scroll::IndicatorStyle,hover:bool) -> f64 = 3., style.width(hover);
    fn loom_indicator_radius(style:scroll::IndicatorStyle,width:f64,hover:bool) -> f64 = 0., style.radius(width,hover);
    fn loom_indicator_track(style:scroll::IndicatorStyle,height:f64,content:f64,top:f64,bottom:f64,chrome_top:f64,chrome_bottom:f64,margin:f64,minimum:f64) -> scroll::Track = scroll::Track::default(), scroll::indicator_track(style,height,content,top,bottom,chrome_top,chrome_bottom,margin,minimum);
    fn loom_indicator_frame(knob:scroll::Knob,expanded:bool,scale:f64) -> ControlRect = ControlRect::default(), knob.frame(expanded,scale);
}

use loom_motion::menu as placement;

control_calls! {
    fn loom_menu_fit(at:f64,length:f64,limit:f64,margin:f64) -> f64 = at, placement::fit(at,length,limit,margin);
    fn loom_menu_place(place:placement::Place) -> placement::Placed = placement::Placed::default(), place.placed();
}

control_calls! {
    fn loom_menu_width(screen:f64,minimum:f64) -> f64 = f64::NAN, loom_runtime::controls::submenu::width_limit(screen,minimum).unwrap_or(f64::NAN);
}

#[unsafe(no_mangle)]
extern "C" fn loom_access_tree(id: u64, sensitive: bool, surface: crate::page::SpokenSurface, x: f64, y: f64, focus: u64, recited: *const u32, count: usize, shown: *const u8, length: usize) -> LoomBridgeAnswer {
    guard(FAILED_ANSWER, || lend(recited, count, |recited| lend(shown, length, |shown| crate::page::recited_tree(id, sensitive, surface, x, y, focus, recited.unwrap_or_default(), shown.unwrap_or_default()))))
}

#[unsafe(no_mangle)]
extern "C" fn loom_menu_match(rows:*const u8,count:usize,kind:u8,selected:isize,repeat:bool,plain:bool)->isize {
    guard(-1, || menu_rows(rows,count,-1,|bits| menu::match_index(bits,kind,selected,repeat,plain)))
}

control_calls! {
    fn loom_route_wheel(p:u64,m:u64,t:bool,r:bool,coasting:bool,c:bool,hit:i8) -> scroll::WheelRoute = scroll::WheelRoute::default(), scroll::route(p,m,t,r,coasting,c,hit);
    fn loom_wheel_delta_x(x:f64,rtl:bool) -> f64 = x, if rtl {-x} else {x};
    fn loom_scroll_decision(order:navigation::Order,key:*const u8,count:usize) -> navigation::Decision = navigation::Decision::default(), lend(key,count,|bytes| bytes.map(|key| navigation::decide(order,key)).unwrap_or_default());
    fn loom_scroll_install(ticket:navigation::Ticket,before:f64,placed:f64,limit:f64,scale:f64,now:f64) -> navigation::Frame = navigation::Frame::default(), navigation::install(ticket,before,placed,limit,scale,now);
    fn loom_scroll_rate(rate:isize,present:bool) -> isize = 60, if present {rate} else {60};
    fn loom_scroll_area(view:scroll::Viewport,scroll:bool,pager:bool) -> scroll::ScrollArea = scroll::ScrollArea::default(), view.area(scroll,pager);
    fn loom_scroll_elastic(value:f64,limit:f64) -> f64 = 0., value-loom_motion::clamped(value,limit);
    fn loom_scroll_settle(view:scroll::Viewport) -> i8 = -1, { let mut p=view.position(); if p.horizontal {-1} else { p.settle(p.value); i8::from(p.sticks_to_bottom) } };
}

control_calls! {
    fn loom_pin_steps(span:f64) -> usize = 1, loom_runtime::controls::track::pin_steps(span);
    fn loom_pin_time(begin:f64,span:f64,i:usize,count:usize) -> f64 = begin, begin+span*i as f64/count as f64;
    fn loom_pin_offset(from:f64,progress:f64) -> f64 = 0., -from*(1.-progress);
    fn loom_trail_match(t:f64,old:f64,y:f64,position:f64,base:f64) -> bool = false, !((t-old).abs()>0.000001 || (y+base-position).abs()>0.001);
    fn loom_trail_span(last:f64,first:f64) -> f64 = 0., (last-first).max(1./240.);
    fn loom_trail_step(base:f64,previous:f64) -> f64 = 0., previous-base;
}

control_calls! {
    fn loom_nav_change(attached:bool,motion:bool,push:bool,swiping:bool,remove:bool,inset:f64) -> nav::Stack = nav::Stack::default(), nav::change(attached,motion,push,swiping,remove,inset);
    fn loom_nav_target(close:bool,empty:bool,index:isize,specified:bool,depth:isize,locked:bool,at_root:bool) -> isize = -1, nav::target(close,empty,index,specified,depth,locked,at_root);
    fn loom_nav_key(locked:bool,covered:bool,depth:isize) -> nav::KeyRoute = nav::KeyRoute::default(), nav::key_route(locked,covered,depth);
    fn loom_nav_frame(input:nav::Layout) -> nav::PageFrame = nav::PageFrame::default(), input.frame();
    fn loom_nav_initial(frame:ControlRect,left:f64,top:f64) -> ControlRect = ControlRect::default(), nav::initial(frame,left,top);
    fn loom_nav_columns(w:f64,l:f64,t:f64,k:f64,rtl:bool,own:f64,host:f64,reserved:bool,hosted:bool) -> nav::Columns = nav::Columns::default(), nav::columns(w,l,t,k,rtl,own,host,reserved,hosted);
    fn loom_nav_advance(swipe:nav::SwipeUpdate,event:u64,x:f64,y:f64,time:f64,inverted:bool,rtl:bool,width:f64,flings:bool) -> nav::SwipeUpdate = nav::SwipeUpdate::default(), nav::advance(swipe,event,x,y,time,inverted,rtl,width,flings);
    fn loom_nav_swipe(back:bool,phase:u8,previous:u8,answer:bool) -> u8 = 0, nav::navigate(back,phase,previous,answer);
    fn loom_nav_settle(swipe:nav::SwipeUpdate,distance:f64) -> f64 = 0., nav::settle(swipe,distance);
}

control_calls! {
    fn loom_nav_step(current:ControlRect,target:ControlRect,animated:bool,layer:bool) -> u8 = 0, nav::frame_step(current,target,animated,layer);
    fn loom_nav_resize(y:f64,shown:ControlRect,placed_y:f64,placed:ControlRect) -> u8 = 0, nav::frame_change(y,shown,placed_y,placed);
}

control_calls! {
    fn loom_nav_moves(w:f64,h:f64) -> bool = false, loom_motion::modal::ModalMorphRun::moves_content(loom_motion::Size{width:w,height:h});
}

control_calls! {
    fn loom_editor_target(id:u64,name:*const c_char,length:usize,pose:crate::text_editor::Pose,moving:bool,height:f64,
        windows:bool,mac:bool,cuts:*const usize,count:usize,start:isize,span:usize) -> crate::text_editor::Pose = Default::default(),
        shown_string(name.cast(), length, |name| lend_optional(cuts, count, |cuts| {
            let words = if start < 0 {
                loom_render::text::editor::Words::Cuts(cuts?)
            } else {
                let start = start as usize;
                loom_render::text::editor::Words::Edges(start..start.checked_add(span)?)
            };
            crate::text_editor::target(id, name, pose, moving.then_some(height), windows, mac, words)
        })).unwrap_or_default();
    fn loom_editor_hit(id:u64,x:f64,y:f64) -> loom_render::text::editor::Hit = Default::default(), crate::text_editor::hit(id,x,y);
    fn loom_editor_wheel(id:u64,offset:f64,limit:f64,delta:f64,phase:u64,momentum:u64,bouncing:bool) -> scroll::EditorScroll = Default::default(),
        crate::text_editor::edit(id, |editor| editor.wheel.turn(offset,limit,delta,phase,momentum,bouncing));
}

control_calls! {
    fn loom_menu_pose(opened:f64,closed:f64,time:f64,still:bool,radius:f64,width:f64,height:f64) -> menu::Bubble = menu::Bubble::default(), menu::pose(opened,closed,time,still,radius,width,height);
}

numbers!(find_text::Mark);

#[unsafe(no_mangle)]
extern "C" fn loom_selection_marks(rects:*const ControlRect,count:usize,outer:f64,inner:f64,output:*mut find_text::Mark,capacity:usize)->usize{
    guard(0,||{
        if count>1_048_576 || capacity>4_194_304 || overlaps(rects,count,output,capacity) {return 0;}
        lend(rects,count,|input|lend_written(output,capacity,|out|{
            let (Some(input),Some(out))=(input,out) else{return 0;};
            let marks=find_text::block_corners(input,outer,inner);
            let Some(to)=out.get_mut(..marks.len()) else{return 0;};
            to.copy_from_slice(&marks);
            marks.len()
        }))
    })
}

control_calls! {
    fn loom_selection_radius(height:f64) -> f64 = 0., loom_render::selection_shape::radius(height);
    fn loom_selection_band(baseline:f64,height:f64,descent:f64,leading:f64) -> ControlRect = ControlRect::default(), find_text::selection_band(baseline,height,descent,leading);
}

#[unsafe(no_mangle)]
extern "C" fn loom_follow_samples(times:*const f64,offsets:*const f64,count:usize,origin:f64,kinks:*const f64,length:usize)->LoomBridgeAnswer{
    guard(FAILED_ANSWER,||{
        if count>1_048_576 || length>1_048_576 {return FAILED_ANSWER;}
        lend(times,count,|t|lend(offsets,count,|y|lend(kinks,length,|k|{
            let (Some(t),Some(y),Some(k))=(t,y,k) else{return FAILED_ANSWER;};
            scroll::follow(t,y,origin,k)
        })))
    })
}

control_calls! {
    fn loom_course_time(id:u64,from:f64,v:f64,top:f64,bottom:f64,height:f64,now:f64) -> f64 = f64::INFINITY, scroll::course(id,from,v,top,bottom,height,now);
    fn loom_follow_fraction(time:f64,start:f64,span:f64) -> f64 = 0., (time-start)/span;
}

#[unsafe(no_mangle)]
extern "C" fn loom_menu_purify(rows:*const u8,count:usize,kept:*mut u8)->bool {
    guard(false, || !overlaps(rows,count,kept,count) && menu_rows(rows,count,false,|bits| lend_mut(kept,count,|out|out.is_some_and(|out|menu::purify(bits,out)))))
}
control_calls! {
    fn loom_menu_title(length:usize,remove:bool) -> usize = 0, if remove && length>loom_runtime::controls::menu::TITLE_LIMIT {loom_runtime::controls::menu::TITLE_LIMIT} else {0};
    fn loom_menu_return(down:bool,key:u16) -> bool = false, down && matches!(key,36|76);
    fn loom_menu_command(first:u32,length:usize,key:u16,command:bool) -> u8 = 0, menu::command(first,length,key,command);
}

control_calls! {
    fn loom_slide_delta(current:f64,x:f64,y:f64,horizontal:bool,anchor:f64,top:f64,leading:f64) -> f64 = f64::NAN, scroll::slide_delta(current,x,y,horizontal,anchor,top,leading);
    fn loom_slide_request(distance:f64,bounce:f64) -> f64 = 0., scroll::slide_request(distance,bounce);
    fn loom_slide_wake(current:f64,limit:f64,distance:f64,shown:f64) -> f64 = f64::NAN, scroll::wake_offset(current,limit,distance,shown);
    fn loom_slide_adopt(offset:f64,overscroll:f64,vertical:bool) -> f64 = 0., scroll::slide_adopt(offset,overscroll,vertical);
}

use crate::editor_history::{self, State as HistoryState};
use loom_runtime::controls::field::{EditRun, EditStep};

control_calls! {
    fn loom_history_edit(run:EditRun,kind:u8,start:usize,length:usize,inserted:usize) -> EditStep = EditStep::default(),
        editor_history::edit(run,kind,start,length,inserted);
    fn loom_history_group(id:u64,limit:usize,begin:bool) -> HistoryState = HistoryState::default(), editor_history::update(editor_history::opened(id,limit), |s| s.group(begin));
    fn loom_history_add(id:u64,limit:usize,owner:u64,action:u64,edit:editor_history::Edit,text:*const u8,bytes:usize,runs:*const usize,count:usize)
        -> HistoryState = HistoryState::default(), lend_optional(text, bytes, |text| lend_optional(runs, count, |runs| {
            let (Some(text), Some(runs)) = (text, runs) else { return HistoryState::default() };
            editor_history::update(editor_history::opened(id,limit), |s| s.add(owner,action,edit,text,runs))
        }));
    fn loom_history_remove(id:u64,owner:u64) -> HistoryState = HistoryState::default(), editor_history::update(id, |s| s.remove(owner));
    fn loom_history_next(id:u64,undo:bool) -> HistoryState = HistoryState::default(), editor_history::update(id, |s| s.next(undo));
}

control_calls! {
    fn loom_text_menu_kind(text:bool,hidden:bool,local:bool,parent:bool,selectable:bool) -> u8 = 0, find_text::menu_kind(text,hidden,local,parent,selectable);
}

control_calls! {
    fn loom_flight_drop(scale:f64,duration:f64,fade:f64,spring:bool,elapsed:f64) -> flight::DropLook = flight::DropLook::default(), flight::drop_look(scale,duration,fade,spring,elapsed);
    fn loom_flight_visible(frame:ControlRect) -> bool = false, flight::visible(frame);
    fn loom_flight_wait(timeout:f64) -> f64 = 0.05, timeout.max(0.05);
    fn loom_flight_end(since:f64,hold:f64,timeout:f64) -> f64 = since, since+hold+timeout;
    fn loom_flight_poll(empty:bool,polling:bool) -> bool = false, !empty && !polling;
    fn loom_flight_due(now:f64,until:f64) -> bool = false, now>=until;
    fn loom_flight_snapshot(snapshot:bool,picture:bool) -> bool = false, snapshot || picture;
    fn loom_flight_same(id:bool,window:bool) -> bool = false, id && window;
    fn loom_flight_mask(radius:f64) -> bool = false, radius>0.;
    fn loom_flight_release(overlay:bool,animation:bool) -> bool = false, !overlay && !animation;
}

control_calls! {
    fn loom_scroll_displayed(old:f64,residual:f64,start:f64,duration:f64,now:f64) -> scroll::LiveFlight = scroll::LiveFlight::default(), scroll::displayed(old,residual,start,duration,now);
    fn loom_scroll_jump_displacement(ticket:navigation::Ticket,current:f64,limit:f64) -> navigation::Frame = navigation::Frame::default(), navigation::displacement(ticket,current,limit);
}

#[unsafe(no_mangle)]
extern "C" fn loom_scroll_enqueue(page:u64, id:*const u8, count:usize, kind:u8, anchor:*const u8, length:usize, value:f64, animated:bool, duration:f64, queues:bool)->crate::page::ScrollJump{
    guard(crate::page::ScrollJump::default(), || shown_string(id,count,|name|shown_string(anchor,length,|a|{
        let (number, previous) = if matches!(kind, 5 | 6) {
            match crate::page::reveal_location(page, a, u32::MAX) {
                Some(row) => (row.frame.height, None),
                None => (0., (!a.is_empty()).then_some(a)),
            }
        } else { (value, None) };
        crate::page::request_scroll(page,scroll::request(name,kind,a,number,animated,duration)?,previous,queues)
    })).unwrap_or_default())
}

#[unsafe(no_mangle)]
extern "C" fn loom_reveal_location(page:u64, id:*const u8, count:usize, scroll:u32)->crate::page::RevealLocation{
    guard(crate::page::RevealLocation::default(), || shown_string(id,count,|name|crate::page::reveal_location(page,name,scroll)).unwrap_or_default())
}

#[unsafe(no_mangle)]
extern "C" fn loom_reveal_ready(page:u64,id:*const u8,count:usize)->bool{
    guard(false, || shown_string(id,count,|name|crate::page::reveal_ready(page,name)).unwrap_or(false))
}

control_calls! {
    fn loom_reveal_pending(minimal:bool,same:bool,matching:bool,waiting:bool,answer:u8) -> u8 = 0, nav::pending(minimal,same,matching,waiting,answer);
    fn loom_reveal_due(minimal:bool,waiting:bool) -> bool = false, minimal && !waiting;
}

numbers!(scroll::PathFrame);
#[unsafe(no_mangle)]
extern "C" fn loom_path_at(stops:*const f64,length:usize,at:f64)->scroll::PathFrame {
    guard(scroll::PathFrame::default(),||{
        if length>5_242_880 {return scroll::PathFrame::default();}
        lend(stops,length,|s|s.and_then(|s|scroll::path_at(s,at))).unwrap_or_default()
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_path_run(stops:*const f64,length:usize,base:f64,times:*const f64,offsets:*const f64,count:usize,out:*mut scroll::PathFrame)->scroll::PathRun {
    guard(scroll::PathRun::default(), || {
        let mut run=scroll::PathRun::default();
        if length>5_242_880 || count>1_048_576 {return run;}
        let status=change((stops,length),(times,count),(offsets,count),(out,count),|stops,times,offsets,output|{
            let Some(result)=scroll::path_run(stops,base,times,offsets,output) else{return false;};
            run=result;
            true
        });
        if status==DONE {run} else {scroll::PathRun::default()}
    })
}

control_calls! {
    fn loom_wheel_blocked(page:u64,x:f64,y:f64,paging:bool,slide:crate::page::Slide) -> bool = false, crate::page::wheel_blocked(page,x,y,paging,slide).unwrap_or(false);
    fn loom_scroll_frame(page:u64,scroll:u32,slide:crate::page::Slide) -> ControlRect = ControlRect{x:f64::NAN,..Default::default()}, crate::page::scroll_frame(page,scroll,slide).unwrap_or(ControlRect{x:f64::NAN,..Default::default()});
    fn loom_wheel_hit(page:u64,x:f64,y:f64,horizontal:bool,bounce:bool,slide:crate::page::Slide) -> isize = -1, crate::page::wheel_hit(page,x,y,horizontal,bounce,slide).unwrap_or(-1);
}

#[unsafe(no_mangle)]
extern "C" fn loom_scroll_instance(page:u64,id:*const u8,count:usize,named:bool)->isize{
    guard(-1, || shown_string(id,count,|name|crate::page::scroll_instance(page,named.then_some(name))).unwrap_or(-1))
}

#[unsafe(no_mangle)]
extern "C" fn loom_menu_rows(page:u64,rows:*const u8,count:usize,x:f64,y:f64,highlight:bool)->menu::HitRow {
    guard(menu::HitRow::EMPTY, || menu_rows(rows,count,menu::HitRow::EMPTY,|bits|menu::live_rows(page,bits,x,y,highlight)))
}

control_calls! {
    fn loom_scroll_event(phase:u8,vertical:bool,follows:bool,current:bool,offset:f64,previous:f64) -> u8 = 0, scroll::live_event(phase,vertical,follows,current,offset,previous);
}

control_calls! {
    fn loom_horizontal_open() -> LoomBridgeAnswer = REFUSED_ANSWER, scroll::router();
    fn loom_horizontal_lookup(id:u64,phase:u64,momentum:u64) -> bool = false, scroll::lookup(id,phase,momentum).unwrap_or(false);
    fn loom_horizontal_turn(id:u64,event:scroll::TurnInput) -> scroll::TurnStep = scroll::TurnStep::default(), scroll::turn(id,event).unwrap_or_default();
}

control_calls! {
    fn loom_segment_turn(page:u64,x:f64,y:f64,slide:crate::page::Slide,phase:u64,momentum:u64,dx:f64,dy:f64,shift:bool,continuing:bool) -> crate::page::SegmentStep = Default::default(), crate::page::turn_segments(page,x,y,slide,phase,momentum,dx,dy,shift,continuing).unwrap_or_default();
}


control_calls! {
    fn loom_paging_open(id:u64) -> LoomBridgeAnswer = FAILED_ANSWER, scroll::paging_open(id);
    fn loom_paging_handle(id:u64,phase:u64,momentum:u64,dx:f64,dy:f64,time:f64,inverted:bool,answer:u8,frame:scroll::PagingFrame) -> scroll::PagingStep = Default::default(), scroll::paging_handle(id,phase,momentum,dx,dy,time,inverted,answer,frame);
    fn loom_paging_record(id:u64,now:f64,selected:i64,previous:f64,offset:f64) -> i64 = -1, scroll::paging_record(id,now,selected,previous,offset);
    fn loom_paging_release(id:u64,now:f64,frame:scroll::PagingFrame) -> i64 = frame.selected, scroll::paging_release(id,now,frame);
    fn loom_paging_offset(current:f64,delta:f64,selected:i64,count:i64,width:f64) -> scroll::PagingTravel = scroll::PagingTravel::rest(current), scroll::paging_offset(current,delta,selected,count,width);
    fn loom_paging_target(selected:i64,offset:f64,width:f64,speed:f64) -> i64 = selected, loom_runtime::controls::paging::target(selected,offset,width,speed);
}

control_calls! {
    fn loom_wheel_handler(page:u64,x:f64,y:f64,slide:crate::page::Slide) -> u64 = u64::MAX, crate::page::wheel_target(page,x,y,None,slide).unwrap_or(u64::MAX);
    fn loom_pinch_handler(page:u64,x:f64,y:f64,rotate:bool,slide:crate::page::Slide) -> u64 = u64::MAX, crate::page::pinch_handler(page,x,y,rotate,slide).unwrap_or(u64::MAX);
    fn loom_swipe_target(page:u64,x:f64,y:f64,row:bool,slide:crate::page::Slide) -> u64 = u64::MAX, crate::page::swipe_target(page,x,y,row,slide).unwrap_or(u64::MAX);
}

control_calls! {
    fn loom_view_swipe(phase:u64,dx:f64,dy:f64,distance:f64,active:bool,enabled:bool,rtl:bool) -> scroll::ViewSwipe = scroll::ViewSwipe::default(), scroll::view_swipe(phase,dx,dy,distance,active,enabled,rtl);
}

numbers!(find_text::Line);

#[unsafe(no_mangle)]
extern "C" fn loom_selection_lines(input:*const find_text::Line,count:usize,width:f64,join:f64,side:f64,top:f64,bottom:f64,output:*mut ControlRect) -> bool {
    guard(false, || {
        if count>1_048_576 || overlaps(input,count,output,count) {return false;}
        lend(input,count,|input|lend_written(output,count,|out|{
            let (Some(lines),Some(rects))=(input,out) else{return false;};
            find_text::line_rects(lines,rects,width,join,side,top,bottom);
            true
        }))
    })
}

control_calls! {
    fn loom_menu_slider(low:f64,high:f64,value:f64,has_mid:bool,mid:f64) -> menu::SliderBounds = menu::SliderBounds::default(), menu::slider(low,high,value,has_mid,mid);
    fn loom_menu_tile_size(size:f64) -> f64 = 26., if size.is_finite() && size > 0. { size } else { 26. };
    fn loom_menu_element_opens(has_menu:bool,disabled:bool) -> bool = false, has_menu && !disabled;
    fn loom_menu_point(frame:ControlRect,has_local:bool,lx:f64,ly:f64) -> ControlRect = ControlRect::default(), menu::menu_point(frame,has_local,lx,ly);
}

#[unsafe(no_mangle)]
extern "C" fn loom_menu_segment(x:f64,frames:*const ControlRect,count:usize)->isize {
    guard(-1, || if count > 65_536 { -1 } else { lend(frames, count, |f| f.map_or(-1, |f| menu::segment_slot(x, f))) })
}

#[unsafe(no_mangle)]
extern "C" fn loom_menu_typed(text:*const u8,count:usize)->menu::Span {
    guard(menu::Span::default(), || if count > 1_048_576 { menu::Span::default() } else { shown_string(text, count, |s| Some(menu::typed_span(s))).unwrap_or_default() })
}

numbers!(split::LoomSplitInsets split::LoomSplitAct);

control_calls! {
    fn loom_split_new() -> LoomBridgeAnswer = FAILED_ANSWER, split::new();
    fn loom_split_tokens(id:u64,names:*const u8,length:usize,sizes:*const usize,values:*const f64,count:usize) -> () = (),
        lend(names, length, |names| lend(sizes, count, |sizes| lend(values, count, |values| split::set_tokens(id, names, sizes, values))));
    fn loom_split_tell(id:u64,page:u64,host:split::LoomSplitHost,ask:split::LoomSplitAsk,panes:*const split::LoomSplitInsets,count:usize) -> split::LoomSplitPlan = Default::default(),
        lend(panes, count, |panes| split::tell(id, page, host, ask, panes));
    fn loom_split_acts(id:u64,acts:*mut split::LoomSplitAct,count:usize) -> bool = false, lend_written(acts, count, |acts| split::take_acts(id, acts));
    fn loom_split_can_show(id:u64,width:f64,minimum:f64) -> bool = false, split::with(id, |split| split.can_show_trailing(width,minimum));
}

use loom_runtime::controls::editor_menu;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct EditorSelection {
    start: usize,
    end: usize,
    update_typing: bool,
}

control_calls! {
    fn loom_editor_guess_count(count:usize) -> usize = 0, count.min(editor_menu::MAX_GUESSES);
    fn loom_editor_run_end(start:usize,prefix:usize) -> usize = start, editor_menu::mapped_run(start,prefix).end;
}

#[unsafe(no_mangle)]
extern "C" fn loom_editor_decide(name: *const c_char, length: usize, editable: bool, text_length: usize, selected: bool) -> editor_menu::Decision {
    guard(editor_menu::Decision::default(), || shown_string(name.cast(), length, |s| Some(editor_menu::decide(s, editable, text_length, selected))).unwrap_or_default())
}

#[unsafe(no_mangle)]
extern "C" fn loom_editor_valid_lookup(text: *const u8, length: usize) -> bool {
    guard(false, || shown_string(text, length, |s| Some(editor_menu::valid_lookup(s))).unwrap_or(false))
}

#[unsafe(no_mangle)]
extern "C" fn loom_editor_replacement_order(pairs: *const usize, count: usize, scope_start: usize, scope_length: usize, out: *mut u32) -> usize {
    guard(0, || {
        if count > 1 << 24 || overlaps(pairs, count.saturating_mul(2), out, count) { return 0; }
        lend_optional(pairs, count * 2, |pairs| {
            lend_mut(out, count, |out| {
                let (Some(pairs), Some(out)) = (pairs, out) else { return 0 };
                let ranges: Vec<_> = pairs.chunks_exact(2).map(|p| p[0]..p[0].saturating_add(p[1])).collect();
                let mut order = Vec::new();
                editor_menu::replacement_order(&ranges, scope_start..scope_start.saturating_add(scope_length), &mut order);
                for (slot, index) in out.iter_mut().zip(&order) { *slot = *index as u32; }
                order.len().min(out.len())
            })
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn loom_editor_selection(initial_start: usize, initial_length: usize, scope_start: usize, scope_length: usize, edits: *const usize, count: usize) -> EditorSelection {
    guard(EditorSelection::default(), || {
        if count > 1 << 24 { return EditorSelection::default(); }
        lend_optional(edits, count * 3, |edits| {
            let Some(edits) = edits else { return EditorSelection::default() };
            let chosen = editor_menu::adjusted(
                initial_start..initial_start.saturating_add(initial_length),
                scope_start..scope_start.saturating_add(scope_length),
                edits.chunks_exact(3).map(|e| (e[0]..e[0].saturating_add(e[1]), e[2])),
            );
            EditorSelection { start: chosen.range.start, end: chosen.range.end, update_typing: chosen.update_typing }
        })
    })
}

#[cfg(test)]
#[test]
fn warmed_2d_steps_do_not_grow_world_storage() {
    use loom_physics_2d::{
        admission::WorldDef, geometry::Geometry, math::V2, types::{BodyDef, BodyType, ShapeDef}, world::World,
    };
    let mut world = World::new(WorldDef::default());
    let ground = world.create_body(&BodyDef::new(BodyType::Static, V2::ZERO));
    let floor = Geometry::Box {
        half_width: 40., half_height: 0.5, center: V2::new(0., -0.5), angle: 0., radius: 0.,
    };
    assert!(world.add_shape(ground, &floor, &ShapeDef::default()) >= 0);
    for row in 0..10 {
        let count = 10 - row;
        for i in 0..count {
            let x = (i as f32 - (count - 1) as f32 / 2.) * 1.05;
            let id = world.create_body(&BodyDef::new(BodyType::Dynamic, V2::new(x, 0.5 + row as f32)));
            assert!(world.add_shape(id, &Geometry::rectangle(1., 1.), &ShapeDef::default()) >= 0);
        }
    }
    for _ in 0..5 { world.step(1. / 60., 4); }
    let before = world.memory_report();
    for step in 0..60 {
        world.step(1. / 60., 4);
        assert_eq!(world.memory_report(), before, "step {step}");
    }
}
