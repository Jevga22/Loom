import argparse
import json
from pathlib import Path
import subprocess
import tempfile


def compare(swift,rust,profile):
    options = [
        [], ["--prelude","skin.loom"], ["--library","extra.json"],
        ["--profile","base"], ["--profile","base","--prelude","skin.loom"],
        ["--profile","base","--library","extra.json","--prelude","skin.loom"],
        ["--profile","base","--library","extra.json","--library","extra.json"],
        ["--prelude","missing.loom"], ["--prelude","missing.loom","--json"],
        ["--profile","base","--profile","missing","--prelude","skin.loom","--prelude","missing.loom"],
        ["--host-prelude","--repo",".","--json"], ["--library","extra.json","--library"]
    ]
    if profile:
        options.extend([["--profile",profile],["--profile",profile,"--prelude","skin.loom","--library","extra.json"]])
    cases = [["result", *args] for args in options]
    cases.extend([[], ["--json"], ["--drive"], ["--profile","base","result"], ["--host-prelude","result"]])

    manifest = ("profile.json",)
    library = ("libraries/shop.json",)
    prelude = ("prelude.loom",)
    profile_files = manifest + prelude + ("reference.loom", "docs/shop.md", "contracts.json")
    required = {
        ("result",): manifest,
        ("result", "--prelude", "skin.loom"): manifest + prelude,
        ("result", "--library", "extra.json"): manifest + library,
        ("result", "--profile", "base"): profile_files,
        ("result", "--profile", "base", "--prelude", "skin.loom"): profile_files,
        ("result", "--profile", "base", "--library", "extra.json", "--prelude", "skin.loom"): profile_files + library,
        ("result", "--profile", "base", "--library", "extra.json", "--library", "extra.json"): profile_files + library,
    }

    def run(program,args):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            base=root/"base"
            base.mkdir()
            (base/"profile.json").write_text(json.dumps(dict(name="Shop",prelude="main.loom",libraries=[],docs={"shop":"guide.md"},
                                                         contracts="catalog.json",referencePrelude="main.loom")))
            (base/"main.loom").write_text('component Action() { Text("A") }')
            (base/"guide.md").write_text("# Test\n\nSample.\n")
            (base/"catalog.json").write_text(json.dumps(dict(version=1,contracts={"Primary":dict(component="Action",family="test",
                version=1,summary="",parameters=[],sample="",events={"open":[0]})})))
            (root/"skin.loom").write_text('component Action() { Text("B") }')
            (root/"extra.json").write_text(json.dumps(dict(name="shop",summary="Shop",functions=[
                dict(name="shop.price",summary="Price",parameters=["item"],parameterDetails=[dict(name="item",type="string",nullable=True)],
                     returnType="string",optional=1,kind="pure",access="user",examples=["a","b"])])))
            result=[]
            for _ in range(2):
                p=subprocess.run([program,"export-profile",*args],cwd=root,capture_output=True,timeout=60)
                out=root/"result"
                files={f.relative_to(out).as_posix():f.read_bytes() if f.is_file() else None for f in out.rglob("*")}
                result.append((p.returncode,p.stdout,p.stderr,files))
            return result

    equal=total=files=0
    for args in cases:
        for a,b in zip(run(swift,args),run(rust,args)):
            total+=1
            expected = required.get(tuple(args))
            complete = expected is None or all(r[0] == 0 and all(r[-1].get(name) for name in expected) for r in (a, b))
            if a==b and complete:
                equal+=1
                files+=sum(v is not None for v in a[-1].values())
            elif a==b:
                print(args, "required export unsuccessful or incomplete")
            else:
                print(args,a[:3],b[:3],sorted(k for k in set(a[-1])|set(b[-1]) if a[-1].get(k)!=b[-1].get(k))[:8])
    print(f"{equal}/{total} identical export-profile results, including {files} file comparisons")
    return equal==total


if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("swift")
    p.add_argument("rust")
    p.add_argument("profile",nargs="?")
    raise SystemExit(not compare(**vars(p.parse_args())))
