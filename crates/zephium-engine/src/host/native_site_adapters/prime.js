// Zeus native adaptation of the reviewed Liminal Prime Video sanitizer.
// Source: zeus/liminal-qa-extension/lib/prime-sanitize-core.js,
// content/prime-main.js and content/prime.js; MIT, see LICENSE.
(()=>{
"use strict";
if(globalThis.__LiminalPrimeMainV040)return;
Object.defineProperty(globalThis, "__LiminalPrimeMainV040", { value: true });
// Check the current route for every transformation. Amazon may use SPA
// navigation to leave /gp/video without recreating the document.
const traceMutation=typeof __ztMutation==="function"?__ztMutation:null;
const host=location.hostname.toLowerCase().replace(/\.$/,"");
const IS_PRIME_HOST=host==="www.primevideo.com"||host==="primevideo.com";
const IS_AMAZON_HOST=/^www\.amazon\.(com|co\.jp|co\.uk|de|fr|it|es|ca|com\.au|in|com\.br|com\.mx|nl|se|pl|sg)$/.test(host);
function isPrimeRoute(){
 try {
  if(window.top!==window||location.protocol!=="https:")return false;
  const path=location.pathname;
  return IS_PRIME_HOST||(IS_AMAZON_HOST&&(path==="/gp/video"||path.startsWith("/gp/video/")));
 }catch{return false;}
}
// Original, dependency-free Prime ad metadata sanitizer.
// Classic script by design: it is injected before content/prime-main.js in MAIN world.
const sanitizer=(()=>{
 "use strict";


 const own=(obj,key)=>Object.prototype.hasOwnProperty.call(obj,key);
 const isObject=value=>value!==null&&typeof value==="object";
 const nativeJsonParse=JSON.parse.bind(JSON);
 const nativeJsonStringify=JSON.stringify.bind(JSON);

 function pruneJson(root){
  if(!isObject(root))return false;
  let changed=false;
  if(own(root,"cuepointPlaylist")){
   delete root.cuepointPlaylist;
   traceMutation?.("prime","cuepointPlaylist","prune","own property","absent");
   changed=true;
  }
  if(own(root,"ads")){
   delete root.ads;
   traceMutation?.("prime","ads","prune","own property","absent");
   changed=true;
  }

  const vod=root?.vodPlaybackUrls?.result?.playbackUrls;
  if(isObject(vod)&&own(vod,"cuepoints")){
   delete vod.cuepoints;
   traceMutation?.("prime","vodPlaybackUrls.result.playbackUrls.cuepoints","prune","own property","absent");
   changed=true;
  }

  const listed=root?.vodPlaylistedPlaybackUrls?.result?.playbackUrls;
  if(isObject(listed)){
   for(const key of ["pauseBehavior","pauseAdsResolution"]){
    if(own(listed,key)){
     delete listed[key];
     traceMutation?.("prime","vodPlaylistedPlaybackUrls.result.playbackUrls."+key,"prune","own property","absent");
     changed=true;
    }
   }
   if(Array.isArray(listed.intraTitlePlaylist)){
    const before=listed.intraTitlePlaylist.length;
    listed.intraTitlePlaylist=listed.intraTitlePlaylist.filter(item=>!(isObject(item)&&own(item,"shouldShowOnScrubBar")));
    if(listed.intraTitlePlaylist.length!==before){
     traceMutation?.("prime","intraTitlePlaylist","prune","array length "+before,"array length "+listed.intraTitlePlaylist.length);
     changed=true;
    }
   }
  }
  return changed;
 }

 function pruneXmlDocument(doc){
  const root=doc?.documentElement;
  if(!root||String(root.localName||root.nodeName).toLowerCase()!=="mpd")return false;
  const periods=[...doc.getElementsByTagNameNS("*","Period")];
  const adPeriods=[];
  for(const period of periods){
   let ad=false;
   for(const node of period.getElementsByTagNameNS("*","*")){
    const value=node.getAttribute?.("value");
    if(value==="Ad"||value==="Draper"){ad=true;break;}
    if(String(node.localName||node.nodeName).toLowerCase()==="baseurl"&&
       String(node.textContent||"").includes("/interstitial/")){ad=true;break;}
   }
   if(ad)adPeriods.push(period);
  }
  if(!adPeriods.length)return false;
  for(const period of adPeriods)period.remove();
  root.removeAttribute("mediaPresentationDuration");
  for(const period of [...doc.getElementsByTagNameNS("*","Period")])period.removeAttribute("start");
  traceMutation?.("prime","MPD.Period","prune","node count "+periods.length,"node count "+(periods.length-adPeriods.length));
  return true;
 }

 function sanitizeText(text){
  if(typeof text!=="string"||text.length<16)return {text,changed:false,kind:null};
  const trimmed=text.trimStart();
  // Escaped JSON keys can decode to one of the metadata keys below.
  if((trimmed.startsWith("{")||trimmed.startsWith("["))&&
     /cuepoint|"ads"|pauseBehavior|pauseAdsResolution|shouldShowOnScrubBar|\\u/.test(text)){
   try{
    const parsed=nativeJsonParse(text);
    if(pruneJson(parsed))return {text:nativeJsonStringify(parsed),changed:true,kind:"json"};
   }catch{}
  }
  if(text.includes("<MPD")&&(text.includes('value="Ad"')||text.includes('value="Draper"')||text.includes("/interstitial/"))&&
     typeof DOMParser==="function"&&typeof XMLSerializer==="function"){
   try{
    const doc=new DOMParser().parseFromString(text,"application/xml");
    if(pruneXmlDocument(doc))return {text:new XMLSerializer().serializeToString(doc),changed:true,kind:"mpd"};
   }catch{}
  }
  return {text,changed:false,kind:null};
 }

 return Object.freeze({pruneJson,pruneXmlDocument,sanitizeText});
})();

// Prime v0.4 correction: MAIN-world hooks modeled on the behavior needed by
// contemporary community filters, but implemented locally and independently.
(()=>{
 const core=sanitizer;
 if(!core)return;


 const emit=kind=>{
  try{window.dispatchEvent(new CustomEvent("liminal-prime-sanitized",{detail:{kind}}));}catch{}
 };

 const nativeParse=JSON.parse;
 JSON.parse=new Proxy(nativeParse,{
  apply(target,thisArg,args){
   const value=Reflect.apply(target,thisArg,args);
   if(isPrimeRoute()&&core.pruneJson(value))emit("json");
   return value;
  }
 });

 if(typeof Response==="function"){
  const nativeJson=Response.prototype.json;
  const nativeText=Response.prototype.text;
  if(typeof nativeJson==="function"){
   Response.prototype.json=async function(...args){
    const value=await Reflect.apply(nativeJson,this,args);
    if(isPrimeRoute()&&core.pruneJson(value))emit("json");
    return value;
   };
  }
  if(typeof nativeText==="function"){
   Response.prototype.text=async function(...args){
    const text=await Reflect.apply(nativeText,this,args);
    const out=isPrimeRoute()?core.sanitizeText(text):{text,changed:false};
    if(out.changed)emit(out.kind);
    return out.text;
   };
  }
 }

 if(typeof DOMParser==="function"){
  const NativeDOMParser=DOMParser;
  globalThis.DOMParser=class extends NativeDOMParser{
   parseFromString(text,type){
    const doc=super.parseFromString(text,type);
    if(isPrimeRoute()&&core.pruneXmlDocument(doc))emit("mpd");
    return doc;
   }
  };
 }

 if(typeof XMLHttpRequest==="function"){
  const NativeXHR=XMLHttpRequest;
  const xhrCache=new WeakMap();
  function sanitizeResponse(xhr,value){
   if(!isPrimeRoute())return value;
   const entry=xhrCache.get(xhr);
   if(entry&&entry.raw===value)return entry.sanitized;

   let sanitized=value;
   let kind;
   if(isPrimeJsonResponse(xhr,value)&&core.pruneJson(value))kind="json";
   if(value&&typeof value==="object"&&value.documentElement&&core.pruneXmlDocument(value))kind="mpd";
   if(typeof value==="string"){
    const out=core.sanitizeText(value);
    sanitized=out.text;
    if(out.changed)kind=out.kind;
   }
   xhrCache.set(xhr,{raw:value,sanitized});
   if(kind)emit(kind);
   return sanitized;
  }
  globalThis.XMLHttpRequest=class extends NativeXHR{
   open(...args){
    xhrCache.delete(this);
    return super.open(...args);
   }
   get response(){
    return sanitizeResponse(this,super.response);
   }
   get responseText(){
    return sanitizeResponse(this,super.responseText);
   }
  };
 }

 function isPrimeJsonResponse(xhr,value){
  return xhr?.responseType==="json"&&value!==null&&typeof value==="object";
 }
})();

// Reviewed Prime DOM fallback; only clicks visible explicit Skip Ad controls.
(()=>{
"use strict";
if(!isPrimeRoute()&&typeof __qaRecord==="function"){
 __qaRecord({scriptlet:"prime",phase:"invoked",status:"not_executed",
  reason:"host_or_route_guard",target:"skip_ad_observer"});
}
if(typeof MutationObserver!=="function"||typeof requestAnimationFrame!=="function")return;
const BUTTONS=[
 'button[data-testid="skip-ad-button"]',
 'button[aria-label="Skip Ad"]',
 'button[aria-label="Skip Ads"]',
 'button[aria-label="広告をスキップ"]'
];
const SKIP_SEL=BUTTONS.join(",");
const PLAYER_SEL=".webPlayerContainer, .dv-web-player, .atvwebplayersdk-player-container";
let lastSkip=0;
let frame=null;
let cooldown=null;
let observing=false;
function tick(){
 frame=null;
 if(!isPrimeRoute())return;
 const now=Date.now();
 const remaining=1800-(now-lastSkip);
 if(remaining>0){
  cooldown=setTimeout(()=>{
   cooldown=null;
   schedule();
  },remaining);
  return;
 }
 const button=document.querySelector(SKIP_SEL)
   ||[...(document.querySelector(PLAYER_SEL)||document).querySelectorAll("button")].find(b=>
      /^(広告をスキップ|skip\s+ads?)$/i.test((b.getAttribute("aria-label")||b.textContent||"").trim()));
 if(button&&button.getClientRects?.().length>0){
  button.click();lastSkip=now;
 }
}
function schedule(){
 if(frame===null&&cooldown===null&&observing)frame=requestAnimationFrame(tick);
}
const observer=new MutationObserver(schedule);
function stop(){
 if(!observing)return;
 observing=false;
 observer.disconnect();
 if(frame!==null)cancelAnimationFrame(frame);
 if(cooldown!==null)clearTimeout(cooldown);
 frame=null;
 cooldown=null;
}
function syncRoute(){
 if(!isPrimeRoute()){
  stop();
 }else if(!observing){
  observer.observe(document,{subtree:true,childList:true,characterData:true,attributes:true,
   attributeFilter:["aria-label","data-testid","class","style","hidden","disabled"]});
  observing=true;
  schedule();
 }
}
if(IS_AMAZON_HOST){
 // Navigation API also reports pushState and replaceState.
 window.navigation?.addEventListener("currententrychange",syncRoute);
}
window.addEventListener("pageshow",syncRoute);
window.addEventListener("pagehide",stop);
syncRoute();
})();
})();
