// Non-production, no third-party network, no browser automation. A person
// explicitly starts/stops this localhost-only fixture to compare native CDP
// counts against independent known synthetic Console/Network activity.
import { createServer } from "node:http";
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
