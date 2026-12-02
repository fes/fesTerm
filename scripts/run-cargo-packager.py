#!/usr/bin/env python3
"""Bounded retries for upstream downloads and a diagnosed AppRun cache mode defect."""

import os
from pathlib import Path
import platform
import re
import stat
import subprocess
import sys
import time


TRANSIENT = re.compile(
    r"^ERROR (?P<url>https://github\.com/(?:tauri-apps|linuxdeploy)/\S+): status code (?:502|503|504)\s*$"
)
ANSI = re.compile(r"\x1b\[[0-9;]*m")
DELAYS = (5, 15, 30, 60, 120)
MAX_TOTAL_RETRIES = 4 * len(DELAYS)

# cargo-packager 0.11.8 writes its downloaded AppRun with mode 0764.
# appimagetool requires every user to be able to execute the copied launcher.
APPRUN_MODE_FAILURE = "cargo-packager:diagnosed-appimage-apprun-mode"
APPRUN_ERROR = re.compile(
    r"^\[appimage/stderr\] ::error::/[^\r\n]*/festerm\.AppDir/AppRun$"
)
APPRUN_PROBLEM = re.compile(
    r"^\[appimage/stderr\] +Problem: this program/script has mode (?:0744|0764) "
    r"\([^\r\n]*\)[^\r\n]*It needs at least mode 0755(?: |$)[^\r\n]*$"
)


def appimage_requested(arguments):
    for index, argument in enumerate(arguments):
        if argument == "--formats" and index + 1 < len(arguments):
            return "appimage" in arguments[index + 1].split(",")
        if argument.startswith("--formats="):
            return "appimage" in argument.partition("=")[2].split(",")
    return False


def repair_apprun_cache():
    """Change only a diagnosed native AppRun's mode, using trusted open fds."""
    if sys.platform != "linux":
        return False
    arch = platform.machine()
    if arch not in ("x86_64", "aarch64"):
        return False
    cache = Path(os.environ.get("XDG_CACHE_HOME") or (Path.home() / ".cache"))
    if not cache.is_absolute():
        return False
    descriptors = []
    try:
        flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
        directory = os.open(cache, flags)
        descriptors.append(directory)
        for component in (None, ".cargo-packager", "AppImage"):
            if component is not None:
                directory = os.open(component, flags, dir_fd=directory)
                descriptors.append(directory)
            info = os.fstat(directory)
            if info.st_uid != os.getuid() or stat.S_IMODE(info.st_mode) & 0o022:
                return False
        launcher = os.open(f"AppRun-{arch}", os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK,
                           dir_fd=directory)
        descriptors.append(launcher)
        info = os.fstat(launcher)
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid()
                or info.st_nlink != 1 or stat.S_IMODE(info.st_mode) not in (0o744, 0o764)):
            return False
        os.fchmod(launcher, 0o755)
        return True
    except OSError:
        return False
    finally:
        for descriptor in reversed(descriptors):
            os.close(descriptor)


def execute(arguments):
    last_error = ""
    apprun_line = False
    apprun_mode_failure = False
    process = subprocess.Popen(
        ["cargo", "packager", *arguments], stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT, text=True, errors="replace", bufsize=1,
    )
    with process.stdout:
        for line in process.stdout:
            print(line, end="", flush=True)
            clean = ANSI.sub("", line).strip()
            if apprun_line and APPRUN_PROBLEM.fullmatch(clean):
                apprun_mode_failure = True
            apprun_line = APPRUN_ERROR.fullmatch(clean) is not None
            if clean.startswith("ERROR "):
                last_error = clean
    code = process.wait()
    return code, APPRUN_MODE_FAILURE if code and apprun_mode_failure else last_error


def run(arguments):
    attempts = {}
    total = 0
    apprun_retried = False
    while True:
        code, error = execute(arguments)
        if code == 0:
            return 0
        if error == APPRUN_MODE_FAILURE:
            if (not apprun_retried and sys.platform == "linux"
                    and appimage_requested(arguments) and repair_apprun_cache()):
                apprun_retried = True
                print("Normalized diagnosed cached AppRun permissions; retrying AppImage once.",
                      file=sys.stderr, flush=True)
                continue
            return code
        match = TRANSIENT.fullmatch(error)
        if not match or total >= MAX_TOTAL_RETRIES:
            return code
        url = match.group("url")
        attempt = attempts.get(url, 0)
        if attempt == len(DELAYS):
            return code
        delay = DELAYS[attempt]
        attempts[url] = attempt + 1
        total += 1
        print(f"Upstream packager download failed; retrying in {delay}s: {error}", file=sys.stderr, flush=True)
        time.sleep(delay)


if __name__ == "__main__":
    try:
        sys.exit(run(sys.argv[1:]))
    except OSError as error:
        sys.exit(f"Could not run cargo-packager: {error}")
