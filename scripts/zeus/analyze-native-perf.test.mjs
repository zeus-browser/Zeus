import test from "node:test";
import assert from "node:assert/strict";
import { analyze } from "./analyze-native-perf.mjs";

test("retains only whitelisted startup phases and interval boundaries", () => {
  const result = analyze(
    [
      "ZEUS_QA_STARTUP phase=async-runtime-ready elapsed_ms=100",
      "ZEUS_QA_STARTUP phase=blocker-service-started elapsed_ms=220",
      "ZEUS_QA_STARTUP phase=chrome-window-shown elapsed_ms=390",
    ].join("\n"),
  );
  assert.deepEqual(result.startup, [
    {
      stage: "async-runtime-ready",
      elapsedMs: 100,
      previousStageDeltaMs: null,
    },
    {
      stage: "blocker-service-started",
      elapsedMs: 220,
      previousStageDeltaMs: 120,
    },
    { stage: "chrome-window-shown", elapsedMs: 390, previousStageDeltaMs: 170 },
  ]);
});

test("counts search entrance without leaking private search words or URLs", () => {
  const secret = "this-is-my-private-search";
  const result = analyze(
    [
      `sensitive-log url=https://www.google.com/search?q=${secret}`,
      "zeus-search-perf: phase=newtab-run-requested unix_ms=1790000000000 app_elapsed_ms=400",
      "zeus-search-perf: phase=newtab-run-accepted unix_ms=1790000000030 app_elapsed_ms=430",
      "zeus-search-perf: zoom-cache-miss-store-read elapsed_ms=25",
      "zeus-search-perf: native-view-create branch=spare elapsed_ms=12",
      "zeus-search-perf: native-view-create branch=fresh outcome=admitted elapsed_ms=80",
      "zeus-search-perf: native-presentation-apply outcome=admitted elapsed_ms=9",
      "zeus-search-perf: paint-cover-start token=105 unix_ms=1790000000040",
      "zeus-search-perf: paint-cover-uncovered token=105 reason=fcp elapsed_ms=115",
    ].join("\n"),
  );
  assert.deepEqual(result.searchPhaseCounts, {
    "newtab-run-accepted": 1,
    "newtab-run-requested": 1,
  });
  assert.deepEqual(result.measuredSpanStatistics["native-view-create:fresh"], {
    samples: 1,
    minMs: 80,
    medianMs: 80,
    maxMs: 80,
  });
  assert.deepEqual(result.paintCoverUncoverElapsed, {
    samples: 1,
    minMs: 115,
    medianMs: 115,
    maxMs: 115,
  });
  assert.ok(!JSON.stringify(result).includes(secret));
  assert.ok(!JSON.stringify(result).includes("105"));
});

test("isolates one synchronous native admission using only the process clock", () => {
  const result = analyze(
    [
      "zeus-search-perf: phase=omnibox-submit-requested unix_ms=1790000000000 app_elapsed_ms=400",
      "zeus-search-perf: phase=omnibox-submit-accepted unix_ms=1790000000030 app_elapsed_ms=430",
    ].join("\n"),
  );
  assert.deepEqual(result.singleCommandAdmission, {
    entrance: "omnibox-submit",
    outcome: "accepted",
    elapsedMs: 30,
    evidence: "single-request-same-process-clock-only",
  });
});

test("keeps native navigation spans separate and omits wall timestamps", () => {
  const result = analyze([
    "zeus-search-perf: native-navigation-start unix_ms=1790000000000 elapsed_ms=0",
    "zeus-search-perf: native-navigation-commit unix_ms=1790000002700 elapsed_ms=2700",
    "zeus-search-perf: native-presentation-begin unix_ms=1790000002990 elapsed_ms=290",
    "zeus-search-perf: native-navigation-unknown unix_ms=1790000002990 elapsed_ms=99",
  ].join("\n"));
  assert.equal(result.acceptedLines, 3);
  assert.equal(result.measuredSpanStatistics["native-navigation-commit"].medianMs, 2700);
  assert.equal(result.measuredSpanStatistics["native-presentation-begin"].medianMs, 290);
  assert.equal(result.singleCommandAdmission, null);
  assert.ok(!JSON.stringify(result).includes("179000000"));
});

test("refuses to mispair admission phases in a concurrent or incomplete trace", () => {
  const interleaved = analyze(
    [
      "zeus-search-perf: phase=omnibox-submit-requested unix_ms=1790000000000 app_elapsed_ms=400",
      "zeus-search-perf: phase=newtab-run-requested unix_ms=1790000000010 app_elapsed_ms=410",
      "zeus-search-perf: phase=omnibox-submit-accepted unix_ms=1790000000020 app_elapsed_ms=420",
    ].join("\n"),
  );
  assert.equal(interleaved.singleCommandAdmission, null);
  const backwards = analyze(
    [
      "zeus-search-perf: phase=newtab-run-requested unix_ms=1790000000000 app_elapsed_ms=500",
      "zeus-search-perf: phase=newtab-run-accepted unix_ms=1790000000020 app_elapsed_ms=300",
    ].join("\n"),
  );
  assert.equal(backwards.singleCommandAdmission, null);
});

test("measures a single launcher refusal without treating it as page paint", () => {
  const result = analyze(
    [
      "zeus-search-perf: phase=launcher-run-requested unix_ms=1790000000000 app_elapsed_ms=1000",
      "zeus-search-perf: phase=launcher-run-rejected unix_ms=1790000000002 app_elapsed_ms=1002",
    ].join("\n"),
  );
  assert.deepEqual(result.singleCommandAdmission, {
    entrance: "launcher-run",
    outcome: "refused",
    elapsedMs: 2,
    evidence: "single-request-same-process-clock-only",
  });
  assert.equal(result.paintCoverUncoverElapsed, null);
});

test("unrecognized events, invalid times and malformed logs cannot be replayed", () => {
  const result = analyze(
    [
      "zeus-search-perf: phase=private-secret-file unix_ms=1 app_elapsed_ms=50",
      "zeus-search-perf: native-view-create branch=fresh elapsed_ms=9999999999999999",
      "ZEUS_QA_STARTUP phase=chrome-window-shown elapsed_ms=99<script>",
    ].join("\n"),
  );
  assert.equal(result.acceptedLines, 0);
  assert.deepEqual(result.startup, []);
  assert.deepEqual(result.searchPhaseCounts, {});
  assert.deepEqual(result.measuredSpanStatistics, {});
});
