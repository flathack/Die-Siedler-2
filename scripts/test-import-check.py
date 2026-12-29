"""Negative controls use an isolated Git index and synthetic bytes."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

CHECK = Path(__file__).with_name("check-import.py").resolve()


class ImportCheck(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        self.dist = self.root / "web/dist"
        self.dist.mkdir(parents=True)
        (self.dist / "index.html").write_text("ok")

    def verify(self, error=None):
        result = subprocess.run([sys.executable, CHECK], cwd=self.root,
                                capture_output=True, text=True)
        if error:
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(error, result.stderr)
        else:
            self.assertEqual(result.returncode, 0, result.stderr)

    def test_index_differs_from_worktree(self):
        source = self.root / "sample"
        source.write_bytes(b"\x00/" + b"home/" + b"synthetic/test")
        subprocess.run(["git", "add", "sample"], cwd=self.root, check=True)
        source.write_text("ok")
        self.verify("lokaler Pfad")
        subprocess.run(["git", "add", "sample"], cwd=self.root, check=True)
        self.verify()

    def test_dist(self):
        for name, data, error in [
            ("nested/item.LsT", b"x", "Dateiendung"),
            ("item.bin", b"WORLD_V1.0", "Dateisignatur"),
            ("demo.wasm", b"\0asm" + b"C:" + b"\\Users\\synthetic", "lokaler Pfad"),
        ]:
            with self.subTest(name=name):
                path = self.dist / name
                path.parent.mkdir(exist_ok=True)
                path.write_bytes(data)
                self.verify(error)
                path.unlink()
        self.verify()


if __name__ == "__main__":
    unittest.main()
