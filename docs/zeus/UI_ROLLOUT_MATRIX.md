# Zeus UI migration and visual fidelity matrix

All Zeus-owned screens **must share** Geometric Soft Futurism. The owner
reference is a New Tab screenshot, not permission to redesign the remaining
surfaces independently. Every screen follows the same tokens, glass
surfaces, line icons, typography, focus states and geometric framing.

| Surface | Required canonical treatment | Implementation state |
| --- | --- | --- |
| Tabs and window controls | Compact, permanently visible upper tab strip; no hover required | NATIVE_SMOKE_PASS on historical tabs; 2026-11-19 top-only addition CODE_AND_TEST_PASS, native recheck outstanding |
| Omnibox/navigation | Permanent top URL/search field, real back/forward/reload | NATIVE_SMOKE_PASS — manual address input and GitHub ↔ Example Domain Back/Forward passed |
| Left contextual panel | Hidden during ordinary Browse, Settings/Work/explicit tools only; full navigation stays above | CODE_AND_TEST_PASS — 2026-11-19 owner amendment supersedes historical persistent rail; native QA NOT_TESTED |
| New Tab | Original reference composition, geometric wallpaper | NATIVE_SMOKE_PASS — Mystic Night and legible Frost Light tested at 1200×800; 1920×1080 fidelity review pending |
| Settings | Frosted panels, restrained controls, clear hierarchy | NATIVE_PARTIAL — native dark/light General/Appearance passed; nested sections incomplete |
| History | Crisp list density, coherent glass accents | NATIVE_PARTIAL — page/search first v1.5 pass, nested interactions outstanding |
| Bookmarks | Crisp list density, coherent glass accents | CODE_AND_TEST_PASS — v1.5 scoped, separate lazy stylesheet, 16/16 focused component tests; screenshots and drag/drop native QA outstanding |
| Downloads | Progress and safety status readable without color alone | NATIVE_PARTIAL — empty full-page v1.5 pass, actual transfer row outstanding |
| Extension manager | Glass cards and readable permissions/failure states | CODE_AND_TEST_PASS — v1.5 lazy styling, build and component flow passed; native screenshots and a real install/permission review outstanding |
| Dialogs and context menus | Same tokens, keyboard focus, opaque fallback | PARTIAL — Clear Browsing Data dialog CODE_AND_TEST_PASS with scoped Frost Light, Mystic Night and forced colors; other dialogs and context menus outstanding; native visuals/keyboard NOT_TESTED |
| Private/Error/Empty states | Same brand and geometry with functional priority | PARTIAL — native navigation errors use lazy v1.5 CSS with dark/forced-color support; certificate controls unchanged, private/other empty states still upstream, screenshots pending |
| Work canvas | Native workflow and task interfaces with Zeus visual vocabulary | FUNCTIONAL_UI_PASS, VISUAL_PARTIAL — v1.5 lazy workspace surface/background and navigation error styles; underlying canvas/cards unchanged; native visual QA outstanding |
| AI models/account | Zeus-owned provider-key workflow and honest account limits; no unsupported Zephium hosted AI sign-in advertised as Zeus AI | SOURCE_IMPLEMENTED — Zeus-shell context hides upstream hosted offer on AI Settings/Work picker and shows QA account limitation, native QA screenshot needed. Real provider names preserved |

**One screen migrated** does not imply the whole browser has migrated.

### Dialog, menu, private and empty-state inventory (2026-11-24)

Paths below are relative to `frame/src/` unless prefixed with `desktop/`.

| Region | Source and current treatment |
| --- | --- |
| Settings · Clear Browsing Data | `features/settings/components/ClearBrowsingData.svelte` uses a Bits UI portal. The v1.5 layer loads with the Privacy settings section through `features/settings/components/zeus-clear-browsing-data-dialog.css` and `styles/tokens/zeus-dialog.css`. |
| Other settings and browser dialogs | `features/settings/components/{SiteData,FeatureSwitch}.svelte`, `profiles/ProfileSheet.svelte` and `account/{AccountDialog,AccountDelete}.svelte` under the same components directory; shared browser CSS in `styles/browser.css`. The development-only Site Exceptions path uses `{SiteExceptions,PreviewDialog}.svelte`. Separate permission prompts use `features/permissions/components/{PagePermissionPrompt,SidebarPagePermission}.svelte`. |
| Context menus | DOM menus use `shared/ui/Menu/{Menu,MenuStep}.svelte` and `shared/ui/Menu/{surface,popover}.css`; callers include bookmarks, Work and extensions. Native chrome and tab menus use `shared/lib/chrome-menu.ts`, `app/zeus/ZeusTopChrome.svelte` and `features/tabs/components/{TabRow,TabRail,TabList,SpaceSwitcher,SplitGroupRow}.svelte` with desktop IPC in `desktop/src/lib.rs`. |
| Private browsing | `app/browser/Shell.svelte` selects the private path of `features/newtab/components/NewTab.svelte`; private navigation chrome uses `features/sidebar/components/{PrivateBar,PrivateReturn}.svelte`. |
| Navigation errors | `features/tabs/components/NavigationError.svelte` and `styles/zeus/navigation-error.css` already have the lazy v1.5 layer. |
| Empty states | Shared `shared/ui/EmptyState/EmptyState.svelte` serves downloads, history, bookmarks, site data, extensions, Tasks and Time. Separate surfaces include `features/tabs/components/SpaceEmpty.svelte`, `features/essentials/components/EssentialsEmpty.svelte` and `features/assist/components/Empty.svelte`. Downloads already has a targeted visual pass. |

**2026-11-19 branding audit:** the attached owner screenshot showed the
upstream hosted-model sign-in row in Zeus AI Settings. That is not a Zeus
service. Source-level Zeus Shell context now separates first-party branding
from external service identities. See
`EXTERNAL_AI_PLUGIN_AND_BRANDING_20261119.md`; remaining browser-owned
Zephium labels must be audited rather than blind string replacement.
**2026-11-18 Downloads row UX continuation:** Real-state download entries now
keep completed-file reveal, held Keep/Discard, paused retry/cancel and
failed/cancelled cleanup actions discoverable without desktop hover; touch
users always see the actions. The v1.5 trusted internal stylesheet now
distinguishes running/held/failed rows, fills the progress indicator with
the approved muted metallic accent, and wraps actions on narrow screens.
The focused Chromium component test passes; actual Windows populated rows,
forced-colors/native screenshots and long transfers remain NOT_TESTED.
Changing a state requires visual screenshots at 1672×941 and 1366×768,
keyboard/accessibility validation, and a relative performance measurement.

11/14 search-performance recovery and opt-in Windows presentation timing:
[SEARCH_PERFORMANCE_RECOVERY_20261114.md](SEARCH_PERFORMANCE_RECOVERY_20261114.md).
This is **measurement preparation**, not a Chrome-relative speed win.

**2026-11-14 owner-requested UX correction:** The inherited left-edge
hidden-tab navigation is rejected. Tabs and omnibox now belong above the
site viewport; native Windows page geometry reserves 76px, and a site in
true fullscreen may fill the window. Shortcuts must preserve this bar
through standard new-tab navigation. See UX_ALWAYS_VISIBLE_TABS_V1.md.

The entire migration must pass the ten locked anchor requirements in
DESIGN_CANONICAL_V1.md. No separate Material 3 or Chrome theme may be
introduced for settings/history merely because it is convenient.

**Approved v1.1 extension:** all migrated screens inherit the Mystic Night
palette, denser celestial geometry, and independently controllable ambient
motion specified in DESIGN_AMENDMENT_V1_1.md. Decorative motion remains
browser-owned and never touches website/DRM pixels.

**Approved v1.2 correction:** the float should be visibly moving when ON;
1920x1080 is the primary review viewport, while 1672x941 and 1366x768 remain
mandatory regression sizes. See DESIGN_AMENDMENT_V1_2.md.

**v1.3 motion direction approved:** smaller tab/chrome controls, emblem-only
movement and individually animated mathematical SVG shapes while original
wallpaper stays fixed. See DESIGN_AMENDMENT_V1_3.md.

**Approved v1.4:** owner accepted the v1.3 motion direction. Add a single
80–125% UI control size slider, live/persistent and resettable, plus a typed
future tab-sound event seam with no actual sound output. Source of truth:
DESIGN_AMENDMENT_V1_4.md. The initial native scale slider is implemented;
full component coverage remains under migration.

**v1.5 approved Olympian Poise default:** restrained ceremonial crest,
deeper static layered surfaces and stronger edge treatment. The isolated
Zeus preview has an independent persisted toggle for the v1.4/v1.5
comparison. The native Shell applies the v1.5 scope directly.
Native integration is scoped to trusted UI, never websites or DRM.
See DESIGN_AMENDMENT_V1_5.md and
[NATIVE_UI_MIGRATION_V1_5_20261113.md](NATIVE_UI_MIGRATION_V1_5_20261113.md).

**2026-11-13 owner decision:** v1.5 Olympian Poise is the **approved default
design**. New Zeus-owned screens (Work, passwords, extensions, history,
downloads, native dialogs) must apply v1.5 styling; third-party sites must
not be restyled. Visual approval does not qualify the native integration.

### Implementation dependencies

- zeus/ui/design-tokens.json
- frame/src/styles/zeus/theme.css
- frame/src/shared/ui/zeus/GlassButton.svelte
- Figma editable foundations: https://www.figma.com/design/6dpxohrSfd8i8a97SP0Wvj

The original isolated visual concept remains in
frame/src/app/zeus/ZeusChromePreview.svelte. Run the isolated
frame/zeus-preview.html through frame/vite.zeus-preview.config.ts. It has
NO Tauri/native navigation, no blocker, no actual live news/weather or
permissions. Its controls are intentionally non-native and the website
engine remains untouched. This is a *visual review prototype*, not a
fully migrated native browser. The first **real native QA implementation**
now lives in `ZeusNativeHome.svelte`, scoped Shell CSS, and
`tauri.zeus-qa.conf.json`. It was visually inspected in Windows, but still
requires comparison/acceptance of exact fidelity before Stable.

`pnpm --dir frame run zeus:preview:build` writes to the ignored
`dist/zeus-preview/` directory at the repository root. If an older checkout
left an ignored `frame/dist-zeus-preview/` directory, archive that output
outside `frame/` before running the frame checks.
