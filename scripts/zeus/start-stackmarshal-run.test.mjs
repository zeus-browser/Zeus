import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import path from "node:path";
import { test } from "node:test";

const windows = process.platform === "win32";
const script = fileURLToPath(
  new URL("./start-stackmarshal-run.ps1", import.meta.url),
);
const powershell = path.join(
  process.env.SystemRoot ?? "C:\\Windows",
  "System32",
  "WindowsPowerShell",
  "v1.0",
  "powershell.exe",
);

function call(args, env = process.env) {
  const result = spawnSync(
    powershell,
    [
      "-NoProfile",
      "-NonInteractive",
      "-ExecutionPolicy",
      "Bypass",
      "-File",
      script,
      ...args,
    ],
    {
      encoding: "utf8",
      env,
      timeout: 15_000,
    },
  );
  assert.equal(result.status, 0, `helper failed: ${result.stderr}`);
  return JSON.parse(result.stdout.trim());
}

test(
  "an overlong objective refuses before touching StackMarshal",
  { skip: !windows },
  () => {
    const result = call(["-Objective", "x".repeat(513)]);
    assert.equal(result.run_started, false);
    assert.equal(result.fallback_to_direct_mcp, true);
    assert.equal(result.reason, "objective_too_long");
  },
);

test(
  "a Windows cmd-shim metacharacter in the objective is refused, not evaluated",
  { skip: !windows },
  () => {
    const result = call(["-Objective", "Zeus development & another command"]);
    assert.equal(result.run_started, false);
    assert.equal(result.fallback_to_direct_mcp, true);
    assert.equal(result.reason, "unsafe_objective_shell_characters");
  },
);

test(
  "an unavailable StackMarshal CLI falls back without stopping implementation",
  { skip: !windows },
  () => {
    const withoutCli = {
      ...process.env,
      Path: path.dirname(powershell),
      PATH: path.dirname(powershell),
    };
    const result = call(["-Objective", "bounded demo scope"], withoutCli);
    assert.equal(result.run_started, false);
    assert.equal(result.fallback_to_direct_mcp, true);
    assert.equal(result.reason, "stackmarshal_not_installed");
  },
);

test(
  "a healthy installed StackMarshal can be probed without starting a Run",
  { skip: !windows },
  () => {
    const result = call(["-Objective", "bounded demo scope", "-ProbeOnly"]);
    assert.equal(result.run_started, false);
    assert.equal(result.run_verified, false);
    assert.equal(result.run_id, "");
    assert.ok(
      [
        "probe_ready_no_run_started",
        "stackmarshal_not_installed",
        "doctor_not_ready",
        "doctor_failed",
      ].includes(result.reason),
    );
  },
);
