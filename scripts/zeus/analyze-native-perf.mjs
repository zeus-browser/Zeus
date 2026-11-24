// Offline diagnostic reducer for a single Zeus Native QA log.
// Explicit allowlist: never print raw log lines, URLs, search text, IDs,
// profiles, page titles, cookies or page contents.
import { readFileSync, statSync } from "node:fs";
import { pathToFileURL } from "node:url";

const STARTUP = /^ZEUS_QA_STARTUP phase=([a-z-]+) elapsed_ms=(\d+)$/;
const PHASE =
  /zeus-search-perf: phase=([a-z-]+) unix_ms=(\d+) app_elapsed_ms=(\d+)/;
const SPAN =
  /zeus-search-perf: (zoom-cache-miss-store-read|native-view-create|native-presentation-apply|native-navigation-start|native-navigation-commit|native-presentation-begin)\s+([^\r\n]*)/;
const PAINT =
  /zeus-search-perf: (paint-cover-start|paint-cover-uncovered|paint-cover)\s+([^\r\n]*)/;
const MAX_LOG_BYTES = 16 * 1024 * 1024;
const MAX_MILLIS = 24 * 3600 * 1000;
const KNOWN_PHASES = new Set([
  "omnibox-submit-refused-validation",
  "omnibox-submit-requested",
  "omnibox-submit-accepted",
  "omnibox-submit-refused",
  "newtab-search-refused-validation",
  "newtab-search-accepted",
  "newtab-search-rejected",
  "newtab-run-refused-validation",
  "newtab-run-requested",
  "newtab-run-accepted",
  "newtab-run-rejected",
  "launcher-search-refused-validation",
  "launcher-search-refused-session",
  "launcher-search-accepted",
  "launcher-search-refused",
  "launcher-run-refused-validation",
  "launcher-run-requested",
  "launcher-run-accepted",
  "launcher-run-rejected",
  "browser-open-url-refused-validation",
  "browser-open-url-requested",
  "browser-open-url-accepted",
  "browser-open-url-refused",
]);
const KNOWN_STARTUP = new Set([
  "async-runtime-ready",
  "runtime-floor-checked",
  "storage-opened",
  "privileged-runtime-directories-ready",
  "privileged-main-config-ready",
  "privileged-main-window-build-start",
  "privileged-main-window-built",
  "privileged-main-hardened",
  "native-engine-installed",
  "blocker-service-admission-start",
  "blocker-service-started",
  "shell-created",
  "privileged-app-navigation-start",
  "chrome-document-loaded",
  "chrome-frontend-ready",
  "chrome-window-shown",
]);
const SPAN_NAMES = new Set([
  "zoom-cache-miss-store-read",
  "native-view-create",
  "native-presentation-apply",
  "native-navigation-start",
  "native-navigation-commit",
  "native-presentation-begin",
]);
// These pairs bracket one synchronous native command, not a whole search or
// a renderer paint. Never join arbitrary phase events from a busy QA log.
const ADMISSION_PAIRS = new Map([
  ["omnibox-submit-requested", ["omnibox-submit-accepted", "omnibox-submit-refused"]],
  ["newtab-run-requested", ["newtab-run-accepted", "newtab-run-rejected"]],
  ["launcher-run-requested", ["launcher-run-accepted", "launcher-run-rejected"]],
  ["browser-open-url-requested", ["browser-open-url-accepted", "browser-open-url-refused"]],
]);
const ADMISSION_TERMINALS = new Set([...ADMISSION_PAIRS.values()].flat());

function millis(value) {
  if (typeof value !== "string" || !/^\d{1,12}$/.test(value)) return null;
  const number = Number(value);
  return Number.isSafeInteger(number) && number <= MAX_MILLIS ? number : null;
}

function field(text, name) {
  return (
    text.match(new RegExp(`(?:^|\\s)${name}=([a-zA-Z0-9-]+)(?:\\s|$)`))?.[1] ??
    null
  );
}

function statistics(values) {
  if (!values.length) return null;
  const sorted = values.toSorted((a, b) => a - b);
  return {
    samples: sorted.length,
    minMs: sorted[0],
    medianMs: sorted[Math.floor((sorted.length - 1) / 2)],
    maxMs: sorted.at(-1),
  };
}

export function analyze(text) {
  const stages = [];
  const searchPhases = new Map();
  const spans = new Map();
  const paintElapsed = [];
  const admissionEvents = [];
  let acceptedLines = 0;

  for (const line of text.split(/\r?\n/)) {
    let match = STARTUP.exec(line);
    if (match && KNOWN_STARTUP.has(match[1])) {
      const elapsed = millis(match[2]);
      if (elapsed !== null) {
        const last = stages.at(-1);
        stages.push({
          stage: match[1],
          elapsedMs: elapsed,
          previousStageDeltaMs:
            last && last.elapsedMs <= elapsed ? elapsed - last.elapsedMs : null,
        });
        acceptedLines++;
      }
      continue;
    }
    match = PHASE.exec(line);
    if (match && KNOWN_PHASES.has(match[1])) {
      // A phase alone has no guaranteed tab correlation. Report aggregate
      // occurrences rather than subtracting unrelated action timestamps.
      searchPhases.set(match[1], (searchPhases.get(match[1]) ?? 0) + 1);
      if (ADMISSION_PAIRS.has(match[1]) || ADMISSION_TERMINALS.has(match[1])) {
        const elapsed = millis(match[3]);
        admissionEvents.push({ phase: match[1], elapsed });
      }
      acceptedLines++;
      continue;
    }
    match = SPAN.exec(line);
    if (match && SPAN_NAMES.has(match[1])) {
      const elapsed = millis(field(match[2], "elapsed_ms"));
      if (elapsed !== null) {
        const branch =
          match[1] === "native-view-create" ? field(match[2], "branch") : null;
        const label =
          branch === "spare" || branch === "fresh"
            ? `${match[1]}:${branch}`
            : match[1];
        if (!spans.has(label)) spans.set(label, []);
        spans.get(label).push(elapsed);
        acceptedLines++;
      }
      continue;
    }
    match = PAINT.exec(line);
    if (match) {
      const token = field(match[2], "token");
      const elapsed = millis(field(match[2], "elapsed_ms"));
      const unix =
        match[1] === "paint-cover-start"
          ? Number(field(match[2], "unix_ms"))
          : null;
      if (
        token &&
        /^\d+$/.test(token) &&
        match[1] === "paint-cover-start" &&
        Number.isFinite(unix)
      ) {
        acceptedLines++;
      } else if (match[1] === "paint-cover-uncovered" && elapsed !== null) {
        paintElapsed.push(elapsed);
        acceptedLines++;
      }
    }
  }

  // Correlate only when the entire input has exactly one candidate request
  // and its immediate terminal result. This is a diagnostic upper bound on
  // command dispatch, not Enter-to-visible-pixels or a cross-tab correlation.
  const [requested, settled] = admissionEvents;
  const singleCommandAdmission =
    admissionEvents.length === 2 &&
    requested.elapsed !== null &&
    settled.elapsed !== null &&
    settled.elapsed >= requested.elapsed &&
    ADMISSION_PAIRS.get(requested.phase)?.includes(settled.phase)
      ? {
          entrance: requested.phase.replace(/-requested$/, ""),
          outcome: settled.phase.endsWith("-accepted") ? "accepted" : "refused",
          elapsedMs: settled.elapsed - requested.elapsed,
          evidence: "single-request-same-process-clock-only",
        }
      : null;

  return {
    kind: "zeus-qa-sanitized-performance-summary-v1",
    acceptedLines,
    startup: stages,
    searchPhaseCounts: Object.fromEntries(
      [...searchPhases].sort(([a], [b]) => a.localeCompare(b)),
    ),
    singleCommandAdmission,
    measuredSpanStatistics: Object.fromEntries(
      [...spans]
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([name, values]) => [name, statistics(values)]),
    ),
    paintCoverUncoverElapsed: statistics(paintElapsed),
    limitation:
      "No page pixels, tab linkage or Chrome control. Single-command admission is conditional and does not prove Enter-to-usable or performance parity.",
  };
}

if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(process.argv[1]).href
) {
  if (process.argv.length !== 4 || process.argv[2] !== "--file") {
    console.error(
      "Usage: node scripts/zeus/analyze-native-perf.mjs --file <local QA stdout/stderr log>",
    );
    process.exitCode = 2;
  } else {
    try {
      const path = process.argv[3];
      const stat = statSync(path);
      if (!stat.isFile() || stat.size > MAX_LOG_BYTES)
        throw new Error("Expected a local log file up to 16 MiB");
      console.log(JSON.stringify(analyze(readFileSync(path, "utf8")), null, 2));
    } catch {
      console.error(
        "Cannot inspect this QA log (not found, too large or unreadable).",
      );
      process.exitCode = 1;
    }
  }
}
