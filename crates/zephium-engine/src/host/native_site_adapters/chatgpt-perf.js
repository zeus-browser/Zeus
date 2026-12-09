(() => {
  if (window.top !== window || location.protocol !== 'https:' || location.hostname !== 'chatgpt.com') return;
  const GUARD = Symbol.for('zeus.chatgpt-perf.v1');
  if (globalThis[GUARD]) return;
  globalThis[GUARD] = true;

  const K = 6;
  const STYLE_ID = 'zeus-chatgpt-perf-style';
  const COMPOSER = '#prompt-textarea';
  const HIDDEN = '[hidden], [aria-hidden="true"]';
  const RECENT = 'data-zeus-recent';
  const INACTIVE = 'data-zeus-inactive-route';
  let lastCount = -1;
  let lastArticle;
  let timer;
  let forcePending = false;

  function ensureStyle() {
    const parent = document.head || document.documentElement;
    if (!parent || document.getElementById(STYLE_ID)) return;
    const style = document.createElement('style');
    style.id = STYLE_ID;
    // ARIA alone can hide content from assistive technology while leaving it visible.
    style.textContent = `
main article:not([data-zeus-recent="1"]):not(:focus-within) {
  content-visibility: auto;
  contain-intrinsic-size: auto 320px;
  contain: style;
}
[hidden]:not([hidden="until-found"])[data-zeus-inactive-route="1"] {
  content-visibility: hidden !important;
  contain: style layout !important;
}
`;
    parent.appendChild(style);
  }

  function markTurns(force) {
    const main = document.querySelector('main');
    if (!main) return;
    const activeMain = main.closest(HIDDEN)
      ? Array.from(document.querySelectorAll('main')).find(node => !node.closest(HIDDEN))
      : main;
    const activeComposer = Array.from(document.querySelectorAll(COMPOSER))
      .find(node => !node.closest(HIDDEN));
    const articles = activeMain ? Array.from(activeMain.querySelectorAll('article')) : [];
    const tail = articles[articles.length - 1];
    if (force || articles.length !== lastCount || tail !== lastArticle) {
      for (const [index, article] of articles.entries()) {
        if (index >= articles.length - K) article.setAttribute(RECENT, '1');
        else article.removeAttribute(RECENT);
      }
      lastCount = articles.length;
      lastArticle = tail;
    }

    for (const node of document.querySelectorAll(`[hidden], [${INACTIVE}]`)) {
      if (node.matches('[hidden]') &&
          node.getAttribute('hidden') !== 'until-found' &&
          !(activeMain && node.contains(activeMain)) &&
          !(activeComposer && node.contains(activeComposer)) &&
          node.querySelector(`article, ${COMPOSER}`)) {
        node.setAttribute(INACTIVE, '1');
      } else {
        node.removeAttribute(INACTIVE);
      }
    }
  }

  function scheduleMark(force = false) {
    forcePending ||= force;
    clearTimeout(timer);
    timer = setTimeout(() => {
      const forced = forcePending;
      forcePending = false;
      markTurns(forced);
    }, 260);
  }

  function start() {
    ensureStyle();
    markTurns();
    new MutationObserver(mutations => {
      for (const mutation of mutations) {
        const target = mutation.target;
        if ((target.closest ? target : target.parentElement)
          ?.closest?.('#prompt-textarea, [contenteditable="true"]')) continue;
        if (mutation.type === 'attributes' ||
            mutation.addedNodes.length > 0 || mutation.removedNodes.length > 0) {
          scheduleMark();
          break;
        }
      }
    }).observe(document.documentElement, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ['hidden', 'aria-hidden'],
    });
  }

  window.addEventListener('popstate', () => scheduleMark(true));
  for (const name of ['pushState', 'replaceState']) {
    const original = history[name];
    history[name] = function (...args) {
      const before = location.href;
      const result = Reflect.apply(original, this, args);
      if (location.href !== before) scheduleMark(true);
      return result;
    };
  }

  ensureStyle();
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', start, { once: true });
  } else {
    start();
  }
})();
