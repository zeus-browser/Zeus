// Native adaptation of reviewed Liminal content/spotify-main.js and content/spotify.js.
// Liminal Shield MIT license: see LICENSE in this directory.
// Original SHA256 spotify-main.js: 18adc72be8b7636cb7b02664e3c1e550f9aefdc6d397865fe0f26f7a48adee0c
// Original SHA256 spotify.js: 5abf32944a867aa10f0a2df7e4926871dc7be10d5fad34aa8e452fbeb703a2a0
(() => {
  "use strict";
  if (!(window.top === window && location.protocol === "https:" &&
        location.hostname.toLowerCase().replace(/\.$/, "") === "open.spotify.com")) return;

  if (globalThis.__zeusSpotifyV1) return;
  Object.defineProperty(globalThis, "__zeusSpotifyV1", { value: true });

  const trace = typeof __ztMutation === "function" ? __ztMutation : null;
  const adLabel = /(^|[\s:：・\-])(広告|スポンサー|ad|advertisement|sponsored|광고|werbung|publicidad|annonce|reclame)($|[\s:：・\-])/i;
  const adEndpoint = /^https:\/\/spclient\.[^/]+\.spotify\.com\/(ad-logic\/|ads\/v\d+\/)/i;
  const cosmeticSlots = '#desktop-ad, [data-testid="upgrade-button"]';
  const tracked = new WeakSet();
  const mediaRefs = new Set();
  const saved = new Map();
  const fastRate = 16;
  let replacedMedia = new WeakSet();
  let adActive = false;
  let tickTimer = null;
  let suspended = false;
  const retryTimers = new Set();

  function isAdWidget() {
    const widget = document.querySelector('[data-testid="now-playing-widget"]');
    const label = widget?.getAttribute("aria-label") || "";
    return adLabel.test(label) || !!document.querySelector('a[href*="utm_medium=audio_ad"]');
  }

  function mediaSource(media) {
    return media.currentSrc || media.src || "";
  }

  function restore(media, state) {
    saved.delete(media);
    try {
      if (state.setMuted && media.muted) {
        media.muted = state.muted;
        trace?.("spotify", "media.muted", "restore", "true", String(state.muted));
      }
    } catch {}
    try {
      if (state.setRate && media.playbackRate === fastRate) {
        media.playbackRate = state.rate;
        trace?.("spotify", "media.playbackRate", "restore", String(fastRate), String(state.rate));
      }
    } catch {}
  }

  function clearAd() {
    if (!adActive) return;
    adActive = false;
    clearInterval(tickTimer);
    tickTimer = null;
    for (const timer of retryTimers) clearTimeout(timer);
    retryTimers.clear();
    for (const [media, state] of saved) restore(media, state);
    replacedMedia = new WeakSet();
  }

  function onSourceReplaced(media, state) {
    // The next track can arrive before Spotify updates its ad widget.
    replacedMedia.add(media);
    restore(media, state);
  }

  function watch(media) {
    if (tracked.has(media)) return media;
    tracked.add(media);
    mediaRefs.add(new WeakRef(media));
    media.addEventListener("play", tick, { passive: true });
    media.addEventListener("durationchange", tick, { passive: true });
    media.addEventListener("ended", tick, { passive: true });
    media.addEventListener("emptied", () => {
      const state = saved.get(media);
      if (state) onSourceReplaced(media, state);
    }, { passive: true });
    return media;
  }

  const nativeCreate = Document.prototype.createElement;
  Document.prototype.createElement = function (...args) {
    const element = Reflect.apply(nativeCreate, this, args);
    return element instanceof HTMLMediaElement ? watch(element) : element;
  };
  const nativeCreateNS = Document.prototype.createElementNS;
  Document.prototype.createElementNS = function (...args) {
    const element = Reflect.apply(nativeCreateNS, this, args);
    return element instanceof HTMLMediaElement ? watch(element) : element;
  };
  const nativePlay = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function (...args) {
    if (this instanceof HTMLMediaElement) watch(this);
    return Reflect.apply(nativePlay, this, args);
  };

  function adUrl(input) {
    try {
      const url = new URL(input?.url ?? input, location.href);
      return !url.username && !url.password && adEndpoint.test(url.href) ? url.href : null;
    } catch {
      return null;
    }
  }

  const jsonHeaders = { "Content-Type": "application/json" };
  const nativeFetch = window.fetch;
  window.fetch = function (input, init) {
    if (!adUrl(input)) return Reflect.apply(nativeFetch, this, arguments);
    const signal = init?.signal ?? input?.signal;
    if (signal?.aborted) return Promise.reject(signal.reason);
    return Promise.resolve(new Response("{}", { status: 200, statusText: "OK", headers: jsonHeaders }));
  };

  const xhr = XMLHttpRequest.prototype;
  const nativeOpen = xhr.open;
  const nativeSend = xhr.send;
  const nativeAbort = xhr.abort;
  const adRequests = new WeakMap();
  const responseFields = ["readyState", "status", "statusText", "responseURL", "response", "responseText",
    "getResponseHeader", "getAllResponseHeaders"];
  xhr.open = function (method, url, async = true) {
    if (adRequests.delete(this)) {
      for (const field of responseFields) delete this[field];
    }
    const endpoint = adUrl(url);
    if (endpoint) adRequests.set(this, { endpoint, async });
    try {
      return Reflect.apply(nativeOpen, this, arguments);
    } catch (error) {
      adRequests.delete(this);
      throw error;
    }
  };
  xhr.send = function () {
    const request = adRequests.get(this);
    if (!request) return Reflect.apply(nativeSend, this, arguments);
    if (request.sent || this.readyState !== 1) throw new DOMException("Request is not open", "InvalidStateError");
    request.sent = true;
    const emit = (type, progress = false) => this.dispatchEvent(progress
      ? new ProgressEvent(type, { lengthComputable: true, loaded: type === "loadstart" ? 0 : 2, total: 2 })
      : new Event(type));
    const complete = () => {
      if (adRequests.get(this) !== request) return;
      const define = (field, value) => Object.defineProperty(this, field, { configurable: true, value });
      const type = this.responseType;
      const response = type === "json" ? {} : type === "arraybuffer" ? new TextEncoder().encode("{}").buffer
        : type === "blob" ? new Blob(["{}"], { type: "application/json" }) : type === "document" ? null : "{}";
      define("status", 200);
      define("statusText", "OK");
      define("responseURL", request.endpoint);
      define("response", response);
      if (!type || type === "text") define("responseText", "{}");
      define("getResponseHeader", name => String(name).toLowerCase() === "content-type" ? "application/json" : null);
      define("getAllResponseHeaders", () => "content-type: application/json\r\n");
      request.done = true;
      define("readyState", 4);
      emit("readystatechange");
      if (adRequests.get(this) === request) emit("load", true);
      if (adRequests.get(this) === request) emit("loadend", true);
    };
    if (request.async) {
      emit("loadstart", true);
      setTimeout(complete, 0);
    } else complete();
  };
  xhr.abort = function () {
    const request = adRequests.get(this);
    if (!request) return Reflect.apply(nativeAbort, this, arguments);
    adRequests.delete(this);
    for (const field of responseFields) delete this[field];
    Reflect.apply(nativeAbort, this, arguments);
    if (request.sent && !request.done) {
      this.dispatchEvent(new Event("readystatechange"));
      this.dispatchEvent(new ProgressEvent("abort"));
      this.dispatchEvent(new ProgressEvent("loadend"));
    }
  };
  if (typeof Audio === "function") {
    window.Audio = new Proxy(Audio, {
      construct: (target, args, newTarget) => watch(Reflect.construct(target, args, newTarget)),
      apply: (target, receiver, args) => watch(Reflect.apply(target, receiver, args)),
    });
  }

  function nudgeCompletion(media, state) {
    if (state.pending || state.attempts >= 2) return;
    state.pending = true;
    const timer = setTimeout(() => {
      retryTimers.delete(timer);
      state.pending = false;
      try {
        if (saved.get(media) !== state || mediaSource(media) !== state.source ||
            !media.ended || !media.muted || !isAdWidget()) return;
        // Let Spotify consume its own completion event after a bounded retry.
        state.attempts++;
        media.currentTime = 0;
        media.play()?.catch(() => {});
      } catch {}
    }, 220);
    retryTimers.add(timer);
  }

  function suppress(media) {
    if (replacedMedia.has(media)) return;
    let state = saved.get(media);
    const source = mediaSource(media);
    if (state?.source && state.source !== source) {
      onSourceReplaced(media, state);
      return;
    }
    if (!state) {
      if (media.paused || media.ended) return;
      state = { source, muted: media.muted, rate: media.playbackRate,
        setMuted: false, setRate: false, pending: false, attempts: 0 };
      saved.set(media, state);
    }
    if (media.ended) {
      nudgeCompletion(media, state);
      return;
    }
    if (media.paused) return;
    state.source = source;
    try {
      if (!media.muted) {
        media.muted = true;
        state.setMuted = true;
        trace?.("spotify", "media.muted", "set", "false", "true");
      }
    } catch {}

    const { duration, currentTime } = media;
    if (Number.isFinite(duration) && duration > 0.25 && duration <= 120 &&
        Number.isFinite(currentTime) && currentTime < duration - 0.08) {
      try {
        media.currentTime = duration;
        trace?.("spotify", "media.currentTime", "seek", String(currentTime), String(duration));
        return;
      } catch {}
    }
    try {
      if (media.playbackRate < fastRate) {
        const before = media.playbackRate;
        media.playbackRate = fastRate;
        state.setRate = true;
        trace?.("spotify", "media.playbackRate", "set", String(before), String(fastRate));
      }
    } catch {}
  }

  function tick() {
    if (suspended) return;
    if (!isAdWidget()) {
      clearAd();
      return;
    }
    if (!adActive) {
      adActive = true;
      tickTimer = setInterval(tick, 120);
    }
    for (const media of document.querySelectorAll("audio,video")) watch(media);
    for (const ref of mediaRefs) {
      const media = ref.deref();
      if (!media) mediaRefs.delete(ref);
      else suppress(media);
    }
  }

  function refreshCosmetics() {
    for (const { style } of document.querySelectorAll(cosmeticSlots)) {
      if (style.getPropertyValue("display") !== "none" || style.getPropertyPriority("display") !== "important") {
        style.setProperty("display", "none", "important");
      }
    }
  }

  let cosmeticsInstalled = false;
  function installCosmetics() {
    const cosmeticsRoot = document.head || document.documentElement;
    if (!cosmeticsRoot) return;
    const style = document.createElement("style");
    style.id = "zeus-spotify-cosmetics";
    style.textContent = `${cosmeticSlots}{display:none!important}`;
    cosmeticsRoot.appendChild(style);
    cosmeticsInstalled = true;
  }
  installCosmetics();
  if (!cosmeticsInstalled) refreshCosmetics();

  const observer = new MutationObserver(() => {
    if (!cosmeticsInstalled) installCosmetics();
    if (!adActive) tick();
    else if (!isAdWidget()) clearAd();
  });
  function observe() {
    observer.observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ["aria-label", "href", "data-testid"] });
    tick();
  }
  observe();
  window.addEventListener?.("pagehide", () => {
    suspended = true;
    observer.disconnect();
    clearAd();
  });
  window.addEventListener?.("pageshow", () => {
    if (!suspended) return;
    suspended = false;
    observe();
  });
})();
