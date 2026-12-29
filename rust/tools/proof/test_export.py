import contextlib
import io
import subprocess
import unittest
from unittest.mock import patch

import export


class ExportProofTests(unittest.TestCase):
    def compare(self, runner):
        text = io.StringIO()
        with patch.object(export.subprocess, "run", side_effect=runner), contextlib.redirect_stdout(text):
            same = export.compare("swift", "rust", None)
        return same, text.getvalue()

    def full(self, cmd, cwd, capture_output, timeout, missing=None, different=False, repeated_failure=False):
        args = cmd[2:]
        if not args or args[0] != "result":
            return subprocess.CompletedProcess(cmd, 1, b"", b"invalid arguments\n")
        flags = args[1:]
        valid = (
            [],
            ["--prelude", "skin.loom"],
            ["--library", "extra.json"],
            ["--profile", "base"],
            ["--profile", "base", "--prelude", "skin.loom"],
            ["--profile", "base", "--library", "extra.json", "--prelude", "skin.loom"],
            ["--profile", "base", "--library", "extra.json", "--library", "extra.json"],
        )
        if flags not in valid:
            return subprocess.CompletedProcess(cmd, 1, b"", b"invalid arguments\n")
        root = cwd / "result"
        if repeated_failure and (root / "profile.json").exists():
            return subprocess.CompletedProcess(cmd, 1, b"", b"second export failed\n")
        files = {"profile.json": b'{"name":"Loom","libraries":[]}'}
        if "--profile" in flags:
            files.update({"prelude.loom": b"Main", "reference.loom": b"Main",
                          "docs/shop.md": b"Guide", "contracts.json": b"{}"})
        if "--prelude" in flags:
            files["prelude.loom"] = b"Skin"
        if "--library" in flags:
            files["libraries/shop.json"] = b"{}"
            if different and cmd[0] == "rust":
                files["libraries/shop.json"] = b'{"different":true}'
        for name, content in files.items():
            if name != missing:
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(content)
        return subprocess.CompletedProcess(cmd, 0, b"exported\n", b"")

    def test_equal_failed_commands_are_not_export_proof(self):
        for status in (1, 7):
            with self.subTest(status=status):
                def fail(cmd, **kwargs):
                    return subprocess.CompletedProcess(cmd, status, b"", b"unavailable\n")
                same, report = self.compare(fail)
                self.assertFalse(same, report)
                self.assertIn("0 file comparisons", report)

    def test_equal_success_without_payload_is_not_export_proof(self):
        def empty(cmd, **kwargs):
            return subprocess.CompletedProcess(cmd, 0, b"exported\n", b"")
        self.assertFalse(self.compare(empty)[0])

    def test_positive_exports_and_matching_refusals_still_pass(self):
        same, report = self.compare(self.full)
        self.assertTrue(same, report)
        self.assertIn("34/34 identical", report)
        self.assertIn("file comparisons", report)

    def test_equal_missing_profile_payload_is_not_export_proof(self):
        for missing in ("profile.json", "docs/shop.md", "libraries/shop.json"):
            with self.subTest(missing=missing):
                same, report = self.compare(lambda *a, **k: self.full(*a, **k, missing=missing))
                self.assertFalse(same, report)
                self.assertIn("required export unsuccessful or incomplete", report)

    def test_second_export_failure_cannot_reuse_first_result(self):
        self.assertFalse(self.compare(lambda *a, **k: self.full(*a, **k, repeated_failure=True))[0])

    def test_differing_payload_remains_a_failure(self):
        self.assertFalse(self.compare(lambda *a, **k: self.full(*a, **k, different=True))[0])


if __name__ == "__main__":
    unittest.main()
