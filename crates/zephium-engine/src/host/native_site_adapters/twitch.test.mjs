import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const twitch = readFileSync(new URL('./twitch.js', import.meta.url), 'utf8');

function fixture({ hostname = 'www.twitch.tv', protocol = 'https:', framed = false, path = '/somechannel' } = {}) {
  const createdBlobs = [];
  const revokedUrls = [];
  const workerRequests = [];
  const fetched = [];
  const events = [];

  class NativeWorker {
    constructor(url, options) {
      this.url = url;
      this.options = options;
      this.events = [];
      workerRequests.push(this);
    }
    addEventListener(type, listener) { this.events.push({ type, listener }); }
    postMessage(message) { this.lastMessage = message; }
    terminate() { this.terminated = true; }
  }

  class MockBlob {
    constructor(parts) { this.parts = parts; createdBlobs.push(this); }
  }

  class MockURL extends URL {}
  MockURL.createObjectURL = () => 'blob:https://www.twitch.tv/zeus-native';

  MockURL.revokeObjectURL = url => revokedUrls.push(url);

  const realFetch = (...args) => {
    fetched.push(args);
    return Promise.resolve({ status: 200 });
  };
  const context = vm.createContext({
    location: { hostname, protocol, pathname: path },
    Worker: NativeWorker,
    Blob: MockBlob,
    URL: MockURL,
    fetch: realFetch,
    document: { readyState: 'loading', querySelector: () => null },
    console: { log() {}, error() {} },
    queueMicrotask,
    setTimeout() {},
    clearTimeout() {},
  });
  context.window = context;
  context.top = framed ? {} : context;
  context.addEventListener = (...args) => events.push(args);
  return { context, NativeWorker, realFetch, createdBlobs, revokedUrls, workerRequests, fetched, events };
}

function execute(f) {
  vm.runInContext(twitch, f.context, { timeout: 1000 });
}

test('only an HTTPS, top-level, exact Twitch host can activate playback hooks', () => {
  for (const variant of [
    { hostname: 'www.twitch.tv.attacker.example' },
    { hostname: 'player.twitch.tv' },
    { hostname: 'example.org' },
    { protocol: 'http:' },
    { framed: true },
  ]) {
    const f = fixture(variant);
    execute(f);
    assert.equal(f.context.Worker, f.NativeWorker);
    assert.equal(f.context.fetch, f.realFetch);
    assert.equal(f.context.twitchAdSolutionsVersion, undefined);
    assert.equal(f.events.length, 0);
  }
});

test('Twitch recorded videos bypass the live VAFT adapter entirely', () => {
  for (const path of ['/videos/12345', '/videos/12345/', '/somechannel/v/12345', '/somechannel/video/12345']) {
    const f = fixture({ path });
    execute(f);
    assert.equal(f.context.Worker, f.NativeWorker, `worker altered on ${path}`);
    assert.equal(f.context.fetch, f.realFetch, `fetch altered on ${path}`);
    assert.equal(f.context.twitchAdSolutionsVersion, undefined);
    assert.equal(f.events.length, 0);
  }
});

test('SPA live-to-VOD transitions preserve original Worker and fetch requests', async () => {
  const f = fixture();
  execute(f);
  assert.notEqual(f.context.Worker, f.NativeWorker);
  f.context.location.pathname = '/videos/56789';

  const worker = new f.context.Worker('blob:https://www.twitch.tv/recorded-worker');
  assert.equal(worker.url, 'blob:https://www.twitch.tv/recorded-worker');
  assert.equal(f.createdBlobs.length, 0, 'VOD worker must not be patched');

  const body = JSON.stringify({ operationName: 'PlaybackAccessToken', variables: { playerType: 'site' } });
  const request = { body, headers: { 'X-Device-Id': 'local-test-id' } };
  await f.context.fetch('https://gql.twitch.tv/gql', request);
  assert.equal(request.body, body, 'recording token request must be unchanged');
  assert.equal(f.fetched.at(-1)[1], request);
});

test('native Twitch adapter owns the actual Worker/HLS/alternate-player engine', () => {
  const f = fixture();
  execute(f);
  assert.equal(f.context.twitchAdSolutionsVersion, 24);
  assert.notEqual(f.context.Worker, f.NativeWorker);
  assert.notEqual(f.context.fetch, f.realFetch);
  assert.equal(f.context.reloadTwitchPlayer, undefined);
  assert.equal(f.context.simulateAds, undefined);
  assert.equal(f.context.allSegmentsAreAdSegments, undefined);
  assert.equal(f.context.realFetch, undefined);

  const unrelated = new f.context.Worker('https://unrelated.example/worker.js');
  assert.equal(unrelated.url, 'https://unrelated.example/worker.js');
  assert.equal(f.createdBlobs.length, 0);

  const twitchWorker = new f.context.Worker('blob:https://www.twitch.tv/original');
  assert.equal(twitchWorker.url, 'blob:https://www.twitch.tv/zeus-native');
  assert.equal(f.createdBlobs.length, 1);
  const injected = f.createdBlobs[0].parts.join('');
  assert.match(injected, /hookWorkerFetch\(\)/);
  assert.match(injected, /processM3U8/);
  assert.match(injected, /stripAdSegments/);
  assert.match(injected, /BackupPlayerTypes/);
  assert.match(injected, /'mobile_feed'/);
  assert.match(injected, /'embed'/);
  assert.match(injected, /'popout'/);
  assert.doesNotMatch(injected, /'autoplay',\/\/.*fallback/);
  assert.equal(f.workerRequests.length, 2);

  const otherTwitchWorker = new f.context.Worker('blob:https://player.twitch.tv/original');
  assert.equal(otherTwitchWorker.url, 'blob:https://player.twitch.tv/original');
  assert.equal(f.createdBlobs.length, 1);
});

test('unrelated fetches stay untouched; header collection requires exact Twitch GQL URL', async () => {
  const f = fixture();
  execute(f);
  const ordinary = { headers: {}, body: 'unmodified' };
  await f.context.fetch('https://example.org/path/gql', ordinary);
  assert.equal(ordinary.body, 'unmodified');
  assert.equal(f.fetched.length, 1);
  assert.equal(f.fetched[0][1], ordinary);
  await f.context.fetch('https://gql.twitch.tv/gql', undefined);
  assert.equal(f.fetched.length, 2);
  assert.equal(f.workerRequests.length, 0);
});

test('patched Worker revokes its Blob URL and stops receiving broadcasts after termination', async () => {
  const f = fixture();
  execute(f);
  const worker = new f.context.Worker('blob:https://www.twitch.tv/original');
  assert.deepEqual(f.revokedUrls, []);
  await Promise.resolve();
  assert.deepEqual(f.revokedUrls, [worker.url]);

  const gql = 'https://gql.twitch.tv/gql';
  await f.context.fetch(gql, { headers: { 'X-Device-Id': 'before-terminate' } });
  assert.equal(worker.lastMessage.value, 'before-terminate');
  worker.terminate();
  assert.equal(worker.terminated, true);
  await f.context.fetch(gql, { headers: { 'X-Device-Id': 'after-terminate' } });
  assert.equal(worker.lastMessage.value, 'before-terminate');
});

test('a detached Twitch worker is dropped when postMessage throws', async () => {
  const f = fixture();
  execute(f);
  const detached = new f.context.Worker('blob:https://www.twitch.tv/detached');
  const active = new f.context.Worker('blob:https://www.twitch.tv/active');
  let attempts = 0;
  detached.postMessage = () => {
    attempts++;
    throw new Error('detached worker');
  };
  for (const deviceId of ['first', 'second']) {
    await f.context.fetch('https://gql.twitch.tv/gql', { headers: { 'X-Device-Id': deviceId } });
    assert.equal(active.lastMessage.value, deviceId);
  }
  assert.equal(attempts, 1);
});

test('malformed playback-token bodies reach the original fetch unchanged', async () => {
  const f = fixture();
  execute(f);
  const url = 'https://gql.twitch.tv/gql';
  for (const body of ['{PlaybackAccessToken', '{PlaybackAccessToken picture-by-picture']) {
    const init = { body, headers: {} };
    let result;
    assert.doesNotThrow(() => { result = f.context.fetch(url, init); });
    await result;
    assert.deepEqual(f.fetched.at(-1), [url, init]);
    assert.equal(init.body, body);
  }
});

test('visibility handling tolerates a missing hidden getter and only blocks with a player or worker', () => {
  const f = fixture();
  const listeners = new Map();
  const videos = [];
  class Document {
    get visibilityState() { return 'hidden'; }
    querySelector() { return videos[0] ?? null; }
    getElementsByTagName() { return videos; }
    addEventListener(type, listener) { listeners.set(type, listener); }
  }
  f.context.Document = Document;
  f.context.document = Object.assign(new Document(), { readyState: 'complete' });
  execute(f);
  const onVisibilityChange = listeners.get('visibilitychange');
  let blocked = 0;
  const event = {
    preventDefault() {},
    stopPropagation() {},
    stopImmediatePropagation() { blocked++; },
  };

  onVisibilityChange(event);
  assert.equal(blocked, 0);
  assert.equal(f.context.document.visibilityState, 'hidden');

  const worker = new f.context.Worker('blob:https://www.twitch.tv/active');
  onVisibilityChange(event);
  assert.equal(blocked, 1);
  worker.terminate();
  onVisibilityChange(event);
  assert.equal(blocked, 1);

  videos.push({ paused: false, ended: false });
  assert.doesNotThrow(() => onVisibilityChange(event));
  assert.equal(blocked, 2);
  assert.equal(f.context.document.visibilityState, 'visible');
});

test('intercepted Twitch worker marks ad segments and fetches inert media in place of ads', async () => {
  const page = fixture();
  execute(page);
  new page.context.Worker('blob:https://www.twitch.tv/owned-worker');
  const workerSource = page.createdBlobs[0].parts.join('');
  const requests = [];
  const workerContext = vm.createContext({
    URL,
    Response,
    console: { log() {}, error() {} },
    fetch: async url => {
      requests.push(url);
      return { status: 200, blob: async () => new Blob([]) };
    },
    XMLHttpRequest: class {
      open() {}
      overrideMimeType() {}
      send() { this.responseText = '// inert synthetic Twitch worker'; }
    },
    addEventListener() {},
    postMessage() {},
  });
  workerContext.self = workerContext;
  vm.runInContext(workerSource, workerContext, { timeout: 1000 });

  const sourceQuality = { Resolution: '1920x1080', FrameRate: '60' };
  const ladder = `#EXTM3U
#EXT-X-STREAM-INF:RESOLUTION=640x360,FRAME-RATE=30
https://video-edge.example/360.m3u8
#EXT-X-STREAM-INF:RESOLUTION=1920x1080,FRAME-RATE=60.000
https://video-edge.example/1080.m3u8`;
  assert.equal(
    workerContext.getStreamUrlForResolution(ladder, sourceQuality),
    'https://video-edge.example/1080.m3u8',
  );
  assert.equal(
    workerContext.getStreamUrlForResolution(ladder.split('#EXT-X-STREAM-INF:RESOLUTION=1920x1080')[0], sourceQuality),
    null,
    'must not silently downshift to the 360p candidate',
  );

  const adUrl = 'https://video-edge.example/ad.ts';
  const cleanUrl = 'https://video-edge.example/live.ts';
  const playlist = `#EXTM3U
#EXTINF:5.0,ad
${adUrl}
#EXTINF:5.0,live
${cleanUrl}`;
  const stream = { NumStrippedAdSegments: 0, IsStrippingAdSegments: false };
  const result = workerContext.stripAdSegments(playlist, false, stream);
  assert.equal(result.includes(cleanUrl), true);
  assert.equal(stream.NumStrippedAdSegments, 1);
  assert.equal(stream.IsStrippingAdSegments, true);
  assert.equal(workerContext.AdSegmentCache.has(adUrl), true);
  assert.equal(workerContext.AdSegmentCache.has(cleanUrl), false);

  await workerContext.fetch(adUrl);
  assert.match(requests[0], /^data:video\/mp4;base64,/);
  await workerContext.fetch(cleanUrl);
  assert.equal(requests[1], cleanUrl);

  // Drive the actual HLS switching function with an ad-containing source and
  // a clean alternate-player master playlist at the same rendition.
  const streamUrl = 'https://video-edge.example/1080.m3u8';
  const alternateMaster = `#EXTM3U
#EXT-X-STREAM-INF:RESOLUTION=1920x1080,FRAME-RATE=60
https://video-edge.example/mobile-1080.m3u8`;
  const cleanManifest = `#EXTM3U
#EXTINF:5.0,live
${cleanUrl}`;
  const streamInfo = {
    ChannelName: 'synthetic',
    IsShowingAd: false,
    IsMidroll: false,
    LastPlayerReload: 0,
    Urls: { [streamUrl]: { ...sourceQuality, Codecs: 'avc1' } },
    ModifiedM3U8: null,
    RequestedAds: new Set(),
    BackupEncodingsM3U8Cache: { mobile_feed: alternateMaster },
    ActiveBackupPlayerType: null,
    IsStrippingAdSegments: false,
    NumStrippedAdSegments: 0,
  };
  workerContext.StreamInfosByUrl[streamUrl] = streamInfo;
  const adManifest = playlist.replace('#EXTM3U', '#EXTM3U\n#EXT-X-DATERANGE:ID="ad",CLASS="stitched"');
  const alternateFetches = [];
  const rewritten = await workerContext.processM3U8(streamUrl, adManifest, async url => {
    alternateFetches.push(url);
    return { status: 200, text: async () => cleanManifest };
  });
  assert.equal(rewritten.includes(adUrl), false);
  assert.equal(rewritten.includes(cleanUrl), true);
  assert.equal(streamInfo.ActiveBackupPlayerType, 'mobile_feed');
  assert.deepEqual(alternateFetches, ['https://video-edge.example/mobile-1080.m3u8']);
});

test('bundle carries local MIT attribution and excludes extension/proxy/runtime downloads', () => {
  const license = readFileSync(new URL('./TwitchAdSolutions-LICENSE', import.meta.url), 'utf8');
  assert.match(license, /MIT License/);
  assert.match(twitch, /c51ef2fe8f667f9dc9216eb550924cf0d732ce27/);
  assert.match(twitch, /function processM3U8\(/);
  assert.doesNotMatch(twitch, /chrome\.proxy|chrome\.scripting|chrome\.runtime|importScripts\('https:/);
});
