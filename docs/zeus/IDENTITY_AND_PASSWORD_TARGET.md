# Google / YouTube sign-in and local password management — product gate

**Owner-requested product target, 2026-11-13. Source-level native WebView2
autofill is partially wired, but the user-facing manager and Windows native
acceptance are not complete. Updated source audit: 2026-11-18.**

## Required user outcome

1. Ordinary browser use on Google and YouTube should include **secure Google
   Account sign-in and persistent signed-in browsing** in Zeus, subject to
   actual upstream authentication feasibility and user acceptance.
2. Zeus should provide local site password saving, confirmation for save/
   update, edit/delete controls, and ordinary autofill. Users can disable
   autofill and clear a profile's credentials. **Google Chrome Sync is not
   required.**
3. Full Microsoft Edge and embedded WebView2 are different browser products.
   Login working in Edge does not mean the same flow works in WebView2.

## Platform constraints

- Microsoft documents Google's restriction on OAuth in embedded WebViews,
  **including WebView2**. Google and YouTube sign-in in the current Zeus
  renderer is a known feasibility risk, not an implemented capability.
- Google's OAuth policies prohibit developer-controlled embedded user
  agents for authorization. Never spoof User-Agent to bypass the restriction,
  scrape credentials, copy authentication cookies across profiles, or
  intercept OAuth tokens through untrusted page APIs.
- Evaluate a supported system-browser/native OAuth flow where appropriate,
  but do not assume it transfers a signed-in Google/YouTube browser session
  into the separate Zeus WebView2 profile. Test the website experience.
- WebView2 offers configurable password autofill, disabled by default.
  Evaluate this existing feature before making a second custom password
  vault. Credential data must have OS-protected storage, origin-bound
  filling, per-profile separation, explicit user controls, and must never
  be logged or exposed to arbitrary Svelte/extension/page IPC.
- If Google/YouTube web sign-in is blocked by the embedding architecture,
  report this before claiming Chrome replacement readiness, document
  compliant alternatives, and request an explicit decision if a browser
  engine/platform architecture change becomes necessary.

## 2026-11-18 source/official-API reconciliation

- `crates/zephium-engine/src/host/construction.rs` starts raw content views
  with `with_general_autofill_enabled(false)` and then **attempts**
  `ICoreWebView2Settings4::SetIsPasswordAutosaveEnabled(true)` and
  `SetIsGeneralAutofillEnabled(true)` for non-ephemeral human tabs. Failure is
  logged but nonfatal. It does not prove a Save/Update dialog or subsequent
  filling works in the owner's Windows QA build.
- `desktop/src/platform/windows.rs` and
  `crates/zephium-engine/src/platform/windows/mod.rs` enforce disabled
  password/general autofill for privileged or generic views. Those independent
  security surfaces must stay disabled. The ordinary persistent human-view
  opt-in must not be misreported as a global setting for every surface.
- `desktop/src/browser_credentials.rs` still reports
  `system_password_autofill=false` on Windows, despite the attempted human-tab
  enablement. It is an **incomplete capability projection**, not native proof
  that the browser has no autofill logic. There is no Zeus-owned password
  edit/delete/disable UI. Reconcile the projection only after measuring
  actual profile-level state and an authorization-safe user control.
- Microsoft's WebView2 Settings4/Profile6 API describes save/update prompts
  and autofill, with values shared by views belonging to the same native
  profile. Disabling password autosave does **not** necessarily suppress
  filling previously saved passwords. Hence a Zeus disable/autofill-clear
  control needs separate tests; toggling this flag alone cannot satisfy it.
- Native Google/YouTube website login remains **NOT_TESTED** here and a
  **policy-constrained architecture risk**. A system browser OAuth login for
  Zeus's own app is not a substitute for a signed-in google.com/youtube.com
  browsing session in the WebView2 profile. No UA spoof, cookie transfer or
  token scraping is permitted.

## 2026-11-18 native profile verification implementation

- `crates/zephium-engine/src/platform/windows/mod.rs`
  `enable_persistent_human_autofill` now checks that a native
  `ICoreWebView2_13::Profile` is **not InPrivate**, applies both Settings4
  autofill controls, and reads back **both independent values on that same
  native `ICoreWebView2Profile6`**. No saved credential, profile identifier,
  form input, origin or cookie is read.
- `host/construction.rs` uses this helper only for persistent human views,
  after the controller's existing security/persistence checks and before
  the first untrusted page navigation. An unsupported API or unverifiable
  property does **not** abort normal browsing; it explicitly refuses to
  claim password readiness. In the isolated QA feature, setting
  `ZEUS_CREDENTIAL_QA_TRACE=1` **before launch** emits only
  `zeus-credential-qa: human-profile-autofill-verified=true|false`.
  The trace is process-local capability evidence, **not evidence that a
  password was saved, filled, persisted or OS-protected**.
- Microsoft explicitly defines Settings4/Profile6 values as **shared within
  each native WebView2 profile**. Privileged/agent/bootstrap views that
  disable these properties must be isolated or their lifecycle must be
  reviewed to prevent cross-controller policy flips. Do not expose global
  `system_password_autofill=true` in `browser_credentials.rs` on the basis
  of one view's readback; it lacks a profile-specific current-state report.

### Google web sign-in architecture decision (blocked, not a bypass task)

Microsoft's published WebView2-vs-Edge feature matrix expressly states that
Google authentication is disabled in embedded webviews **including WebView2**.
This makes Google/YouTube website login a structural blocker under the
current renderer, independent of password-save API success.

| Path | Outcome against owner requirement | Decision state |
| --- | --- | --- |
| Keep WebView2 | Preserve existing Windows QA, Rust host, blocker and Work, but Google website login is not a supported acceptance path | Allowed to continue ordinary compatibility/credential work; G1a remains BLOCKED |
| System-browser OAuth/WAM | Supported for **Zeus's own account authorization**, but does not create a signed-in google.com/youtube.com session in WebView2 | Not a solution to required site login |
| Revisit a true standalone browser architecture | Potential route to website-login parity, but requires research into Google policy, MV3 support, DRM, migration cost and security/upgrade ownership; replacing WebView2 with another embedded webview alone offers no guarantee | **Owner architecture decision required before implementation** |

Official evidence: https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/browser-features
and https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2profile6 .

**Next native gate on a disposable Zeus QA profile:** use only newly-created
test credentials on a harmless controlled HTTPS test site; verify Save/Update
prompt, fill only on matching origin, rejection at a different origin,
restart persistence, separate profile and InPrivate isolation. Then test
toggle and clear semantics (including a previously saved value), ensuring
credentials never enter Svelte IPC, logs or diagnostic exports. Compare the
Google/YouTube sign-in screen separately without entering the owner's real
credentials. A blocked OAuth policy is not repaired by implementing a native
password manager. Do not change the engine architecture without the owner's
decision.

## 2026-11-25 native password autosave settings foundation

- The existing main-chrome `browsing_data_call` admits typed password
  autosave reads, writes and separately confirmed password erasure for
  the focused durable profile. Private and nonfocused profiles are refused.
  Windows stores a single durable autosave preference under the app-owned
  profile root. The default for existing profiles remains enabled.
- Password saves use WebView2 Profile6 and return the requested preference
  alongside the effective native readback, if available. The legacy
  `system_password_autofill` field still projects system integration
  capability and is independent of this profile-level state.
- Profile6 disabling autosave suppresses saving and prompts. Previously
  saved passwords can still fill. General form autofill excludes passwords.
  The separate erasure uses the password-only WebView2 browsing-data mask
  after trusted chrome expressly confirms the request. It does not enumerate
  or return any credentials. Individual credential listing, editing, and
  erasure have no supported WebView2 interface in this path.
- The settings view and all Windows live behavior remain **NOT_TESTED**.

## Acceptance gate

Native Windows cases: login, restart persistence, logout, multiple
profiles, incognito isolation, credential save/update/edit/delete/fill,
origin mismatches and permission separation. Mark each PASS, FAIL, BLOCKED
or NOT_TESTED. UI prototypes and unit tests are not native acceptance.

## Official references

- https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/browser-features
- https://github.com/MicrosoftEdge/WebView2Feedback/issues/1647
- https://developers.google.com/identity/protocols/oauth2/policies
- https://developers.google.com/identity/protocols/oauth2/native-app
- https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2settings4
- https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2profile6
