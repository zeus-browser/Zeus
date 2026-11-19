import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { gunzipSync } from "node:zlib";

const root = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../..",
);
const seed = path.join(root, "assets/blocker-seed/v1");
const read = (name) => readFileSync(path.join(seed, name));
const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

test("the embedded official seed is an intact nine-source, post-oaeb package", () => {
  const catalogBytes = read("catalog.json");
  const catalog = JSON.parse(catalogBytes.toString("utf8"));
  const envelope = JSON.parse(read("release-seed.json").toString("utf8"));

  assert.ok(
    catalog.revision >= 202611172316,
    "old quick fixes cannot enable oaeb",
  );
  assert.equal(catalog.sources.length, 9);
  assert.equal(sha256(catalogBytes), envelope.catalog_manifest_sha256);

  for (const source of catalog.sources) {
    const artifact = envelope.assets.find(
      (asset) => asset.target === source.target,
    );
    assert.ok(artifact, `${source.id}: missing bundled release asset`);
    const compressed = read(`${source.target}.gz`);
    const uncompressed = gunzipSync(compressed);
    assert.equal(compressed.length, artifact.compressed_length, source.id);
    assert.equal(sha256(compressed), artifact.compressed_sha256, source.id);
    assert.equal(uncompressed.length, source.length, source.id);
    assert.equal(sha256(uncompressed), source.sha256, source.id);
  }

  const quickFixes = gunzipSync(read("ublock-quick-fixes.txt.gz")).toString(
    "utf8",
  );
  assert.ok(
    quickFixes.includes('context.client.userAgent*="oaeb"'),
    "the official YouTube player request edit is not bundled",
  );
  assert.ok(
    quickFixes.includes("createCommentParams") && quickFixes.includes("oaeb"),
    "YouTube marker must be stripped from comment requests",
  );
  const builtin = readFileSync(
    path.join(root, "crates/zephium-blocker/src/zephium_rules.txt"),
    "utf8",
  );
  assert.ok(
    builtin.includes(
      "zephium-player-marker, lactmilli oaeb channel yahi inline",
    ),
    "the browser's own marker must work with both old and new official sources",
  );
});
