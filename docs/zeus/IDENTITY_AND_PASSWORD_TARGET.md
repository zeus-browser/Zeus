# Google / YouTube sign-in and local password management — product gate

**Owner-requested product target, 2026-11-13. Not yet implemented or
qualified on the native Zeus runtime.**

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
