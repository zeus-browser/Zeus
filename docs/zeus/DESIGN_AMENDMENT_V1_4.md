# Zeus UI v1.4 — adjustable browser control sizes and future sound cues

**Owner-requested 2026-11-13. Pending full visual review.**

- Preserve v1.3 mathematical motion as the owner's currently approved
  motion direction. The user may request more motion later.
- Provide one live slider in Zeus appearance settings for tab, toolbar,
  buttons, side rail, omnibox and quick links. **80–125%** in increments
  of 1%; default **100%** is the existing v1.3 size.
- The 80% end is roughly two steps smaller than v1.3, and 125% approaches
  the initial v1.1 size. Do not mistake this for website zoom or OS DPI.
- Store the preference locally with validation/clamping and a 100% reset.
  Size changes must not reduce readability or break compact viewports.
- Keep sound-effect integration optional and separate from rendering:
  typed browser-owned tab.open/tab.close/tab.select events are emitted,
  with **no actual audio playback** now. Later audio must be opt-in,
  independently muteable and configurable, and must never depend on
  page scripts, URL content or credentials.
- After owner acceptance of UI, prioritize implementing the native browser
  and auth/password feasibility. Do not call this prototype a functioning
  browser or claim native Google sign-in.
