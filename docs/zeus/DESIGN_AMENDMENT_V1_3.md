# Zeus UI experiment v1.3 — compact chrome and parametric ornament

**Motion-direction acceptance (2026-11-13):** the owner accepted the
independently moving geometric patterns as the current direction.
The owner may request stronger motion later. Control sizing is now
owner-adjustable in [v1.4](DESIGN_AMENDMENT_V1_4.md).

**Owner-requested iteration (2026-11-13):**
shrink oversized tab/toolbar/sidebar/shortcut controls, keep the circular
instrument behind the lightning emblem *fixed*, and explore mathematical,
independently moving geometries rather than shifting the full wallpaper.

This is a **working visual experiment, pending owner inspection**. The
approved browser product goal and Frost Light / Mystic Night identity are
unchanged. No generated imagery; every new decorative element is Svelte SVG.

## Geometric motion

- Both original SVG wallpapers stay still.
- The central emblem's astrolabe circles, tick marks and guide arcs stay still.
  Only the inner lightning polygon and its highlight float (7.5 s period,
  ~18 px vertical and ~12 px horizontal total travel).
- A separate inline SVG hosts 12 independent nested hexagonal/circular
  glyphs and 6 small orbiting constellation points. Each traces an ellipse
  represented by eight evenly spaced angle samples:
  `x(t) = rx cos(t + phase)`; `y(t) = ry sin(t + phase)`.
  Individual speeds vary from 9–16 seconds with distinct phase offsets,
  ellipse radii and spin directions. Nested polygon meshes rotate very
  slowly (36–57 s).
- Motion is CSS-only and stays inside browser-owned decoration. The field,
  emblem and text are separate DOM layers. No animation on ordinary tab
  controls, URL/search field, visited websites or video output.
- The existing animation ON/OFF and local preference continue to work.
  Motion is OFF by default; OS reduced-motion overrides ON.

## Compact chrome, not compact click accuracy

- Tab strip height 32 px, maximum individual tab width 230 px.
- Window bar 36 px; navigation bar 46 px; omnibox 34 px tall.
- Command rail 64 px wide; its icon buttons 36 × 38 px.
- Quick-link plates 72 × 62 px; search card 56 px high.
- Preserve keyboard focus, accessible labels, contrast and readable text.
  These are initial *preview* values and can be tuned after inspection.

## Evidence gates

- Capture real 1920x1080 light/dark screenshots, plus 1672x941 and 1366x768.
- Verify visible motion of **bolt only** relative to a stationary ring.
- Verify individual polygon orbits, visual hierarchy, toggle OFF, reload
  persistence, reduced-motion and responsiveness.
- Existing v1.2 whole-background drifting is superseded.
- No production/native-shell integration until owner accepts this experiment.
