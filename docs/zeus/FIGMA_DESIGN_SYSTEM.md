# Zeus editable Figma design system v1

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
