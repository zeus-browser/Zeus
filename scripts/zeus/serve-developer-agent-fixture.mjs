// Non-production, no third-party network, no browser automation. A person
// explicitly starts/stops this localhost-only fixture to compare native CDP
// counts against independent known synthetic Console/Network activity.
import { createServer } from "node:http";
import { randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const HOST = "127.0.0.1";
const PORT = 18718;
const page = readFileSync(
  new URL("./developer-agent-fixture.html", import.meta.url),
);

export function createFixtureServer() {
  return createServer((request, response) => {
    const route = request.url?.split("?", 1)[0];
    if (request.method !== "GET") {
      response
        .writeHead(405, { Allow: "GET", "Cache-Control": "no-store" })
        .end();
    } else if (route === "/") {
      response
        .writeHead(200, {
          "Content-Type": "text/html; charset=utf-8",
          "Cache-Control": "no-store",
          "X-Content-Type-Options": "nosniff",
        })
        .end(page);
    } else if (request.url === "/control-scroll") {
      const nonce = randomBytes(16).toString("hex");
      response
        .writeHead(200, {
          "Content-Type": "text/html; charset=utf-8",
          "Cache-Control": "no-store",
          "Content-Security-Policy":
            "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
          "X-Content-Type-Options": "nosniff",
          "Referrer-Policy": "no-referrer",
        })
        .end(
          `<!doctype html><html lang="en"><meta charset="utf-8"><meta id="zeus-control-fixture-v1" content="${nonce}"><title>Zeus QA inert scroll fixture</title><h1>Zeus QA inert scroll fixture</h1><pre>${"Zeus QA fixture row\n".repeat(400)}</pre></html>`,
        );
    } else if (route === "/ok") {
      response.writeHead(204, { "Cache-Control": "no-store" }).end();
    } else if (route === "/aborted") {
      // This intentionally emits a CDP loadingFailed event. It never sends
      // private data or reaches a remote service.
      request.socket.destroy();
    } else {
      response.writeHead(404, { "Cache-Control": "no-store" }).end();
    }
  });
}

if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(resolve(process.argv[1])).href
) {
  createFixtureServer().listen(PORT, HOST, () => {
    process.stdout.write(
      `Zeus Native Developer Agent QA fixture: http://${HOST}:${PORT}/\n`,
    );
    process.stdout.write(
      "Close with Ctrl+C. No browser is opened automatically.\n",
    );
  });
}
