#![forbid(unsafe_code)]

use std::{fs, path::Path, process::Command};

#[test]
fn page_commands_name_the_imported_file_with_the_error() {
    let folder =
        std::env::temp_dir().join(format!("loom-cli-module-errors-{}", std::process::id()));
    let (page, nearby) = (folder.join("page"), folder.join("nearby"));
    for folder in [&page, &nearby] {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join("screen.loom"), "import \"./row.loom\"\nRow()\n").unwrap();
        fs::write(folder.join("row.loom"), "component Row() { Rect() }\n").unwrap();
    }
    fs::write(
        page.join("row.loom"),
        "component Row() {\n    Rect().fill(nope)\n}\n",
    )
    .unwrap();
    fs::write(
        nearby.join("prelude.loom"),
        "component Card() {\n    Rect(\n",
    )
    .unwrap();
    let run = |folder: &Path, args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_loomc"))
            .current_dir(folder)
            .args(args)
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap() + &String::from_utf8(output.stderr).unwrap()
    };
    let commands: [&[&str]; 5] = [
        &["tree", "screen.loom"],
        &["validate", "screen.loom"],
        &["profile", "screen.loom"],
        &["bench", "screen.loom", "--runs", "1"],
        &["run", "screen.loom", "--journal", "journal.json"],
    ];
    let imported = commands.map(|args| run(&page, args));
    let broken = ["tree", "bench"].map(|command| run(&nearby, &[command, "screen.loom"]));
    fs::remove_dir_all(folder).unwrap();
    for (args, text) in commands.iter().zip(imported) {
        assert!(
            text.contains("row.loom:2:17: unknown name nope"),
            "{args:?}: {text}"
        );
    }
    for text in broken {
        assert!(text.contains("prelude.loom:"), "{text}");
    }
}
