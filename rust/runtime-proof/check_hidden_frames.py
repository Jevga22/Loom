from pathlib import Path
import subprocess
import sys
import tempfile

from replay import compare, host_environment, prepare


def check(recorder, session, source, path, *, toggled, clears):
    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp)
        page = folder / "hidden.loom"
        bundle = folder / "bundle"
        page.write_text("state off = false\n" + source)
        page.with_suffix(".test.loom").write_text('''test "hide and show" {
    set(off: true)
    set(off: false)
}
''')
        subprocess.run([recorder, "prepare", page, bundle], check=True)
        reference = subprocess.run([recorder, "record", bundle], check=True, capture_output=True)
        if b"ASSERT " in reference.stderr:
            raise ValueError(reference.stderr.decode())
        frames = []
        flags = {}
        for line in reference.stdout.decode().splitlines():
            _, node, key, value = line.split("\t", 3)
            if node == path and key == "frame":
                frames.append(value)
            if key == "hidden":
                flags.setdefault(node, []).append(value)
        if flags[toggled][-3:] != ["f", "t", "f"]:
            raise ValueError((source, toggled, flags))
        if path != toggled and flags[path][-3:] != ["f", "f", "f"]:
            raise ValueError((source, path, flags))
        empty = "[" + ",".join(["d0000000000000000"] * 4) + "]"
        shown, hidden, restored = frames[-3:]
        if shown == empty or hidden != (empty if clears else shown) or restored != shown:
            raise ValueError((source, path, frames))

        result = dict(page=str(page), bundle=str(bundle))
        prepare(recorder, result, folder, folder / "telegram/profile")
        compare(session, folder, result, host_environment(recorder, bundle, folder))
        if not result["same"] or result["steps"] != int((bundle / "steps").read_text()):
            raise ValueError((source, result))


if __name__ == "__main__":
    recorder, session = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
    check(recorder, session, "Spacer().hidden(off)", "@0", toggled="@0", clears=True)
    check(recorder, session, """ViewThatFits {
    Rect().frame(width: 40, height: 20).hidden(off)
    Rect().frame(width: 12, height: 8)
}""", "@0.0", toggled="@0.0", clears=False)
    check(recorder, session, """VStack {
    Rect().frame(width: 40, height: 20)
}.hidden(off)""", "@0.0", toggled="@0", clears=False)
