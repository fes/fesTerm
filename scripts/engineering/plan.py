"""Print advisory review needs for committed changes. Never authorizes merge."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

PIN = "34731cd853c7a986cf848c035993df0be74a93f5"
DIGEST = "daa23853bff579b5a9d59ee1aa7edc215168e37ba32e56ce1c70c8a575d123ef"
ROOT = Path(__file__).resolve().parents[2]


def git(root, *args):
    return subprocess.check_output(["git", "-C", str(root), *args])


def changes(root, base):
    target = git(root, "rev-parse", "--verify", "--end-of-options",
                 base + "^{commit}").decode().strip()
    head = git(root, "rev-parse", "HEAD").decode().strip()
    start = git(root, "merge-base", target, head).decode().strip()
    raw = git(root, "diff", "--no-ext-diff", "--ignore-submodules=none",
              "--no-renames", "--name-only", "-z", start, head, "--")
    return start, head, [p.decode() for p in raw.split(b"\0") if p]


def require_clean(root, head):
    if (git(root, "status", "--porcelain", "--ignore-submodules=none", "-uall")
            or git(root, "rev-parse", "HEAD").decode().strip() != head):
        raise SystemExit("Traceability requires a clean checkout at the reported HEAD")


def routing_paths(paths):
    # Generated indexes describe unrelated domains. Retain the complete diff in JSON.
    return [p for p in paths if not p.startswith("docs/agent-navigation/")] or ["documentation"]


def evaluate(engine, change):
    if hashlib.sha256(engine).hexdigest() != DIGEST:
        raise ValueError("engine digest mismatch")
    change = dict(change, paths=routing_paths(change["paths"]))
    profile = Path(__file__).with_name("profile.json")
    import tempfile
    with tempfile.TemporaryDirectory() as tmp:
        source = Path(tmp) / "policy.py"
        source.write_bytes(engine)
        data = Path(tmp) / "change.json"
        data.write_text(json.dumps(change), encoding="utf-8")
        proc = subprocess.run([sys.executable, "-I", str(source), str(profile), str(data)],
                              stdout=subprocess.PIPE)
        if proc.returncode not in (0, 1):
            proc.check_returncode()
        return json.loads(proc.stdout)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine", required=True, type=Path)
    parser.add_argument("--base", default="origin/main")
    parser.add_argument("--risk", action="append", default=[])
    parser.add_argument("--within-scope", action="store_true")
    parser.add_argument("--traceability", action="store_true")
    args = parser.parse_args()
    start, head, paths = changes(ROOT, args.base)
    if not paths:
        parser.error("no committed changes against base")
    if args.traceability:
        require_clean(ROOT, head)
    engine = git(args.engine, "show", PIN + ":policy.py")
    report = evaluate(engine, dict(paths=paths, author="unverified", head=head,
                                   risks=args.risk, within_scope=args.within_scope))
    report.update(base=start, head=head, paths=paths, engine=PIN)
    if args.traceability:
        check = subprocess.run([sys.executable, "scripts/check_validation_traceability.py",
                                "--base", start], cwd=ROOT, stdout=sys.stderr)
        require_clean(ROOT, head)
        report["local_traceability_exit"] = check.returncode
    print(json.dumps(report, indent=2))
    return report.get("local_traceability_exit", 0)


if __name__ == "__main__":
    sys.exit(main())
