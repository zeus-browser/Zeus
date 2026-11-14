(()=>{"use strict";
if(globalThis.LiminalShared)return;
const KEY="liminalSettings",callbacks=new Set();
let current=null;
function normalized(s){
  const m={cosmetic:true,youtube:true,youtubeAccelerate:false,twitch:true,prime:true,spotify:true,zeta:true,...s?.modules};
  return {globalEnabled:s?.globalEnabled!==false,disabledSites:Array.isArray(s?.disabledSites)?s.disabledSites:[],modules:m};
}
function notify(){for(const fn of callbacks){try{fn(current)}catch(e){console.warn("[Liminal] adapter update",e);}}}
async function load(){
  try{const s=await chrome.storage.local.get(KEY);current=normalized(s?.[KEY]);notify();}
  catch(e){console.warn("[Liminal] settings unavailable",e);current=normalized({});notify();}
}
// Zeus WebView2 compatibility: this event may be absent in a limited runtime.
chrome.storage?.onChanged?.addListener?.((changes,area)=>{if(area==="local"&&changes[KEY]){current=normalized(changes[KEY].newValue);notify();}});
globalThis.LiminalShared={
  subscribe(fn){callbacks.add(fn);if(current)fn(current);return()=>callbacks.delete(fn)},
  enabled(settings,module){
    const host=location.hostname.toLowerCase();
    return settings.globalEnabled&&Boolean(settings.modules[module])&&!settings.disabledSites.some(d=>host===d||host.endsWith("."+d));
  },
  // A callback-only native runtime can return void instead of a Promise.
  report(event){try{chrome.runtime?.sendMessage?.({type:"EVENT",event})?.catch?.(()=>{});}catch{}}
};
void load();
})();
