# Upstream provenance, notices and update policy

Base source: https://github.com/zephium-browser/Zephium

- Pinned bootstrap upstream commit:
  `1c4846cec9a9a0ab40ed45113d69a3f3c244d279`.
- Git remote name: `upstream` (fetch allowed; push disabled).
- Product branch: `zeus/main`. Keep original upstream `main` intact.
- Clone may be shallow/partial; do not confuse a truncated local
  history with upstream's actual full history. Fetch safely when needed.
- Zeus should have its own repository remote and updater identity
  rather than pushing to Zephium's main repository.

Zephium source is under **MPL-2.0**. Preserve original file-level
notices, original `LICENSE` and all `NOTICE` / attribution assets.
Mozilla Public License 2.0 carries file-level modification and
source-availability obligations on distribution.
Bundled filter assets may have independent **CC BY-SA 3.0** and
**GPL-3.0** conditions; do not assume the whole dependency tree
can be relicensed or embedded without review.

The **Zephium name and logo are not licensed under MPL-2.0**.
The source checkout still contains Zephium branding as inherited
upstream resources, but Zeus distributions must use Zeus-owned
names/assets. Brand replacement should be reviewed for app ID,
storage, updater URLs, icons, installer names, auth/redirect URIs,
and consumer-facing text; do not do a destructive global string
replacement.

Liminal-owned material is a separate source repository and can be
selected for port with its own third-party vendor/rule attribution.
Never import its private gzip evidence or local secrets.

Before publishing, perform a license inventory covering every
modified upstream file, vendored dependencies, filter lists,
third-party Twitch scriptlets and installer resources. Preserve
Zephium credit; do not imply official Zephium endorsement.
