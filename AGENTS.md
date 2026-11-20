# Engineering instructions

## StackMarshal orchestration — owner decision 2026-11-18

Use **StackMarshal automatically for substantial Zeus work**, then carry out
real implementation with the available MCP/terminal tools. It is an execution
ledger and guardrail, **not a substitute for doing the work**. Do not wait for
the owner to ask for a Run again when the work clearly qualifies.

Start a fresh, scoped Run **before implementation** if any of these applies:
multiple independent engineering lanes/subagents; a multi-stage migration or
new subsystem; core renderer/YouTube playback and blocking architecture;
native Work/Developer Agent permissions or security-sensitive integration;
release/installer/updater architecture; or a broad change spanning multiple
teams/modules with separate acceptance gates. Define a narrow objective,
expected changed surfaces, acceptance tests, stop conditions and ownership;
use the Windows wrapper (`powershell -NoProfile -File
scripts/zeus/start-stackmarshal-run.ps1 -Objective "<bounded objective>"`),
which probes `stackmarshal doctor`, launches a build Run and reports whether
it can really be verified. Equivalently use the installed CLI directly with
`stackmarshal start --mode build --workflow build --budget standard
--invocation "Use StackMarshal to manage <bounded objective>"`. StackMarshal
1.2.4 **requires the named-tool phrase** in the invocation and rejects a
bare project objective with `explicit_invocation_required`. Record the real
Run ID/checkpoint in
the handoff. Reuse a valid existing Run for the **same** continuing large
work instead of starting a duplicate. Select budget/workflow to fit the
task; never inflate a tiny change into ceremony. Ordinary localized fixes,
isolated UI polishing, unit tests and simple docs use direct MCP.

**Run lifecycle is real:** inspect `stackmarshal next`/state and record actual
task, tool activity and validation. Finalize or mark COMPLETE only when the
Run's own gates genuinely pass; never forge evidence, retroactively invent
steps or treat a source-only test as a physical native browser PASS. On real
completion checkpoint/document the result and commit the code. Incomplete
work must be checkpointed/stopped with a true reason, not left as a claimed
success. No automatic push, public release, signing, credentials access,
DRM/policy bypass or owner-profile manipulation merely because a Run exists.

**Mandatory nonblocking fallback:** if StackMarshal is unavailable, hits a
workspace fingerprint/permission error, cannot resume, or creates excessive
overhead without implementation progress, attempt at most one targeted
recovery; capture the error/Run ID, checkpoint or stop if supported, then
**continue implementing via direct MCP immediately** under the same product
requirements and normal Git/test gates. Do not burn turns on Run bookkeeping
or halt engineering to satisfy a broken orchestrator. A later large task may
start a fresh Run, but must not silently inherit an invalid historical Run.

Historical `20261113-104836-1f0a15bf` is **terminal INVALID_STATE** after
a real fingerprint failure and missing task-graph, execution records and
checkpoint. It was stopped with an honest recovery note on 2026-11-18; it is
**not COMPLETE**, and later Zeus commits must not be ascribed to that Run.

## Zeus project-level non-negotiable contract (2026-11-13)

**Approved visual extension v1.1:** Read
docs/zeus/DESIGN_AMENDMENT_V1_1.md alongside the original canonical PNG.
**Approved v1.2 adjustment:** Also read
docs/zeus/DESIGN_AMENDMENT_V1_2.md: perceptibly floating ON-state
geometry/lightning and primary 1920x1080 review capture. V1.2 supersedes
v1.1 animation amplitude/timing, not the original visual identity.
**Owner-approved v1.3 motion:** Also read docs/zeus/DESIGN_AMENDMENT_V1_3.md:
compact controls, stationary lightning surround, bolt-only movement and
individually phased parametric SVG decorations. These are retained in the
approved v1.5 default visual language.
**Approved v1.4 controls:** Read docs/zeus/DESIGN_AMENDMENT_V1_4.md:
preserve the owner's accepted v1.3 motion, provide a persisted adjustable
80–125% control-size slider, and keep the typed interaction-cues bus silent
until an opt-in future sound adapter is authorized.
**v1.5 visual identity APPROVED:** Read docs/zeus/DESIGN_AMENDMENT_V1_5.md
before changing Zeus color/decorative CSS. The owner approved Olympian
Poise as the default; retain Frost Light anchors, geometric motion, UI size
slider and stationary crest rings. Apply this treatment to all new Zeus-owned
UI screens. The *visual direction* is approved; native screen fidelity must
still be checked per surface. See
docs/zeus/NATIVE_UI_MIGRATION_V1_5_20261113.md for the first real
Windows QA integration and outstanding surfaces.
**Owner-required navigation UX:** Read
docs/zeus/UX_ALWAYS_VISIBLE_TABS_V1.md before changing the native Shell,
tab projection or new-tab shortcuts. Tabs/omnibox/back-forward-reload must
remain *permanently visible* above normal webpages. Do not depend on a
hidden left-edge sidebar to find tabs. Preserve the unique projected tab
row and authoritative address field required by Rust's chrome presentation
barrier. The 76px bar has an equally sized Windows native content offset;
fullscreen site video retains full-window behavior.
**Owner update, 2026-11-19:** The left rail is no longer the ordinary Browse
command surface. Zeus uses **top-only browsing**: tab list, address, reload,
Work, history, downloads, tool/settings menu and profile are reachable from
the permanent top bar. The old left-edge hover card is disabled. Settings
still opens its labeled left navigation; Work and explicitly opened tools may
retain a contextual sidebar/panel until those native views are fully migrated.
Closing them restores top-only Browse, rather than a permanent 56px rail.
Preserve native WebView2 placement and trusted tab/address projection when
changing this. See `docs/zeus/UX_ALWAYS_VISIBLE_TABS_V1.md` amendment.
Product-owned UI translations are rebranded by
`scripts/zeus/rebrand-product-i18n.mjs`; NEVER rename upstream Zephium
account, billing, hosted-provider or source-credit identities as Zeus.
**Windows 2026-11-14 QA:** Read
`docs/zeus/WINDOW_CHROME_UX_20261114.md`. Normal windows require
permanent genuine native caption controls; the plus follows the last
tab, and real video fullscreen is not cropped. Do not equate
loading feedback with proven latency reduction.

**Google and password target:** Before changing native account/session or
credentials handling read docs/zeus/IDENTITY_AND_PASSWORD_TARGET.md.
WebView2 is not the full Edge browser, and Google's OAuth policy is a known
blocker. Never spoof agents or transfer cookies/tokens unsafely. Do not claim
login, password-manager readiness or Chrome Sync without native evidence.
**2026-11-18 owner deferral:** The Google/YouTube WebView2 sign-in parity
workstream is explicitly on hold. Preserve its unmet product gate, but do
NOT repeatedly research OAuth bypasses, start a renderer rewrite, or block
independent UI, blocker, performance, Work and release work on G1a. Only
reopen Google login architecture if the owner explicitly changes direction.
**General diagnostic agent goal:** Read
docs/zeus/NATIVE_DEVELOPER_AGENT_TARGET.md before modifying Work, browser
observability or native diagnostics for Zeus. Reuse existing Zephium Work
admission/leases/semantic observation; do not expose raw CDP or arbitrary JS
to models, enable isolated-world probes without native proof or make the
Developer Agent depend on Liminal. Do not displace UI approval or native
browser/authentication baseline work.
**2026-11-16 AI scope is tracked, not shipped:**
`docs/zeus/WORK_DEVELOPER_AGENT_PHASE0_20261116.md` documents the source
reuse audit; the user-facing Developer Agent has **no live Windows MVP PASS**.
`docs/zeus/WORK_DEVELOPER_OBSERVE_CONTRACT_20261116.md` defines a
Zeus QA-feature-gated pure Rust authorization contract and offline negative
tests. There is **no privileged UI consent, Work/provider connection,
tab observation, CDP adapter or diagnostic stream** in this contract.
`docs/zeus/WORK_DEVELOPER_EVIDENCE_CONTRACT_20261116.md` defines an
additional **typed no-secrets-by-construction metadata buffer** with a
fresh Observe authority check on append and delivery; no untrusted page
text, raw URLs or model/IPC access. Both are dormant QA source contracts.
`docs/zeus/WORK_DEVELOPER_WORK_OWNER_20261116.md` adds QA-only native Work
ownership and immediate stop on AI/Work disable, Work pane hide and desktop
shutdown. **Observe issuance is still test-only**: do not wire a model or
Svelte tab ID as an attested document, and do not claim native MVP PASS.
`docs/zeus/WORK_DEVELOPER_NATIVE_DOCUMENT_WITNESS_20261116.md` now defines
independent QA-only Shell scope and native WebView2 committed epoch witnesses.
  Neither is a user-gesture proof; they cannot issue grants or read pages.
  The QA Work owner now performs a **read-only join**, not an atomic grant.
  Never treat two separate successful queries as atomic authorization.
`docs/zeus/WORK_DEVELOPER_NATIVE_JOIN_20261116.md` adds a QA-only internal
Work preflight that rechecks Shell/engine identities and a Work Stop serial;
it **does not** issue Observe grants and is not wired to UI, an atomic
native document authorization or model submission. It cannot be used as
cached authorization.
`docs/zeus/WORK_DEVELOPER_EVENT_REVOCATION_20261116.md` now adds QA-only
engine/Shell event *cancellation* to the dormant Work preflight. Its events
are NOT native navigation-start-atomic; this is not a user gesture, scoped
live grant or approval to send page data to a model.
`docs/zeus/WORK_DEVELOPER_SCOPED_PREFLIGHT_20261117.md` further scopes the
**temporary** candidate to the Shell-selected tab/profile/space/window,
fail-closes before native selection and stops on real Windows focus loss.
It does NOT implement atomic navigation-begin, user consent or a live reader.
`docs/zeus/WORK_DEVELOPER_NAVIGATION_POLICY_FENCE_20261117.md` now marks
the **native committed document witness stale synchronously at Windows
WebView2/Wry main-frame navigation policy entry** (QA feature only), before
engine/Shell notification. This is an early source-of-truth witness fence,
NOT native atomic Observe grant/read authorization or a working AI agent.
`docs/zeus/WORK_DEVELOPER_QA_UI_PREFLIGHT_20261117.md` adds a Work-only,
QA-only **readiness check and native Stop** control with explicit
`ready_no_observation` status. Three Specta commands are inert on ordinary
builds. No runtime Observe grant, page read or model submission is enabled.
`docs/zeus/WORK_DEVELOPER_LOCAL_LEASE_20261117.md` adds a **30-second,
readless, native QA local authorization lease** with explicit Start,
status polling and Stop. Existing source-only no-start statements describe
earlier checkpoints; this lease is **not trusted human gesture proof** and
**never authorizes any page collector or model/provider delivery**. Regular
builds are inert. Do not report a working DOM/Console/Network Developer Agent.
`docs/zeus/WORK_DEVELOPER_NATIVE_CONSENT_RACE_20261117.md` adds a **QA-only
native OS confirmation** bound to the same pre- and post-dialog document,
and receipt-specific status validation so stale responses cannot revoke
new leases. This is a testable native consent path, **not** live Windows QA
or authorization for any DOM/Console/Network reader or model disclosure.
`docs/zeus/WORK_DEVELOPER_NATIVE_LEASE_EXPIRY_20261118.md` adds a
**receipt-checked native 30-second expiry task**, independent of UI polling.
It only retires stale local authorization and does not add page access.
**Owner 2026-11-19 external AI proposal:**
`docs/zeus/EXTERNAL_AI_PLUGIN_AND_BRANDING_20261119.md` specifies one shared
Rust Developer Diagnostics core with future adapters for Zeus Work, Codex
and ChatGPT MCP. **Later same-day native milestone:**
`docs/zeus/NATIVE_DEVELOPER_READER_20261119.md` adds a QA-only fixed CDP
DOM node count and a 1.8s browser Log/real Runtime Console+exception/Network
request and failed-or-cancelled event counter, native consent,
read-time identity joins, local Work report and Stop cancellation. Earlier
preflight documentation's "no reader" statement is historical. It is still
**not** full native Developer Agent functionality, physical QA or model tool
integration. No MCP listener exists yet. Do not confuse a source sample
with production-ready page diagnostics or approved provider disclosure;
remote MCP requires separate authentication, native authorization and
redacted egress. The same note defines the Zeus UI branding boundary:
native Zeus-owned labels should say Zeus, but do not relabel the upstream
hosted Zephium AI account as if Zeus operated it. Preserve attribution.
**2026-11-20 new QA-only Work model tool source milestone:** See
`docs/zeus/NATIVE_DEVELOPER_WORK_TOOL_20261120.md`. Work can register
the fixed native `zeus_diagnose_selected_page` model tool through
the existing lead tool registry (not a second runtime). It requires a
separate, explicit native OS dialog that says **numeric sanitized page
events will be shared with the selected AI model**. This is distinct
from the existing local-only page diagnostic consent, which still
**never shares with AI**. Source/compile success is NOT physical Work
model-call QA; keep external MCP adapters gated until verified.
**2026-11-20 owner-authorized desktop follow-up (later event):**
`docs/zeus/NATIVE_DEVELOPER_WORK_TOOL_20261120.md` now records a
real native Work tool-call/OS consent/nonzero numeric-result **PASS
through a deterministic localhost OpenAI-compatible model simulator**,
and refusal returning **no numeric report**. The isolated QA profile
had no configured genuine AI provider; the mock is **not** a real
generative-model E2E pass. Its temporary endpoint was removed and
its helper stopped after physical QA. Do not conflate protocol-path
qualification with full Developer Agent or real provider qualification.
**2026-11-20 real Groq Free API physical follow-up:** See
`docs/zeus/REAL_GROQ_FREE_API_QA_20261120.md`. Isolated QA on Groq
GPT-OSS 120B originally hit a single-request Free TPM plan limit
(Work Lead's 8K output reservation plus input); the new QA-only
explicit diagnostic-focused tool profile with 1024 output cap passed
Windows compile/build and actually called the trusted native diagnostic
via real Groq twice. **Owner confirmed the first native consent was
approved BEFORE the successful Groq reply (DOM nodes 180)**. The
second "no data" response preceded its late approval; it is not a
failed approved diagnostic. Zero events are NOT proof of a healthy page, and
repeated positive real-model samples are still unqualified. The old
Work pending-disabled composer required an isolated QA restart; its
root cause is not repaired. Keep MCP gated.
**2026-11-20 diagnostic-permission UX follow-up:** See
`docs/zeus/NATIVE_WORK_DIAGNOSTIC_PERMISSION_MODE_20261120.md`. The owner
requested a single Work settings choice between per-call native consent
and persistent automatic permission, instead of showing a Windows dialog
on every diagnostic. This is the *bounded numeric selected-tab diagnostic*
permission only: default ask, explicit always, native-only enforcement
with immediate downgrade revocation. It is not blanket browser/file/MCP
Control permission; future capabilities need separately scoped policy.
**2026-11-19 owner UX requirement:** judge Work/Developer Agent controls as a
person who is *not* an engineer. Do not expose the historical multi-click
`preflight -> 30s lease -> sample -> Stop` QA sequence as the main UX. The
current Work interface uses **one** `このページを診断` action, native
permission or explicitly pre-authorized diagnostic mode, automatic bounded sampling and native Stop, a plain-language
summary and optional detailed metrics. Technical terms/QA receipts are not
primary UI. Preserve native selected-document/permission checks; never
silently elevate a permission without the person's explicit settings choice.
See `NATIVE_DEVELOPER_READER_20261119.md`.
**Owner's later 2026-11-19 explicit Desktop permission rule:** do not use
Desktop/Computer Use to view, click, launch or interact with any local window
until the owner expressly approves that Desktop session. Earlier permission
for computer use does NOT carry forward. Source inspections, tests and builds
through the code bridge are a distinct non-GUI workflow. Implement safety
behind the existing interaction: do not introduce multi-step QA confirmations
or an extra user-facing control to compensate for internal authorization.
Aim to remove root causes of Zeus-generated warnings and errors, not hide
logs or disable evidence; the `developer-agent-fixture.html` intentionally
generates Console warnings/errors and aborted requests to verify detection.
**Native UI identity:** Zeus has a persistent top tabstrip AND sidebar/Work
replicas with the same `data-zephium-tab-id`; native Browse restore must
verify exactly one canonical `.zeus-top-tabstrip` row, not one marker in
the entire DOM. Ordinary top-tab selection must behave like browser tabs,
including when the Work canvas is open. See `CONTINUATION_20261119.md`.
**2026-11-20 owner-approved isolated Desktop qualification:** a fresh
full Windows QA rebuild and actual localhost `127.0.0.1:18718` interaction
verified native Work→Browse through both the mode toggle and canonical top
tab, plus one-button native read-only diagnostics with positive/zero synthetic
events, repeated report, refusal and recovery. See
`docs/zeus/NATIVE_QA_DESKTOP_20261120.md` for precise scope/limits. This is
not product-wide Windows qualification. This explicit Desktop grant applied
to **that session only**; ask again before any future Desktop interaction.
**Before any continuation, read `docs/zeus/HANDOFF_20261118.md` and its
canonical G0–G7 goals; do not mistake extended G6 safety-contract work
for Chrome-replacement, account, blocker, UI or release acceptance.**
Also read `docs/zeus/CONTINUATION_20261119.md` for the current P0 search,
YouTube observer and StackMarshal Run checkpoint; newer factual source and
owner decisions supersede older historical next-action suggestions.
Product acceptance now explicitly includes G6 Work/Developer Agent and G7
external ZMA, separate from the running performance, UI and packaging lanes.
Do not turn source-presence checks into implicit consent, native credentials
access or a claim of AI-driven browser debugging.
**Owner-approved AI maintenance:** Read docs/zeus/MAINTENANCE_STRATEGY_V1.md
and zeus/maintenance-policy.json before upstream sync, runtime/SDK upgrades
or release automation. Microsoft handles Evergreen engine updates, while
Zeus handles compatibility, safety, Work, extensions and release decisions.
ZMA is external to Zeus and the user-facing Developer Agent; no auto-merge,
release, signing-key use or real user profile tests without independent
permission. This clone is shallow; verify history/merge-base before sync.
Its current source-only Phase A report is
`docs/zeus/ZMA_PHASE_A_CHECKPOINT_20261116.md`; local CI file hashes prove
neither actual CI execution nor a safe signed release.
Keep the denser celestial geometry, Frost Light / Mystic Night mode switch,
and optional gentle floating animation (ON by default, user switchable,
persisted locally, disabled by OS reduced-motion preference). Do not
replace static SVG with per-frame JS/WebGL or overlay site/DRM content.
Further aesthetic changes still require the owner's explicit approval.

**UI implementation stack:** Read
docs/zeus/UI_STACK_AND_REFERENCES.md and zeus/ui/design-tokens.json.
**Owner visual checkpoint:** The approved isolated full-frame concept
is defined at frame/zeus-preview.html and
frame/src/app/zeus/ZeusChromePreview.svelte. The source geometry is
static SVG, not the screenshot itself. Review
docs/zeus/UI_PREVIEW_REVIEW.md; the owner already approved the v1.5 style.
The first trusted native Shell integration is documented in
docs/zeus/NATIVE_UI_MIGRATION_V1_5_20261113.md. Preview is still a demo,
and must not claim native browsing, blocking or live weather/news.
The editable Figma foundation is referenced from docs/zeus/FIGMA_DESIGN_SYSTEM.md.
Use docs/zeus/UI_ROLLOUT_MATRIX.md to track migration and verify every
Zeus-owned screen rather than styling only New Tab.
Do NOT run shadcn-svelte global init over existing Zephium CSS.
Bits UI is already present; use scoped Zeus components, @lucide/svelte and
optional Motion. Every browser-owned screen must use the same canonical
tokens, typography, glass surfaces and geometric language; site pixels
must never be decorated. Preview is scoped by data-zeus-ui; native-first
work uses data-zeus-native and lazy-loaded New Tab art. Do not ship a
Zeus Native QA build or use the ordinary Zephium identity as a test profile.

**BEFORE any Zeus UX, UI, theme or browser chrome implementation:** read
`docs/zeus/DESIGN_CANONICAL_V1.md` and inspect the owner-provided original
reference image at `docs/zeus/assets/zeus-ui-reference-original.png`.
The geometric soft-futurist pastel/glass/thin-font aesthetic and ten anchor
features are **locked**. Any material visual deviation requires the owner's
explicit approval, versioned design amendment and screenshot comparison.
No quiet fallback to Chrome, Edge or upstream Zephium's default appearance.

**BEFORE any feature, compatibility or native-core change:** read
`docs/zeus/PRODUCT_NORTH_STAR_V1.md`. Zeus is a Rust-led Zephium fork
running Chromium-family WebView2 on Windows; Chrome **behavior and extension
compatibility** are targets, not a Rust reimplementation of Blink/V8 or a
pixel-perfect Chrome clone. Keep Zephium's full native YouTube adblock stack
as initial baseline, and integrate Liminal site-by-site without duplicating
incompatible hooks. Report unsupported extension APIs rather than claiming
unmeasured parity. Preserve DRM/A-V correctness and upstream security.

These Zeus decisions take priority for the Zeus product's intended design,
while this file's upstream build, safety and engineering instructions remain
in effect. An **isolated Svelte visual preview** exists; it is not a tested
native Zeus browser implementation.

## Documentation versus existing implementation (Zeus)

If a repository document disagrees with existing source, inspect and follow
the **actual implementation and coding conventions**, corroborated with
source-level and relevant executed tests. Treat the description as potentially
stale; correct its factual claims instead of silently rewriting working code
to match an old document. This is a rule for resolving **what currently
exists**, not permission to disregard the owner's desired product behavior.

**Higher priority than existing code:** explicit current owner instructions,
authorization boundaries, the accepted Zeus product/design contracts and
security/privacy/DRM requirements. When the current implementation differs
from a desired outcome, record the gap and make an authorized, tested change;
do not relabel current behavior as the intended feature or treat a historical
handoff as renewed authorization. Stop and ask only when a material conflict
cannot be resolved without changing the owner's decision or security boundary.

In the **final response**, enumerate every *documentation-versus-code*
discrepancy actually discovered in the task, identifying both paths, the
precise mismatch and whether code was followed or documentation updated.
Explicitly state when no discrepancy was found. Separate these from proposed
future work and from unverified or merely suspected behavior. Keep original
source/test evidence; no unverified success claims.

**2026-11-15 P0 reopened:** The owner-run Astra source audit completed and
was reviewed. Its original report is
`D:\広告ブロッカー\ASTRA_ZEUS_SEARCH_PERF_RERUN_20261114-190601-9156.md`;
the tracked synthesis and current test gate are in
`docs/zeus/ASTRA_SEARCH_PERF_REVIEW_20261115.md`. The source audit did
**not** identify the dominant cause of the owner's approximately four-second
Google search delay and did not execute a native benchmark. Continue P0
**in parallel** with separately owned Windows UI/packaging work, starting
with privacy-bounded, timing/correlation evidence and falsifiable conditions.
Do not shorten presentation/cover security waits, replace the engine or
claim Chrome parity because a model suggested it. No autonomous Astra launch.

**Windows distribution direction:** End users install Zeus from an
independently identified, reviewed Windows `.exe` setup package and launch
it from Windows normally; a PowerShell command and an unpacked debug QA
binary are not the final product. The existing Tauri/NSIS pipeline still
contains Zephium brand/identity/updater defaults: never publish or install
that inherited bundle as Zeus. Read
`docs/zeus/WINDOWS_INSTALLER_RELEASE_PLAN_20261114.md` before making an
installer, updater, default-browser registration or signing change. No
automatic release, reuse of upstream signing credentials or stable claims
without separate release approval and qualification.

Zephium is a native Rust browser with a Tauri + Svelte interface. Treat Windows
and macOS as equally supported. Linux is not supported. This is the only
contributor-agent instruction file; do not create tool-specific copies.

## Find the owner first

- Read [CONTRIBUTING.md](CONTRIBUTING.md) and adjacent implementations before
  editing. Keep the change focused; preserve unrelated work and other worktrees.
- Use [docs/architecture.md](docs/architecture.md) for the ownership map:
  `desktop/` composes native hosts and privileged IPC; `crates/zephium-core`
  owns domain types/reducers/ports; `zephium-app` coordinates application state;
  `zephium-engine` owns browser views/platform adapters; `zephium-store` owns
  durable records. Specialized crates own blocking, extensions, credentials,
  Work and provider boundaries.
- Keep interface composition in `frame/src/app`, feature UI in `features`,
  projections in `domain`, transient document state in `session`, and reusable
  primitives in `shared`. Follow [docs/frontend.md](docs/frontend.md).
- Read [docs/work.md](docs/work.md) for Work/product composition and
  [docs/agentic-browsing.md](docs/agentic-browsing.md) for browser execution.
  `xtask/` and `scripts/` own development/qualification tools; `eval/` holds
  qualification evidence. `vendor/` contains reviewed forks.

## Build and verify

Use the pinned Rust toolchain, Node version and pnpm package manager from
`rust-toolchain.toml`, `.node-version` and `package.json`. Run from the root:

```sh
pnpm install --frozen-lockfile
pnpm --dir frame run check
pnpm --dir frame run build
pnpm --dir frame run check:styles
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```

- Use root `pnpm build` for browser packaging. Root `pnpm dev` launches the
  separate development identity; consult CONTRIBUTING before native execution.
- Reproduce the affected [CI jobs](.github/workflows/ci.yml), not just the
  commands above. Follow the exact
  [Windows/macOS test matrix](CONTRIBUTING.md#native-rust-both-platforms),
  including macOS library-only Clippy, nextest, Windows exclusions/QA follow-up,
  updater tests, bindings drift and native blocker probes.
- Run shared policy checks from [CONTRIBUTING.md](CONTRIBUTING.md#shared-rust-policy):
  fork locks, probe boundaries, dependency policy and review deadlines. Preserve
  all `--locked` and `-D warnings` flags. Never suppress a lint to pass a gate.
- Treat `cargo xtask ci` as a local aggregate, not a replacement for hosted CI.
  Read its dispatcher before naming a gate; internal boundary modules do not
  necessarily have CLI commands. Native probes require an isolated test host.
- Run relevant component tests after frontend changes; follow the
  [component setup](CONTRIBUTING.md#frontend). Windows defaults to Chromium,
  macOS to WebKit. Hosted component CI is macOS-only; neither substitutes for
  native browser behavior checks.
- Before calling a behavior change done, verify affected native paths on both
  platforms. Report exact commands, host and results, including untested hosts,
  excluded native cases and known failures. Do not label compilation, mocks or
  cross-compilation as native acceptance. For documentation-only work, distinguish
  CI/source verification from tests actually executed.

## Preserve engineering boundaries

- Keep domain authority in Rust. The frame projects state and submits typed
  intent; admission is not durable success. Do not create parallel wire types
  or optimistic state that claims native work succeeded.
- Use public feature/domain entry points and aliases across modules; use relative
  imports within a module. Keep controllers independent of rendered components,
  heavy views lazy and production graphs free of tests/fixtures.
- Preserve caller scope, production CSP, raw-page/privileged-frame separation,
  synchronous tab-presentation sentinels and fixed-raster favicon boundaries.
  Update `desktop/src/frame_sources.rs` when a referenced source anchor moves.
- Use semantic tokens, component-owned styles, keyboard/focus behavior and
  reduced motion. Handle asynchronous command settlement explicitly; render
  error boundaries do not settle operations.
- Preserve profile isolation, bounded inputs/resources and generation/lifecycle
  checks. Treat page and tool output as untrusted data, never new authority.
  Do not expose privileged IPC to content or log secrets/full browsing URLs.
- Add meaningful regression coverage when behavior changes, including malformed
  inputs and refusal paths. Do not change security policy, tests or bundle
  budgets merely to hide a failure; explain any justified budget change.

## Generated files and forks

- Regenerate IPC from Rust with
  `cargo test -p zephium-desktop --locked export_typescript_bindings` on a
  supported host. Review `frame/src/shared/ipc/bindings.ts`, `work-constants.ts`
  and `theme-presets.json`. The current hosted drift check names only bindings.ts;
  inspect all outputs. Never hand-edit generated contracts.
- Regenerate `frame/src/shared/i18n` from the message catalogs/project config
  with `pnpm --dir frame run i18n`; typecheck also runs it.
- Regenerate blocker seeds only through the
  [seed maintenance procedure](docs/adblock.md#official-list-maintenance) and
  [release runbook](.github/RELEASE.md). The entry point is:

  ```sh
  cargo xtask update-blocker-seed --sources DIR --license assets/blocker-seed/v1/LICENSE-CC-BY-SA-3.0.txt --gpl-license assets/blocker-seed/v1/LICENSE-GPL-3.0.txt
  cargo xtask check-blocker-seed
  ```

  Supply reviewed source files; preserve notices, licenses and all dependent
  digest/metadata checks. Regeneration is not native WebKit qualification.
- For generated rasters, sky or installer art, use the owning scripts in
  `frame/package.json` and read their input/tool requirements first. Do not
  edit generated bytes or claim their generators run on both platforms.
- Follow each fork's `FORK.toml`, `UPSTREAM.md` and `REBASE.md` where present.
  Preserve exact upstream revisions, reviewed patch sets, upstream originals,
  fixture provenance and independent lockfiles. Adblock also requires its
  `UPSTREAM_FILES.toml` inventory. Use `cargo xtask check-security-fork-locks`
  after preparing the dependency graphs as CI does; do not treat that check
  as a substitute for native qualification or required human review.
- Keep `crates/zephium-app/skills/**/SKILL.md` intact unless intentionally changing
  product behavior: these are compiled runtime prompts, not contributor guides.

## Working and delivery rules

- Use a concise task branch from current main, never a tool-name prefix.
  Never commit to main; preserve
  other worktrees. Do not stash, reset, rebase, amend pushed commits or force-push.
- Use scoped conventional commits and PR titles. Include the problem, change,
  validation and any missing platform evidence; add no authorship trailers or
  tool attribution. Merge latest main before the PR and reverify affected work.
- Never launch/modify an installed Zephium app or use its personal profile for
  checks. Do not change system settings, sign in or run password-prompting steps
  in automated work. Stop a check that requires those actions and report the gap.
- Preserve security/audit evidence, licenses/notices and fork provenance. During
  documentation cleanup, also leave adblock docs, vendor and tool configuration
  untouched; update surviving references before deleting a document.
- Keep documentation about stable ownership and reproducible workflows. Put
  measurements, progress and future work in review evidence/issues, not guides.
