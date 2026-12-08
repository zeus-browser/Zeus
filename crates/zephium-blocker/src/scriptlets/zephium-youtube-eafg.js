function zephiumYoutubeEafg() {
    if (location.origin !== 'https://www.youtube.com' || window !== window.top) {
        return;
    }

    const isPremium = () => {
        try {
            return globalThis.ytInitialData?.topbar?.desktopTopbarRenderer?.logo?.topbarLogoRenderer?.iconImage?.iconType === 'YOUTUBE_PREMIUM_LOGO';
        } catch {
            return false;
        }
    };
    const isObject = value => value && typeof value === 'object' && !Array.isArray(value);
    const wrapped = Symbol.for('zephium.youtube.eafg');
    const origStringify = JSON.stringify;
    const origFetch = window.fetch;

    if (!origStringify[wrapped]) {
        const stringify = function (value, ...args) {
            if (isObject(value) && isObject(value.playerRequest) &&
                !value.playerRequest.params && !isPremium()) {
                value = { ...value, playerRequest: { ...value.playerRequest, params: 'eAFgAQ' } };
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
                    method?.toUpperCase() === 'POST' && !isPremium() && typeof init?.body === 'string') {
                    const parsed = JSON.parse(init.body);
                    if (isObject(parsed) && isObject(parsed.playerRequest) && !parsed.playerRequest.params) {
                        parsed.playerRequest.params = 'eAFgAQ';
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
}
