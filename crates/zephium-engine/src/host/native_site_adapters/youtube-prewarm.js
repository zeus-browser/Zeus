(function install() {
    const origin = "https://www.youtube.com";
    if (window !== window.top || location.origin !== origin) return;
    // WebView2 can run this adapter before the prewarm document-start shim.
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", install, { once: true });
        return;
    }

    if (typeof window.__zeusPrewarmPromote !== "undefined") {
        window.addEventListener("zeus-youtube-prewarm-promoted", install, { once: true });
        return;
    }

    const installed = Symbol.for("zeus.youtube-prewarm");
    if (window[installed]) return;
    Object.defineProperty(window, installed, { value: true });

    const watchLink = (target) =>
        target instanceof Element ? target.closest('a[href*="/watch?"]') : null;
    const currentVideoId = () => new URLSearchParams(location.search).get("v");
    const linkVideoId = (link) => {
        if (!link) return null;
        const url = new URL(link.href, location.href);
        const ids = url.searchParams.getAll("v");
        const id = ids[0];
        return url.origin === origin && url.pathname === "/watch"
            && ids.length === 1 && id.length === 11 && /^[A-Za-z0-9_-]{11}$/.test(id)
            ? id : null;
    };

    const sent = new Map();
    let lastSent = -Infinity;
    const sendIntent = (id) => {
        if (!id || id === currentVideoId()) return false;
        const now = performance.now();
        if (now - lastSent < 1500) return false;
        for (const [key, time] of sent) {
            if (now - time >= 5000) sent.delete(key);
        }
        if (sent.has(id)) return true;
        window.chrome?.webview?.postMessage(JSON.stringify({
            type: "zeus_yt_prewarm_intent",
            video_id: id,
        }));
        sent.set(id, now);
        lastSent = now;
        return true;
    };

    let hovered = null;
    let hoverTimer;
    const listenerOptions = { capture: true, passive: true };
    const cancelHover = () => clearTimeout(hoverTimer);
    document.addEventListener("pointerover", (event) => {
        const link = watchLink(event.target);
        if (link === hovered) return;
        cancelHover();
        hovered = link;
        if (!link) return;
        hoverTimer = setTimeout(() => {
            if (link.isConnected) sendIntent(linkVideoId(link));
        }, 500);
    }, listenerOptions);
    document.addEventListener("pointerout", (event) => {
        if (!hovered || !(event.target instanceof Node) || !hovered.contains(event.target)) return;
        if (event.relatedTarget instanceof Node && hovered.contains(event.relatedTarget)) return;
        cancelHover();
        hovered = null;
    }, listenerOptions);
    document.addEventListener("pointerdown", cancelHover, listenerOptions);
    document.addEventListener("click", cancelHover, listenerOptions);
    document.addEventListener("click", (event) => {
        if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey
            || event.altKey || event.defaultPrevented) return;
        const link = watchLink(event.target);
        const readyId = window.__zeusPrewarmReadyId;
        if (typeof readyId !== "string" || !readyId || linkVideoId(link) !== readyId) return;
        const href = link.href;
        if (!href.startsWith(origin + "/watch?")) return;
        const params = new URL(href).searchParams;
        if (params.getAll("list").some(Boolean) || params.getAll("index").some(Boolean)) return;
        const webview = window.chrome?.webview;
        if (typeof webview?.postMessage !== "function") return;
        const message = JSON.stringify({ type: "zeus_yt_prewarm_adopt", url: href });
        if (new TextEncoder().encode(message).length > 256) return;
        event.preventDefault();
        event.stopImmediatePropagation();
        window.__zeusPrewarmReadyId = null;
        webview.postMessage(message);
    }, { capture: true });
    document.addEventListener("keydown", (event) => {
        if (event.key === "Enter") cancelHover();
    }, listenerOptions);
    window.addEventListener("blur", cancelHover);

    let activeId;
    let activeVideo;
    let nextReported = false;
    let lastCheck = -Infinity;
    document.addEventListener("timeupdate", (event) => {
        if (location.pathname !== "/watch" || !(event.target instanceof HTMLVideoElement)) return;
        const now = performance.now();
        if (now - lastCheck < 1000) return;
        const video = document.querySelector("#movie_player video.html5-main-video, video.html5-main-video")
            ?? document.querySelector("video");
        if (event.target !== video) return;
        lastCheck = now;
        const id = currentVideoId();
        if (id !== activeId || video !== activeVideo) {
            activeId = id;
            activeVideo = video;
            nextReported = false;
        }
        if (nextReported || video.paused || !Number.isFinite(video.duration)
            || video.duration <= 15 || video.duration - video.currentTime > 7) return;
        const next = linkVideoId(document.querySelector('a.ytp-next-button[href*="/watch?"]'))
            ?? linkVideoId(document.querySelector(
                'ytd-playlist-panel-video-renderer[selected] + ytd-playlist-panel-video-renderer a[href*="/watch?"]'
            ));
        if (!next || next === id) return;
        nextReported = sendIntent(next);
    }, listenerOptions);
})();
