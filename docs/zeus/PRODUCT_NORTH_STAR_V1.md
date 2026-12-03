# Zeus Browser — Product North Star and Compatibility Contract v1.0

**Status:** Product goal and boundaries confirmed by owner on 2026-11-13.
Native browser integration is not thereby claimed complete or tested.
**Date:** 2026-11-13 JST.

## Product mission

**Zeus is a Rust-led browser built on Zephium, aiming for practical Chrome
compatibility through a Chromium-family engine on Windows, strengthened by
Liminal Shield's site-specific ad protections, with an original crystalline
soft-futurist user interface.**

日本語：**「ZephiumとLiminalの資産を継承し、Chrome級の実用互換性、
真正な動画再生、強力な広告対策、独自の近未来UIを両立するRust主体のブラウザ」**

This is not a ground-up Rust rewrite of Google's Chrome or Chromium engines.
Reinventing Blink/V8 would squander our existing browser foundation.

## Three independent meanings of "Chrome compatibility"

| Area | Zeus goal | Boundary |
| --- | --- | --- |
| Web rendering | Chromium-like standards behavior by reusing Edge WebView2 on Windows | A Chromium-family engine is not the Google Chrome binary |
| Extensions | Prefer Zephium's existing Chrome MV3 installer/runtime; implement only missing high-value APIs safely | Not all Chrome APIs/extensions are provided by WebView2 |
| Daily browser functionality | Familiar tabs, search/URL, history, bookmarks, downloads, profiles, private windows, permissions, shortcuts and DevTools | Similar behaviors, **not Chrome-looking UI** |

Edge and Chrome are both Chromium-family browsers. WebView2 uses Microsoft
Edge's rendering technology, but is an embedded runtime rather than a
complete Chrome browser. Chromium parity does not automatically include
Google account sync, Chrome-proprietary services or its update system.

**Rust = trusted browser core, policies and native adapters.**
**WebView2 = site rendering/JavaScript engine on Windows.**
**Svelte/Tauri = the protected Zeus UI and interaction layer.**
Zephium's macOS implementation uses WebKit; Windows is first target.

## Everyday account sign-in and passwords — owner-confirmed target

The desired daily Chrome replacement includes Google/YouTube account sign-in,
restart-persistent sessions and Zeus-local password save/autofill. Google
Chrome Sync is not required. This is a product goal, not a working feature.
See [IDENTITY_AND_PASSWORD_TARGET.md](IDENTITY_AND_PASSWORD_TARGET.md)
for security, official OAuth restrictions and the required feasibility gate.

**Edge is not WebView2:** Google authentication in the complete Edge browser
does not prove it is allowed in a WebView2-embedded browser. Use compliant
authentication only. If the current engine cannot meet the goal, bring
architectural choices to the owner rather than quietly skipping login.

**Owner scope decision, 2026-11-18:** Google/YouTube sign-in parity is
**DEFERRED** for the current WebView2-based Zeus, not a reason to stall
ordinary browsing, blocker, UI, performance, Work or installer engineering.
Do not start an engine rewrite, Google OAuth bypass, cookie migration or
repeat feasibility research without a new owner decision. The original
Chrome-replacement acceptance limitation remains documented and must not be
misrepresented as PASS or silently dropped from the long-term product goal.

## Work and Native Developer Agent — future differentiation

Preserve the upstream Zephium Work workspace, task execution, conversation,
retained browser pages and trusted permission/approval infrastructure.
Zeus should offer an optional **general-purpose Native Developer Agent**
*inside Work*: browser-owned observations of DOM, Console, Network,
performance and available media state, correlation and safe diagnostics,
with distinctly authorized control/replay where appropriate.

This is for ordinary Web app and browser investigation **independently of
Liminal Shield or YouTube**. Site-specific event adapters are optional.
Reuse Rust security boundaries and existing Work mechanisms, rather than
rebuilding an AI runtime or granting models unrestricted CDP/JavaScript.
See [NATIVE_DEVELOPER_AGENT_TARGET.md](NATIVE_DEVELOPER_AGENT_TARGET.md)
for candidate APIs, source inventory, Phase 0–4 gates, privacy and
stop conditions. **Not implemented or native verified.** Plan early, but
execute after baseline browsing, identity/password feasibility and UI review.

## AI-led maintenance and upstream tracking

The owner-approved [maintenance contract](MAINTENANCE_STRATEGY_V1.md)
delegates the Windows WebView2 Evergreen engine and runtime security updates
to Microsoft. **Zeus still owns compatibility, SDK/binding updates,
credentials, extensions, Work, DRM and the release pipeline.**
The external Zeus Maintenance Agent (ZMA) will eventually prepare isolated
upstream/dependency updates and impact-based Windows QA; it is not the
user-facing Developer Agent. Start with local read-only Git/lockfile/CI
audits. High-risk changes and publication require independent approval;
automatic merging and releases are currently disabled.

## Ownership and reuse

### Zephium: inherit the complete browser foundation

Reuse its Rust/Tauri/WebView2 shell, tabs, profiles, history, downloads,
extension runtime, security boundaries, native blocker and original
scriptlet/filter integration. Keep upstream attribution, licenses and
updatable lineage. Do not fork Chromium unless a *measured* requirement
cannot be solved with WebView2/native adapters.

**YouTube**: for the first Zeus browser baseline use **the complete original
Zephium native YouTube/adblock chain** (native network blocker, filters,
scriptlets and its browser-engine integration), without Liminal's YouTube
forceResume/retry/diagnostics enabled. The Liminal Chrome extension v90
Zephium-JS-only trial had two ads and Slow, so it cannot stand in for this
native browser baseline. No claim of full Zephium success without testing.

### Liminal: preserve and adapt proven work site by site

Retain code, failure analyses and learned strategies for Prime Video,
Twitch, Zeta, Abema, TVer, Spotify and YouTube. Historical owner reports
are valuable evidence, but current behavior and DRM must be revalidated.
The owner clarified on 2026-11-14 that Zeus's **shipped advertising protections
must be native browser functionality**, requiring no extension installation.
Existing MV3 remains an optional isolated comparison/compatibility fixture,
not the production delivery path. Install only the necessary site-scoped,
builtin Rust/WebView2 adapters with policy-aware disable/rollback. Where
extension APIs fail or overlap native behavior, never duplicate hooks. Do not
claim a JS-free implementation: page APIs may require browser-owned, guarded
document-start JavaScript. No blanket copy of old hooks.

## Priorities (highest to lowest)

1. Correctness, account security, privacy, genuine A/V and safe DRM.
2. Chrome-compatible browsing and meaningful Chrome extension support.
3. Site-specific blocking without ads, warnings, freezes or video regression.
4. Startup, latency, resource use and upstream upgradeability.
5. Zeus's locked design canonical (required throughout, not optional).

**2026-11-19 owner acceptance clarification:** Safety must be enforced
inside the native trust/permission/expiry architecture, **not** by exposing
internal preflight/lease/Stop sequences as multiple user actions. In normal
use a feature needs a single clear entry point, with any required OS consent
at the native security boundary. Developer Agent diagnosis must be useful to
non-engineers; deeper metrics are opt-in *detail*, not required workflow.
Eliminate reproducible Zeus-owned errors/warnings at their cause and preserve
the diagnostic evidence; third-party website logs and intentionally synthetic
fixture errors are not proof of a Zeus runtime failure. Desktop GUI inspection
or automation requires the owner's **new explicit permission** before use.

## Definition of done, by gate

**G0 upstream baseline:** Zephium builds on Windows with a separate
profile; document versions, native blocker baseline, media and toolchain.

**G1 browser UX:** navigation, tabs, windowing, URL/search, history,
bookmarks, downloads, private profiles, shortcuts, permissions and
DevTools, password save and autofill. Preserve Chrome-style *interaction
expectations*. Credentials must be OS-protected and origin/profile isolated.

**G1a identity:** Google and YouTube website login, logout, account state
after restart and profile isolation have separate PASS / FAIL / BLOCKED /
NOT_TESTED gates. Never confuse system-browser OAuth with a transferred
Google/YouTube session inside Zeus.

**G2 extensions:** version-pinned MV3 API/permission matrix and curated
real Chrome Web Store extension cohort. Each case must be PASS, FAIL,
UNSUPPORTED or NOT_TESTED. No blanket "100%" claim; no unsafe IPC bridge.

**G3 site parity:** initial Zephium YouTube baseline; then individual
Liminal site adapters with A/V, ad, speed, popup, quality, DRM and
SPA selected-video identity acceptance. Avoid simultaneous confounds.

**G4 design:** compare actual screenshots with DESIGN_CANONICAL_V1.md
at reference and compact sizes for tab bar, omnibox, side rail, NTP,
history, bookmarks, downloads, extensions and settings.

**G5 safe release:** independent Zeus product identity, copyright/OSS
notices, trademark/license clearance, signed updates, profile isolation,
regression coverage and security update policy.

**G6 Work and Native Developer Agent (independent AI product gate):**
inherit the existing Zephium Work conversation, task execution, approvals,
retained browser resources and Windows browser observation without regression.
**Phase 0** audits actual Windows operation and reuse; do not substitute
source inventory for runtime qualification. After owner-approved UI and
critical native identity/password feasibility, qualify a **single consented
ordinary tab** for bounded, redacted, read-only DOM/Console/Network
observations, native start/stop, navigation/profile invalidation, and a local
report on a non-Liminal test Web app. Only afterward add correlated timing
and separately authorized reversible control. No unrestricted CDP/JS access
to an AI actor. The dedicated target and status remain
`NATIVE_DEVELOPER_AGENT_TARGET.md` / `zeus/product.json`.

**G7 ZMA maintenance (independent external AI maintainer gate):** maintain
an offline, read-only Git/upstream-ancestry/lockfile/CI/license audit before
any isolated update branch or impact-based Windows qualification. Unattended
upstream merges, code signing and stable publishing are **not** a required
pre-release autonomous capability and remain disabled unless separately
approved and proven safe. ZMA is not the Work/Developer Agent. A simulated
test or source-only audit never establishes an automated release PASS.

## Explicit non-goals

- Rewrite Blink/V8, Chromium or WebView2 from scratch in Rust.
- Pixel-for-pixel clone of Chrome, Edge or Zephium's original UI.
- Google account sync/service cloning or unsupported DRM circumvention.
- Claim universal Chrome extension compatibility without evidence.
- Promote Liminal's failed YouTube v90 script-only mode as a success.
- Dilute the owner's geometric pastel UI for implementation convenience.
- Modify the existing Liminal runtime during Zeus specification work.

## Product-versus-technology decision

**Target:** daily practical substitutability with Chrome on defined
browser features and site/extension cohorts. **Aspiration:** close
high-value compatibility gaps over time.

**Not target:** literal full Chrome implementation in Rust, which would
require a different, high-cost Chromium/browser-services project.
Changing this boundary requires an explicit owner decision; it is not
silently authorized by the word "complete".

## Owner roadmap & future publication notes (2026-12-03)

- **Zeus Work AI-First & Anti-Over-Harness Philosophy (2026-12-04):** Zeus Work is
  designed on the premise that AI is the primary actor and consumer. Prioritize
  maximizing the completeness, accuracy, and structural richness of information
  given to AI—explicitly distinguishing zero, missing, and unobserved—over human
  readability. Provide general, composable primitives rather than heavy
  harnesses, rigid workflows, or non-security guardrails that will become
  obsolete and constrain stronger future models. Keep hard restrictions strictly
  scoped to security, privacy, and consent (cookies, passwords, auth tokens,
  payments, OS/host safety).
- **Future OSS release intent:** The owner intends to eventually publish Zeus as
  Open Source Software (OSS). Keep commit history free of secrets, personal
  profile data, and non-redistributable binaries; preserve upstream Zephium and
  third-party license/notice attribution; and keep owner-only QA/developer
  tooling (`zeus-native-qa` and the localhost Owner MCP bridge) cleanly isolated
  from public builds.
- **Owner-only native debugger & OS-level MCP architecture (future goal, not shipped to end users):**
  Build a dedicated native debugger and OS-level MCP structure strictly for the
  developer/owner's own local workflow to make browser/system lightweighting and
  performance optimization dramatically faster and easier. Keep it strictly
  separated from any public/distributed Zeus release build.

This is a design contract, not proof of a working or shippable Zeus build.
