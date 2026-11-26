import test from "node:test";
import assert from "node:assert/strict";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { request } from "node:http";
import { runInNewContext } from "node:vm";
import { createFixtureServer } from "./serve-developer-agent-fixture.mjs";

test("native QA fixture serves only deterministic local synthetic diagnostic traffic", async () => {
  const server = createFixtureServer();
  try {
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    const address = server.address();
    assert.ok(address && typeof address === "object");

    const get = (path) =>
      new Promise((resolve, reject) => {
        const client = request(
          { hostname: "127.0.0.1", port: address.port, path, method: "GET" },
          (response) => {
            const chunks = [];
            response.on("data", (chunk) => chunks.push(chunk));
            response.on("end", () =>
              resolve({
                status: response.statusCode,
                body: Buffer.concat(chunks).toString(),
                headers: response.headers,
              }),
            );
          },
        );
        client.on("error", reject);
        client.end();
      });

    const page = await get("/");
    assert.equal(page.status, 200);
    assert.match(page.body, /Zeus Developer Agent/);
    assert.match(page.body, /console\.error\(/);
    assert.match(page.body, /console\.warn\(/);
    assert.match(page.body, /document\.createElement\("span"\)/);
    assert.match(page.body, /\/aborted\?tick=/);
    assert.match(page.body, /const tickMs = 500;/);
    assert.match(page.body, /const maxTicks = 180;/);
    assert.doesNotMatch(page.body, /index\s*%\s*3/);
    assert.equal((await get("/ok?tick=12")).status, 204);
    assert.equal((await get("/unrecognized")).status, 404);
    const scroll = await get("/control-scroll");
    assert.equal(scroll.status, 200);
    assert.equal(scroll.headers["cache-control"], "no-store");
    assert.match(
      scroll.headers["content-security-policy"],
      /default-src 'none';.*form-action 'none';.*frame-ancestors 'none'/,
    );
    assert.match(
      scroll.body,
      /id="zeus-control-fixture-v1" content="[a-f0-9]{32}"/,
    );
    assert.doesNotMatch(scroll.body, /<(?:script|form|input|iframe|style)\b/i);
    assert.notEqual(scroll.body, (await get("/control-scroll")).body);
    assert.equal((await get("/control-scroll?extra")).status, 404);
    await assert.rejects(get("/aborted?tick=3"), /socket hang up|ECONNRESET/);
  } finally {
    await new Promise((resolve, reject) => {
      server.close((error) => (error ? reject(error) : resolve()));
      server.closeAllConnections();
    });
  }
});

const script = readFileSync(
  new URL(
    "../../crates/zephium-engine/src/host/zeus_scroll.js",
    import.meta.url,
  ),
  "utf8",
);

function mockRenderer() {
  const exactUrl = "http://127.0.0.1:18718/control-scroll";
  const nonce = "0123456789abcdef0123456789abcdef";
  let marker = nonce;
  const scrolls = [];
  const window = {
    location: { href: exactUrl },
    frames: [],
    scrollX: 7,
    scrollY: 100,
    scrollTo(options) {
      scrolls.push(options);
      window.scrollY = options.top;
    },
  };
  window.top = window;
  const document = {
    forms: [],
    scripts: [],
    readyState: "complete",
    getElementById(id) {
      return id === "zeus-control-fixture-v1" && marker
        ? { getAttribute: () => marker }
        : null;
    },
  };
  const run = (...args) =>
    runInNewContext(`(() => { const run = ${script}\nreturn run(...args); })()`, {
      window,
      document,
      args,
      Date: { now: () => 1000 },
    });
  return {
    run,
    window,
    document,
    scrolls,
    nonce,
    setMarker: (value) => (marker = value),
  };
}

test("QA scroll renderer fences superseded documents and rolls back only the same operation", () => {
  const { run, window, scrolls, nonce, setMarker } = mockRenderer();
  assert.equal(run("prepare"), nonce);
  assert.deepEqual(Array.from(run("apply", 1, nonce, 300, 1300)), [100, 400]);
  assert.equal(scrolls.length, 1);
  assert.equal(scrolls[0].left, 7);
  assert.equal(run("apply", 1, nonce, 300, 1300), null);
  setMarker("abcdef0123456789abcdef0123456789");
  assert.equal(run("rollback", 1, nonce), null);
  assert.equal(window.scrollY, 400);
  setMarker(nonce);
  assert.equal(run("rollback", 1, nonce), true);
  assert.equal(window.scrollY, 100);
  assert.equal(run("rollback", 1, nonce), false);
  assert.equal(scrolls.length, 2);
});

test("QA scroll renderer refuses expiry, malicious input, early rollback and manual drift", () => {
  const { run, window, document, scrolls, nonce } = mockRenderer();
  assert.equal(run("apply", 1, nonce, 480, 1000), null);
  assert.equal(run("apply", 1, nonce, 481, 1300), null);
  assert.equal(run("apply", 1, nonce, -10, 999), null);
  assert.equal(run("rollback", 1, nonce), false);
  assert.equal(run("apply", 1, nonce, 480, 1300), null);
  document.forms = [{}];
  assert.equal(run("apply", 2, nonce, 480, 1300), null);
  document.forms = [];
  window.location.href = "http://127.0.0.1:18718/control-scroll#fragment";
  assert.equal(run("apply", 2, nonce, 480, 1300), null);
  window.location.href = "http://127.0.0.1:18718/control-scroll";
  assert.deepEqual(Array.from(run("apply", 2, nonce, 480, 1300)), [100, 580]);
  window.scrollY = 360;
  assert.equal(run("rollback", 2, nonce), false);
  assert.equal(window.scrollY, 360);
  assert.equal(scrolls.length, 1);
});
