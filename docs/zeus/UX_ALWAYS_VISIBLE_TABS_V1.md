# Zeus navigation UX — permanent visible tabs (owner decision)

**2026-11-14 | Windows-first implementation | owner-requested**

**2026-11-19 owner amendment — supersedes the permanent 56px left rail:**
Ordinary Browse now uses **only the permanent top controls**. In addition to
tabs/address/Back/Forward/Reload, the second top row owns Work/Browse,
History, Downloads, a native Tools/Settings menu (Notes/Tasks/Time/Bookmarks/
Settings), and a native Profile menu. Inactive Browse has no occupying left
rail or edge-hover popover. The inherited left infrastructure remains only
as the required **contextual** Settings navigation, Work controls or an
explicitly opened tool panel; closing the destination returns the space to
the page. This preserves native WebView2 content placement and avoids a
missing function when discarding the old everyday rail. Code/UI contract and
scoped state tests passed; the latest Windows QA build must be manually
rebuilt and exercised before claiming actual native UX PASS.

## Why

The inherited Zephium UX hid the only tab list and address/navigation
controls with its left sidebar whenever an external website occupied the
window. Users had to move the pointer to the left edge to find their tabs.
GitHub/YouTube links opened from the Zeus New Tab were real native tabs,
but the chrome became hidden by this same layout rule. This is a navigation
discoverability and interaction-cost defect, not a website-rendering defect.

**Approved Zeus contract:** Ordinary browsing always has a compact top
tab strip and back/forward/reload/address bar. Opening any shortcut,
switching a tab, or navigating to a website must never hide it. The narrow
left rail hosts auxiliary Work, history, notes, bookmarks, downloads and
settings, not the only tab list. The bar preserves v1.5 Olympian Poise and
80–125% UI-density settings. A window-filling fullscreen website/video may
use the whole surface.

## Implementation

- `ZeusTopChrome.svelte` consumes the authoritative `tabs` projection.
  Selecting a top tab uses native `tabs.activate` from Browse and Work.
  The other controls use `tabs.close`, `tabs.open`, `tabs.backActive`,
  `tabs.forwardActive` and `tabs.reloadActive`.
- One real `AddressField` stays mounted in the top strip, preserving its
  security/origin display and the site menu, blocker controls, extension
  actions and address editing. No duplicate omnibox is rendered in the
  left rail.
- The native trusted presentation barrier requires exactly one matching
  `[data-zephium-tab-id]` within `.zeus-top-tabstrip` for the current tab,
  its URL/revision, an exact-title `[data-zephium-tab-label]` and the
  address input. Other surfaces can show the same tab.
  The top strip carries those values directly from the native projection;
  do not remove them or invent client-generated IDs.
- **Historical 2026-11-14 behavior (superseded):**
  `enableZeusPersistentRail` selected a compact, always-present auxiliary
  rail. The 2026-11-19 implementation instead hides it for ordinary Browse
  while preserving contextual Settings/Work/tool panels.
- Windows WebView2 site content is a **separate native child view** above the
  Tauri Chrome WebView. The 76px top strip needs the same **76px native
  page-rect reservation** (`layout::Metrics.caption`), so normal site
  content begins at 84px including the original 8px top gutter.
  Full-window website fullscreen removes that reservation. CSS alone would
  leave tabs physically obscured behind the website view.
- A plain New Tab shortcut click navigates the current tab. Ctrl-click or
  Cmd-click requests a new tab through the same native URL command.
- Zeus-facing 'Zephiumに質問' and the assist placeholder are presented as
  Zeus, while the original upstream account/provider/API identifiers and
  translation keys remain untouched.

## Acceptance matrix

| Test | Required result |
| --- | --- |
| One trusted address input and projected tab row | Exactly one active of each |
| New Tab and site navigation | Header remains visible without hover |
| GitHub/YouTube shortcut | Plain click navigates the current tab. Ctrl/Cmd requests a new tab. The tab bar persists. |
| Tabs | Switch/close/open, active title and URL update |
| Address | Native presentation barrier, back/forward/reload, URL editing |
| Work | Work canvas remains accessible; tabs remain discoverable |
| Light/dark and 80–125% controls | v1.5 appearance retained |
| Video/browser fullscreen | No top-gap cropping of window-filling site |
| Negative | No privileged page/host injection, no duplicate address input |

## Windows native QA evidence — 2026-11-14

The isolated `Zeus Native QA` Windows binary built successfully with
`zeus-native-qa` under the MSVC developer prompt and an ASCII
`CARGO_TARGET_DIR`. WebView2 Evergreen `157.0.4341.46` started, and the
private `app.zeus.native-qa` profile was the only application data
directory created or used; the ordinary `app.zephium` folder remained
absent.

- **PASS — visible tabs without hover:** the initial Zeus New Tab
  displayed the real projected tab row, the 76px tab/navigation strip, and
  one address field across the top. The narrow left rail held auxiliary
  controls.
- **PASS — shortcut:** clicking the visible GitHub shortcut created a new
  selected native tab. The top toolbar remained shown throughout
  navigation, and the URL changed to `github.com`.
- **PASS — real external content:** the real GitHub Japanese home page
  rendered below the bar. The browser UI did not disappear or overlap
  GitHub's page header. This was visually checked in the running Windows
  app and via accessibility for the privileged chrome before and the
  website after navigation.
- **PASS — native presentation contract:** the site reached visible page
  content with the new tab ID/title/URL/projection attributes in the top
  row and the real preserved address field. No JS-based synthetic fake
  tab was used.
- **PASS — assistant brand entry:** after correcting and rebuilding, the
  actual Windows QA accessibility tree and screenshot showed the `Zeus AI`
  heading together with the `Zeusに質問…` composer. The no-model help line
  was rebranded in source and covered by contract tests; that conditional
  message was not visible in the final running QA screen. Upstream account
  APIs and hosted provider identities are unchanged.

## Recovery follow-up — 2026-11-14

The earlier result survived the interrupted chat at clean commit `6643912`.
Additional isolated native UI checks:

- **PASS:** switching Browse ↔ Work retains the top navigation; clicking a
  browsing tab from Work opens a browser pane over the Work canvas instead
  of discarding the Work session.
- **PASS:** using the visible top tab controls to activate, close, and
  create normal tabs; after closing an active page, the next site renders
  and the upper strip stays visible.
- **PASS:** directly editing the top address to navigate
  `github.com → example.com`, then using the visible Back and Forward
  buttons to traverse both sites. The native page continues to begin
  below the chrome.
- **OBSERVED DEFECT:** opening Settings with a permanently 56px-wide rail
  clipped the navigation labels and Settings search input.
- **CODE FIX:** automatic *unpersisted* sidebar expansion while Settings
  is visible; all ordinary Browse/Work modes retain the compact auxiliary
  rail. The top tab strip is unaffected. **Native recheck required** before
  classifying this as a native PASS.
- **CODE FIX:** product-owned browser labels rebranded from Zephium to
  Zeus across all 13 locales via
  `scripts/zeus/rebrand-product-i18n.mjs`, with explicit keys and
  `--check` idempotency validation. Hosted Zephium AI, its real
  account, server, billing and plan identity remain Zephium.
  General Settings replaces the inherited Zephium icon with Zeus's
  lightning bolt. About Settings shows the Zeus Browser name and
  clearly credits the underlying open-source Zephium project.
- **PASS — isolated Windows native QA after rebuild:** Settings navigation
  expands from the usual icon rail into a readable label/search sidebar,
  without removing the permanent top tab bar. Settings closes back to
  the compact 56px rail; both dark and light Settings modes render.
- **OBSERVED DEFECT / CODE FIX:** Frost Light New Tab rendered white text
  over a pale sky, weakening title, shortcut and clock readability. The
  light composition now uses deep navy ink, clearer fixed ceremonial-ring
  strokes and a darker bolt outline; Mystic Night keeps light typography.
  Existing independent orbit and bolt motion and reduced-motion fallback
  are unchanged. See `frame/src/app/zeus/native-home.css`.
- **PASS — final Windows QA recheck:** freshly rebuilt debug native QA
  rendered Frost Light with readable navy `Zeus Browser` wordmark,
  dark shortcut captions, clock, and independently outlined lightning,
  without losing the upper tab/address controls. The final dark
  screenshot also retained pale text and the expected indigo gradient.
  Visual inspection used 1200×800, not a claim of 1920×1080 QA.
- **CODE FIX:** the inherited default-theme preset keeps its stored
  `zephium` compatibility ID, but appears as `Zeus` in the settings
  theme chooser. This does not rewrite previously saved themes.
- **PASS — final native Settings review:** the default theme was labeled
  `Zeus` in the appearance radio group and visible thumbnail caption
  while the separate upstream Zephium AI account remains honestly named.

**Regression evidence:** the Zeus Node contract suite passes 37 tests.
`AboutPage` and `AboutLook` Chromium component suites pass 22 tests,
including narrow-width and light/dark behavior. The updated production
frontend Vite build passed the original bundle size budget.

The UI checks above used a **1200×800** QA window, not a
pixel-perfect 1920×1080 release review. The older collapsed/hover
sidebar is deliberately not the source of tab navigation. Further
regressions (browser fullscreen/video, workload stress, page permissions,
very many tabs, keyboard-driven switching and real Work-agent runs)
remain **NOT_TESTED**. Google authentication, credentials and DRM
have not been qualified by this UX fix.

**Code validation:** `scripts/zeus/top-navigation-contract.test.mjs`,
Svelte type check, Vite bootstrap size budgets, Rustfmt and
`cargo test -p zephium-core --lib layout --locked` (12 layout tests PASS).
