import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

const source = readFileSync(new URL('./chatgpt-perf.js', import.meta.url), 'utf8');
const recent = 'data-zeus-recent';
const inactive = 'data-zeus-inactive-route';

function element(tag, attributes = {}) {
  const children = [];
  return {
    children,
    appendChild(child) {
      children.push(child);
      child.parentElement = this;
      return child;
    },
    getAttribute: name => attributes[name] ?? null,
    setAttribute: (name, value) => { attributes[name] = value; },
    removeAttribute: name => { delete attributes[name]; },
    matches(selectors) {
      return selectors.split(', ').some(selector => {
        if (selector.startsWith('#')) return this.id === selector.slice(1);
        if (!selector.startsWith('[')) return selector === tag;
        const [name, value] = selector.slice(1, -1).split('=');
        return value === undefined ? name in attributes : attributes[name] === JSON.parse(value);
      });
    },
    closest(selectors) {
      return this.matches(selectors) ? this : this.parentElement?.closest(selectors);
    },
    contains(node) {
      return this === node || children.some(child => child.contains(node));
    },
    querySelectorAll(selectors) {
      return children.flatMap(child => [
        ...(child.matches(selectors) ? [child] : []),
        ...child.querySelectorAll(selectors),
      ]);
    },
    querySelector(selectors) {
      return this.querySelectorAll(selectors)[0] ?? null;
    },
  };
}

function fixture(url = 'https://chatgpt.com/c/123', iframe = false) {
  const root = element('html');
  const head = root.appendChild(element('head'));
  const main = root.appendChild(element('main'));
  const location = new URL(url);
  const timers = new Map();
  const history = {
    pushState(_state, _unused, path) {
      assert.equal(this, history);
      location.pathname = path;
      return 42;
    },
    replaceState() {},
  };
  const window = { addEventListener() {} };
  window.top = iframe ? {} : window;
  let observer;
  const context = {
    window, location, history,
    document: Object.assign(root, {
      head, documentElement: root, readyState: 'complete', createElement: element,
      getElementById: id => root.querySelector(`#${id}`),
    }),
    MutationObserver: class {
      constructor(callback) { observer = callback; }
      observe() {}
    },
    setTimeout(callback, delay) {
      assert.equal(delay, 260);
      const id = Symbol();
      timers.set(id, callback);
      return id;
    },
    clearTimeout: id => timers.delete(id),
  };
  return {
    root, head, main, history, timers,
    run: () => runInNewContext(source, context),
    notify: mutations => observer(mutations),
    hasObserver: () => Boolean(observer),
    flush() {
      for (const [id, callback] of timers) {
        timers.delete(id);
        callback();
      }
    },
  };
}

test('requires top-level HTTPS on the exact ChatGPT host', () => {
  for (const [url, iframe] of [
    ['https://example.com/c/123', false],
    ['http://chatgpt.com/c/123', false],
    ['https://chatgpt.com/c/123', true],
  ]) {
    const page = fixture(url, iframe);
    const pushState = page.history.pushState;
    page.run();
    assert.equal(page.head.children.length, 0);
    assert.equal(page.hasObserver(), false);
    assert.equal(page.history.pushState, pushState);
  }
});

test('injects one style and installs the history wrapper once', () => {
  const page = fixture();
  page.run();
  const pushState = page.history.pushState;
  page.run();
  assert.equal(page.head.children.length, 1);
  assert.equal(page.head.children[0].id, 'zeus-chatgpt-perf-style');
  assert.equal(page.history.pushState, pushState);
});

test('marks only the last six of twelve turns', () => {
  const page = fixture();
  const turns = Array.from({ length: 12 }, () =>
    page.main.appendChild(element('article', { [recent]: '1' })));
  page.run();
  assert.deepEqual(turns.map(turn => turn.getAttribute(recent)), [
    ...Array(6).fill(null), ...Array(6).fill('1'),
  ]);
});

test('marks hidden retained routes and clears the marker when reactivated', () => {
  const page = fixture();
  const retained = page.root.appendChild(element('div', { hidden: '' }));
  retained.appendChild(element('article'));
  page.run();
  assert.equal(retained.getAttribute(inactive), '1');
  assert.equal(page.main.getAttribute(inactive), null);

  retained.removeAttribute('hidden');
  page.notify([{ type: 'attributes', target: retained }]);
  page.flush();
  assert.equal(retained.getAttribute(inactive), null);
});

test('ignores composer mutations and preserves forced marking across debounce', () => {
  const page = fixture();
  const composer = page.main.appendChild(element('div'));
  composer.id = 'prompt-textarea';
  const paragraph = composer.appendChild(element('p'));
  const article = page.main.appendChild(element('article'));
  page.run();

  const change = target => ({ type: 'childList', target, addedNodes: [{}], removedNodes: [] });
  page.notify([change(paragraph)]);
  assert.equal(page.timers.size, 0);

  article.removeAttribute(recent);
  assert.equal(page.history.pushState({}, '', '/c/456'), 42);
  page.notify([change(page.main)]);
  assert.equal(page.timers.size, 1);
  page.flush();
  assert.equal(article.getAttribute(recent), '1');
});

test('avoids DOM detachment and forbidden layout APIs', () => {
  for (const forbidden of [
    /\.remove\s*\(/, /removeChild/, /getBoundingClientRect/, /getComputedStyle/,
    /offsetHeight/, /offsetWidth/, /clientHeight/, /scrollToSelection/,
  ]) {
    assert.doesNotMatch(source, forbidden);
  }
});
