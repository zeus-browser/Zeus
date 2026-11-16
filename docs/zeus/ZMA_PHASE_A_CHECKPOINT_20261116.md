# Zeus Maintenance Agent (ZMA) — Phase A local audit checkpoint

**2026-11-16.** The ZMA is an **external developer/CI maintainer**, separate
from browser Work and the user-facing Native Developer Agent. The approved
source of truth is `MAINTENANCE_STRATEGY_V1.md` and the machine-readable
`zeus/maintenance-policy.json`. This is offline, read-only Phase A, **not**
an autonomous update, pull request or release agent.

## Actual source/evidence available now

`node scripts/zeus/maintenance-audit.mjs --json` reads this checkout's
local Git state and fixed lockfile/workflow bytes. It does **not** fetch
upstream, access secrets, write to user profiles, create Git branches,
merge, install or sign anything. Its command list uses Git inspection only.

| Scope | Source and honest status |
| --- | --- |
| Current base and push isolation | Git `upstream` fetch URL is `https://github.com/zephium-browser/Zephium.git`; push URL is deliberately `zeus-upstream-push-disabled` (**PASS** in the inspected checkout) |
| Reproducible provenance | Local fork base `1c4846cec9a9a0ab40ed45113d69a3f3c244d279` is recorded, present as a commit and was the currently tracked upstream tip during this audit (**PASS** for local evidence, **NOT_TESTED** for freshness) |
| History for update merging | `git rev-parse --is-shallow-repository` reported `true` (**BLOCKED** for merge qualification). No network fetch or deepening done |
| Dependency evidence | `Cargo.lock` and `pnpm-lock.yaml` SHA-256 digests are reported, not merely presence. No updates were applied |
| Local CI definition inventory | Fixed SHA-256 digests for `.github/workflows/zeus-policy.yml`, `ci.yml` and `security-review.yml` are now reported; **PASS** means local files are present, not that any CI run passed |
| CI actual execution / fresh upstream releases | **NOT_TESTED**: the tool has no trusted CI status or network fetch for this check |
| Windows native application and credentials | **NOT_TESTED** in the maintenance audit, regardless of separate QA build results; actual Work, sign-in, A/V and password manager must have independent evidence |
| Unattended merge, signing and publishing | Explicitly **disabled** by both the policy and product authority. This is a deliberate safety outcome, not unfinished automation accidentally running |

The local `.github/workflows/zeus-policy.yml` contains a Windows job
invoking the Zeus static contracts and the read-only provenance reporter.
Its existence is observable source; the workflow has not been executed in
this audit. The inherited upstream CI/workflow files are not, by themselves,
proof of Zeus release compatibility.

## Next stages, independently gated

1. Keep Phase A source/report/tests in place while core Zeus browsing and
   identity/password feasibility are qualified. Fix missing lockfile, bad
   remote or unauthorized automation **before** any upstream update action.
2. For **Phase B**, after real Windows browser acceptance, examine upstream
   changes in isolated Git branches. Unshallow/verify ancestry through a
   separately authorized operation, classify semantic and security impact,
   and test affected Windows routes. No active background watch is enabled.
3. **Phase C** may consider carefully restricted low-risk auto-merges only
   after explicit approvals and measured T0/T1/T2 reliability. Never
   automatically merge native IPC, auth/credentials, extensions/network/DRM,
   signed updates or publication. Keep canary and Stable release separate.

Test entry:

```powershell
node --test scripts/zeus/maintenance-policy.test.mjs
node scripts/zeus/maintenance-audit.mjs --json
```

**Limit:** Source/hash-based PASS does not establish runtime security,
performance, compatibility or a live release. The checkout may be dirty
while work is in progress; `localTreeClean=BLOCKED` in that case means
"do not label this a release artifact", not that editing should stop.
