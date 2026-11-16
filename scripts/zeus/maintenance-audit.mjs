#!/usr/bin/env node
/**
 * Read-only local Phase A evidence; never fetches, pushes, patches, or invokes
 * arbitrary commands from external data. A status is tied to this checkout.
 */
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const policy = JSON.parse(readFileSync(path.join(root, "zeus/maintenance-policy.json"), "utf8"));
const product = JSON.parse(readFileSync(path.join(root, "zeus/product.json"), "utf8"));
const status = { PASS: "PASS", FAIL: "FAIL", BLOCKED: "BLOCKED", NOT_TESTED: "NOT_TESTED" };

function git(args) {
  try {
    return execFileSync("git", args, {
      cwd: root, encoding: "utf8", timeout: 10_000, windowsHide: true,
      stdio: ["ignore", "pipe", "ignore"],
    }).trim();
  } catch {
    return null;
  }
}

function sha256(relative) {
  try {
    return createHash("sha256")
      .update(readFileSync(path.join(root, relative)))
      .digest("hex");
  } catch {
    return null;
  }
}

function verdict(ok, failure = "FAIL") {
  if (ok === null) return status.NOT_TESTED;
  return ok ? status.PASS : failure;
}

const head = git(["rev-parse", "HEAD"]);
const branch = git(["branch", "--show-current"]);
const base = product.upstreamBaseCommit;
const knownBase = git(["cat-file", "-t", base]);
const upstreamUrl = git(["remote", "get-url", policy.upstream.remote]);
const pushUrl = git(["remote", "get-url", "--push", policy.upstream.remote]);
const shallowValue = git(["rev-parse", "--is-shallow-repository"]);
const upstreamTip = git(["rev-parse", "--verify", "refs/remotes/upstream/main"]);
const mergeBase = upstreamTip ? git(["merge-base", "HEAD", "upstream/main"]) : null;
const changes = git(["status", "--porcelain=v1"]);
const lockfileHashes = {
  cargo: sha256("Cargo.lock"),
  pnpm: sha256("pnpm-lock.yaml"),
};
// Phase A includes LOCAL CI inventory only. Read a fixed small allowlist,
// never run workflow contents or infer that GitHub Actions has passed.
const ciWorkflowHashes = {
  zeusPolicy: sha256(".github/workflows/zeus-policy.yml"),
  mainCI: sha256(".github/workflows/ci.yml"),
  securityReview: sha256(".github/workflows/security-review.yml"),
};
const checks = {
  gitRepository: verdict(head ? true : null),
  upstreamRemote: verdict(upstreamUrl === null ? null : upstreamUrl === policy.upstream.expectedFetchUrl),
  upstreamPushDisabled: verdict(pushUrl === null ? null : pushUrl === "zeus-upstream-push-disabled"),
  knownBaseCommit: verdict(knownBase === null ? null : knownBase === "commit"),
  recordedBase: verdict(base === policy.upstream.baselineCommit),
  commonAncestor: verdict(mergeBase === null ? null : mergeBase === base),
  completeHistoryForUpstreamMerge: shallowValue === null ? status.NOT_TESTED :
    shallowValue === "false" ? status.PASS : status.BLOCKED,
  cargoLockfile: verdict(lockfileHashes.cargo === null ? null : true),
  pnpmLockfile: verdict(lockfileHashes.pnpm === null ? null : true),
  // Definitions present != successful CI execution. Independent Zeus
  // qualification and currently published upstream state remain unknown.
  ciDefinitionsPresent: verdict(Object.values(ciWorkflowHashes).every(Boolean)),
  zeusCiExecution: status.NOT_TESTED,
  upstreamTipFreshness: status.NOT_TESTED,
  // Expected during feature development; BLOCKED means do not promote this
  // checkout as an already-clean release, not a faulty audit command.
  localTreeClean: changes === null ? status.NOT_TESTED :
    changes === "" ? status.PASS : status.BLOCKED,
  nativeWindowsBuild: status.NOT_TESTED,
  googleYoutubeSignIn: status.NOT_TESTED,
  localPasswordManager: status.NOT_TESTED,
  automaticMergeDisabled: verdict(policy.automation.automaticMergeEnabled === false),
  automaticReleaseDisabled: verdict(policy.automation.automaticReleaseEnabled === false),
};

const report = {
  schemaVersion: 1,
  audit: "local-read-only-phase-a",
  policyStatus: policy.status,
  project: product.project,
  branch,
  head,
  upstream: { fetchUrl: upstreamUrl, pushDisabled: pushUrl === "zeus-upstream-push-disabled",
    recordedBase: base, trackedTip: upstreamTip, mergeBase, shallow: shallowValue === "true" },
  lockfileHashes,
  ciWorkflowHashes,
  checks,
  // Not a GitHub update signal: the clone may not have fetched recently.
  limitations: [
    "No network fetch or claim about currently published upstream releases",
    "Shallow history blocks automatic upstream merge qualification",
    "No Windows native login, browser or credential tests performed by this script",
    "A working upstream CI file does not prove Zeus-specific CI is passing",
    "Local CI workflow hashes attest only inspected bytes, not execution or policy efficacy",
    "The last fetched upstream tip may be stale; Phase A does not fetch network updates",
  ],
};
if (process.argv.includes("--json")) {
  process.stdout.write(JSON.stringify(report, null, 2) + "\n");
} else {
  process.stdout.write([
    `Zeus maintenance local audit (branch=${branch ?? "unknown"})`,
    ...Object.entries(checks).map(([name, result]) => `  ${name}: ${result}`),
    "No fetch, merge, signing, release or browser login was attempted.",
  ].join("\n") + "\n");
}
if (Object.values(checks).includes(status.FAIL)) {
  process.exitCode = 1; // e.g. unsafe upstream URL or automation enabled.
}
