import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

PROGRAM = "LoomDesktop"
WEBKIT = sys.platform == "linux" and shutil.which("pkg-config") is not None and subprocess.run(["pkg-config", "--atleast-version=2.40", "webkit2gtk-4.1"]).returncode == 0


def check(root: Path, env: dict[str, str], release: Path) -> None:
    desktop = root / "desktop"
    subprocess.run(["bash", desktop / "package.sh"], env=env, check=True)
    packaged = desktop / "dist" / PROGRAM / PROGRAM
    if packaged.read_bytes() != (release / PROGRAM).read_bytes():
        raise AssertionError(packaged)
    if packaged.with_name("loom-webkit").exists() != WEBKIT:
        raise AssertionError("loom-webkit")
    if packaged.with_name("Phosphor-license.txt").exists() == (sys.platform == "darwin"):
        raise AssertionError("Phosphor-license.txt")


def main() -> None:
    if sys.platform not in ("darwin", "linux"):
        sys.exit("This check supports macOS and Linux.")

    with tempfile.TemporaryDirectory() as work:
        root = Path(work).resolve()
        env = os.environ.copy()
        for key in (
            "CARGO_BUILD_TARGET",
            "CARGO_BUILD_TARGET_DIR",
            "CARGO_TARGET_DIR",
            "RUSTFLAGS",
        ):
            env.pop(key, None)
        env["CARGO_HOME"] = str(root / "cargo-home")
        env["CDPATH"] = "."
        for folder in ("desktop/demo", "desktop/fixtures", "gpui/src", "gpui/fonts", "gpui/symbols", "webkit/src"):
            (root / folder).mkdir(parents=True)
        for name in ("package.sh", "built-program.py"):
            shutil.copy(Path(__file__).resolve().parents[2] / name, root / "desktop")
        (root / "desktop/README.md").touch()
        (root / "gpui/fonts/license.txt").touch()
        (root / "gpui/fonts/flags-license.txt").touch()
        (root / "gpui/symbols/license.txt").touch()
        (root / "gpui/unicode-license.txt").touch()
        (root / "gpui/src/main.rs").write_text("fn main() {}\n")
        (root / "gpui/Cargo.toml").write_text(
            '[package]\nname = "loom-gpui"\nversion = "0.1.0"\nedition = "2024"\n'
            "[features]\ncapture = []\ndesktop-tools = []\npipewire-camera = []\n"
            '[[bin]]\nname = "LoomDesktop"\npath = "src/main.rs"\n'
        )
        (root / "webkit/src/main.rs").write_text("fn main() {}\n")
        (root / "webkit/Cargo.toml").write_text(
            '[package]\nname = "loom-webkit"\nversion = "0.1.0"\nedition = "2024"\n'
        )
        for crate in ("gpui", "webkit"):
            subprocess.run(
                ["cargo", "generate-lockfile", "--offline"],
                cwd=root / crate,
                env=env,
                check=True,
            )
        gpui = root / "gpui"
        default = gpui / "target/release"
        check(root, env, default)
        (default / PROGRAM).write_bytes(b"stale")
        for target in (str(root / "external target"), "relative target"):
            check(root, env | {"CARGO_TARGET_DIR": target}, gpui / target / "release")

        config = gpui / ".cargo/config.toml"
        config.parent.mkdir()
        config.write_text('[build]\ntarget-dir = "configured target"\n')
        output = gpui / "configured target"
        check(root, env, output / "release")
        (output / "release" / PROGRAM).write_bytes(b"stale")
        version = subprocess.check_output(["rustc", "-vV"], env=env, text=True)
        host = next(line.split()[1] for line in version.splitlines() if line.startswith("host: "))
        target_env = env | {"CARGO_BUILD_TARGET": host}
        check(root, target_env, output / host / "release")
        check(root, target_env, output / host / "release")


if __name__ == "__main__":
    main()
