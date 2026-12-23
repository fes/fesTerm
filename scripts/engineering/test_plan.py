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

    def test_clean_snapshot(self):
        from plan import git, require_clean
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            git(root, "init", "-q")
            git(root, "-c", "user.name=Test", "-c", "user.email=test@example.org",
                "commit", "-qm", "base", "--allow-empty")
            head = git(root, "rev-parse", "HEAD").decode().strip()
            require_clean(root, head)
            with self.assertRaises(SystemExit):
                require_clean(root, "wrong-head")
            (root / "dirty").touch()
            with self.assertRaises(SystemExit):
                require_clean(root, head)

    def test_navigation(self):
        from plan import routing_paths
        index = "docs/agent-navigation/ssh.md"
        self.assertEqual(routing_paths([index]), ["documentation"])
        self.assertEqual(routing_paths([index, "src/ssh.rs"]), ["src/ssh.rs"])
