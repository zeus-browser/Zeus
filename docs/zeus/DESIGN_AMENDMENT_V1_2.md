# Zeus UI amendment v1.2 — visible float and Full HD review

**Motion model superseded by experimental v1.3:**
[DESIGN_AMENDMENT_V1_3.md](DESIGN_AMENDMENT_V1_3.md). Full HD review
priority from v1.2 remains in force.

**Owner feedback on 2026-11-13:** the v1.1 movement was almost imperceptible.
Increase the apparent floating motion of the lightning emblem and geometric
wallpaper. Use **1920 × 1080 (16:9)** as the primary screenshot/review viewport
for future UI work, while keeping responsive browser layouts.

This amends only the motion and review viewport of v1.1. The original
1672 × 941 image remains the canonical Frost Light **visual reference**,
not a fixed app window size.

## Motion contract

- User-controllable ON/OFF; **OFF by default** and stored locally.
- ON: clearly perceptible yet calm independent orbits of the emblem,
  geometry and constellation SVG layers. Three staggered cycles:
  **7.5 s, 12 s, 9 s** respectively.
- Lightning moves up to ~29 px vertically across its loop, with ~17 px
  lateral sweep and gentle ±1.6° lean.
- Layer motion has 39–45 px horizontal and 27–32 px vertical travel.
  Keep the visual hierarchy clear and the search/input surfaces stationary.
- CSS transform/opacity only. No continuous JS, WebGL, full-screen
  filter animation, or content-site overlays. Animated scale creates
  overscan without changing the original motion-OFF composition.
- OFF means no running decoration animations. OS reduced-motion preference
  still overrides ON and suppresses motion.

## Responsive visual reviews

1. **1920 × 1080:** primary Full HD design/review screenshot.
2. **1672 × 941:** compare directly against the original owner reference.
3. **1366 × 768:** compact desktop regression, avoiding clipping/overflow.

All three are viewport checks, not hardcoded window sizes. Capture each
theme and inspect motion ON/OFF, persistence, reduced-motion and keyboard
accessibility. Native integration remains a separate approval gate.
