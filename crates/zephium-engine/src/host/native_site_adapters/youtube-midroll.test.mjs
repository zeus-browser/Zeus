import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext, Script } from "node:vm";

const source = readFileSync(new URL("./youtube-midroll.js", import.meta.url), "utf8");

function youtube(options = {}) {
  const callbacks = new Map();
  const observers = [];
  const animation = [];
  const videoCallbacks = new Map();
  let ad = false;
  let clicks = 0;
  let disabled = false;
  let visible = true;
  const video = {
    currentTime: 0,
    readyState: 4,
    paused: false,
    addEventListener(type, fn) { videoCallbacks.set(type, fn); },
    removeEventListener(type) { videoCallbacks.delete(type); },
  };
  const button = {
    get disabled() { return disabled; },
    isConnected: true,
    getAttribute() { return "false"; },
    getClientRects() { return visible ? [{}] : []; },
    click() { clicks++; },
  };
  const player = {
    classList: { contains(name) { return (name === "ad-showing" || name === "ad-interrupting") && ad; } },
    querySelector(selector) { return selector.startsWith("video.") ? video : button; },
  };
  const doc = {
    readyState: "complete",
    documentElement: {},
    getElementById(name) { return name === "movie_player" ? player : null; },
    addEventListener(type, fn) { callbacks.set(type, fn); },
  };
  const location = { protocol: "https:", hostname: options.host ?? "www.youtube.com", pathname: "/watch", search: "?v=one" };
  const context = {
    document: doc,
    location,
    MutationObserver: class {
      constructor(fn) { this.callback = fn; observers.push(this); }
      observe() {}
      disconnect() {}
    },
    requestAnimationFrame(fn) { animation.push(fn); },
    getComputedStyle() { return { display: "block", visibility: "visible" }; },
    queueMicrotask(fn) { animation.push(fn); },
    WeakMap,
  };
  context.window = context;
  context.top = context;
  context.globalThis = context;
  if (options.inFrame) context.top = {};
  runInNewContext(source, context);
  return {
    context,
    video,
    location,
    callbacks,
    setAd(value) { ad = value; },
    setDisabled(value) { disabled = value; },
    setVisible(value) { visible = value; },
    played(seconds) { video.currentTime = seconds; videoCallbacks.get("timeupdate")?.(); },
    flush() { while (animation.length) animation.shift()(); },
    mutated() { for (const observer of [...observers]) observer.callback(); },
    clicks: () => clicks,
  };
}

test("ad displayed before the first real content time is never misclassified as midroll", () => {
  const page = youtube();
  page.setAd(true);
  page.mutated();
  page.flush();
  assert.equal(page.clicks(), 0);
  page.setAd(false);
  page.played(5);
  page.setAd(true);
  page.mutated();
  page.flush();
  assert.equal(page.clicks(), 0);
});

test("only a visible enabled midroll skip control is clicked, at most twice", () => {
  const page = youtube();
  page.played(20);
  page.setAd(true);
  page.setDisabled(true);
  page.mutated();
  page.flush();
  assert.equal(page.clicks(), 0);
  page.setDisabled(false);
  page.setVisible(false);
  page.mutated();
  page.flush();
  assert.equal(page.clicks(), 0);
  page.setVisible(true);
  for (let i = 0; i < 5; i++) { page.mutated(); page.flush(); }
  assert.equal(page.clicks(), 2);
});

test("a later midroll can skip again when YouTube reuses the same Skip button", () => {
  const page = youtube();
  page.played(20);
  page.setAd(true);
  for (let i = 0; i < 5; i++) { page.mutated(); page.flush(); }
  assert.equal(page.clicks(), 2);

  // Mutations during the SAME ad cannot give extra attempts.
  page.mutated();
  page.flush();
  assert.equal(page.clicks(), 2);

  // Only a real ad-showing -> content boundary starts a new attempt window.
  page.setAd(false);
  page.mutated();
  page.flush();
  page.setAd(true);
  for (let i = 0; i < 5; i++) { page.mutated(); page.flush(); }
  assert.equal(page.clicks(), 4);
});

test("route change clears a previous video's content-start permission", () => {
  const page = youtube();
  page.played(80);
  page.location.search = "?v=two";
  page.callbacks.get("yt-navigate-finish")();
  page.setAd(true);
  page.mutated();
  page.flush();
  assert.equal(page.clicks(), 0);
});

test("the fallback never runs in embedded frames or unrelated domains", () => {
  for (const options of [{ inFrame: true }, { host: "youtube.com" }, { host: "notyoutube.com" }]) {
    const page = youtube(options);
    assert.equal(page.context.__zeusMidrollFallbackV1, undefined);
    assert.equal(page.clicks(), 0);
  }
});

test("source does not override video identity, audio/video or network APIs", () => {
  assert.doesNotThrow(() => new Script(source));
  assert.doesNotMatch(source, /(?:\.seekTo\s*\(|\.loadVideoById\s*\(|\.playbackRate\s*=|\.muted\s*=|\.currentTime\s*=|window\.fetch\s*=|XMLHttpRequest\.prototype\.open\s*=)/);
  assert.doesNotMatch(source, /chrome\.(?:runtime|storage|tabs)/);
});
