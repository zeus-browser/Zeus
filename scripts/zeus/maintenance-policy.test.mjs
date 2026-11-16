import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (name) => readFileSync(path.join(root, name), "utf8");
const policy = JSON.parse(read("zeus/maintenance-policy.json"));
const product = JSON.parse(read("zeus/product.json"));
const requiredStatus = ["PASS", "FAIL", "BLOCKED", "NOT_TESTED"];

test("Zeus Evergreen maintenance boundaries are machine-checkable", () => {
  assert.equal(policy.engine.windowsRuntime, "webview2-evergreen");
  assert.equal(policy.engine.engineMaintainer, "microsoft");
  assert.equal(policy.engine.maintainChromiumFork, false);
  assert.equal(policy.engine.fixedVersionDefault, false);
  assert.equal(policy.engine.runtimeAndSdkVersionSeparate, true);
  assert.equal(product.maintenanceGoal.contract, policy.source);
  assert.equal(product.maintenanceGoal.status, "phase-a-local-audit-only");
  assert.equal(product.maintenanceGoal.automaticMergeEnabled, false);
  assert.equal(product.maintenanceGoal.automaticReleaseEnabled, false);
});

test("No unsafe ZMA automation is enabled in initial phase", () => {
  for (const key of [
    "dailyWatchEnabled", "autonomousPullRequestsEnabled",
    "automaticMergeEnabled", "automaticReleaseEnabled",
    "mayAccessSigningKeys", "mayUseRealUserProfiles",
  ]) assert.equal(policy.automation[key], false, key);
  assert.equal(policy.upstream.writeToUpstreamAllowed, false);
  assert.equal(policy.upstream.requireHistoryBeforeMergingShallowClone, true);
  assert.deepEqual(policy.acceptanceStatuses, requiredStatus);
  assert.ok(policy.manualApprovalRequired.includes("identity-credentials-profiles"));
  assert.ok(policy.manualApprovalRequired.includes("installer-updater-signing-publication"));
  assert.ok(policy.testLanes.T1.includes("windows"));
  assert.ok(read("AGENTS.md").includes("MAINTENANCE_STRATEGY_V1.md"));
});

test("Maintenance audit is strictly read-only and never claims local tests are native acceptance", () => {
  const source = read("scripts/zeus/maintenance-audit.mjs");
  assert.ok(source.includes('["merge-base", "HEAD", "upstream/main"]'));
  assert.ok(source.includes('sha256("Cargo.lock")'));
  assert.ok(source.includes('sha256("pnpm-lock.yaml")'));
  assert.ok(source.includes("nativeWindowsBuild: status.NOT_TESTED"));
  assert.ok(source.includes("googleYoutubeSignIn: status.NOT_TESTED"));
  assert.ok(source.includes('sha256(".github/workflows/zeus-policy.yml")'));
  assert.ok(source.includes('sha256(".github/workflows/ci.yml")'));
  assert.ok(source.includes("ciDefinitionsPresent:"));
  assert.ok(source.includes("zeusCiExecution: status.NOT_TESTED"));
  assert.ok(source.includes("upstreamTipFreshness: status.NOT_TESTED"));
  assert.ok(!source.includes('git(["fetch"'));
  assert.ok(!source.includes('git(["push"'));
  assert.ok(!source.includes('git(["merge",'));
  assert.ok(!source.includes('git(["reset"'));
});
