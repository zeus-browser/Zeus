# Zeus Windows native UX — 2026-11-14

**Scope:** approved Windows chrome, navigation feedback, regression QA and
early Olympian Poise v1.5 visual migration of History, Downloads and
Settings. This is not a Stable installer or public release.

## Native window controls and tab placement

Zephium originally hid its native caption behind a top-edge pointer dwell.
Zeus now keeps the actual Win32 minimize, maximize/restore and close
buttons opaque and expanded during ordinary browsing. It preserves their
accessibility, native window actions and snap behavior. The native
hit-test band is limited to the right controls corner, so the tab row
remains clickable, and the old caption transition cannot offset WebView2.

The 36px top tab row reserves 138px for those native controls. The tab
strip is intrinsically sized instead of growing to the window edge;
the plus is adjacent to the last tab, and remains operational when
many tabs scroll horizontally.

**Native QA PASS:** real Windows UIA controls were visible without hover.
Actual maximize and restore operations worked. Clicking plus added a
tab and moved plus to the new end. A large tab set demonstrated horizontal
overflow while keeping the top toolbar present.

## Search-to-page latency

The owner's 1920x1080 capture showed roughly four seconds of blank navy
content during a search-to-Google-results transition. The capture does
not isolate network time, native search settlement or presentation wait.
The existing scoped native search and exact URL-presentation gate are
security boundaries and remain unchanged.

Zeus now displays a restrained `ページを読み込んでいます` progress
indicator when a native tab is loading and no ordinary/new-tab/internal
page is being rendered; it occupies the formerly blank content area
behind the native WebView. **This improves feedback, not proven
time-to-first-paint.** Measure Enter, search admission, navigation
begin, commit and actual first visible pixels before any latency claim.
Do not log typed queries, credentials or page content to diagnostics.

**11/14 QA follow-up:** A generic Google search entered from native
New Tab was not yet identifiable as a results document at the first
UIA observation (about 1.0s after Enter), and was identifiable at
the next (about 5.3s after Enter). The second Windows accessibility
snapshot itself was expensive, so this is an *observation bracket*,
not a reliable 5.3s network or rendering benchmark. On arrival the
browser still projected `loading=true`. No responsible search-speed
improvement claim can yet be made; the native timing breakdown remains
a required follow-up. Do not weaken URL-presentation admission to
force a quicker apparent response.

## Native regression evidence

| Gate | Status | Evidence/limitations |
| --- | --- | --- |
| Native window controls without hover | PASS | UIA controls, maximize and restore |
| Tab addition adjacent to final tab | PASS | Actual QA button clicks |
| Multiple tabs / overflow | PASS (basic) | Horizontal overflow; further loaded-site stress outstanding |
| HTML5 video fullscreen | PASS (basic) | W3Schools sample fills screen; Esc restores normal chrome |
| Ctrl+T | PASS (Win32 key events) | Synthetic GUI shortcut method did not open a tab; foreground-checked Win32 Ctrl-down/T-down/T-up/Ctrl-up did create a New Tab |
| Ctrl+L / F11 | NOT QUALIFIED | Desktop modifier injection gave inconsistent results; native Ctrl+L focus/launcher outcome not verified; fullscreen video was tested separately |
| Speed improvement | NOT QUALIFIED | Loading feedback implemented, no network/paint breakdown |
| Full DRM, sound sync, GPU load | NOT QUALIFIED | Not inferred from sample video fullscreen |

## History, Downloads and Settings first visual pass

These lazy native pages import `frame/src/app/zeus/native-internal.css`,
scoped to `data-zeus-native="v1.5"`. The approved dark/light glass,
ceremonial gold lines, controlled frosted backgrounds, consistent headers,
selection/hover styles and forced-colors fallback are used. History and
Downloads headers include a Zeus lightning mark; Downloads and Settings
add a restrained Zeus overline. The actual HistorySession,
DownloadsList and Settings data/IPC controls were **not replaced**.
Nothing is injected into third-party page WebViews. Styles are lazy,
and the original startup bundle limits remain enforced.

Visual fidelity across nested dialogs and all screen sizes is not yet
claimed complete. In the rebuilt Windows QA app, **History list and
search rendered with the Zeus lightning header**, **Settings General
and Appearance rendered in dark mode**, and the **Appearance light/dark
switch visibly updated the screen; dark was restored afterward**.
The Downloads tool opened with its empty state and the rail stayed
usable, but the standalone Downloads library page and nonempty
download row styling have not been visually qualified. Upstream
account-provider identity remains explicitly Zephium as required by
`AGENTS.md`; it is not product-owned Zeus copy. Keyboard and
performance qualification remain open.

**Focused test results:** History model (8) and session (7), and
DownloadsList (14) passed. The broad Settings model file had 12/14
passing; two pre-existing About localization/install-timing scenarios
timed out at 20 seconds even on a focused rerun. Since this work
changes their CSS presentation, not the About timing code, do not
attribute these timeouts to the UX patch without a separate baseline.
All four Zeus structural Node contract checks, Svelte diagnostics
(0 errors/warnings), Prettier, Stylelint, production Vite CSS-budget
build and Windows QA cargo build passed.

## 11/14 parallel continuation — native UX versus Astra performance audit

An external GPT-6 Astra read-only audit is assigned the Chrome-relative
search latency root cause. Its report goes **outside this repo**, so
this branch must not commit incomplete Astra findings or edit the
audit's source-of-truth files. Until that report is reviewed, search
critical-path code and the WebView2 trusted presentation gate are
unchanged.

Zeus `Ctrl+L` direct omnibox focus was prototyped and passed a
focused Svelte component test (19/19), but the Windows QA session
could **not establish correct focus transfer from an active site
WebView2 into privileged chrome**. Since this would risk making
the shortcut worse, the unqualified prototype was **reverted**.
The original upstream launcher path is preserved. A subsequent
dedicated native-focus fix and owner QA are required before
claiming Chrome-equivalent `Ctrl+L`.

The Downloads tool panel now exposes the same **Open full page**
action as History using `ToolFrame.onexpand`, opening the existing
native `downloads` surface and closing its narrow panel. This
reuses the existing History-style navigation without changing
download data, permissions or actions. **Native QA PASS:** the
Downloads tool's More menu presented `Full mode`; clicking it
closed the panel and opened a full-width dark Zeus Library page
with lightning header, gold overline, legible empty state and
persistently visible tabs. Populated transfer rows remain
unqualified. F11 injection (both GUI tool and Win32 foreground
input) did not produce an observed window-fullscreen state; this
remains **NOT QUALIFIED / possible defect** and is not conflated
with the earlier successful HTML5 element fullscreen test.

## Later 11/14 native shortcut continuation

The prior Ctrl+L prototype had been correctly reverted because foreground
site WebView2 can retain keyboard focus when a Svelte input in the separate
privileged WebView2 calls `focus()` by itself. Zeus Native QA now requests
`ICoreWebView2Controller::MoveFocus(PROGRAMMATIC)` on the privileged controller
**before** emitting a distinct `url.focus.native` UI intent. The real top
address field then focuses and selects its full URL. If native scheduling or
the controller rejects the transfer, the inherited `url.focus` launcher path
is retained. The handoff is feature-gated to `zeus-native-qa`; upstream
Zephium's existing shortcut behavior is not changed.

Focused `AddressField` component tests **19/19 PASS** and a native keymap
regression verifies `Ctrl+L` and `F11` route to their intended command IDs.
These tests do not qualify Windows focus or fullscreen behavior with an
actually focused content WebView2; live QA is still needed. Existing `F11`
mapping and native window-fullscreen toggle were preserved rather than
inventing another handler on top of them.

For startup diagnosis and the correct current app timing breakdown, see
[NATIVE_SITE_ADBLOCK_MIGRATION_20261114.md](NATIVE_SITE_ADBLOCK_MIGRATION_20261114.md).
