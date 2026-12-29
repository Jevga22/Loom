import os
from pathlib import Path
import subprocess
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("run.sh")


@unittest.skipUnless(os.name == "posix", "requires POSIX shell")
class TargetDirTests(unittest.TestCase):
    def run_bench(self, use_relative):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            root = directory / "checkout"
            outside = directory / "outside"
            tools = directory / "tools"
            bench = root / "Benchmarks" / "LoomCheckBench"
            for path in (outside, tools, bench):
                path.mkdir(parents=True)
            script = bench / "run.sh"
            script.write_bytes(SCRIPT.read_bytes())
            cargo = tools / "cargo"
            cargo.write_text(
                '#!/bin/sh\nset -eu\n'
                'mkdir -p "$CARGO_TARGET_DIR/release"\n'
                'printf "#!/bin/sh\\nexit 0\\n" > "$CARGO_TARGET_DIR/release/loomc"\n'
                'chmod +x "$CARGO_TARGET_DIR/release/loomc"\n'
            )
            valgrind = tools / "valgrind"
            valgrind.write_text(
                '#!/bin/sh\nset -eu\nout=${2#--callgrind-out-file=}\n'
                'shift 2\n"$@"\nprintf "summary: 5\\n" > "$out"\n'
            )
            for tool in (cargo, valgrind):
                tool.chmod(0o755)
            environment = dict(os.environ, PATH=str(tools) + os.pathsep + os.environ["PATH"],
                               CARGO_TARGET_DIR="target" if use_relative else str(outside / "target"))
            result = subprocess.run(["sh", script], cwd=outside, env=environment,
                                    capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, "compile 50 instructions\ncheck 50 instructions\n")

    def test_relative_target_directory_from_outside_checkout(self):
        self.run_bench(True)

    def test_absolute_target_directory_from_outside_checkout(self):
        self.run_bench(False)


if __name__ == "__main__":
    unittest.main()
