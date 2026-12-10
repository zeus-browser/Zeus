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
const FAST_RATE=16,TICK_MS=50,IDLE_MS=1000,MASK_ID="liminal-abema-vod-mask";
const STYLE_ID="zeus-abema-antiflicker",AD_GATE="data-zeus-abema-ad";
const AD_CLASS=/c-video_ad-|c-vod-EpisodePlayerContainer-ad-container/;
const AD_CHROME='#videoAdContainer,[class*="c-video_ad-"],[class*="c-vod-EpisodePlayerContainer-ad-container"]';
const MAX_ROOTS=24,MAX_HINTS=128,MAX_ELEMENTS=1800,MAX_TEXT=180,MAX_PAIR_DISTANCE=240;
const POD_HOLD_MS=1400,POD_LONG_STABLE_MS=220,POD_READY_RELEASE_MS=80,POD_STALE_EVIDENCE_RELEASE_MS=400,POD_MAX_MS=9000;
const AD_TEXT=/(広告(?:終了まで|再生中|をスキップ)?|CM(?:中|再生中)?|スポンサー|advertisement)/i;
const POD_CM=/\d+\s*本中\s*\d+\s*本目の\s*CM/i;
const SHORT_CM=/^(?:CM|広告)(?:\s*(?:再生中|中|あと\s*\d+\s*秒))?$/i;
const TIMER_AD=/(?:CM|広告).{0,32}(?:\d{1,2}:\d{2}|\d+\s*秒)|(?:\d{1,2}:\d{2}|\d+\s*秒).{0,32}(?:CM|広告)/i;
const COUNTDOWN_ONLY=/^\s*(?:\d{1,2}:\d{2}|\d+\s*秒)\s*$/;
const SKIP_TEXT=/(広告をスキップ|スキップ|skip(?:\s+ad)?)/i;
const CANDIDATES="[data-testid*='ad' i],[aria-label*='広告'],[aria-label*='CM' i],[class*='advert' i],[class*='commercial' i],[class~='ad'],[id^='ad-'],[id*='-ad-']";
const BOUNDARY_NODES="video,source,iframe,"+AD_CHROME+","+CANDIDATES;
let timer=null,idleTimer=null,owned=null,mask=null,skipState=null;
let longContentSeen=false,pod=null,podExpired=false,contentBaseline=null,boundaryObserver=null,boundaryQueued=false;
let activePath=null,adSlotActive=false,rects,videoObserver=null;
let liveMedia=null,liveCueUntil=0,routeGeneration=0;
const livePlaylists=new Map();
const liveDashManifests=new Map();
const DASH_AD_ID=/(^|[-_/:.,])(?:ad|ads|advert|advertisement|commercial|adbreak|ad-break|break|cm|preroll|midroll)([-_/:.,\d]|$)/i;
const DASH_AD_PATH=/\/(?:yo\/)?ads?(?=[/._-]|$)|advert|commercial|ad-?break|yospace-ad/i;
let discoveredRoots=new WeakMap();
const BOUNDARY_OPTIONS={
 subtree:true,childList:true,attributes:true,attributeOldValue:true,attributeFilter:["src","aria-label","class"]
};
const liminalMediaState=new WeakMap();

function isVod(){return /^\/video\/(?:episode|title)\//.test(location.pathname);}
function isLive(){return location.pathname.startsWith("/now-on-air/");}
function isPlaylist(url){
 try{return /\.m3u8$/i.test(new URL(url,location.href).pathname);}catch{return false;}
}
function isDashManifest(url){
 try{return /\.mpd$/i.test(new URL(url,location.href).pathname);}catch{return false;}
}
function parseIsoDuration(value){
 const match=/^P(?:(\d+(?:\.\d+)?)W|(?:(\d+(?:\.\d+)?)D)?(?:T(?=\d)(?:(\d+(?:\.\d+)?)H)?(?:(\d+(?:\.\d+)?)M)?(?:(\d+(?:\.\d+)?)S)?)?)$/i.exec(value?.trim()||"");
 if(!match||!match.slice(1).some(Boolean))return null;
 const [weeks,days,hours,minutes,seconds]=match.slice(1).map(part=>Number(part||0));
 const total=weeks*604800+days*86400+hours*3600+minutes*60+seconds;
 return Number.isFinite(total)?total:null;
}
function parseDashXml(text){
 if(typeof DOMParser==="function"){
  const root=new DOMParser().parseFromString(text,"application/xml").documentElement;
  return root?.localName.toLowerCase()==="mpd"?root:null;
 }
 // Tokenize quoted attributes and keep element boundaries for headless observers.
 const stack=[];
 let root=null;
 for(const [token,cdata,closing,name,attributes] of text.matchAll(/<!--[\s\S]*?-->|<!\[CDATA\[([\s\S]*?)\]\]>|<\?[\s\S]*?\?>|<(\/?)([\w:.-]+)((?:[^<>"']|"[^"]*"|'[^']*')*)>|[^<]+|</g)){
  const parent=stack[stack.length-1];
  if(token.startsWith("<![CDATA[")){
   if(parent?.localName==="baseurl")parent.textContent+=cdata;
   continue;
  }
  if(!name){
   if(token.startsWith("<!--")||token.startsWith("<?"))continue;
   if(token==="<"||(!parent&&token.trim()))return null;
   if(parent?.localName==="baseurl")parent.textContent+=token;
   continue;
  }
  if(closing){
   if(parent?.name!==name||attributes.trim())return null;
   stack.pop();
   continue;
  }
  const attrs=new Map();
  for(const [,key,,value] of attributes.matchAll(/\s+([\w:.-]+)\s*=\s*(["'])(.*?)\2/gs))attrs.set(key,value);
  const node={name,localName:name.split(":").pop().toLowerCase(),children:[],textContent:"",
   getAttribute:key=>attrs.get(key)??null};
  if(parent)parent.children.push(node);
  else if(root)return null;
  else root=node;
  if(!attributes.endsWith("/"))stack.push(node);
 }
 return !stack.length&&root?.localName==="mpd"?root:null;
}
function* dashDescendants(node){
 for(const child of node.children){
  yield child;
  yield* dashDescendants(child);
 }
}
function dashNumber(node,name,fallback){
 const value=node.getAttribute(name)?.trim();
 if(value==null)return fallback;
 return /^\d+$/.test(value)&&Number.isFinite(Number(value))?Number(value):NaN;
}
function inspectDashManifest(text,url,generation){
 if(generation!==routeGeneration||!activePath||!isLive()||!/<MPD\b/i.test(text))return;
 const root=parseDashXml(text);
 if(!root)return;
 const manifest=new URL(url,location.href),key=manifest.origin+manifest.pathname;
 const availabilityStartTimeMs=Date.parse(root.getAttribute("availabilityStartTime"));
 const presentationDuration=parseIsoDuration(root.getAttribute("mediaPresentationDuration"));
 const periods=Array.from(root.children).filter(node=>node.localName.toLowerCase()==="period");
 const starts=periods.map(period=>parseIsoDuration(period.getAttribute("start")));
 const windows=[];
 const addWindow=(start,end)=>{
  if(Number.isFinite(start)&&Number.isFinite(end)&&end>start)windows.push({start,end});
 };
 let previousEnd=0;
 for(const [index,period] of periods.entries()){
  const start=starts[index]??previousEnd;
  const duration=parseIsoDuration(period.getAttribute("duration"));
  const final=index===periods.length-1;
  const end=duration!==null?start+duration:starts[index+1]??(final?presentationDuration:null);
  previousEnd=end!==null&&end>=start?end:start;
  let ad=DASH_AD_ID.test(period.getAttribute("id")||"");
  for(const node of dashDescendants(period)){
   switch(node.localName.toLowerCase()){
    case "baseurl":
     ad ||= DASH_AD_PATH.test(node.textContent.trim());
     break;
    case "segmenttemplate":
     ad ||= DASH_AD_PATH.test(node.getAttribute("media")||"")||
      DASH_AD_PATH.test(node.getAttribute("initialization")||"");
     break;
    case "eventstream":
    case "inbandeventstream": {
     if(!/scte35/i.test(node.getAttribute("schemeIdUri")||""))break;
     const timescale=dashNumber(node,"timescale",1);
     if(!(timescale>0))break;
     for(const event of node.children){
      if(event.localName.toLowerCase()!=="event")continue;
      const time=dashNumber(event,"presentationTime",0);
      const length=dashNumber(event,"duration",15*timescale);
      addWindow(start+time/timescale,start+(time+length)/timescale);
     }
     break;
    }
   }
  }
  if(ad&&end!==null)addWindow(start,end);
  else if(ad&&final)addWindow(start,start+30);
 }
 if(liveDashManifests.size>=16&&!liveDashManifests.has(key))
  liveDashManifests.delete(liveDashManifests.keys().next().value);
 liveDashManifests.set(key,{availabilityStartTimeMs,windows});
 tick();
}
function isDashAdActive(media){
 const video=media.video,time=video.currentTime;
 for(const {availabilityStartTimeMs,windows} of liveDashManifests.values()){
  const livePos=(Date.now()-availabilityStartTimeMs)/1000;
  for(const {start,end} of windows){
   if(Number.isFinite(time)&&time>=start-0.5&&time<=end+0.5)return true;
   if(livePos<start-0.5||livePos>end+1.5||!Number.isFinite(livePos))continue;
   if(!Number.isFinite(time)||time===0||Math.abs(time-livePos)<=2)return true;
   // A shifted DVR timeline can still identify playback near the live edge.
   const ranges=video.seekable;
   if(ranges?.length){
    const edge=ranges.end(ranges.length-1);
    if(Math.abs(edge-livePos)>30&&time>=edge-2&&time<=edge)return true;
   }
  }
 }
 return false;
}
function inspectPlaylist(text,url,generation){
 if(generation!==routeGeneration||!activePath||!isLive()||!text.startsWith("#EXTM3U"))return;
 let cue=false,discontinuity=false,edge=null,inBreak=false,endsBreak=false,edgeEndsBreak=false,segmentSeconds=6;
 for(const line of text.split(/\r?\n/)){
  if(/^#EXT-X-(?:CUE-IN|SCTE35-IN)(?:[:\s]|$)|^#EXT-X-DATERANGE:.*SCTE35-IN=/i.test(line)){
   cue=false;discontinuity=false;endsBreak=true;
  }else if(/^#EXT-X-(?:CUE-OUT(?:-CONT)?|SCTE35(?:-OUT)?|OATCLS-SCTE35|SPLICEPOINT-SCTE35)(?:[:\s]|$)|^#EXT-X-DATERANGE:.*(?:SCTE35-OUT=|CLASS="[^"]*(?:ad-break|interstitial))/i.test(line)){
   cue=true;endsBreak=false;
  }else if(line==="#EXT-X-DISCONTINUITY")discontinuity=true;
  else if(line.startsWith("#EXT-X-TARGETDURATION:"))segmentSeconds=Number(line.split(":")[1])||6;
  else if(line&&!line.startsWith("#")){
   edge=line;inBreak=cue||discontinuity;edgeEndsBreak=endsBreak;discontinuity=false;
  }
 }
 if(!edge)return;
 // Ignore repeated sliding-window snapshots and bound ambiguous discontinuities.
 let key;
 try{const playlist=new URL(url,location.href);key=playlist.origin+playlist.pathname;}catch{return;}
 const previous=livePlaylists.get(key);
 if(previous?.edge===edge&&previous.inBreak===inBreak&&previous.endsBreak===edgeEndsBreak)return;
 if(livePlaylists.size>=16&&!previous)livePlaylists.delete(livePlaylists.keys().next().value);
 const until=inBreak?Date.now()+Math.min(15000,Math.max(1000,segmentSeconds*1500)):0;
 livePlaylists.set(key,{edge,inBreak,endsBreak:edgeEndsBreak,until});
 if(edgeEndsBreak&&!previous?.endsBreak){
  for(const playlist of livePlaylists.values())playlist.until=0;
 }
 liveCueUntil=Math.max(0,...Array.from(livePlaylists.values(),playlist=>playlist.until));
 tick();
}
try{
 const fetch=window.fetch;
 if(typeof fetch==="function")window.fetch=function(input){
  const result=Reflect.apply(fetch,this,arguments);
  if(activePath&&isLive()){
   const generation=routeGeneration;
   result.then(response=>{
    const url=response.url||input?.url||input;
    if(generation===routeGeneration&&response.ok&&isPlaylist(url))
     return response.clone().text().then(text=>inspectPlaylist(text,url,generation));
    if(generation===routeGeneration&&response.ok&&isDashManifest(url))
     return response.clone().text().then(text=>inspectDashManifest(text,url,generation));
   }).catch(()=>{});
  }
  return result;
 };
 const xhr=globalThis.XMLHttpRequest?.prototype;
 if(xhr){
  const open=xhr.open,send=xhr.send,requests=new WeakMap();
  xhr.open=function(method,url){
   const result=Reflect.apply(open,this,arguments);
   requests.set(this,url);
   return result;
  };
  xhr.send=function(){
   const url=requests.get(this);
   if(!activePath||!isLive())return Reflect.apply(send,this,arguments);
   const dash=isDashManifest(url);
   if(!dash&&!isPlaylist(url))return Reflect.apply(send,this,arguments);
   const generation=routeGeneration;
   const inspect=()=>{
    try{
     if(this.status>=200&&this.status<300&&(!this.responseType||this.responseType==="text")){
      if(dash){
       const text=this.responseText,finalUrl=this.responseURL||url;
       Promise.resolve().then(()=>inspectDashManifest(text,finalUrl,generation)).catch(()=>{});
      }else inspectPlaylist(this.responseText,this.responseURL||url,generation);
     }
    }catch{}
   };
   this.addEventListener("loadend",inspect,{once:true});
   try{return Reflect.apply(send,this,arguments);}
   catch(error){this.removeEventListener("loadend",inspect);throw error;}
  };
 }
}catch{}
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
 if(rects.has(el))return rects.get(el);
 let rect=null;
 try{
  const r=el?.getBoundingClientRect?.();
  if(r&&Number.isFinite(r.width)&&Number.isFinite(r.height))rect=r;
 }catch{}
 rects.set(el,rect);
 return rect;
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
function query(scope,selector){
 try{return scope?.querySelectorAll?.(selector)||[];}catch{return [];}
}
function discovery(root){
 let state=discoveredRoots.get(root);
 if(state)return state;
 state={hosts:new Set(),hints:new Set(),initialFrames:new Set()};
 discoveredRoots.set(root,state);
 // Seed existing shadow hosts and plain-text markers once for each root.
 discover(state,query(root,"*"),true);
 try{boundaryObserver?.observe(root,BOUNDARY_OPTIONS);}catch{}
 return state;
}
function discover(state,nodes,initial=false){
 let scanned=0,shadowFound=false;
 for(const el of nodes){
  if(++scanned>MAX_ELEMENTS)break;
  if(el.shadowRoot&&state.hosts.size<MAX_ELEMENTS){state.hosts.add(el);shadowFound=true;}
  if(initial&&el.tagName==="IFRAME")state.initialFrames.add(el);
  if(el.nodeType===3)continue;
  if(state.hints.size<MAX_HINTS&&relevantText(ownText(el)))state.hints.add(el);
 }
 return shadowFound;
}
function belongsToRoot(el,root){
 return el.isConnected!==false&&(!el.getRootNode||el.getRootNode()===root);
}
function collectRoots(){
 const out=[],seen=new WeakSet();
 const push=(root,ox=0,oy=0,view=window)=>{
  if(!root||seen.has(root)||out.length>=MAX_ROOTS)return;
  seen.add(root);out.push({root,ox,oy,view});
 };
 push(document);
 for(let i=0;i<out.length;i++){
  const entry=out[i],state=discovery(entry.root);
  const frames=state.initialFrames
   ?new Set([...state.initialFrames,...query(entry.root,"iframe")])
   :query(entry.root,"iframe");
  state.initialFrames=null;
  for(const frame of frames){
   try{
    const doc=frame.contentDocument;if(!doc)continue;
    const r=translatedRect(frame,entry);if(r)push(doc,r.left,r.top,frame.contentWindow||entry.view);
   }catch{}
  }
  for(const host of state.hosts){
   if(!belongsToRoot(host,entry.root)){
    state.hosts.delete(host);
   }else push(host.shadowRoot,entry.ox,entry.oy,entry.view);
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
 const base=(String(el?.getAttribute?.("aria-label")||"")+" "+String(el?.textContent||"")).trim().replace(/\s+/g," ");
 const pseudo=pseudoText(el,entry);
 return (base+" "+pseudo).trim().replace(/\s+/g," ");
}
function ownText(el){
 const nodes=el?.childNodes;
 if(!nodes)return String(el?.textContent||"");
 let text="";
 for(const node of nodes)if(node.nodeType===3&&node.nodeValue)text+=" "+node.nodeValue;
 return text;
}
function relevantText(text){
 return !!text&&(AD_TEXT.test(text)||COUNTDOWN_ONLY.test(text));
}
function semanticText(el,entry){
 const aria=String(el?.getAttribute?.("aria-label")||"");
 return (aria+" "+ownText(el)+" "+pseudoText(el,entry)).trim().replace(/\s+/g," ");
}
function centerDistance(a,b){
 const ax=(a.left+a.right)/2,ay=(a.top+a.bottom)/2,bx=(b.left+b.right)/2,by=(b.top+b.bottom)/2;
 return Math.hypot(ax-bx,ay-by);
}
function mediaHidden(video,entry){
 try{
  const style=entry.view?.getComputedStyle?.(video);
  return !!style&&(style.display==="none"||style.visibility==="hidden"||Number(style.opacity)===0);
 }catch{return false;}
}
function allMedia(roots){
 const rows=[];
 for(const entry of roots){
  let videos=[];try{videos=[...entry.root.querySelectorAll?.("video")||[]];}catch{}
  for(const video of videos){
   const r=translatedRect(video,entry);if(!r||r.width<80||r.height<45)continue;
   const duration=Number(video.duration);
   if(Number.isFinite(duration)&&duration>=300)longContentSeen=true;
   rows.push({video,entry,rect:r,area:r.width*r.height,duration,slot:mediaSlot(video)});
  }
 }
 return rows;
}
function activeMedia(rows){
 let best=null,bestScore=-1;
 for(const row of rows){
  if(row.hidden)continue;
  const score=row.area+(row.slot==="content"?2e12:row.slot==="ad"?1e12:0);
  if(!best||score>bestScore){best=row;bestScore=score;}
 }
 return best;
}
function slotMedia(rows,slot){
 let best=null;
 for(const row of rows){
  if(row.slot!==slot)continue;
  if(!best||row.area>best.area)best=row;
 }
 return best;
}
function adSlotCandidate(rows,anchor=null){
 const anchorArea=Number(anchor?.area)||0;
 let best=null;
 for(const row of rows){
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
function shortReplacementCandidate(rows,anchor=null){
 const anchorArea=Number(anchor?.area)||0;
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
function scopedNodes(entry,media){
 const nodes=new Set(query(entry.root,AD_CHROME+","+CANDIDATES));
 for(const container of [...nodes]){
  if(!container.matches?.(AD_CHROME))continue;
  for(const el of query(container,"*")){
   nodes.add(el);
   if(nodes.size>=MAX_ELEMENTS)break;
  }
  if(nodes.size>=MAX_ELEMENTS)break;
 }
 const hints=discovery(entry.root).hints;
 for(const el of hints){
  if(!belongsToRoot(el,entry.root))hints.delete(el);
  else nodes.add(el);
 }
 if(media.entry===entry){
  let player=media.video.parentElement;
  for(let i=0;i<3&&player?.parentElement&&!/^(BODY|HTML)$/.test(player.parentElement.tagName);i++){
   player=player.parentElement;
  }
  if(player&&!/^(BODY|HTML)$/.test(player.tagName)){
   nodes.add(player);
   for(const el of query(player,"*")){
    if(nodes.size>=MAX_ELEMENTS)break;
    nodes.add(el);
   }
  }
 }
 return nodes;
}
function adEvidence(roots,media,wide){
 if(!media)return false;
 if(media.slot==="ad")return true;
 for(const entry of roots){
  for(const el of query(entry.root,CANDIDATES)){
   if(!visible(el,entry)||!nearMedia(el,entry,media))continue;
   const text=textInfo(el,entry),cls=String(el.className||"")+" "+String(el.id||"");
   if(AD_TEXT.test(text)||/(^|[-_\s])(?:ad|ads|advert|advertisement|commercial)([-_\s]|$)/i.test(cls))return true;
  }
 }
 const cms=[],countdowns=[];
 let scanned=0;
 for(const entry of roots){
  for(const el of wide?query(entry.root,"*"):scopedNodes(entry,media)){
   if(++scanned>MAX_ELEMENTS)break;
   if(!visible(el,entry)||!nearMedia(el,entry,media))continue;
   const text=semanticText(el,entry);
   if(!text||text.length>MAX_TEXT)continue;
   if(POD_CM.test(text)||TIMER_AD.test(text))return true;
   if(SHORT_CM.test(text)){
    if(isLive())return true;
    cms.push(translatedRect(el,entry));
   }
   if(COUNTDOWN_ONLY.test(text))countdowns.push(translatedRect(el,entry));
  }
  if(scanned>MAX_ELEMENTS)break;
 }
 for(const cm of cms){
  for(const cd of countdowns){
   if(centerDistance(cm,cd)<=MAX_PAIR_DISTANCE)return true;
  }
 }
 const d=media.duration;
 return isVod()&&longContentSeen&&Number.isFinite(d)&&d>0&&d<=120;
}
function findSkip(roots,media){
 for(const entry of roots){
  let controls=[];try{controls=[...entry.root.querySelectorAll?.("button,[role='button']")||[]];}catch{}
  for(const el of controls){
   if(!visible(el,entry)||!nearMedia(el,entry,media)||el.disabled===true||el.getAttribute?.("aria-disabled")==="true")continue;
   if(SKIP_TEXT.test(textInfo(el,entry)))return el;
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
}
function hideMask(){setAdGate(false);try{if(mask)mask.style.display="none";}catch{}}
function restoreLive(){
 if(liveMedia){
  try{liveMedia.video.muted=liveMedia.muted;}catch{}
  liveMedia=null;
 }
 hideMask();
}
function probeLive(){
 const roots=collectRoots(),rows=allMedia(roots);
 for(const row of rows)row.hidden=mediaHidden(row.video,row.entry);
 const media=adSlotCandidate(rows)||activeMedia(rows);
 if(!media||!(Date.now()<liveCueUntil||isDashAdActive(media)||adEvidence(roots,media,false))){
  restoreLive();return;
 }
 if(liveMedia?.video!==media.video){
  restoreLive();
  liveMedia={video:media.video,muted:media.video.muted};
 }
 try{media.video.muted=true;}catch{}
 const overlay=ensureMask(media);
 if(overlay){overlay.style.backgroundImage="none";overlay.style.display="block";}
}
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
 try{
  if(Number(video.playbackRate)!==state.rate)video.playbackRate=state.rate;
  if(video.muted!==state.muted)video.muted=state.muted;
  if(video.style&&video.style.visibility!==state.visibility)video.style.visibility=state.visibility;
  if(resumePlayback&&state.paused===false&&video.paused===true){
   const p=video.play?.();p?.catch?.(()=>{});
  }
 }catch{}
 liminalMediaState.delete(video);
 return true;
}
function own(media){
 const video=media?.video;if(!video)return;
 if(owned?.video===video)return;
 if(owned?.video){
  if(mediaSlot(owned.video)==="ad"&&!liminalMediaState.get(owned.video)?.seekFallback)owned=null;
  else restoreOwned(false);
 }
 const state=rememberLiminalState(video);
 owned={
   video,
   rate:state?.rate??(Number.isFinite(video.playbackRate)?video.playbackRate:1),
   muted:state?.muted??(video.muted===true),
   paused:state?.paused??(video.paused===true),
   visibility:state?.visibility??String(video.style?.visibility||""),
   endedNudges:0
  };
}
function restoreOwned(hide=true,resumePlayback=false){
 if(!owned){if(hide)hideMask();return;}
 const {video,rate,muted,paused,visibility}=owned;
 if(liminalMediaState.has(video))restoreLiminalState(video,resumePlayback);
 else{
  try{
   if(video.playbackRate===FAST_RATE)video.playbackRate=rate;
   if(video.muted===true)video.muted=muted;
   if(video.style?.visibility==="hidden")video.style.visibility=visibility;
   if(resumePlayback&&paused===false&&video.paused===true){
    const p=video.play?.();p?.catch?.(()=>{});
   }
  }catch{}
 }
 owned=null;if(hide)hideMask();
}
function restoreStructuralContentSlot(media){
 if(!media?.video||!liminalMediaState.has(media.video))return false;
 const resume=isLongMedia(media);
 restoreLiminalState(media.video,resume);
 if(owned?.video===media.video)owned=null;
 return true;
}
function startPod(){
 const t=Date.now();
 pod={
   startedAt:t,lastEvidenceAt:t,stableLongSince:0,staleLongSince:0,managedAdMedia:false
  };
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
 if(!pod)startPod();
 pod.lastEvidenceAt=Date.now();pod.stableLongSince=0;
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
function scheduleBoundaryProbe(){
 if(boundaryQueued)return;
 boundaryQueued=true;
 queueMicrotask(boundaryProbe);
}
function queueBoundaryProbe(records){
 let relevant=false;
 for(const row of records){
  if(row.type==="attributes"){
   const el=row.target;
   if(row.attributeName==="class")relevant ||= AD_CLASS.test(el.className)||AD_CLASS.test(row.oldValue)||el.matches?.(CANDIDATES);
   else if(row.attributeName==="aria-label")relevant ||= relevantText(el.getAttribute("aria-label"))||relevantText(row.oldValue);
   else relevant ||= /^(VIDEO|SOURCE|IFRAME)$/.test(el.tagName);
   continue;
  }
  const root=row.target?.getRootNode?.()||document;
  const state=discoveredRoots.get(root);
  for(const node of row.removedNodes){
   if(node!==mask&&node.id!==STYLE_ID)relevant ||= node.matches?.(BOUNDARY_NODES)||
    node.querySelector?.(BOUNDARY_NODES)||relevantText(node.textContent);
  }
  for(const node of row.addedNodes){
   if(node===mask||node.id===STYLE_ID)continue;
   if(state){
    discover(state,[node.nodeType===3?row.target:node]);
    const shadowFound=discover(state,query(node,"*"));
    relevant ||= shadowFound;
   }
   relevant ||= node.tagName==="HTML"||!!node.shadowRoot||node.matches?.(BOUNDARY_NODES)||
    node.querySelector?.(BOUNDARY_NODES)||relevantText(node.textContent);
  }
 }
 if(relevant)scheduleBoundaryProbe();
}
function startBoundaryObserver(){
 if(boundaryObserver||typeof MutationObserver!=="function")return;
 try{boundaryObserver=new MutationObserver(queueBoundaryProbe);}catch{}
}
function endPod(contentMedia=null){
 if(!pod)return;
 const ownedVideo=owned?.video,ownedDuration=Number(ownedVideo?.duration),ownedTime=Number(ownedVideo?.currentTime);
 const consumedShort=!!ownedVideo&&ownedVideo!==contentMedia?.video&&Number.isFinite(ownedDuration)&&ownedDuration>0&&ownedDuration<=180&&Number.isFinite(ownedTime)&&ownedTime>=ownedDuration-0.08;
 if(consumedShort&&!liminalMediaState.get(ownedVideo)?.seekFallback){owned=null;hideMask();}
 else restoreOwned(true,!!contentMedia&&ownedVideo===contentMedia.video&&isLongMedia(contentMedia));
 skipState=null;
 pod=null;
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
  if(contentBaseline?.video===video)restoreContentBaseline();
  return false;
 }
 if(pod)pod.managedAdMedia=true;
 own(media);
 try{video.muted=true;}catch{}
 let seekSucceeded=false;
 try{
  const d=Number(video.duration),c=Number(video.currentTime);
  if(Number.isFinite(d)&&d>0){
   if(!Number.isFinite(c)||c<d-0.03){
    video.currentTime=Math.max(0,d-0.01);
    seekSucceeded=video.currentTime>c;
   }else seekSucceeded=true;
   if(seekSucceeded)nudgeEnded(video);
  }
 }catch{}
 if(!seekSucceeded){
  const state=liminalMediaState.get(video);
  if(state){state.rate=1;state.seekFallback=true;}
  try{video.playbackRate=FAST_RATE;}catch{}
 }
 showMask(media);
 try{if(video.style)video.style.visibility="hidden";}catch{}
 try{video.play?.()?.catch?.(()=>{});}catch{}
 return true;
}
function tick(boundary=false){
 if(!activePath||!zeusSite()||(!isVod()&&!isLive()))return;
 const previousRects=rects;
 rects=new Map();
 try{if(isLive())probeLive();else probe(boundary);}
 finally{rects=previousRects;syncPolling();}
}
function probe(boundary){
 const now=Date.now();
 if(pod&&now-pod.startedAt>=POD_MAX_MS){
  endPod();podExpired=true;return;
 }
 // A player can reuse the short ad's element for long-form content.
 if(owned&&mediaSlot(owned.video)!=="ad"&&isLongMedia(owned))restoreOwned(true,true);
 const roots=collectRoots();
 const rows=allMedia(roots);
 const contentSlot=slotMedia(rows,"content");
 restoreStructuralContentSlot(contentSlot);
 for(const row of rows)row.hidden=mediaHidden(row.video,row.entry);
 const adSlot=slotMedia(rows,"ad");
 adSlotActive=!!adSlot&&!adSlot.hidden&&rectInViewport(adSlot.rect);
 let media=activeMedia(rows);
 if(!pod&&contentSlot&&!contentSlot.hidden)rememberContentBaseline(contentSlot);
 else if(!pod&&isLongMedia(media))rememberContentBaseline(media);
 const structuralAd=adSlotCandidate(rows,media);
 // A known ad slot or pod can bring overlays outside the player subtree.
 const evidence=!!structuralAd||adEvidence(roots,media,!!pod||!!adSlot);
 const replacement=!evidence&&(boundary||podExpired)&&longContentSeen&&contentBaseline
  ?shortReplacementCandidate(rows,media):null;
 if(podExpired){
  if(!evidence&&!replacement&&!replacementCandidate(media))podExpired=false;
  return;
 }
 if((!pod||boundary&&media?.video!==owned?.video)&&interceptReplacement(media))return;
 if(replacement&&replacement.video!==owned?.video&&interceptReplacement(replacement))return;
 if(evidence){
  if(structuralAd)media=structuralAd;
  if(isLongMedia(media)){
   const short=shortReplacementCandidate(rows,media);
   if(short)media=short;
  }
  setAdGate(true);
  if(!pod)startPod();
  pod.lastEvidenceAt=now;pod.stableLongSince=0;
  const skip=findSkip(roots,media);
  if(skip&&skip!==skipState){skipState=skip;try{skip.click();}catch{}}
  if((media?.slot||mediaSlot(media?.video))==="content"&&!isLongMedia(media)){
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
     endPod(media);
     return;
    }
   }else pod.staleLongSince=0;
   showMask(media);
   return;
  }
  pod.staleLongSince=0;
  suppress(media);
  return;
 }
 if(!pod){restoreOwned(true);return;}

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
  showMask(media);
  return;
 }
 pod.stableLongSince=0;
 const shortOrUnknown=!Number.isFinite(duration)||(duration>0&&duration<=180);
 if(sinceEvidence>POD_HOLD_MS&&!shortOrUnknown){endPod();return;}
 if(media&&shortOrUnknown)suppress(media);
}
function stopPolling(){
 if(timer!==null){clearInterval(timer);timer=null;}
 if(idleTimer!==null){clearTimeout(idleTimer);idleTimer=null;}
}
function syncPolling(){
 if(!activePath||!document.querySelector("video")){
  stopPolling();return;
 }
 const fast=!!liveMedia||!!pod||adSlotActive||document.documentElement?.getAttribute(AD_GATE)==="1";
 if(fast){
  if(idleTimer!==null){clearTimeout(idleTimer);idleTimer=null;}
  if(timer===null)timer=setInterval(tick,TICK_MS);
 }else{
  if(timer!==null){clearInterval(timer);timer=null;}
  if(idleTimer===null)idleTimer=setTimeout(()=>{idleTimer=null;tick();},IDLE_MS);
 }
}
function stopObservation(){
 stopPolling();
 videoObserver?.disconnect();videoObserver=null;
 boundaryObserver?.disconnect?.();boundaryObserver=null;boundaryQueued=false;
 discoveredRoots=new WeakMap();adSlotActive=false;
}
function syncRouteState(){
 const nextPath=isVod()||isLive()?String(location.pathname||""):null;
 if(nextPath!==activePath){
  restoreLive();livePlaylists.clear();liveDashManifests.clear();liveCueUntil=0;routeGeneration++;
  restoreOwned(true);pod=null;podExpired=false;contentBaseline=null;longContentSeen=false;skipState=null;boundaryQueued=false;
  activePath=nextPath;
 }
 if(!nextPath){
  stopObservation();
  restoreOwned(true);pod=null;contentBaseline=null;longContentSeen=false;return;
 }
 if(isVod())ensureAntiFlickerStyle();
 startBoundaryObserver();
 if(!videoObserver&&typeof MutationObserver==="function"){
  let observedRoot=document.documentElement||document;
  videoObserver=new MutationObserver(()=>{
   const root=document.documentElement;
   if(!root)return;
   if(root!==observedRoot){
    videoObserver.disconnect();
    observedRoot=root;
    videoObserver.observe(root,{childList:true,subtree:true});
   }
   if(!document.querySelector("video")){
    stopPolling();
    if(liveMedia)restoreLive();
    if(pod)endPod();
   }else if(timer===null&&idleTimer===null)tick(true);
  });
  videoObserver.observe(observedRoot,{childList:true,subtree:true});
 }
 tick();
}
syncRouteState();
window.addEventListener("liminal-route-change",syncRouteState);
// An existing host can gain a shadow root without a light-DOM mutation.
try{
 const attach=globalThis.Element?.prototype?.attachShadow;
 if(typeof attach==="function")Element.prototype.attachShadow=function(){
  const root=Reflect.apply(attach,this,arguments);
  try{
   const state=discoveredRoots.get(this.getRootNode());
   if(state&&this.shadowRoot===root&&state.hosts.size<MAX_ELEMENTS){
    state.hosts.add(this);
    scheduleBoundaryProbe();
   }
  }catch{}
  return root;
 };
}catch{}
try{
 for(const phase of ["loadstart","play","durationchange","canplay"]){
  document.addEventListener?.(phase,event=>{
   if(event.target?.tagName==="VIDEO")tick(true);
  },true);
 }
}catch{}
window.addEventListener("pageshow",event=>{if(event.persisted)syncRouteState();});
window.addEventListener("pagehide",()=>{
 activePath=null;routeGeneration++;livePlaylists.clear();liveDashManifests.clear();liveCueUntil=0;
 stopObservation();restoreLive();restoreOwned(true);pod=null;contentBaseline=null;
});
})();

})();
