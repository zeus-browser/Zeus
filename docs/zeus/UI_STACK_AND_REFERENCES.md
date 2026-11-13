# Zeus UI OSS stack and references

This guide is subordinate to DESIGN_CANONICAL_V1.md.
No OSS default theme may override the owner-approved visual identity.
Track each screen's adoption in UI_ROLLOUT_MATRIX.md, not in informal notes.

| Project | Role | Adoption |
| --- | --- | --- |
| [Bits UI](https://bits-ui.com/) | Accessible interaction primitives for Svelte 5 | Already present in upstream Zephium (bits-ui 2.18.1). Reuse as-is. |
| [shadcn-svelte](https://www.shadcn-svelte.com/) | Editable source-component patterns | Selective review and copy into the Zeus namespace; never global init. |
| [Lucide Svelte](https://lucide.dev/) | Thin geometric icons | Use @lucide/svelte; import named icons individually. |
| [Motion for Svelte](https://motion.dev/docs/svelte) | Optional motion and accessible gestures | Use motion only when CSS/Svelte transitions cannot cover the interaction. |
| [Figma Community](https://www.figma.com/community) | Editable design inspiration | Research website, not an npm dependency. |
| [Mobbin](https://mobbin.com/) | Real-world UX comparisons | Reference website, not a dependency. |
| [Codrops](https://tympanus.net/codrops/) | Advanced SVG/polygon techniques | Reference website, not a dependency. |

## Development policy

- Keep Svelte 5, Tailwind 4 and current Bits UI. Do not migrate to SvelteKit.
- Normative UI definitions are zeus/ui/design-tokens.json and
  frame/src/styles/zeus/theme.css, synchronized with Figma.
- The data-zeus-ui selector is the migration boundary; upstream UI is
  unaffected until each view explicitly opts in.
- Apply the same grammar to browser chrome, New Tab, Settings, History,
  Downloads, Extensions, Bookmarks, Context Menus, Error/Empty states.
- Keep geometry behind browser-owned content, never over rendered websites.
- Favor static SVG and CSS over animated WebGL/continuous GPU usage.
- Respect keyboard access, 125/150% scaling, high contrast/reduced motion.

## shadcn-svelte safety

shadcn-svelte is a CLI-driven registry of source components, not a global
runtime package. Its initialization can overwrite existing stylesheets.
Do not run global init or add --all against Zephium's existing interface.
Only reviewed, individually migrated components are permitted under
frame/src/shared/ui/zeus. The initial GlassButton is an independently
authored shadcn-style pattern, not an exact component downloaded from
the shadcn-svelte registry. The shadcn CLI is **not** initialized.
Do not claim full shadcn-svelte registry integration until a reviewed
registry component and its required test coverage are actually added.

## Visual acceptance

Before merging any screen, compare the owner reference PNG 1672x941 and
the ten immutable anchors in DESIGN_CANONICAL_V1.md. Capture 1366x768,
1672x941 and 1920x1080. Check normal/high-contrast/reduced-motion states,
long Japanese labels and GPU/CPU cost. No Figma or site reference may
supersede the canonical PNG without explicit owner approval.
