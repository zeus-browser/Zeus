# Zeus extension-compatibility contract

**Objective:** retain Zephium's already implemented extension mechanism,
not promise full Chrome compatibility without evidence.

Upstream README says Chrome Web Store installation and a cohort of
popular extensions are supported. The implementation includes
`crates/zephium-webext/`, Windows WebView2 qualification and
`desktop/src/webext/`. A source tree or a README assertion is not
an independently verified Zeus compatibility result.

For Windows, Microsoft WebView2 has a profile-level extension API.
It does **not** imply that all Chrome extensions, MV3 workers,
`declarativeNetRequest`, debugging, proxy and permission APIs behave
identically to Chrome. Preserve installed extension isolation, host
permissions, review, revocation and exact error reporting.

## Initial acceptance cohort

| Category | First checks |
| --- | --- |
| Password management | Bitwarden or 1Password: fill only in authorized frames and profiles |
| Styles | Dark Reader: injection scope and no protected-page corruption |
| Media/UI | SponsorBlock: real YouTube selected-content lifecycle |
| Clipboard/content | DeepL or similar: permissions and explicit user gesture |
| Zeus's own modules | Native Liminal-derived adapters MUST NOT depend on any extension being installed |

For each actual extension version record: source, store/distribution
method, profile, permissions, install/uninstall, background lifecycle,
content scripts, options, messaging, disabled state, errors, and
security isolation. Label **PASS/FAIL/UNSUPPORTED/NOT_TESTED**.

Full Chrome Web Store parity is an **aspiration**, not a currently
proven acceptance claim. Do not silently widen native IPC access
to make extensions "work."

## Windows MV3 source findings (2026-11-26)

`zephium_webext::limits::windows_mv3_compatibility` distinguishes required
permissions, optional permissions and manifest entries. Its statuses are
`KnownUnsupported`, `SourcePreparedNotTested` and `NotTested`.
`SourcePreparedNotTested` describes the local package transformation.
For restricted site access this includes permission narrowing and the
removal of `activeTab`. It does not establish native API availability.
The existing installation warnings still use required declarations.
An invalid declared service worker fails preparation. Windows rebuilds
older prepared packages from their recorded originals when it revalidates
the preparation revision.
