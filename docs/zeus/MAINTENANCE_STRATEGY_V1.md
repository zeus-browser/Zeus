# Zeus Browser — AI-led long-term maintenance and upstream tracking

**Owner-approved goal (2026-11-13).** Based on the owner-supplied
`ZEUS_AI_MAINTENANCE_UPSTREAM_STRATEGY_20261113.md`, v1.0.
**Status:** Phase A local tooling only; unattended updates and release
publishing are **not enabled**.
**2026-11-16 Phase A checkpoint:**
[read-only local provenance, CI definition hashes and unverified gates](ZMA_PHASE_A_CHECKPOINT_20261116.md).
Hashing CI definitions does not attest that those workflows ran or passed.

## Engine and ownership boundaries

Zeus **must not fork, patch or maintain Blink/V8/Chromium itself** merely to
ship a browser. The Windows runtime is Microsoft's **Evergreen WebView2**:
Microsoft provides engine security/runtime updates. Zeus is responsible for
integration, version/API feature detection, WebView2 SDK/binding changes,
native compatibility, profile/password security, Work, extensions, genuine
video/DRM behavior and release validation. Fixed Version runtime is an
explicit exception, never the default.

| Layer | Maintainer | Zeus duties |
| --- | --- | --- |
| Evergreen engine | Microsoft | Runtime detection, safe restart advice, compatibility testing |
| WebView2 SDK and Rust COM bindings | Microsoft + OSS | Update source dependencies separately from deployed runtime |
| Browser core and Work | Zephium upstream | Monitor, review and selectively integrate fork changes |
| Rust/Tauri/Svelte/pnpm | OSS | Lockfile updates, NOTICE/security checks, isolate PRs |
| UI, Native Developer Agent | Zeus | Maintain Olympus v1.5 design, user data and trusted API boundaries |
| Site/video/ad adapters | Zeus + respective upstream | Preserve A/V/DRM behavior; Liminal is optional, not a prerequisite |
| Packaging, credentials, signing and release | Zeus | Harden, review, canary, stop/rollback and stage updates |

**Zeus Maintenance Agent (ZMA)** is an *external build/CI maintainer*,
separate from Zephium Work and Zeus's user-facing Native Developer Agent.
The latter may eventually supply bounded diagnostic evidence to isolated
ZMA tests, but ZMA must remain operable when Zeus crashes and cannot
self-grant CDP, filesystem, profile or privileged execution capabilities.

## Priorities and stages

- **Phase A: early** — UI v1.5 design lock; record Zephium base SHA, fork
  head, shallow-history state, Cargo/pnpm lockfile hashes and CI coverage.
  Provide a read-only report and Zeus-specific static validation.
- **Phase B: only after native baseline** — optional AI daily monitor of
  upstream/security/dependencies and weekly Windows qualification. Open
  isolated update branches/PRs with impact classifications and evidence.
  Avoid unnecessary alerts when no update is detected.
- **Phase C: after demonstrated reliability** — conditional low-risk
  auto-merge with complete required testing, then separate canary/Stable
  release gates. Missing checks always block auto-merge.

The **immediate product priority remains**: native Zeus browser baseline
and Work, Google/YouTube authentication feasibility, OS-protected local
password manager, ordinary browsing, then extensions/DRM and Developer
Agent. Do not hold the product hostage to speculative ZMA sophistication.

## Change pipeline and validation budgets

1. Record current/upstream SHAs and lockfile hashes. Classify
   `security / compatibility / bugfix / feature / breaking`.
2. Use separate `maintenance/upstream-YYYYMMDD` or dependency branches,
   never the Stable branch. Verify `merge-base` and ancestry first.
3. **T0 all PRs:** lockfile/license/NOTICE, format/lint/types, Rust and
   frontend unit tests, permission/IPC/secret boundary diff.
4. **T1 affected Windows paths:** start/restart, tabs, navigation, history,
   download, profiles, login and passwords, MV3, Work, diagnostic grants;
   media A/V/DRM when changes can affect playback.
5. **T2 release/high-risk:** identical Windows profile/test conditions,
   cold/warm launch, CPU/RAM, screenshot UI regression, runtime versions,
   network faults, renderer crash, session and updater recovery.
6. Every result is `PASS / FAIL / BLOCKED / NOT_TESTED`, and evidence is
   tied to a particular build/runtime/profile. A missing result is never
   considered PASS. Performance limits require a measured baseline.

**AI can proactively inspect, propose, repair and verify.** It must not
unilaterally merge broad upstream changes, native/IPC/CDP permissions,
identity/password/cookie changes, DRM/network hooks, updater/signing
changes, or publish Stable. Never access signing keys, copy cookies, use
real user browsing profiles or let untrusted web/repository content issue
instructions. Security patches warrant swift human escalation, not
unverified automatic release.

## Runtime and rollback

Zeus should detect installed WebView2 runtime version and separately
record the pinned WebView2 SDK/COM version. Evergreen may change while
Zeus runs; a safe **session-preserving restart suggestion** can apply a
new runtime after critical work is protected. For incompatible runtime
changes, prioritize an app-side fix or feature flag disablement. The
rollback of a Zeus binary is **not** a Microsoft-managed WebView2 runtime
rollback. Track last-known-good build, signed release provenance and
canary/Stable gates independently.

## Current Phase A evidence and caveats

- Git remote `upstream` points to
  `https://github.com/zephium-browser/Zephium.git`, fetch-only; upstream
  pushes are disabled.
- The local fork base recorded in `zeus/product.json` is
  `1c4846cec9a9a0ab40ed45113d69a3f3c244d279`.
- `git rev-parse --is-shallow-repository` returned `true`. **Unshallow
  sufficiently and reverify merge ancestry before broad upstream sync.**
- Zephium has Windows and other CI workflows, but a workflow file's
  existence is not proof of Zeus-specific UI, login, security or native QA.
- The local read-only reporter is
  `node scripts/zeus/maintenance-audit.mjs --json`.
  Its JSON output is not a performance or native release certificate.
- **UPDATED 2026-11-14:** Isolated Windows Zeus Native QA was built and
  process-restarted with startup phase telemetry (see
  `NATIVE_SITE_ADBLOCK_MIGRATION_20261114.md`). This verifies only the debug QA
  executable/initialization, not a signed or installed release.
- **NOT_TESTED:** Google/YouTube logged-in browsing, password save/autofill,
  production installer/updater, installer rollback, or end-user profiles.
- **NOT_ENABLED:** background ZMA monitoring, external PR bot, automatic
  merges, canary/Stable publishing, signer access.

When a feature fails, retain the known-good version, collect a bounded
reproduction, and report the decision options. Avoid exhaustive low-value
testing when a short Windows test can falsify the proposed change.
