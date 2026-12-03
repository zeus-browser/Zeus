// Native compilation of reviewed Liminal content/abema-vod.js and route-watcher-main.js.
// Liminal Shield MIT license: see LICENSE in this directory.
// Original SHA256 abema-vod.js: 2557d94d4b27bf48b17b8eea410b513d99f001555f216417b2ca39a5d8fb2fc2
// Original SHA256 route-watcher-main.js: 1f2e893758f14b0c2148c476ee16c1717edd1c36ac74ac43ce00cdc4f09b83ef
(()=>{ "use strict";
function zeusSite(){try {
 if(window.top!==window||location.protocol!=="https:")return false;
 const host=location.hostname.toLowerCase().replace(/\.$/,"");
 return host==="abema.tv"||host.endsWith(".abema.tv");
}catch{return false;}}
if(!zeusSite())return;
const LiminalShared={subscribe:fn=>fn({}),enabled:()=>zeusSite(),report:()=>{}};
(()=>{
 "use strict";


 const EVENT="liminal-route-change";
 const notify=()=>{try{dispatchEvent(new CustomEvent(EVENT));}catch{}};
 try{
  const push=history.pushState,replace=history.replaceState;
  if(typeof push==="function")history.pushState=function(){const out=Reflect.apply(push,this,arguments);notify();return out;};
  if(typeof replace==="function")history.replaceState=function(){const out=Reflect.apply(replace,this,arguments);notify();return out;};
 }catch{}
 try{addEventListener("popstate",notify);}catch{}
 try{addEventListener("hashchange",notify);}catch{}
})();

(()=>{"use strict";
// ABEMA VOD v0.7.7 adapter. Blocking remains v0.7.5-compatible; v0.7.7
// repairs recorder boot/persistence outside this adapter before adding new guesses.
// v0.7.2 still missed a live CM+countdown overlay. Observation is now widened
// in a bounded way across ordinary DOM, open shadow roots, same-origin frames
// and CSS pseudo-content. A short-media fallback is only armed after long-form
// content media has been observed, so ordinary short clips are not guessed ads.
const FAST_RATE=16,TICK_MS=50,MASK_ID="liminal-abema-vod-mask";
const STYLE_ID="zeus-abema-antiflicker",AD_GATE="data-zeus-abema-ad";
const AD_CLASS=/c-video_ad-|c-vod-EpisodePlayerContainer-ad-container/;
const AD_CHROME='#videoAdContainer,[class*="c-video_ad-"],[class*="c-vod-EpisodePlayerContainer-ad-container"]';
const MAX_ROOTS=24,MAX_ELEMENTS=1800,MAX_TEXT=180,MAX_PAIR_DISTANCE=240;
const POD_HOLD_MS=1400,POD_LONG_STABLE_MS=220,POD_READY_RELEASE_MS=80,POD_STALE_EVIDENCE_RELEASE_MS=400,POD_MAX_MS=9000;
const AD_TEXT=/(広告(?:終了まで|再生中|をスキップ)?|CM(?:中|再生中)?|スポンサー|advertisement)/i;
const POD_CM=/\d+\s*本中\s*\d+\s*本目の\s*CM/i;
const SHORT_CM=/^(?:CM|広告)(?:\s*(?:再生中|中|あと\s*\d+\s*秒))?$/i;
const TIMER_AD=/(?:CM|広告).{0,32}(?:\d{1,2}:\d{2}|\d+\s*秒)|(?:\d{1,2}:\d{2}|\d+\s*秒).{0,32}(?:CM|広告)/i;
const COUNTDOWN_ONLY=/^\s*(?:\d{1,2}:\d{2}|\d+\s*秒)\s*$/;
const SKIP_TEXT=/(広告をスキップ|スキップ|skip(?:\s+ad)?)/i;
const CANDIDATES="[data-testid*='ad' i],[aria-label*='広告'],[aria-label*='CM' i],[class*='advert' i],[class*='commercial' i],[class~='ad'],[id^='ad-'],[id*='-ad-']";
const BOUNDARY_NODES="video,source,iframe,"+AD_CHROME+","+CANDIDATES;
let latest=null,timer=null,owned=null,mask=null,maskLogged=false,skipState=null,sessionLogged=false;
let longContentSeen=false,pod=null,podExpired=false,contentBaseline=null,boundaryObserver=null,boundaryQueued=false;
let traceRoute=null,lastTraceMediaId=null,lastContentReadyAt=0,tracePodId=null;
let activeVodPath=null;
const liminalMediaState=new WeakMap();

function diag(event,details={}){
 const payload={type:"SERVICE_DIAG_EVENT",service:"abema_vod",event};
 const ms=Number(details.durationMs);
 if(Number.isFinite(ms)&&ms>=0&&ms<=300000)payload.details={durationMs:Math.trunc(ms)};
 void payload;
}
function traceStart(force=false){
 if(!globalThis.LiminalTrace)return;
 const route=LiminalTrace.routeClass("abema_vod");
 if(!force&&traceRoute===route&&LiminalTrace.current?.()?.service==="abema_vod")return;
 traceRoute=route;lastTraceMediaId=null;lastContentReadyAt=0;tracePodId=null;
 LiminalTrace.start("abema_vod",{force,routeClass:route,fingerprint:{routeFamily:route,playerKind:"html5"}});
 LiminalTrace.event("route_fingerprint",{fingerprint:{routeFamily:route,playerKind:"html5"}});
}
function traceState(media,extra={}){
 if(!globalThis.LiminalTrace)return extra;
 return LiminalTrace.snapshot(media?.video||media,extra);
}
function traceMediaEvent(event,media,extra={}){
 if(!globalThis.LiminalTrace)return;
 const video=media?.video||media;
 LiminalTrace.event(event,{mediaId:video?LiminalTrace.mediaId(video):undefined,state:traceState(video),...extra});
}
function traceSurface(path){
 if(path==="abema_vod_detect_shadow")return "shadow";
 if(path==="abema_vod_detect_frame")return "frame";
 if(path==="abema_vod_detect_pseudo")return "pseudo";
 if(path==="abema_vod_detect_short_media")return "media";
 return "dom";
}
function isVod(){return /^\/video\/(?:episode|title)\//.test(location.pathname);}
function ensureAntiFlickerStyle(){
 const root=document.documentElement;
 if(!root||document.getElementById(STYLE_ID))return;
 const style=document.createElement("style");
 style.id=STYLE_ID;
 // Clipping preserves detection geometry and keeps the stage mask visible.
 const chrome=`html[${AD_GATE}="1"] :is(${AD_CHROME})`;
 style.textContent=`${chrome}:not(:has(#${MASK_ID})),`+
  `${chrome} :is(button,[role="button"],[aria-label*="広告"],[aria-label*="CM" i],[class*="countdown" i]):not(:has(#${MASK_ID}))`+
  "{clip-path:inset(100%)!important}";
 root.append(style);
}
function setAdGate(active){
 const root=document.documentElement;
 if(!root||(root.getAttribute(AD_GATE)==="1")===active)return;
 if(active)root.setAttribute(AD_GATE,"1");
 else root.removeAttribute(AD_GATE);
 if(typeof __ztMutation==="function")
  __ztMutation("abema",AD_GATE,active?"ad_suppress":"ad_restore",active?"off":"on",active?"on":"off");
}
function rawRect(el){
 try{
  const r=el?.getBoundingClientRect?.();
  return r&&Number.isFinite(r.width)&&Number.isFinite(r.height)?r:null;
 }catch{return null;}
}
function translatedRect(el,entry){
 const r=rawRect(el);if(!r)return null;
 const ox=Number(entry?.ox)||0,oy=Number(entry?.oy)||0;
 return {left:r.left+ox,top:r.top+oy,right:r.right+ox,bottom:r.bottom+oy,width:r.width,height:r.height};
}
function visible(el,entry){
 if(!el||el.hidden||el.getAttribute?.("aria-hidden")==="true")return false;
 const r=translatedRect(el,entry);
 if(!r||r.width<=1||r.height<=1)return false;
 const vw=Number(globalThis.innerWidth)||Number(window?.innerWidth)||Number(document.documentElement?.clientWidth)||0;
 const vh=Number(globalThis.innerHeight)||Number(window?.innerHeight)||Number(document.documentElement?.clientHeight)||0;
 if(vw>0&&vh>0&&(r.right<=0||r.bottom<=0||r.left>=vw||r.top>=vh))return false;
 try{
  const view=entry?.view||window;
  const style=view?.getComputedStyle?.(el);
  if(style&&(style.display==="none"||style.visibility==="hidden"||Number(style.opacity)===0))return false;
 }catch{}
 return true;
}
function collectRoots(){
 const out=[],queue=[],seen=new WeakSet();
 const push=(root,kind,ox=0,oy=0,view=window)=>{
  if(!root||seen.has(root)||out.length>=MAX_ROOTS)return;
  seen.add(root);const entry={root,kind,ox,oy,view};out.push(entry);queue.push(entry);
 };
 push(document,"dom",0,0,window);
 let scanned=0;
 while(queue.length&&out.length<MAX_ROOTS&&scanned<MAX_ELEMENTS){
  const entry=queue.shift();
  let all=[];try{all=[...entry.root.querySelectorAll?.("*")||[]];}catch{}
  for(const el of all){
   if(++scanned>MAX_ELEMENTS)break;
   try{if(el.shadowRoot)push(el.shadowRoot,"shadow",entry.ox,entry.oy,entry.view);}catch{}
   if(String(el.tagName||"").toUpperCase()==="IFRAME"){
    try{
     const doc=el.contentDocument;if(!doc)continue;
     const r=translatedRect(el,entry);if(!r)continue;
     push(doc,"frame",r.left,r.top,el.contentWindow||entry.view);
    }catch{}
   }
  }
 }
 return out;
}
function mediaSlot(video){
 for(let p=video,i=0;p&&i<10;p=p.parentElement,i++){
  const id=String(p.id||""),cls=String(p.className||"");
  if(id==="videoAdContainer"||AD_CLASS.test(cls))return "ad";
  if(id==="fluffy-video-view")return "content";
 }
 return "unknown";
}
function pseudoText(el,entry){
 let text="";
 for(const pseudo of ["::before","::after"]){
  try{
   const raw=entry?.view?.getComputedStyle?.(el,pseudo)?.content;
   if(!raw||raw==="none"||raw==="normal")continue;
   const clean=String(raw).replace(/^['"]|['"]$/g,"").trim();
   if(clean)text+=" "+clean;
  }catch{}
 }
 return text.trim();
}
function textInfo(el,entry){
 const base=(String(el?.getAttribute?.("aria-label")||"")+" "+String(el?.innerText||el?.textContent||"")).trim().replace(/\s+/g," ");
 const pseudo=pseudoText(el,entry);
 return {text:(base+(pseudo?" "+pseudo:"")).trim().replace(/\s+/g," "),pseudo:!!pseudo};
}
function semanticTextInfo(el,entry){
 let own="";
 try{
  const nodes=el?.childNodes;
  if(nodes&&typeof nodes.length==="number"){
   for(const node of [...nodes])if(node?.nodeType===3&&node.nodeValue)own+=" "+String(node.nodeValue);
  }else own=" "+String(el?.innerText||el?.textContent||"");
 }catch{own=" "+String(el?.innerText||el?.textContent||"");}
 const aria=String(el?.getAttribute?.("aria-label")||""),pseudo=pseudoText(el,entry);
 return {text:(aria+" "+own+(pseudo?" "+pseudo:"")).trim().replace(/\s+/g," "),pseudo:!!pseudo};
}
function centerDistance(a,b){
 const ax=(a.left+a.right)/2,ay=(a.top+a.bottom)/2,bx=(b.left+b.right)/2,by=(b.top+b.bottom)/2;
 return Math.hypot(ax-bx,ay-by);
}
function rootPathEvent(entry,pseudo=false){
 if(pseudo)return "abema_vod_detect_pseudo";
 if(entry?.kind==="shadow")return "abema_vod_detect_shadow";
 if(entry?.kind==="frame")return "abema_vod_detect_frame";
 return "abema_vod_detect_dom";
}
function allMedia(roots){
 const rows=[];
 for(const entry of roots){
  let videos=[];try{videos=[...entry.root.querySelectorAll?.("video")||[]];}catch{}
  for(const video of videos){
   const r=translatedRect(video,entry);if(!r||r.width<80||r.height<45)continue;
   let hidden=false;try{const s=entry.view?.getComputedStyle?.(video);hidden=!!s&&(s.display==="none"||s.visibility==="hidden"||Number(s.opacity)===0);}catch{}
   const duration=Number(video.duration);
   if(Number.isFinite(duration)&&duration>=300)longContentSeen=true;
   rows.push({video,entry,rect:r,hidden,area:r.width*r.height,duration,slot:mediaSlot(video)});
  }
 }
 return rows;
}
function activeMedia(roots){
 let best=null,bestScore=-1;
 for(const row of allMedia(roots)){
  if(row.hidden)continue;
  const score=row.area+(row.slot==="content"?2e12:row.slot==="ad"?1e12:0);
  if(!best||score>bestScore){best=row;bestScore=score;}
 }
 return best;
}
function slotMedia(roots,slot,{visibleOnly=false}={}){
 let best=null;
 for(const row of allMedia(roots)){
  if(row.slot!==slot||(visibleOnly&&row.hidden))continue;
  if(!best||row.area>best.area)best=row;
 }
 return best;
}
function adSlotCandidate(roots,anchor=null){
 const anchorArea=Number(anchor?.area)||0;
 let best=null;
 for(const row of allMedia(roots)){
  if(row.slot!=="ad"||row.hidden||!rectInViewport(row.rect))continue;
  const d=Number(row.duration);if(Number.isFinite(d)&&d>180)continue;
  if(anchorArea>0&&row.area<anchorArea*0.2)continue;
  if(!best||row.area>best.area)best=row;
 }
 return best;
}
function rectInViewport(r){
 if(!r)return false;
 const vw=Number(globalThis.innerWidth)||Number(window?.innerWidth)||Number(document.documentElement?.clientWidth)||0;
 const vh=Number(globalThis.innerHeight)||Number(window?.innerHeight)||Number(document.documentElement?.clientHeight)||0;
 if(vw<=0||vh<=0)return true;
 return r.right>0&&r.bottom>0&&r.left<vw&&r.top<vh;
}
function shortReplacementCandidate(roots,anchor=null){
 const rows=allMedia(roots),anchorArea=Number(anchor?.area)||0;
 let best=null,bestScore=-1;
 for(const row of rows){
  if(!row?.video||row.video===anchor?.video||row.slot==="content"||sameAsBaseline(row))continue;
  const d=Number(row.duration);if(!Number.isFinite(d)||d<=0||d>180)continue;
  if(!rectInViewport(row.rect))continue;
  if(anchorArea>0&&row.area<anchorArea*0.2)continue;
  const score=row.area+(row.slot==="ad"?2e12:0)+(row.hidden?0:1e12);
  if(score>bestScore){best=row;bestScore=score;}
 }
 return best;
}
function nearMedia(el,entry,media){
 if(!el||!media)return false;
 try{
  let p=media.video;
  for(let i=0;i<8&&p;i++,p=p.parentElement){
   if(p===el||p.contains?.(el))return true;
  }
 }catch{}
 const a=translatedRect(el,entry),b=media.rect;if(!a||!b)return false;
 if(a.left<b.right&&a.right>b.left&&a.top<b.bottom&&a.bottom>b.top)return true;
 const cx=(a.left+a.right)/2,cy=(a.top+a.bottom)/2;
 return cx>=b.left-40&&cx<=b.right+40&&cy>=b.top-40&&cy<=b.bottom+100;
}
function adEvidence(roots,media){
 if(!media)return null;
 if(media.slot==="ad"||mediaSlot(media.video)==="ad")return {kind:"slot_ad",path:"abema_vod_detect_ad_slot"};
 for(const entry of roots){
  let nodes=[];try{nodes=[...entry.root.querySelectorAll?.(CANDIDATES)||[]];}catch{}
  for(const el of nodes){
   if(!visible(el,entry)||!nearMedia(el,entry,media))continue;
   const info=textInfo(el,entry),cls=String(el.className||"")+" "+String(el.id||"");
   if(AD_TEXT.test(info.text)||/(^|[-_\s])(?:ad|ads|advert|advertisement|commercial)([-_\s]|$)/i.test(cls)){
    return {kind:"attribute",path:rootPathEvent(entry,info.pseudo)};
   }
  }
 }
 const cms=[],countdowns=[];
 let scanned=0;
 for(const entry of roots){
  let all=[];try{all=[...entry.root.querySelectorAll?.("*")||[]];}catch{}
  for(const el of all){
   if(++scanned>MAX_ELEMENTS)break;
   if(!visible(el,entry)||!nearMedia(el,entry,media))continue;
   const info=semanticTextInfo(el,entry),text=info.text;
   if(!text||text.length>MAX_TEXT)continue;
   const r=translatedRect(el,entry);if(!r)continue;
   const path=rootPathEvent(entry,info.pseudo);
   if(POD_CM.test(text))return {kind:"pod_cm",path};
   if(TIMER_AD.test(text))return {kind:"semantic_ad",path};
   if(SHORT_CM.test(text))cms.push({rect:r,path});
   if(COUNTDOWN_ONLY.test(text))countdowns.push({rect:r,path});
  }
  if(scanned>MAX_ELEMENTS)break;
 }
 for(const cm of cms){
  for(const cd of countdowns){
   if(centerDistance(cm.rect,cd.rect)<=MAX_PAIR_DISTANCE){
    return {kind:"cm_countdown",path:cm.path==="abema_vod_detect_dom"?cd.path:cm.path};
   }
  }
 }
 const d=Number(media.video?.duration);
 if(longContentSeen&&Number.isFinite(d)&&d>0&&d<=120){
  return {kind:"short_media",path:"abema_vod_detect_short_media"};
 }
 return null;
}
function findSkip(roots,media){
 for(const entry of roots){
  let controls=[];try{controls=[...entry.root.querySelectorAll?.("button,[role='button']")||[]];}catch{}
  for(const el of controls){
   if(!visible(el,entry)||!nearMedia(el,entry,media)||el.disabled===true||el.getAttribute?.("aria-disabled")==="true")continue;
   if(SKIP_TEXT.test(textInfo(el,entry).text))return el;
  }
 }
 return null;
}
function ensureMask(media){
 const video=media?.video;
 try{
  const parent=video?.parentElement;if(!parent?.append)return null;
  const doc=video.ownerDocument||document;
  if(!mask||mask.ownerDocument!==doc){
   mask=doc.createElement("div");mask.id=MASK_ID;
   Object.assign(mask.style||{},{
    position:"absolute",inset:"0",display:"none",zIndex:"2147483000",
    pointerEvents:"none",background:"#000",backgroundSize:"cover",backgroundPosition:"center"
   });
  }
  if(mask.parentElement!==parent)parent.append(mask);
  const poster=video.getAttribute?.("poster");
  if(poster)mask.style.backgroundImage='url("'+String(poster).replace(/"/g,"%22")+'")';
  return mask;
 }catch{return null;}
}
function showMask(media){
 setAdGate(true);
 const m=ensureMask(media);if(!m)return;
 try{m.style.display="block";}catch{}
 if(!maskLogged){maskLogged=true;diag("abema_vod_mask_shown");}
}
function hideMask(){setAdGate(false);try{if(mask)mask.style.display="none";}catch{}maskLogged=false;}
function mediaToken(media){
 try{return String(media?.video?.currentSrc||media?.video?.src||"");}catch{return "";}
}
function isLongMedia(media){
 const d=Number(media?.video?.duration);
 return Number.isFinite(d)&&d>=300;
}
function rememberContentBaseline(media){
 const video=media?.video,slot=media?.slot||mediaSlot(video);if(!video||(slot!=="content"&&!isLongMedia(media)))return false;
 const token=mediaToken(media);
 const previous=contentBaseline;
 try{
  if(previous?.video===video){
   if(token)previous.token=token;
   if(slot==="content")previous.slot="content";
   if(!media?.hidden){
    previous.muted=video.muted===true;
    previous.volume=Number.isFinite(Number(video.volume))?Number(video.volume):previous.volume;
    previous.rate=Number.isFinite(Number(video.playbackRate))?Number(video.playbackRate):previous.rate;
    previous.visibility=String(video.style?.visibility||"");
    previous.paused=video.paused===true;
   }
   return true;
  }
  contentBaseline={
   video,token,
   slot,
   muted:video.muted===true,
   volume:Number.isFinite(Number(video.volume))?Number(video.volume):null,
   rate:Number.isFinite(Number(video.playbackRate))?Number(video.playbackRate):1,
   visibility:String(video.style?.visibility||""),
   paused:video.paused===true
  };
  if(previous?.video!==video){
   traceMediaEvent("abema_baseline_established",media,{phase:"playing",state:traceState(video,{baseline:true,contentReady:video.paused===false})});
  }
  return true;
 }catch{return false;}
}
function sameAsBaseline(media){
 if(!contentBaseline||!media?.video)return false;
 const slot=media?.slot||mediaSlot(media.video);
 const token=mediaToken(media);
 if(media.video!==contentBaseline.video)return false;
 if(contentBaseline.slot==="content"&&slot==="content")return true;
 if(contentBaseline.token&&token&&contentBaseline.token!==token)return false;
 return true;
}
function visiblyReadyLong(media){
 const video=media?.video;if(!video||!isLongMedia(media)||media.hidden||!rectInViewport(media.rect))return false;
 return Number(video.readyState)>=3&&video.paused===false;
}
function restoreContentBaseline(){
 const b=contentBaseline,v=b?.video;if(!v||v.isConnected===false)return false;
 let touched=false;
 try{
  if(v.style&&v.style.visibility!==b.visibility){v.style.visibility=b.visibility;touched=true;}
  if(v.muted!==b.muted){v.muted=b.muted;touched=true;}
  if(b.volume!==null&&Number(v.volume)!==b.volume){v.volume=b.volume;touched=true;}
  if(Number(v.playbackRate)!==b.rate){v.playbackRate=b.rate;touched=true;}
  const p=v.play?.();p?.catch?.(()=>{});touched=true;
 }catch{}
 if(touched){
  diag("abema_vod_content_baseline_restored");
  traceMediaEvent("abema_content_ready",v,{phase:"recover",state:traceState(v,{baseline:true,contentReady:true})});
 }
 return touched;
}
function rememberLiminalState(video){
 if(!video)return null;
 let state=liminalMediaState.get(video);
 if(state)return state;
 state={
  rate:Number.isFinite(Number(video.playbackRate))?Number(video.playbackRate):1,
  muted:video.muted===true,
  paused:video.paused===true,
  visibility:String(video.style?.visibility||"")
 };
 liminalMediaState.set(video,state);
 return state;
}
function restoreLiminalState(video,resumePlayback=false){
 const state=video?liminalMediaState.get(video):null;if(!video||!state)return false;
 let resumed=false;
 try{
  if(Number(video.playbackRate)!==state.rate)video.playbackRate=state.rate;
  if(video.muted!==state.muted)video.muted=state.muted;
  if(video.style&&video.style.visibility!==state.visibility)video.style.visibility=state.visibility;
  if(resumePlayback&&state.paused===false&&video.paused===true){
   const p=video.play?.();p?.catch?.(()=>{});resumed=true;
  }
 }catch{}
 liminalMediaState.delete(video);
 if(resumed)diag("abema_vod_content_playback_resumed");
 return true;
}
function own(media){
 const video=media?.video;if(!video)return;
 if(owned?.video===video)return;
 if(owned?.video){
  if(mediaSlot(owned.video)==="ad")owned=null;
  else restoreOwned(false);
 }
 const state=rememberLiminalState(video);
 owned={
   video,
   rate:state?.rate??(Number.isFinite(video.playbackRate)?video.playbackRate:1),
   muted:state?.muted??(video.muted===true),
   paused:state?.paused??(video.paused===true),
   visibility:state?.visibility??String(video.style?.visibility||""),
   fastLogged:false,mediaLogged:false,endedNudges:0
  };
}
function restoreOwned(hide=true,resumePlayback=false){
 if(!owned){if(hide)hideMask();return;}
 const {video,rate,muted,paused,visibility}=owned;
 let resumed=false;
 if(liminalMediaState.has(video))restoreLiminalState(video,resumePlayback);
 else{
  try{
   if(video.playbackRate===FAST_RATE)video.playbackRate=rate;
   if(video.muted===true)video.muted=muted;
   if(video.style?.visibility==="hidden")video.style.visibility=visibility;
   if(resumePlayback&&paused===false&&video.paused===true){
    const p=video.play?.();p?.catch?.(()=>{});resumed=true;
   }
  }catch{}
  if(resumed)diag("abema_vod_content_playback_resumed");
 }
 owned=null;if(hide)hideMask();
}
function restoreStructuralContentSlot(roots){
 const media=slotMedia(roots,"content");if(!media?.video||!liminalMediaState.has(media.video))return false;
 const resume=isLongMedia(media);
 restoreLiminalState(media.video,resume);
 if(owned?.video===media.video)owned=null;
 diag("abema_vod_content_slot_restored");
 return true;
}
function startPod(media,origin="evidence"){
 const t=Date.now();
 pod={
   startedAt:t,lastEvidenceAt:t,lastMedia:media?.video||null,lastToken:mediaToken(media),
   stableLongSince:0,staleLongSince:0,managedAdMedia:false,holdLogged:false,signatureLogged:false,origin
  };
 tracePodId=globalThis.LiminalTrace?.nextId?.("p")||tracePodId;
 if(globalThis.LiminalTrace)LiminalTrace.event("abema_pod_start",{podId:tracePodId,mediaId:media?.video?LiminalTrace.mediaId(media.video):undefined,phase:"enter",surface:origin==="boundary"?"mutation":"dom",state:traceState(media)});
 diag("abema_vod_pod_started");
 diag("abema_vod_ad_state_entered");
 LiminalShared.report("abema_vod_ad");
}
function replacementCandidate(media){
 if(!media?.video)return false;
 const slot=media?.slot||mediaSlot(media.video);
 if(slot==="content")return false;
 const d=Number(media.video.duration);
 if(slot==="ad")return !Number.isFinite(d)||(d>0&&d<=180);
 if(!longContentSeen||!contentBaseline||sameAsBaseline(media))return false;
 return !Number.isFinite(d)||(d>0&&d<=180);
}
function interceptReplacement(media){
 if(!replacementCandidate(media))return false;
 setAdGate(true);
 if(globalThis.LiminalTrace){
  const id=LiminalTrace.mediaId(media.video);
  const prev=contentBaseline?.video?LiminalTrace.mediaId(contentBaseline.video):undefined;
  const delayMs=lastContentReadyAt?Math.max(0,Date.now()-lastContentReadyAt):undefined;
  LiminalTrace.event("abema_replacement_candidate",{podId:tracePodId||undefined,mediaId:id,previousMediaId:prev,surface:"mutation",phase:"candidate",delayMs,state:traceState(media,{videoChanged:!!prev&&prev!==id,contentReady:false})});
  if(delayMs!==undefined)LiminalTrace.event("abema_content_to_ad_delay",{podId:tracePodId||undefined,mediaId:id,previousMediaId:prev,surface:"mutation",phase:"enter",delayMs,state:traceState(media,{contentReady:false})});
 }
 if(!pod)startPod(media,"boundary");
 pod.lastEvidenceAt=Date.now();pod.stableLongSince=0;
 notePodMedia(media);
 diag("abema_vod_replacement_intercepted");
 traceMediaEvent("abema_replacement_intercepted",media,{podId:tracePodId||undefined,surface:"mutation",phase:"intercept",state:traceState(media,{contentReady:false})});
 own(media);
 try{media.video.muted=true;}catch{}
 try{if(media.video.style)media.video.style.visibility="hidden";}catch{}
 try{media.video.pause?.();}catch{}
 showMask(media);
 restoreContentBaseline();
 suppress(media);
 return true;
}
function boundaryProbe(){
 boundaryQueued=false;
 if(isVod())ensureAntiFlickerStyle();
 tick(true);
}
function queueBoundaryProbe(records){
 if(boundaryQueued)return;
 const relevantText=text=>AD_TEXT.test(text)||COUNTDOWN_ONLY.test(text||"");
 if(!records.some(row=>{
  if(row.type==="characterData")return relevantText(row.target.data)||relevantText(row.oldValue);
  if(row.type==="attributes"){
   if(row.attributeName==="class")return AD_CLASS.test(row.target.className)||AD_CLASS.test(row.oldValue);
   if(row.attributeName==="aria-label")return relevantText(row.target.getAttribute("aria-label"))||relevantText(row.oldValue);
   return /^(VIDEO|SOURCE|IFRAME)$/.test(row.target.tagName);
  }
  return [...row.addedNodes,...row.removedNodes].some(node=>
   node!==mask&&node.id!==STYLE_ID&&
   (node.tagName==="HTML"||node.shadowRoot||node.matches?.(BOUNDARY_NODES)||
    node.querySelector?.(BOUNDARY_NODES)||relevantText(node.textContent))
  );
 }))return;
 boundaryQueued=true;
 queueMicrotask(boundaryProbe);
}
function startBoundaryObserver(){
 if(boundaryObserver||typeof MutationObserver!=="function")return;
 try{
  boundaryObserver=new MutationObserver(queueBoundaryProbe);
  boundaryObserver.observe(document,{
   subtree:true,childList:true,attributes:true,attributeOldValue:true,attributeFilter:["src","aria-label","class"],
   characterData:true,characterDataOldValue:true
  });
 }catch{boundaryObserver=null;}
}
function notePodMedia(media){
 if(!pod||!media?.video)return;
 const token=mediaToken(media);
 if(pod.lastMedia&&(pod.lastMedia!==media.video||(pod.lastToken&&token&&pod.lastToken!==token))){
  diag("abema_vod_pod_media_replaced");
  pod.holdLogged=false;
  if(globalThis.LiminalTrace){
   const id=LiminalTrace.mediaId(media.video);
   const prev=pod.lastMedia?LiminalTrace.mediaId(pod.lastMedia):undefined;
   LiminalTrace.event("abema_active_media_changed",{podId:tracePodId||undefined,mediaId:id,previousMediaId:prev,phase:"hold",state:traceState(media,{videoChanged:pod.lastMedia!==media.video,sourceChanged:!!pod.lastToken&&!!token&&pod.lastToken!==token})});
  }
 }
 pod.lastMedia=media.video;pod.lastToken=token;
}
function endPod(contentMedia=null){
 if(!pod)return;
 const durationMs=Math.max(0,Date.now()-pod.startedAt);
 const ownedVideo=owned?.video,ownedDuration=Number(ownedVideo?.duration),ownedTime=Number(ownedVideo?.currentTime);
 const consumedShort=!!ownedVideo&&ownedVideo!==contentMedia?.video&&Number.isFinite(ownedDuration)&&ownedDuration>0&&ownedDuration<=180&&Number.isFinite(ownedTime)&&ownedTime>=ownedDuration-0.08;
 if(consumedShort){owned=null;hideMask();}
 else restoreOwned(true,!!contentMedia&&ownedVideo===contentMedia.video&&isLongMedia(contentMedia));
 skipState=null;
 diag("abema_vod_pod_recovered",{durationMs});
 diag("abema_vod_recovered",{durationMs});
 if(globalThis.LiminalTrace)LiminalTrace.event("abema_pod_recovered",{podId:tracePodId||undefined,mediaId:contentMedia?.video?LiminalTrace.mediaId(contentMedia.video):undefined,phase:"recover",durationMs,state:traceState(contentMedia,{contentReady:!!contentMedia})});
 pod=null;
 tracePodId=null;
 if(contentMedia&&isLongMedia(contentMedia))rememberContentBaseline(contentMedia);
}
function nudgeEnded(video){
 if(!owned||owned.video!==video||owned.endedNudges>=2||typeof Event!=="function")return;
 owned.endedNudges++;
 try{video.dispatchEvent?.(new Event("ended"));}catch{}
 if(owned.endedNudges<2){try{setTimeout(()=>nudgeEnded(video),60);}catch{}}
}
function suppress(media){
 const video=media?.video;if(!video)return;
 const slot=media?.slot||mediaSlot(video);
 if(slot==="content"){
  diag("abema_vod_content_slot_protected");
  if(contentBaseline?.video===video)restoreContentBaseline();
  return false;
 }
 if(pod)pod.managedAdMedia=true;
 own(media);
 try{video.muted=true;}catch{}
 let finite=false;
 try{
  const d=Number(video.duration),c=Number(video.currentTime);
  if(Number.isFinite(d)&&d>0){
   finite=true;
   if(!Number.isFinite(c)||c<d-0.03)video.currentTime=Math.max(0,d-0.01);
   nudgeEnded(video);
   if(!owned.mediaLogged){owned.mediaLogged=true;diag("abema_vod_media_finish");}
  }
 }catch{}
 try{if(!finite)video.playbackRate=FAST_RATE;}catch{}
 if(owned&&!owned.fastLogged){owned.fastLogged=true;diag("abema_vod_fast_complete");}
 showMask(media);
 try{if(video.style)video.style.visibility="hidden";}catch{}
 try{video.play?.()?.catch?.(()=>{});}catch{}
 return true;
}
function tick(boundary=false){
 if(!latest||!LiminalShared.enabled(latest,"abemaVod")||!isVod())return;
 traceStart(false);
 const now=Date.now();
 if(pod&&now-pod.startedAt>=POD_MAX_MS){
  endPod();podExpired=true;return;
 }
 // A player can reuse the short ad's element for long-form content.
 if(owned&&mediaSlot(owned.video)!=="ad"&&isLongMedia(owned))restoreOwned(true,true);
 let roots=collectRoots();
 if(restoreStructuralContentSlot(roots))roots=collectRoots();
 let media=activeMedia(roots);
 if(globalThis.LiminalTrace&&media?.video){
  const id=LiminalTrace.mediaId(media.video);
  if(id!==lastTraceMediaId){
   const previousMediaId=lastTraceMediaId||undefined;
   lastTraceMediaId=id;
   LiminalTrace.event("abema_active_media_changed",{podId:tracePodId||undefined,mediaId:id,previousMediaId,phase:pod?"hold":"playing",state:traceState(media,{playerChanged:false,videoChanged:!!previousMediaId})});
  }
 }
 const contentSlot=slotMedia(roots,"content");
 if(!pod&&contentSlot&&!contentSlot.hidden)rememberContentBaseline(contentSlot);
 else if(!pod&&isLongMedia(media))rememberContentBaseline(media);
 const structuralAd=adSlotCandidate(roots,media);
 const evidence=structuralAd?{kind:"slot_ad",path:"abema_vod_detect_ad_slot"}:adEvidence(roots,media);
 const replacement=!evidence&&(boundary||podExpired)&&longContentSeen&&contentBaseline
  ?shortReplacementCandidate(roots,media):null;
 if(podExpired){
  if(!evidence&&!replacement&&!replacementCandidate(media))podExpired=false;
  return;
 }
 if((!pod||boundary&&media?.video!==owned?.video)&&interceptReplacement(media))return;
 if(replacement&&replacement.video!==owned?.video&&interceptReplacement(replacement))return;
 if(evidence){
  if(structuralAd)media=structuralAd;
  if(isLongMedia(media)){
   const short=shortReplacementCandidate(roots,media);
   if(short){
    media=short;
    diag("abema_vod_semantic_retarget_short");
    traceMediaEvent("abema_semantic_retarget_short",media,{surface:traceSurface(evidence.path),phase:"candidate",state:traceState(media,{contentReady:false})});
   }
  }
  setAdGate(true);
  if(!pod)startPod(media,"evidence");
  pod.lastEvidenceAt=now;pod.stableLongSince=0;
  notePodMedia(media);
  if(!pod.signatureLogged){
   pod.signatureLogged=true;
   if(evidence.path)diag(evidence.path);
   diag(evidence.kind==="pod_cm"?"abema_vod_signature_cm":evidence.kind==="cm_countdown"?"abema_vod_signature_cm_countdown":"abema_vod_signature_ad");
   if(globalThis.LiminalTrace)LiminalTrace.event("abema_cm_marker",{podId:tracePodId||undefined,mediaId:media?.video?LiminalTrace.mediaId(media.video):undefined,surface:traceSurface(evidence.path),phase:"enter",state:traceState(media,{contentReady:false})});
  }
  const skip=findSkip(roots,media);
  if(skip&&skip!==skipState){skipState=skip;try{skip.click();diag("abema_vod_auto_skip");}catch{}}
  if((media?.slot||mediaSlot(media?.video))==="content"&&!isLongMedia(media)){
   diag("abema_vod_content_slot_protected");
   showMask(media);
   return;
  }
  if(isLongMedia(media)){
   const ready=Number(media.video?.readyState)>=2;
   const position=Number(media.video?.currentTime);
   const staleCandidate=pod.managedAdMedia===true&&!skip&&ready&&Number.isFinite(position)&&position>=0.25;
   if(staleCandidate){
    if(!pod.staleLongSince)pod.staleLongSince=now;
    if(now-pod.staleLongSince>=POD_STALE_EVIDENCE_RELEASE_MS){
     diag("abema_vod_stale_evidence_released",{durationMs:now-pod.staleLongSince});
     endPod(media);
     return;
    }
   }else pod.staleLongSince=0;
   if(!pod.holdLogged){
    pod.holdLogged=true;
    diag("abema_vod_long_content_protected");
    if(globalThis.LiminalTrace)LiminalTrace.event("abema_pod_hold",{podId:tracePodId||undefined,mediaId:media?.video?LiminalTrace.mediaId(media.video):undefined,phase:"hold",state:traceState(media,{contentReady:true,baseline:sameAsBaseline(media)})});
   }
   showMask(media);
   return;
  }
  pod.staleLongSince=0;
  suppress(media);
  return;
 }
 if(!pod){restoreOwned(true);return;}

 notePodMedia(media);
 const sinceEvidence=now-pod.lastEvidenceAt;
 const duration=Number(media?.video?.duration);
 const longForm=Number.isFinite(duration)&&duration>=300;

 if(longForm){
  if(!pod.stableLongSince)pod.stableLongSince=now;
  if(visiblyReadyLong(media)){
   hideMask();
   if(now-pod.stableLongSince>=POD_READY_RELEASE_MS){endPod(media);return;}
   return;
  }
  if(now-pod.stableLongSince>=POD_LONG_STABLE_MS){endPod(media);return;}
  if(!pod.holdLogged){pod.holdLogged=true;diag("abema_vod_pod_hold");if(globalThis.LiminalTrace)LiminalTrace.event("abema_pod_hold",{podId:tracePodId||undefined,mediaId:media?.video?LiminalTrace.mediaId(media.video):undefined,phase:"hold",state:traceState(media,{contentReady:true})});}
  showMask(media);
  return;
 }
 pod.stableLongSince=0;
 const shortOrUnknown=!Number.isFinite(duration)||(duration>0&&duration<=180);
 if(sinceEvidence>POD_HOLD_MS&&!shortOrUnknown){endPod();return;}
 if(!pod.holdLogged){pod.holdLogged=true;diag("abema_vod_pod_hold");if(globalThis.LiminalTrace)LiminalTrace.event("abema_pod_hold",{podId:tracePodId||undefined,mediaId:media?.video?LiminalTrace.mediaId(media.video):undefined,phase:"hold",state:traceState(media,{contentReady:false})});}
 if(media&&shortOrUnknown)suppress(media);
}
function syncRouteState(forceTrace=false){
 const nextPath=isVod()?String(location.pathname||""):null;
 if(nextPath!==activeVodPath){
  restoreOwned(true);pod=null;podExpired=false;contentBaseline=null;longContentSeen=false;skipState=null;lastContentReadyAt=0;tracePodId=null;lastTraceMediaId=null;sessionLogged=false;boundaryQueued=false;
  activeVodPath=nextPath;
  forceTrace=true;
 }
 if(forceTrace)traceStart(true);
 const s=latest;
 if(!s||!LiminalShared.enabled(s,"abemaVod")||!isVod()){
   if(timer){clearInterval(timer);timer=null;}
  boundaryObserver?.disconnect?.();boundaryObserver=null;boundaryQueued=false;
  restoreOwned(true);pod=null;contentBaseline=null;longContentSeen=false;sessionLogged=false;activeVodPath=null;return;
 }
 if(!sessionLogged){diag("abema_vod_session");sessionLogged=true;}
 traceStart(false);
 ensureAntiFlickerStyle();
 startBoundaryObserver();
 if(!timer)timer=setInterval(tick,TICK_MS);
 tick();
}
LiminalShared.subscribe(s=>{
 latest=s;
 syncRouteState(false);
});
window.addEventListener("popstate",()=>{traceStart(true);tick();});
window.addEventListener("liminal-route-change",()=>syncRouteState(true));
try{
 for(const phase of ["loadstart","play","durationchange","canplay"]){
  document.addEventListener?.(phase,event=>{
   if(event.target?.tagName==="VIDEO")tick(true);
  },true);
 }
 for(const phase of ["playing","waiting","canplay","loadedmetadata","pause"]){
  document.addEventListener?.(phase,event=>{
   const video=event?.target;
   if(String(video?.tagName||"").toUpperCase()!=="VIDEO"||!isVod()||!globalThis.LiminalTrace)return;
   traceStart(false);
   const mediaId=LiminalTrace.mediaId(video);
   LiminalTrace.event("abema_media_event",{podId:tracePodId||undefined,mediaId,surface:"media",phase,state:LiminalTrace.snapshot(video,{contentReady:(phase==="playing"||phase==="canplay")&&Number(video.duration)>=300})});
   if((phase==="playing"||phase==="canplay")&&Number(video.duration)>=300){
    lastContentReadyAt=Date.now();
    LiminalTrace.event("abema_content_ready",{podId:tracePodId||undefined,mediaId,surface:"media",phase,state:LiminalTrace.snapshot(video,{contentReady:true,baseline:contentBaseline?.video===video})});
   }
  },true);
 }
}catch{}
window.addEventListener("pagehide",()=>{if(timer)clearInterval(timer);boundaryObserver?.disconnect?.();restoreOwned(true);pod=null;contentBaseline=null;},{once:true});
})();

})();
