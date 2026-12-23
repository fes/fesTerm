import subprocess
import tempfile
import unittest
from pathlib import Path
from plan import changes, evaluate


class Tests(unittest.TestCase):
    def test_digest(self):
        with self.assertRaises(ValueError):
            evaluate(b"untrusted", {})

    def test_rename(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)

            def git(*args):
                subprocess.run(["git", "-c", "user.name=Test", "-c",
                                "user.email=test@example.org", *args], cwd=root, check=True)

            git("init", "-q")
            (root / "auth.rs").write_text("a")
            git("add", ".")
            git("commit", "-qm", "base")
            git("mv", "auth.rs", "file name.rs")
            git("commit", "-qm", "move")
            self.assertCountEqual(changes(root, "HEAD^")[2], ["auth.rs", "file name.rs"])
