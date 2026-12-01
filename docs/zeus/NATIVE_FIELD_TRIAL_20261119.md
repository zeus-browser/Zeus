# Zeus Windows Native QA — first owner-run field trial (2026-11-19)

This is an **ordinary developer QA runbook**, not a stable release or evidence
that the full `PRODUCT_NORTH_STAR_V1.md` goals are complete. The owner explicitly
deferred Google/YouTube embedded sign-in parity. Do not test or bypass that
restriction while evaluating ordinary browsing.

## What is ready vs. still missing

**A useful real-world bug-fixing cycle is possible now**: there is a genuinely
separate `app.zeus.native-qa` identity, built-in WebView2 native browser
renderer, real Zeus UI, tab/search/history/bookmark/download/profile/Work
interfaces and guarded built-in site adapters. Historical native smoke proved
New Tab, website navigation, toolbar and Work entry, not complete reliability.

**Still not complete or qualified**: YouTube non-skippable/midroll/Slow parity;
four-second search latency against Chrome; Ctrl+L/F11/fullscreen and heavy-tab
real-world regression; all v1.5 internal screens and native dialogs; real MV3
extension cohort; password manager end-to-end and restart/profile scenarios;
DRM/A-V site matrix; actual Work agent task execution; native Developer Agent
consented page DOM/Console/Network collection and control; automated safe
upstream maintenance; independent signed Zeus installer/updater. Google and
YouTube embedded site login remains owner-DEFERRED, **not** a release PASS.

## Build latest QA — separate, debug-only, build does NOT launch

From `D:\広告ブロッカー\Zeusproject` in PowerShell:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\zeus\build-native-adblock-qa.ps1
```

The build helper refuses to overwrite a running binary at this exact path,
sets `TAURI_CONFIG` to the **isolated QA identity**, builds both Vite frontends,
uses the ASCII-only Rust target and MSVC, and validates the finished binary.
No real profile override (`APPDATA`, `WEBVIEW2_USER_DATA_FOLDER`) is required.
Close only the QA app you started; never kill or replace another browser.

Append `-Optimized` for performance trials. It builds the same isolated QA
executable with Cargo dev-profile optimization level 2.

After it reports `Build complete`, **the owner** can launch explicitly:

```powershell
& "$env:TEMP\zeus-cargo-ascii-target\debug\zephium-desktop.exe"
```

The executable filename is inherited from upstream. The QA app identity and
window title are Zeus Native QA. Do not distribute this binary or confuse it
with a future `Zeus Setup.exe` release. To try new fixes, exit this exact QA
process normally, rebuild, then launch it again.

**2026-11-19 qualification:** This complete build sequence finished
successfully using current HEAD source. The QA binary was updated at
`2026-11-19 05:36:02 UTC` and its SHA-256 is recorded in
`CONTINUATION_20261119.md`. Frontend + onboarding Vite, Windows MSVC Cargo
build and four selected Zeus QA/toolbar/branding/navigation contracts
(14 individual tests) passed. The program itself was deliberately **not
launched**, so UI, website loading, actual blocker outcomes and AI runtime
remain **NOT_TESTED on this fresh executable**.

## Short real-world smoke — run in order, report failures immediately

| Priority | Owner action | What to record; no private credentials or URLs needed |
| --- | --- | --- |
| 0 | Start, open two tabs, navigate to a public example site, back/forward/reload | Launch failure, missing bar, tab state, native crash, any blank view |
| 1 | Search the same innocuous phrase once in top omnibox and once in New Tab | Rough Enter-to-visible delay **for each entrance**, cold/warm distinction; Chrome control optional |
| 2 | With a normal site active, press `Ctrl+L`, `F11` and then `F11` again | Actual address focus/selection and whole-window fullscreen/return, not just command dispatch |
| 3 | Visit a long public YouTube video with ads enabled upstream; watch beyond the first 10 seconds and a potential midroll | Preroll/midroll/skippable status, observed Slow, A/V sync, warning, duration; do not collect private account material |
| 4 | Enter and leave video fullscreen, then open 10+ tabs | Black/white transition, toolbar recovery, tab duplication/memory warning/freeze |
| 5 | Use history, bookmarks, a small harmless download, private tab and return to Work UI | Missing actions, incorrect v1.5 styling, persistence, failed/held transfer states; do not run an unapproved AI agent |

Treat each as **PASS / FAIL / NOT_TESTED**. A problem report needs only the
step, observed vs. expected, approximate duration, and whether the action is
reproducible after a normal restart. For a search comparison separate
**first visible pixels** from **usable search results**. Video tests must
distinguish skippable ads from non-skippable/in-band ads and never redefine a
successful Skip click as total ad prevention.

## Test and evidence boundaries

- Source-only test PASS is not a native browser field-trial PASS.
- A current QA binary must be rebuilt after source commits; yesterday's
  compiled executable cannot contain today's changes.
- Never change a real user's Chrome/Edge profile or install an extension to
  make a native blocker look successful. No account cookies, passwords,
  authentication responses or DRM-media dumps in reports.
- Keep the project's real release gates disabled; StackMarshal remains
  nonblocking orchestration under `AGENTS.md`, not a substitute for QA.

## Owner's actual feedback on the 2026-11-19 field trial

These are owner-observed **FAIL** cases, not simulated QA or historical
expectations. An approximately 20-second desktop recording accompanies
the Twitch report. The recording shows a visually stationary VOD picture,
but cannot independently establish which ad/playlist transition caused it.

| Gate | Owner evidence | Current engineering response |
| --- | --- | --- |
| YouTube preroll | Ads now appear **even at video start**; previous successful preroll report is historical | Investigate the original Zephium native blocker, uBO source/trust and document-start registration before adding another ad-skip script. Source audit only; actual root cause UNKNOWN |
| Twitch VOD | During an archived video, no ad is played, but playback visibly stops around a suspected ad break | Limit live-only VAFT interception on `/videos/<id>` and SPA live→recording paths; source tests PASS, **physical VOD retest required** |
| Browser UI | Side actions worked while top equivalents were absent, and the permanent left rail wasted space | Ordinary Browse now has only top controls for tabs, address, Work, History, Downloads, native Tools/Settings and Profile. Contextual Settings/Work/tool panels remain when opened; native screenshot/interaction QA required |

The QA executable built earlier on 2026-11-19 at 05:36 UTC **predates these
fixes**. Test the newer changes only after exiting the isolated QA app and
rebuilding it with the pinned build script above. Do not interpret old binary
behavior as proof the new code failed.
