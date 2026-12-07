import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import { test } from 'node:test';

const prime = readFileSync(new URL('./prime.js', import.meta.url), 'utf8');
const zeta = readFileSync(new URL('./zeta.js', import.meta.url), 'utf8');

function documentContext(hostname, pathname = '/') {
  const frames = new Map();
  const navigationEvents = new Map();
  const observers = [];
  let nextFrame = 0;
  const context = vm.createContext({
    location: { protocol: 'https:', hostname, pathname },
    document: { querySelector: () => null, querySelectorAll: () => [] },
    navigation: { addEventListener: (type, fn) => navigationEvents.set(type, fn) },
    requestAnimationFrame: fn => { frames.set(++nextFrame, fn); return nextFrame; },
    cancelAnimationFrame: id => frames.delete(id),
    MutationObserver: class {
      constructor(callback) { this.callback = callback; observers.push(this); }
      observe() { this.active = true; }
      disconnect() { this.active = false; }
    },
    CustomEvent: class { constructor(type, options) { this.type = type; this.detail = options.detail; } },
  });
  context.window = context;
  context.top = context;
  context.addEventListener = () => {};
  context.dispatchEvent = () => {};
  return { context, frames, navigationEvents, observers };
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
  const unrelated = documentContext('www.amazon.co.jp.attacker.test', '/gp/video').context;
  vm.runInContext(prime, unrelated, { timeout: 500 });
  assert.equal(vm.runInContext('JSON.parse(\'{"ads":[1]}\').ads.length', unrelated), 1);
  context.location.protocol = 'http:';
  assert.deepEqual(Array.from(parse({ ads: [1] }).ads), [1]);
  context.location.protocol = 'https:';
  context.top = {};
  assert.deepEqual(Array.from(parse({ ads: [1] }).ads), [1]);
});

test('Prime observes Amazon only on its video route and coalesces skip scans', () => {
  const { context, frames, navigationEvents, observers } = documentContext('www.amazon.com');
  let clicked = 0;
  const skipButton = { getClientRects: () => [{}], click: () => { clicked++; } };
  context.document.querySelector = () => skipButton;
  vm.runInContext(prime, context, { timeout: 500 });
  assert.equal(frames.size, 0);
  assert.equal(vm.runInContext('JSON.parse(\'{"ads":[1]}\').ads.length', context), 1);
  const navigate = pathname => {
    context.location.pathname = pathname;
    navigationEvents.get('currententrychange')();
  };
  navigate('/gp/video/detail');
  assert.equal(vm.runInContext('JSON.parse(\'{"ads":[1]}\').ads', context), undefined);
  assert.equal(observers[0].active, true);
  observers[0].callback();
  observers[0].callback();
  assert.equal(frames.size, 1);
  const [[id, frame]] = frames;
  frames.delete(id);
  frame();
  assert.equal(clicked, 1);
  observers[0].callback();
  navigate('/gp/buy');
  assert.equal(observers[0].active, false);
  assert.equal(frames.size, 0);
});

test('Prime installs hooks once and shares the XHR cache across getters', () => {
  const { context, observers } = documentContext('www.primevideo.com');
  const events = [];
  context.dispatchEvent = event => events.push(event.detail.kind);
  context.XMLHttpRequest = class {
    get response() { return this.raw; }
    get responseText() { return this.raw; }
  };
  vm.runInContext(prime, context, { timeout: 500 });
  const parse = vm.runInContext('JSON.parse', context);
  const XHR = context.XMLHttpRequest;
  vm.runInContext(prime, context, { timeout: 500 });
  assert.equal(vm.runInContext('JSON.parse', context), parse);
  assert.equal(context.XMLHttpRequest, XHR);
  assert.equal(observers.length, 1);

  const xhr = new XHR();
  xhr.raw = String.raw`{"\u0061ds":[1],"content":"keep"}`;
  assert.equal(xhr.responseText, '{"content":"keep"}');
  assert.equal(xhr.response, xhr.responseText);
  assert.deepEqual(events, ['json']);
  xhr.raw = '{"ads":[2],"content":"next"}';
  assert.equal(xhr.response, '{"content":"next"}');
  assert.deepEqual(events, ['json', 'json']);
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

test('Zeta ignores text-only mutations and combines element and modal changes into one scan', () => {
  const { context, observers } = documentContext('zeta-ai.io');
  const frames = [];
  context.requestAnimationFrame = fn => frames.push(fn);
  let modalQueries = 0;
  context.document.querySelectorAll = selector => {
    if (selector.includes("div[role='dialog']")) modalQueries++;
    return [];
  };
  vm.runInContext(zeta, context, { timeout: 500 });
  assert.equal(modalQueries, 1);
  const [{ callback }] = observers;
  callback([{ type: 'childList', addedNodes: [{ nodeType: 3 }] }]);
  assert.equal(frames.length, 0);
  callback([{ type: 'childList', addedNodes: [{ nodeType: 1 }] }]);
  callback([{ type: 'attributes', attributeName: 'aria-modal', target: {} }]);
  assert.equal(frames.length, 1);
  frames.shift()();
  assert.equal(modalQueries, 2);
  callback([{ type: 'attributes', attributeName: 'aria-modal', target: {} }]);
  assert.equal(frames.length, 1);
});
