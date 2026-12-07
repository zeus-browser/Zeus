import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('./spotify.js', import.meta.url), 'utf8');

function player(url = 'https://open.spotify.com/', { framed = false, qa = false, styleRoot = false } = {}) {
  const intervals = new Map();
  const timeouts = [];
  const observers = [];
  const records = [];
  const cosmeticWrites = [];
  const styles = [];
  const windowEvents = new EventTarget();
  const mediaElements = [];
  let widget = null;

  class Media extends EventTarget {
    src = 'blob:fixture';
    muted = false;
    playbackRate = 1.25;
    duration = Infinity;
    currentTime = 4;
    paused = false;
    ended = false;
    playCalls = 0;

    play() {
      this.playCalls++;
      this.paused = false;
      this.ended = false;
      return Promise.resolve();
    }
  }

  class Document {
    head = styleRoot ? { appendChild: style => styles.push(style) } : null;
    createElement(tag) { return tag === "style" ? {} : new Media(); }
    querySelector(selector) {
      assert.equal(selector, '[data-testid="now-playing-widget"]');
      return widget;
    }
    querySelectorAll(selector) {
      if (selector === 'audio,video') return mediaElements;
      assert.equal(selector, '#desktop-ad, [data-testid="upgrade-button"]');
      return [{ style: {
        getPropertyValue: () => '',
        getPropertyPriority: () => '',
        setProperty: (...args) => cosmeticWrites.push(args),
      } }];
    }
  }

  const nativeCreate = Document.prototype.createElement;
  const context = vm.createContext({
    location: new URL(url),
    Document,
    document: new Document(),
    HTMLMediaElement: Media,
    Audio: Media,
    MutationObserver: class {
      constructor(callback) { observers.push(callback); }
      observe() { this.connected = true; }
      disconnect() { this.connected = false; }
    },
    addEventListener: windowEvents.addEventListener.bind(windowEvents),
    setInterval: (fn, ms) => { intervals.set(ms, fn); return ms; },
    clearInterval: ms => intervals.delete(ms),
    clearTimeout: () => {},
    setTimeout: (fn, ms) => { assert.equal(ms, 220); timeouts.push(fn); },
  });
  context.window = context;
  context.top = framed ? {} : context;
  if (qa) {
    context.__ztMutation = (scriptlet, target, op, before_preview, after_preview) => {
      records.push({ scriptlet, target, op, before_preview, after_preview });
    };
  }
  vm.runInContext(source, context, { timeout: 500 });

  return {
    context, Media, nativeCreate, intervals, timeouts, observers, records, cosmeticWrites, mediaElements, styles, windowEvents,
    tick: () => intervals.get(120)?.(),
    setWidget(label, adLink = false) {
      widget = label === null ? null : {
        getAttribute: () => label,
        querySelector: () => adLink ? {} : null,
      };
      for (const notify of observers) notify();
    },
  };
}

test('Spotify adapter is inert on other hosts, HTTP, and child frames', () => {
  for (const [url, framed] of [
    ['https://example.com/', false],
    ['https://spotify.com/', false],
    ['https://open.spotify.com.example.com/', false],
    ['http://open.spotify.com/', false],
    ['https://open.spotify.com/', true],
  ]) {
    const p = player(url, { framed });
    assert.equal(p.context.Audio, p.Media);
    assert.equal(p.context.Document.prototype.createElement, p.nativeCreate);
    assert.equal(p.intervals.size, 0);
    assert.equal(p.observers.length, 0);
  }
});

test('ad widget silences and accelerates detached Audio and restores it on widget removal', () => {
  const p = player(undefined, { qa: true });
  const audio = new p.context.Audio();
  p.setWidget('広告');
  p.tick();
  assert.equal(audio.muted, true);
  assert.equal(audio.playbackRate, 16);

  p.setWidget(null);
  assert.equal(audio.muted, false);
  assert.equal(audio.playbackRate, 1.25);
  assert.deepEqual(p.records, [
    { scriptlet: 'spotify', target: 'media.muted', op: 'set', before_preview: 'false', after_preview: 'true' },
    { scriptlet: 'spotify', target: 'media.playbackRate', op: 'set', before_preview: '1.25', after_preview: '16' },
    { scriptlet: 'spotify', target: 'media.muted', op: 'restore', before_preview: 'true', after_preview: 'false' },
    { scriptlet: 'spotify', target: 'media.playbackRate', op: 'restore', before_preview: '16', after_preview: '1.25' },
  ]);
});

test('normal tracks retain mute, rate, and position across ticks and playback events', () => {
  const p = player();
  const audio = new p.context.Audio();
  const domMedia = p.context.document.createElement('audio');
  domMedia.duration = 45;
  p.tick();
  p.setWidget('Now playing');
  p.tick();
  for (const media of [audio, domMedia]) {
    media.dispatchEvent(new Event('play'));
    assert.equal(media.muted, false);
    assert.equal(media.playbackRate, 1.25);
    assert.equal(media.currentTime, 4);
  }
  assert.equal(p.timeouts.length, 0);
});

test('confirmed short DOM ad seeks to completion and retries an ended ad at most twice', () => {
  const p = player();
  const audio = new p.Media();
  p.mediaElements.push(audio);
  audio.duration = 30;
  p.setWidget('', true);
  p.tick();
  assert.equal(audio.muted, true);
  assert.equal(audio.currentTime, 30);

  for (let attempt = 0; attempt < 2; attempt++) {
    audio.ended = true;
    p.tick();
    p.tick();
    assert.equal(p.timeouts.length, 1);
    p.timeouts.shift()();
    assert.equal(audio.currentTime, 0);
    assert.equal(audio.playCalls, attempt + 1);
  }
  audio.ended = true;
  p.tick();
  assert.equal(p.timeouts.length, 0);
});

test('a media source change restores overrides and invalidates a queued completion retry', () => {
  const p = player();
  const audio = p.context.document.createElement('audio');
  p.setWidget('Advertisement');
  p.tick();
  assert.equal(audio.playbackRate, 16);
  audio.ended = true;
  audio.dispatchEvent(new Event('ended'));
  assert.equal(p.timeouts.length, 1);

  audio.src = 'blob:normal-track';
  audio.dispatchEvent(new Event('emptied'));
  p.tick();
  p.timeouts.shift()();
  assert.equal(audio.muted, false);
  assert.equal(audio.playbackRate, 1.25);
  assert.equal(audio.playCalls, 0);
});

test('a cleared ad widget invalidates a queued completion retry for an unchanged source', () => {
  const p = player();
  const audio = new p.context.Audio();
  p.setWidget('Ad');
  p.tick();
  audio.ended = true;
  audio.dispatchEvent(new Event('ended'));
  assert.equal(p.timeouts.length, 1);
  p.setWidget('Now playing');
  p.timeouts.shift()();
  assert.equal(audio.muted, false);
  assert.equal(audio.playbackRate, 1.25);
  assert.equal(audio.playCalls, 0);
});

test('cosmetic slots are hidden through display only', () => {
  const p = player('https://OPEN.SPOTIFY.COM./');
  assert.equal(p.intervals.size, 0);
  assert.deepEqual(p.cosmeticWrites, [['display', 'none', 'important']]);
});

test('Spotify injects one style and runs its interval only during an ad', () => {
  const p = player(undefined, { styleRoot: true });
  const wrappedAudio = p.context.Audio;
  vm.runInContext(source, p.context, { timeout: 500 });
  assert.equal(p.context.Audio, wrappedAudio);
  assert.equal(p.observers.length, 1);
  assert.equal(p.styles.length, 1);
  assert.equal(p.styles[0].id, 'zeus-spotify-cosmetics');
  assert.equal(p.styles[0].textContent, '#desktop-ad, [data-testid="upgrade-button"]{display:none!important}');
  assert.equal(p.intervals.size, 0);
  const audio = new p.context.Audio();
  p.setWidget('Ad');
  assert.deepEqual([...p.intervals.keys()], [120]);
  p.setWidget(null);
  assert.equal(p.intervals.size, 0);
  p.setWidget('Ad');
  p.windowEvents.dispatchEvent(new Event('pagehide'));
  assert.equal(p.intervals.size, 0);
  assert.equal(audio.muted, false);
});
