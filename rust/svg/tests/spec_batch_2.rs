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
fn an_unsupported_extension_excludes_shapes_and_clips_outside_switch() {
    let svg = "<svg viewBox='0 0 10 10'>
        <clipPath id='half'>
            <rect width='5' height='10'/>
            <rect width='10' height='10' requiredExtensions='urn:custom:ink'/>
        </clipPath>
        <rect width='10' height='10' fill='blue' clip-path='url(#half)'/>
        <g requiredExtensions='urn:custom:ink'><rect width='10' height='10' fill='red'/></g>
    </svg>";
    let picture = compile(svg, &Limits::APP).unwrap().vector;
    let fills: Vec<_> = picture.nodes.iter().filter(|n| !n.group).map(|n| n.fill).collect();
    assert_eq!((fills, picture.clip_nodes.len()), (vec![Color(0x0000_ffff)], 1));
}

#[test]
fn fill_initial_resets_inherited_color() {
    assert_eq!(
        rect("svg{fill:red}rect{fill:initial}", "").fill,
        Color(0x0000_00ff)
    );
}

#[test]
fn stroke_initial_resets_inherited_color() {
    let svg = "<svg viewBox='0 0 10 10'><style>svg{stroke:red}rect{stroke:initial}</style><rect width='4' height='4'/></svg>";
    let compiled = compile(svg, &Limits::APP).unwrap();
    let node = compiled.vector.nodes.into_iter().find(|n| !n.group).unwrap();
    assert_eq!(node.stroke, loom_svg::vector::Paint::None);
    assert!(
        compiled.warnings.is_empty(),
        "unexpected warnings: {:?}",
        compiled.warnings
    );
}

#[test]
fn zero_width_space_is_part_of_property_name() {
    assert_eq!(
        rect("rect{fill\u{200b}:red}", "").fill,
        Color(0x0000_00ff)
    );
}

#[test]
fn attribute_selector_rejects_unescaped_colon() {
    assert_eq!(
        rect("[xml:lang]{fill:red}", "xml:lang='en'").fill,
        Color(0x0000_00ff)
    );
}

#[test]
fn only_screen_matches_screen() {
    assert_eq!(
        rect("@media only screen{rect{fill:red}}", "").fill,
        Color(0xff00_00ff)
    );
}

#[test]
fn initial_resets_inherited_stroke_geometry() {
    let read = |css: &str, parent: &str, attrs: &str| {
        let svg = format!(
            "<svg viewBox='0 0 10 10'><style>{css}</style><g fill='none' stroke='blue' {parent}><path d='M1 1L4 8L9 2' {attrs}/></g></svg>"
        );
        let out = compile(&svg, &Limits::APP).unwrap();
        assert!(out.warnings.is_empty(), "{svg}: {:?}", out.warnings);
        out.vector
    };
    let parent = "stroke-width='6' stroke-miterlimit='9' stroke-dasharray='3 2' stroke-dashoffset='1.5'";
    let explicit = "stroke-width='1' stroke-miterlimit='4' stroke-dasharray='none' stroke-dashoffset='0'";
    let initial = "stroke-width='initial' stroke-miterlimit='initial' stroke-dasharray='initial' stroke-dashoffset='initial'";
    let defaults = read("", parent, explicit);
    let node = defaults.nodes.iter().find(|n| !n.group).unwrap();
    assert_eq!((node.stroke_width, node.miter, node.dash_count, node.dash_offset), (1.0, 4.0, 0, 0.0));
    let mut wrong = Vec::new();
    for (css, ancestor, actual, equivalent) in [
        ("", parent, "stroke-width='initial'", "stroke-width='1'"),
        ("", parent, "stroke-miterlimit='initial'", "stroke-miterlimit='4'"),
        ("", parent, "stroke-dasharray='initial'", "stroke-dasharray='none'"),
        ("", parent, "stroke-dashoffset='initial'", "stroke-dashoffset='0'"),
        ("", parent, initial, explicit),
        (".reset{stroke-width:initial;stroke-miterlimit:initial;stroke-dasharray:initial;stroke-dashoffset:initial}", parent, "class='reset'", explicit),
        ("", parent, "style='stroke-width:INITIAL;stroke-miterlimit:initial;stroke-dasharray:initial;stroke-dashoffset:initial'", explicit),
        ("", parent, "pathLength='10' stroke-dashoffset='initial'", "pathLength='10' stroke-dashoffset='0'"),
        ("", "stroke-width='0'", "stroke-width='initial'", "stroke-width='1'"),
        ("", parent, "stroke-width='inherit' stroke-miterlimit='inherit' stroke-dasharray='inherit' stroke-dashoffset='inherit'", ""),
        ("", "", initial, ""),
    ] {
        if read(css, ancestor, actual).encoded() != read(css, ancestor, equivalent).encoded() {
            wrong.push(format!("{css} {ancestor} {actual}: differs from {equivalent}"));
        }
    }
    let inherited = read("", parent, "");
    let node = inherited.nodes.iter().find(|n| !n.group).unwrap();
    assert_eq!((node.stroke_width, node.miter, node.dash_count, node.dash_offset), (6.0, 9.0, 2, 1.5));
    assert_eq!(inherited.dashes, [3.0, 2.0]);
    let numeric = read("", parent, "stroke-width='2' stroke-miterlimit='2' stroke-dasharray='1 2' stroke-dashoffset='-.5'");
    let node = numeric.nodes.iter().find(|n| !n.group).unwrap();
    assert_eq!((node.stroke_width, node.miter, node.dash_count, node.dash_offset), (2.0, 2.0, 2, -0.5));
    assert_eq!(numeric.dashes, [1.0, 2.0]);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn overflow_initial_unset_and_invalid_follow_css_defaults() {
    let compile_svg = |svg: String| compile(&svg, &Limits::APP).unwrap();
    let has_clip = |svg: String| {
        let out = compile_svg(svg);
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
        out.vector.nodes.iter().any(|n| n.clip >= 0)
    };

    for (attrs, expected_clipped) in [
        ("overflow='visible'", false),
        ("overflow='auto'", false),
        ("overflow='initial'", false),
        ("overflow='unset'", false),
        ("style='overflow: INITIAL'", false),
        ("style='overflow: UnSeT'", false),
        ("overflow='hidden'", true),
        ("overflow='scroll'", true),
        ("overflow='clip'", true),
        ("overflow='bogus'", true),
    ] {
        let nested = format!(
            "<svg viewBox='0 0 100 100'><g overflow='hidden'><svg width='9' height='9' {attrs}><circle r='20'/></svg></g></svg>"
        );
        assert_eq!(has_clip(nested), expected_clipped, "nested svg {attrs}");

        let symbol = format!(
            "<svg viewBox='0 0 20 20'><g overflow='hidden'><defs><symbol id='s' viewBox='0 0 10 10' {attrs}><circle r='10'/></symbol></defs><use href='#s' width='20' height='20'/></g></svg>"
        );
        assert_eq!(has_clip(symbol), expected_clipped, "symbol {attrs}");

        let marker = format!(
            "<svg viewBox='0 0 100 100'><g overflow='hidden'><defs><marker id='m' {attrs}><circle r='9'/></marker></defs><path d='M5 5h9' marker-start='url(#m)'/></g></svg>"
        );
        assert_eq!(has_clip(marker), expected_clipped, "marker {attrs}");
    }

    for (css, expected_clipped) in [
        ("#inner{overflow:initial}", false),
        ("#inner{overflow:unset}", false),
        ("#inner{overflow:clip}", true),
    ] {
        let svg = format!(
            "<svg viewBox='0 0 100 100'><style>{css}</style><svg id='inner' width='9' height='9'><circle r='20'/></svg></svg>"
        );
        assert_eq!(has_clip(svg), expected_clipped, "css {css}");
    }

    for (parent_attr, expected_clipped) in [
        ("overflow='initial'", false),
        ("overflow='unset'", false),
        ("overflow='bogus'", false),
        ("overflow='hidden'", true),
        ("overflow='clip'", true),
    ] {
        let svg = format!(
            "<svg viewBox='0 0 100 100'><g {parent_attr}><marker id='m' overflow='inherit'><circle r='9'/></marker></g><path d='M5 5h9' marker-start='url(#m)'/></svg>"
        );
        assert_eq!(has_clip(svg), expected_clipped, "inherited group {parent_attr}");

        let root_svg = format!(
            "<svg viewBox='0 0 100 100' {parent_attr}><marker id='m' overflow='inherit'><circle r='9'/></marker><path d='M5 5h9' marker-start='url(#m)'/></svg>"
        );
        assert_eq!(has_clip(root_svg), expected_clipped, "inherited root {parent_attr}");
    }

    let pattern_warning = |overflow: &str| {
        let svg = format!(
            "<svg viewBox='0 0 100 100'><pattern id='p' patternUnits='userSpaceOnUse' width='10' height='10' overflow='{overflow}'><rect width='30' height='5' fill='red'/></pattern><rect width='20' height='10' fill='url(#p)'/></svg>"
        );
        compile_svg(svg).warnings
    };
    let visible_warnings = pattern_warning("visible");
    assert_eq!(
        visible_warnings,
        vec!["what a pattern draws outside its tile is left out"]
    );
    assert_eq!(pattern_warning("initial"), visible_warnings);
    assert_eq!(pattern_warning("unset"), visible_warnings);
    assert!(pattern_warning("hidden").is_empty());
    assert!(pattern_warning("clip").is_empty());
}

#[test]
fn pattern_template_skips_descriptive_children() {
    let source = |middle: &str, derived: &str| {
        format!(
            "<svg viewBox='0 0 8 8'><defs><pattern id='base' patternUnits='userSpaceOnUse' width='4' height='4'><rect width='2' height='2' fill='red'/></pattern><pattern id='middle' href='#base'>{middle}</pattern><pattern id='derived' href='#middle'>{derived}</pattern></defs><rect width='8' height='8' fill='url(#derived)'/></svg>"
        )
    };
    for limits in [Limits::APP, Limits::UNTRUSTED] {
        let read = |middle: &str, derived: &str| {
            let svg = source(middle, derived);
            let out = compile(&svg, &limits).unwrap();
            assert!(out.warnings.is_empty(), "{svg}: {:?}", out.warnings);
            out.vector
        };
        let expected = read("", "");
        assert_eq!(
            expected.nodes.iter().filter(|n| !n.group).count(),
            4
        );
        let mut wrong = Vec::new();
        for (middle, derived) in [
            ("", "<title>Tile</title>"),
            ("", "<desc>Tile</desc>"),
            ("", "<metadata>Tile</metadata>"),
            ("", "<title>Tile</title><desc>Tile</desc><metadata>Tile</metadata>"),
            ("<title>Middle</title>", ""),
            ("<desc>Middle</desc>", "<title>Derived</title>"),
            ("<metadata>Middle</metadata>", "<desc>Derived</desc>"),
            ("<title>Middle</title><metadata>Middle</metadata>", "<title>Derived</title><desc>Derived</desc>"),
        ] {
            if read(middle, derived).encoded() != expected.encoded() {
                wrong.push(format!("middle={middle}, derived={derived}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}

#[test]
fn pattern_template_real_children_still_override() {
    let source = |middle: &str, derived: &str| {
        format!(
            "<svg viewBox='0 0 8 8'><defs><pattern id='base' patternUnits='userSpaceOnUse' width='4' height='4'><rect width='2' height='2' fill='red'/></pattern><pattern id='middle' href='#base'>{middle}</pattern><pattern id='derived' href='#middle'>{derived}</pattern></defs><rect width='8' height='8' fill='url(#derived)'/></svg>"
        )
    };
    for limits in [Limits::APP, Limits::UNTRUSTED] {
        let read = |middle: &str, derived: &str| {
            let svg = source(middle, derived);
            let out = compile(&svg, &limits).unwrap();
            assert!(out.warnings.is_empty(), "{svg}: {:?}", out.warnings);
            out.vector
        };
        let blue = "<rect width='3' height='1' fill='blue'/>";
        let expected = read("", blue);
        assert!(expected.nodes.iter().any(|n| n.fill == Color(0x0000_ffff)));
        assert_eq!(read("", &format!("<title>Tile</title>{blue}")).encoded(), expected.encoded());
        assert_eq!(read(blue, "").encoded(), expected.encoded());
        assert_eq!(read(blue, "<g/>").nodes.iter().filter(|n| !n.group).count(), 0);
        assert_eq!(read("", "<g/>").nodes.iter().filter(|n| !n.group).count(), 0);
    }
}
