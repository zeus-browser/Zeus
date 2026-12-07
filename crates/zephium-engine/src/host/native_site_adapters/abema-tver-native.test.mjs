import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const abema = readFileSync(new URL('./abema.js', import.meta.url), 'utf8');
const tver = readFileSync(new URL('./tver.js', import.meta.url), 'utf8');

function host(h, path) {
  const intervals = [], listeners = new Map(), timers = new Map(), events = [];
  const documentListeners = new Map(), observers = [], microtasks = [];
  let nextTimer = 0;
  let now = 10_000;
  const documentElement = {
    tagName: 'HTML', attrs: new Map(), children: [],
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
    addEventListener: (type, fn, capture) => {
      if (!documentListeners.has(type)) documentListeners.set(type, []);
      documentListeners.get(type).push({ fn, capture });
    },
  };
  const ctx = vm.createContext({
    document, location: { hostname: h, pathname: path, protocol: 'https:' },
    innerWidth: 1280, innerHeight: 720,
    Date: class extends Date { static now() { return now; } },
    MutationObserver: class {
      constructor(fn) { this.fn = fn; observers.push(this); }
      observe() { this.active = true; }
      disconnect() { this.active = false; }
    },
    queueMicrotask: fn => microtasks.push(fn),
    __ztMutation: (scriptlet, target, op, before_preview, after_preview) => {
      try {
        ctx.__zeusQaScriptletTrace?.record({ scriptlet, target, op, before_preview, after_preview });
      } catch {}
    },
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
    ctx, document, documentElement, intervals, listeners, timers, events, microtasks,
    advance(ms) { now += ms; },
    mediaEvent(type, target) {
      for (const { fn, capture } of documentListeners.get(type) || []) {
        assert.equal(capture, true);
        fn({ target });
      }
    },
    notifyMutation(record) {
      for (const observer of observers) if (observer.active) observer.fn([record]);
    },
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

test('ABEMA capture events suppress a newly loaded ad and restore a reused content video synchronously', () => {
  for (const phase of ['loadstart', 'play', 'durationchange']) {
    const h = host('abema.tv', '/video/episode/abc');
    const ops = [];
    h.ctx.__zeusQaScriptletTrace = { record: entry => ops.push([entry.scriptlet, entry.op]) };
    const parent = {
      id: 'videoAdContainer',
      append(node) { node.parentElement = this; this.mask = node; },
    };
    const media = video(parent, Number.NaN);
    media.playbackRate = 1.25;
    let videos = [];
    h.document.querySelectorAll = selector => selector === 'video' ? videos : [];
    vm.runInContext(abema, h.ctx, { timeout: 1000 });
    const style = h.document.getElementById('zeus-abema-antiflicker');
    assert.match(style.textContent, /html\[data-zeus-abema-ad="1"\].*#videoAdContainer/);

    videos = [media];
    h.mediaEvent(phase, media);
    assert.equal(h.documentElement.getAttribute('data-zeus-abema-ad'), '1', phase);
    assert.equal(media.muted, true);
    assert.equal(media.playbackRate, 16);
    assert.equal(parent.mask.style.display, 'block');

    parent.id = 'fluffy-video-view';
    media.duration = 1500;
    media.readyState = 3;
    h.mediaEvent('durationchange', media);
    assert.equal(h.documentElement.getAttribute('data-zeus-abema-ad'), null);
    assert.equal(media.muted, false);
    assert.equal(media.playbackRate, 1.25);
    assert.equal(media.style.visibility, '');
    assert.equal(parent.mask.style.display, 'none');
    assert.deepEqual(ops, [['abema', 'ad_suppress'], ['abema', 'ad_restore']]);
    h.ctx.history.replaceState({}, '', '/video/episode/abc');
    assert.equal(h.documentElement.children.filter(n => n.id === style.id).length, 1);
  }
});

test('ABEMA coalesces DOM changes before polling and releases persistent CM evidence at the deadline', () => {
  const h = host('abema.tv', '/video/title/abc');
  const content = video({ id: 'fluffy-video-view' }, 1300);
  const overlay = {
    textContent: '2本中1本目のCM', getBoundingClientRect: () => bounds(130, 560, 150, 30),
  };
  let nodes = [];
  h.document.querySelectorAll = selector => selector === 'video' ? [content] : selector === '*' ? nodes : [];
  vm.runInContext(abema, h.ctx, { timeout: 1000 });
  nodes = [overlay];
  const mutation = { type: 'childList', addedNodes: [overlay], removedNodes: [] };
  h.notifyMutation(mutation);
  h.notifyMutation(mutation);
  assert.equal(h.microtasks.length, 1);
  assert.equal(h.documentElement.getAttribute('data-zeus-abema-ad'), null);
  h.microtasks.shift()();
  assert.equal(h.documentElement.getAttribute('data-zeus-abema-ad'), '1');
  h.advance(9000);
  h.intervals[0]();
  h.intervals[0]();
  assert.equal(h.documentElement.getAttribute('data-zeus-abema-ad'), null);
  assert.equal(content.muted, false);
});

test('ABEMA intercepts a replacement short video at the DOM boundary after long content', () => {
  const h = host('abema.tv', '/video/episode/abc');
  const content = video({ id: 'fluffy-video-view' }, 1300);
  const ad = video({ id: 'replacement-player' }, 15);
  const videos = [content];
  h.document.querySelectorAll = selector => selector === 'video' ? videos : [];
  vm.runInContext(abema, h.ctx, { timeout: 1000 });
  videos.push(ad);
  h.mediaEvent('loadstart', ad);
  assert.equal(h.documentElement.getAttribute('data-zeus-abema-ad'), '1');
  assert.ok(ad.currentTime >= 14.9);
  assert.equal(content.currentTime, 2);
  assert.equal(content.muted, false);
});

test('ABEMA stays inactive off VOD, including media events after an SPA exit', () => {
  const h = host('abema.tv', '/now-on-air');
  const ad = video({ id: 'videoAdContainer' }, 15);
  h.document.querySelectorAll = selector => selector === 'video' ? [ad] : [];
  vm.runInContext(abema, h.ctx, { timeout: 1000 });
  h.mediaEvent('play', ad);
  assert.equal(h.intervals.length, 0);
  assert.equal(h.document.getElementById('zeus-abema-antiflicker'), null);
  assert.equal(ad.muted, false);
  h.ctx.history.pushState({}, '', '/video/episode/abc');
  assert.equal(h.documentElement.getAttribute('data-zeus-abema-ad'), '1');
  h.ctx.history.pushState({}, '', '/now-on-air');
  h.mediaEvent('durationchange', ad);
  assert.equal(h.documentElement.getAttribute('data-zeus-abema-ad'), null);
  assert.equal(ad.muted, false);
});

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

test('ABEMA idle probes share media geometry and find player-local CM without scanning the document', () => {
  const h = host('abema.tv', '/video/episode/abc');
  const queries = new Map();
  const body = { tagName: 'BODY' };
  let overlays = [], mediaRects = 0, overlayRects = 0;
  const player = {
    id: 'fluffy-video-view', parentElement: body,
    querySelectorAll: selector => selector === '*' ? overlays : [],
  };
  const content = video(player, 1400);
  content.getBoundingClientRect = () => { mediaRects++; return bounds(); };
  h.document.querySelectorAll = selector => {
    queries.set(selector, (queries.get(selector) || 0) + 1);
    return selector === 'video' ? [content] : [];
  };
  vm.runInContext(abema, h.ctx, { timeout: 1000 });
  assert.equal(h.intervals.length, 0);
  assert.equal(h.timers.size, 1);
  queries.clear();
  mediaRects = 0;
  h.fireTimer(1000);
  assert.equal(queries.get('video'), 1);
  assert.equal(queries.has('*'), false);
  assert.equal(mediaRects, 1);
  assert.equal(h.intervals.length, 0);

  overlays = [
    { textContent: 'CM', getBoundingClientRect() { overlayRects++; return bounds(130, 560, 30, 30); } },
    { textContent: '0:15', getBoundingClientRect() { overlayRects++; return bounds(170, 560, 60, 30); } },
  ];
  h.mediaEvent('canplay', content);
  assert.equal(queries.has('*'), false);
  assert.equal(overlayRects, 2);
  assert.equal(h.documentElement.getAttribute('data-zeus-abema-ad'), '1');
  assert.equal(h.intervals.length, 1);
  assert.equal(h.timers.size, 0);
  assert.equal(content.muted, false);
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
    start() {
      this.gateAtStart = h.documentElement.getAttribute('data-liminal-tver-gate');
      this.timersAtStart = [...h.timers.values()].map(row => row.delay);
      this.starts++;
      return 'started';
    }
    skip() {
      this.gateAtSkip = h.documentElement.getAttribute('data-liminal-tver-gate');
      this.skips++;
    }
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
  const ops = [];
  let stateAtGateOn;
  h.ctx.__zeusQaScriptletTrace = { record: entry => ops.push([entry.scriptlet, entry.op]) };
  h.ctx.addEventListener('liminal-tver-main', event => {
    if (JSON.parse(event.detail).event === 'tver_gate_on') {
      stateAtGateOn = {
        gate: h.documentElement.getAttribute('data-liminal-tver-gate'),
        deadlineScheduled: [...h.timers.values()].some(row => row.delay === 1700),
      };
    }
  });
  const content = video({ id: 'content' }, 1800);
  h.document.querySelectorAll = selector => selector === 'video' ? [content] : [];
  vm.runInContext(tver, h.ctx, { timeout: 1000 });
  const style = h.document.getElementById('zeus-tver-antiflicker');
  assert.match(style.textContent, /html\[data-liminal-tver-gate="main"\]/);
  assert.ok(style.textContent.includes('iframe[src*="imasdk.googleapis.com"]'));
  assert.ok(style.textContent.includes('.ima-ad-container'));
  assert.ok(style.textContent.includes('[class*="ima-ad"]'));
  const manager = new h.AdsManager();
  assert.equal(new h.AdsManagerLoadedEvent(manager).getAdsManager(), manager);
  assert.equal(manager.start(), 'started');
  assert.equal(manager.starts, 1);
  assert.equal(manager.skips, 1);
  assert.equal(manager.stops, 1);
  assert.equal(manager.gateAtStart, 'main');
  assert.equal(manager.gateAtSkip, 'main');
  assert.deepEqual(stateAtGateOn, { gate: 'main', deadlineScheduled: false });
  assert.ok(manager.timersAtStart.includes(1700));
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
  assert.deepEqual(ops, [['tver', 'gate_on'], ['tver', 'ima_skip'], ['tver', 'gate_off']]);
  const next = new h.AdsManager();
  assert.equal(next.start(), 'started');
  assert.equal(next.skips, 1);
  assert.equal(h.documentElement.children.filter(n => n.id === style.id).length, 1);
});

test('TVer releases on synchronous IMA completion and stays inactive on initial Live routes', () => {
  const h = imaHarness();
  vm.runInContext(tver, h.ctx, { timeout: 1000 });
  const manager = new h.AdsManager();
  manager.skip = () => manager.fire('completed');
  manager.start();
  assert.equal(h.documentElement.getAttribute('data-liminal-tver-gate'), 'main');
  h.fireTimer(720);
  assert.equal(h.documentElement.getAttribute('data-liminal-tver-gate'), null);

  const live = imaHarness('/live/channel');
  vm.runInContext(tver, live.ctx, { timeout: 1000 });
  assert.equal(live.document.getElementById('zeus-tver-antiflicker'), null);
  const liveManager = new live.AdsManager();
  assert.equal(liveManager.start(), 'started');
  assert.equal(liveManager.gateAtStart, null);
  assert.equal(liveManager.skips, 0);
});

test('ABEMA and TVer inject their styles when the document root arrives after document start', () => {
  for (const [h, source, service] of [
    [host('abema.tv', '/video/episode/abc'), abema, 'abema'],
    [imaHarness(), tver, 'tver'],
  ]) {
    const id = `zeus-${service}-antiflicker`;
    h.document.documentElement = null;
    vm.runInContext(source, h.ctx, { timeout: 1000 });
    assert.equal(h.document.getElementById(id), null);
    h.document.documentElement = h.documentElement;
    h.notifyMutation({ type: 'childList', addedNodes: [h.documentElement], removedNodes: [] });
    for (const task of h.microtasks.splice(0)) task();
    assert.equal(h.document.getElementById(id)?.tagName, 'STYLE');
  }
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

test('TVer bounds missing IMA discovery and restarts it on VOD entry', () => {
  const h = host('tver.jp', '/');
  const running = new Map();
  let nextId = 0;
  h.ctx.setInterval = (fn, delay) => { running.set(++nextId, { fn, delay }); return nextId; };
  h.ctx.clearInterval = id => running.delete(id);
  const discovery = () => [...running.values()].filter(row => row.delay === 100);
  vm.runInContext(tver, h.ctx, { timeout: 1000 });
  assert.equal(discovery().length, 0);
  h.ctx.history.pushState({}, '', '/episodes/first');
  assert.equal(discovery().length, 1);
  h.advance(14_999);
  discovery()[0].fn();
  assert.equal(discovery().length, 1);
  h.advance(1);
  discovery()[0].fn();
  assert.equal(discovery().length, 0);
  h.ctx.history.replaceState({}, '', '/episodes/first');
  assert.equal(discovery().length, 0);
  for (const path of ['/search', '/live/channel', '/episodes/second', '/']) {
    h.ctx.history.pushState({}, '', path);
    assert.equal(discovery().length, path.startsWith('/episodes/') ? 1 : 0);
  }
});

test('TVer scans player-local text and captures once per IMA mask', () => {
  const h = imaHarness();
  const running = new Map();
  let nextId = 0, draws = 0, scans = 0;
  const parent = {
    matches: selector => selector.includes('.video-js'),
    append(node) { node.parentElement = this; },
    querySelectorAll(selector) {
      if (!selector.startsWith('div,span')) return [];
      scans++;
      return [{ textContent: 'content', get innerText() { assert.fail('forced layout'); } }];
    },
  };
  const content = video(parent, 1800);
  h.document.querySelectorAll = selector => {
    assert.ok(!selector.startsWith('div,span'), 'document-wide text scan');
    return selector === 'video' ? [content] : [];
  };
  const create = h.document.createElement;
  h.document.createElement = tag => {
    const el = create(tag);
    if (tag === 'canvas') el.getContext = () => ({ drawImage() { draws++; }, clearRect() {} });
    return el;
  };
  h.ctx.setInterval = (fn, delay) => { running.set(++nextId, { fn, delay }); return nextId; };
  h.ctx.clearInterval = id => running.delete(id);
  vm.runInContext(tver, h.ctx, { timeout: 1000 });
  assert.deepEqual([...running.values()].map(row => row.delay), [1000]);
  h.advance(1000);
  [...running.values()][0].fn();
  assert.ok(scans >= 2);
  assert.equal(draws, 0);
  const manager = new h.AdsManager();
  manager.start();
  assert.deepEqual([...running.values()].map(row => row.delay), [50]);
  [...running.values()][0].fn();
  assert.equal(draws, 1);
  manager.fire('resume');
  h.fireTimer(180);
  assert.deepEqual([...running.values()].map(row => row.delay), [1000]);
  new h.AdsManager().start();
  assert.equal(draws, 2);
});
