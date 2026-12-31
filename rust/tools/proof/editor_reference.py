import argparse
from collections import Counter
import hashlib
import lzma
import os
from pathlib import Path
import subprocess
import sys
import tempfile

if __package__:
    from .command_replies import read_replies
else:
    from command_replies import read_replies


TOOLS = Path(__file__).resolve().parents[1]
SEED, CASES = 4622, 3000
GROUPS = {
    "editor_window": "PAL PH FH LP TR TM LB".split(),
    "preview": "DD V DV TL RP AS SL SF EV SS SY".split(),
}
SHEET = b"@sheet.png@"
PNG_FIELD = b"k" + b"png".hex().encode() + b":s"


def revision(name):
    if name == "code_editor":
        return "c4b434d76a2a9b5847fd49352e8a6305efb226e7"
    return "9f55be6c020e6c62442d9d5108457d481fd8d9e2"


def arguments(description):
    parser = argparse.ArgumentParser(description=description, epilog="The defaults replay recorded Swift replies. Other inputs require the original Swift sources in local Git history.")
    parser.add_argument("out", type=Path, help="directory for the build products and the two answers")
    parser.add_argument("--cases", type=int, default=CASES, help="random cases of each kind")
    parser.add_argument("--seed", type=int, default=SEED)
    parser.add_argument("--built", action="store_true", help="reuse the programs of an earlier run")
    parser.add_argument("--record", action="store_true", help="rebuild the original Swift and save its default replies under out")
    args = parser.parse_args()
    if args.record and (args.built or (args.seed, args.cases) != (SEED, CASES)):
        parser.error("--record needs fresh builds and the default seed and cases")
    args.out = args.out.resolve()
    args.out.mkdir(parents=True, exist_ok=True)
    return args


def original(folder, name, stubs, sources):
    paths = [f"rust/tools/proof/{name}/{file}.swift" for file in stubs]
    paths += [f"Sources/LoomTools/Portable/{file}.swift" for file in sources]
    if name == "preview":
        paths.append("Sources/LoomUI/Portable/ElementDiff.swift")
    elif name == "code_editor":
        paths.extend(["Sources/LoomGeometry/PrefixEnd.swift", "Sources/LoomCore/LoomTextEdit.swift", "Sources/LoomCore/ExactEdits.swift"])
    env = dict(os.environ, GIT_NO_LAZY_FETCH="1", GIT_ALLOW_PROTOCOL="")
    for path in paths:
        try:
            data = subprocess.check_output(["git", "--no-replace-objects", "cat-file", "blob", f"{revision(name)}:{path}"],
                                           cwd=TOOLS, env=env)
        except (FileNotFoundError, subprocess.CalledProcessError):
            sys.exit(f"Rebuilding the Swift comparison needs {path} at {revision(name)} in local Git history")
        (folder / Path(path).name).write_bytes(data)


def swift_program(name, args, build):
    program = args.out / ("swift-" + name.replace("_", "-") + (".exe" if os.name == "nt" else ""))
    stamp = program.with_suffix(".sha256")
    if not args.built:
        with tempfile.TemporaryDirectory(dir=args.out) as folder:
            fresh = Path(folder) / program.name
            build(Path(folder), fresh)
            fresh.replace(program)
    if not program.is_file():
        sys.exit(f"Run without --built to build Swift from {revision(name)}")
    identity = f"{revision(name)} {hashlib.sha256(program.read_bytes()).hexdigest()}\n"
    if not args.built:
        stamp.write_text(identity)
    elif not stamp.is_file() or stamp.read_text() != identity:
        sys.exit(f"Unverified Swift program. Run without --built to rebuild from {revision(name)}")
    return program


def run(program, out, answer):
    with open(out / "commands.txt", "rb") as source, open(out / answer, "w", encoding="utf-8") as target:
        subprocess.run([program], stdin=source, stdout=target, check=True)


def recording_key(name, commands, sheet=b""):
    if name == "preview":
        if commands.count(sheet) != 1:
            sys.exit("Expected one sheet output command")
        commands = commands.replace(sheet, SHEET)
    return f"{revision(name)} {name} {hashlib.sha256(commands).hexdigest()}".encode()


def record(out, key, sheet, replies, png):
    if png:
        field = PNG_FIELD + sheet
        if replies.count(field) != 1 or replies.count(sheet) != 1:
            sys.exit("Expected one sheet path in the Swift png field")
        replies = replies.replace(field, PNG_FIELD + SHEET)
    payload = b"\n".join([key, png.hex().encode(), replies])
    (out / "recording.xz").write_bytes(lzma.compress(payload))


def replay(name, out, key, sheet=b""):
    fixture = Path(__file__).with_name(f"{name}.xz")
    stored, png, replies = lzma.decompress(fixture.read_bytes()).split(b"\n", 2)
    if stored != key:
        sys.exit("The generated commands do not match the recorded Swift comparison")
    expected = int(name == "preview")
    if bool(png) != expected or replies.count(SHEET) != expected or replies.count(PNG_FIELD + SHEET) != expected:
        sys.exit("Invalid sheet in the recorded Swift comparison")
    (out / "swift.txt").write_bytes(replies.replace(SHEET, sheet))
    return bytes.fromhex(png.decode())


def compare(name, args, lines, build):
    out = args.out
    groups = Counter(line.partition(" ")[0] for line in lines)
    unknown = set(groups).difference(GROUPS[name])
    if not lines:
        sys.exit("No commands to compare")
    if unknown:
        sys.exit(f"Commands with no Swift counterpart: {sorted(unknown)}")
    default = (args.seed, args.cases) == (SEED, CASES)
    if default and set(groups) != set(GROUPS[name]):
        sys.exit("Missing command groups in the default comparison")
    commands = ("\n".join(lines) + "\n").encode()
    (out / "commands.txt").write_bytes(commands)
    sheet = out / "sheet.png"
    path = str(sheet).encode().hex().encode()
    key = recording_key(name, commands, path)
    recorded = default and not args.record
    if recorded:
        png = replay(name, out, key, path)
    else:
        program = swift_program(name, args, build)
        if name == "preview":
            sheet.unlink(missing_ok=True)
        run(program, out, "swift.txt")
        png = sheet.read_bytes() if name == "preview" and sheet.is_file() else b""
    swift = read_replies(out, "swift", lines)
    if "?" in swift or "unknown" in swift:
        sys.exit("The Swift program did not recognize a command")
    replies = (out / "swift.txt").read_bytes()
    if name == "preview":
        if not png:
            sys.exit("Swift produced no sheet")
        (out / "swift-sheet.png").write_bytes(png)
        sheet.unlink(missing_ok=True)
    example = f"{name}_dump"
    if not args.built:
        subprocess.run(["cargo", "build", "--release", "--locked", "-j", os.environ.get("CARGO_BUILD_JOBS", "6"),
                        "--manifest-path", TOOLS / "Cargo.toml",
                        "--example", example, "--target-dir", out / "target"], check=True)
    run(out / "target/release/examples" / (example + (".exe" if os.name == "nt" else "")), out, "rust.txt")
    rust = read_replies(out, "rust", lines)
    if name == "preview" and (not sheet.is_file() or sheet.read_bytes() != png):
        sys.exit("The Rust sheet file differs from Swift")
    differ = [i for i, (a, b) in enumerate(zip(swift, rust)) if a != b]
    if not differ and replies != (out / "rust.txt").read_bytes():
        sys.exit("Reply line endings differ")
    print("Recorded" if recorded else "Live", f"Swift {revision(name)}, seed {args.seed}, cases {args.cases}")
    print(", ".join(f"{group} {count}" for group, count in groups.items()))
    print(f"{len(lines)} commands, {len(swift)} answers: {len(differ)} differ; lengths {len(swift)} {len(rust)}")
    for i in differ[:10]:
        print("command", lines[i][:400])
        print("swift  ", swift[i][:600])
        print("rust   ", rust[i][:600])
    if name == "preview" and any(lines[i].startswith("SY ") for i in differ):
        print("Check the Swift runtime for SY. Swift 6.2.3 on Linux accepts 0X8.8 (#6488). "
              "Swift 6.4.3 on Linux and Apple Swift 6.4.4 reject it.", file=sys.stderr)
    if args.record and not differ:
        record(out, key, path, replies, png)
    sys.exit(1 if differ else 0)
