#![forbid(unsafe_code)]

use loom_compiler::{Builtin, Record, Value, documentation, json, service};
use std::path::{Path, PathBuf};

const VIEWS: &[&str] = &[
    "VStack",
    "HStack",
    "ZStack",
    "Text",
    "Image",
    "Spacer",
    "Divider",
    "Button",
    "Toggle",
    "TextField",
    "SearchField",
    "TokenField",
    "Slider",
    "Progress",
    "ScrollView",
    "Pager",
    "List",
    "LazyGrid",
    "Grid",
    "Rect",
    "Circle",
    "Path",
    "MetalView",
    "Group",
    "Wrap",
    "Spinner",
    "StepSlider",
    "Media",
    "Scene3D",
    "Particles",
    "Segments",
    "ViewThatFits",
    "RadialProgress",
    "InfiniteProgress",
    "VoiceBlob",
    "PieChart",
    "Chart",
    "ChartPreview",
    "ChartLegend",
    "Svg",
    "Span",
    "Physics",
    "Mesh",
    "Light",
    "Voxels",
    "Terrain",
    "Model",
    "GlyphGrass",
    "Particles3D",
    "Emitter3D",
    "Sprites3D",
    "NavGrid",
    "Panel3D",
    "FireTimer",
    "TimePicker",
    "ColorPicker",
    "CodeField",
    "KeyEntry",
    "GlassWave",
];

fn markdown(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            markdown(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "md") {
            files.push(path);
        }
    }
}

fn trim_spaces(text: &str) -> &str {
    text.trim_matches(|c: char| {
        c == '\t' || (c.is_whitespace() && !matches!(c, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}'))
    })
}

fn examples(text: &str, mut check: impl FnMut(usize, String, bool)) {
    let starts = [
        "import p2d",
        "import g3d",
        "import audio",
        "state ",
        "Physics",
        "pixels ",
        "tilemap ",
        "spritesheet ",
        "Sprite(",
        "voxels ",
    ];
    let lines: Vec<_> = documentation::lines(text).collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let number = i + 1;
        let (source, fragment) = if line.starts_with("```") {
            let above = lines[..i].iter().rev().copied().find(|s| !trim_spaces(s).is_empty());
            i += 1;
            while i < lines.len() && !lines[i].starts_with("```") {
                i += 1;
            }
            let body = &lines[number..i];
            i += 1;
            let swift =
                line == "```swift" && body.first().is_some_and(|s| starts.iter().any(|prefix| s.starts_with(prefix)));
            if line != "```loom" && !swift {
                continue;
            }
            (body.join("\n"), swift || above == Some("<!-- fragment -->"))
        } else if line.starts_with("    ") && (i == 0 || lines[i - 1].is_empty()) {
            let start = i;
            while i < lines.len() && (lines[i].starts_with("    ") || lines[i].is_empty()) {
                i += 1;
            }
            let body: Vec<_> = lines[start..i].iter().map(|s| s.strip_prefix("    ").unwrap_or("")).collect();
            (body.join("\n"), true)
        } else {
            i += 1;
            continue;
        };
        if !source.contains('…')
            && !source.contains("from \"./")
            && !source.starts_with("test ")
            && !source.starts_with("scenario ")
        {
            check(number, source, fragment);
        }
    }
}

fn request<const N: usize>(operation: &str, source: &str, fields: [(&str, Value); N]) -> Record {
    let fields = [("operation", operation.into()), ("source", source.into())].into_iter().chain(fields);
    let input = Value::Record(Record::from_pairs(fields.map(|(key, value)| (key.into(), value))));
    let bytes =
        service::request(json::encode(&input).unwrap().as_bytes(), &|_, _| panic!("unexpected host request")).unwrap();
    let mut parts = bytes.splitn(2, |&b| b == b'\n');
    let header = parts.next().unwrap();
    let document = parts.next().unwrap();
    let Some(Value::Record(reply)) = json::read(header, 1 << 20, 16, true) else { panic!("invalid compiler response") };
    if operation == "compile" && reply.get("failure").is_none() {
        assert!(!document.is_empty());
    }
    reply
}

fn looks_like<'a>(name: &str, known: impl IntoIterator<Item = &'a str>) -> bool {
    if loom_strings::characters(name).count() <= 3 || name == "Page" {
        return false;
    }
    let texts = Value::list(known.into_iter().map(Value::from).collect());
    let reply = request("similarName", name, [("texts", texts)]);
    let Some(Value::Bool(result)) = reply.get("result") else { panic!("{name}: {reply:?}") };
    *result
}

fn call(source: &str, name: &str) -> (Vec<String>, bool) {
    let Some((args, tail)) = source.split_once(&format!("{name}(")).and_then(|(_, rest)| rest.split_once(')')) else {
        return (vec![], true);
    };
    let labels = args
        .split(',')
        .filter(|s| !s.is_empty())
        .enumerate()
        .map(|(i, arg)| {
            let mut parts = arg.split(':').filter(|s| !s.is_empty());
            match (parts.next(), parts.next()) {
                (Some(label), Some(_)) => trim_spaces(label).to_owned(),
                _ => format!("value{i}"),
            }
        })
        .collect();
    (labels, tail.starts_with(" {"))
}

fn addition(message: &str, source: &str) -> Option<String> {
    let separator = |c: char| !c.is_alphanumeric() && c != '_';
    let name = |prefix| message.strip_prefix(prefix)?.split(separator).next();
    if let Some(name) = name("unknown name ").or_else(|| name("unknown state ")) {
        let words: Vec<_> = source.split(separator).filter(|s| !s.is_empty()).collect();
        let declared = words.windows(2).filter(|w| matches!(w[0], "state" | "let" | "var")).map(|w| w[1]);
        return (!looks_like(name, declared)).then(|| format!("state {name} = nil"));
    }
    if let Some(name) = name("unknown function ") {
        let builtins = Builtin::ALL.iter().map(|b| b.name()).filter(|s| *s != "entries" && !s.starts_with('#'));
        let extra = [
            "len",
            "tr",
            "where",
            "cubicBezier",
            "map",
            "filter",
            "sortBy",
            "any",
            "all",
            "findIndex",
            "minBy",
            "maxBy",
            "reduce",
            "groupBy",
            "find",
        ];
        if looks_like(name, builtins.chain(extra)) {
            return None;
        }
        return Some(format!("func {name}({}) {{ }}", call(source, name).0.join(", ")));
    }
    if let Some(name) = name("unknown view ") {
        if looks_like(name, VIEWS.iter().copied()) {
            return None;
        }
        let (labels, content) = call(source, name);
        let params = labels.iter().map(|s| format!("{s} = nil")).collect::<Vec<_>>().join(", ");
        let body = if content { "content" } else { "" };
        return Some(format!("component {name}({params}) {{ VStack {{ {body} }} }}"));
    }
    if message.starts_with("unknown mutation ") {
        let owner = message.rsplit("(): ").next()?.split(' ').find(|s| !s.is_empty())?;
        return Some(format!("import {owner}"));
    }
    if let Some(name) = name("unknown spritesheet ") {
        return Some(format!(
            r#"spritesheet {name}(image: "art", frame: 16, columns: 1, clips: ["idle": ["frames": [0]]])"#
        ));
    }
    if let Some(name) = name("unknown tilemap ") {
        return Some(format!(r##"tilemap {name}(tileset: "art", tile: 16, columns: 1, legend: ["#": 0], data: "#")"##));
    }
    let import = message.strip_prefix("add `")?.split_once('`')?.0;
    import.starts_with("import ").then(|| import.to_owned())
}

fn diagnostic(value: &Value) -> &str {
    value.as_record().unwrap().get("message").unwrap().as_str().unwrap()
}

fn failure(mut source: String, fragment: bool) -> Option<String> {
    let mut added: Vec<String> = Vec::new();
    for _ in 0..24 {
        let input = added.iter().chain([&source]).map(String::as_str).collect::<Vec<_>>().join("\n");
        let reply =
            request("compile", &input, [("trust", "app".into()), ("lints", true.into()), ("checks", true.into())]);
        let Some(error) = reply.get("failure") else {
            let warnings = reply.get("warnings").unwrap().as_list().unwrap();
            return if fragment { None } else { warnings.first().map(|w| diagnostic(w).to_owned()) };
        };
        let message = diagnostic(error);
        if !fragment {
            return Some(message.to_owned());
        }
        let words: Vec<_> = message.split(' ').filter(|s| !s.is_empty()).collect();
        if matches!(message, "unknown library ui" | "unknown library plugin") {
            return None;
        } else if message == "no views" {
            source.push_str("\nVStack { }");
        } else if message.ends_with("is an action function; call it inside an action")
            && let Some(old) = added.iter_mut().find(|s| s.starts_with(&format!("func {}(", words[0])))
        {
            *old = old.replace("{ }", "= nil");
        } else if message.contains("needs a constant initial value")
            && !source.contains(&format!("VStack {{\nlet {}", words[1]))
        {
            let declaration = format!("let {} =", words[1]);
            source = source.replace(&declaration, &format!("VStack {{\n{declaration}")) + "\n}";
        } else if let Some(line) = addition(message, &source)
            && !added.contains(&line)
        {
            added.insert(0, line);
        } else {
            return Some(message.to_owned());
        }
    }
    Some("too many missing names".into())
}

#[test]
fn every_loom_example_of_the_documentation_compiles() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut full = 0;
    let mut fragments = 0;
    let mut failures = Vec::new();
    for folder in ["Sources/LoomCompiler/Docs", "docs"] {
        let mut files = Vec::new();
        markdown(&root.join(folder), &mut files);
        files.sort();
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            let name = file.file_name().unwrap().to_str().unwrap();
            examples(&text, |line, source, fragment| {
                if fragment {
                    fragments += 1
                } else {
                    full += 1
                }
                if let Some(message) = failure(source, fragment) {
                    failures.push(format!("{name}:{line}: {message} (write <!-- fragment --> above a block that leaves names out; a block with … isn't checked)"));
                }
            });
        }
    }
    println!("{full} full examples, {fragments} fragments");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(full > 80, "{full}");
    assert!(fragments > 60, "{fragments}");
}

#[test]
fn the_example_check_finds_mistakes() {
    for (source, message) in [
        ("Circle().onTap { withAnimation(.spring) { size = 2 } }", "expected ')'"),
        ("state focus: String = \"\"\nText(focus)", "unknown type String"),
        ("Text(title).colour(.red)", "unknown modifier"),
        ("Cirle().fill(.red)", "unknown view Cirle"),
        ("Text(str(rond(size)))", "unknown function rond"),
        ("state size = 2\nText(str(siez))", "unknown name siez"),
    ] {
        let found = failure(source.into(), true);
        assert!(found.as_deref().is_some_and(|s| s.contains(message)), "{source}: {found:?}");
    }
    assert_eq!(failure("Button(\"Save\") { store(draft) }.disabled(!valid)".into(), true), None);
}
