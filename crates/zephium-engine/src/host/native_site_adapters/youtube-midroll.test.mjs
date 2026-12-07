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
  let playerReady = options.playerReady ?? true;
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
    getElementById(name) { return playerReady && name === "movie_player" ? player : null; },
    addEventListener(type, fn) { callbacks.set(type, fn); },
  };
  const location = { protocol: "https:", hostname: options.host ?? "www.youtube.com", pathname: options.path ?? "/watch", search: options.path ? "" : "?v=one" };
  const context = {
    document: doc,
    location,
    MutationObserver: class {
      constructor(fn) { this.callback = fn; this.target = null; this.connected = false; observers.push(this); }
      observe(target, options) { this.target = target; this.options = options; this.connected = true; }
      disconnect() { this.connected = false; }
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
    videoCallbacks,
    playerObservers: () => observers.filter(observer => observer.target === player && observer.connected),
    location,
    callbacks,
    setAd(value) { ad = value; },
    setPlayerReady(value) { playerReady = value; },
    rootObserverConnected() { return observers.some((observer) => observer.target === doc.documentElement && observer.connected); },
    setDisabled(value) { disabled = value; },
    setVisible(value) { visible = value; },
    played(seconds) { video.currentTime = seconds; videoCallbacks.get("timeupdate")?.(); },
    flush() { while (animation.length) animation.shift()(); },
    mutated() { for (const observer of [...observers]) if (observer.connected) observer.callback(); },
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

test("document-wide player discovery observer retires on DOMContentLoaded attachment", () => {
  const page = youtube({ playerReady: false });
  assert.equal(page.rootObserverConnected(), true);
  page.setPlayerReady(true);
  page.callbacks.get("DOMContentLoaded")();
  assert.equal(page.rootObserverConnected(), false);
  page.played(30);
  page.setAd(true);
  page.mutated();
  page.flush();
  assert.equal(page.clicks(), 1);
});

test("document-wide player discovery observer retires when its own callback attaches", () => {
  const page = youtube({ playerReady: false });
  assert.equal(page.rootObserverConnected(), true);
  page.setPlayerReady(true);
  page.mutated();
  assert.equal(page.rootObserverConnected(), false);
});

test("non-video YouTube pages never install a document-wide observer or skip a preview player", () => {
  for (const path of ["/", "/results", "/feed/subscriptions", "/@somechannel", "/playlist"]) {
    const page = youtube({ path });
    assert.equal(page.rootObserverConnected(), false, `unexpected observer on ${path}`);
    page.played(40);
    page.setAd(true);
    page.mutated();
    page.flush();
    assert.equal(page.clicks(), 0, `unexpected ad handling on ${path}`);
  }
});

test("direct video routes retain discovery without watching the homepage", () => {
  for (const path of ["/watch", "/live/stream-id", "/shorts/clip-id", "/clip/clip-id", "/embed/clip-id"]) {
    const page = youtube({ path, playerReady: false });
    assert.equal(page.rootObserverConnected(), true, `video route not observed: ${path}`);
  }
});

test("YouTube SPA navigation arms the discovery observer on watch, then retires it on home", () => {
  const page = youtube({ path: "/", playerReady: false });
  assert.equal(page.rootObserverConnected(), false);

  page.location.pathname = "/watch";
  page.location.search = "?v=one";
  page.callbacks.get("yt-navigate-start")();
  assert.equal(page.rootObserverConnected(), false, "navigation start must not observe an unsettled route");
  page.callbacks.get("yt-navigate-finish")();
  assert.equal(page.rootObserverConnected(), true);

  page.location.pathname = "/";
  page.location.search = "";
  page.callbacks.get("yt-navigate-start")();
  assert.equal(page.rootObserverConnected(), false);
  page.callbacks.get("yt-navigate-finish")();
  assert.equal(page.rootObserverConnected(), false);

  page.setPlayerReady(true);
  page.played(50);
  page.setAd(true);
  page.mutated();
  page.flush();
  assert.equal(page.clicks(), 0);
});

test("a subsequent watch navigation still discovers a player and skips a real later midroll", () => {
  const page = youtube({ path: "/", playerReady: false });
  page.location.pathname = "/watch";
  page.location.search = "?v=two";
  page.callbacks.get("yt-navigate-start")();
  page.callbacks.get("yt-navigate-finish")();
  assert.equal(page.rootObserverConnected(), true);
  page.setPlayerReady(true);
  page.mutated();
  assert.equal(page.rootObserverConnected(), false);
  page.played(20);
  page.setAd(true);
  page.mutated();
  page.flush();
  assert.equal(page.clicks(), 1);
});

test("source does not override video identity, audio/video or network APIs", () => {
  assert.doesNotThrow(() => new Script(source));
  assert.doesNotMatch(source, /(?:\.seekTo\s*\(|\.loadVideoById\s*\(|\.playbackRate\s*=|\.muted\s*=|\.currentTime\s*=|window\.fetch\s*=|XMLHttpRequest\.prototype\.open\s*=)/);
  assert.doesNotMatch(source, /chrome\.(?:runtime|storage|tabs)/);
});

test("the subtree observer runs only during ads and the content listener retires at confirmation", () => {
  const page = youtube();
  const [classObserver] = page.playerObservers();
  assert.equal(page.playerObservers().length, 1);
  assert.equal(classObserver.options.subtree, false);
  assert.equal(classObserver.options.childList, undefined);
  assert.deepEqual(Array.from(classObserver.options.attributeFilter), ["class"]);
  page.played(9);
  assert.equal(page.videoCallbacks.has("timeupdate"), true);
  page.played(10);
  assert.equal(page.videoCallbacks.has("timeupdate"), false);

  page.setAd(true);
  classObserver.callback();
  const adObserver = page.playerObservers().find(observer => observer !== classObserver);
  assert.equal(adObserver.options.subtree, true);
  assert.equal(adObserver.options.childList, true);
  page.setAd(false);
  classObserver.callback();
  assert.deepEqual(page.playerObservers(), [classObserver]);
});
