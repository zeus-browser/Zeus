# Zeus Browser first full-frame visual review

## v1.5 — Olympian Poise and Developer Agent future target (2026-11-13)

The owner requested a modest increase in solemnity/weight befitting the Zeus
name while preserving the established crystalline geometry. The preview now
has an independent **荘厳な意匠** toggle, default ON; turning it OFF restores
the v1.4 styling without modifying motion, tabs, geometry or control size.

The ON state adds static stone-blue/midnight gradients, champagne-colored
etched orbit strokes around the **fixed** circular emblem, a slight
ceremonial rule, firmer beveled surfaces and restrained deeper shadows.
The lightning bolt and eighteen individually phased ornaments keep their
previous animation behavior. No new media or animation processes exist.

Actual Chromium comparison captures (no generated artwork):

| Viewport | Light / ON | Light / OFF | Dark / ON | Dark / OFF |
| --- | --- | --- | --- | --- |
| 1920×1080 | [Olympian light](reviews/v1.5/light-ceremonial-1920x1080.png) | [Baseline light](reviews/v1.5/light-baseline-1920x1080.png) | [Olympian dark](reviews/v1.5/dark-ceremonial-1920x1080.png) | [Baseline dark](reviews/v1.5/dark-baseline-1920x1080.png) |
| 1366×768 | [Olympian light](reviews/v1.5/light-ceremonial-1366x768.png) | [Baseline light](reviews/v1.5/light-baseline-1366x768.png) | [Olympian dark](reviews/v1.5/dark-ceremonial-1366x768.png) | [Baseline dark](reviews/v1.5/dark-baseline-1366x768.png) |

QA script: `corepack pnpm -C frame exec node scripts/zeus-majesty-qa.mjs`.
Chromium checks confirmed light/dark × ON/OFF, setting persistence,
identical tab dimensions / ring placement, no document horizontal overflow,
the 18 motion groups, a stationary decorative crest and the existing 125%
size control. At compact heights, returning from Settings now resets the
preview workspace scroll offset instead of carrying it into New Tab.

**Ten design anchors (owner review pending):** 1 pastel palette PASS
(restrained added metallic highlights), 2 fine-lined geometry PASS,
3 airy typography PASS (small weight increase), 4 frosted chrome PASS,
5 fixed ring / mobile bolt PASS, 6 horizontal+left chrome PASS,
7 centered new-tab composition PASS, 8 restrained glows PASS,
9 background-content separation PASS, 10 cross-screen consistency
PREVIEW_ONLY (native screens still pending). All verdicts here are
developer inspection, not final owner approval.

**Product direction update:** User-provided Native Developer Agent v2
proposal evaluated against existing upstream Work and Windows/CDP source.
Its phased, Liminal-independent general diagnostic goal is now in
NATIVE_DEVELOPER_AGENT_TARGET.md, PRODUCT_NORTH_STAR_V1.md and
zeus/product.json. **No native Developer Agent has been implemented.**

**Owner decision (2026-11-13): v1.5 approved as the default visual system.**
There is no remaining visual redesign approval gate before starting native
integration; new Zeus-owned screens inherit these same components/tokens.

**Known remaining gates:** native-shell migration,
existing Stylelint debt, actual Google/YouTube authentication and credential
storage feasibility, baseline Work verification and later developer
observability proof. All current screenshots show only the Svelte preview.

## v1.4 — adjustable UI control sizes, sound adapter seam (2026-11-13)

The owner accepted the current v1.3 motion and requested an adjustable
size parameter for tabs, toolbar buttons, command rail and shortcuts.
Implemented an appearance slider with 80–125% range (1% increments),
default 100%, one-click reset, and validated persistent local preference.
This changes browser-owned controls only and does not zoom websites.

The compact/normal/large scale was tested in real Playwright Chromium at
1920×1080, 1672×941 and 1366×768. Tab height was measured at **25.59 /
32 / 40 px** and command rail width at **51.19 / 64 / 80 px**.
No horizontal overflow was detected, the preference survived reload,
reset returned to 100%, and the existing dark-mode + geometric motion
switches still worked. See the reproducible verification:

    corepack pnpm -C frame exec node scripts/zeus-density-qa.mjs

Actual Chromium screenshots (not generated art and not native Zeus):

- [Default 1920x1080](reviews/v1.4/zeus-default-1920x1080.png)
- [Compact 80% 1920x1080](reviews/v1.4/zeus-compact-1920x1080.png)
- [Large 125% 1920x1080](reviews/v1.4/zeus-large-1920x1080.png)
- [Settings 80% 1920x1080](reviews/v1.4/zeus-settings-80-1920x1080.png)
- [Settings 125% 1920x1080](reviews/v1.4/zeus-settings-125-1920x1080.png)
- [Settings 80% 1366x768](reviews/v1.4/zeus-settings-80-1366x768.png)
- [Settings 125% 1366x768](reviews/v1.4/zeus-settings-125-1366x768.png)

The tab actions now publish typed UI-only interaction cues through
`interaction-cues.ts`. No audio asset or playback engine is installed.
Future tab sound effects need explicit user preference and native adapter.

**Product scope update:** Google/YouTube login and local saved password
autofill are targets, subject to the OAuth/WebView2 feasibility and security
gate documented in IDENTITY_AND_PASSWORD_TARGET.md. They are not active
features in this preview.

**Still open:** Owner's final visual acceptance, native-shell integration,
and the previously documented strict upstream Stylelint debt. Do not
confuse a successful preview/Chromium test with a working Zeus browser.

## v1.3 — compact browser controls / individual parametric motion (2026-11-13)

The owner observed the actual HTML preview and requested smaller tabs/buttons,
a stationary circular instrument with **only the lightning bolt** floating,
and independently moving geometric decorations. See DESIGN_AMENDMENT_V1_3.md.

An additional Svelte SVG layer renders twelve phased nested hexagon glyphs
and six independent orbit points. Each follows an eight-sample sinusoidal
ellipse with its own speed/phase. The original architectural SVG and circular
logo instruments remain stationary. The chrome/tab/rail/shortcut sizes were
reduced, while both light/dark and user-selectable motion remain supported.

**Actual Chromium v1.3 screenshots** in
[reviews/v1.3](reviews/v1.3):

- [Frost Light 1920x1080](reviews/v1.3/zeus-light-1920x1080.png)
- [Frost Light motion ON 1920x1080](reviews/v1.3/zeus-light-motion-on-1920x1080.png)
- [Mystic Night motion ON 1920x1080](reviews/v1.3/zeus-dark-motion-on-1920x1080.png)
- [Mystic Night motion OFF 1920x1080](reviews/v1.3/zeus-dark-1920x1080.png)
- [Light/Dark 1672x941](reviews/v1.3/zeus-light-1672x941.png)
- [Light/Dark 1366x768](reviews/v1.3/zeus-light-1366x768.png)

Reproducible live-preview QA: start `corepack pnpm -C frame run zeus:preview`
and run `corepack pnpm -C frame exec node scripts/zeus-visual-qa.mjs`.
The QA asserts measured 32px tab, 46px toolbar, 64px rail,
72px shortcut plates, 18 active orbit groups, stationary logo ring with
moving bolt, saved preferences after reload, actual animation OFF and
OS reduced-motion support. The compact viewport has no horizontal
document overflow. This is still **not** a native browser screenshot or
production integration acceptance.

**Known merge debt:** The isolated preview stylesheet still fails the
upstream workspace's strict Stylelint rules (402 diagnostics when targeting
`src/app/zeus/zeus-chrome.css` at this review checkpoint, largely
whitespace/declaration-token rules affecting the pre-existing preview).
Do not waive this gate or claim native-shell merge readiness. The preview
experiment is evaluated independently while lint cleanup remains pending.

## v1.2 — stronger optional motion, Full HD primary (2026-11-13)

After owner review of the HTML preview, the v1.1 animations were judged too
slow to perceive. The updated CSS now floats the emblem (7.5 s), the
constellations (9 s), and the outer geometry (12 s) along larger multi-axis
paths. No page content moves; OFF and OS reduced-motion still suppress the
decorative animation. The v1.2 changes and the primary 1920x1080 review
requirement are specified in DESIGN_AMENDMENT_V1_2.md.

The 1672x941 original reference remains authoritative for the visual language.
Keep its captures and 1366x768 compact captures as regression baselines.
**New v1.2 Full HD live capture and browser motion verification are pending**:
the local build and source tests do not themselves prove the rendered motion.
Do not call the native browser integrated or owner-approved on this evidence.

## v1.1 — owner-requested mystic theme and ambient motion (2026-11-13)

New screenshots from the **actual Svelte preview** (not concept art and
not native Rust browser output):

| Theme / viewport | Review screenshot |
| --- | --- |
| Frost Light, 1672x941 | [Light full frame](reviews/v1.1/zeus-light-1672x941.png) |
| Mystic Night, 1672x941 | [Dark full frame](reviews/v1.1/zeus-dark-1672x941.png) |
| Frost Light, 1366x768 | [Light compact](reviews/v1.1/zeus-light-1366x768.png) |
| Mystic Night, 1366x768 | [Dark compact](reviews/v1.1/zeus-dark-1366x768.png) |
| Mystic Night appearance settings | [Theme / motion switches](reviews/v1.1/zeus-dark-settings-1672x941.png) |

Visual changes: stronger celestial geometry at the sides; small
constellation points, circular astrolabe marks around the lightning
symbol, and translucent glass panels keeping news legible. The original
owner PNG remains the immutable reference for Frost Light.

Interactive controls: toolbar has a theme button and an ambient-motion
button; settings exposes two accessible switches. Theme and motion
choices persist with optional localStorage. Motion starts **OFF**,
animates only CSS transforms/opacity on two SVG layers and the
lightning emblem (19, 27 and 33 seconds), stops immediately when
disabled, and is suppressed by reduced-motion OS preferences.

**Browser-tested on both sizes:** LIGHT default + motion OFF; theme ON;
motion ON with 3 expected animations; saved preferences retained after
reload; OFF stops animations; OS reduced-motion suppresses them;
no page errors and no horizontal document overflow.

**Not yet integrated into the native Zephium/Tauri shell** and not
evidence of site-adblocking or genuine browser navigation.

Figma Mystic Night variables: separate nine-color token collection
because the current Figma account does not permit a second mode in the
existing semantic collection; see FIGMA_DESIGN_SYSTEM.md.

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
