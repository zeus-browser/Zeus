import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const source = readFileSync(
  new URL("../../desktop/src/content_fullscreen.rs", import.meta.url),
  "utf8",
);

test("failed native page fullscreen restores caption without falsely claiming F11 ownership", () => {
  const start = source.indexOf("if active {");
  const entryFailure = source.indexOf(
    "window.set_fullscreen(true).is_err()",
    start,
  );
  const restore = source.indexOf(
    "set_caption_suppressed(&window, false);",
    entryFailure,
  );
  const earlyReturn = source.indexOf("return;", entryFailure);
  const takeOwner = source.indexOf("*taken = Some(already);", entryFailure);
  assert.ok(start >= 0 && entryFailure > start);
  assert.ok(restore > entryFailure && restore < earlyReturn);
  assert.ok(
    takeOwner > earlyReturn,
    "owner must only be recorded after native fullscreen succeeds",
  );
  assert.match(source, /app\.run_on_main_thread\(move \|\|/);
});
