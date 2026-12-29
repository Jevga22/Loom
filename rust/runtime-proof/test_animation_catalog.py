import errno
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from catalog_files import link_unavailable
from animation_catalog import prepare


class AnimationCatalogTests(unittest.TestCase):
    def test_flat_bundle_lookup_and_explicit_menu_use_the_same_art(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            menu = base / "tgs/menu"
            menu.mkdir(parents=True)
            (base / "lottie").mkdir()
            (menu / "action.tgs").write_bytes(b"menu")
            (base / "lottie/roll.tgs").write_bytes(b"roll")
            output = base / "out"
            prepare(base, output)
            self.assertEqual((output / "action.tgs").read_bytes(), b"menu")
            alias = output / "menu/action.tgs"
            self.assertEqual(alias.read_bytes(), b"menu")
            try:
                os.link(output / "action.tgs", base / "probe")
            except OSError as error:
                if not link_unavailable(error):
                    raise
                self.assertFalse(alias.samefile(output / "action.tgs"))
            else:
                self.assertTrue(alias.samefile(output / "action.tgs"))
            self.assertEqual((output / "roll.tgs").read_bytes(), b"roll")
            self.assertFalse((output / "menu/roll.tgs").exists())

    def test_menu_copy_is_independent_when_links_are_denied(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            menu = base / "tgs/menu"
            menu.mkdir(parents=True)
            (menu / "action.tgs").write_bytes(b"menu")
            output = base / "out"
            with patch("os.link", side_effect=PermissionError(errno.EACCES, "denied")):
                prepare(base, output)
            alias = output / "menu/action.tgs"
            self.assertEqual(alias.read_bytes(), b"menu")
            alias.write_bytes(b"changed")
            self.assertEqual((output / "action.tgs").read_bytes(), b"menu")

    def test_link_io_error_is_not_published(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            menu = base / "tgs/menu"
            menu.mkdir(parents=True)
            (menu / "action.tgs").write_bytes(b"menu")
            with patch("os.link", side_effect=OSError(errno.EIO, "disk error")):
                with self.assertRaises(OSError) as caught:
                    prepare(base, base / "out")
            self.assertEqual(caught.exception.errno, errno.EIO)
            self.assertEqual(list(base.iterdir()), [base / "tgs"])

    def test_conflicting_names_are_not_published(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            for name in ("tgs", "lottie"):
                (base / name).mkdir()
                (base / name / "motion.tgs").write_bytes(name.encode())
            with self.assertRaises(ValueError):
                prepare(base, base / "out")
            self.assertFalse((base / "out").exists())


if __name__ == "__main__":
    unittest.main()
