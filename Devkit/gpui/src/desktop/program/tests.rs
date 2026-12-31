use super::{super::media::tests::exclusive, *};
use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, Pixels, Point, point, px};
use loom_compiler::{Options, libraries::{Libraries, Library}};

type Heard = Rc<RefCell<Vec<String>>>;

struct Told(Heard);

fn shown(args: &[Input<'_>]) -> String {
    args.iter().map(|arg| format!(" {arg:?}")).collect()
}

struct Rows(Vec<u8>, Vec<u8>);

impl MenuRows for Rows {
    fn rows(&self, level: u64) -> Vec<MenuRow> {
        let flags = if level == 0 { &self.0 } else { &self.1 };
        let row = |(at, &flags): (usize, &u8)| MenuRow { title: at.to_string(), searchable: format!("row {at}"), id: at as u64 + 1, source: u64::from(flags & 8), flags, ..MenuRow::default() };
        flags.iter().enumerate().map(row).collect()
    }

    fn show(&self, level: u64, work: &mut dyn FnMut(Input<'_>)) {
        let rows = self.rows(level).iter().map(|row| Input::Int(row.flags.into())).collect::<Vec<_>>();
        work(Input::List(&rows));
    }

    fn picks(&self, _: u64, row: usize) -> bool {
        row != 1
    }
}

const MENU: &str = r#"
    state items = []
    state selected = -1
    state room = 0
    state dark = false
    on loadMore(id) { emit("menuLoadMore") }
    ZStack {
        VStack(spacing: 0) {
            if len(items) == 4 { ScrollView { Rect().frame(width: 100, height: 10) }.loadMore(id: "rows", threshold: 200, token: 1).frame(width: 100, height: 0) }
            for row, i in items key i {
                Rect().fill(i == selected ? .red : .green).frame(width: 100, height: 20).onTap { emit("menuPick", i) }.id("menu.\(i)")
            }
        }
    }.padding(20)
"#;

impl Program for Told {
    fn opened(&mut self, page: &Page) {
        page.set("isLate", Input::Bool(true));
    }

    fn note(&mut self, note: Note<'_>) {
        if let Note::Field { text: Some(text), caret, .. } = note
            && text.starts_with("noted")
        {
            let line = format!("{text} {caret:?}");
            if self.0.borrow().last() != Some(&line) {
                self.0.borrow_mut().push(line);
            }
        }
    }

    fn menu(&mut self, _: &Page, answer: MenuAnswer<'_>) {
        self.0.borrow_mut().push(match answer {
            MenuAnswer::Picked { level, row } => format!("picked {level} {row}"),
            MenuAnswer::Hovered { level, row } => format!("hovered {level} {row}"),
            MenuAnswer::Closed => "closed".into(),
            MenuAnswer::More(level) => format!("more {level}"),
            _ => "other".into(),
        });
    }

    fn event(&mut self, page: &Page, name: &str, args: &[Input<'_>]) {
        self.0.borrow_mut().push(format!("{name}{}", shown(args)));
        match name {
            "long" => assert_eq!(page.open_menu(Rc::new(Rows(vec![4, 4, 4, 12], vec![4; 4])), None, true), Ok(true)),
            "clear" => page.update_menu(Rc::new(Rows(vec![], vec![]))),
            "add" => assert!(page.set("count", Input::Int(5))),
            "menu" => assert_eq!(page.open_menu(Rc::new(Rows(vec![4, 0, 12], vec![4, 4])), None, true), Ok(true)),
            "anchored" => assert_eq!(page.open_menu(Rc::new(Rows(vec![4], vec![])), Some(Anchor { id: "end", x: 150., y: -60. }), true), Ok(true)),
            "later" => {
                let heard = self.0.clone();
                page.after(0.5, move |page| {
                    heard.borrow_mut().push("fired".into());
                    page.set("count", Input::Int(9));
                });
            }
            _ => (),
        }
    }

    fn call(&mut self, page: &Page, call: Call, name: &str, args: &[Input<'_>]) {
        self.0.borrow_mut().push(format!("call {name}{}", shown(args)));
        match name {
            "app.fetch" => {
                let value = Input::Text("no network");
                assert!(page.answer(call, if matches!(args, [Input::Int(1)]) { Ok(Input::Int(7)) } else { Err(value) }));
            }
            "app.flag" => assert!(page.answer(call, Ok(Input::Bool(false)))),
            "app.room" => page.after(0.1, move |page| assert!([3, 4].iter().all(|&count| page.answer(call, Ok(Input::Int(count)))))),
            _ => assert!(!page.answer(call, Ok(Input::Null))),
        }
    }
}

pub(super) fn film(source: &str, size: [f32; 2], step: impl FnMut(u32, &Page) -> bool) -> (Vec<String>, image::RgbaImage) {
    let _guard = exclusive();
    let mut libraries = Libraries::standard();
    let app = r#"{"name": "app", "functions": [
        {"name": "app.fetch", "parameters": ["id"], "kind": "async", "access": "app"},
        {"name": "app.room", "parameters": [], "kind": "source", "access": "app"},
        {"name": "app.flag", "parameters": [], "kind": "source", "access": "app"},
        {"name": "app.save", "parameters": ["count"], "kind": "action", "access": "app"}
    ]}"#;
    libraries.declare(Library::from_json(app).unwrap());
    let options = Options { trust: loom_compiler::Trust::App, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let compiled = |source| loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
    let bytes = compiled(source);
    let menu = Some(MenuPage { bytes: compiled(MENU).into(), environment: Rc::new(|_| Ok(Environment::new(&[], &[]).unwrap())) });
    let square = std::env::temp_dir().join(format!("loom-program-{}.png", std::process::id()));
    image::RgbaImage::from_pixel(24, 24, image::Rgba([255, 0, 0, 255])).save(&square).unwrap();
    let path = square.clone();
    let pictures: PictureSource = Rc::new(move |name| (name == "square").then(|| NamedPicture::File { path: path.clone(), scale: 1. }));
    let function = |name, kind| NamedBinding { name, kind, access: Trust::App, min_arguments: 0, max_arguments: 1, replies: &[] };
    let functions = [function("app.fetch", FunctionKind::Async), function("app.room", FunctionKind::Source), function("app.flag", FunctionKind::Source), function("app.save", FunctionKind::Action)];
    let environment = Environment::new(&[], &[]).unwrap();
    let document = Document { bytes: &bytes, trust: Trust::App, is_dark: false, is_right_to_left: false, background: None, glass: None, state: &[], functions: &functions, environment, pictures, models: Vec::new(), sounds: None, fonts: None, menu, checks_words: false };
    let heard = Heard::default();
    let picture = picture(document, size, 1., Told(heard.clone()), step).unwrap();
    std::fs::remove_file(square).unwrap();
    (heard.take(), picture)
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn click(page: &Page, x: f32, y: f32) {
    let (button, position, modifiers) = (MouseButton::Left, at(x, y), Modifiers::default());
    page.input(PlatformInput::MouseDown(MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false }));
    page.input(PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count: 1 }));
}

fn press(page: &Page, name: &'static str) {
    let keystroke = Keystroke::parse(name).unwrap();
    page.input(PlatformInput::KeyDown(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false }));
}

#[test]
fn a_program_opens_a_page_hears_it_and_draws_its_picture() {
    let source = r#"
        state count = 0
        VStack(spacing: 0) {
            Rect().fill(count == 5 ? .green : .blue).frame(width: 100, height: 60).onTap { emit("add", 2) }
            Image("square").frame(width: 24, height: 24)
        }
    "#;
    let mut colors = Vec::new();
    let (heard, picture) = film(source, [100., 100.], |index, page| {
        colors.push(page.read(|page| page.session.state().len()));
        if index == 0 {
            click(page, 50., 30.);
        }
        index == 0
    });
    assert_eq!(heard, ["add Int(2)"]);
    assert_eq!(colors, [Some(1), Some(1)]);
    assert_eq!(picture.dimensions(), (100, 100));
    let [red, green, blue, _] = picture.get_pixel(50, 40).0;
    assert!(green > red && green > blue, "{red} {green} {blue}");
    assert_eq!(picture.get_pixel(50, 80).0, [255, 0, 0, 255]);
}

#[test]
fn a_timer_of_a_program_runs_on_the_clock_of_its_picture() {
    let source = r#"
        state count = 0
        Rect().fill(count == 9 ? .green : .blue).frame(width: 40, height: 40).onTap { emit("later") }
    "#;
    let mut seen = Vec::new();
    let (heard, _) = film(source, [40., 40.], |index, page| {
        match index {
            0 => click(page, 20., 20.),
            1 => page.wait(0.4),
            2 => page.wait(0.2),
            _ => return false,
        }
        seen.push(page.0.view.get().now);
        true
    });
    assert_eq!(heard, ["later", "fired"]);
    assert_eq!(seen, [0., 0., 0.4]);
}

fn mouse_at(page: &Page, x: f32, y: f32, held: bool) {
    let pressed_button = held.then_some(MouseButton::Left);
    page.input(PlatformInput::MouseMove(MouseMoveEvent { position: at(x, y), pressed_button, modifiers: Modifiers::default() }));
}

fn hold(page: &Page, x: f32, y: f32) {
    page.input(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at(x, y), modifiers: Modifiers::default(), click_count: 1, first_mouse: false }));
}

fn let_go(page: &Page, x: f32, y: f32) {
    page.input(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: at(x, y), modifiers: Modifiers::default(), click_count: 1 }));
}

#[test]
fn a_press_that_moves_three_points_is_a_drag() {
    for (moved, wanted) in [(32., vec!["tapped"]), (33., vec![])] {
        let (heard, _) = film(r#"Rect().onTap { emit("tapped") }"#, [100., 60.], |index, page| {
            match index {
                0 => hold(page, 30., 20.),
                1 => mouse_at(page, moved, 20., true),
                2 => let_go(page, moved, 20.),
                _ => return false,
            }
            true
        });
        assert_eq!(heard, wanted, "{moved}");
    }
}

#[test]
fn a_view_that_goes_away_under_a_press_hears_it_before_the_button_is_released() {
    let source = r#"
        state shown = true
        VStack(spacing: 0) {
            if shown {
                Rect().frame(height: 40).onHover { emit("first", hovering) }.onPress { shown = shown && !pressed }
            }
            Rect().frame(height: 40).onHover { emit("second", hovering) }
        }
    "#;
    let (heard, _) = film(source, [100., 80.], |index, page| {
        match index {
            0 => mouse_at(page, 30., 20., false),
            1 => hold(page, 30., 20.),
            _ => return index < 4,
        }
        true
    });
    assert_eq!(heard, ["first Bool(true)", "first Bool(false)", "second Bool(true)"]);
}

#[test]
fn typing_reaches_the_field_and_keys_reach_the_document() {
    let source = r#"
        state text = ""
        on key(name) { emit("key", name) }
        VStack(spacing: 0) {
            TextField("Name", text: $text).frame(width: 200, height: 40).onChange { emit("typed", newValue) }
            Rect().fill(.blue).frame(width: 200, height: 40)
        }
    "#;
    let (heard, _) = film(source, [200., 80.], |index, page| {
        match index {
            0 => press(page, "down"),
            1 => click(page, 20., 20.),
            2 => ["h", "i", "backspace"].into_iter().for_each(|key| press(page, key)),
            _ => return false,
        }
        true
    });
    assert_eq!(heard, [r#"key Text("down")"#, r#"typed Text("h")"#, r#"typed Text("hi")"#, r#"typed Text("h")"#]);
}

#[test]
fn a_program_answers_the_functions_of_a_page() {
    let source = r#"
        import app
        state room = 0 from app.room()
        on load() {
            app.save(room)
            let good = await app.fetch(1)
            emit("good", good)
            try { await app.fetch(2) } catch reason { emit("bad", reason) }
        }
        Rect().fill(.blue).frame(width: 40, height: 40)
    "#;
    let mut rooms = Vec::new();
    let (heard, _) = film(source, [40., 40.], |index, page| {
        rooms.push(page.read(|page| format!("{:?}", page.session.state()[0])).unwrap());
        match index {
            0 => page.wait(0.2),
            1 => assert!(page.handle("load", &[]) && !page.handle("missing", &[]) && !page.set("missing", Input::Null)),
            _ => return false,
        }
        true
    });
    assert_eq!(rooms, ["Int(0)", "Int(4)", "Int(4)"]);
    let known = ["call app.room", "call app.save Int(4)", "call app.fetch Int(1)", "good Int(7)", "call app.fetch Int(2)", r#"bad Text("no network")"#];
    assert_eq!(heard, known);
}

#[test]
fn a_click_opens_a_search_field_and_tab_leaves_it() {
    let source = r#"
        state query = ""
        state name = ""
        VStack(spacing: 0) {
            SearchField("Search", text: $query).id("find").frame(width: 200, height: 40).onChange { emit("query", newValue) }
            TextField("Name", text: $name).frame(width: 200, height: 40).onChange { emit("name", newValue) }
        }
    "#;
    let (heard, _) = film(source, [200., 80.], |index, page| {
        match index {
            0 => click(page, 100., 20.),
            1 => press(page, "a"),
            2 => press(page, "tab"),
            3 => press(page, "b"),
            _ => return false,
        }
        true
    });
    assert_eq!(heard, [r#"query Text("a")"#, r#"name Text("b")"#]);
}

#[test]
fn fields_are_measured_with_their_text() {
    let source = r#"
        state about = "one"
        state find = ""
        VStack(spacing: 0, alignment: .leading) {
            TextField("About", text: $about).lineLimit(4).frame(width: 120).id("about")
            TokenField("To", text: $find, tokens: [["id": 1, "title": "Alice"], ["id": 2, "title": "Somebody With A Long Name"]]).frame(width: 160).id("tokens")
        }
    "#;
    let mut heights = Vec::new();
    film(source, [200., 300.], |index, page| {
        heights.push(["about", "tokens"].map(|id| page.element_frame(id).unwrap().height));
        index == 0 && page.set("about", Input::Text("one\ntwo\nthree"))
    });
    assert!(heights[1][0] > heights[0][0] * 2., "{heights:?}");
    assert!(heights[0][1] > 40., "{heights:?}");
}

#[test]
fn a_picture_leaves_out_a_page_that_holds_a_secret() {
    let source = r#"
        VStack(spacing: 0) {
            Rect().fill(.blue).frame(width: 200, height: 40)
            TextField("Password").secure(true).secretField("password").frame(width: 200, height: 40)
            TextField("Name").frame(width: 200, height: 40)
        }
    "#;
    let colors = |steps: &[&dyn Fn(&Page)]| {
        let (_, picture) = film(source, [200., 120.], |index, page| {
            steps.get(index as usize).inspect(|step| step(page)).is_some()
        });
        picture.pixels().collect::<std::collections::HashSet<_>>().len()
    };
    let (secret, name, letter) = (|page: &Page| click(page, 100., 60.), |page: &Page| click(page, 100., 100.), |page: &Page| press(page, "a"));
    assert!(colors(&[]) > 1);
    assert_eq!(colors(&[&secret]), 1);
    assert_eq!(colors(&[&secret, &letter, &name]), 1);
    assert!(colors(&[&secret, &name]) > 1);
}

#[test]
fn letters_without_a_field_are_not_keys_of_the_page_and_held_keys_are_named_as_documented() {
    let source = r#"
        on key(name, modifiers) { emit("key", name, modifiers) }
        Rect().fill(.blue).frame(width: 40, height: 40)
    "#;
    let (heard, _) = film(source, [40., 40.], |index, page| {
        if index == 0 {
            ["a", "7", "enter", "ctrl-k", "ctrl-shift-left", "alt-down"].into_iter().for_each(|key| press(page, key));
        }
        index == 0
    });
    let known = [r#"key Text("return") List([])"#, r#"key Text("k") List([Text("ctrl")])"#, r#"key Text("left") List([Text("shift"), Text("ctrl")])"#, r#"key Text("down") List([Text("option")])"#];
    assert_eq!(heard, known);
}

#[test]
fn the_background_is_a_color_of_the_program_or_of_the_page() {
    let corner = |source: &str| film(source, [20., 20.], |_, _| false).1.get_pixel(1, 1).0;
    let page = |color: &str| format!("meta background = \"{color}\"\nRect().fill(.clear).frame(width: 4, height: 4)");
    let usual = corner("Rect().fill(.clear).frame(width: 4, height: 4)");
    assert_eq!(corner(&page("#ff8800")), [255, 136, 0, 255]);
    assert_eq!([corner(&page("clear")), corner(&page("nothing like it")), corner(&page("background"))], [usual; 3]);
    assert_ne!(corner(&page("accent")), usual);
    let halves = corner(&page("#ff8800@0.5"));
    assert!((0..3).all(|part| (f64::from(halves[part]) - (f64::from(usual[part]) + f64::from([255, 136, 0][part])) / 2.).abs() <= 1.), "{halves:?} {usual:?}");
}

#[test]
fn return_that_nothing_takes_goes_to_the_handler_the_page_names() {
    let source = r#"
        meta returnKey = "submit"
        state text = ""
        on submit() { emit("submitted", text) }
        TextField("Name", text: $text).frame(width: 200, height: 40)
    "#;
    let (heard, _) = film(source, [200., 80.], |index, page| {
        match index {
            0 => press(page, "enter"),
            1 => click(page, 20., 20.),
            2 => ["h", "enter"].into_iter().for_each(|key| press(page, key)),
            _ => return false,
        }
        true
    });
    assert_eq!(heard, [r#"submitted Text("")"#, r#"submitted Text("h")"#]);
}

#[test]
fn a_page_that_declines_focus_keeps_the_keys_to_itself() {
    let source = r#"
        meta acceptsFocus = false
        state text = ""
        on key(name) { emit("key", name) }
        TextField("Name", text: $text).frame(width: 200, height: 40).onChange { emit("typed", newValue) }
    "#;
    let (heard, _) = film(source, [200., 80.], |index, page| {
        match index {
            0 => click(page, 20., 20.),
            1 => ["h", "enter"].into_iter().for_each(|key| press(page, key)),
            _ => return false,
        }
        true
    });
    assert_eq!(heard, [r#"key Text("return")"#]);
}

const OPENS_MENUS: &str = r#"
    on long() { emit("long") }
    on clear() { emit("clear") }
    VStack(spacing: 0) {
        Rect().fill(.blue).frame(width: 300, height: 260).onMenu { emit("menu") }.onTap { emit("tapped") }
        Rect().fill(.white).frame(width: 200, height: 40).id("end").onTap { emit("anchored") }
    }
"#;

fn play(steps: &[&dyn Fn(&Page)]) -> (Vec<String>, image::RgbaImage) {
    film(OPENS_MENUS, [300., 300.], |index, page| steps.get(index as usize).inspect(|step| step(page)).is_some())
}

fn right_click(page: &Page) {
    page.click([20., 30.], true);
}

fn color(picture: &image::RgbaImage, at: [u32; 2]) -> &'static str {
    let [red, green, blue, _] = picture.get_pixel(at[0], at[1]).0;
    if red > 200 && green > 200 { "white" } else if red > green && red > blue { "red" } else if green > blue { "green" } else { "blue" }
}

#[test]
fn a_menu_opens_at_the_pointer_and_tells_what_is_picked() {
    let (heard, picture) = play(&[&right_click]);
    assert_eq!(heard, ["menu"]);
    assert_eq!([[23, 32], [120, 88], [20, 40], [60, 92]].map(|at| color(&picture, at)), ["green", "green", "blue", "blue"]);
    let (heard, picture) = play(&[&right_click, &|page| click(page, 60., 40.), &|page| click(page, 60., 40.)]);
    assert_eq!(heard, ["menu", "picked 0 0", "tapped"]);
    assert_eq!(color(&picture, [60, 40]), "blue");
}

#[test]
fn a_click_outside_a_menu_only_closes_it() {
    let away = |page: &Page| click(page, 250., 200.);
    assert_eq!(play(&[&right_click, &away, &away]).0, ["menu", "closed", "tapped"]);
    assert_eq!(play(&[&right_click, &|page| press(page, "escape"), &away]).0, ["menu", "closed", "tapped"]);
}

#[test]
fn keys_walk_through_a_menu_and_its_submenu() {
    let down = |page: &Page| press(page, "down");
    let right = |page: &Page| press(page, "right");
    let (_, picture) = play(&[&right_click, &down, &down, &right]);
    assert_eq!([[60, 75], [160, 75], [160, 95]].map(|at| color(&picture, at)), ["red", "red", "green"]);
    let (heard, _) = play(&[&right_click, &down, &down, &right, &|page| press(page, "enter")]);
    assert_eq!(heard, ["menu", "picked 8 0"]);
    let (heard, picture) = play(&[&right_click, &down, &down, &right, &|page| press(page, "left"), &down]);
    assert_eq!(heard, ["menu"]);
    assert_eq!([[60, 40], [60, 75], [160, 75]].map(|at| color(&picture, at)), ["red", "green", "blue"]);
}

#[test]
fn a_submenu_opens_under_a_resting_pointer_and_an_update_takes_it_away() {
    let hover = |page: &Page| page.mouse(Mouse::Moved, [60., 80.], false, 1);
    let wait = |page: &Page| page.wait(1.);
    let (_, picture) = play(&[&right_click, &hover, &wait, &wait]);
    assert_eq!(color(&picture, [160, 80]), "green");
    let update = |page: &Page| page.update_menu(Rc::new(Rows(vec![4, 4], vec![])));
    let (heard, picture) = play(&[&right_click, &hover, &wait, &wait, &update]);
    assert_eq!(heard, ["menu"]);
    assert_eq!([[60, 60], [60, 80], [160, 80]].map(|at| color(&picture, at)), ["green", "blue", "blue"]);
    assert_eq!(play(&[&right_click, &|page| page.update_menu(Rc::new(Rows(vec![], vec![])))]).0, ["menu", "closed"]);
}

#[test]
fn a_menu_asks_for_more_and_closes_while_the_program_answers_the_page() {
    let ask = |page: &Page, name: &str| assert!(page.handle(name, &[]));
    let (heard, picture) = play(&[&|page| ask(page, "long"), &|page| ask(page, "clear")]);
    assert_eq!(heard, ["long", "more 0", "clear", "closed"]);
    assert_eq!(color(&picture, [150, 160]), "blue");
    let down = |page: &Page| press(page, "down");
    let (heard, _) = play(&[&|page| ask(page, "long"), &down, &down, &down, &down, &|page| press(page, "right")]);
    assert_eq!(heard, ["long", "more 0", "more 8"]);
}

#[test]
fn a_menu_finds_a_row_by_words_while_a_field_has_the_keyboard() {
    let source = r#"
        state word = ""
        on long() { emit("long") }
        TextField("Word", text: $word).frame(width: 300, height: 300).id("word").onChange { emit("typed", newValue) }
    "#;
    let (heard, _) = film(source, [300., 300.], |index, page| {
        match index {
            0 => page.focus_field("word", false),
            1 => page.type_character("a"),
            2 => assert!(page.handle("long", &[])),
            3 => ["r", "o", "w", " ", "2"].into_iter().for_each(|letter| page.type_character(letter)),
            4 => press(page, "enter"),
            _ => return false,
        }
        true
    });
    assert_eq!(heard, [r#"typed Text("a")"#, "long", "more 0", "picked 0 2"]);
}

#[test]
fn a_letter_pressed_with_shift_is_released() {
    let source = r#"
        on key(code, down) { emit("key", code, down) }
        Physics(gravity: [0, 900]) { Rect().frame(width: 10, height: 10).body(.platformer).id("hero") }.frame(width: 100, height: 100)
    "#;
    let (heard, _) = film(source, [100., 100.], |index, page| {
        let keystroke = Keystroke::parse("shift-w->W").unwrap();
        match index {
            0 => click(page, 50., 50.),
            1 => page.input(PlatformInput::KeyDown(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false })),
            2 => page.input(PlatformInput::KeyUp(KeyUpEvent { keystroke })),
            _ => return false,
        }
        true
    });
    assert_eq!(heard, [r#"key Text("w") Bool(true)"#, r#"key Text("w") Bool(false)"#]);
}

#[test]
fn a_menu_stands_at_the_anchor_the_page_names() {
    let (heard, picture) = play(&[&|page| click(page, 60., 280.), &|page| click(page, 150., 210.)]);
    assert_eq!(heard, ["anchored", "picked 0 0"]);
    assert_eq!(color(&picture, [150, 210]), "blue");
    let (_, picture) = play(&[&|page| click(page, 60., 280.)]);
    assert_eq!([[101, 201], [199, 219], [97, 210], [203, 210]].map(|at| color(&picture, at)), ["green", "green", "blue", "blue"]);
}

#[test]
fn the_menu_key_opens_the_menu_of_the_focused_element() {
    let source = r#"
        VStack(spacing: 0) {
            Rect().fill(.red).frame(width: 100, height: 40).onTap {}.onMenu { emit("first") }
            Rect().fill(.blue).frame(width: 100, height: 40).onTap {}.onMenu { emit("second") }
        }
    "#;
    let menu = |tabs: usize| {
        film(source, [100., 80.], |index, page| {
            if index as usize <= tabs {
                press(page, if index as usize == tabs { "menu" } else { "tab" });
            }
            index as usize <= tabs
        }).0
    };
    assert_eq!([0, 1, 2].map(menu), [vec![], vec!["first"], vec!["second"]]);
}

#[test]
fn a_page_and_its_open_menu_wear_another_theme() {
    let night = [("blue".to_owned(), [1., 0., 0., 1.]), ("green".to_owned(), [0., 0., 1., 1.])];
    let (_, picture) = play(&[&right_click, &|page| page.wear(true, &night, Rc::new(|_| None))]);
    assert_eq!([[60, 40], [250, 200]].map(|at| color(&picture, at)), ["blue", "red"]);
}

#[test]
fn what_a_program_sets_as_a_page_opens_follows_the_answers_of_its_libraries_and_is_drawn_at_once() {
    let source = r#"
        import app
        state isLate = false from app.flag()
        Rect().fill(isLate ? .green : .red).animation(.linear(duration: 2), value: isLate).frame(width: 40, height: 40)
    "#;
    let (_, picture) = film(source, [40., 40.], |_, _| false);
    assert_eq!(color(&picture, [20, 20]), "green");
}

#[test]
fn a_menu_of_a_field_is_on_the_picture_taken_right_after_it_opens() {
    let look = |opens: bool| {
        let (_, picture) = film(r#"TextField("Name").frame(width: 200, height: 40)"#, [300., 300.], |index, page| {
            if index == 0 && opens {
                page.click([60., 20.], true);
            }
            index == 0
        });
        picture
    };
    let [closed, opened] = [look(false), look(true)];
    assert_ne!(closed.get_pixel(150, 100), opened.get_pixel(150, 100));
}

#[test]
fn a_view_hears_the_pointer_when_the_wheel_moves_it_there() {
    let source = r#"
        ScrollView {
            VStack(spacing: 0) {
                for i in range(20) { Rect().frame(width: 100, height: 40).onHover { emit("row", i, hovering) } }
            }
        }.frame(width: 100, height: 100)
    "#;
    let (heard, _) = film(source, [100., 100.], |index, page| {
        match index {
            0 => mouse_at(page, 50., 20., false),
            1 => page.wheel_by([50., 20.], [0., -40.]),
            _ => return index < 4,
        }
        true
    });
    assert_eq!(heard, ["row Int(0) Bool(true)", "row Int(0) Bool(false)", "row Int(1) Bool(true)"]);
}

#[test]
fn a_page_with_another_theme_draws_the_pictures_of_that_theme() {
    let green = std::env::temp_dir().join(format!("loom-program-green-{}.png", std::process::id()));
    image::RgbaImage::from_pixel(24, 24, image::Rgba([0, 255, 0, 255])).save(&green).unwrap();
    let look = |changes: bool| {
        let (_, picture) = film(r#"Image("square").frame(width: 24, height: 24)"#, [24., 24.], |index, page| {
            if index == 1 && changes {
                let path = green.clone();
                page.wear(true, &[], Rc::new(move |_| Some(NamedPicture::File { path: path.clone(), scale: 1. })));
            }
            index < 3
        });
        color(&picture, [12, 12])
    };
    let looks = [look(false), look(true)];
    std::fs::remove_file(green).unwrap();
    assert_eq!(looks, ["red", "green"]);
}

#[test]
fn a_field_is_told_once_for_each_edit_with_the_caret_as_it_is_drawn() {
    let source = r#"TextField("Name").frame(width: 200, height: 40)"#;
    let (heard, _) = film(source, [200., 40.], |index, page| {
        match index {
            0 => click(page, 20., 20.),
            1 | 2 => page.commit(if index == 1 { "noted" } else { " again" }),
            _ => return false,
        }
        true
    });
    assert_eq!(heard.iter().map(|line| line.split(" [").next().unwrap()).collect::<Vec<_>>(), ["noted", "noted again"]);
}
