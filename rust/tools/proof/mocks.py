import argparse
import json
import shutil
import tempfile
from pathlib import Path
from test_suite import run


def cases(folder):
    fixtures = Path(__file__).resolve().parents[2] / 'cli/tests/fixtures/async_clock'
    for name in ('status', 'picker', 'toast', 'load'):
        directory = folder / name
        shutil.copytree(fixtures / name, directory)
        library = directory / "api.json"
        yield [directory] + (["--library", library] if library.exists() else [])
    directory = folder / 'mixed'
    directory.mkdir()
    library = directory / 'mixed.libraries.json'
    library.write_text(json.dumps(dict(name="api", summary="Testing", functions=[
        dict(name="api." + name, kind=kind, parameters=params, optional=0, access="public", summary="Test")
        for name, kind, params in [('title', 'pure', ['id']), ('load', 'source', []), ('open', 'action', ['event'])]
    ])))
    main = directory / 'mixed.loom'
    main.write_text('''import api
state label = "initial" from api.load()
state picked = ""
on choose(value) { picked = value }
on open() { api.open("choose") }
Text(api.title(label)).id("title")
''')
    main.with_suffix('.mock.json').write_text(json.dumps(dict(libraries={
        "api.load": dict(value="a", publish=[dict(value="b", delayMs=50)]),
        "api.title": dict(byArgument={"a": "First", "b": "Second"}),
        "api.open": dict(reply=dict(handler="$event", args=["one"], delayMs=1),
                         replies=[dict(handler="choose", args=["two"], delayMs=2)])
    })))
    main.with_suffix('.test.loom').write_text('''test "publish" {
    expect(label == "a")
    expect(element("title").text == "First")
    advance(49)
    expect(label == "a")
    advance(1)
    expect(label == "b")
    expect(element("title").text == "Second")
    expectCall("api.load")
}
test "handler replies" {
    handle("open")
    expect(picked == "")
    advance(1)
    expect(picked == "one")
    advance(1)
    expect(picked == "two")
}
''')
    yield [main]


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("swift")
    parser.add_argument("rust")
    opts = parser.parse_args()
    equal = total = 0
    with tempfile.TemporaryDirectory() as tmp:
        for args in cases(Path(tmp).resolve()):
            for flags in [[], ["--json"]]:
                a, b = [run(binary, args + flags) for binary in (opts.swift, opts.rust)]
                total += 1
                matched = a[0] == b[0] == 0 and a == b
                equal += matched
                if not matched:
                    print(args[0], str(a)[:500], str(b)[:500])
    print(f"{equal}/{total} equal mock transcripts")
    raise SystemExit(equal != total)
