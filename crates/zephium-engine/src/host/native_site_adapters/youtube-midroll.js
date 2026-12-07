// Zeus browser-owned YouTube midroll fallback, not a replacement for Zephium's
// uBO native network/JSON filters. Only activate a real, enabled ad Skip
// control after content playback was independently observed. Never mute,
// change playback rate, seek, reload or change the current video identity.
(() => {
  "use strict";
  if (window.top !== window || location.protocol !== "https:" || location.hostname !== "www.youtube.com") return;
  if (globalThis.__zeusMidrollFallbackV1) return;
  Object.defineProperty(globalThis, "__zeusMidrollFallbackV1", { value: true, configurable: false });

  const SKIP = "button.ytp-ad-skip-button-modern, button.ytp-ad-skip-button, button.ytp-skip-ad-button, .ytp-ad-skip-button-container button, .ytp-skip-ad-button";
  let current = null;
  let media = null;
  let contentStarted = false;
  let route = location.pathname + location.search;
  let playerObserver = null;
  let adObserver = null;
  let parentObserver = null;
  let scheduled = false;
  let attempted = new WeakMap();
  let adWasActive = false;

  function playbackRoute() {
    // This fallback is only for real video playback routes. On home, results,
    // channels and feeds there may never be a movie_player; a document-wide
    // MutationObserver would otherwise run for the entire browsing session.
    const path = location.pathname;
    return path === "/watch" || /^\/(?:live|shorts|clip|embed)\/[^/]+/.test(path);
  }

  function adActive(player) {
    return player.classList?.contains("ad-showing") === true || player.classList?.contains("ad-interrupting") === true;
  }
  function playerVideo(player) {
    return player.querySelector?.("video.html5-main-video") ?? null;
  }
  function observeContent() {
    if (!current || !media || adActive(current)) return;
    const time = Number(media.currentTime);
    if (Number.isFinite(time) && time >= 10 && media.readyState >= 2 && !media.paused) {
      contentStarted = true;
      media?.removeEventListener?.("timeupdate", observeContent);
    }
  }
  function eligible(button) {
    if (!button || button.disabled || button.getAttribute?.("aria-disabled") === "true") return false;
    if (button.isConnected === false || typeof button.click !== "function") return false;
    const style = globalThis.getComputedStyle?.(button);
    if (style?.visibility === "hidden" || style?.display === "none") return false;
    return button.getClientRects?.().length > 0;
  }
  function trySkip() {
    scheduled = false;
    if (!current || !contentStarted || !adActive(current)) return;
    const button = current.querySelector?.(SKIP);
    if (!eligible(button)) return;
    const previous = attempted.get(button) ?? 0;
    if (previous >= 2) return;
    attempted.set(button, previous + 1);
    try { button.click(); } catch { /* Fail open; never touch the content media */ }
  }
  function schedule() {
    const active = current ? adActive(current) : false;
    // A player can reuse the same Skip button for later midroll breaks.
    // Exhaust retries within one continuous ad break, never for the entire
    // content video. A brief DOM mutation *within* the ad cannot rearm it.
    if (adWasActive && !active) {
      attempted = new WeakMap();
      adObserver?.disconnect();
    }
    if (active && !adWasActive) {
      adObserver ??= new MutationObserver(onPlayerChange);
      adObserver.observe(current, {
        subtree: true,
        childList: true,
        attributes: true,
        attributeFilter: ["class", "disabled", "aria-disabled", "style"],
      });
    }
    adWasActive = active;
    if (!active || scheduled) return;
    scheduled = true;
    if (typeof requestAnimationFrame === "function") requestAnimationFrame(trySkip);
    else queueMicrotask(trySkip);
  }
  function detach() {
    playerObserver?.disconnect();
    playerObserver = null;
    adObserver?.disconnect();
    adObserver = null;
    parentObserver?.disconnect();
    parentObserver = null;
    if (media) media.removeEventListener?.("timeupdate", observeContent);
    media = null;
    current = null;
    contentStarted = false;
    attempted = new WeakMap();
    adWasActive = false;
  }
  function attach() {
    const now = location.pathname + location.search;
    if (now !== route) {
      route = now;
      detach();
    }
    if (!playbackRoute()) {
      detach();
      return;
    }
    const player = document.getElementById?.("movie_player");
    if (!player) return;
    // The player may appear just before DOMContentLoaded or an SPA event,
    // outside our document-wide observer callback. Retire that observer on
    // *every* successful attach path; keeping it across a long YouTube visit
    // would rescan mutations throughout the unrelated page chrome.
    if (parentObserver) {
      parentObserver.disconnect();
      parentObserver = null;
    }
    const video = playerVideo(player);
    if (player === current && video === media) { schedule(); return; }
    detach();
    current = player;
    media = video;
    media?.addEventListener?.("timeupdate", observeContent, { passive: true });
    playerObserver = new MutationObserver(onPlayerChange);
    playerObserver.observe(player, { attributes: true, attributeFilter: ["class"], subtree: false });
    schedule();
  }
  function onPlayerChange() {
    if (!current) return;
    if (playerVideo(current) !== media || location.pathname + location.search !== route) onRoute();
    else schedule();
  }
  document.addEventListener("loadstart", (event) => {
    if (current && event.target === playerVideo(current)) onPlayerChange();
  }, true);
  function onRoute() { attach(); watchForPlayer(); }
  document.addEventListener("yt-navigate-start", () => {
    detach();
    route = location.pathname + location.search;
    // The old route may still be /watch here. Do not arm a document-wide
    // observer before yt-navigate-finish tells us the destination route.
  });
  document.addEventListener("yt-navigate-finish", onRoute);
  document.addEventListener("DOMContentLoaded", () => {
    attach();
    if (!current && document.documentElement && !parentObserver) watchForPlayer();
  }, { once: true });
  if (document.readyState !== "loading") attach();
  // Look for the first player without a permanent document-wide observer.
  function watchForPlayer() {
    if (!playbackRoute() || current || !document.documentElement || parentObserver) return;
    parentObserver = new MutationObserver(() => {
      if (current) { parentObserver?.disconnect(); parentObserver = null; return; }
      attach();
      if (current) { parentObserver?.disconnect(); parentObserver = null; }
    });
    parentObserver.observe(document.documentElement, { subtree: true, childList: true });
  }
  watchForPlayer();
})();
