# Advisory review planning

Use Python 3.10+, Git and a local clone of fes/fesEngineering containing
34731cd853c7a986cf848c035993df0be74a93f5. No checkout of that revision is needed.
Fetch the current target branch and commit your changes before running.

    python scripts/engineering/plan.py --engine ../fesEngineering --base origin/main --traceability
    python -m unittest discover -s scripts/engineering

The planner reads the pinned Git object, verifies its SHA-256 and runs it with
the local profile. Use --risk security or repeated --risk options for semantic
risks. Only use --within-scope after confirming scope. Neither flag grants approval.
Both sides of renames are included. Working tree changes are excluded.
The optional local traceability check runs on the working tree, so use a clean
checkout. Its output goes to stderr and its failure propagates. JSON on stdout
lists evidence still to obtain. Exit zero means the requested commands ran
successfully. The report does not verify GitHub approvals, CI or open findings.
Keep all existing checks and review requirements.

## Initial replay

Changed paths from six merged PRs with scope assumed and no evidence supplied.
Every run requested general review. Additional recommendations follow.

| PR | Paths | Specialists | Owner scope |
|---|---:|---|---|
| 1035 | 30 | reliability, security | no |
| 1036 | 41 | reliability, security | yes |
| 1037 | 19 | architecture, reliability, security | yes |
| 1038 | 8 | architecture | no |
| 1039 | 21 | architecture, reliability, security | yes |
| 1040 | 22 | architecture, reliability, security | yes |

These are routing observations only. Inspect #1035 for remote view changes
and #1038 for an ADR edit before making specialist review mandatory by path.
Generated navigation files and routine traceability edits can inflate risk.

## Calibration

Ignore generated docs/agent-navigation paths for routing, keeping all paths in
the report. Index-only edits request general review. Explicitly classify live_ssh
as reliability-sensitive so #1037 preserves session review without depending on
a generated index. The six original recommendations remain unchanged. Retain
specialists for actual remote access view edits until semantic evidence supports
narrowing them. Check for working tree changes and HEAD drift before and after
traceability. Run in a dedicated clean checkout without concurrent writers.

A second sample (#1023–#1034) exposed session discovery and mobile host recovery
as missing reliability triggers. Route src/discovery.rs and src/host_clients.rs
directly. For #1031 the generated tunnel index alone no longer adds security.
Use --risk security for changes to trust or authentication regardless of path.
