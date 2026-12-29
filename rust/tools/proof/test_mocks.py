import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


def script(shell, batch):
    if os.name == 'nt':
        return '@echo off\n' + batch + '\n'
    return '#!/bin/sh\n' + shell + '\n'


class MockProofTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.folder = Path(temporary.name)

    def compare(self, left, right, count):
        programs = []
        for name, body in [('swift', left), ('rust', right)]:
            program = self.folder / (name + '.cmd' if os.name == 'nt' else name)
            program.write_text(body)
            program.chmod(0o755)
            programs.append(program)
        result = subprocess.run(
            [sys.executable, '-B', Path(__file__).with_name('mocks.py'), *programs],
            capture_output=True, text=True, timeout=30,
        )
        self.assertEqual(result.returncode, int(count != 10), result.stdout + result.stderr)
        self.assertEqual(result.stdout.splitlines()[-1], f'{count}/10 equal mock transcripts')
        self.assertEqual(result.stderr, '')

    def test_equal_success(self):
        same = script('printf same', 'echo same')
        self.compare(same, same, 10)

    def test_different_output(self):
        for left, right in [
            (script('printf left', 'echo left'), script('printf right', 'echo right')),
            (script('printf same', 'echo same'), script('printf same; printf warning >&2', 'echo same\necho warning >&2')),
        ]:
            with self.subTest(left=left, right=right):
                self.compare(left, right, 0)

    def test_equal_failure(self):
        failed = script('printf failed >&2; exit 1', 'echo failed >&2\nexit /b 1')
        self.compare(failed, failed, 0)

    def test_one_side_failure(self):
        success = script('exit 0', 'exit /b 0')
        failure = script('exit 1', 'exit /b 1')
        for left, right in [(success, failure), (failure, success)]:
            with self.subTest(left=left, right=right):
                self.compare(left, right, 0)

    def test_partial_failure(self):
        body = script(
            'for arg in "$@"; do if [ "$arg" = --json ]; then exit 1; fi; done',
            'if "%~3"=="--json" exit /b 1\nif "%~5"=="--json" exit /b 1\nexit /b 0',
        )
        self.compare(body, body, 5)


if __name__ == '__main__':
    unittest.main()
