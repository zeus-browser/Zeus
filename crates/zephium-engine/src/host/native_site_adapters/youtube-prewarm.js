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
    const videoIdPattern = /^[A-Za-z0-9_-]{11}$/;
    const linkTarget = (link) => {
        if (!link || !link.href.startsWith(origin + "/watch?")) return null;
        const params = new URL(link.href).searchParams;
        const ids = params.getAll("v");
        const lists = params.getAll("list").filter(Boolean);
        const radio = params.getAll("start_radio").filter(Boolean);
        const related = params.getAll("rv").filter(Boolean);
        if (ids.length !== 1 || !videoIdPattern.test(ids[0])
            || params.getAll("index").some(Boolean)
            || lists.length > 1 || lists.some((list) => !/^RD[A-Za-z0-9_-]{2,62}$/.test(list))
            || radio.some((value) => value !== "1")
            || related.length > 1 || related.some((id) => !videoIdPattern.test(id))) return null;

        const [videoId] = ids;
        const [list] = lists;
        const [rv] = related;
        const url = new URL(origin + "/watch");
        url.searchParams.set("v", videoId);
        if (list) url.searchParams.set("list", list);
        if (radio.length) url.searchParams.set("start_radio", "1");
        if (rv) url.searchParams.set("rv", rv);
        return {
            key: list ? videoId + "|" + list : videoId,
            url: list || radio.length || rv ? url.href : null,
            videoId,
        };
    };

    const sent = new Map();
    let lastSent = -Infinity;
    const sendIntent = (target) => {
        if (!target || target.videoId === currentVideoId()) return false;
        const now = performance.now();
        if (now - lastSent < 1500) return false;
        for (const [key, time] of sent) {
            if (now - time >= 5000) sent.delete(key);
        }
        if (sent.has(target.key)) return true;
        const message = JSON.stringify({
            type: "zeus_yt_prewarm_intent",
            ...(target.url ? { url: target.url } : { video_id: target.videoId }),
        });
        if (new TextEncoder().encode(message).length > 256) return false;
        window.chrome?.webview?.postMessage(message);
        sent.set(target.key, now);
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
            if (link.isConnected) sendIntent(linkTarget(link));
        }, 300);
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
        const target = linkTarget(link);
        if (!target || target.key !== window.__zeusPrewarmReadyId) return;
        const webview = window.chrome?.webview;
        if (typeof webview?.postMessage !== "function") return;
        const time = new URL(link.href).searchParams.get("t");
        const canonicalUrl = target.url ?? location.origin + "/watch?v=" + target.videoId;
        const url = time ? canonicalUrl + "&t=" + encodeURIComponent(time) : canonicalUrl;
        const message = JSON.stringify({ type: "zeus_yt_prewarm_adopt", url });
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
        const next = linkTarget(document.querySelector('a.ytp-next-button[href*="/watch?"]'))
            ?? linkTarget(document.querySelector(
                'ytd-playlist-panel-video-renderer[selected] + ytd-playlist-panel-video-renderer a[href*="/watch?"]'
            ));
        if (!next || next.videoId === id) return;
        nextReported = sendIntent(next);
    }, listenerOptions);

    // WebView2 tabs start hidden until the presentation barrier reveals them,
    // and prewarmed/SPA watch transitions can also trigger YouTube's muted
    // autoplay fallback even when the user did not save muted:true.
    // Reconcile via movie_player.unMute() over a short startup window while
    // respecting explicit user mute actions and yt-player-volume.
    const userWantedMuted = () => {
        try {
            const raw = localStorage.getItem("yt-player-volume");
            if (!raw) return false;
            const outer = JSON.parse(raw);
            const inner = typeof outer?.data === "string"
                ? JSON.parse(outer.data)
                : outer?.data;
            if (inner && inner.muted === true) return true;
        } catch {}
        return false;
    };
    let unmuteCancel = null;
    const armStartupUnmute = () => {
        if (unmuteCancel) {
            unmuteCancel();
            unmuteCancel = null;
        }
        if (location.pathname !== "/watch") return;
        let settled = false;
        const retryTimers = [];
        let stopTimer = null;
        const cleanup = () => {
            if (settled) return;
            settled = true;
            while (retryTimers.length) clearTimeout(retryTimers.pop());
            if (stopTimer !== null) clearTimeout(stopTimer);
            document.removeEventListener("visibilitychange", onVisible);
            document.removeEventListener("playing", tryUnmute, true);
            document.removeEventListener("volumechange", tryUnmute, true);
            document.removeEventListener("pointerdown", onUserMutePointer, true);
            document.removeEventListener("keydown", onUserMuteKey, true);
            if (unmuteCancel === cleanup) unmuteCancel = null;
        };
        const onUserMutePointer = (event) => {
            if (event.target instanceof Element && event.target.closest(".ytp-mute-button")) {
                cleanup();
            }
        };
        const onUserMuteKey = (event) => {
            if (event.key !== "m" && event.key !== "M") return;
            const target = event.target;
            if (target instanceof Element && target.closest("input, textarea, [contenteditable='true']")) return;
            cleanup();
        };
        const tryUnmute = () => {
            if (settled || document.visibilityState !== "visible") return;
            if (userWantedMuted()) {
                cleanup();
                return;
            }
            try {
                const player = document.getElementById("movie_player");
                if (!player || player.getPlayerState?.() !== 1) return;
                if (player.classList?.contains("ad-showing") || player.classList?.contains("ad-interrupting")) return;
                if (stopTimer === null) {
                    stopTimer = setTimeout(cleanup, 1500);
                }
                if (player.isMuted?.()) {
                    player.unMute?.();
                }
            } catch {}
        };
        const onVisible = () => {
            if (settled || document.visibilityState !== "visible") return;
            document.removeEventListener("visibilitychange", onVisible);
            tryUnmute();
            retryTimers.push(setTimeout(tryUnmute, 250));
            retryTimers.push(setTimeout(tryUnmute, 800));
        };
        unmuteCancel = cleanup;
        document.addEventListener("playing", tryUnmute, true);
        document.addEventListener("volumechange", tryUnmute, true);
        document.addEventListener("pointerdown", onUserMutePointer, true);
        document.addEventListener("keydown", onUserMuteKey, true);
        if (document.visibilityState === "visible") {
            onVisible();
        } else {
            document.addEventListener("visibilitychange", onVisible);
        }
    };
    armStartupUnmute();
    document.addEventListener("yt-navigate-finish", armStartupUnmute);
})();
