import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const abema = readFileSync(new URL('./abema.js', import.meta.url), 'utf8');
const tver = readFileSync(new URL('./tver.js', import.meta.url), 'utf8');

function host(h, path) {
  const intervals = [], listeners = new Map(), timers = new Map(), events = [];
  let nextTimer = 0;
  const documentElement = {
    attrs: new Map(), children: [],
    getAttribute(name) { return this.attrs.get(name) || null; },
    setAttribute(name, value) { this.attrs.set(name, String(value)); },
    removeAttribute(name) { this.attrs.delete(name); },
    append(node) { this.children.push(node); },
  };
  const document = {
    documentElement,
    querySelectorAll: () => [],
    querySelector: () => null,
    getElementById: id => documentElement.children.find(n => n.id === id) || null,
    createElement: tag => ({ tagName: tag.toUpperCase(), style: {}, id: '', textContent: '' }),
  };
  const ctx = vm.createContext({
    document, location: { hostname: h, pathname: path, protocol: 'https:' },
    innerWidth: 1280, innerHeight: 720,
    CustomEvent: class {
      constructor(type, options = {}) { this.type = type; this.detail = options.detail; }
    },
    setInterval: fn => { intervals.push(fn); return intervals.length; },
    clearInterval: () => {},
    setTimeout: (fn, delay) => { const id = ++nextTimer; timers.set(id, { fn, delay }); return id; },
    clearTimeout: id => timers.delete(id),
    addEventListener: (name, fn) => {
      if (!listeners.has(name)) listeners.set(name, []);
      listeners.get(name).push(fn);
    },
    dispatchEvent: event => {
      events.push(event);
      for (const fn of listeners.get(event.type) || []) fn(event);
      return true;
    },
    getComputedStyle: element => ({
      display: 'block', visibility: element.style?.visibility || 'visible', opacity: '1',
    }),
  });
  ctx.window = ctx;
  ctx.top = ctx;
  ctx.globalThis = ctx;
  ctx.history = {
    pushState(_state, _title, url) { if (typeof url === 'string') ctx.location.pathname = url; },
    replaceState(_state, _title, url) { if (typeof url === 'string') ctx.location.pathname = url; },
  };
  return {
    ctx, document, documentElement, intervals, listeners, timers, events,
    emit(type, detail) { return ctx.dispatchEvent(new ctx.CustomEvent(type, { detail })); },
    fireTimer(delay) {
      for (const [id, row] of [...timers]) if (row.delay === delay) {
        timers.delete(id); row.fn();
      }
    },
  };
}
const bounds = (x = 100, y = 100, w = 960, h = 540) =>
  ({ left: x, top: y, right: x + w, bottom: y + h, width: w, height: h });

function video(parentElement, duration) {
  const row = {
    tagName: 'VIDEO', parentElement, currentTime: 2, duration, muted: false,
    playbackRate: 1, paused: false, style: { visibility: '' },
    getBoundingClientRect: () => bounds(),
    getAttribute: () => null,
  };
  return row;
}

test('ABEMA explicit ad-container video is skipped; main content audio/video never changes', () => {
  const h = host('abema.tv', '/video/episode/abc');
  const adSlot = { id: 'videoAdContainer', parentElement: null };
  const contentSlot = { id: 'fluffy-video-view', parentElement: null };
  const advertisement = video(adSlot, 15);
  const content = video(contentSlot, 1300);
  const button = {
    parentElement: adSlot, textContent: '広告をスキップ', innerText: '広告をスキップ',
    getAttribute: name => name === 'aria-label' ? '広告をスキップ' : null,
    getBoundingClientRect: () => bounds(800, 600, 100, 40),
    clicks: 0, click() { this.clicks++; },
  };
  h.document.querySelectorAll = selector =>
    selector === 'video' ? [content, advertisement] :
    selector === "button,[role='button']" ? [button] : [];
  vm.runInContext(abema, h.ctx, { timeout: 1000 });
  assert.equal(button.clicks, 1);
  assert.ok(advertisement.currentTime >= 14.9);
  assert.equal(advertisement.muted, true);
  assert.equal(advertisement.style.visibility, 'hidden');
  assert.equal(content.currentTime, 2);
  assert.equal(content.muted, false);
  assert.equal(content.style.visibility, '');
  assert.equal(content.playbackRate, 1);
  assert.equal(content.paused, false);

  // SPA exit restores only the media this adapter owned.
  h.ctx.history.pushState({}, '', '/now-on-air');
  assert.equal(advertisement.muted, false);
  assert.equal(advertisement.style.visibility, '');
  assert.equal(content.currentTime, 2);
});

test('ABEMA never guesses that an unidentified short video or Skip Intro is an ad', () => {
  const h = host('abema.tv', '/video/title/abc');
  const small = video({ id: 'video-player' }, 15);
  const intro = {
    parentElement: { id: 'video-player' }, textContent: 'スキップ',
    getBoundingClientRect: () => bounds(800, 600, 100, 40),
    clicks: 0, click() { this.clicks++; },
  };
  h.document.querySelectorAll = selector =>
    selector === 'video' ? [small] :
    selector === "button,[role='button']" ? [intro] : [];
  vm.runInContext(abema, h.ctx, { timeout: 1000 });
  assert.equal(intro.clicks, 0);
  assert.equal(small.currentTime, 2);
  assert.equal(small.muted, false);
  assert.equal(small.style.visibility, '');
});

test('ABEMA reaches an explicit ad video inside an open shadow root or same-origin frame', () => {
  for (const kind of ['shadow', 'frame']) {
    const h = host('video.abema.tv', '/video/episode/abc');
    const ad = video({ id: 'videoAdContainer' }, 20);
    const innerRoot = { querySelectorAll: selector => selector === 'video' ? [ad] : [] };
    const container = kind === 'shadow'
      ? { tagName: 'DIV', shadowRoot: innerRoot }
      : {
          tagName: 'IFRAME', contentDocument: innerRoot,
          contentWindow: h.ctx, getBoundingClientRect: () => bounds(0, 0, 1200, 700),
        };
    h.document.querySelectorAll = selector => selector === '*' ? [container] : [];
    vm.runInContext(abema, h.ctx, { timeout: 1000 });
    assert.ok(ad.currentTime > 19.9, kind);
  }
});

test('ABEMA CM overlay retargets a separate short video and protects the long-form content slot', () => {
  const h = host('abema.tv', '/video/episode/abc');
  const content = video({ id: 'fluffy-video-view' }, 1400);
  content.currentTime = 120;
  const advertisement = video({ id: 'replacement-player' }, 15);
  const cm = {
    textContent: '2本中1本目のCM', innerText: '2本中1本目のCM',
    getAttribute: () => null, getBoundingClientRect: () => bounds(130, 560, 150, 30),
  };
  h.document.querySelectorAll = selector =>
    selector === '*' ? [cm] :
    selector === 'video' ? [content, advertisement] : [];
  vm.runInContext(abema, h.ctx, { timeout: 1000 });
  assert.ok(advertisement.currentTime >= 14.9);
  assert.equal(advertisement.muted, true);
  assert.equal(content.currentTime, 120);
  assert.equal(content.muted, false);
  assert.equal(content.playbackRate, 1);
  assert.equal(content.style.visibility, '');
});

test('ABEMA fails closed on an unrelated host and inside a subframe', () => {
  for (const h of [host('abema.tv.attacker.test', '/video/episode/abc'),
                   host('abema.tv', '/video/episode/abc')]) {
    if (h.ctx.location.hostname === 'abema.tv') h.ctx.top = {};
    vm.runInContext(abema, h.ctx, { timeout: 1000 });
    assert.equal(h.intervals.length, 0);
  }
});

function imaHarness(path = '/episodes/show', hostname = 'tver.jp') {
  const h = host(hostname, path);
  class AdsManager {
    constructor() { this.starts = 0; this.skips = 0; this.stops = 0; this.handlers = new Map(); }
    start() { this.starts++; return 'started'; }
    skip() { this.skips++; }
    stop() { this.stops++; }
    addEventListener(name, fn) { this.handlers.set(name, fn); }
    fire(name) { this.handlers.get(name)?.(); }
  }
  class AdsManagerLoadedEvent {
    constructor(manager) { this.manager = manager; }
    getAdsManager() { return this.manager; }
  }
  h.ctx.google = { ima: {
    AdsManager, AdsManagerLoadedEvent,
    AdEvent: { Type: {
      CONTENT_PAUSE_REQUESTED: 'pause', STARTED: 'started',
      SKIPPABLE_STATE_CHANGED: 'skippable', CONTENT_RESUME_REQUESTED: 'resume',
      ALL_ADS_COMPLETED: 'completed',
    } },
  } };
  return { ...h, AdsManager, AdsManagerLoadedEvent };
}

test('TVer uses native IMA start/skip/stop exactly once, never alters content media', () => {
  const h = imaHarness();
  const content = video({ id: 'content' }, 1800);
  h.document.querySelectorAll = selector => selector === 'video' ? [content] : [];
  vm.runInContext(tver, h.ctx, { timeout: 1000 });
  const manager = new h.AdsManager();
  assert.equal(new h.AdsManagerLoadedEvent(manager).getAdsManager(), manager);
  assert.equal(manager.start(), 'started');
  assert.equal(manager.starts, 1);
  assert.equal(manager.skips, 1);
  assert.equal(manager.stops, 1);
  assert.equal(h.documentElement.getAttribute('data-liminal-tver-gate'), 'main');
  assert.ok(h.documentElement.children.some(n => n.id === 'liminal-tver-v077-gate-style'));
  manager.fire('started');
  manager.fire('skippable');
  assert.equal(manager.start(), undefined);
  assert.equal(manager.starts, 1);
  assert.equal(manager.skips, 1);
  assert.equal(manager.stops, 1);
  assert.deepEqual(
    [content.currentTime, content.muted, content.paused, content.playbackRate,
      content.style.visibility],
    [2, false, false, 1, ''],
  );
  manager.fire('resume');
  h.fireTimer(180);
  assert.equal(h.documentElement.getAttribute('data-liminal-tver-gate'), null);
  const next = new h.AdsManager();
  assert.equal(next.start(), 'started');
  assert.equal(next.skips, 1);
});

test('TVer can finish a manager signaled before start, with a bounded fallback release', () => {
  const h = imaHarness();
  vm.runInContext(tver, h.ctx, { timeout: 1000 });
  const manager = new h.AdsManager();
  new h.AdsManagerLoadedEvent(manager).getAdsManager();
  manager.fire('pause');
  assert.equal(manager.starts, 0);
  assert.equal(manager.skips, 1);
  assert.equal(manager.stops, 1);
  assert.equal(manager.start(), undefined);
  h.fireTimer(1700);
  assert.equal(h.documentElement.getAttribute('data-liminal-tver-gate'), null);
});

test('TVer MAIN/isolated CustomEvent bridge handles lifecycle and SPA Live exclusions', () => {
  const h = imaHarness();
  const parent = {
    id: 'player', append(node) { node.parentElement = this; },
    setAttribute() {}, contains(node) { return node?.parentElement === this; },
  };
  const content = video(parent, 1600);
  content.volume = 0.7;
  content.play = () => Promise.resolve();
  h.document.querySelectorAll = selector => selector === 'video' ? [content] : [];
  vm.runInContext(tver, h.ctx, { timeout: 1000 });
  const manager = new h.AdsManager();
  manager.start();
  const emitted = h.events.filter(e => e.type === 'liminal-tver-main')
    .map(e => JSON.parse(e.detail).event);
  assert.ok(emitted.includes('tver_pre_mask'));
  assert.ok(emitted.includes('tver_ima_start'));
  assert.equal(h.documentElement.getAttribute('data-liminal-tver-gate'), 'main');
  manager.fire('resume');
  h.fireTimer(180);
  assert.equal(h.documentElement.getAttribute('data-liminal-tver-gate'), null);
  assert.equal(content.muted, false);
  assert.equal(content.volume, 0.7);
  assert.equal(content.currentTime, 2);
  assert.equal(content.playbackRate, 1);

  h.ctx.history.pushState({}, '', '/live/channel');
  const liveManager = new h.AdsManager();
  assert.equal(liveManager.start(), 'started');
  assert.equal(liveManager.skips, 0);
  assert.equal(liveManager.stops, 0);
  h.ctx.history.pushState({}, '', '/episodes/next');
  const next = new h.AdsManager();
  next.start();
  assert.equal(next.skips, 1);
  assert.equal(next.stops, 1);
});

test('TVer non-IMA direct-short path skips a replacement ad while preserving a long sibling', () => {
  const h = host('tver.jp', '/episodes/example');
  const parent = {
    id: 'video-js', parentElement: null,
    append(node) { node.parentElement = this; }, setAttribute() {},
    contains(node) { return node?.parentElement === this; },
  };
  const content = video(parent, 1450);
  content.currentTime = 120;
  content.volume = 0.7;
  content.isConnected = true;
  content.play = function () { this.paused = false; return Promise.resolve(); };
  content.getBoundingClientRect = () => bounds(120, 120, 900, 500);
  const advertisement = video(parent, 15);
  advertisement.volume = 0.7;
  advertisement.pause = function () { this.paused = true; };
  advertisement.play = function () { this.paused = false; return Promise.resolve(); };
  h.document.querySelectorAll = selector =>
    selector === 'video' ? [content, advertisement] : [];
  vm.runInContext(tver, h.ctx, { timeout: 1000 });
  assert.ok(advertisement.currentTime >= 14.9);
  assert.equal(advertisement.muted, true);
  assert.equal(h.documentElement.getAttribute('data-liminal-tver-gate'), 'fallback');
  assert.deepEqual(
    [content.currentTime, content.muted, content.volume, content.playbackRate, content.style.visibility],
    [120, false, 0.7, 1, ''],
  );
});

test('TVer explicit Skip Ad fallback works without IMA, but not on live or other hosts', () => {
  for (const path of ['/episodes/show', '/live/channel']) {
    const h = host('tver.jp', path);
    let clicked = 0;
    const parent = { id: 'tver-player', parentElement: null };
    const advertisement = video(parent, 20);
    const adMarker = {
      parentElement: parent, textContent: '広告再生中', innerText: '広告再生中',
      getBoundingClientRect: () => bounds(),
      matches: selector => selector.includes('.ima-ad-container'),
    };
    const skip = {
      parentElement: parent, textContent: '広告をスキップ',
      getBoundingClientRect: () => bounds(200, 500, 100, 50),
      click: () => { clicked++; },
    };
    h.document.querySelectorAll = selector =>
      selector === 'video' ? [advertisement] :
      selector === "button,[role='button']" ? [skip] :
      selector.includes('.ima-ad-container') ? [adMarker] : [];
    vm.runInContext(tver, h.ctx, { timeout: 1000 });
    assert.equal(clicked, path.startsWith('/episodes') ? 1 : 0);
  }
  const h = imaHarness('/episodes/show', 'tver.jp.attacker.test');
  vm.runInContext(tver, h.ctx, { timeout: 1000 });
  const manager = new h.AdsManager();
  manager.start();
  assert.equal(manager.skips, 0);
  assert.equal(manager.stops, 0);
});
