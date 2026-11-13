# Zeus UI migration and visual fidelity matrix

All Zeus-owned screens **must share** Geometric Soft Futurism. The owner
reference is a New Tab screenshot, not permission to redesign the remaining
surfaces independently. Every screen follows the same tokens, glass
surfaces, line icons, typography, focus states and geometric framing.

| Surface | Required canonical treatment | Implementation state |
| --- | --- | --- |
| Tabs and window controls | Floating active tab, pastel chrome, slim icons | PREVIEW_ONLY — native pending |
| Omnibox/navigation | Long glass search/URL surface, strong keyboard focus | PREVIEW_ONLY — native pending |
| Left command rail | Thin line icons, selected glow, accessible names | PREVIEW_ONLY — native pending |
| New Tab | Original reference composition, geometric wallpaper | PREVIEW_ONLY — native pending |
| Settings | Frosted panels, restrained controls, clear hierarchy | NOT_MIGRATED |
| History / Bookmarks | Crisp list density, coherent glass accents | NOT_MIGRATED |
| Downloads | Progress and safety status readable without color alone | NOT_MIGRATED |
| Extension manager | Glass cards and readable permissions/failure states | NOT_MIGRATED |
| Dialogs and context menus | Same tokens, keyboard focus, opaque fallback | NOT_MIGRATED |
| Private/Error/Empty states | Same brand and geometry with functional priority | NOT_MIGRATED |

**One screen migrated** does not imply the whole browser has migrated.
Changing a state requires visual screenshots at 1672×941 and 1366×768,
keyboard/accessibility validation, and a relative performance measurement.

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

**v1.4 trial:** owner accepted the v1.3 motion direction. Add a single
80–125% UI control size slider, live/persistent and resettable, plus a typed
future tab-sound event seam with no actual sound output. Source of truth:
DESIGN_AMENDMENT_V1_4.md. Native integration remains pending owner approval.

**v1.5 optional Olympian Poise trial:** restrained ceremonial crest,
deeper static layered surfaces and stronger edge treatment. Owner can
compare v1.4 vs v1.5 via the independent persisted Settings toggle.
Neither CSS design experiment changes normal websites, core tabs, or
Google/YouTube/Work functionality. See DESIGN_AMENDMENT_V1_5.md.

**2026-11-13 owner decision:** v1.5 Olympian Poise is the **approved default
design**. New Zeus-owned screens (Work, passwords, extensions, history,
downloads, native dialogs) must apply v1.5 styling; third-party sites must
not be restyled. Visual approval does not qualify the native integration.

### Implementation dependencies

- zeus/ui/design-tokens.json
- frame/src/styles/zeus/theme.css
- frame/src/shared/ui/zeus/GlassButton.svelte
- Figma editable foundations: https://www.figma.com/design/6dpxohrSfd8i8a97SP0Wvj

The first connected visual concept is in
frame/src/app/zeus/ZeusChromePreview.svelte. Run the isolated
frame/zeus-preview.html through frame/vite.zeus-preview.config.ts. It has
NO Tauri/native navigation, no blocker, no actual live news/weather or
permissions. Its controls are intentionally non-native and the website
engine remains untouched. This is a *visual review prototype*, not a
migrated native browser. Present a screenshot for owner approval before
integrating the style into Zephium's real Shell.
