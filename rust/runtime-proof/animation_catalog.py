"""Stage the app's bundled TGS names for LOOM_PROOF_SLOT_ROOT on both capture hosts."""

import argparse
import filecmp
from pathlib import Path
import shutil
import tempfile

from catalog_files import link_or_copy


def prepare(resources, destination):
    if destination.exists():
        raise ValueError("output already exists")
    resources = resources.resolve(strict=True)
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as temporary:
        root = Path(temporary) / "animations"
        menu = root / "menu"
        menu.mkdir(parents=True)
        for directory in (resources / "tgs", resources / "lottie"):
            for source in sorted(directory.rglob("*.tgs")):
                if not source.resolve(strict=True).is_relative_to(resources) or not source.is_file():
                    raise ValueError("animation outside the resource directory")
                target = root / source.name
                if target.exists():
                    if not filecmp.cmp(source, target, shallow=False):
                        raise ValueError(f"conflicting animation {source.name}")
                else:
                    shutil.copyfile(source, target)
                if source.parent == resources / "tgs/menu":
                    link_or_copy(target, menu / source.name)
        if not any(root.glob("*.tgs")):
            raise ValueError("no bundled animations")
        root.rename(destination)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("resources", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    prepare(args.resources, args.destination)


if __name__ == "__main__":
    main()
