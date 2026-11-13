# Zeus editable Figma design system v1

## 2026-11-13 — Mystic Night v1.1 extension

The user approved denser celestial ornament, a deep indigo Mystic Night
theme and optional floating SVG animation. See
[DESIGN_AMENDMENT_V1_1.md](DESIGN_AMENDMENT_V1_1.md).

**Figma tokens:** Added nine editable dark palette variables under the
collection **Zeus / Mystic Night** (single mode: Mystic Night), matching
zeus/ui/design-tokens.json. The connected Figma account/API would not
allow adding a second mode to the existing semantic collection
(error: "Limited to 1 modes only"). This is a separate one-mode
collection, **not** a native Figma light/dark mode switch or a claim that
the existing components automatically switch appearance there.

In the Svelte preview, the real light/dark switch and motion toggle work.
Keep the original Frost Light palette unchanged and use the separate dark
token collection when drawing night-mode components in Figma. A future
Figma plan/mode upgrade can consolidate the two modes without revising the
approved visual target.

## Figma destination

- File: [Zeus Browser — Geometric Soft Futurism Design System v1](https://www.figma.com/design/6dpxohrSfd8i8a97SP0Wvj)
- File key: 6dpxohrSfd8i8a97SP0Wvj
- Pages: 01 · Zeus Foundations, 02 · Zeus Components
- Foundation: 22 native variables across three collections, four Inter text
  styles, eight color swatches and a visual foundation board.
- Components: Glass Button, Glass Tab, Glass Omnibox and Glass Rail Item.
- These are initial editable component foundations, **not** the final
  browser UI or a pixel-faithful recreation of the reference screenshot.

## Authority and sync

The **immutable source of truth** is the owner's original PNG stored at
docs/zeus/assets/zeus-ui-reference-original.png and its companion design
contract docs/zeus/DESIGN_CANONICAL_V1.md.

Figma is an editable working copy. It does not overrule the source contract
or authorize redesign. Changes to the ten locked visual anchors need the
owner's explicit permission. Before implementing New Tab, Settings, History,
Downloads, Extensions, Tab strip or context menus, compare the active
Figma components against the canonical PNG.

### Semantic tokens shared with code

Figma variable collections: Zeus / Color primitives, Zeus / Semantic colors
and Zeus / Dimensions. Names map to
zeus/ui/design-tokens.json and frame/src/styles/zeus/theme.css.

Do not silently replace these with Material 3, Zephium default or unrelated
community design system tokens. Third-party Figma kits are references only.

### Review coverage

The Figma v1 library establishes editable primitives but does **not**
yet supply complete hover, pressed, disabled, focus and high-contrast
variants. Browser UI implementations must add those variants and verify
accessibility and screenshot fidelity before release.
