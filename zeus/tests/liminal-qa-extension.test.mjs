import assert from 'node:assert/strict';
import { createPublicKey } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const root = new URL('../liminal-qa-extension/', import.meta.url);
const manifest = JSON.parse(readFileSync(new URL('manifest.json', root), 'utf8'));

test('native QA extension is MV3 and injects no scripts on YouTube or Twitch', () => {
  assert.equal(manifest.manifest_version, 3);
  // The Windows installer refuses unsigned unpacked folders without a key.
  assert.doesNotThrow(() => createPublicKey({ key: Buffer.from(manifest.key, 'base64'), format: 'der', type: 'spki' }));
  assert.deepEqual(manifest.permissions, ['storage']);
  assert.equal(manifest.background, undefined);
  assert.equal(manifest.declarative_net_request, undefined);
  assert.equal(manifest.content_scripts.length, 3);

  const hosts = [...manifest.host_permissions, ...manifest.content_scripts.flatMap(script => script.matches)];
  assert.ok(hosts.every(host => host.startsWith('https://')));
  assert.ok(hosts.every(host => /^(https:\/\/www\.primevideo\.com\/|https:\/\/www\.amazon\.(co\.jp|com)\/gp\/video\/|https:\/\/zeta-ai\.io\/)/.test(host)));

  for (const entry of manifest.content_scripts) {
    for (const file of entry.js) assert.doesNotThrow(() => readFileSync(new URL(file, root)));
  }
  assert.equal(manifest.content_scripts[0].world, 'MAIN');
  assert.equal(manifest.content_scripts[0].run_at, 'document_start');
});

test('copied Prime sanitizer drops identified ad metadata and preserves unrelated playback fields', () => {
  const source = readFileSync(new URL('lib/prime-sanitize-core.js', root), 'utf8');
  const context = vm.createContext({});
  vm.runInContext(source, context);
  const core = context.__LiminalPrimeSanitizerCore;

  const playback = JSON.parse(JSON.stringify({
    cuepointPlaylist: [{ type: 'ad' }],
    ads: [{ id: 'slot' }],
    playability: { ready: true },
    vodPlaybackUrls: { result: { playbackUrls: { cuepoints: [{ id: 1 }], content: 'stable' } } }
  }));
  assert.equal(core.pruneJson(playback), true);
  assert.equal('cuepointPlaylist' in playback, false);
  assert.equal('ads' in playback, false);
  assert.equal('cuepoints' in playback.vodPlaybackUrls.result.playbackUrls, false);
  assert.equal(playback.vodPlaybackUrls.result.playbackUrls.content, 'stable');
  assert.equal(playback.playability.ready, true);

  const unrelated = { content: 'normal', marker: 1 };
  assert.equal(core.pruneJson(unrelated), false);
  assert.deepEqual(unrelated, { content: 'normal', marker: 1 });
});

test('Zeta adapter tolerates a native callback-only message API and missing storage change event', async () => {
  const received = [];
  const context = vm.createContext({
    chrome: {
      storage: { local: { async get() { return {}; } } },
      runtime: { sendMessage(message) { received.push(message); } }
    },
    location: { hostname: 'zeta-ai.io' },
    document: { documentElement: {}, querySelectorAll() { return []; } },
    window: { addEventListener() {} },
    MutationObserver: class { observe() {} disconnect() {} },
    console: { warn() {} }
  });
  vm.runInContext(readFileSync(new URL('content/shared.js', root), 'utf8'), context);
  await Promise.resolve();
  await Promise.resolve();
  assert.doesNotThrow(() => context.LiminalShared.report('qa-adapter-loaded'));
  assert.doesNotThrow(() => vm.runInContext(readFileSync(new URL('content/zeta.js', root), 'utf8'), context));
  await new Promise(resolve => setImmediate(resolve));
  assert.ok(received.some(entry => entry.type === 'EVENT'));
  assert.ok(received.some(entry => entry.type === 'SERVICE_DIAG_EVENT'));
});
