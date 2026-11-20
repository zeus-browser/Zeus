# Zeus Work — native AI page diagnostic permission preference

**2026-11-20. Scope: Windows isolated QA (`zeus-native-qa`) Work
diagnostics.** This is not general file-system, browser Control or MCP
permission. The user's requested two-mode UX is a native diagnostic
permission choice, not a hidden tool power escalation.

## User-visible setting

Settings → **Work** → **AIページ診断の許可**:

- **毎回確認** (`ask`, safe default): when the AI actually calls
  `zeus_diagnose_selected_page`, the same Windows native dialog explicitly
  discloses that bounded numeric facts will be sent to the selected model.
  Denial and cancellation return no page report.
- **診断を常に許可** (`always`, explicit owner opt-in): for the same fixed
  native **read-only numeric** diagnosis only, no per-invocation native modal.
  The user's persisted choice is checked by the privileged Rust host,
  never supplied by the page or model. The AI request still requires an
  existing Work attempt, the correct profile, foreground Zeus window,
  current selected ordinary Browse tab, stable committed document,
  and a bounded/revocable native lease, with the existing fixed numeric
  allowlist and no page strings or URLs.

The dropdown is visible only in the Windows QA build with native Observe
support and for a regular profile. Production or unsupported builds do
not advertise a non-functional control. No new toolbar elements are added.

Preferences:

- `zephium-core::preferences` validates exactly `ask|always` for
  `work.native-diagnostics`, rejects malformed choices, and has a
  fail-closed absent/default `ask`.
- `frame/src/domain/preferences/preferences.svelte.ts` includes the
  default and reads/writes via existing trusted Settings UI.
- `desktop/src/lib.rs::setting_set` accepts only the usual authorized
  Main chrome and dispatches the app setting to persistent store. An
  admitted write immediately updates an in-memory native policy override,
  preventing asynchronous storage settling from leaving stale mode.
- When the owner selects `ask`, native Work Observe immediately
  invalidates any in-flight consent/sample before the persistence settles.
  A future `always` choice requires a new explicit settings write.
- `desktop/src/zeus_model_diagnostics.rs` checks this owner setting
  **after** the native selected-tab/profile preflight. An opt-in skips
  only the per-call modal, not the per-call reattestation, model-run
  cancellation, bounded sample, receipt-specific Stop or fixed fact
  allowlist. An active diagnostic remains revocable if Work/AI is turned
  off or the selected tab loses scope.

## Acceptance and limits

### 2026-11-20 isolated Windows physical result

- **PASS**: full QA frontend + onboarding + native Windows rebuild; the
  Work Settings privacy group presented exactly one choice with two
  options and default **毎回確認**.
- **PASS**: changed to **診断を常に許可**, closed/relaunched the isolated
  QA browser, and verified **診断を常に許可** was still selected. Thus
  the persisted owner choice survives a process restart.
- **PASS (scripted provider, NOT a generative AI)**: with the local
  OpenAI-compatible test provider at 127.0.0.1:18818, Work actually
  called the native read-only diagnostic with **診断を常に許可** selected.
  **No native OS consent modal appeared.** The model endpoint counted
  two HTTP model requests, two offered tool envelopes, one sanitized
  returned tool result, one Work finish and **zero tool errors**.
  Work displayed measured warnings=2, errors=4, started=4,
  interrupted=2, consistent with the native localhost fixture.
- **PASS**: selected **毎回確認** again in Work Settings. Stopped the
  localhost event generator, restored the preexisting Groq GPT-OSS
  120B as Work model, removed the temporary custom endpoint, and
  stopped the exact matching scripted node helper process.
- **NOT_TESTED physically in this continuation**: deliberately
  in-flight `always` → `ask` revocation; Work-disable during an
  active sample; a real Groq call in the new `always` mode. Native
  code performs immediate cancellation on an admitted downgrade, but
  this boundary should be fault-injection/real-OS QA before production.
- **Real Groq limitation**: an independent Groq Work attempt while
  `always` was chosen ended with its existing
  "answer was lost on the way" provider/Work error before the test
  could prove an AI answer. Do not call that run a diagnostic PASS
  or mistake it for a missing native permission dialog.

Native policy source tests: one core preference test PASS. Svelte
typecheck 0 errors/0 warnings. QA Windows cargo check PASS.
The user's earlier approved real Groq Work tool result with DOM
nodes=180 remains a separate positive E2E result; no real provider
acceptance of persistent auto mode is claimed here.

Source/rustfmt/QA Windows build, core policy test and Svelte
typecheck are the minimum gates. Physical UI test must check that
the setting appears exactly once in QA Settings → Work, changing it
persists through restart, `always` allows only a named diagnostic
without another modal, `ask` restores the modal, and disabling Work
immediately revokes any observation. Do not claim those physical cases
PASS unless actually executed. A real Groq model result from the
earlier session already had explicit native approval; see
`docs/zeus/REAL_GROQ_FREE_API_QA_20261120.md`.

**Future Developer Agent Control tools must define their own permission
scopes.** This read-only permission setting cannot be silently interpreted
as full file access, arbitrary JS, navigation, installation, credentials,
or an unrestricted external MCP capability. If a general "full access"
mode is later built, the native UI must accurately describe those
additional scopes and the trusted host must enforce/revoke each one.
