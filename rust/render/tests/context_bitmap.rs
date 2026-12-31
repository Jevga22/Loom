#![forbid(unsafe_code)]

use loom_pixels::{Element, Image};
use loom_render::{
    Frame,
    context::{
        bitmap::{BitmapContext, BitmapOp, Blend, Quality, render_packet},
        codec::{Reader, RectBox, Writer},
    },
    geometry::Affine,
};

fn rect(x: f64, y: f64, w: f64, h: f64) -> RectBox {
    RectBox::finite(x, y, w, h)
}

fn page() -> RectBox {
    rect(0., 0., 8., 4.)
}

fn full(row: &[u8]) -> Vec<u8> {
    row.iter().map(|&v| v * 255).collect()
}

fn alphas(ctx: &BitmapContext, ops: &[BitmapOp], images: &[Image<'_>]) -> Vec<Vec<u8>> {
    let mut copy = BitmapContext::new(8, ctx.query_state().device.ty as usize, true, true).unwrap();
    for op in ops {
        copy.apply(op, images);
    }
    let res = copy.finish().unwrap();
    (0..res.height)
        .map(|y| {
            (0..res.width)
                .map(|x| res.pixels[y * res.bytes_per_row + x * 4 + 3])
                .collect()
        })
        .collect()
}

fn run_alphas(width: usize, height: usize, ops: &[BitmapOp], images: &[Image<'_>]) -> Vec<Vec<u8>> {
    let mut ctx = BitmapContext::new(width, height, true, true).unwrap();
    for op in ops {
        ctx.apply(op, images);
    }
    let res = ctx.finish().unwrap();
    (0..res.height)
        .map(|y| {
            (0..res.width)
                .map(|x| res.pixels[y * res.bytes_per_row + x * 4 + 3])
                .collect()
        })
        .collect()
}

fn run_colors(
    width: usize,
    height: usize,
    ops: &[BitmapOp],
    images: &[Image<'_>],
) -> Vec<Vec<[u8; 4]>> {
    let mut ctx = BitmapContext::new(width, height, true, true).unwrap();
    for op in ops {
        ctx.apply(op, images);
    }
    let res = ctx.finish().unwrap();
    (0..res.height)
        .map(|y| {
            (0..res.width)
                .map(|x| {
                    let i = y * res.bytes_per_row + x * 4;
                    [
                        res.pixels[i],
                        res.pixels[i + 1],
                        res.pixels[i + 2],
                        res.pixels[i + 3],
                    ]
                })
                .collect()
        })
        .collect()
}

fn filled(height: usize, mut ops: Vec<BitmapOp>) -> Vec<Vec<u8>> {
    ops.push(BitmapOp::FillRect(page()));
    run_alphas(8, height, &ops, &[])
}

fn rounded_rect_path(x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64) -> Vec<Element> {
    let rx = rx.clamp(0., w / 2.);
    let ry = ry.clamp(0., h / 2.);
    if rx <= 0. || ry <= 0. {
        return vec![
            Element::Move([x, y]),
            Element::Line([x + w, y]),
            Element::Line([x + w, y + h]),
            Element::Line([x, y + h]),
            Element::Close,
        ];
    }
    let k = 0.5522847498307936;
    let kx = rx * k;
    let ky = ry * k;
    let (r, b) = (x + w, y + h);
    vec![
        Element::Move([x + rx, y]),
        Element::Line([r - rx, y]),
        Element::Curve([r - rx + kx, y], [r, y + ry - ky], [r, y + ry]),
        Element::Line([r, b - ry]),
        Element::Curve([r, b - ry + ky], [r - rx + kx, b], [r - rx, b]),
        Element::Line([x + rx, b]),
        Element::Curve([x + rx - kx, b], [x, b - ry + ky], [x, b - ry]),
        Element::Line([x, y + ry]),
        Element::Curve([x, y + ry - ky], [x + rx - kx, y], [x + rx, y]),
        Element::Close,
    ]
}

const BLUE: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const RED: [u8; 4] = [0, 0, 255, 255];
const NONE: [u8; 4] = [0, 0, 0, 0];

fn make_picture(rows: &[&[[u8; 4]]]) -> (usize, usize, Vec<u8>) {
    let h = rows.len();
    let w = rows[0].len();
    let mut bytes = Vec::with_capacity(w * h * 4);
    for row in rows {
        for px in *row {
            bytes.extend_from_slice(px);
        }
    }
    (w, h, bytes)
}

#[test]
fn the_clip_of_several_rects_is_their_union() {
    let ops = vec![
        BitmapOp::ClipRects(vec![rect(0., 0., 2., 2.), rect(1., 1., 4.5, 2.)]),
        BitmapOp::FillRect(page()),
    ];
    let mut ctx = BitmapContext::new(8, 4, true, false).unwrap();
    ctx.apply(&ops[0], &[]);
    assert_eq!(ctx.query_state().clip_box, rect(0., 0., 5.5, 3.));
    assert_eq!(
        alphas(&ctx, &ops, &[]),
        vec![
            full(&[0, 0, 0, 0, 0, 0, 0, 0]),
            vec![0, 255, 255, 255, 255, 128, 0, 0],
            vec![255, 255, 255, 255, 255, 128, 0, 0],
            full(&[1, 1, 0, 0, 0, 0, 0, 0]),
        ]
    );
}

#[test]
fn rects_that_meet_inside_a_pixel_leave_no_seam() {
    let rects = vec![rect(0., 0., 2.5, 1.), rect(2.5, 0., 2.7, 1.)];
    assert_eq!(
        filled(1, vec![BitmapOp::ClipRects(rects.clone())]),
        vec![vec![255, 255, 255, 255, 255, 51, 0, 0]]
    );
    assert_eq!(
        filled(
            1,
            vec![
                BitmapOp::AddRect(rects[0]),
                BitmapOp::AddRect(rects[1]),
                BitmapOp::ClipPath(true),
            ]
        ),
        vec![vec![255, 255, 255, 255, 255, 51, 0, 0]]
    );
}

#[test]
fn an_even_odd_clip_leaves_out_what_two_rects_share() {
    let r0 = rect(0., 0., 4., 3.);
    let r1 = rect(2., 1., 4.5, 3.);
    assert_eq!(
        filled(
            4,
            vec![
                BitmapOp::AddRect(r0),
                BitmapOp::AddRect(r1),
                BitmapOp::ClipPath(true)
            ]
        ),
        vec![
            vec![0, 0, 255, 255, 255, 255, 128, 0],
            vec![255, 255, 0, 0, 255, 255, 128, 0],
            vec![255, 255, 0, 0, 255, 255, 128, 0],
            full(&[1, 1, 1, 1, 0, 0, 0, 0]),
        ]
    );
    assert_eq!(
        filled(
            4,
            vec![
                BitmapOp::AddRect(r0),
                BitmapOp::AddRect(r1),
                BitmapOp::ClipPath(false)
            ]
        )[1],
        vec![255, 255, 255, 255, 255, 255, 128, 0]
    );
}

#[test]
fn a_clip_without_rects_changes_nothing_and_an_empty_rect_hides_all() {
    let all = vec![full(&[1, 1, 1, 1, 1, 1, 1, 1]); 4];
    let none = vec![full(&[0, 0, 0, 0, 0, 0, 0, 0]); 4];
    assert_eq!(filled(4, vec![BitmapOp::ClipRects(vec![])]), all);
    assert_eq!(filled(4, vec![BitmapOp::ClipPath(true)]), all);
    assert_eq!(filled(4, vec![BitmapOp::ClipRect(RectBox::Null)]), all);
    assert_eq!(filled(4, vec![BitmapOp::ClipRect(rect(1., 0., 0., 2.))]), none);
    assert_eq!(
        filled(
            4,
            vec![
                BitmapOp::AddRect(rect(2., 0., 0., 1.)),
                BitmapOp::ClipPath(true)
            ]
        ),
        none
    );
    let mut apart = BitmapContext::new(8, 4, true, false).unwrap();
    apart.apply(&BitmapOp::ClipRect(rect(1., 0., 2., 2.)), &[]);
    apart.apply(&BitmapOp::ClipRect(rect(5., 0., 2., 2.)), &[]);
    assert!(apart.query_state().clip_box.is_null());
}

#[test]
fn a_round_path_cuts_the_corners_of_the_clip() {
    let round = rounded_rect_path(0., 0., 8., 4., 2., 2.);
    let mut exact = vec![0.0f32; 32];
    let prog = [
        1., 0., 0., 1., 0., 0., 1., 0., 0., 1., 0., 0., 2., 2., 0., 0., 8., 4.,
    ];
    loom_pixels::coverage(&prog, 8, 4, false, &mut exact).unwrap();
    let mut ctx = BitmapContext::new(8, 4, true, true).unwrap();
    ctx.apply(&BitmapOp::AddPath(round), &[]);
    ctx.apply(&BitmapOp::ClipPath(false), &[]);
    assert_eq!(ctx.query_state().clip_box, page());
    ctx.apply(&BitmapOp::FillRect(page()), &[]);
    let res = ctx.finish().unwrap();
    let rows: Vec<Vec<u8>> = (0..4)
        .map(|y| {
            (0..8)
                .map(|x| res.pixels[y * res.bytes_per_row + x * 4 + 3])
                .collect()
        })
        .collect();
    for (alpha, part) in rows.iter().flatten().zip(exact.iter()) {
        assert!((f64::from(*alpha) / 255. - f64::from(*part)).abs() <= 0.04);
    }
    assert!(rows[0][0] < 140);
}

#[test]
fn the_rule_decides_about_a_path_inside_a_path() {
    let mut frame = rounded_rect_path(0., 0., 8., 4., 0., 0.);
    frame.extend(rounded_rect_path(2., 1., 4., 2., 0., 0.));
    assert_eq!(
        filled(
            4,
            vec![BitmapOp::AddPath(frame.clone()), BitmapOp::ClipPath(false)]
        )[1],
        full(&[1, 1, 1, 1, 1, 1, 1, 1])
    );
    assert_eq!(
        filled(4, vec![BitmapOp::AddPath(frame), BitmapOp::ClipPath(true)])[1],
        full(&[1, 1, 0, 0, 0, 0, 1, 1])
    );
}

#[test]
fn a_layer_is_laid_over_the_page_as_one_picture() {
    let mut ops = vec![
        BitmapOp::Save,
        BitmapOp::FillRect(rect(0., 0., 2., 1.)),
        BitmapOp::ClipRect(rect(0., 0., 5.5, 1.)),
        BitmapOp::BeginTransparencyLayer,
        BitmapOp::FillRect(page()),
        BitmapOp::Save,
        BitmapOp::BlendMode(Blend::DestinationIn),
        BitmapOp::FillColor([0., 0., 0., 0.5]),
        BitmapOp::FillRect(page()),
        BitmapOp::EndTransparencyLayer,
        BitmapOp::FillRect(rect(4., 0., 1., 1.)),
    ];
    assert_eq!(
        run_alphas(8, 1, &ops, &[]),
        vec![vec![255, 255, 128, 128, 255, 64, 0, 0]]
    );
    ops.push(BitmapOp::Restore);
    ops.push(BitmapOp::FillRect(rect(7., 0., 1., 1.)));
    assert_eq!(
        run_alphas(8, 1, &ops, &[]),
        vec![vec![255, 255, 128, 128, 255, 64, 0, 255]]
    );
    ops.push(BitmapOp::EndTransparencyLayer);
    assert_eq!(
        run_alphas(8, 1, &ops, &[]),
        vec![vec![255, 255, 128, 128, 255, 64, 0, 255]]
    );
}

#[test]
fn the_transform_of_the_context_is_the_one_its_user_made() {
    let mut ctx = BitmapContext::new(8, 4, true, false).unwrap();
    assert_eq!(ctx.query_state().ctm, Affine::IDENTITY);
    ctx.apply(&BitmapOp::Translate(0., 4.), &[]);
    ctx.apply(&BitmapOp::Scale(2., -2.), &[]);
    assert_eq!(
        ctx.query_state().ctm,
        Affine {
            a: 2.,
            b: 0.,
            c: 0.,
            d: -2.,
            tx: 0.,
            ty: 4.,
        }
    );
}

#[test]
fn fills_and_clips_drop_the_path_that_was_begun() {
    let rest = full(&[1, 1, 1, 1, 1, 1, 1, 1]);
    for drop in [
        BitmapOp::FillRect(rect(7., 0., 1., 1.)),
        BitmapOp::ClipRect(rect(0., 0., 8., 1.)),
    ] {
        assert_eq!(
            filled(
                1,
                vec![
                    BitmapOp::AddRect(rect(1., 0., 2., 1.)),
                    drop,
                    BitmapOp::ClipPath(false),
                ]
            ),
            vec![rest.clone()]
        );
    }
}

#[test]
fn a_path_keeps_the_place_where_it_was_begun() {
    let ops = vec![
        BitmapOp::AddRect(rect(1., 0., 2., 1.)),
        BitmapOp::Save,
        BitmapOp::Translate(3., 0.),
        BitmapOp::Restore,
        BitmapOp::Translate(3., 0.),
        BitmapOp::ClipPath(false),
        BitmapOp::FillRect(rect(-3., 0., 8., 1.)),
    ];
    let mut ctx = BitmapContext::new(8, 1, true, true).unwrap();
    for op in &ops[..6] {
        ctx.apply(op, &[]);
    }
    assert_eq!(ctx.query_state().clip_box, rect(-2., 0., 2., 1.));
    ctx.apply(&ops[6], &[]);
    assert_eq!(run_alphas(8, 1, &ops, &[]), vec![full(&[0, 1, 1, 0, 0, 0, 0, 0])]);
}

#[test]
fn a_restored_state_brings_back_the_clip_the_color_and_the_scale() {
    let mut ops = vec![
        BitmapOp::Save,
        BitmapOp::Scale(2., 2.),
        BitmapOp::Concat(Affine {
            tx: 1.,
            ..Affine::IDENTITY
        }),
        BitmapOp::FillColor([0., 0., 1., 0.5]),
        BitmapOp::ClipRect(rect(0., 0., 1., 1.)),
        BitmapOp::FillRect(page()),
    ];
    assert_eq!(
        run_alphas(8, 4, &ops, &[]),
        vec![
            full(&[0, 0, 0, 0, 0, 0, 0, 0]),
            full(&[0, 0, 0, 0, 0, 0, 0, 0]),
            vec![0, 0, 128, 128, 0, 0, 0, 0],
            vec![0, 0, 128, 128, 0, 0, 0, 0],
        ]
    );
    ops.push(BitmapOp::Restore);
    let mut ctx = BitmapContext::new(8, 4, true, false).unwrap();
    for op in &ops {
        ctx.apply(op, &[]);
    }
    assert_eq!(ctx.query_state().clip_box, page());
    ops.push(BitmapOp::FillRect(page()));
    assert_eq!(
        run_alphas(8, 4, &ops, &[]),
        vec![full(&[1, 1, 1, 1, 1, 1, 1, 1]); 4]
    );
}

#[test]
fn without_antialiasing_every_touched_pixel_is_whole() {
    for (from, to, row) in [
        (1.25, 3.25, full(&[0, 1, 1, 1, 0, 0, 0, 0])),
        (1.75, 3.75, full(&[0, 1, 1, 1, 0, 0, 0, 0])),
        (1.4, 1.6, full(&[0, 1, 0, 0, 0, 0, 0, 0])),
    ] {
        let r = rect(from, 0., to - from, 1.);
        assert_eq!(
            run_alphas(8, 1, &[BitmapOp::ShouldAntialias(false), BitmapOp::FillRect(r)], &[]),
            vec![row.clone()]
        );
        assert_eq!(
            filled(
                1,
                vec![
                    BitmapOp::ShouldAntialias(false),
                    BitmapOp::ClipRect(r),
                    BitmapOp::ShouldAntialias(true),
                ]
            ),
            vec![row.clone()]
        );
        assert_eq!(
            filled(
                1,
                vec![
                    BitmapOp::ShouldAntialias(false),
                    BitmapOp::ClipRects(vec![r]),
                    BitmapOp::ShouldAntialias(true),
                ]
            ),
            vec![row]
        );
    }
}

#[test]
fn the_context_can_refuse_antialiasing_whatever_the_state_asks() {
    let r = rect(1.25, 0., 2., 1.);
    let mut ops = vec![
        BitmapOp::AllowsAntialiasing(false),
        BitmapOp::Save,
        BitmapOp::FillRect(r),
    ];
    assert_eq!(
        run_alphas(8, 1, &ops, &[]),
        vec![full(&[0, 1, 1, 1, 0, 0, 0, 0])]
    );
    ops.extend([
        BitmapOp::AllowsAntialiasing(true),
        BitmapOp::Restore,
        BitmapOp::FillRect(rect(5.5, 0., 1., 1.)),
    ]);
    assert_eq!(
        run_alphas(8, 1, &ops, &[]),
        vec![vec![0, 255, 255, 255, 0, 128, 128, 0]]
    );
}

#[test]
fn an_image_keeps_what_was_drawn_before_it() {
    let ops = vec![
        BitmapOp::FillColor([0., 0.4, 1., 1.]),
        BitmapOp::FillRect(rect(0., 0., 1., 1.)),
    ];
    let first = run_colors(8, 1, &ops, &[]);
    let mut more = ops;
    more.push(BitmapOp::FillRect(rect(1., 0., 1., 1.)));
    let _second = run_colors(8, 1, &more, &[]);
    assert_eq!(first[0][0], [0, 102, 255, 255]);
    assert_eq!(first[0][1], NONE);
    assert!(BitmapContext::new(0, 4, true, true).is_none());
}

#[test]
fn clear_empties_only_its_rect_in_the_moved_and_scaled_space() {
    let ops = vec![
        BitmapOp::FillRect(page()),
        BitmapOp::Save,
        BitmapOp::Translate(2., 1.),
        BitmapOp::Scale(2., 1.),
        BitmapOp::ClearRect(rect(0., 0., 1.25, 1.)),
        BitmapOp::Restore,
    ];
    let all = full(&[1, 1, 1, 1, 1, 1, 1, 1]);
    assert_eq!(
        run_alphas(8, 4, &ops, &[]),
        vec![
            all.clone(),
            all.clone(),
            vec![255, 255, 0, 0, 128, 255, 255, 255],
            all,
        ]
    );
}

#[test]
fn clear_stays_inside_the_clip() {
    let row = filled(
        1,
        vec![
            BitmapOp::FillRect(page()),
            BitmapOp::ClipRects(vec![rect(1., 0., 2., 1.), rect(4., 0., 1.5, 1.)]),
            BitmapOp::ClearRect(page()),
            BitmapOp::ClipRect(rect(0., 0., 0., 0.)),
        ],
    );
    assert_eq!(row, vec![vec![255, 0, 0, 255, 0, 128, 255, 255]]);
}

#[test]
fn clear_looks_at_neither_the_color_nor_the_blend_mode() {
    let ops = vec![
        BitmapOp::FillRect(page()),
        BitmapOp::FillColor([0., 0., 1., 0.5]),
        BitmapOp::BlendMode(Blend::DestinationIn),
        BitmapOp::ClearRect(rect(0., 0., 3., 1.)),
    ];
    assert_eq!(
        run_alphas(8, 1, &ops, &[]),
        vec![full(&[0, 0, 0, 1, 1, 1, 1, 1])]
    );
}

#[test]
fn a_picture_stands_upright_and_turns_over_in_a_flipped_space() {
    let (w, h, bytes) = make_picture(&[&[BLUE, GREEN], &[RED, NONE]]);
    let img = Image::new(&bytes, w, h, w * 4).unwrap();
    let upright = run_colors(8, 2, &[BitmapOp::DrawImage(0, rect(1., 0., 2., 2.))], &[img]);
    assert_eq!(
        upright.iter().map(|r| r[..4].to_vec()).collect::<Vec<_>>(),
        vec![vec![NONE, BLUE, GREEN, NONE], vec![NONE, RED, NONE, NONE]]
    );
    let flipped = run_colors(
        8,
        2,
        &[
            BitmapOp::Translate(0., 2.),
            BitmapOp::Scale(1., -1.),
            BitmapOp::DrawImage(0, rect(1., 0., 2., 2.)),
        ],
        &[img],
    );
    assert_eq!(
        flipped.iter().map(|r| r[..4].to_vec()).collect::<Vec<_>>(),
        vec![vec![NONE, RED, NONE, NONE], vec![NONE, BLUE, GREEN, NONE]]
    );
}

#[test]
fn a_picture_keeps_what_lies_under_it_and_stays_inside_the_clip() {
    let half = [0, 0, 128, 128];
    let (w, h, bytes) = make_picture(&[&[half, half, half, half]]);
    let img = Image::new(&bytes, w, h, w * 4).unwrap();
    let ops = vec![
        BitmapOp::FillColor([1., 0., 0., 1.]),
        BitmapOp::FillRect(rect(0., 0., 2., 1.)),
        BitmapOp::ClipRect(rect(1., 0., 2., 1.)),
        BitmapOp::DrawImage(0, rect(0., 0., 4., 1.)),
    ];
    let row = run_colors(8, 1, &ops, &[img]);
    assert_eq!(&row[0][..4], &[BLUE, [127, 0, 128, 255], half, NONE]);
}

#[test]
fn a_crop_shows_the_part_of_the_picture_that_lies_in_the_context() {
    let (w, h, bytes) = make_picture(&[
        &[BLUE, BLUE, BLUE],
        &[BLUE, GREEN, RED],
        &[BLUE, BLUE, BLUE],
    ]);
    let img = Image::new(&bytes, w, h, w * 4).unwrap();
    let ops = vec![
        BitmapOp::ClearRect(rect(0., 0., 2., 1.)),
        BitmapOp::Quality(Quality::High),
        BitmapOp::BlendMode(Blend::Normal),
        BitmapOp::DrawImage(0, rect(-1., -1., 3., 3.)),
    ];
    let colors = run_colors(2, 1, &ops, &[img]);
    assert_eq!(colors[0], vec![GREEN, RED]);
}

#[test]
fn the_quality_and_the_blend_mode_belong_to_the_saved_state() {
    let (w, h, bytes) = make_picture(&[&[BLUE, RED]]);
    let img = Image::new(&bytes, w, h, w * 4).unwrap();
    let wide = rect(0., 0., 8., 1.);
    let mut ctx = BitmapContext::new(8, 1, true, false).unwrap();
    assert_eq!(ctx.query_state().quality, Quality::Automatic);
    let mut ops = vec![
        BitmapOp::Save,
        BitmapOp::Quality(Quality::None),
        BitmapOp::BlendMode(Blend::Copy),
        BitmapOp::DrawImage(0, wide),
    ];
    assert_eq!(
        run_colors(8, 1, &ops, &[img])[0],
        vec![BLUE, BLUE, BLUE, BLUE, RED, RED, RED, RED]
    );
    ops.extend([
        BitmapOp::FillColor([0., 0., 0., 0.]),
        BitmapOp::FillRect(rect(0., 0., 1., 1.)),
    ]);
    assert_eq!(run_colors(8, 1, &ops, &[img])[0][0], NONE);
    ops.push(BitmapOp::Restore);
    for op in &ops {
        ctx.apply(op, &[img]);
    }
    assert_eq!(ctx.query_state().quality, Quality::Automatic);
    ops.extend([
        BitmapOp::FillColor([0., 0., 0., 0.]),
        BitmapOp::FillRect(wide),
    ]);
    assert_eq!(run_colors(8, 1, &ops, &[img])[0][1], BLUE);
    ops.push(BitmapOp::DrawImage(0, wide));
    assert_ne!(run_colors(8, 1, &ops, &[img])[0][3], BLUE);
}

#[test]
fn a_rounded_clip_cuts_the_corners_and_holds_inside_another_clip() {
    let cut = filled(4, vec![BitmapOp::ClipRoundedRect(rect(1., 0., 4., 4.), 2.)]);
    let mut rev = cut.clone();
    rev.reverse();
    assert_eq!(cut, rev);
    assert_eq!(
        vec![cut[1][0], cut[1][2], cut[1][3], cut[1][5]],
        full(&[0, 1, 1, 0])
    );
    assert_eq!(cut[0][1], cut[0][4]);
    assert!(cut[0][1] >= 1 && cut[0][1] < cut[1][1]);
    assert_eq!(
        filled(
            4,
            vec![BitmapOp::ClipRoundedRect(rect(1., 0., 4., 4.), 200.)]
        ),
        cut
    );
    assert_eq!(
        filled(4, vec![BitmapOp::ClipRoundedRect(rect(1., 0., 4., 4.), 0.)])[0],
        full(&[0, 1, 1, 1, 1, 0, 0, 0])
    );
    let inner = filled(
        4,
        vec![
            BitmapOp::ClipRoundedRect(rect(1., 0., 4., 4.), 2.),
            BitmapOp::ClipRect(rect(0., 0., 2., 4.)),
        ],
    );
    let expected: Vec<Vec<u8>> = cut
        .iter()
        .map(|row| {
            let mut r = row[..2].to_vec();
            r.extend(full(&[0, 0, 0, 0, 0, 0]));
            r
        })
        .collect();
    assert_eq!(inner, expected);
}

#[test]
fn a_mask_inside_a_transparency_layer_leaves_what_lies_under_it() {
    let half = [0, 0, 0, 128];
    let (w, h, bytes) = make_picture(&[&[half, NONE, half, half]]);
    let mask = Image::new(&bytes, w, h, w * 4).unwrap();
    let mut ops = vec![
        BitmapOp::FillColor([1., 0., 0., 1.]),
        BitmapOp::FillRect(rect(0., 0., 2., 1.)),
        BitmapOp::BeginTransparencyLayer,
        BitmapOp::FillColor([0., 0., 1., 1.]),
        BitmapOp::FillRect(rect(0., 0., 4., 1.)),
        BitmapOp::BlendMode(Blend::DestinationIn),
        BitmapOp::Translate(1., 0.),
        BitmapOp::DrawImage(0, rect(-1., 0., 4., 1.)),
        BitmapOp::EndTransparencyLayer,
    ];
    let row = run_colors(8, 1, &ops, &[mask]);
    assert_eq!(
        &row[0][..5],
        &[[127, 0, 128, 255], BLUE, [0, 0, 128, 128], [0, 0, 128, 128], NONE]
    );
    ops.push(BitmapOp::FillRect(rect(7., 0., 1., 1.)));
    assert_eq!(run_colors(8, 1, &ops, &[mask])[0][7], BLUE);
}

#[test]
fn a_clip_cuts_a_transparency_layer_once() {
    let row = filled(
        1,
        vec![
            BitmapOp::ClipRect(rect(0., 0., 2.5, 1.)),
            BitmapOp::BeginTransparencyLayer,
            BitmapOp::FillRect(page()),
            BitmapOp::EndTransparencyLayer,
            BitmapOp::ClipRect(rect(0., 0., 0., 0.)),
        ],
    );
    assert_eq!(row, vec![vec![255, 255, 128, 0, 0, 0, 0, 0]]);
    let mut scaled = BitmapContext::new(8, 4, true, false).unwrap();
    scaled.apply(&BitmapOp::Scale(2., -2.), &[]);
    assert_eq!(scaled.query_state().ctm.a.abs(), 2.);
}

#[test]
fn bitmap_context_packet_roundtrip_parity_at_1x_and_2x_clips_and_pictures() {
    let (iw, ih, ibytes) = make_picture(&[&[BLUE, GREEN], &[RED, [255, 255, 0, 255]]]);
    for scale in [1usize, 2usize] {
        let w = 8 * scale;
        let h = 4 * scale;
        let mut writer = Writer::new();
        writer.u32(w as u32);
        writer.u32(h as u32);
        writer.bool(true);
        writer.u32(1);
        writer.u32(iw as u32);
        writer.u32(ih as u32);
        writer.u32((iw * 4) as u32);
        writer.bytes_slice(&ibytes);
        writer.u32(5);
        writer.u8(3);
        writer.f64(scale as f64);
        writer.f64(scale as f64);
        writer.u8(13);
        writer.rect_box(rect(1., 0., 6., 4.));
        writer.f64(1.5);
        writer.u8(5);
        writer.f64(0.);
        writer.f64(0.);
        writer.f64(1.);
        writer.f64(1.);
        writer.u8(18);
        writer.rect_box(rect(0., 0., 8., 4.));
        writer.u8(20);
        writer.u32(0);
        writer.rect_box(rect(2., 1., 2., 2.));
        let packet = writer.into_bytes();
        let mut r = Reader::new(&packet);
        let reply = render_packet(&mut r).unwrap();
        let mut out = Reader::new(&reply);
        assert_eq!(out.bool(), Some(true));
        assert_eq!(out.u32(), Some(w as u32));
        assert_eq!(out.u32(), Some(h as u32));
        let stride = out.u32().unwrap() as usize;
        let pixels = out.bytes_vec().unwrap();
        assert_eq!(stride, w * 4);
        assert_eq!(pixels.len(), w * h * 4);
        let px = |x: usize, y: usize| -> [u8; 4] {
            let i = y * stride + x * 4;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        assert_eq!(px(0, 0), NONE);
        assert_eq!(px(5 * scale, 2 * scale), RED);
        let pic_y = (h - 2 * scale - 1) - (scale - 1);
        assert_eq!(px(2 * scale, pic_y), BLUE);
        let _ = Frame {
            x: 0.,
            y: 0.,
            width: 0.,
            height: 0.,
        };
    }
    let mut q = Writer::new();
    q.u32(16);
    q.u32(8);
    q.u32(3);
    q.u8(3);
    q.f64(2.);
    q.f64(2.);
    q.u8(12);
    q.rect_box(rect(1., 1., 4., 2.));
    q.u8(9);
    q.u8(Quality::High as u8);
    let qbytes = q.into_bytes();
    let mut qr = Reader::new(&qbytes);
    let qreply = loom_render::context::bitmap::query_packet(&mut qr).unwrap();
    let mut qout = Reader::new(&qreply);
    assert_eq!(
        qout.affine(),
        Some(Affine {
            a: 2.,
            b: 0.,
            c: 0.,
            d: 2.,
            tx: 0.,
            ty: 0.,
        })
    );
    assert!(qout.affine().is_some());
    assert_eq!(qout.rect_box(), Some(rect(1., 1., 4., 2.)));
    assert_eq!(qout.u8(), Some(Quality::High as u8));
}
