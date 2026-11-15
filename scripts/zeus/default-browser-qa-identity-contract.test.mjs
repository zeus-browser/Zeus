import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const source = readFileSync(
  new URL("../../desktop/src/default_browser.rs", import.meta.url),
  "utf8",
);
const windows = readFileSync(
  new URL("../../desktop/src/default_browser/windows.rs", import.meta.url),
  "utf8",
);

test("Zeus QA cannot request per-user OS browser registration even via trusted command", () => {
  assert.match(
    windows,
    /pub\(crate\) fn can_request\(\) -> bool \{\s*!cfg!\(feature = "zeus-native-qa"\)/,
  );
  assert.match(source, /can_request: windows::can_request\(\)/);
  const command = source.slice(
    source.indexOf("pub(crate) async fn default_browser_request"),
  );
  const reject = command.indexOf("if !windows::can_request() {");
  const registration = command.indexOf("windows::register()");
  assert.ok(reject >= 0 && registration > reject);
  assert.match(
    command.slice(reject, registration),
    /return Some\(read_status\(\)\.await\);/,
  );
});

test("normal OS browser registration still follows the approved user-triggered path", () => {
  assert.match(windows, /pub\(crate\) fn claim\(product: &str\)/);
  assert.match(windows, /Registration::for_product\(product\)/);
  assert.match(
    source,
    /if windows::register\(\) \{\s*windows::open_settings\(\);/,
  );
});
