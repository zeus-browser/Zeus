import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { createHash } from 'node:crypto';

const root = process.cwd();
const src = name => readFileSync(resolve(root, '..', 'extension', 'content', name), 'utf8');
const out = name => resolve(root, 'crates', 'zephium-engine', 'src', 'host', 'native_site_adapters', name);
const hash = source => createHash('sha256').update(source).digest('hex');
// A byte-for-byte licensed source can contain whitespace-only lines. The
// generated, checked-in Rust string must also satisfy `git diff --check`.
const withoutTrailingWhitespace = source => source.replace(/[ \t]+$/gm, '');
function replaceOne(source, before, after) {
  const count = source.split(before).length - 1;
  if (count !== 1) throw Error('Unexpected Liminal source count: ' + count + ' for ' + before);
  return source.replace(before, after);
}
function noChrome(source) {
  return replaceOne(source, 'chrome.runtime.sendMessage(payload).catch(()=>{});', 'void payload;');
}
const abemaSource = src('abema-vod.js');
const abemaWatch = src('route-watcher-main.js');
// Original watcher is retained with the Liminal singleton marker removed:
// this binary must own its route listener regardless of any extension state.
const watcher = abemaWatch
  .replace('if(globalThis.__LiminalRouteWatcherV080)return;', '')
  .replace('Object.defineProperty(globalThis,"__LiminalRouteWatcherV080",{value:true});', '');
const abemaPrelude = [
  '// Native compilation of reviewed Liminal content/abema-vod.js and route-watcher-main.js.',
  '// Liminal Shield MIT license: see LICENSE in this directory.',
  '// Original SHA256 abema-vod.js: ' + hash(abemaSource),
  '// Original SHA256 route-watcher-main.js: ' + hash(abemaWatch),
  '(()=>{ "use strict";',
  'function zeusSite(){try {',
  ' if(window.top!==window||location.protocol!=="https:")return false;',
  ' const host=location.hostname.toLowerCase().replace(/\\.$/,"");',
  ' return host==="abema.tv"||host.endsWith(".abema.tv");',
  '}catch{return false;}}',
  'if(!zeusSite())return;',
  // This is the site-scoped replacement of MV3 background settings. Browser
  // enable/disable and paused-site policy already wrapped this entire source.
  'const LiminalShared={subscribe:fn=>fn({}),enabled:()=>zeusSite(),report:()=>{}};',
  watcher,
].join('\n');
writeFileSync(out('abema.js'), withoutTrailingWhitespace(abemaPrelude + '\n' + noChrome(abemaSource) + '\n})();\n'));

const mainOriginal = src('tver-main.js');
const isolatedOriginal = src('tver.js');
let main = mainOriginal;
// The Liminal IMA gate normally waits for a resume/completed callback. If an
// SDK stops delivering those callbacks, fail open after a bounded hold.
main = replaceOne(main, 'const ALL_ADS_FALLBACK_MS=720;',
  'const ALL_ADS_FALLBACK_MS=720;\n const BREAK_MAX_MS=1700;');
main = replaceOne(main, 'gateOn();emit("tver_break_owned");emit("tver_break_guard_created");',
  'breakToken.deadlineTimer=setTimeout(()=>closeBreak("fallback"),BREAK_MAX_MS);\n   gateOn();emit("tver_break_owned");emit("tver_break_guard_created");');
main = replaceOne(main, 'cancelRelease(token);token.open=false;',
  'cancelRelease(token);clearTimer(token.deadlineTimer);token.deadlineTimer=null;token.open=false;');
main = replaceOne(main,
  'if(breakToken){cancelRelease(breakToken);breakToken.open=false;breakToken=null;}',
  'if(breakToken){cancelRelease(breakToken);clearTimer(breakToken.deadlineTimer);breakToken.open=false;breakToken=null;}');
main = replaceOne(main, 'if(!active||!manager)return false;', 'if(!active||!zeusPlaybackRoute()||!manager)return false;');
main = replaceOne(main, 'if(!active||!manager)return null;', 'if(!active||!zeusPlaybackRoute()||!manager)return null;');
main = replaceOne(main, 'if(!active)return Reflect.apply(nativeStart,this,args);',
  'if(!active||!zeusPlaybackRoute())return Reflect.apply(nativeStart,this,args);');
main = replaceOne(main, 'if(!active||detail?.action!=="finish-active")return;',
  'if(!active||!zeusPlaybackRoute()||detail?.action!=="finish-active")return;');
const tverPrelude = [
  '// Native compilation of reviewed Liminal content/tver-main.js and content/tver.js.',
  '// Liminal Shield MIT license: see LICENSE in this directory.',
  '// Original SHA256 tver-main.js: ' + hash(mainOriginal),
  '// Original SHA256 tver.js: ' + hash(isolatedOriginal),
  '(()=>{ "use strict";',
  'function zeusSite(){try {',
  ' return window.top===window&&location.protocol==="https:"&&',
  ' location.hostname.toLowerCase().replace(/\\.$/,"")==="tver.jp";',
  '}catch{return false;}}',
  'function zeusPlaybackRoute(){return zeusSite()&&!/^\\/live(?:\\/|$)/.test(location.pathname);}',
  'if(!zeusSite())return;',
  'const LiminalShared={subscribe:fn=>fn({}),enabled:()=>zeusSite(),report:()=>{}};',
].join('\n');
const tverFooter = [
  '// Route transitions must also disable the MAIN-world IMA hook on TVer Live.',
  'function onRoute(){try {window.dispatchEvent(new CustomEvent("liminal-tver-config",',
  ' {detail:JSON.stringify({enabled:zeusPlaybackRoute()})}));}catch{}}',
  'try{const push=history.pushState,replace=history.replaceState;',
  ' if(typeof push==="function")history.pushState=function(){',
  '  const out=Reflect.apply(push,this,arguments);onRoute();return out;};',
  ' if(typeof replace==="function")history.replaceState=function(){',
  '  const out=Reflect.apply(replace,this,arguments);onRoute();return out;};',
  '}catch{}',
  'window.addEventListener("popstate",onRoute);window.addEventListener("hashchange",onRoute);',
  'onRoute();',
  '})();',
].join('\n');
writeFileSync(out('tver.js'), withoutTrailingWhitespace(tverPrelude + '\n' + main + '\n' +
  noChrome(isolatedOriginal) + '\n' + tverFooter + '\n'));
