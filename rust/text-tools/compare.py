import argparse
import concurrent.futures
import json
import os
import platform
import random
import re
import shutil
import subprocess
import sys
import unicodedata
from pathlib import Path

parser = argparse.ArgumentParser(description="Compare the Rust and Swift text tools: the same places, texts and bits of every number.")
parser.add_argument("out", type=Path, help="directory for build products and the Swift reference driver")
parser.add_argument("tools", nargs="*", help="links, markdown, changes, or nothing for all")
parser.add_argument("--cases", type=int, default=60_000, help="random inputs for each tool")
parser.add_argument("--built", action="store_true", help="use the two programs of an earlier run")
parser.add_argument("--seed", type=int, default=3953)
args = parser.parse_args()
out = args.out.resolve()
out.mkdir(parents=True, exist_ok=True)
crate = Path(__file__).resolve().parent
repo = crate.parents[1]
core = repo / "Sources/LoomCore"
suffix = ".exe" if os.name == "nt" else ""
swift_program = out / f"swift-reference{suffix}"
rust_program = out / "target/release/examples" / f"compare{suffix}"
rng = random.Random(args.seed)
swift_reference_commit = "1ffcb43a2"


def build():
    shutil.copy(crate / "compare.swift", out / "main.swift")
    originals = ("LinkScanner.swift", "Markdown.swift", "MarkdownMarks.swift", "TextMorphDiff.swift")
    for name in originals:
        source = subprocess.check_output(["git", "show", f"{swift_reference_commit}:Sources/LoomCore/{name}"], cwd=repo)
        (out / name).write_bytes(source)
    swiftc = [os.environ.get("SWIFTC", "swiftc"), "-O", "-wmo", "-suppress-warnings", "-package-name", "loom", "-module-cache-path", out / "modules"]
    subprocess.run([*swiftc, *originals, core / "ExactEdits.swift", "main.swift", "-o", swift_program], check=True, cwd=out)
    subprocess.run(["cargo", "build", "--release", "--locked", "-j", "4", "--manifest-path", crate / "Cargo.toml", "--example", "compare"],
                   env=dict(os.environ, CARGO_TARGET_DIR=str(out / "target")), check=True)


def results(lines):
    if not lines:
        return ()
    text = "\n".join(lines) + "\n"

    def answers(program):
        run = subprocess.run([program], input=text, text=True, capture_output=True)
        if run.returncode or run.stdout.count("\n") != len(lines):
            raise SystemExit(f"{program.name} stopped after {run.stdout.count(chr(10))} of {len(lines)} inputs: {run.stderr[-2000:]}")
        return run.stdout.splitlines()
    with concurrent.futures.ThreadPoolExecutor() as pool:
        return zip(lines, *pool.map(answers, (swift_program, rust_program)))


def compare(name, lines):
    lines = list(dict.fromkeys(lines))
    filled = 0
    for line, swift, rust in results(lines):
        if swift != rust:
            raise SystemExit(f"{name} differs\ninput {line}\nswift {swift}\nrust  {rust}")
        filled += any(character.isdigit() for character in swift)
    print(f"{name}: {len(lines)} inputs, {filled} with a result, zero differences", flush=True)


def utf16(text):
    if isinstance(text, str):
        return text.encode("utf-16-be").hex()
    return "".join(f"{unit:04x}" for unit in text)


def utf8(text):
    return text.encode().hex()


def units_of(text):
    data = text.encode("utf-16-be")
    return [data[i] << 8 | data[i + 1] for i in range(0, len(data), 2)]


joined_until_unicode_17 = {"\U00011A3A"}


def scalars():
    return [chr(value) for value in range(0x110000) if not 0xD800 <= value < 0xE000]


def is_newer_in_macos_26(character):
    return (sys.platform == "darwin" and int(platform.mac_ver()[0].split(".")[0]) >= 26
            and (unicodedata.category(character)[0] == "S" or re.match("[\U000105C0-\U000105F3\U00011A3A\U00011B61\U00011B65\U00011B67\U00018D09-\U00018D1E]", character)))


def unknown(name, lines_for):
    def differing(groups):
        pairs = [(group, line) for group in groups for line in lines_for(group)]
        return list(dict.fromkeys(group for (group, _), (_, swift, rust) in zip(pairs, results([line for _, line in pairs])) if swift != rust))
    everything = "".join(scalars())
    blocks = differing([everything[start:start + 256] for start in range(0, len(everything), 256)])
    found = {"new": set()} if sys.platform == "darwin" else {"new": set(), "joined": set()}
    characters = differing([character for block in blocks for character in block])
    for character, (_, age, kind) in zip(characters, results([f"kind {ord(character):x}" for character in characters]) if characters else []):
        kind = "new" if character in joined_until_unicode_17 or is_newer_in_macos_26(character) else age if age in found else kind
        if kind not in found:
            raise SystemExit(f"{name} differ for U+{ord(character):04X}, which this Swift knows")
        found[kind].add(character)
    print(f"{name}: all {len(everything)}, left out: {', '.join(f'{len(characters)} {kind}' for kind, characters in found.items())}", flush=True)
    if len(found["new"]) > 20_000:
        raise SystemExit(f"{name} differ for too many characters")
    return found["new"], found.get("joined", set())


def test_strings():
    with (crate / "test-strings.jsonl").open(encoding="utf-8") as file:
        found = [json.loads(line) for line in file]
    if len(found) < 1000:
        raise SystemExit("Expected the texts of the Swift tests")
    return list(dict.fromkeys(found))


def mixed(parts, longest, skip):
    text = "".join(rng.choice(parts) for _ in range(rng.randrange(1, longest)))
    if rng.random() < 0.3:
        place = rng.randrange(len(text) + 1)
        text = text[:place] + rng.choice(everyday if rng.random() < 0.7 else anything) + text[place:]
    return "".join(character for character in text if character not in skip)


def damaged(text):
    units = units_of(text)
    for _ in range(rng.randrange(1, 4)):
        if units:
            place = rng.randrange(len(units))
            units[place:place + rng.randrange(2)] = [rng.choice([0xD800, 0xDBFF, 0xDC00, 0xDFFF, 0xD83D, 0xDC4D, 0, 0xFFFF, rng.randrange(65536)])] * rng.randrange(2)
    return units


def link_lines():
    skip, _ = unknown("characters in links", lambda text: ["links " + utf16(" ".join(
        f"a{c}b.com {c}.com a{c}.com x@{c}a.com {c}@a.com a{c}{c}1.рф https://{c} mailto:{c}@a.com a.com{c} a.com/{c}" for c in text))])
    parts = ["https://example.com/a", "t.me/durov", "person@example.com", "пример.рф", "http://", "https://", "HTTPS://", "ftp://", "tg://", "x://", "://", "mailto:", "MailTo:", "www.", "WWW.", "a", "b1", "example", "Example", ".com", ".COM", ".Com",
             ".org", ".рф", ".भारत", ".ไทย", ".مصر", ".unknown", ".pdf", ".de", ".", ".", "..", "@", "@", ":", ":8080", ":123456", ":1234567", "/", "/path", "?q=1", "#x", "-", "_", "+", "%20", "&", "'",
             "(", ")", "[", "]", "{", "}", ",", ";", "!", "…", "’", " ", "\n", "\u00A0", "\u200B", "\u200D", "<", ">", "\"", "«", "»", "`", "пример", "ü", "u\u0308", "\u0301", "か\u3099", "例え", "日本語",
             "𐓘𐓻", "मराठी", "\u0903", "ไทย", "שלום", "مثال", "\u061F", "\u0964", "\u05C3", "한국", "👍", "🏽", "👨\u200D👩", "🇺🇦", "\uFE0F", "0", "٣", "१", "𝟘", "ß", "ﬁ", "\u034F", "\u2028", "\u3000", "。", "."]
    texts = [text for text in test_strings() if not skip.intersection(text)]
    texts += [mixed(parts, 14, skip) for _ in range(args.cases)] + [mixed(texts, 4, skip) for _ in range(args.cases // 4)]
    texts += ["a." * 5000, "a@" * 5000, "a+" * 5000 + "@", "a例" * 5000 + ".com", "(" * 5000 + "https://a.com/" + "(" * 5000 + ")" * 5000, "https://a.com/" * 2000, "mailto:(" * 2000, "mailto:a@b.com," * 2000]
    skipped = {ord(character) for character in skip}
    broken = [units for units in (damaged(text) for text in texts[:args.cases // 2]) if not skipped.intersection(units)]
    for units in [utf16(text) for text in texts] + [utf16(units) for units in broken]:
        yield "links " + units
        length = len(units) // 4
        if length < 200:
            start = rng.randrange(length + 1)
            yield f"tail {start} {rng.randrange(start, length + 1)} {units}"


def markdown_lines():
    skip, joined = unknown("characters in Markdown", lambda text: [
        "needs " + ",".join(utf8(piece) for c in text for piece in (f"**{c}", f"{c}**")),
        "markdown 1 " + utf8("".join(f"**{c}a** [{c}](b{c}) *[*{c}](x)" for c in text))])
    beside = re.compile("[*][" + "".join(joined) + "]|[" + "".join(joined) + "][*]") if joined else re.compile("(?!)")
    parts = ["**", "**", "**", "*", "***", "[", "]", "](", "](u)", "[b](u)", "[b](u)", "[a **b** c](v)", "[**](w)", "[a](b(c)d)", "[a](b(c d)", "[a](<b c>)", "[a](<b> \"t\")", "[a](b 't')", "[a](b (t))",
             "(", ")", "((", "\\", "\\", "\\*", "\\[", "\\]", "\\)", "<", ">", "\"", "'", " ", " ", "\n", "\t", "\r\n", "\v", "`", "`", "a", "b", "text", "привет", "é", "e\u0301", "\u0301", "\uFE0F\u20E3", "\u200D",
             "👍🏽", "👩\u200D💻", "🇺🇦", "שלום", "مرحبا", "नि", "\u0903", "\u0E33", "\u0600", "\u200C", "한국", "日本", "\0", "https://a.com/caf\u00E9", "https://a.com/cafe\u0301"]
    texts = [text for text in test_strings() if not skip.intersection(text)]
    texts += [mixed(parts, 16, skip) for _ in range(args.cases)] + [mixed(texts, 4, skip) for _ in range(args.cases // 4)]
    texts = [text for text in texts if not beside.search(text)]
    many = 3000
    texts += [part * many for part in ("[", "**", "***\u0301", "\\", "[](a(b)", "[](a\\(", "[](a \"", "[](<a", "[](", "**a", "[a](b) ", "*[*a](b)")] + ["[" * many + "](a)" * many, "[](" + "(" * many + ")" * many + ")"]
    for text in texts:
        data = utf8(text)
        yield f"markdown 1 {data}"
        yield f"{rng.choice(['markdown 0', 'runs 0', 'runs 1'])} {data}"
        if "`" in text:
            spans = [(len(text[:match.start()].encode("utf-16-be")) // 2, len(text[:match.end()].encode("utf-16-be")) // 2) for match in re.finditer("(`+)[^`]+?\\1(?!`)", text)]
            yield f"spans {','.join(f'{start}-{end}' for start, end in spans)} {utf16(text)}"
    for _ in range(args.cases // 6):
        values = [mixed(parts, 6, skip) for _ in range(rng.randrange(1, 5))]
        text = "".join(rng.choice([chr(0xE000 + rng.randrange(5)), rng.choice(parts), "**\uE000**", "[\uE001](x)", "\u0301", "\u200D"]) for _ in range(rng.randrange(1, 12)))
        if not beside.search(text):
            yield f"template {','.join(map(utf8, values))} {utf8(text)} {rng.randrange(2)}"
    for length in (399_999, 400_000, 400_001):
        yield f"template {utf8('👍' * 100_000)},{utf8('a' * (length - 200_000))},{utf8('b' * 9)} {utf8('**' + chr(0xE000) + '**' + chr(0xE001) + '[c' + chr(0xE002) + '](x)' + chr(0xE000) * 2)} 1"


def changed(text):
    known = re.split("( )", text)
    words = known[:]
    for _ in range(rng.randrange(1, 4)):
        place = rng.randrange(len(words) + 1)
        words[place:place + rng.randrange(3)] = [rng.choice(known)] * rng.randrange(3)
    units = units_of("".join(words))
    if units and rng.random() < 0.5:
        place = rng.randrange(len(units))
        units[place:place + rng.randrange(3)] = units[rng.randrange(len(units)):][:rng.randrange(3)]
    return units


joined_by_macos = set() if sys.platform == "darwin" else {*"\u200D\u0BCD\u06DD\u070F\u08E2\U000110BD\U000110CD", *map(chr, range(0x600, 0x606)), *map(chr, range(0xF860, 0xF900))}


def as_stored(units):
    return utf16(units if sys.platform == "darwin" else bytes.fromhex(utf16(units)).decode("utf-16-be", "replace"))


def overlap(letters):
    places = [tuple(map(int, letter[:-1].split("+"))) for letter in letters.split(",") if letter]
    return any(start + count > after for (start, count), (after, _) in zip(places, places[1:]))


def overlapping(texts):
    found = set()
    for line, swift, rust in results([f"clusters 0 {len(text) // 4} {text}" for text in texts]) if sys.platform != "darwin" else []:
        if overlap(rust):
            found.add(line.split()[-1])
        elif swift != rust:
            raise SystemExit(f"letters differ\ninput {line}\nswift {swift}\nrust  {rust}")
    print(f"changing text: {len(found)} of {len(texts)} texts left out, their letters overlap on macOS only", flush=True)
    return found


def change_lines():
    beside = "a{0} {0}a "
    if sys.platform == "darwin":
        beside += "{0}\u200D👩 👩\u200C{0} 👩{0}\u200D👩 {0}👩 \u0915\u094D{0} {0}\u094D\u0915 \u0915{0}\u0915 \u1100{0}\u1161 "
    skip, _ = unknown("characters in changing text", lambda text: [
        "clusters 0 {} {}".format(len(units), utf16(units)) for units in [units_of("".join(beside.format(c) for c in text))]]
        + ["pairs " + utf16("".join(f"{c}. " for c in text)) + " " + utf16("".join(f"{unicodedata.normalize('NFD', c)}. " for c in text))])
    skip |= joined_by_macos
    hard = ["\u0301", "\u0323", "\u0903", "\u094D", "\u0915", "\u09CD", "\u034F", "\u200D", "\u200D", "\u200C", "\uFE0F", "\u20E3", "\u1100", "\u1161", "\u11A5", "\u11A8", "\u11FF", "가", "각", "\uF860", "\uF861", "\uF862",
            "\uF867", "\uF86B", "\uF86C", "\uF870", "\uF884", "\uFF9E", "\u0600", "𑂽", "👩", "💻", "❤", "🏽", "🏴", "🇺", "🇦", "🇺🇦", "\U000E0067", "\U000E007F", "\u108F", "\u103D", "\u0E33", "𠀀", "𑁆", "Ⓐ", "\u2160", "𝅥", "\0", "\r\n",
            "\u00AD", "\u200B", "\u2028", "\u00A0", "\u3000", "𖵨", "𖵨", "é", "e\u0301", "ệ", "e\u0323\u0302", "e\u0302\u0323", "Å", "\u212B", "日", "本", "ש", "ع"]
    plain = ["a", "b", "ab", "word", "Word", "1", "23", "да", "нет", "ё", ".", ",", "-", " ", " ", " ", " ", "\n", "the message ", "arrives late ", "* "]
    texts = [text for text in test_strings() if not skip.intersection(text)]
    texts += [mixed(rng.choice([plain, hard, plain + hard]), rng.choice([6, 14, 60]), skip) for _ in range(args.cases)]
    texts += [mixed(plain, 400, skip) for _ in range(args.cases // 100)]
    changes = []
    for text in texts:
        units = units_of(text) if rng.random() < 0.9 else damaged(text)
        other = changed(text) if rng.random() < 0.8 else units_of(rng.choice(texts))
        together = "".join(bytes.fromhex(utf16(part)).decode("utf-16-be", "replace") for part in (units, other))
        if not skip.intersection(together) and not skip.intersection(map(chr, units + other)):
            changes.append((as_stored(units), as_stored(other)))
    for part in ("\u0301", "\u200D", "\u200C", "\u0600", "\u0915\u094D", "\u1100", "\uF860", "\uF86C", "👩\u200D", "👩\u200C", "a ", "a", "\u0E33", "\u0344", "\u0323\u0301"):
        if not skip.intersection(part):
            changes += [(utf16(part * 2000), utf16(new)) for new in (part * 1000 + "x" + part * 1000, "y" + part * 2000)]
    apart = overlapping(list(dict.fromkeys(text for pair in changes for text in pair)))
    for old, new in changes:
        if old in apart or new in apart:
            continue
        yield f"pairs {old} {new}"
        yield f"window {rng.randrange(2)} {old} {new}"
        length = len(old) // 4
        start = rng.randrange(length + 1)
        count = rng.randrange(length - start + 1)
        yield f"clusters {start} {count} {old}"
        if length < 200:
            first = rng.randrange(len(new) // 4 + 1)
            yield f"part {old} {new} {start},{start + count},{first},{rng.randrange(first, len(new) // 4 + 1)}"
            yield f"space {old}"


if not args.built:
    build()
everyday = [chr(value) for value in range(0x20, 0x3100)] + list("👍🏽🇺🇦👩💻")
anything = scalars()
tools = {"links": link_lines, "markdown": markdown_lines, "changes": change_lines}
for name in args.tools or tools:
    compare(name, tools[name]())
