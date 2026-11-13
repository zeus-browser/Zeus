# Zeus UI migration and visual fidelity matrix

All Zeus-owned screens **must share** Geometric Soft Futurism. The owner
reference is a New Tab screenshot, not permission to redesign the remaining
surfaces independently. Every screen follows the same tokens, glass
surfaces, line icons, typography, focus states and geometric framing.

| Surface | Required canonical treatment | Implementation state |
| --- | --- | --- |
| Tabs and window controls | Floating active tab, pastel chrome, slim icons | NOT_MIGRATED |
| Omnibox/navigation | Long glass search/URL surface, strong keyboard focus | NOT_MIGRATED |
| Left command rail | Thin line icons, selected glow, accessible names | NOT_MIGRATED |
| New Tab | Original reference composition, geometric wallpaper | NOT_MIGRATED |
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

### Implementation dependencies

- zeus/ui/design-tokens.json
- frame/src/styles/zeus/theme.css
- frame/src/shared/ui/zeus/GlassButton.svelte
- Figma editable foundations: https://www.figma.com/design/6dpxohrSfd8i8a97SP0Wvj

At the current stage the style tokens and first **example** UI part exist,
but the browser chrome still uses upstream styling. This matrix records
that honestly rather than claiming an integrated Zeus UI release.
