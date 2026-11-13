# Zeus Browser — UI Design Canonical v1.0

**Status:** Owner-approved visual direction. LOCKED.
**Date:** 2026-11-13 JST.

**Owner-approved extension:** [DESIGN_AMENDMENT_V1_1.md](DESIGN_AMENDMENT_V1_1.md)
adds celestial fine geometry, the separately switchable Mystic Night theme
and optional slow floating animation. The original PNG remains the
canonical **Frost Light** reference.

**Owner-approved motion/review correction:**
[DESIGN_AMENDMENT_V1_2.md](DESIGN_AMENDMENT_V1_2.md) increases ON-state
floating motion and makes 1920×1080 the primary review viewport, while
retaining the original visual reference at 1672×941.

**Owner-requested v1.3 experiment:**
[DESIGN_AMENDMENT_V1_3.md](DESIGN_AMENDMENT_V1_3.md) refines chrome
density, leaves the central ornament circles fixed, and independently
animates mathematical SVG glyphs. Pending final visual acceptance.

**Owner-requested v1.4 addition:**
[DESIGN_AMENDMENT_V1_4.md](DESIGN_AMENDMENT_V1_4.md) adds a live, persisted
control-size parameter (80–125%) and a silent typed interaction-cue seam
for later optional tab sound effects. The v1.3 motion direction is accepted.

**Owner-approved v1.5 default (2026-11-13):**
[DESIGN_AMENDMENT_V1_5.md](DESIGN_AMENDMENT_V1_5.md) adds a restrained
Olympian architectural/metallic depth, with an independent ON/OFF comparison.
This is the default treatment for all future Zeus-owned panels, including Work
and password/settings UI.
The original Frost Light PNG remains the authoritative starting point.

This document is the single source of truth for Zeus's visual design. The
owner-provided Zeus Browser new-tab screenshot is the visual North Star.
Implementations must preserve this language rather than copy Zephium, Chrome,
Edge or a generic dashboard theme.

## Original reference

- Original filename: A65CFB6C-7E79-4284-A2B2-93749A1D7A98.png
- Original dimension: **1672 × 941**
- Original in-chat upload SHA-256: **69f4639c66c5a8eb6308b2e454203f42b85713ae3372121a39ec533694f65282**
- **Repository canonical image:** [assets/zeus-ui-reference-original.png](assets/zeus-ui-reference-original.png).
  The user's local full-resolution PNG has SHA-256
  **7ad685e40e4b62553cf6f2c3b8e26b5339fdb186cbe520e742cb532b52fcbbf9**;
  it has the same 1672 × 941 composition. Its bytes differ from the in-chat
  attachment (likely an upload/encoding difference); never confuse these two
  SHA values. Both are user-supplied reference versions, not generated art.
- Composition: lightning bolt emblem above thin Zeus Browser wordmark,
  blue-lavender glass tab bar and omnibox, left slim rail, polygon/hexagonal
  wallpaper, central search, hexagonal quick links, news/time/weather footers.
- Mock screenshot values (time, date, temperature, news) are placeholders:
  never ship them as real or current data.

![Zeus Browser — owner-provided canonical UI](assets/zeus-ui-reference-original.png)

## Design identity

**Geometric Soft Futurism** — 「静かに強い、近未来ブラウザ」

**Visual motto:** 「幾何学・淡光・細線・高可読」
**Brand motto:** FAST / PRIVATE / FLEXIBLE

The overall impression must be calm, intellectual and crystalline, not
cyberpunk, harsh neon, flat Material or a generic game launcher.
Additional weight/solemnity must be subtle; it cannot replace the
crystalline pastel language or enlarge the existing UI.

### Ten immutable design anchors

1. Pastel ice-blue/periwinkle/lavender and silver-white gradients.
2. Subtle fine-lined hexagons, polygon meshes, facets and diagonals.
3. Airy Light/Thin typography for logo and prominent display text.
4. Frosted glass tabs, omnibox and softly outlined controls.
5. Original Zeus lightning emblem with delicate geometric circles.
6. Horizontal upper tabs/nav **and** a slim left icon command rail.
7. Centered brand, wide search and geometric quick-links on New Tab.
8. Restrained soft white, cyan and periwinkle light, not harsh glows.
9. Spacious visual hierarchy with wallpaper behind—not over—content.
10. Consistent design language across settings, downloads, extensions,
    history, bookmarks, popovers, errors, split view and empty states.

### Initial color tokens (approximate screenshot pixel samples)

| Token | Value | Intent |
| --- | --- | --- |
| sky-deep | #899CC2 | upper chrome depth |
| mist-blue | #A7B2D9 | ambient base |
| ice-blue | #B3C3E6 | chrome / soft backgrounds |
| crystal | #C6D1ED | light glass surfaces |
| lavender | #D1D6FD | polygon highlights |
| frost | #D6DCF4 | pale panels |
| ink | #24365E | readable foreground |
| ink-muted | #485E89 | secondary text on verified backgrounds |

Actual foreground/background pairs must pass contrast checks through blur and
transparency. The palette is reference guidance, not a license for faint text.

### Typography, surfaces and motion

- Display Latin: Inter Light/ExtraLight (or comparable open-licensed sans).
- Display Japanese: Noto Sans JP Light (or a compatible thin sans).
- Ordinary UI, tabs, settings, URL and body: **Regular or stronger**.
- Thin geometric stroke icons, legible tooltips, visible focus outlines.
- Frosted glass with restrained glow, opaque high-contrast fallback.
- Quiet fades and subtle slide; respect reduced-motion settings.
- No infinite sparkles, heavy scroll blur, loud neon or ornamental animations.

## Layout contract

**A. Top browser chrome:** window tab strip with one gently lit active tab;
navigation back/forward/reload/home; wide combined search and URL omnibox;
bookmarks, protection, profile and overflow controls. Familiar Chrome-like
interactions, Zeus-exclusive look.

**B. Left command rail:** slim vertical icons for home, bookmarks, history,
downloads, workspaces and settings. Tooltips and keyboard navigation required.
Rail can collapse on compact screens; web content takes priority.

**C. New Tab:** centered Zeus lightning wordmark and tagline, a large frosted
search box, edit-friendly geometric quick-link tiles, and a bottom area for
news, local time and weather. No fabricated news/weather; network features
must be privacy-conscious and disable-able. Geometry sits behind text.

**D. Real websites:** futuristic wallpaper is restricted to Zeus-controlled
surfaces. Never overlay third-party pages, DRM-protected video, credentials or
controls with decoration; browser chrome remains minimal and performant.

## Accessibility, responsiveness, performance

- Target WCAG 2.2 AA: body text 4.5:1, large text and non-text UI 3:1 where
  applicable; visible focus; keyboard/assistive labels; never color alone.
- Check at 1366×768, reference 1672×941, 1920×1080 and 125%/150% scaling.
- Support long Japanese tab labels, zoom, high-contrast and reduced motion.
- Glass/polygon effects must not slow the omnibox, tabs or content rendering.
- Avoid invented performance budgets: measure and specify them after baseline.

## Binding change policy

- All agents MUST read this canonical before touching Zeus visual components.
- They may improve legibility, responsiveness, security and performance
  **without changing the underlying ten visual anchors**.
- Material changes to palette, font personality, geometry, layout or new-tab
  composition require the owner's **explicit approval and versioned amendment**.
- Each UI change must produce before/after screenshots at reference/compact
  sizes, mark the ten anchors PASS/FAIL, and record reasons for deviations.
- Do NOT silently return to the original Zephium sky branding, Chrome/Edge UI,
  or a generic/flat dashboard.

This document specifies an ideal, not an already functioning browser UI.
