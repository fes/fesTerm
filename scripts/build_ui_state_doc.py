#!/usr/bin/env python3
"""Assembles the State of the UI document from captured gallery manifests.

The screenshots are produced by `scripts/capture-ui-state.sh` (headless egui
harness) and, for surfaces that only exist in a real desktop session, by the
macOS VM evidence lab. Both write the same manifest schema, so this script
merges any number of them into one document.

Narrative prose is kept in a separate, human-edited source file so that
regenerating the document after a UI change never destroys written analysis.
Only the structure and the screenshots are generated.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
from collections import Counter
from pathlib import Path


REPOSITORY_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_MANIFESTS = [
    REPOSITORY_ROOT / "docs" / "images" / "ui-state" / "manifest.json",
]
DEFAULT_NARRATIVE = REPOSITORY_ROOT / "docs" / "ui-state-narrative.md"
DEFAULT_TITLE = "State of the UI"
DEFAULT_OUTPUT = REPOSITORY_ROOT / "docs" / "state-of-the-ui.md"
DEFAULT_ROUTE_CATALOGS = [
    REPOSITORY_ROOT / "validation" / "ui-review-routes.json",
    REPOSITORY_ROOT / "app" / "festerm" / "src" / "ui_gallery" / "experimental-routes.json",
]
DEFAULT_ROUTES_OUTPUT = REPOSITORY_ROOT / "docs" / "ui-review-route-map.md"
DEFAULT_SURFACE_MATRIX = (
    REPOSITORY_ROOT / "validation" / "windows-warp" / "surface-matrix.json"
)

SCHEMA_VERSION = 1
SECTION_MARKER = re.compile(
    r"^<!--\s*section:\s*(?P<id>[a-z0-9-]+)\s+title:\s*(?P<title>.+?)\s*-->\s*$"
)
GENERATED_BANNER = (
    "<!-- GENERATED FILE - do not edit directly.\n"
    "     Screenshots:      scripts/capture-ui-state.sh\n"
    "     Narrative source: docs/ui-state-narrative.md\n"
    "     Rebuild:          python3 scripts/build_ui_state_doc.py -->"
)

REQUIRED_FIELDS = (
    "id",
    "section",
    "title",
    "caption",
    "image",
    "width",
    "height",
    "tier",
    "sha256",
)


class BuildError(Exception):
    """A manifest, narrative or image problem that must stop the build."""


def load_manifest(path: Path) -> list[dict]:
    """Reads one capture manifest and validates it against the contract."""
    if not path.is_file():
        raise BuildError(f"manifest not found: {path}")
    try:
        document = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        raise BuildError(f"{path} is not valid JSON: {error}") from error

    version = document.get("schema_version")
    if version != SCHEMA_VERSION:
        raise BuildError(
            f"{path} declares schema_version {version!r}, expected {SCHEMA_VERSION}"
        )

    scenarios = document.get("scenarios")
    if not isinstance(scenarios, list) or not scenarios:
        raise BuildError(f"{path} contains no scenarios")

    for scenario in scenarios:
        missing = [field for field in REQUIRED_FIELDS if field not in scenario]
        if missing:
            raise BuildError(
                f"{path}: scenario {scenario.get('id', '<unnamed>')!r} "
                f"is missing {', '.join(missing)}"
            )
        caption = scenario["caption"]
        if any(root in caption for root in ("/Users/", "/var/folders/")):
            raise BuildError(
                f"{path}: scenario {scenario['id']!r} exposes a host-specific path "
                "in its publication caption"
            )
        if "Actual physical scene directory:" in caption:
            raise BuildError(
                f"{path}: scenario {scenario['id']!r} retains physical fixture identity"
            )
        scenario["_manifest_directory"] = path.parent
        if "capture" in document:
            scenario["_capture"] = document["capture"]
    return scenarios


def verify_images(scenarios: list[dict], *, verify_digest: bool) -> None:
    """Confirms every referenced image exists and, optionally, still matches.

    A stale digest means the manifest and the PNGs came from different runs,
    which would silently publish screenshots of an older UI.
    """
    for scenario in scenarios:
        image_path = scenario["_manifest_directory"] / scenario["image"]
        if not image_path.is_file():
            raise BuildError(
                f"scenario {scenario['id']!r} references missing image {image_path}"
            )
        if not verify_digest:
            continue
        digest = hashlib.sha256(image_path.read_bytes()).hexdigest()
        if digest != scenario["sha256"]:
            raise BuildError(
                f"scenario {scenario['id']!r} image {image_path} has digest "
                f"{digest}, but the manifest records {scenario['sha256']}. "
                "Re-run the capture script so images and manifest agree."
            )


def parse_narrative(path: Path) -> tuple[str, list[tuple[str, str, str]]]:
    """Splits the narrative source into editor notes and ordered sections.

    Section order in this file is the order used in the document, so an
    author controls the reading sequence without touching the capture code.

    Text before the first section marker is addressed to whoever edits the
    narrative, not to the reader of the generated document, so it is parsed
    but never emitted. Putting maintenance instructions at the top of the
    source file is the obvious thing to do, and it should not leak into the
    published page.
    """
    if not path.is_file():
        raise BuildError(f"narrative source not found: {path}")

    editor_notes: list[str] = []
    sections: list[tuple[str, str, list[str]]] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        marker = SECTION_MARKER.match(line)
        if marker:
            sections.append((marker["id"], marker["title"], []))
            continue
        if sections:
            sections[-1][2].append(line)
        else:
            editor_notes.append(line)

    if not sections:
        raise BuildError(
            f"{path} defines no sections; expected at least one "
            "'<!-- section: <id> title: <Title> -->' marker"
        )

    seen: set[str] = set()
    for section_id, _, _ in sections:
        if section_id in seen:
            raise BuildError(f"{path} defines section {section_id!r} more than once")
        seen.add(section_id)

    return (
        "\n".join(editor_notes).strip(),
        [(id_, title, "\n".join(body).strip()) for id_, title, body in sections],
    )


def relative_image_path(scenario: dict, output_path: Path) -> str:
    """Builds a link that resolves from the document, not the shell's cwd."""
    image_path = (scenario["_manifest_directory"] / scenario["image"]).resolve()
    try:
        relative = image_path.relative_to(output_path.parent.resolve())
    except ValueError:
        relative = Path(
            os.path.relpath(image_path, output_path.parent.resolve())
        )
    return relative.as_posix()


def attach_routes(scenarios: list[dict], catalog_paths: list[Path]) -> None:
    """Resolve audited routes in declaration order; reject unaccounted scenes."""
    groups = []
    for path in catalog_paths:
        try:
            catalog = json.loads(path.read_text(encoding="utf-8"))
            if catalog["schema_version"] != 1:
                raise BuildError(f"unsupported route catalog: {path}")
            groups.extend(catalog["groups"])
        except (OSError, KeyError, TypeError, json.JSONDecodeError) as error:
            raise BuildError(f"invalid route catalog {path}: {error}") from error
    known_ids = {scenario["id"] for scenario in scenarios}
    for group in groups:
        unknown = set(group.get("ids", [])) - known_ids
        if unknown:
            raise BuildError(f"route catalog references uncaptured scenes: {sorted(unknown)}")
    for scenario in scenarios:
        for group in groups:
            matches = (
                scenario["id"] in group.get("ids", [])
                or bool(group.get("id_prefix") and scenario["id"].startswith(group["id_prefix"]))
                or any(scenario["id"].startswith(prefix) for prefix in group.get("id_prefixes", []))
                or scenario["section"] in group.get("sections", [])
            )
            if matches:
                for field in ("route", "exit", "production_symbols", "gui_ids"):
                    if not group.get(field):
                        raise BuildError(f"scene {scenario['id']!r} has no route {field}")
                scenario["_route"] = group
                break
        else:
            raise BuildError(f"scene {scenario['id']!r} has no audited route")


def render_routes(scenarios: list[dict], output_path: Path) -> str:
    lines = [
        "# UI screenshot route map",
        "",
        "Generated from the capture manifest and audited route catalogs. Each row names",
        "the production renderer, user entry and safe exit. The scene caption describes",
        "the synthetic state trigger. This is screenshot coverage, not functional,",
        "native-platform or usability acceptance. See [State of the UI](state-of-the-ui.md)",
        "and [mobile coverage](state-of-mobile-ui.md) for images and remaining boundaries.",
        "",
        "| Scene / screenshot | Enter / trigger | Exit / recovery | Production source / graph |",
        "| --- | --- | --- | --- |",
    ]
    def cell(text: str) -> str:
        return text.replace("|", "\\|").replace("\n", " ")
    for scenario in sorted(scenarios, key=lambda item: (item["section"], item["id"])):
        route = scenario["_route"]
        source = ", ".join(f"`{symbol}`" for symbol in route["production_symbols"])
        edges = ", ".join(f"`GUI:{edge}`" for edge in route["gui_ids"])
        lines.append(
            f"| [{scenario['id']}]({relative_image_path(scenario, output_path)}) "
            f"| {cell(route['route'])}<br>{cell(scenario['caption'])} "
            f"| {cell(route['exit'])} | {source}<br>{edges} |"
        )
    return "\n".join(lines) + "\n"


def render(
    scenarios: list[dict],
    sections: list[tuple[str, str, str]],
    output_path: Path,
    *,
    title: str = DEFAULT_TITLE,
) -> str:
    """Renders the document, grouping scenarios under their narrative section."""
    by_section: dict[str, list[dict]] = {}
    for scenario in scenarios:
        by_section.setdefault(scenario["section"], []).append(scenario)
    for group in by_section.values():
        group.sort(key=lambda scenario: scenario["id"])

    lines = [
        GENERATED_BANNER, "", f"# {title}", "",
        f"**Inventory:** {len(scenarios)} captures; "
        f"{len({scenario['sha256'] for scenario in scenarios})} distinct PNG hashes.",
        "",
    ]
    recorded_captures: set[tuple[str, str]] = set()
    for scenario in scenarios:
        capture = scenario.get("_capture")
        if capture:
            identity = (capture["completed_utc"], capture["source_tree_sha256"])
            if identity not in recorded_captures:
                recorded_captures.add(identity)
                lines.extend([
                    f"**Captured:** {capture['completed_utc']} "
                    f"({capture['system']}/{capture['machine']}); "
                    f"HEAD `{capture['source_revision']}`; "
                    f"dirty sources: `{capture['source_dirty']}`.<br>",
                    f"**Source-tree SHA-256:** `{capture['source_tree_sha256']}`",
                    "",
                ])
                producer = capture.get("producer")
                if producer:
                    lines.extend([
                        f"**Capture binary:** SHA-256 `{producer['binary_sha256']}`; "
                        f"build HEAD `{producer['build_source_revision']}`; "
                        f"dirty build sources: `{producer['build_source_dirty']}`.<br>",
                        f"**Widget-source qualification:** exact recorded widget files match "
                        f"`{producer['widget_source_revision']}`; capture HEAD is not the binary's build HEAD.",
                        "",
                    ])

    documented: set[str] = set()
    for section_id, section_title, body in sections:
        documented.add(section_id)
        lines.append(f"## {section_title}")
        lines.append("")
        if body:
            lines.extend([body, ""])
        # A section with prose but no screenshots is legitimate: the opening
        # section of the document explains how to read it and illustrates
        # nothing. Only the reverse -- captures with no prose -- is an error.
        for scenario in by_section.get(section_id, []):
            lines.append(f"### {scenario['title']}")
            lines.append("")
            lines.append(scenario["caption"].strip())
            lines.append("")
            if "_route" in scenario:
                route = scenario["_route"]
                lines.extend([
                    f"**Enter:** {route['route']}<br>",
                    f"**Exit:** {route['exit']}<br>",
                    "**Production:** " + ", ".join(f"`{name}`" for name in route["production_symbols"]),
                    "",
                ])
            link = relative_image_path(scenario, output_path)
            lines.append(f"![{scenario['title']}]({link})")
            lines.append("")

    orphans = sorted(set(by_section) - documented)
    if orphans:
        raise BuildError(
            "these sections have screenshots but no narrative entry in "
            f"{DEFAULT_NARRATIVE.name}: {', '.join(orphans)}. Add a "
            "'<!-- section: <id> title: <Title> -->' marker for each."
        )

    return "\n".join(lines).rstrip() + "\n"


def surface_matrix_report(
    matrix_path: Path = DEFAULT_SURFACE_MATRIX,
    *,
    profile_path: Path | None = None,
    warp_directory: Path | None = None,
) -> dict:
    """Expand the reconciled audit, without treating fixtures as measurements."""
    try:
        matrix = json.loads(matrix_path.read_text(encoding="utf-8"))
        if matrix["schema"] != "festerm-ui-surface-matrix-v1":
            raise BuildError("unexpected surface matrix schema")
        families = matrix["families"]
        identifiers = [family["id"] for family in families]
        gui = [edge for family in families for edge in family["gui"]]
        if (
            len(identifiers) != matrix["audit"]["families"]
            or len(set(identifiers)) != len(identifiers)
            or len(set(gui)) != matrix["audit"]["unique_gui_references"]
            or len(gui) != matrix["audit"]["family_gui_references"]
        ):
            raise BuildError("surface matrix no longer matches the reconciled audit")
        measured: dict[str, dict] = {}
        verified: set[str] = set()
        if profile_path is not None:
            profile = json.loads(profile_path.read_text(encoding="utf-8"))
            if profile["schema"] != "festerm-interactive-surface-profile-v2":
                raise BuildError("surface profile must use the expanded v2 metric boundary")
            for sample in profile["samples"]:
                if sample["last_shape_count"] <= 0 or sample["last_vertex_count"] <= 0:
                    raise BuildError(f"empty measured surface: {sample['name']}")
                measured[sample["name"]] = profile.get("provenance", {})
                if sample.get("fixture_state_verified"):
                    verified.add(sample["name"])

        batch = matrix["bounded_batch"]
        fixture_states = []
        for state in batch["states"]:
            if state["family"] not in identifiers:
                raise BuildError(f"unknown fixture family: {state['family']}")
            if next(family for family in families if family["id"] == state["family"]).get("native_only"):
                raise BuildError(f"headless fixture cannot qualify native family: {state['family']}")
            variants = []
            for suffix in batch["variant_suffixes"]:
                scene = state["scene"] + suffix
                if scene in measured and scene not in verified:
                    raise BuildError(f"expanded profile has no semantic fixture guard: {scene}")
                warp = None
                attempt = None
                if warp_directory is not None:
                    path = warp_directory / scene / "report.json"
                    status_path = warp_directory / scene / "status.json"
                    if status_path.exists():
                        attempt = json.loads(status_path.read_text(encoding="utf-8"))["status"]
                    if path.exists():
                        warp = json.loads(path.read_text(encoding="utf-8"))
                        if warp["schema"] != "festerm-warp-ui-replay-v2" or warp["scene"] != scene:
                            raise BuildError(f"mismatched WARP report: {path}")
                        if attempt != "complete":
                            raise BuildError(f"WARP attempt not completed: {status_path}")
                        if not warp["steady_completed_draw_readback"]["samples_ms"]:
                            raise BuildError(f"WARP report has no completed draws: {path}")
                        if not warp.get("fixture_state_verified"):
                            raise BuildError(f"WARP report has no semantic fixture guard: {path}")
                variants.append({
                    "scene": scene,
                    "construction": "covered" if scene in measured else "currently_unmeasured",
                    "completed_draw_sync_readback": "covered" if warp else "currently_unmeasured",
                    "construction_provenance": measured.get(scene),
                    "warp_provenance": warp.get("provenance") if warp else None,
                    "warp_attempt": attempt,
                    "native_acceptance": "pending",
                    "prerequisites": [] if scene in measured and warp else [batch["measurement_prerequisite"]],
                })
            fixture_states.append({**state, "variants": variants})

        expanded = []
        for family in families:
            native = family.get("native_only", False)
            status = "native_only" if native else "currently_unmeasured"
            prerequisites = family["prerequisites"]
            if not prerequisites:
                raise BuildError(f"unnamed prerequisite: {family['id']}")
            expanded.append({
                "id": family["id"],
                "gui": family["gui"],
                "audited_state_groups": [
                    {"state": group.strip(), "status": status, "prerequisites": prerequisites}
                    for group in family["states"].split(",")
                ],
                "profile_dimensions": [
                    {"profile": profile, "state": state, "status": status, "prerequisites": prerequisites}
                    for profile in family["profile"]
                    for state in matrix["state_profiles"][profile]
                ],
                "existing_control_scenes": family.get("existing_controls", []),
                "fixture_states": [state for state in fixture_states if state["family"] == family["id"]],
                "gallery_only_states": [
                    state for state in matrix.get("gallery_only_states", [])
                    if state["family"] == family["id"]
                ],
            })
        return {
            "schema": "festerm-ui-surface-coverage-report-v1",
            "audit": matrix["audit"],
            "definitions": matrix["status_definitions"],
            "state_group_rule": matrix["state_group_rule"],
            "original_controls": matrix["original_controls"],
            "gallery_fixture_identity": matrix.get("gallery_fixture_identity"),
            "fixture_execution_status": (
                "matched-retained-reports"
                if any(
                    variant["construction"] == "covered"
                    or variant["completed_draw_sync_readback"] == "covered"
                    for state in fixture_states for variant in state["variants"]
                )
                else batch["execution_status"]
            ),
            "families": expanded,
            "boundary": "Exact retained scene metrics only. General audited groups remain unqualified; no offscreen evidence establishes idle scheduling, cold-process start, OS input-to-display, presentation or native acceptance.",
        }
    except (OSError, KeyError, TypeError, json.JSONDecodeError) as error:
        raise BuildError(f"invalid surface evidence: {error}") from error


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--manifest",
        action="append",
        type=Path,
        help="capture manifest to include; repeatable. Defaults to the "
        "headless gallery manifest.",
    )
    parser.add_argument("--narrative", type=Path, default=DEFAULT_NARRATIVE)
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    parser.add_argument("--route-catalog", type=Path, action="append",
                        help="audited route catalog; repeatable, first matching group wins")
    parser.add_argument("--routes-output", type=Path,
                        help="also generate the per-screenshot entry/exit/source route map")
    parser.add_argument("--surface-matrix-report", type=Path, help="write an expanded JSON coverage report instead of rebuilding the gallery document")
    parser.add_argument("--surface-matrix", type=Path, default=DEFAULT_SURFACE_MATRIX)
    parser.add_argument("--surface-profile", type=Path, help="optional retained v2 construction profile.json; never native evidence")
    parser.add_argument("--warp-replay", type=Path, help="optional retained v2 WARP replay directory; drawing/sync/readback only")
    parser.add_argument(
        "--check",
        action="store_true",
        help="verify the committed document matches what would be generated "
        "instead of writing it; exits non-zero on drift.",
    )
    parser.add_argument(
        "--skip-digest-check",
        action="store_true",
        help="skip verifying that image bytes match the manifest digests.",
    )
    arguments = parser.parse_args(argv)

    if arguments.surface_matrix_report is not None:
        try:
            report = surface_matrix_report(
                arguments.surface_matrix,
                profile_path=arguments.surface_profile,
                warp_directory=arguments.warp_replay,
            )
            destination = arguments.surface_matrix_report
            if destination.exists():
                raise BuildError("use a fresh coverage-report path; retain previous attempts")
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        except BuildError as error:
            print(f"build_ui_state_doc: {error}", file=sys.stderr)
            return 1
        print(f"build_ui_state_doc: wrote {destination} ({len(report['families'])} audited families)")
        return 0

    manifests = arguments.manifest or DEFAULT_MANIFESTS
    if arguments.manifest is None:
        arguments.route_catalog = arguments.route_catalog or DEFAULT_ROUTE_CATALOGS
        arguments.routes_output = arguments.routes_output or DEFAULT_ROUTES_OUTPUT
    try:
        scenarios: list[dict] = []
        for manifest in manifests:
            scenarios.extend(load_manifest(manifest))

        counts = Counter(scenario["id"] for scenario in scenarios)
        duplicates = sorted(id_ for id_, count in counts.items() if count > 1)
        if duplicates:
            raise BuildError(
                f"scenario ids appear in more than one manifest: {', '.join(duplicates)}"
            )

        verify_images(scenarios, verify_digest=not arguments.skip_digest_check)
        if arguments.routes_output is not None and not arguments.route_catalog:
            raise BuildError("--routes-output requires --route-catalog")
        if arguments.route_catalog:
            attach_routes(scenarios, arguments.route_catalog)
        _editor_notes, sections = parse_narrative(arguments.narrative)
        document = render(scenarios, sections, arguments.output)
    except BuildError as error:
        print(f"build_ui_state_doc: {error}", file=sys.stderr)
        return 1

    if arguments.check:
        if not arguments.output.is_file():
            print(
                f"build_ui_state_doc: {arguments.output} does not exist",
                file=sys.stderr,
            )
            return 1
        current = arguments.output.read_text(encoding="utf-8")
        if current != document:
            print(
                f"build_ui_state_doc: {arguments.output} is out of date; "
                "re-run python3 scripts/build_ui_state_doc.py",
                file=sys.stderr,
            )
            return 1
        print(f"build_ui_state_doc: {arguments.output} is up to date")
        if arguments.routes_output is not None:
            if not arguments.routes_output.is_file() or arguments.routes_output.read_text(
                encoding="utf-8"
            ) != render_routes(scenarios, arguments.routes_output):
                print("build_ui_state_doc: screenshot route map is out of date", file=sys.stderr)
                return 1
        return 0

    arguments.output.parent.mkdir(parents=True, exist_ok=True)
    arguments.output.write_text(document, encoding="utf-8")
    if arguments.routes_output is not None:
        arguments.routes_output.parent.mkdir(parents=True, exist_ok=True)
        arguments.routes_output.write_text(
            render_routes(scenarios, arguments.routes_output), encoding="utf-8"
        )
    print(
        f"build_ui_state_doc: wrote {arguments.output} "
        f"({len(scenarios)} screenshots across {len(sections)} sections)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
