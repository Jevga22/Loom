use loom_svg::{
    Limits, compile,
    vector::{Node, Paint::Color},
};

fn rect(css: &str, attrs: &str) -> Node {
    let svg = format!(
        "<svg viewBox='0 0 10 10'><style>{css}</style><rect width='4' height='4' {attrs}/></svg>"
    );
    compile(&svg, &Limits::APP)
        .unwrap()
        .vector
        .nodes
        .into_iter()
        .find(|n| !n.group)
        .unwrap()
}

#[test]
fn kelvin_sign_does_not_match_ascii_color_name() {
    assert_eq!(rect("rect{fill:pin\u{212a}}", "").fill, Color(0x0000_00ff));
}

#[test]
fn rgb_rejects_hexadecimal_numeric_components() {
    assert_eq!(
        rect("rect{fill:rgb(0xff 0 0)}", "").fill,
        Color(0x0000_00ff)
    );
}

#[test]
fn length_rejects_whitespace_before_unit() {
    assert_eq!(
        rect("rect{stroke:red;stroke-width:3 px}", "").stroke_width,
        1.0
    );
}

#[test]
fn stroke_linecap_initial_resets_inherited_round() {
    assert_eq!(
        rect(
            "svg{stroke:red;stroke-linecap:round}rect{stroke-linecap:initial}",
            ""
        )
        .cap,
        0
    );
}

#[test]
fn stroke_linejoin_initial_resets_inherited_round() {
    assert_eq!(
        rect(
            "svg{stroke:red;stroke-linejoin:round}rect{stroke-linejoin:initial}",
            ""
        )
        .join,
        0
    );
}

#[test]
fn initial_resets_inherited_paint_properties() {
    let drawing = |attrs: &str| {
        let svg = format!(
            "<svg viewBox='0 0 10 10'><g fill='red' stroke='blue' fill-opacity='.25' stroke-opacity='.5' paint-order='stroke'><rect x='2' y='2' width='6' height='6' {attrs}/></g></svg>"
        );
        compile(&svg, &Limits::APP).unwrap().vector.encoded()
    };
    let inherited = drawing("");
    let mut wrong = Vec::new();
    for (property, default) in [
        ("fill-opacity", "1"),
        ("stroke-opacity", "1"),
        ("paint-order", "normal"),
    ] {
        let expected = drawing(&format!("{property}='{default}'"));
        assert_ne!(inherited, expected, "{property}");
        assert_eq!(drawing(&format!("{property}='inherit'")), inherited);
        for attrs in [
            format!("{property}='initial'"),
            format!("style='{property}:INITIAL'"),
        ] {
            if drawing(&attrs) != expected {
                wrong.push(attrs);
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn gradient_stop_opacity_inherits_only_when_explicitly_requested() {
    let cases = [
        ("", "", "stop-opacity='.25'", "stop-opacity='inherit'", "red", 0xff00_0040),
        ("", "", "stop-opacity='.25'", "stop-opacity='.25'", "red", 0xff00_0040),
        ("", "stop-opacity='.25'", "stop-opacity='inherit'", "stop-opacity='inherit'", "red", 0xff00_0040),
        (".g{stop-opacity:.25}.s{stop-opacity:inherit}", "", "class='g'", "class='s'", "red", 0xff00_0040),
        (".g{stop-opacity:.25}", "", "class='g'", "style='stop-opacity:inherit'", "red", 0xff00_0040),
        ("", "", "stop-opacity='.25'", "stop-opacity='inherit'", "rgba(255,0,0,.5)", 0xff00_0020),
        ("", "", "stop-opacity='.25'", "stop-opacity='.25'", "rgba(255,0,0,.5)", 0xff00_0020),
        ("", "", "stop-opacity='.25'", "", "red", 0xff00_00ff),
        ("", "", "stop-opacity='.25'", "stop-opacity='1'", "red", 0xff00_00ff),
        ("", "stop-opacity='.25'", "", "stop-opacity='inherit'", "red", 0xff00_00ff),
    ];
    let mut wrong = Vec::new();
    for kind in ["linearGradient", "radialGradient"] {
        for (css, defs, gradient, stop, color, expected) in cases {
            let svg = format!(
                "<svg viewBox='0 0 10 10'><style>{css}</style><defs {defs}><{kind} id='g' {gradient}><stop stop-color='{color}' {stop}/><stop offset='1' stop-color='blue'/></{kind}></defs><rect width='10' height='10' fill='url(#g)'/></svg>"
            );
            let out = compile(&svg, &Limits::APP).unwrap();
            assert!(out.warnings.is_empty(), "{svg}: {:?}", out.warnings);
            let colors = &out.vector.gradients[0].colors;
            if colors != &[expected, 0x0000_ffff] {
                wrong.push(format!("{kind} {css} {defs} {gradient} {stop} {color}: {colors:08x?}, expected {expected:08x}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn check_opacity_pairs(cases: Vec<(&str, String, String)>) {
    let mut wrong = Vec::new();
    let nodes = |v: &loom_svg::vector::Content| {
        v.nodes.iter().map(|n| (n.group, n.end, n.opacity, n.clip, n.effect)).collect::<Vec<_>>()
    };
    for (name, source, expected) in cases {
        let a = compile(&source, &Limits::APP).unwrap();
        let b = compile(&expected, &Limits::APP).unwrap();
        assert!(a.warnings.is_empty(), "{name}: {:?}", a.warnings);
        assert!(b.warnings.is_empty(), "{name}: {:?}", b.warnings);
        if a.vector.encoded() != b.vector.encoded() {
            wrong.push(format!("{name}: {:?}, expected {:?}", nodes(&a.vector), nodes(&b.vector)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn whole_element_opacity_inherits_only_when_explicitly_requested() {
    let svg = |body: &str| format!("<svg viewBox='0 0 10 10'>{body}</svg>");
    let cases: Vec<(&str, String, String)> = vec![
        ("attribute", svg("<g opacity='.5'><rect width='4' height='4' opacity='inherit'/><rect x='2' y='2' width='4' height='4'/></g>"), svg("<g opacity='.5'><rect width='4' height='4' opacity='.5'/><rect x='2' y='2' width='4' height='4'/></g>")),
        ("inline", svg("<g style='opacity:50%'><rect width='4' height='4' opacity='.8' style='opacity: InHeRiT'/></g>"), svg("<g opacity='.5'><rect width='4' height='4' opacity='.5'/></g>")),
        ("class", svg("<style>.p{opacity:.5}.c{opacity:inherit}</style><g class='p'><rect width='4' height='4' class='c'/></g>"), svg("<g opacity='.5'><rect width='4' height='4' opacity='.5'/></g>")),
        ("nested_explicit", svg("<g opacity='.5'><g opacity='inherit'><rect width='4' height='4' opacity='inherit'/></g></g>"), svg("<g opacity='.5'><g opacity='.5'><rect width='4' height='4' opacity='.5'/></g></g>")),
        ("nested_omitted", svg("<g opacity='.5'><g><rect width='4' height='4' opacity='inherit'/></g></g>"), svg("<g opacity='.5'><g><rect width='4' height='4' opacity='1'/></g></g>")),
        ("nested_initial", svg("<g opacity='.5'><g opacity='initial'><rect width='4' height='4' opacity='inherit'/></g></g>"), svg("<g opacity='.5'><g opacity='1'><rect width='4' height='4' opacity='1'/></g></g>")),
        ("child_initial", svg("<g opacity='.5'><rect width='4' height='4' opacity='initial'/></g>"), svg("<g opacity='.5'><rect width='4' height='4' opacity='1'/></g>")),
        ("child_omitted", svg("<g opacity='.5'><rect width='4' height='4'/></g>"), svg("<g opacity='.5'><rect width='4' height='4' opacity='1'/></g>")),
        ("root_parent", "<svg viewBox='0 0 10 10' opacity='.5'><rect width='4' height='4' opacity='inherit'/></svg>".into(), "<svg viewBox='0 0 10 10' opacity='.5'><rect width='4' height='4' opacity='.5'/></svg>".into()),
        ("root_inherit", "<svg viewBox='0 0 10 10' opacity='inherit'><rect width='4' height='4'/></svg>".into(), "<svg viewBox='0 0 10 10' opacity='1'><rect width='4' height='4'/></svg>".into()),
        ("use_rect", svg("<defs><rect id='p' width='4' height='4' opacity='inherit'/></defs><use href='#p' opacity='.5'/>"), svg("<defs><rect id='p' width='4' height='4' opacity='.5'/></defs><use href='#p' opacity='.5'/>")),
        ("use_symbol_omitted", svg("<defs><symbol id='p' viewBox='0 0 5 5'><rect width='4' height='4' opacity='inherit'/></symbol></defs><use href='#p' width='5' height='5' opacity='.5'/>"), svg("<defs><symbol id='p' viewBox='0 0 5 5'><rect width='4' height='4' opacity='1'/></symbol></defs><use href='#p' width='5' height='5' opacity='.5'/>")),
        ("use_symbol_explicit", svg("<defs><symbol id='p' viewBox='0 0 5 5' opacity='inherit'><rect width='4' height='4' opacity='inherit'/></symbol></defs><use href='#p' width='5' height='5' opacity='.5'/>"), svg("<defs><symbol id='p' viewBox='0 0 5 5' opacity='.5'><rect width='4' height='4' opacity='.5'/></symbol></defs><use href='#p' width='5' height='5' opacity='.5'/>")),
        ("use_svg_omitted", svg("<defs><svg id='p' viewBox='0 0 5 5'><rect width='4' height='4' opacity='inherit'/></svg></defs><use href='#p' width='5' height='5' opacity='.5'/>"), svg("<defs><svg id='p' viewBox='0 0 5 5'><rect width='4' height='4' opacity='1'/></svg></defs><use href='#p' width='5' height='5' opacity='.5'/>")),
        ("use_svg_explicit", svg("<defs><svg id='p' viewBox='0 0 5 5' style='opacity:inherit'><rect width='4' height='4' style='opacity:inherit'/></svg></defs><use href='#p' width='5' height='5' opacity='.5'/>"), svg("<defs><svg id='p' viewBox='0 0 5 5' opacity='.5'><rect width='4' height='4' opacity='.5'/></svg></defs><use href='#p' width='5' height='5' opacity='.5'/>")),
    ];
    check_opacity_pairs(cases);
}

#[test]
fn opacity_inheritance_survives_filters_masks_and_clips() {
    let svg = |body: &str| format!("<svg viewBox='0 0 20 20'>{body}</svg>");
    let defs = "<defs><filter id='f'><feGaussianBlur stdDeviation='1'/></filter><clipPath id='c'><rect width='12' height='12'/></clipPath><mask id='m'><rect width='20' height='20' fill='white'/></mask></defs>";
    let input = |body: &str| svg(&format!("{defs}{body}"));
    let cases: Vec<(&str, String, String)> = vec![
        ("filtered_group", input("<g opacity='.5' filter='url(#f)'><rect width='4' height='4' opacity='inherit'/></g>"), input("<g opacity='.5' filter='url(#f)'><rect width='4' height='4' opacity='.5'/></g>")),
        ("filtered_group_omitted", input("<g opacity='.5' filter='url(#f)'><rect width='4' height='4'/></g>"), input("<g opacity='.5' filter='url(#f)'><rect width='4' height='4' opacity='1'/></g>")),
        ("filtered_use_rect", input("<defs><rect id='p' width='4' height='4' opacity='inherit'/></defs><use href='#p' opacity='.5' filter='url(#f)'/>"), input("<defs><rect id='p' width='4' height='4' opacity='.5'/></defs><use href='#p' opacity='.5' filter='url(#f)'/>")),
        ("filtered_use_symbol", input("<defs><symbol id='p' viewBox='0 0 5 5' opacity='inherit'><rect width='4' height='4' opacity='inherit'/></symbol></defs><use href='#p' width='5' height='5' opacity='.5' filter='url(#f)'/>"), input("<defs><symbol id='p' viewBox='0 0 5 5' opacity='.5'><rect width='4' height='4' opacity='.5'/></symbol></defs><use href='#p' width='5' height='5' opacity='.5' filter='url(#f)'/>")),
        ("filtered_use_symbol_omitted", input("<defs><symbol id='p' viewBox='0 0 5 5'><rect width='4' height='4' opacity='inherit'/></symbol></defs><use href='#p' width='5' height='5' opacity='.5' filter='url(#f)'/>"), input("<defs><symbol id='p' viewBox='0 0 5 5'><rect width='4' height='4' opacity='1'/></symbol></defs><use href='#p' width='5' height='5' opacity='.5' filter='url(#f)'/>")),
        ("use_symbol_clip", input("<defs><symbol id='p' viewBox='0 0 5 5' clip-path='url(#c)'><rect width='4' height='4' opacity='inherit'/></symbol></defs><use href='#p' width='5' height='5' opacity='.5'/>"), input("<defs><symbol id='p' viewBox='0 0 5 5' clip-path='url(#c)'><rect width='4' height='4' opacity='1'/></symbol></defs><use href='#p' width='5' height='5' opacity='.5'/>")),
        ("use_svg_clip_explicit", input("<defs><svg id='p' viewBox='0 0 5 5' clip-path='url(#c)' opacity='inherit'><rect width='4' height='4' opacity='inherit'/></svg></defs><use href='#p' width='5' height='5' opacity='.5'/>"), input("<defs><svg id='p' viewBox='0 0 5 5' clip-path='url(#c)' opacity='.5'><rect width='4' height='4' opacity='.5'/></svg></defs><use href='#p' width='5' height='5' opacity='.5'/>")),
        ("mask_group", input("<g opacity='.5' mask='url(#m)'><rect width='4' height='4' opacity='inherit'/></g>"), input("<g opacity='.5' mask='url(#m)'><rect width='4' height='4' opacity='.5'/></g>")),
        ("clamped", svg("<g opacity='150%'><rect width='4' height='4' opacity='inherit'/></g>"), svg("<g opacity='1'><rect width='4' height='4' opacity='1'/></g>")),
        ("unset", svg("<g opacity='.5'><rect width='4' height='4' opacity='unset'/></g>"), svg("<g opacity='.5'><rect width='4' height='4' opacity='1'/></g>")),
    ];
    check_opacity_pairs(cases);
}

#[test]
fn gradient_color_interpolation_unset_inherits_the_parent() {
    for limits in [Limits::APP, Limits::UNTRUSTED] {
        for kind in ["linearGradient", "radialGradient"] {
            let read = |root: &str, css: &str, defs: &str, gradient: &str| {
                let svg = format!(
                    "<svg viewBox='0 0 10 10' {root}><style>{css}</style><defs {defs}><{kind} id='g' {gradient}><stop stop-color='black'/><stop offset='1' stop-color='white'/></{kind}></defs><rect width='10' height='10' fill='url(#g)'/></svg>"
                );
                let out = compile(&svg, &limits).unwrap();
                assert!(out.warnings.is_empty(), "{svg}: {:?}", out.warnings);
                out.vector
            };
            let root = "color-interpolation='linearRGB'";
            let linear = read(root, "", "", "");
            let srgb = read("", "", "", "");
            assert!(linear.gradients[0].colors.len() > 2);
            assert_eq!(srgb.gradients[0].colors.len(), 2);
            assert_ne!(linear.encoded(), srgb.encoded());
            for (css, defs, gradient) in [
                ("", "", "color-interpolation='unset'"),
                ("", "color-interpolation='unset'", ""),
                ("", "", "style='color-interpolation: UnSeT'"),
                ("#g { color-interpolation: unset; }", "", ""),
                ("defs { color-interpolation: unset; }", "", ""),
            ] {
                assert_eq!(
                    read(root, css, defs, gradient).encoded(),
                    linear.encoded(),
                    "{kind}: {css} {defs} {gradient}"
                );
            }
        }
    }
}

#[test]
fn gradient_color_interpolation_explicit_values_still_override() {
    let read = |root: &str, attrs: &str| {
        let svg = format!(
            "<svg viewBox='0 0 10 10' {root}><linearGradient id='g' {attrs}><stop stop-color='black'/><stop offset='1' stop-color='white'/></linearGradient><rect width='10' height='10' fill='url(#g)'/></svg>"
        );
        let out = compile(&svg, &Limits::APP).unwrap();
        assert!(out.warnings.is_empty(), "{svg}: {:?}", out.warnings);
        out.vector.encoded()
    };
    let root = "color-interpolation='linearRGB'";
    let srgb = read("", "");
    let linear = read(root, "");
    for attrs in [
        "color-interpolation='initial'",
        "color-interpolation='sRGB'",
        "color-interpolation='auto'",
    ] {
        assert_eq!(read(root, attrs), srgb, "{attrs}");
    }
    assert_eq!(read(root, "color-interpolation='inherit'"), linear);
    assert_eq!(read("", "color-interpolation='linearRGB'"), linear);
    assert_eq!(read("", "color-interpolation='unset'"), srgb);
}

#[test]
fn paint_unset_inherits_or_resets_without_warnings() {
    let compile_rect = |svg: &str| {
        let out = compile(svg, &Limits::APP).unwrap();
        let node = out
            .vector
            .nodes
            .into_iter()
            .find(|n| !n.group)
            .unwrap();
        (node, out.warnings)
    };
    let mut wrong = Vec::new();
    for (name, svg, expected_fill, expected_stroke) in [
        (
            "fill_attr",
            "<svg viewBox='0 0 10 10'><g fill='red'><rect width='4' height='4' fill='unset'/></g></svg>",
            Color(0xff00_00ff),
            loom_svg::vector::Paint::None,
        ),
        (
            "fill_attr_mixed_case_ws",
            "<svg viewBox='0 0 10 10'><g fill='red'><rect width='4' height='4' fill=' UnSeT '/></g></svg>",
            Color(0xff00_00ff),
            loom_svg::vector::Paint::None,
        ),
        (
            "fill_inline_overrides_attr",
            "<svg viewBox='0 0 10 10'><g fill='red'><rect width='4' height='4' fill='blue' style='fill:unset'/></g></svg>",
            Color(0xff00_00ff),
            loom_svg::vector::Paint::None,
        ),
        (
            "fill_inline_overrides_earlier",
            "<svg viewBox='0 0 10 10'><g fill='red'><rect width='4' height='4' style='fill:blue;fill:unset'/></g></svg>",
            Color(0xff00_00ff),
            loom_svg::vector::Paint::None,
        ),
        (
            "fill_inline_respects_important",
            "<svg viewBox='0 0 10 10'><g fill='red'><rect width='4' height='4' style='fill:blue!important;fill:unset'/></g></svg>",
            Color(0x0000_ffff),
            loom_svg::vector::Paint::None,
        ),
        (
            "fill_stylesheet",
            "<svg viewBox='0 0 10 10'><style>rect{fill:blue} .u{fill:unset}</style><g fill='red'><rect width='4' height='4' class='u'/></g></svg>",
            Color(0xff00_00ff),
            loom_svg::vector::Paint::None,
        ),
        (
            "fill_inline_important_overrides_sheet",
            "<svg viewBox='0 0 10 10'><style>rect{fill:blue!important}</style><g fill='red'><rect width='4' height='4' style='fill:unset!important'/></g></svg>",
            Color(0xff00_00ff),
            loom_svg::vector::Paint::None,
        ),
        (
            "fill_root_default",
            "<svg viewBox='0 0 10 10' fill='unset'><rect width='4' height='4'/></svg>",
            Color(0x0000_00ff),
            loom_svg::vector::Paint::None,
        ),
        (
            "stroke_attr",
            "<svg viewBox='0 0 10 10'><g stroke='blue'><rect width='4' height='4' stroke='unset'/></g></svg>",
            Color(0x0000_00ff),
            Color(0x0000_ffff),
        ),
        (
            "stroke_inline_overrides_attr",
            "<svg viewBox='0 0 10 10'><g stroke='blue'><rect width='4' height='4' stroke='red' style='stroke:unset'/></g></svg>",
            Color(0x0000_00ff),
            Color(0x0000_ffff),
        ),
        (
            "stroke_stylesheet",
            "<svg viewBox='0 0 10 10'><style>rect{stroke:red} .u{stroke:unset}</style><g stroke='blue'><rect width='4' height='4' class='u'/></g></svg>",
            Color(0x0000_00ff),
            Color(0x0000_ffff),
        ),
        (
            "stroke_inline_important_overrides_sheet",
            "<svg viewBox='0 0 10 10'><style>rect{stroke:red!important}</style><g stroke='blue'><rect width='4' height='4' style='stroke:unset!important'/></g></svg>",
            Color(0x0000_00ff),
            Color(0x0000_ffff),
        ),
        (
            "stroke_root_default",
            "<svg viewBox='0 0 10 10' stroke='unset'><rect width='4' height='4'/></svg>",
            Color(0x0000_00ff),
            loom_svg::vector::Paint::None,
        ),
        (
            "color_inline_overrides_attr",
            "<svg viewBox='0 0 10 10'><g color='red'><rect width='4' height='4' color='blue' style='color:unset' fill='currentColor'/></g></svg>",
            Color(0xff00_00ff),
            loom_svg::vector::Paint::None,
        ),
        (
            "color_stylesheet",
            "<svg viewBox='0 0 10 10'><style>rect{color:blue} .u{color:unset}</style><g color='red'><rect width='4' height='4' class='u' fill='currentColor'/></g></svg>",
            Color(0xff00_00ff),
            loom_svg::vector::Paint::None,
        ),
        (
            "color_inline_important_overrides_sheet",
            "<svg viewBox='0 0 10 10'><style>rect{color:blue!important}</style><g color='red'><rect width='4' height='4' style='color:unset!important' fill='currentColor'/></g></svg>",
            Color(0xff00_00ff),
            loom_svg::vector::Paint::None,
        ),
    ] {
        let (node, warnings) = compile_rect(svg);
        if node.fill != expected_fill || node.stroke != expected_stroke || !warnings.is_empty() {
            wrong.push(format!(
                "{name}: fill={:?} stroke={:?} warnings={warnings:?}",
                node.fill, node.stroke
            ));
        }
    }
    for (name, svg) in [
        (
            "stop_color_attr",
            "<svg viewBox='0 0 10 10'><defs><linearGradient id='g'><stop stop-color='unset'/><stop offset='1' stop-color='blue'/></linearGradient></defs><rect width='10' height='10' fill='url(#g)'/></svg>",
        ),
        (
            "stop_color_inline_overrides_attr",
            "<svg viewBox='0 0 10 10'><defs><linearGradient id='g'><stop stop-color='red' style='stop-color:unset'/><stop offset='1' stop-color='blue'/></linearGradient></defs><rect width='10' height='10' fill='url(#g)'/></svg>",
        ),
        (
            "stop_color_stylesheet",
            "<svg viewBox='0 0 10 10'><style>.a{stop-color:red} .u{stop-color:unset}</style><defs><linearGradient id='g'><stop class='a u'/><stop offset='1' stop-color='blue'/></linearGradient></defs><rect width='10' height='10' fill='url(#g)'/></svg>",
        ),
        (
            "stop_color_inline_important_overrides_sheet",
            "<svg viewBox='0 0 10 10'><style>.a{stop-color:red!important}</style><defs><linearGradient id='g'><stop class='a' style='stop-color:unset!important'/><stop offset='1' stop-color='blue'/></linearGradient></defs><rect width='10' height='10' fill='url(#g)'/></svg>",
        ),
        (
            "stop_color_parent_unset_with_inherit",
            "<svg viewBox='0 0 10 10'><defs stop-color='red'><linearGradient id='g' stop-color='unset'><stop stop-color='inherit'/><stop offset='1' stop-color='blue'/></linearGradient></defs><rect width='10' height='10' fill='url(#g)'/></svg>",
        ),
    ] {
        let out = compile(svg, &Limits::APP).unwrap();
        let colors = &out.vector.gradients[0].colors;
        if colors != &[0x0000_00ff, 0x0000_ffff] || !out.warnings.is_empty() {
            wrong.push(format!("{name}: colors={colors:08x?} warnings={:?}", out.warnings));
        }
    }
    let bad = compile(
        "<svg viewBox='0 0 10 10'><linearGradient id='g'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient><g fill='#0f0'><rect width='4' height='4' fill='url(#g) unset'/></g></svg>",
        &Limits::APP,
    )
    .unwrap();
    if bad.warnings != ["unknown paint url(#g) unset"] {
        wrong.push(format!("url_fallback_unset: warnings={:?}", bad.warnings));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
