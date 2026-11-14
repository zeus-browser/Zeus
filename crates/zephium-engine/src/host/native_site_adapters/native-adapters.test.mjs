import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import { test } from 'node:test';

const prime = readFileSync(new URL('./prime.js', import.meta.url), 'utf8');
const zeta = readFileSync(new URL('./zeta.js', import.meta.url), 'utf8');

function documentContext(hostname, pathname = '/') {
  const intervals = [];
  const context = vm.createContext({
    location: { protocol: 'https:', hostname, pathname },
    document: { querySelector: () => null, querySelectorAll: () => [] },
    setInterval: fn => { intervals.push(fn); return intervals.length; },
    clearInterval: () => {},
    CustomEvent: class { constructor(type, options) { this.type = type; this.detail = options.detail; } },
  });
  context.window = context;
  context.top = context;
  context.addEventListener = () => {};
  context.dispatchEvent = () => {};
  return { context, intervals };
}

test('Prime sanitizer applies on reviewed hosts, including exact Amazon video route', () => {
  const { context } = documentContext('www.amazon.co.jp', '/gp/video/detail');
  vm.runInContext(prime, context, { timeout: 500 });
  const parse = value => vm.runInContext(`JSON.parse(${JSON.stringify(JSON.stringify(value))})`, context);
  assert.equal(parse({ ads: [1], keep: 2 }).ads, undefined);
  assert.equal(parse({ ads: [1], keep: 2 }).keep, 2);

  // An SPA route switch leaves the installed hook in place but inert.
  context.location.pathname = '/gp/buy';
  assert.deepEqual(Array.from(parse({ ads: [1] }).ads), [1]);
  context.location.pathname = '/gp/video';
  context.location.hostname = 'www.amazon.co.jp.attacker.test';
  assert.deepEqual(Array.from(parse({ ads: [1] }).ads), [1]);
  context.location.hostname = 'www.amazon.co.jp';
  context.location.protocol = 'http:';
  assert.deepEqual(Array.from(parse({ ads: [1] }).ads), [1]);
  context.location.protocol = 'https:';
  context.top = {};
  assert.deepEqual(Array.from(parse({ ads: [1] }).ads), [1]);
});

test('Prime direct host remains in scope, explicit Skip Ad fallback respects SPA route', () => {
  const { context, intervals } = documentContext('www.primevideo.com', '/');
  let clicked = 0;
  const skipButton = { getClientRects: () => [{}], click: () => { clicked++; } };
  context.document.querySelector = () => skipButton;
  vm.runInContext(prime, context, { timeout: 500 });
  assert.equal(intervals.length, 1);
  intervals[0]();
  assert.equal(clicked, 1);
  context.location.hostname = 'example.com';
  intervals[0]();
  assert.equal(clicked, 1);
});

test('Zeta starts observer immediately without extension runtime and suppresses an explicit pass ad gate', () => {
  let observeCount = 0;
  const css = new Map();
  const gate = {
    className: 'fixed',
    textContent: 'Zeta Pass 広告を視聴 あと 12 秒',
    parentElement: null,
    getBoundingClientRect: () => ({ width: 800, height: 600 }),
    dataset: {},
    style: { setProperty: (name, value) => css.set(name, value) },
  };
  const { context } = documentContext('zeta-ai.io');
  context.document.documentElement = {};
  context.document.body = {};
  context.document.querySelectorAll = selector =>
    selector.includes("div[role='dialog']") ? [gate] : [];
  context.innerWidth = 1000;
  context.innerHeight = 900;
  context.MutationObserver = class {
    constructor(callback) { this.callback = callback; }
    observe(root, options) {
      assert.equal(root, context.document.documentElement);
      assert.equal(options.subtree, true);
      observeCount++;
    }
    disconnect() {}
  };
  vm.runInContext(zeta, context, { timeout: 500 });
  assert.equal(observeCount, 1);
  assert.equal(gate.dataset.liminalZetaSuppressed, '1');
  assert.equal(css.get('display'), 'none');
});
