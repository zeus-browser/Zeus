# Zeus Browser first full-frame visual review

The owner requested a screenshot checkpoint before applying the
approved aesthetics to the native browser. This is that checkpoint.

## Entry

From the independent Zeus repository:

    corepack pnpm -C frame run zeus:preview

Then open locally:

    http://127.0.0.1:1428/zeus-preview.html

This isolated preview is built from Svelte 5 + Zeus CSS and the original
palette. The geometry is a static SVG, not screenshot pixels, canvas
animation or continuous WebGL. The native browser renderer is **not**
replaced by this demo. Tabs, search and rails are interactive *samples*;
real site navigation, anti-ad policies, permissions, profiles, sync,
news and weather feeds have intentionally not been wired up.

## Acceptance

### Actual captured screens (2026-11-13, Windows Chrome headless)

- [1672x941 screenshot](reviews/zeus-ui-firstframe-1672x941.png) — exact
  reference-size visual review. PNG SHA-256:
  `0148064d44c67ef7b04a07d0ded4bec10f32cc73fbfd5d88a665d431463de0b8`.
- [1366x768 screenshot](reviews/zeus-ui-firstframe-1366x768.png) — smaller
  viewport responsive check. PNG SHA-256:
  `f6c29f83fe349dfcccaad7d265e407c7682562306ea9fe1fe2a13f13a48bfa68`.

The screenshots are **real Chrome viewport captures of the locally built
Svelte preview**, not generated concept art and not screenshots of a native
Zeus executable. A black SVG background was found in the first render,
fixed with `fill="none"`, and recaptured successfully. Shortcut plates were
also adjusted toward the owner's translucent glass reference.

Verified with an isolated Playwright Chromium instance: 2 tabs after the
new-tab click, settings placeholder navigation, return home, no client
page errors and no horizontal page overflow at 1366px. For the smaller
viewport, the news widget bottom stayed within the screen (732px < 768px).

**Appearance is still pending owner approval.** Browser-native APIs,
adblocking, real URL navigation and live news/weather were deliberately
excluded from this review surface.

## Verification and known debt

- Project-local Node.js: **v24.18.0**, official SHA-256 verified. The system
  Node.js installation was not replaced.
- Frozen pnpm dependencies installed successfully for the frame workspace.
- Isolated Vite preview production build: **PASS**.
- Svelte/TypeScript workspace typecheck: **PASS, 0 errors / 0 warnings**.
- Zeus Node contract tests: **13 PASS, 0 FAIL** at this checkpoint.
- Chrome headless browser preview interactions and both viewport captures:
  **PASS**, 0 page exceptions.
- Full workspace Stylelint: **FAIL (279 errors)**. This includes CSS
  conventions violated by the visual preview and earlier Zeus theme/button
  sources; do not claim native UI merge readiness or style gate compliance.
  Resolve violations without changing the locked design or suppressing
  lint/security rules before integrating into the production Shell.
- Windows native Zeus WebView2/Rust runtime: **NOT_TESTED**. The entrypoint
  and screenshot are intentionally isolated from the native browser.

Capture exactly 1672×941 to compare to
docs/zeus/assets/zeus-ui-reference-original.png, plus 1366×768.
Check geometry, active tab, thin typography, pastel glass, outline
navigation icons, left rail, center hero/search, shortcuts and widgets.
Compare readability, visual density, dynamic interaction and scaling.

**Hold point:** once the full-frame impression is demonstrable, present
the real screenshot to the owner. Do not proceed to native shell
integration, blocker behavior or visual redesign without this review.
