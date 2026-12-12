#!/usr/bin/env bash
# Regenerates the headless "State of the UI" screenshot gallery: one PNG per
# scenario plus a manifest.json, produced by the ignored
# `ui_gallery::capture_ui_state_gallery` test in the `festerm` crate. Every
# scenario renders the real product UI against repository-owned fixture
# data via `egui_kittest`'s headless harness -- no network access, no real
# user configuration. Public images and geometry use synthetic display
# identities rather than the physical fixture paths used for isolated I/O.
#
# Safe to re-run repeatedly: the test itself prunes stale PNGs left over
# from removed or renamed scenarios, so the output directory always matches
# manifest.json exactly.
#
# Usage: scripts/capture-ui-state.sh [output-directory]
#   output-directory defaults to docs/images/ui-state (relative to the
#   workspace root) when omitted, matching the test's own default.
#   FESTERM_UI_GALLERY_SCENES=style-review selects only the 23 geometry cases;
#   exact comma-delimited scene IDs select a smaller subset. Selected capture
#   requires an explicit fresh empty evidence output directory.
set -euo pipefail

script_directory=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$script_directory/.."

output_directory=${1:-docs/images/ui-state}
# Resolve to an absolute path before handing it to the test. `cargo test` runs
# the test binary with the *package* directory as its working directory, not
# the workspace root, so a relative path would otherwise land in
# app/festerm/docs/images/ui-state.
mkdir -p "$output_directory"
output_directory=$(CDPATH= cd -- "$output_directory" && pwd)
export FESTERM_UI_GALLERY_OUT="$output_directory"

# Defence in depth against personal-resource reads. The gallery renders
# only repository-owned fixtures, but a surface that reads configuration or
# lists a directory could start doing so through an innocuous change, and the
# result could include real user data in a PNG. An isolated HOME removes
# ordinary profiles, history and key material from that lookup. Gallery-only
# display identities separately canonicalize public physical fixture labels.
#
# Cargo and rustup resolve their own homes from HOME, so those are pinned to
# the real ones first -- otherwise the override would trigger a full toolchain
# re-download into the throwaway directory.
export CARGO_HOME=${CARGO_HOME:-$HOME/.cargo}
export RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}
isolated_home="$PWD/target/ui-gallery-capture-homes/capture-${BASHPID:-$$}-$(date +%s)"
if [ -e "$isolated_home" ]; then
    printf 'Capture home already exists; retain it and use a fresh attempt: %s\n' "$isolated_home" >&2
    exit 1
fi
mkdir -p "$isolated_home"
trap 'status=$?; if [ "$status" -eq 0 ]; then rm -rf "$isolated_home"; else printf "Retained failed capture home: %s\n" "$isolated_home" >&2; fi' EXIT
export HOME="$isolated_home"
export XDG_CONFIG_HOME="$HOME/config"
export XDG_DATA_HOME="$HOME/data"
export XDG_CACHE_HOME="$HOME/cache"
export XDG_RUNTIME_DIR="$HOME/runtime"
export FESTERM_CONFIG_PATH="$XDG_CONFIG_HOME/festerm/config.toml"
mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"

python3 scripts/ui_capture_provenance.py begin "$isolated_home/capture.json"
cargo test -p festerm --bin festerm ui_gallery::capture_ui_state_gallery -- --include-ignored --exact

manifest_path="$FESTERM_UI_GALLERY_OUT/manifest.json"
python3 scripts/ui_capture_provenance.py finish "$isolated_home/capture.json" --manifest "$manifest_path"
scenario_count=$(python3 -c "import json,sys; print(len(json.load(open(sys.argv[1]))['scenarios']))" "$manifest_path")

echo "Captured $scenario_count scenario(s) into $FESTERM_UI_GALLERY_OUT"
