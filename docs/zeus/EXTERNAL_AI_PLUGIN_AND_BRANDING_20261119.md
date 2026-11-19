# Zeus diagnostics for Codex and ChatGPT — shared MCP and honest branding

**Decision:** Owner proposed on 2026-11-19 that the same Zeus browser
diagnostics be available to Zeus Work, Codex, and ChatGPT. Also requested
that ordinary browser UI stop looking like Zephium. This records the
architecture and the first scoped UI change; **no working diagnostic MCP
server or native DOM/Console/Network collector is claimed**.

**Later 2026-11-19 amendment:** Owner chose to finish the native Developer
Agent before any plugin. The QA-only bounded CDP counter reader and Work
numeric report have now been coded; see
`NATIVE_DEVELOPER_READER_20261119.md`. The source work does not satisfy
the missing native acceptance/AI-tool gates, so external MCP is deferred.

## Why an MCP plugin instead of three separate implementations

One **Rust-owned diagnostics core** must be the sole authority over page
observation and controls. It already has isolated QA preflight, native tab/
document witnesses and expiring *readless* local leases (see
`NATIVE_DEVELOPER_AGENT_TARGET.md` and the 2026-11-16–18 work contracts).
It does **not** yet have production user approval, an authorized page
collector, a structured report, or model/tool exposure. Do not confuse the
existing Zephium Work browsing engine with completed arbitrary-tab Developer
Agent diagnostics.

| Consumer | Connection | Shared scope |
| --- | --- | --- |
| Zeus Work | Internal trusted Rust tool adapter (existing Work admission) | Same authorized diagnostics core, not a parallel observer |
| Local Codex / ChatGPT desktop with local computer access | Local **stdio MCP** adapter or narrowly authenticated loopback bridge; OS user binding | Only explicit read-only diagnostic receipts from the same core |
| ChatGPT web plugin | Authenticated **remote HTTPS MCP** or supported Secure MCP Tunnel; no public raw localhost listener | Same read-only report schema and native approvals, stricter egress limits |

ChatGPT and Codex use the same MCP tool schema, but connecting to one surface
does not automatically connect the other; transport and account/workspace
eligibility differ. Do not ship a fake public MCP URL, hard-code a personal
API key, silently start a tunnel, or assume the user's ChatGPT plan grants
custom remote-MCP creation. Official references (checked 2026-11-19):

- <https://developers.openai.com/plugins/concepts/plugins>
- <https://learn.chatgpt.com/docs/extend/mcp>
- <https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt>

## Minimal useful tool contract (future, NOT_IMPLEMENTED)

1. `zeus.runtime_status`: safe version/build/diagnostics capability and
   whether an explicit native observation session exists; no account,
   browsing history, site URLs, process arguments or credentials.
2. `zeus.tabs_list`: user-approved sanitized tab titles/hostnames or opaque
   refs. Must not silently enumerate private profiles or windows.
3. `zeus.diagnostics_snapshot`: user picks **one** tab in Zeus; Rust checks
   selected window, profile, tab, committed navigation epoch, document,
   consent, TTL, Stop serial and active foreground state **at read time**.
   Returns bounded DOM outline, console severity/message classification,
   network request categories/status/timing and source-provenance/unknowns.
   Default **no raw page text/URL, fetch bodies, auth, cookies, tokens,
   passwords, or DRM media**. Hostile page text never becomes tool policy.
4. `zeus.diagnostics_diff` and `zeus.diagnostics_export`: sanitized,
   content-bounded change summary with explicit timestamps/build/scope,
   no hidden persistent telemetry or automatic cloud upload.
5. `zeus.tabs_reload` / `zeus.tabs_navigate`: **not in initial plugin**;
   separate short-lived Control authority, per-command native approval and
   post-effect verification before exposure even to trusted local Codex.

**Access model:** default-off. A native Zeus dialog grants Observe to one
committed tab for a short period. The MCP adapter can only present a bound
receipt; it cannot create or extend authority. Stop, navigation, profile
change, tab close, lost foreground, disabled Work or expiry revoke it
independently of the AI model. All external responses pass the same Rust
redaction and size/time budgets. Deny replay and mismatched caller IDs.
Keep the diagnostics port distinct from file/shell/Git privilege.

## Build order and acceptance gates

- **P0:** Prove one-tab native Observe on a synthetic **non-YouTube** test
  page with consent and a fixed TTL. Validate no secrets or cross-tab data,
  negative tests for revocation and navigation races. No external port yet.
- **P1:** Wire typed DOM/Console/Network metadata to Zeus Work; compare
  against independent ground truth; use only native approved tools.
- **P2:** Ship local, disabled-by-default MCP adapter for Codex/ChatGPT
  desktop and test the very same report bytes and failure semantics.
- **P3:** Make a private remote ChatGPT MCP plugin when supported in the
  owner's workspace, with OAuth or secure tunnel, session binding and user
  review. Evaluate remote egress and prompt injection before publication.
- **P4:** Only after read-only acceptance, design separate Control scopes.

Success is **one actual report visible in Zeus Work and in a Codex/ChatGPT
client**, with matching approved target/provenance, no credential leakage,
working Stop/revocation, and user-observed native QA. Source contracts and
plugin listing alone are not success.

## Zeus UI branding rule

| What is shown | Policy |
| --- | --- |
| Browser title, controls, owned pages, help and Work tool labels | **Zeus** |
| OpenAI/Anthropic/Google/Groq API provider names | Keep their **real provider** names |
| Upstream Zephium hosted-model login, plan, billing, account/credits | **Do not relabel as Zeus AI**: Zeus has no such service. Remove their sign-in offer from the Zeus-native model/key UI and show an honest account-unavailable explanation. Keep upstream standalone screens unaffected. |
| About/license/source attribution and GitHub source references | Keep factual Zephium upstream credit |
| Internal protocol types, crates, old migration test names, backend service URLs | Do not blanket-replace; changing IDs/routes/keys is a compatibility/security risk |

The `ZEUS_UI_CONTEXT` in `frame/src/shared/lib/zeus-ui-context.ts` is provided by the
real `Shell.svelte`. Scoped downstream changes include
`sections/AiPage.svelte` (BYOK instead of upstream hosted sign-in),
`sections/AccountPage.svelte` (honest Zeus unsupported-account state),
and `ModelPicker.svelte` (no upstream hosted cloud seat on the Zeus surface).
Standalone upstream component fixtures without Zeus context retain their
original service behavior and legitimate tests. More legacy labels on other
screens must be audited individually; this is **not** complete UI migration.

**Source verification:** Svelte static check **0 errors / 0 warnings**.
Dedicated Chromium component tests for Zeus AI Settings, Zeus Account and
Zeus Work model picker each **PASS**, independently of the original upstream
service controls. The full AI Settings group initially had one new
ambiguous-text test lookup; it was fixed and the dedicated test reran PASS.
The broader inherited AccountPage test file reported **3 failures** in
legacy expectations (October-relative credit text and a macOS Keychain
message on Windows); other tests passed, and this is **not** a full-suite
qualification. Do not assert these failures existed before this change
without a baseline or rewrite unrelated expectations just for green tests.

**QA boundary:** A frontend component pass is not native UI proof. The owner
may have an older QA browser still running; neither close it nor overwrite
its executable. Use `scripts/zeus/build-native-adblock-qa.ps1` after normal
exit before checking the new settings and Work picker on the real Windows UI.
