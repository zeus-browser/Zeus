function zephiumYoutubeEafg() {
    if (location.origin !== 'https://www.youtube.com' || window !== window.top) {
        return;
    }

    const withEafgParams = existing => {
        if (!existing || typeof existing !== 'string') return 'eAFgAQ';
        if (existing === 'eAFgAQ') return existing;

        const base64 = existing.replace(/-/g, '+').replace(/_/g, '/');
        let decoded;
        try {
            decoded = atob(base64.padEnd(Math.ceil(base64.length / 4) * 4, '='));
        } catch {
            return 'eAFgAQ';
        }

        const bytes = Uint8Array.from(decoded, char => char.charCodeAt(0));
        const flags = [0x78, 0x01, 0x60, 0x01];
        const offset = bytes.length - flags.length;
        if (offset >= 0 && flags.every((byte, index) => bytes[offset + index] === byte)) {
            return existing;
        }
        return btoa(decoded + String.fromCharCode(...flags))
            .replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
    };
    const bypassedVideos = new Set();
    const bypassKey = videoId => '__zeus_eafg_bypass_' + videoId;
    const isBypassed = videoId => {
        if (bypassedVideos.has(videoId)) return true;
        try {
            return sessionStorage.getItem(bypassKey(videoId)) === '1';
        } catch {
            return false;
        }
    };
    const shouldInject = value => {
        const vid = value.playerRequest?.videoId || new URLSearchParams(location.search).get('v');
        return !vid || !isBypassed(vid);
    };
    const isObject = value => value && typeof value === 'object' && !Array.isArray(value);
    const wrapped = Symbol.for('zephium.youtube.eafg');
    const origStringify = JSON.stringify;
    const origFetch = window.fetch;

    if (!origStringify[wrapped]) {
        const stringify = function (value, ...args) {
            if (isObject(value) && isObject(value.playerRequest) && shouldInject(value)) {
                const params = withEafgParams(value.playerRequest.params);
                value = { ...value, playerRequest: { ...value.playerRequest, params } };
            }
            return Reflect.apply(origStringify, this, [value, ...args]);
        };
        Object.defineProperty(stringify, wrapped, { value: true });
        JSON.stringify = stringify;
    }

    if (!origFetch[wrapped]) {
        const fetch = function (...args) {
            const [input, init] = args;
            try {
                const url = typeof input === 'string' ? input : input?.url ?? input?.href;
                const method = init?.method ?? input?.method;
                if (url?.includes('/youtubei/v1/get_watch') && !url.includes('/youtubei/v1/player') &&
                    method?.toUpperCase() === 'POST' && typeof init?.body === 'string') {
                    const parsed = JSON.parse(init.body);
                    if (isObject(parsed) && isObject(parsed.playerRequest) && shouldInject(parsed)) {
                        parsed.playerRequest.params = withEafgParams(parsed.playerRequest.params);
                        args[1] = { ...init, body: origStringify(parsed) };
                    }
                }
            } catch {
                // Let fetch handle the original arguments.
            }
            return Reflect.apply(origFetch, this, args);
        };
        Object.defineProperty(fetch, wrapped, { value: true });
        window.fetch = fetch;
    }

    if (window[wrapped]) return;
    Object.defineProperty(window, wrapped, { value: true });

    let checkTimer;
    const stopWatching = () => clearTimeout(checkTimer);
    const watchPlayback = () => {
        stopWatching();
        const url = new URL(location.href);
        const vid = url.searchParams.get('v');
        if (url.pathname !== '/watch' || url.searchParams.get('pp') !== 'eAFgAQ' ||
            !vid || isBypassed(vid)) return;

        const deadline = performance.now() + 6000;
        let unstartedSince;
        const check = () => {
            const now = performance.now();
            if (now > deadline || location.href !== url.href || isBypassed(vid)) return;

            const error = document.querySelector('.ytp-error');
            const status = globalThis.ytInitialPlayerResponse?.playabilityStatus?.status;
            const player = document.getElementById('movie_player');
            const unstarted = player?.getPlayerState?.() === -1 &&
                document.querySelector('video')?.readyState === 0;
            unstartedSince = unstarted ? (unstartedSince ?? now) : undefined;
            if ((error && (error.offsetWidth > 0 || error.offsetHeight > 0)) ||
                (typeof status === 'string' && status !== 'OK') ||
                (unstartedSince !== undefined && now - unstartedSince > 3000)) {
                bypassedVideos.add(vid);
                try {
                    sessionStorage.setItem(bypassKey(vid), '1');
                } catch {
                    // The clean URL still prevents the immediate reload from repeating.
                }
                const cleanUrl = new URL(url);
                cleanUrl.searchParams.delete('pp');
                cleanUrl.searchParams.set('zeus_no_pp', '1');
                location.replace(cleanUrl.href);
                return;
            }
            checkTimer = setTimeout(check, 100);
        };
        check();
    };
    window.addEventListener('yt-navigate-start', stopWatching);
    window.addEventListener('yt-navigate-finish', watchPlayback);
    if (document.readyState === 'complete') watchPlayback();
    else window.addEventListener('load', watchPlayback, { once: true });
}
