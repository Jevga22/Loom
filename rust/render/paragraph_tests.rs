use super::*;

fn face() -> Face<'static> {
    Face {
        family: ".SystemUIFont",
        size: 14.,
        weight: 400.,
        flags: 0,
        color: 0xffffffff,
    }
}

struct Probe {
    cache: Paragraphs,
    calls: usize,
}

impl Probe {
    fn new(limit: usize) -> Self {
        Self {
            cache: Paragraphs {
                limit,
                ..Default::default()
            },
            calls: 0,
        }
    }

    fn read(&mut self, source: &str, remember: bool, count: usize) -> Rc<[Cluster]> {
        self.cache.lookup(source, face(), 0., remember, |_| {
            self.calls += 1;
            (0..count)
                .map(|index| Cluster {
                    start: index as u32,
                    length: 1,
                    advance: 10.,
                    color: false,
                })
                .collect()
        })
    }
}

#[test]
fn exact_budget_keeps_both_entries() {
    let mut p = Probe::new(2 + 2 * SWIFT_CLUSTER_STRIDE);
    let first = p.read("a", true, 1);
    let second = p.read("b", true, 1);
    assert_eq!(first, p.read("a", false, 0));
    assert_eq!(p.calls, 2);
    p.read("c", true, 1);
    assert_eq!(first, p.read("a", false, 0));
    assert_eq!(second, p.read("b", false, 0));
    assert_eq!(p.calls, 3);
}

#[test]
fn utf8_and_every_cluster_are_charged() {
    let budget = "яa".len() + 2 * SWIFT_CLUSTER_STRIDE;
    for (limit, calls) in [(budget, 1), (budget - 1, 2)] {
        let mut p = Probe::new(limit);
        let first = p.read("яa", true, 2);
        assert_eq!(first.as_ref(), &[
            Cluster { start: 0, length: 1, advance: 10., color: false },
            Cluster { start: 1, length: 1, advance: 10., color: false },
        ]);
        assert_eq!(p.read("яa", true, 2), first);
        assert_eq!(p.calls, calls);
    }
}

#[test]
fn promotion_precedes_rotation() {
    let mut p = Probe::new(2);
    for text in ["a", "b", "c", "a"] {
        p.read(text, true, 0);
    }
    assert_eq!(p.calls, 3);
    p.read("d", true, 0);
    p.read("a", false, 0);
    assert_eq!(p.calls, 4);
    p.read("b", false, 0);
    assert_eq!(p.calls, 5);
}

#[test]
fn promotion_can_rotate_without_reshaping() {
    let mut p = Probe::new(2);
    for text in ["ab", "c", "ab"] {
        p.read(text, true, 0);
    }
    p.read("c", false, 0);
    assert_eq!(p.calls, 2);
    let style = Style::new(face(), 0.);
    assert!(p.cache.known.get(face().family, style, "ab").is_some());
    assert!(p.cache.kept.get(face().family, style, "c").is_some());
    assert_eq!((p.cache.known.count, p.cache.kept.count), (1, 1));
}

#[test]
fn oversized_entries_leave_both_generations_intact() {
    let mut p = Probe::new(1);
    for text in ["a", "b", "ab", "ab"] {
        p.read(text, true, 0);
    }
    assert_eq!(p.calls, 4);
    p.read("a", false, 0);
    p.read("b", false, 0);
    assert_eq!(p.calls, 4);
}

#[test]
fn bypass_neither_inserts_nor_promotes() {
    let mut p = Probe::new(1);
    p.read("a", true, 0);
    p.read("b", true, 0);
    p.read("a", false, 0);
    assert_eq!(p.calls, 2);
    p.read("c", false, 0);
    p.read("c", false, 0);
    assert_eq!(p.calls, 4);
    p.read("c", true, 0);
    assert_eq!(p.calls, 5);
    p.read("a", false, 0);
    assert_eq!(p.calls, 6);
}

#[test]
fn short_entries_rotate_at_the_count_limit() {
    let mut cache = Paragraphs {
        limit: CAPACITY * 2 + 1,
        ..Default::default()
    };
    let mut calls = 0;
    let mut read = |flags, remember| {
        cache.lookup("a", Face { flags, ..face() }, 0., remember, |_| {
            calls += 1;
            Rc::default()
        });
        calls
    };
    for flags in 0..CAPACITY {
        read(flags as u32, true);
    }
    assert_eq!(read(0, false), CAPACITY);
    for flags in CAPACITY..CAPACITY * 2 {
        read(flags as u32, true);
    }
    assert_eq!(read(0, false), CAPACITY * 2);
    read((CAPACITY * 2) as u32, true);
    assert_eq!(read(0, false), CAPACITY * 2 + 2);
}

#[test]
fn editing_a_long_paragraph_evicts_old_versions() {
    let mut cache = Paragraphs::default();
    let original = "x".repeat(1536);
    let first = cache.clusters(&original, face(), 0., true).unwrap();
    assert!(!first.is_empty());
    let mut edited = original.clone();
    for _ in 0..256 {
        edited.push('x');
        cache.clusters(&edited, face(), 0., true).unwrap();
    }
    let style = Style::new(face(), 0.);
    assert!(cache.known.get(face().family, style, &original).is_none());
    assert!(cache.kept.get(face().family, style, &original).is_none());
    assert!(cache.known.get(face().family, style, &edited).is_some());
    assert_eq!(first, cache.clusters(&original, face(), 0., true).unwrap());
}

#[test]
fn split_lines_keep_utf16_offsets_and_crlf_pairs() {
    let mut cache = Paragraphs::default();
    cache.clusters("a\r\nb", face(), 0., true).unwrap();
    assert_eq!(cache.known.count, 1);
    assert!(cache.known.get(face().family, Style::new(face(), 0.), "a\r\nb").is_some());
    let space = cache.clusters(" ", face(), 0., true).unwrap()[0].advance;
    for (source, parts) in [
        ("", vec![""]),
        ("\n", vec!["", ""]),
        ("\n\n", vec!["", "", ""]),
        ("a\n", vec!["a", ""]),
        ("\nb", vec!["", "b"]),
        ("a\r\nb", vec!["a\r\nb"]),
        ("א\r\n\n🙂\n", vec!["א\r\n", "🙂", ""]),
        ("e\u{301}\n👩🏽‍💻\n\n漢字", vec!["e\u{301}", "👩🏽‍💻", "", "漢字"]),
        ("\r\n\r\n", vec!["\r\n\r\n"]),
    ] {
        let mut expected = Vec::new();
        let mut units = 0;
        for (i, line) in parts.iter().enumerate() {
            if i > 0 {
                expected.push(Cluster {
                    start: units,
                    length: 1,
                    advance: space,
                    color: false,
                });
                units += 1;
            }
            let shaped = cache.clusters(line, face(), 0., true).unwrap();
            expected.extend(shaped.iter().map(|c| Cluster {
                start: c.start + units,
                ..*c
            }));
            units += line.encode_utf16().count() as u32;
        }
        for remember in [true, false] {
            assert_eq!(
                cache
                    .clusters(source, face(), 0., remember)
                    .unwrap()
                    .as_ref(),
                expected
            );
        }
    }
}

#[test]
fn the_host_reuses_only_a_successfully_read_paragraph() {
    fn shape(cache: &mut Opaque<HostParagraphs>, remember: bool) -> LoomParagraphResult {
        loom_paragraphs_shape(
            cache,
            c"hello".into(),
            c".SystemUIFont".into(),
            14.,
            400.,
            0,
            0.,
            c"".into(),
            remember,
        )
    }

    let mut cache = loom_paragraphs_open();
    let first = shape(&mut cache, true);
    assert!(first.count > 0 && first.retained && !first.reused);
    assert!(!shape(&mut cache, true).reused);
    assert!(!loom_paragraphs_read(&mut cache, [].as_mut_slice().into()));
    assert!(!shape(&mut cache, true).reused);
    let mut output = vec![Cluster::default(); first.count];
    assert!(loom_paragraphs_read(&mut cache, output.as_mut_slice().into()));
    assert!(shape(&mut cache, true).reused);
    let private = shape(&mut cache, false);
    assert!(!private.retained && !private.reused);
    let mut other = vec![Cluster::default(); private.count];
    assert!(loom_paragraphs_read(&mut cache, other.as_mut_slice().into()));
    assert_eq!(output, other);
    assert!(!shape(&mut cache, true).reused);
    loom_paragraphs_close(cache);
}

#[test]
fn private_paragraphs_skip_both_generations_and_clear_cluster_scratch() {
    let borrowed = text::loom_ink_begin();
    let mut cache = loom_paragraphs_open();
    cache.paragraphs.lookup("hello", face(), 0., true, |_| Rc::default());
    for previous in [false, true] {
        if previous {
            cache.paragraphs.kept = std::mem::take(&mut cache.paragraphs.known);
        }
        let result = loom_paragraphs_shape(
            &mut cache, c"hello".into(), c".SystemUIFont".into(), 14., 400., 0, 0., c"".into(), false,
        );
        assert!(result.count > 0 && !result.retained && !result.reused);
        assert_eq!(text::STATE.with_borrow(|s| s.clusters.first().copied()).unwrap_or_default(), Cluster::default());
        let mut output = vec![Cluster::default(); result.count];
        assert!(loom_paragraphs_read(&mut cache, output.as_mut_slice().into()));
        assert_eq!(output.iter().map(|c| c.length).sum::<u32>(), 5);
        let style = Style::new(face(), 0.);
        assert_eq!(cache.paragraphs.known.get(face().family, style, "hello").is_some(), !previous);
        assert_eq!(cache.paragraphs.kept.get(face().family, style, "hello").is_some(), previous);
    }
    loom_paragraphs_close(cache);
    if borrowed {
        text::loom_ink_end();
    }
}

#[test]
fn private_lines_and_counters_never_enter_either_generation() {
    let mut cache = loom_paragraphs_open();
    let source = c"e\u{301}\nسري\n🙂\n你好";
    for text in [source, c"private", c"abandon", c"1234", c"1734", c"7"] {
        let result = loom_paragraphs_shape(
            &mut cache, text.into(), c".SystemUIFont".into(), 14., 400., 0, 0., c"".into(), false,
        );
        assert!(result.count > 0 && !result.retained && !result.reused);
        assert_eq!((cache.paragraphs.known.count, cache.paragraphs.kept.count), (0, 0));
    }
    loom_paragraphs_shape(
        &mut cache, source.into(), c".SystemUIFont".into(), 14., 400., 0, 0., c"".into(), true,
    );
    let style = Style::new(face(), 0.);
    for part in ["e\u{301}", "سري", "🙂", "你好", " "] {
        assert!(cache.paragraphs.known.get(face().family, style, part).is_some());
    }
    loom_paragraphs_close(cache);
}

#[test]
fn a_grown_paragraph_has_the_clusters_of_a_fresh_one() {
    crate::desktop::text::tests::install_bundled();
    let words = [
        "alpha",
        "To",
        "AV",
        "Yo.",
        "office",
        "(a)",
        "«b»",
        "кто-то",
        "مرحبا",
        "بكم،",
        "שלום",
        "12",
        "3.5%",
        "नमस्ते",
        "क्षि",
        "👍",
        "👨‍👩‍👧",
        "🇦🇪",
        "日本語",
        "テキスト",
        "e\u{301}",
        "-",
        "...",
        "f(x)",
        "\u{200b}",
        "ก่อน",
    ];
    let joints = [" ", " ", " ", "  ", "", "\u{a0}", "\r\n", "\n"];
    let bold = Face { weight: 700., ..face() };
    let mut state = 7_u64;
    let mut next = |count: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 33) as usize % count
    };
    let mut reused = 0;
    for case in 0..160 {
        let mut cache = Paragraphs::default();
        let mut text = String::new();
        let split = case % 2 == 0;
        for _ in 0..30 {
            text += joints[next(if case % 5 == 0 { joints.len() } else { 4 })];
            text += words[next(words.len())];
            let head = text.char_indices().nth(12).map_or(text.len(), |(at, _)| at) as u32;
            let spans = [
                Span { bytes: TableRange { start: 0, count: head }, face: bold, gap: 0., kern: 0., attachment: None },
                Span { bytes: TableRange { start: head, count: text.len() as u32 - head }, face: face(), gap: 0., kern: 0., attachment: None },
            ];
            let read = |cache: &mut Paragraphs| match split {
                true => cache.joined(&text, &spans).unwrap(),
                false => cache.clusters(&text, face(), 0., true).unwrap(),
            };
            text::SHAPED.take();
            let grown = read(&mut cache);
            let shaped: usize = text::SHAPED.take().iter().map(String::len).sum();
            reused += usize::from(text.len() > 128 && !text.contains('\n') && shaped < text.len() / 2);
            let fresh = read(&mut Paragraphs::default());
            let letters = |clusters: &[Cluster]| clusters.iter().map(|c| (c.start, c.length, (c.advance * 100.).round(), c.color)).collect::<Vec<_>>();
            let (grown, fresh) = (letters(&grown), letters(&fresh));
            if grown != fresh {
                let at = grown.iter().zip(&fresh).position(|(a, b)| a != b).unwrap_or(grown.len().min(fresh.len()));
                let units: Vec<u16> = text.encode_utf16().collect();
                let start = fresh.get(at).map_or(0, |c| c.0 as usize);
                panic!(
                    "DIFF case {case} split {split} at {at}/{} {:?} {:?} before {:?} after {:?}",
                    fresh.len(),
                    grown.get(at),
                    fresh.get(at),
                    String::from_utf16_lossy(&units[start.saturating_sub(30)..start]),
                    String::from_utf16_lossy(&units[start..])
                );
            }
        }
    }
    assert!(reused > 800, "{reused}");
}
