# Zeus UI design amendment v1.1 — Mystic geometry, night mode, quiet motion

**Superseded for motion amplitude, speed and screenshot priority by**
[DESIGN_AMENDMENT_V1_2.md](DESIGN_AMENDMENT_V1_2.md).

**Owner-approved on 2026-11-13:** increase fine-line geometric density,
introduce celestial/mystical atmosphere, support optional slow floating
animation for geometry and lightning emblem, and offer a dark-mode switch.

This extends the original DESIGN_CANONICAL_V1.md and user PNG. It is not
authorization to replace the original Frost Light visual language.

## Themes

- **Frost Light (default):** original ice blue, pale lavender, subtle
  glass, white crystalline linework.
- **Mystic Night:** original design expressed in midnight navy and
  blue-violet glass with pale lavender and icy starfield highlights.
  A deliberate dark palette, not filter inversion.
- Both must retain the same browser layout, geometry, icons, fonts,
  keyboard focus and legible information hierarchy.
- The user can toggle mode via toolbar or Zeus appearance settings;
  selection persists in local preferences only.

## More intricate yet restrained geometry

- Layer static geometry.svg plus constellations.svg.
- Add nested hexagons, connecting star points, subtle celestial/orbit
  circles and rare glowing intersections; concentrate lines at edges.
- Leave logo, search, shortcuts and widget text clear.
- No garish neon, visual clutter over text, video overlay, canvas,
  continuous WebGL or external animation service.

## Optional ambient motion

- **OFF by default.** The user can turn floating motion ON/OFF.
- If ON, only SVG layers and emblem drift by a few pixels with very
  slow **19, 27 and 33 second** cycles, using CSS transform/opacity.
- No JavaScript animation loop; zero running animation when OFF.
- The OS prefers-reduced-motion setting always suppresses actual
  animation even if the stored user preference is ON.
- User's choice is persisted locally, with graceful storage fallback.
- No decoration on third-party pages, inputs or DRM video surfaces.

## Review gates

Validate both 1672x941 and 1366x768 snapshots, light and dark.
Verify theme and motion toggles, reload persistence, keyboard labels,
reduced motion, and low-overhead implementation.

Original user image remains the canonical **light** appearance; Mystic
Night is its owner-approved alternative. Any later material design
departure still requires explicit owner approval and a versioned amendment.
