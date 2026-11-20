import test from "node:test";
import assert from "node:assert/strict";
import { once } from "node:events";
import { request } from "node:http";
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
    await assert.rejects(get("/aborted?tick=3"), /socket hang up|ECONNRESET/);
  } finally {
    await new Promise((resolve, reject) => {
      server.close((error) => (error ? reject(error) : resolve()));
      server.closeAllConnections();
    });
  }
});
