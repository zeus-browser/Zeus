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
const LiminalShared={subscribe:fn=>fn({}),enabled:()=>zeusSite(),report:()=>{}};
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
 const PATCHED_MANAGER=Symbol.for("liminal.tver.v077.manager.start");
 const PATCHED_LOADED=Symbol.for("liminal.tver.v076.loaded.getAdsManager");
 const INSTRUMENTED=new WeakSet();
 const CAPTURED=new Set();
 const MANAGER_IDS=new WeakMap();
 const RESUME_STABLE_MS=180;
 const ALL_ADS_FALLBACK_MS=720;
 const BREAK_MAX_MS=1700;
 let active=true,timer=null,breakSeq=0,managerSeq=0,breakToken=null,sdkTraceDone=false;
 const nativeCounts={start:0,skip:0,stop:0};

 const emit=(event,extra={})=>{
  try{window.dispatchEvent(new CustomEvent(EVENT,{detail:JSON.stringify({event,...extra})}));}catch{}
 };
 const trace=(event,extra={})=>{
  try{window.dispatchEvent(new CustomEvent("liminal-blackbox-main",{detail:JSON.stringify({service:"tver",event,...extra})}));}catch{}
 };
 function managerId(manager){
  if(!manager||typeof manager!=="object"&&typeof manager!=="function")return undefined;
  if(!MANAGER_IDS.has(manager))MANAGER_IDS.set(manager,"mgr"+(++managerSeq).toString(36));
  return MANAGER_IDS.get(manager);
 }
 function traceState(){
  return {
   managerCount:CAPTURED.size,nativeStartCount:nativeCounts.start,nativeSkipCount:nativeCounts.skip,nativeStopCount:nativeCounts.stop,
   gateOwner:document.documentElement?.getAttribute?.("data-liminal-tver-gate")||"none",playerKind:"ima",
   imaPresent:!!globalThis.google?.ima,adsManagerPresent:!!globalThis.google?.ima?.AdsManager,adsManagerLoadedEventPresent:!!globalThis.google?.ima?.AdsManagerLoadedEvent
  };
 }
 function traceManager(event,manager,extra={}){
  trace(event,{managerId:managerId(manager),breakId:breakToken?.traceId,state:traceState(),...extra});
 }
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
   trace("tver_gate_state",{breakId:breakToken?.traceId,state:{...traceState(),gateOwner:"main"}});
  }catch{}
 }
 function gateOff(){
  try{
   if(document.documentElement?.getAttribute("data-liminal-tver-gate")!=="main")return;
   document.documentElement?.removeAttribute("data-liminal-tver-gate");
   if(typeof __ztMutation==="function")__ztMutation("tver","data-liminal-tver-gate","gate_off","main","off");
   emit("tver_gate_off");
   trace("tver_gate_state",{breakId:breakToken?.traceId,state:{...traceState(),gateOwner:"none"}});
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
    id:++breakSeq,traceId:"b"+breakSeq.toString(36),open:true,completed:false,owner:manager,
    managers:new Set(),resumeTimer:null,fallbackTimer:null
   };
   gateOn();
   if(token!==breakToken)return null;
   token.deadlineTimer=setTimeout(()=>closeBreak("fallback"),BREAK_MAX_MS);
   emit("tver_break_owned");emit("tver_break_guard_created");
   traceManager("tver_break_guard_acquire",manager);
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
    nativeCounts.skip++;traceManager("tver_native_skip",manager);manager.skip();touched=true;
    if(typeof __ztMutation==="function")__ztMutation("tver","ima.AdsManager","ima_skip","active","skipped");
    emit("tver_ima_skip");
   }
  }catch{}
  try{
   if(typeof manager.stop==="function"){nativeCounts.stop++;traceManager("tver_native_stop",manager);manager.stop();touched=true;emit("tver_ima_stop");}
   else if(typeof manager.destroy==="function"){nativeCounts.stop++;traceManager("tver_native_stop",manager);manager.destroy();touched=true;emit("tver_ima_stop");}
  }catch{}
  emit("tver_synthetic_complete");
  if(touched)emit("tver_controller_finish");
  return touched;
 }
 function closeBreak(reason){
  const token=breakToken;
  if(!token?.open)return;
  trace("tver_break_guard_release",{breakId:token.traceId,managerId:managerId(token.owner),phase:reason==="content"?"resume":"fallback",state:traceState()});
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
  if(token.completed){emit("tver_reentry_suppressed");traceManager("tver_reentry_suppressed",manager);return;}
  syntheticComplete(manager,token);
 }
 function instrument(manager){
  if(!manager||typeof manager!=="object"&&typeof manager!=="function")return manager;
  CAPTURED.add(manager);
  if(INSTRUMENTED.has(manager))return manager;
  INSTRUMENTED.add(manager);emit("tver_ima_manager_captured");traceManager("tver_ima_manager",manager,{surface:"ima"});
  if(typeof manager.addEventListener==="function"){
   try{manager.addEventListener(eventType("CONTENT_PAUSE_REQUESTED"),()=>{traceManager("tver_content_pause",manager,{phase:"enter"});onAdSignal(manager);},false);}catch{}
   try{manager.addEventListener(eventType("STARTED"),()=>{traceManager("tver_started",manager,{phase:"start"});onAdSignal(manager);},false);}catch{}
   try{manager.addEventListener(eventType("SKIPPABLE_STATE_CHANGED"),()=>{traceManager("tver_skippable",manager);onAdSignal(manager);},false);}catch{}
   try{manager.addEventListener(eventType("COMPLETE"),()=>traceManager("tver_complete",manager,{phase:"complete"}),false);}catch{}
   try{manager.addEventListener(eventType("CONTENT_RESUME_REQUESTED"),()=>{traceManager("tver_content_resume",manager,{phase:"resume"});scheduleRelease(RESUME_STABLE_MS,"content");},false);}catch{}
   try{manager.addEventListener(eventType("ALL_ADS_COMPLETED"),()=>{traceManager("tver_all_ads_completed",manager,{phase:"complete"});scheduleRelease(ALL_ADS_FALLBACK_MS,"fallback");},false);}catch{}
  }
  return manager;
 }
 function patchManager(){
  const proto=globalThis.google?.ima?.AdsManager?.prototype;
  if(!proto||proto[PATCHED_MANAGER])return !!proto;
  const nativeStart=proto.start;if(typeof nativeStart!=="function")return false;
  try{
   Object.defineProperty(proto,PATCHED_MANAGER,{value:true});
   proto.start=function(...args){
    instrument(this);
    if(!active||!zeusPlaybackRoute())return Reflect.apply(nativeStart,this,args);
    const token=acquireBreak(this);emit("tver_pre_mask");
    if(token?.completed){
     emit("tver_reentry_suppressed");traceManager("tver_reentry_suppressed",this);
     return undefined;
    }
    nativeCounts.start++;traceManager("tver_native_start",this,{phase:"start"});
    const out=Reflect.apply(nativeStart,this,args);
    emit("tver_ima_start");
    syntheticComplete(this,token);
    return out;
   };
   return true;
  }catch{return false;}
 }
 function patchLoadedEvent(){
  const proto=globalThis.google?.ima?.AdsManagerLoadedEvent?.prototype;
  if(!proto||proto[PATCHED_LOADED])return !!proto;
  const nativeGet=proto.getAdsManager;if(typeof nativeGet!=="function")return false;
  try{
   Object.defineProperty(proto,PATCHED_LOADED,{value:true});
   proto.getAdsManager=function(...args){return instrument(Reflect.apply(nativeGet,this,args));};
   return true;
  }catch{return false;}
 }
 function patchAll(){
  const manager=patchManager(),loaded=patchLoadedEvent();
  if(!sdkTraceDone&&(manager||loaded||globalThis.google?.ima)){
   sdkTraceDone=true;
   trace("tver_sdk_fingerprint",{surface:"ima",fingerprint:{playerKind:"ima",imaPresent:!!globalThis.google?.ima,adsManagerPresent:!!globalThis.google?.ima?.AdsManager,adsManagerLoadedEventPresent:!!globalThis.google?.ima?.AdsManagerLoadedEvent}});
  }
  if(manager&&loaded&&timer){clearInterval(timer);timer=null;}
 }
 function disable(){
  if(breakToken){cancelRelease(breakToken);clearTimer(breakToken.deadlineTimer);breakToken.open=false;breakToken=null;}
  gateOff();
 }
 try{
  window.addEventListener("liminal-tver-config",event=>{
   let detail=event?.detail;
   if(typeof detail==="string"){try{detail=JSON.parse(detail);}catch{return;}}
   if(typeof detail?.enabled==="boolean"){active=detail.enabled;if(!active)disable();}
  });
  window.addEventListener(CONTROL,event=>{
   let detail=event?.detail;
   if(typeof detail==="string"){try{detail=JSON.parse(detail);}catch{return;}}
   if(!active||!zeusPlaybackRoute()||detail?.action!=="finish-active")return;
   if(breakToken?.open){
    if(breakToken.completed){emit("tver_reentry_suppressed");traceManager("tver_reentry_suppressed",breakToken.owner);return;}
    syntheticComplete(breakToken.owner||[...breakToken.managers][0]);
    return;
   }
   const manager=[...CAPTURED][0];
   if(manager)syntheticComplete(manager);
  });
 }catch{}
 patchAll();
 if(!(globalThis.google?.ima?.AdsManager&&globalThis.google?.ima?.AdsManagerLoadedEvent))timer=setInterval(patchAll,100);
 try{window.addEventListener("pagehide",()=>{if(timer)clearInterval(timer);disable();CAPTURED.clear();},{once:true});}catch{}
})();

(()=>{"use strict";
// TVer v0.7.7 isolated-world guard. v0.7.6 trace showed a second delivery
// lane where 15/30s media can replace long-form content without IMA ownership.
// MAIN owns a break with data-liminal-tver-gate="main". The fallback may use
// "fallback", but it is never allowed to clear a MAIN-owned gate.
const FAST_RATE=16,TICK_MS=50,CAPTURE_MS=500,MAIN_EVENT="liminal-tver-main",CONTROL_EVENT="liminal-tver-control";
const MAIN_EVENTS=new Set([
 "tver_ima_start","tver_ima_skip","tver_ima_stop","tver_ima_manager_captured",
 "tver_controller_finish","tver_pre_mask","tver_manager_volume_zero","tver_content_resume",
 "tver_break_owned","tver_break_fallback_release","tver_break_guard_created",
 "tver_synthetic_complete","tver_reentry_suppressed"
]);
const SKIP_TEXT=/(広告をスキップ|スキップ|skip(?:\s+ad)?)/i;
const AD_TEXT=/(広告(?:終了まで|再生中|をスキップ)?|CM(?:中|再生中)?|スポンサー|advertisement)/i;
const PR_TEXT=/^\s*PR\s*$/i;
const TIMER_TEXT=/\b\d{1,2}:\d{2}\s*\/\s*\d{1,2}:\d{2}\b/;
const AD_SELECTORS=".ima-ad-container,[class*='ima-ad' i],[data-testid*='ad' i],[aria-label*='広告'],[aria-label*='skip' i]";
const SCAN_SELECTOR="div,span,p,button,time,small,strong,b,label,[role='button'],[aria-label]";
const MAX_SCAN=800,MASK_ID="liminal-tver-v077-mask",STYLE_ID="liminal-tver-v077-gate-style";
const DIRECT_SHORT_MAX=90,DIRECT_BASELINE_MS=12000,DIRECT_HOLD_MS=1600,DIRECT_STABLE_MS=250,DIRECT_CONSUMED_MS=2500;
let latest=null,timer=null,adActive=false,adStartedAt=0,owned=null,skipState=null,sessionLogged=false;
let signatureLogged=false,controllerRequested=false,mask=null,maskHasFrame=false,lastCapture=0;
let baselineAudio=null,audioRestoreLogged=false,recoveryTimer=null;
let gateFallbackLogged=false;
let traceRoute=null,lastTraceMediaId=null;
let directBaseline=null,directActive=false,directStableSince=0,directLastInterceptAt=0,directHoldLogged=false,directCandidateVideo=null,directCandidateToken="",directConsumed=null;

function diag(event,details={}){
 const payload={type:"SERVICE_DIAG_EVENT",service:"tver",event};
 const ms=Number(details.durationMs);
 if(Number.isFinite(ms)&&ms>=0&&ms<=300000)payload.details={durationMs:Math.trunc(ms)};
 void payload;
}
function traceStart(force=false){
 if(!globalThis.LiminalTrace)return;
 const route=LiminalTrace.routeClass("tver");
 if(!force&&traceRoute===route&&LiminalTrace.current?.()?.service==="tver")return;
 traceRoute=route;
 LiminalTrace.start("tver",{force,routeClass:route,fingerprint:{routeFamily:route,playerKind:"unknown"}});
 LiminalTrace.event("route_fingerprint",{fingerprint:{routeFamily:route,playerKind:"unknown"}});
}
function traceMedia(video,event="media_state",extra={}){
 if(!globalThis.LiminalTrace)return;
 const id=video?LiminalTrace.mediaId(video):undefined;
 LiminalTrace.event(event,{mediaId:id,state:LiminalTrace.snapshot(video,{gateOwner:gateOwner()||"none"}),...extra});
}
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
 return (String(el?.getAttribute?.("aria-label")||"")+" "+String(el?.innerText||el?.textContent||"")).trim().replace(/\s+/g," ");
}
function ensureGateStyle(){
 try{
  if(document.getElementById?.(STYLE_ID)||!document.createElement||!document.documentElement?.append)return;
  const style=document.createElement("style");
  style.id=STYLE_ID;
  style.textContent=
   'html[data-liminal-tver-gate] #'+MASK_ID+'{display:block!important}'+
   'html[data-liminal-tver-gate] video{visibility:hidden!important}';
  document.documentElement.append(style);
 }catch{}
}
function adEvidence(video){
 if(!video)return null;
 for(const el of document.querySelectorAll?.(AD_SELECTORS)||[]){
  if(!visible(el)||!nearVideo(el,video))continue;
  const text=nodeText(el);
  if(el.matches?.(".ima-ad-container,[class*='ima-ad' i]")||AD_TEXT.test(text))return {kind:"dom",node:el};
 }
 let pr=false,timerSeen=false,scanned=0,carrier=null;
 for(const el of document.querySelectorAll?.(SCAN_SELECTOR)||[]){
  if(++scanned>MAX_SCAN)break;
  if(!visible(el)||!nearVideo(el,video))continue;
  const text=nodeText(el);if(!text||text.length>140)continue;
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
 adActive=false;directActive=false;directBaseline=null;directStableSince=0;directLastInterceptAt=0;directCandidateVideo=null;directCandidateToken="";directConsumed=null;sessionLogged=false;controllerRequested=false;signatureLogged=false;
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
 if(!video||Date.now()-lastCapture<CAPTURE_MS)return;
 lastCapture=Date.now();const c=ensureMask(video);if(!c)return;
 try{const ctx=c.getContext?.("2d");if(ctx){ctx.drawImage(video,0,0,c.width,c.height);maskHasFrame=true;}}catch{}
}
function showMask(video){
 const m=ensureMask(video);if(!m)return;
 if(!maskHasFrame)captureFrame(video);
 try{m.style.display="block";}catch{}
}
function hideMask(){try{if(mask)mask.style.display="none";}catch{}}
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
 if(changed&&!audioRestoreLogged){audioRestoreLogged=true;diag("tver_audio_restore");}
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
 rememberContentAudio(video);captureFrame(video);showMask(video);
}
function own(video,direct=false){
 if(owned?.video===video)return;
 restoreMedia();
 owned={video,rate:Number.isFinite(video.playbackRate)?video.playbackRate:1,muted:video.muted===true,volume:Number.isFinite(Number(video.volume))?Number(video.volume):null,visibility:String(video.style?.visibility||""),direct,fastLogged:false,endedNudged:false,mediaLogged:false};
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
 gateFallbackLogged=false;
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
   if(!owned.mediaLogged){owned.mediaLogged=true;diag("tver_media_finish");}
  }
 }catch{}
 try{if(!finite)video.playbackRate=FAST_RATE;}catch{}
 if(owned&&!owned.fastLogged){owned.fastLogged=true;diag("tver_fast_complete");}
 try{video.play?.()?.catch?.(()=>{});}catch{}
}
function suppressDirectShort(video,baseline){
 if(!video)return;
 own(video,true);
 if(baseline){captureFrame(baseline);rememberContentAudio(baseline);}else captureFrame(video);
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
function activateDirectShort(video,evidence,{prepaint=false,phase=""}={}){
 if(!video||!evidence||evidence.kind!=="direct_short")return false;
 const now=Date.now(),baseline=evidence.baseline||directBaseline?.video||null;
 if(!adActive){
  adActive=true;adStartedAt=now;controllerRequested=false;signatureLogged=false;audioRestoreLogged=false;
  directActive=true;directStableSince=0;directHoldLogged=false;
  if(!baselineAudio)rememberContentAudio(baseline||video);
  if(!gateIsOn()){
   localGateOn();
   if(!gateFallbackLogged){gateFallbackLogged=true;diag("tver_flash_fallback");}
  }
  showMask(baseline||video);diag("tver_ad_state_entered");LiminalShared.report("tver_ad");
 }
 directActive=true;directStableSince=0;directLastInterceptAt=now;directHoldLogged=false;
 if(baseline)rememberDirectBaseline(baseline);
 if(directCandidateVideo!==video){
  directCandidateVideo=video;directCandidateToken=mediaToken(video);
  diag("tver_direct_candidate");traceMedia(video,"tver_direct_candidate",{surface:"media",phase:"candidate"});
  diag("tver_direct_intercept");traceMedia(video,"tver_direct_intercept",{surface:"media",phase:"intercept"});
 }
 if(prepaint){
  diag("tver_direct_prepaint");
  traceMedia(video,"tver_direct_prepaint",{surface:"media",phase:phase||"metadata"});
 }
 suppressDirectShort(video,baseline);
 return true;
}
function prePaintDirectShort(video,phase){
 if(!latest||!LiminalShared.enabled(latest,"tver")||!video||gateOwner()==="main")return false;
 const evidence=directShortEvidence(video);if(!evidence)return false;
 return activateDirectShort(video,evidence,{prepaint:true,phase});
}
function tick(){
 if(!latest||!LiminalShared.enabled(latest,"tver"))return;
 if(unsupportedLiveRoute()){resetForUnsupportedLive();return;}
 let video=activeVideo(),semanticEvidence=adEvidence(video),directEvidence=!semanticEvidence?directShortEvidence(video):null;
 if(semanticEvidence&&longVideo(video)){
  const candidate=directShortCandidate(video);
  if(candidate){
   video=candidate.video;directEvidence=candidate.evidence;semanticEvidence=null;
   diag("tver_semantic_retarget_short");
  }
 }
 const evidence=semanticEvidence||directEvidence,ad=!!evidence,now=Date.now();
 const traceId=video&&globalThis.LiminalTrace?LiminalTrace.mediaId(video):null;
 if(traceId&&traceId!==lastTraceMediaId){
  const previousMediaId=lastTraceMediaId||undefined;lastTraceMediaId=traceId;
  LiminalTrace.event("tver_media_replacement",{mediaId:traceId,previousMediaId,state:LiminalTrace.snapshot(video,{gateOwner:gateOwner()||"none"})});
 }
 if(!ad&&!adActive){
  if(!gateIsOn()){captureFrame(video);rememberContentAudio(video);rememberDirectBaseline(video);}
  return;
 }
 if(ad&&!adActive){
  adActive=true;adStartedAt=now;controllerRequested=false;signatureLogged=false;audioRestoreLogged=false;
  directActive=evidence.kind==="direct_short";directStableSince=0;directHoldLogged=false;
  if(!baselineAudio)rememberContentAudio(video);
  if(!gateIsOn()){
   localGateOn();
   if(!gateFallbackLogged){gateFallbackLogged=true;diag("tver_flash_fallback");}
  }
  showMask(evidence.kind==="direct_short"?(evidence.baseline||video):video);diag("tver_ad_state_entered");LiminalShared.report("tver_ad");
 }
 if(!ad&&adActive){
  if(gateOwner()==="main")return;
  if(directActive){
   if(longVideo(video)){
    rememberDirectBaseline(video);
    if(!directStableSince)directStableSince=now;
    if(now-directStableSince<DIRECT_STABLE_MS){
     showMask(video);
     if(!directHoldLogged){directHoldLogged=true;diag("tver_direct_hold");traceMedia(video,"tver_direct_hold",{surface:"media",phase:"hold"});}
     return;
    }
   }else{
    directStableSince=0;
    if(now-directLastInterceptAt<DIRECT_HOLD_MS){
     showMask(directBaseline?.video||video);
     if(!directHoldLogged){directHoldLogged=true;diag("tver_direct_hold");traceMedia(video,"tver_direct_hold",{surface:"media",phase:"hold"});}
     return;
    }
   }
   const durationMs=adStartedAt?Math.max(0,now-adStartedAt):0;
   if(directCandidateVideo)directConsumed={video:directCandidateVideo,token:directCandidateToken||mediaToken(directCandidateVideo),until:now+DIRECT_CONSUMED_MS};
   directActive=false;directStableSince=0;directHoldLogged=false;directCandidateVideo=null;directCandidateToken="";
   recover();skipState=null;controllerRequested=false;signatureLogged=false;
   diag("tver_direct_recovered",{durationMs});traceMedia(video,"tver_direct_recover",{surface:"media",phase:"recover",durationMs});
   diag("tver_recovered",{durationMs});adStartedAt=0;return;
  }
  adActive=false;recover();skipState=null;controllerRequested=false;signatureLogged=false;
  diag("tver_recovered",{durationMs:Date.now()-adStartedAt});adStartedAt=0;return;
 }
 if(!ad)return;
 if(evidence.kind==="direct_short"){
  activateDirectShort(video,evidence);return;
 }
 if(evidence.kind==="pr_timer"&&!signatureLogged){signatureLogged=true;diag("tver_signature_pr_timer");}
 requestControllerFinish();
 const skip=findSkip(video);
 if(skip&&skip!==skipState){skipState=skip;try{skip.click();diag("tver_auto_skip");}catch{}}
 if(longVideo(video)){
  diag("tver_long_content_protected");
  showMask(video);
  return;
 }
 suppress(video);
}
LiminalShared.subscribe(s=>{
 latest=s;const enabled=LiminalShared.enabled(s,"tver");
 ensureGateStyle();
 try{window.dispatchEvent(new CustomEvent("liminal-tver-config",{detail:JSON.stringify({enabled})}));}catch{}
 if(!enabled){
  if(timer){clearInterval(timer);timer=null;}
  if(recoveryTimer){try{clearTimeout(recoveryTimer);}catch{}recoveryTimer=null;}
 restoreMedia();localGateOff();hideMask();scheduleRecovery();adActive=false;directActive=false;directBaseline=null;directStableSince=0;directLastInterceptAt=0;directCandidateVideo=null;directCandidateToken="";directConsumed=null;sessionLogged=false;controllerRequested=false;signatureLogged=false;return;
 }
 if(!sessionLogged){diag("tver_session");traceStart(false);sessionLogged=true;}
 if(!timer)timer=setInterval(tick,TICK_MS);tick();
});
window.addEventListener(MAIN_EVENT,event=>{
 let d=event?.detail;if(typeof d==="string"){try{d=JSON.parse(d);}catch{return;}}
 if(!d||!MAIN_EVENTS.has(d.event))return;
 if(d.event==="tver_pre_mask")preMask();
 if(d.event==="tver_content_resume"||d.event==="tver_break_fallback_release"){
  diag(d.event);
  const hadAd=adActive,started=adStartedAt;
  if(directActive&&directCandidateVideo)directConsumed={video:directCandidateVideo,token:directCandidateToken||mediaToken(directCandidateVideo),until:Date.now()+DIRECT_CONSUMED_MS};
  adActive=false;directActive=false;directStableSince=0;directHoldLogged=false;directCandidateVideo=null;directCandidateToken="";skipState=null;controllerRequested=false;signatureLogged=false;
  recover({fromMain:true});
  if(hadAd){diag("tver_recovered",{durationMs:started?Date.now()-started:0});adStartedAt=0;}
 }else diag(d.event);
});
window.addEventListener("liminal-blackbox-main",event=>{
 let d=event?.detail;if(typeof d==="string"){try{d=JSON.parse(d);}catch{return;}}
 if(d?.service!=="tver")return;
 traceStart(false);
});
try{
 for(const phase of ["loadedmetadata","durationchange","canplay"]){
  document.addEventListener?.(phase,event=>{
   const video=event?.target;
   if(String(video?.tagName||"").toUpperCase()!=="VIDEO")return;
   prePaintDirectShort(video,phase);
  },true);
 }
}catch{}
window.addEventListener("popstate",()=>{traceStart(true);lastTraceMediaId=null;});
window.addEventListener("pagehide",()=>{if(timer)clearInterval(timer);if(recoveryTimer)clearTimeout(recoveryTimer);restoreMedia();localGateOff();hideMask();directBaseline=null;directActive=false;directConsumed=null;},{once:true});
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
