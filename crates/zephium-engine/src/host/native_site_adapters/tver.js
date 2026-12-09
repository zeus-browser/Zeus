// Native compilation of reviewed Liminal content/tver-main.js and content/tver.js.
// Liminal Shield MIT license: see LICENSE in this directory.
// Original SHA256 tver-main.js: cd3e43b1c6b49ec932e3c03e60ec450ab6caa0cfd59855e30aebc4df52cbf5f2
// Original SHA256 tver.js: 7b1b02a9ff33bf26bbef1f439d5ac4dcdb462da62f67a0f7adcd20da6b9a2879
(()=>{ "use strict";
function zeusSite(){try {
 return window.top===window&&location.protocol==="https:"&&
 location.hostname.toLowerCase().replace(/\.$/,"")==="tver.jp";
}catch{return false;}}
function zeusPlaybackRoute(){return zeusSite()&&!/^\/live(?:\/|$)/.test(location.pathname);}
if(!zeusSite())return;
const METRICS_HOST="tver-metrics.streaks.jp";
function isMetricsUrl(input){
 try{return new URL(input?.url??input,document.baseURI||location.href).hostname===METRICS_HOST;}
 catch{return false;}
}
function installMetricsHooks(){
 const nativeFetch=window.fetch;
 if(typeof nativeFetch==="function"){
  window.fetch=function(input){
   if(!isMetricsUrl(input))return Reflect.apply(nativeFetch,this,arguments);
   return Promise.resolve(new Response("{}",{status:200,headers:{"Content-Type":"application/json"}}));
  };
 }
 const proto=window.XMLHttpRequest?.prototype;
 if(!proto)return;
 const nativeOpen=proto.open,nativeSend=proto.send;
 const requests=new WeakMap();
 const response={status:200,readyState:4,responseText:"{}",response:"{}"};
 proto.open=function(method,url){
  const previous=requests.get(this);
  if(previous?.complete){
   for(const key of Object.keys(response))delete this[key];
  }
  requests.delete(this);
  const request=isMetricsUrl(url)?{sent:false,complete:false}:null;
  if(request)requests.set(this,request);
  try{return Reflect.apply(nativeOpen,this,arguments);}
  catch(error){if(requests.get(this)===request)requests.delete(this);throw error;}
 };
 proto.send=function(){
  const request=requests.get(this);
  if(!request)return Reflect.apply(nativeSend,this,arguments);
  if(request.sent||this.readyState!==1)throw new DOMException("Request is not open for sending","InvalidStateError");
  request.sent=true;
  queueMicrotask(()=>{
   if(requests.get(this)!==request||this.readyState!==1)return;
   for(const [key,value] of Object.entries(response)){
    Object.defineProperty(this,key,{value,configurable:true});
   }
   request.complete=true;
   for(const type of ["readystatechange","load","loadend"]){
    if(requests.get(this)!==request)break;
    this.dispatchEvent(type==="readystatechange"?new Event(type):new ProgressEvent(type));
   }
  });
 };
}
installMetricsHooks();
function zeusVodRoute(){return /^\/episodes\/[^/]+/.test(location.pathname);}
const ANTI_FLICKER_STYLE="zeus-tver-antiflicker";
function ensureAntiFlickerStyle(){
 if(!zeusPlaybackRoute())return;
 const root=document.documentElement;
 if(!root||document.getElementById(ANTI_FLICKER_STYLE))return;
 const style=document.createElement("style");
 style.id=ANTI_FLICKER_STYLE;
 style.textContent='html[data-liminal-tver-gate="main"] :is(iframe[src*="imasdk.googleapis.com"],.ima-ad-container,[class*="ima-ad"])'+
  '{visibility:hidden!important;opacity:0!important;pointer-events:none!important}';
 root.append(style);
}
if(!document.documentElement&&typeof MutationObserver==="function"){
 const rootObserver=new MutationObserver(()=>{
  if(!document.documentElement)return;
  rootObserver.disconnect();
  ensureAntiFlickerStyle();
 });
 rootObserver.observe(document,{childList:true});
}
ensureAntiFlickerStyle();
const LiminalShared={subscribe:fn=>fn({}),enabled:()=>zeusSite()};
// TVer v0.7.12 MAIN-world Google IMA lifecycle adapter.
// IMA ownership remains unchanged; the isolated adapter now also handles the
// evidence-backed direct short-media lane observed outside AdsManager.
// One break token gets one synthetic completion. Re-entry while that token is
// open is suppressed instead of repeatedly stop/start-flapping the site state.
(()=>{
 "use strict";
 if(globalThis.__LiminalTverMainV0712)return;
 Object.defineProperty(globalThis,"__LiminalTverMainV0712",{value:true});

 const EVENT="liminal-tver-main";
 const CONTROL="liminal-tver-control";
 const PATCHED_LOADER=Symbol.for("liminal.tver.adsLoader.addEventListener");
 const loadedEvents=new WeakSet();
 const INSTRUMENTED=new WeakSet();
 const CAPTURED=new Set();
 const RESUME_STABLE_MS=180;
 const ALL_ADS_FALLBACK_MS=720;
 const BREAK_MAX_MS=1700;
 const PATCH_WINDOW_MS=5000;
 let active=true,timer=null,patchRoute=null,breakToken=null;

 const emit=(event,extra={})=>{
  try{window.dispatchEvent(new CustomEvent(EVENT,{detail:JSON.stringify({event,...extra})}));}catch{}
 };
 function eventType(name){
  try{return globalThis.google?.ima?.AdEvent?.Type?.[name]||name.toLowerCase();}catch{return name.toLowerCase();}
 }
 function clearTimer(value){
  if(value===null||value===undefined)return;
  try{clearTimeout(value);}catch{}
 }
 function cancelRelease(token){
  if(!token)return;
  clearTimer(token.resumeTimer);clearTimer(token.fallbackTimer);
  token.resumeTimer=null;token.fallbackTimer=null;
 }
 function gateOn(){
  try{
   ensureAntiFlickerStyle();
   const root=document.documentElement;
   if(!root||root.getAttribute("data-liminal-tver-gate")==="main")return;
   root.setAttribute("data-liminal-tver-gate","main");
   if(typeof __ztMutation==="function")__ztMutation("tver","data-liminal-tver-gate","gate_on","off","main");
   emit("tver_gate_on");
  }catch{}
 }
 function gateOff(){
  try{
   if(document.documentElement?.getAttribute("data-liminal-tver-gate")!=="main")return;
   document.documentElement?.removeAttribute("data-liminal-tver-gate");
   if(typeof __ztMutation==="function")__ztMutation("tver","data-liminal-tver-gate","gate_off","main","off");
   emit("tver_gate_off");
  }catch{}
 }
 function silence(manager){
  if(!active||!zeusPlaybackRoute()||!manager)return false;
  try{
   if(typeof manager.setVolume==="function"){
    manager.setVolume(0);emit("tver_manager_volume_zero");return true;
   }
  }catch{}
  return false;
 }
 function acquireBreak(manager){
  if(!active||!zeusPlaybackRoute()||!manager)return null;
  if(!breakToken?.open){
   const token=breakToken={
    open:true,completed:false,owner:manager,
    managers:new Set(),resumeTimer:null,fallbackTimer:null
   };
   gateOn();
   if(token!==breakToken)return null;
   token.deadlineTimer=setTimeout(()=>closeBreak("fallback"),BREAK_MAX_MS);
   emit("tver_break_owned");emit("tver_break_guard_created");
  }
  cancelRelease(breakToken);
  breakToken.managers.add(manager);
  silence(manager);
  return breakToken;
 }
 function syntheticComplete(manager,token=acquireBreak(manager)){
  if(!token?.open||token!==breakToken)return false;
  if(token.completed){
   emit("tver_reentry_suppressed");
   return false;
  }
  token.completed=true;token.owner=manager;
  let touched=false;
  try{
   if(typeof manager.skip==="function"){
    manager.skip();touched=true;
    if(typeof __ztMutation==="function")__ztMutation("tver","ima.AdsManager","ima_skip","active","skipped");
    emit("tver_ima_skip");
   }
  }catch{}
  try{
   if(typeof manager.stop==="function"){manager.stop();touched=true;emit("tver_ima_stop");}
   else if(typeof manager.destroy==="function"){manager.destroy();touched=true;emit("tver_ima_stop");}
  }catch{}
  emit("tver_synthetic_complete");
  if(touched)emit("tver_controller_finish");
  return touched;
 }
 function closeBreak(reason){
  const token=breakToken;
  if(!token?.open)return;
  cancelRelease(token);clearTimer(token.deadlineTimer);token.deadlineTimer=null;token.open=false;
  gateOff();
  breakToken=null;
  if(reason==="content")emit("tver_content_resume");
  else emit("tver_break_fallback_release");
 }
 function scheduleRelease(delay,reason){
  const token=breakToken;if(!token?.open)return;
  cancelRelease(token);
  const key=reason==="content"?"resumeTimer":"fallbackTimer";
  token[key]=setTimeout(()=>{
   if(token!==breakToken||!token.open)return;
   token[key]=null;closeBreak(reason);
  },delay);
 }
 function onAdSignal(manager){
  const token=acquireBreak(manager);if(!token)return;
  if(token.completed){emit("tver_reentry_suppressed");return;}
  syntheticComplete(manager,token);
 }
 function instrument(manager){
  if(!manager||typeof manager!=="object"&&typeof manager!=="function")return manager;
  CAPTURED.add(manager);
  if(INSTRUMENTED.has(manager))return manager;
  INSTRUMENTED.add(manager);emit("tver_ima_manager_captured");
  if(typeof manager.addEventListener==="function"){
   try{manager.addEventListener(eventType("CONTENT_PAUSE_REQUESTED"),()=>{onAdSignal(manager);},false);}catch{}
   try{manager.addEventListener(eventType("STARTED"),()=>{onAdSignal(manager);},false);}catch{}
   try{manager.addEventListener(eventType("SKIPPABLE_STATE_CHANGED"),()=>{onAdSignal(manager);},false);}catch{}
   try{manager.addEventListener(eventType("CONTENT_RESUME_REQUESTED"),()=>{scheduleRelease(RESUME_STABLE_MS,"content");},false);}catch{}
   try{manager.addEventListener(eventType("ALL_ADS_COMPLETED"),()=>{scheduleRelease(ALL_ADS_FALLBACK_MS,"fallback");},false);}catch{}
  }
  return manager;
 }
 function patchManager(manager){
  if(!manager||INSTRUMENTED.has(manager))return manager;
  instrument(manager);
  const resume=eventType("CONTENT_RESUME_REQUESTED");
  const completed=eventType("ALL_ADS_COMPLETED");
  const listeners=new Map([[resume,new Map()],[completed,new Map()]]);
  const add=manager.addEventListener,remove=manager.removeEventListener;
  manager.addEventListener=function(type,listener,capture,scope){
   const result=Reflect.apply(add,this,arguments);
   if(typeof listener==="function")listeners.get(type)?.set(listener,scope);
   return result;
  };
  if(typeof remove==="function"){
   manager.removeEventListener=function(type,listener){
    const result=Reflect.apply(remove,this,arguments);
    listeners.get(type)?.delete(listener);
    return result;
   };
  }
  let scheduled=false,destroyed=false;
  for(const method of ["init","start","destroy","resize","getCuePoints"]){
   const native=manager[method];
   manager[method]=function(){
    if(method==="destroy")destroyed=true;
    if(!active||!zeusVodRoute())return native?.apply(this,arguments);
    if(method==="getCuePoints")return [];
    if(method==="destroy")return native?.apply(this,arguments);
    if(method==="resize"||scheduled||destroyed)return;
    scheduled=true;
    queueMicrotask(()=>{
     if(destroyed||!active||!zeusVodRoute())return;
     for(const [type,registered] of listeners){
      const event={type,getAd:()=>null,getAdData:()=>({})};
      for(const [listener,scope] of [...registered]){
       try{listener.call(scope??manager,event);}catch{}
      }
     }
     emit("tver_synthetic_complete");
    });
   };
  }
  return manager;
 }
 function patchLoader(){
  const ima=globalThis.google?.ima;
  const proto=ima?.AdsLoader?.prototype;
  const add=proto?.addEventListener;
  if(typeof add!=="function")return false;
  if(add[PATCHED_LOADER])return true;
  const remove=proto.removeEventListener;
  const wrappers=new WeakMap();
  function isLoaded(type){
   return type==="adsManagerLoaded"||type===(ima.AdsManagerLoadedEvent?.Type?.ADS_MANAGER_LOADED??"adsManagerLoaded");
  }
  function addListener(type,listener,...args){
   if(!isLoaded(type)||typeof listener!=="function")return Reflect.apply(add,this,arguments);
   let wrapped=wrappers.get(listener);
   if(!wrapped){
    wrapped=function(event){
     const nativeGet=event?.getAdsManager;
     if(typeof nativeGet==="function"&&!loadedEvents.has(event)){
      event.getAdsManager=function(){
       const manager=Reflect.apply(nativeGet,this,arguments);
       return active&&zeusVodRoute()?patchManager(manager):manager;
      };
      loadedEvents.add(event);
     }
     return Reflect.apply(listener,this,arguments);
    };
    wrappers.set(listener,wrapped);
   }
   return Reflect.apply(add,this,[type,wrapped,...args]);
  }
  Object.defineProperty(addListener,PATCHED_LOADER,{value:true});
  if(typeof remove==="function"){
   proto.removeEventListener=function(type,listener,...args){
    return Reflect.apply(remove,this,[type,isLoaded(type)?wrappers.get(listener)??listener:listener,...args]);
   };
  }
  proto.addEventListener=addListener;
  return true;
 }
 function stopPatching(){
  if(timer!==null)clearInterval(timer);
  timer=null;
 }
 function updatePatching(){
  const route=active&&zeusVodRoute()?location.pathname:null;
  if(route===patchRoute)return;
  stopPatching();
  patchRoute=route;
  if(!route||patchLoader())return;
  const deadline=Date.now()+PATCH_WINDOW_MS;
  const handle=setInterval(()=>{
   if(timer!==handle)return;
   if(Date.now()>=deadline||!active||location.pathname!==route||patchLoader())stopPatching();
  },100);
  timer=handle;
 }
 function disable(){
  if(breakToken){cancelRelease(breakToken);clearTimer(breakToken.deadlineTimer);breakToken.open=false;breakToken=null;}
  gateOff();
 }
 try{
  window.addEventListener("liminal-tver-config",event=>{
   let detail=event?.detail;
   if(typeof detail==="string"){try{detail=JSON.parse(detail);}catch{return;}}
   if(typeof detail?.enabled==="boolean"){active=detail.enabled;if(!active)disable();updatePatching();}
  });
  window.addEventListener(CONTROL,event=>{
   let detail=event?.detail;
   if(typeof detail==="string"){try{detail=JSON.parse(detail);}catch{return;}}
   if(!active||!zeusPlaybackRoute()||detail?.action!=="finish-active")return;
   if(breakToken?.open){
    if(breakToken.completed){emit("tver_reentry_suppressed");return;}
    syntheticComplete(breakToken.owner||[...breakToken.managers][0]);
    return;
   }
   const manager=[...CAPTURED][0];
   if(manager)syntheticComplete(manager);
  });
 }catch{}
 updatePatching();
 try{window.addEventListener("pagehide",()=>{stopPatching();disable();CAPTURED.clear();},{once:true});}catch{}
})();

(()=>{"use strict";
// TVer v0.7.7 isolated-world guard. v0.7.6 trace showed a second delivery
// lane where 15/30s media can replace long-form content without IMA ownership.
// MAIN owns a break with data-liminal-tver-gate="main". The fallback may use
// "fallback", but it is never allowed to clear a MAIN-owned gate.
const FAST_RATE=16,TICK_MS=50,IDLE_MS=1000,MAIN_EVENT="liminal-tver-main",CONTROL_EVENT="liminal-tver-control";
const MAIN_EVENTS=new Set([
 "tver_gate_on","tver_pre_mask","tver_content_resume","tver_break_fallback_release"
]);
const SKIP_TEXT=/(広告をスキップ|スキップ|skip(?:\s+ad)?)/i;
const AD_TEXT=/(広告(?:終了まで|再生中|をスキップ)?|CM(?:中|再生中)?|スポンサー|advertisement)/i;
const PR_TEXT=/^\s*PR\s*$/i;
const TIMER_TEXT=/\b\d{1,2}:\d{2}\s*\/\s*\d{1,2}:\d{2}\b/;
const AD_SELECTORS=".ima-ad-container,[class*='ima-ad' i],[data-testid*='ad' i],[aria-label*='広告'],[aria-label*='skip' i]";
const SCAN_SELECTOR="div,span,p,button,time,small,strong,b,label,[role='button'],[aria-label]";
const MAX_SCAN=800,MASK_ID="liminal-tver-v077-mask",STYLE_ID="liminal-tver-v077-gate-style";
const DIRECT_SHORT_MAX=90,DIRECT_BASELINE_MS=12000,DIRECT_HOLD_MS=1600,DIRECT_STABLE_MS=250,DIRECT_CONSUMED_MS=2500;
let latest=null,timer=null,adActive=false,owned=null,skipState=null;
let controllerRequested=false,mask=null,maskOpen=false,tickDelay=0;
let baselineAudio=null,recoveryTimer=null;
let directBaseline=null,directActive=false,directStableSince=0,directLastInterceptAt=0,directCandidateVideo=null,directCandidateToken="",directConsumed=null;

function rect(el){
 try{const r=el?.getBoundingClientRect?.();return r&&Number.isFinite(r.width)&&Number.isFinite(r.height)?r:null;}catch{return null;}
}
function visible(el){
 if(!el||el.hidden||el.getAttribute?.("aria-hidden")==="true")return false;
 const r=rect(el);return !!r&&r.width>1&&r.height>1;
}
function activeVideo(){
 let best=null,bestArea=0;
 for(const video of document.querySelectorAll?.("video")||[]){
  const r=rect(video);if(!r||r.width<80||r.height<45)continue;
  let style=null;try{style=typeof getComputedStyle==="function"?getComputedStyle(video):null;}catch{}
  if(style&&(style.display==="none"||Number(style.opacity)===0||(style.visibility==="hidden"&&!gateIsOn())))continue;
  const area=r.width*r.height;if(area>bestArea){bestArea=area;best=video;}
 }
 return best;
}
function allVideos(){try{return [...(document.querySelectorAll?.("video")||[])];}catch{return [];}}
function longVideo(video){const d=Number(video?.duration);return !!video&&Number.isFinite(d)&&d>=300;}
function mediaToken(video){try{return String(video?.currentSrc||video?.src||"");}catch{return "";}}
function directConsumedMatch(video){
 if(!directConsumed)return false;
 if(Date.now()>directConsumed.until){directConsumed=null;return false;}
 const token=mediaToken(video);
 return directConsumed.video===video&&(!directConsumed.token||!token||directConsumed.token===token);
}
function rememberDirectBaseline(video){
 if(!longVideo(video))return false;
 directBaseline={video,at:Date.now(),muted:video.muted===true,volume:Number.isFinite(Number(video.volume))?Number(video.volume):null,rate:Number.isFinite(Number(video.playbackRate))?Number(video.playbackRate):1,visibility:String(video.style?.visibility||"")};
 return true;
}
function directShortEvidence(video){
 if(!video||gateOwner()==="main")return null;
 if(directConsumedMatch(video))return null;
 const d=Number(video.duration);if(!Number.isFinite(d)||d<=0||d>DIRECT_SHORT_MAX)return null;
 const sibling=allVideos().find(v=>v!==video&&longVideo(v));
 const baselineFresh=!!directBaseline&&Date.now()-directBaseline.at<=DIRECT_BASELINE_MS&&directBaseline.video!==video&&directBaseline.video?.isConnected!==false;
 if(!sibling&&!baselineFresh)return null;
 return {kind:"direct_short",baseline:sibling||directBaseline.video};
}
function directShortCandidate(anchor){
 const anchorRect=rect(anchor),anchorArea=anchorRect?Math.max(0,anchorRect.width*anchorRect.height):0;
 let best=null,bestArea=-1;
 for(const video of allVideos()){
  const evidence=directShortEvidence(video);if(!evidence)continue;
  const r=rect(video),area=r?Math.max(0,r.width*r.height):0;
  if(!r||r.width<80||r.height<45)continue;
  if(anchorArea>0&&area<anchorArea*0.2)continue;
  if(area>bestArea){bestArea=area;best={video,evidence};}
 }
 return best;
}
function restoreDirectBaseline(){
 const b=directBaseline,v=b?.video;if(!v||v.isConnected===false)return false;
 try{
  if(v.style&&v.style.visibility!==b.visibility)v.style.visibility=b.visibility;
  if(v.muted!==b.muted)v.muted=b.muted;
  if(b.volume!==null&&Number(v.volume)!==b.volume)v.volume=b.volume;
  if(Number(v.playbackRate)!==b.rate)v.playbackRate=b.rate;
  v.play?.()?.catch?.(()=>{});
  return true;
 }catch{return false;}
}
function nearVideo(el,video){
 if(!el||!video)return false;
 let p=video;for(let i=0;i<7&&p;i++,p=p.parentElement)if(p===el||p.contains?.(el))return true;
 const a=rect(el),b=rect(video);if(!a||!b)return false;
 const overlap=a.left<b.right&&a.right>b.left&&a.top<b.bottom&&a.bottom>b.top;
 if(overlap)return true;
 const cx=(a.left+a.right)/2,cy=(a.top+a.bottom)/2;
 return cx>=b.left-30&&cx<=b.right+30&&cy>=b.top-30&&cy<=b.bottom+80;
}
function nodeText(el){
 return (String(el?.getAttribute?.("aria-label")||"")+" "+String(el?.textContent||"")).trim().replace(/\s+/g," ");
}
function ensureGateStyle(){
 const parent=document.head||document.documentElement;
 if(!parent){
  const observer=typeof MutationObserver==="function"?new MutationObserver(retry):null;
  function retry(){
   if(!document.head&&!document.documentElement)return;
   observer?.disconnect();
   document.removeEventListener?.("DOMContentLoaded",retry);
   ensureGateStyle();
  }
  observer?.observe(document,{childList:true});
  document.addEventListener?.("DOMContentLoaded",retry,{once:true});
  return false;
 }
 if(!document.getElementById(STYLE_ID)){
  const style=document.createElement("style");
  style.id=STYLE_ID;
  style.textContent=
   'html[data-liminal-tver-gate] #'+MASK_ID+'{display:block!important}'+
   'html[data-liminal-tver-gate] video{visibility:hidden!important}';
  parent.append(style);
 }
 return true;
}
function playerContainer(video){
 const selector=".video-js,[id*='player' i],[class*='player' i]";
 let parent=video.parentElement;
 for(let depth=0;parent&&depth<5;depth++,parent=parent.parentElement){
  if(parent===document.body||parent===document.documentElement)break;
  if(parent.matches?.(selector))return parent;
 }
 return null;
}
function adEvidence(video){
 if(!video)return null;
 const player=playerContainer(video);
 for(const el of (player||document).querySelectorAll?.(AD_SELECTORS)||[]){
  if(!visible(el)||!nearVideo(el,video))continue;
  const text=nodeText(el);
  if(el.matches?.(".ima-ad-container,[class*='ima-ad' i]")||AD_TEXT.test(text))return {kind:"dom",node:el};
 }
 let pr=false,timerSeen=false,scanned=0,carrier=null;
 for(const el of player?.querySelectorAll?.(SCAN_SELECTOR)||[]){
  if(++scanned>MAX_SCAN)break;
  const text=nodeText(el);if(!text||text.length>140)continue;
  if(!PR_TEXT.test(text)&&!TIMER_TEXT.test(text))continue;
  if(!visible(el))continue;
  if(PR_TEXT.test(text)){pr=true;carrier=carrier||el;}
  if(TIMER_TEXT.test(text)){timerSeen=true;carrier=carrier||el;}
  if(/\bPR\b/i.test(text)&&TIMER_TEXT.test(text)){pr=true;timerSeen=true;carrier=el;}
  if(pr&&timerSeen)return {kind:"pr_timer",node:carrier};
 }
 return null;
}
function findSkip(video){
 for(const el of document.querySelectorAll?.("button,[role='button']")||[]){
  if(!visible(el)||!nearVideo(el,video)||el.disabled===true||el.getAttribute?.("aria-disabled")==="true")continue;
  if(SKIP_TEXT.test(nodeText(el)))return el;
 }
 return null;
}
function requestControllerFinish(){
 if(controllerRequested)return;controllerRequested=true;
 try{window.dispatchEvent(new CustomEvent(CONTROL_EVENT,{detail:JSON.stringify({action:"finish-active"})}));}catch{}
}
function unsupportedLiveRoute(){try{return /^\/live(?:\/|$)/.test(String(location?.pathname||""));}catch{return false;}}
function resetForUnsupportedLive(){
 if(!adActive&&!directActive&&gateOwner()!=="fallback")return;
 restoreMedia();localGateOff();hideMask();scheduleRecovery();
 adActive=false;directActive=false;directBaseline=null;directStableSince=0;directLastInterceptAt=0;directCandidateVideo=null;directCandidateToken="";directConsumed=null;controllerRequested=false;
}
function ensureMask(video){
 try{
  const parent=video?.parentElement;if(!parent?.append)return null;
  if(!mask){
   mask=document.createElement("canvas");mask.id=MASK_ID;mask.width=640;mask.height=360;
   Object.assign(mask.style||{},{
    position:"absolute",inset:"0",width:"100%",height:"100%",display:"none",
    zIndex:"2147483000",pointerEvents:"none",objectFit:"cover",background:"#000",
    backgroundSize:"cover",backgroundPosition:"center"
   });
  }
 if(mask.parentElement!==parent)parent.append(mask);
  try{parent.setAttribute?.("data-liminal-tver-player-root","1");}catch{}
  const poster=video.getAttribute?.("poster");if(poster)mask.style.backgroundImage='url("'+String(poster).replace(/"/g,"%22")+'")';
  return mask;
 }catch{return null;}
}
function captureFrame(video){
 const c=mask;if(!c)return;
 try{const ctx=c.getContext?.("2d");if(ctx){ctx.drawImage(video,0,0,c.width,c.height);}}catch{}
}
function showMask(video){
 if(maskOpen&&mask?.parentElement===video?.parentElement)return;
 const m=ensureMask(video);if(!m)return;
 if(maskOpen)return;
 maskOpen=true;
 try{m.getContext?.("2d")?.clearRect(0,0,m.width,m.height);}catch{}
 captureFrame(video);
 try{m.style.display="block";}catch{}
}
function hideMask(){maskOpen=false;try{if(mask)mask.style.display="none";}catch{}}
function gateIsOn(){
 try{return !!document.documentElement?.getAttribute?.("data-liminal-tver-gate");}catch{return false;}
}
function gateOwner(){
 try{return document.documentElement?.getAttribute?.("data-liminal-tver-gate")||null;}catch{return null;}
}
function localGateOn(){
 try{
  if(!document.documentElement?.getAttribute?.("data-liminal-tver-gate"))
   document.documentElement?.setAttribute?.("data-liminal-tver-gate","fallback");
 }catch{}
}
function localGateOff(){
 try{
  if(document.documentElement?.getAttribute?.("data-liminal-tver-gate")==="fallback")
   document.documentElement?.removeAttribute?.("data-liminal-tver-gate");
 }catch{}
}
function rememberContentAudio(video){
 if(!video)return;
 try{
  baselineAudio={
   muted:video.muted===true,
   volume:Number.isFinite(Number(video.volume))?Number(video.volume):null
  };
 }catch{}
}
function restoreContentAudio(){
 if(!baselineAudio)return false;
 const video=activeVideo();if(!video)return false;
 let changed=false;
 try{
  if(baselineAudio.muted===false&&video.muted===true){video.muted=false;changed=true;}
  if(baselineAudio.muted===false&&baselineAudio.volume>0&&Number(video.volume)===0){
   video.volume=baselineAudio.volume;changed=true;
  }
 }catch{}
 return changed;
}
function scheduleRecovery(){
 if(recoveryTimer){try{clearTimeout(recoveryTimer);}catch{}recoveryTimer=null;}
 let attempt=0;
 const run=()=>{
  attempt++;restoreContentAudio();
  if(attempt<3){try{recoveryTimer=setTimeout(run,attempt===1?80:240);}catch{}}
  else recoveryTimer=null;
 };
 run();
}
function preMask(){
 const video=activeVideo();if(!video)return;
 if(!maskOpen)rememberContentAudio(video);
 showMask(video);
}
function own(video,direct=false){
 if(owned?.video===video)return;
 restoreMedia();
 owned={video,rate:Number.isFinite(video.playbackRate)?video.playbackRate:1,muted:video.muted===true,volume:Number.isFinite(Number(video.volume))?Number(video.volume):null,visibility:String(video.style?.visibility||""),direct,endedNudged:false};
}
function restoreMedia(){
 if(!owned)return;
 const {video,rate,muted,volume,visibility,direct}=owned;
 try{
  if(video.playbackRate===FAST_RATE)video.playbackRate=rate;
  if(direct&&video.muted===true&&muted===false)video.muted=false;
  if(direct&&volume!==null&&Number(video.volume)===0&&volume>0)video.volume=volume;
  if(video.style?.visibility==="hidden")video.style.visibility=visibility;
 }catch{}
 owned=null;
}
function recover({fromMain=false}={}){
 restoreMedia();
 if(!fromMain&&gateOwner()==="main")return false;
 scheduleRecovery();localGateOff();
 if(!gateIsOn())hideMask();
 return true;
}
function suppress(video){
 if(!video)return;
 own(video);showMask(video);
 // Deliberately do not set video.muted. Ad audio is suppressed at the IMA
 // manager, avoiding the v0.7.1 post-ad mute regression on content video.
 try{if(video.style)video.style.visibility="hidden";}catch{}
 let finite=false;
 try{
  const d=Number(video.duration),c=Number(video.currentTime);
  if(Number.isFinite(d)&&d>0){
   finite=true;
   if(!Number.isFinite(c)||c<d-0.03)video.currentTime=Math.max(0,d-0.01);
   if(!owned.endedNudged&&typeof Event==="function"){owned.endedNudged=true;try{video.dispatchEvent?.(new Event("ended"));}catch{}}
  }
 }catch{}
 try{if(!finite)video.playbackRate=FAST_RATE;}catch{}
 try{video.play?.()?.catch?.(()=>{});}catch{}
}
function suppressDirectShort(video,baseline){
 if(!video)return;
 own(video,true);
 if(baseline)rememberContentAudio(baseline);
 showMask(baseline||video);localGateOn();
 try{video.muted=true;}catch{}
 try{if(video.style)video.style.visibility="hidden";}catch{}
 try{video.pause?.();}catch{}
 try{
  const d=Number(video.duration),c=Number(video.currentTime);
  if(Number.isFinite(d)&&d>0){
   if(!Number.isFinite(c)||c<d-0.03)video.currentTime=Math.max(0,d-0.01);
   if(!owned.endedNudged&&typeof Event==="function"){owned.endedNudged=true;try{video.dispatchEvent?.(new Event("ended"));}catch{}}
  }
 }catch{}
 try{video.playbackRate=FAST_RATE;video.play?.()?.catch?.(()=>{});}catch{}
 restoreDirectBaseline();
}
function activateDirectShort(video,evidence){
 if(!video||!evidence||evidence.kind!=="direct_short")return false;
 const now=Date.now(),baseline=evidence.baseline||directBaseline?.video||null;
 if(!adActive){
  adActive=true;controllerRequested=false;
  directActive=true;directStableSince=0;
  if(!baselineAudio)rememberContentAudio(baseline||video);
  showMask(baseline||video);localGateOn();
 }
 directActive=true;directStableSince=0;directLastInterceptAt=now;
 if(baseline)rememberDirectBaseline(baseline);
 if(directCandidateVideo!==video){
  directCandidateVideo=video;directCandidateToken=mediaToken(video);
 }
 suppressDirectShort(video,baseline);
 return true;
}
function prePaintDirectShort(video){
 if(!latest||!LiminalShared.enabled(latest,"tver")||!video||gateOwner()==="main")return false;
 const evidence=directShortEvidence(video);if(!evidence)return false;
 return activateDirectShort(video,evidence);
}
function tick(){
 if(!latest||!LiminalShared.enabled(latest,"tver"))return;
 if(unsupportedLiveRoute()){resetForUnsupportedLive();return;}
 let video=activeVideo(),semanticEvidence=adEvidence(video),directEvidence=!semanticEvidence?directShortEvidence(video):null;
 if(semanticEvidence&&longVideo(video)){
  const candidate=directShortCandidate(video);
  if(candidate){
   video=candidate.video;directEvidence=candidate.evidence;semanticEvidence=null;
  }
 }
 const evidence=semanticEvidence||directEvidence,ad=!!evidence,now=Date.now();
 if(!ad&&!adActive){
  if(!gateIsOn()){rememberContentAudio(video);rememberDirectBaseline(video);}
  return;
 }
 if(ad&&!adActive){
  adActive=true;controllerRequested=false;
  directActive=evidence.kind==="direct_short";directStableSince=0;
  if(!baselineAudio)rememberContentAudio(video);
  showMask(evidence.kind==="direct_short"?(evidence.baseline||video):video);localGateOn();
 }
 if(!ad&&adActive){
  if(gateOwner()==="main")return;
  if(directActive){
   if(longVideo(video)){
    rememberDirectBaseline(video);
    if(!directStableSince)directStableSince=now;
    if(now-directStableSince<DIRECT_STABLE_MS){
     showMask(video);
     return;
    }
   }else{
    directStableSince=0;
    if(now-directLastInterceptAt<DIRECT_HOLD_MS){
     showMask(directBaseline?.video||video);
     return;
    }
   }
   if(directCandidateVideo)directConsumed={video:directCandidateVideo,token:directCandidateToken||mediaToken(directCandidateVideo),until:now+DIRECT_CONSUMED_MS};
   adActive=false;directActive=false;directStableSince=0;directCandidateVideo=null;directCandidateToken="";
   recover();skipState=null;controllerRequested=false;
   return;
  }
  adActive=false;recover();skipState=null;controllerRequested=false;
  return;
 }
 if(!ad)return;
 if(evidence.kind==="direct_short"){
  activateDirectShort(video,evidence);return;
 }
 requestControllerFinish();
 const skip=findSkip(video);
 if(skip&&skip!==skipState){skipState=skip;try{skip.click();}catch{}}
 if(longVideo(video)){
  showMask(video);
  return;
 }
 suppress(video);
}
function stopTick(){
 if(timer!==null)clearInterval(timer);
 timer=null;tickDelay=0;
}
function scheduleTick(){
 if(!latest||!LiminalShared.enabled(latest,"tver")||unsupportedLiveRoute()){
  stopTick();
  return;
 }
 const delay=adActive||directActive||gateIsOn()?TICK_MS:IDLE_MS;
 if(tickDelay===delay)return;
 stopTick();
 tickDelay=delay;
 const handle=setInterval(()=>{
  if(timer===handle)checkPlayback();
 },delay);
 timer=handle;
}
function checkPlayback(){
 tick();
 scheduleTick();
}
window.addEventListener(MAIN_EVENT,event=>{
 let d=event?.detail;if(typeof d==="string"){try{d=JSON.parse(d);}catch{return;}}
 if(!d||!MAIN_EVENTS.has(d.event)||unsupportedLiveRoute())return;
 if(d.event==="tver_gate_on"||d.event==="tver_pre_mask")preMask();
 else{
  if(directActive&&directCandidateVideo)directConsumed={video:directCandidateVideo,token:directCandidateToken||mediaToken(directCandidateVideo),until:Date.now()+DIRECT_CONSUMED_MS};
  adActive=false;directActive=false;directStableSince=0;directCandidateVideo=null;directCandidateToken="";skipState=null;controllerRequested=false;
  recover({fromMain:true});
 }
 scheduleTick();
});
window.addEventListener("liminal-tver-config",()=>{
 if(unsupportedLiveRoute())resetForUnsupportedLive();
 scheduleTick();
});
try{
 for(const phase of ["loadedmetadata","durationchange","canplay","playing"]){
  document.addEventListener?.(phase,event=>{
   const video=event?.target;
   if(String(video?.tagName||"").toUpperCase()!=="VIDEO"||unsupportedLiveRoute())return;
   if(prePaintDirectShort(video))scheduleTick();
   else if(!adActive&&!gateIsOn())checkPlayback();
  },true);
 }
}catch{}
LiminalShared.subscribe(s=>{
 latest=s;
 ensureGateStyle();
 checkPlayback();
});
window.addEventListener("pagehide",()=>{
 stopTick();
 if(recoveryTimer)clearTimeout(recoveryTimer);
 restoreMedia();localGateOff();hideMask();
 directBaseline=null;directActive=false;directConsumed=null;
},{once:true});
})();

// Route transitions must also disable the MAIN-world IMA hook on TVer Live.
function onRoute(){ensureAntiFlickerStyle();try {window.dispatchEvent(new CustomEvent("liminal-tver-config",
 {detail:JSON.stringify({enabled:zeusPlaybackRoute()})}));}catch{}}
try{const push=history.pushState,replace=history.replaceState;
 if(typeof push==="function")history.pushState=function(){
  const out=Reflect.apply(push,this,arguments);onRoute();return out;};
 if(typeof replace==="function")history.replaceState=function(){
  const out=Reflect.apply(replace,this,arguments);onRoute();return out;};
}catch{}
window.addEventListener("popstate",onRoute);window.addEventListener("hashchange",onRoute);
onRoute();
})();
