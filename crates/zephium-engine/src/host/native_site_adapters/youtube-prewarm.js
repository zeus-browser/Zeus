(() => {
    const origin = "https://www.youtube.com";
    if (window !== window.top || location.origin !== origin) return;

    const installed = Symbol.for("zeus.youtube-prewarm");
    if (window[installed]) return;
    Object.defineProperty(window, installed, { value: true });

    const watchLink = 'a[href*="/watch?"]';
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
    const sendIntent = (id) => {
        if (!id || id === currentVideoId()) return;
        const now = performance.now();
        for (const [key, time] of sent) {
            if (now - time >= 5000) sent.delete(key);
        }
        if (sent.has(id)) return;
        window.chrome?.webview?.postMessage(JSON.stringify({
            type: "zeus_yt_prewarm_intent",
            video_id: id,
        }));
        sent.set(id, now);
    };

    let hovered = null;
    let hoverTimer;
    const listenerOptions = { capture: true, passive: true };
    document.addEventListener("pointerover", (event) => {
        const link = event.target instanceof Element ? event.target.closest(watchLink) : null;
        if (link === hovered) return;
        clearTimeout(hoverTimer);
        hovered = link;
        const id = linkVideoId(link);
        if (!id || id === currentVideoId()) return;
        hoverTimer = setTimeout(() => {
            if (link.isConnected && linkVideoId(link) === id) sendIntent(id);
        }, 250);
    }, listenerOptions);
    document.addEventListener("pointerout", (event) => {
        if (!hovered || !(event.target instanceof Node) || !hovered.contains(event.target)) return;
        if (event.relatedTarget instanceof Node && hovered.contains(event.relatedTarget)) return;
        clearTimeout(hoverTimer);
        hovered = null;
    }, listenerOptions);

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
        sendIntent(next);
        nextReported = true;
    }, listenerOptions);
})();
