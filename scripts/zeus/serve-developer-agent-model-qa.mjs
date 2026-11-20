#!/usr/bin/env node
// QA-only deterministic OpenAI Chat Completions fixture. NOT an AI model.
// It tests the genuine Zeus Work -> model tool-call -> native OS permission ->
// sanitized tool result flow without anyone's API keys or external traffic.
// Binds strictly to loopback; never prints, records or forwards prompts.
import http from "node:http";

const host = "127.0.0.1";
const port = 18818;
const model = "zeus-qa-scripted-not-ai";
const diagnostic = "zeus_diagnose_selected_page";
const maxBytes = 512 * 1024;
let requestCount = 0;
let toolOffers = 0;
let toolResults = 0;
let toolErrorResults = 0;
let finishCalls = 0;

const server = http.createServer(async (req, res) => {
  if (req.method === "GET" && req.url === "/v1/models") {
    res.writeHead(200, { "content-type": "application/json; charset=utf-8" });
    res.end(
      JSON.stringify({
        object: "list",
        data: [{ id: model, object: "model", owned_by: "zeus-local-qa" }],
      }),
    );
    return;
  }
  if (req.method === "GET" && req.url === "/health") {
    res.writeHead(200, { "content-type": "application/json" });
    res.end(
      JSON.stringify({
        status: "qa-only",
        model,
        requests: requestCount,
        tool_offers: toolOffers,
        tool_results: toolResults,
        tool_error_results: toolErrorResults,
        finish_calls: finishCalls,
      }),
    );
    return;
  }
  if (req.method !== "POST" || req.url !== "/v1/chat/completions") {
    res.writeHead(404).end();
    return;
  }
  let bytes = 0;
  const chunks = [];
  try {
    for await (const chunk of req) {
      bytes += chunk.length;
      if (bytes > maxBytes) throw Error("too_large");
      chunks.push(chunk);
    }
    const body = JSON.parse(Buffer.concat(chunks).toString("utf8"));
    if (body.model !== model || body.stream !== true)
      throw Error("bad_request");
    requestCount += 1;
    const toolAvailable = (body.tools ?? []).some(
      (row) => row.function?.name === diagnostic,
    );
    if (toolAvailable) toolOffers += 1;
    const responses = (body.messages ?? []).filter(
      (row) => row.role === "tool",
    );
    // Never print messages, page identifiers, raw model requests, or tool
    // results. Only counts/classifications are available at /health.
    const observed = responses.find((row) => {
      if (typeof row.content !== "string") return false;
      try {
        return JSON.parse(row.content).source === "zeus_native_webview2";
      } catch {
        return false;
      }
    });
    if (observed) toolResults += 1;
    if (
      responses.some(
        (row) =>
          typeof row.content === "string" && row.content.startsWith("Error:"),
      )
    )
      toolErrorResults += 1;
    res.writeHead(200, {
      "content-type": "text/event-stream; charset=utf-8",
      "cache-control": "no-cache",
      connection: "close",
    });
    const emit = (value) => res.write(`data: ${JSON.stringify(value)}\n\n`);
    const finishOffered = (body.tools ?? []).some(
      (row) => row.function?.name === "finish",
    );
    if (responses.length > 0 && finishOffered) {
      finishCalls += 1;
      const result = observed ? JSON.parse(observed.content) : null;
      const text = result
        ? `Scripted QA confirmed numeric result: warnings=${result.console_warning_events ?? "unknown"}, errors=${result.console_error_events ?? "unknown"}, started=${result.network_request_events ?? "unknown"}, interrupted=${result.network_failed_or_cancelled_events ?? "unknown"}. This is NOT generative AI.`
        : "Scripted QA confirms native refusal/unavailability. No numeric page report was disclosed to this simulated model.";
      emit({
        choices: [
          {
            index: 0,
            delta: {
              role: "assistant",
              tool_calls: [
                {
                  index: 0,
                  id: `zeus_qa_finish_${requestCount}`,
                  type: "function",
                  function: {
                    name: "finish",
                    arguments: JSON.stringify({
                      title: "QA Diagnostic",
                      reply: {
                        headline: "Scripted diagnostic verification",
                        text,
                      },
                    }),
                  },
                },
              ],
            },
            finish_reason: null,
          },
        ],
      });
      emit({ choices: [{ index: 0, delta: {}, finish_reason: "tool_calls" }] });
    } else if (toolAvailable && responses.length === 0) {
      emit({
        choices: [
          {
            index: 0,
            delta: {
              role: "assistant",
              tool_calls: [
                {
                  index: 0,
                  id: `zeus_qa_call_${requestCount}`,
                  type: "function",
                  function: { name: diagnostic, arguments: "{}" },
                },
              ],
            },
            finish_reason: null,
          },
        ],
      });
      emit({ choices: [{ index: 0, delta: {}, finish_reason: "tool_calls" }] });
    } else {
      emit({
        choices: [
          {
            index: 0,
            delta: {
              role: "assistant",
              content:
                "QA fixture: no eligible diagnostic tool or a native refusal. This is NOT an AI model.",
            },
            finish_reason: "stop",
          },
        ],
      });
    }
    emit({ choices: [], usage: { prompt_tokens: 100, completion_tokens: 16 } });
    res.end("data: [DONE]\n\n");
  } catch {
    res.writeHead(400, { "content-type": "application/json" });
    res.end('{"error":{"message":"Invalid local QA request"}}');
  }
});

server.listen(port, host, () => {
  process.stdout.write(
    `Zeus scripted model QA (NOT AI) at http://${host}:${port}/v1\n`,
  );
});
