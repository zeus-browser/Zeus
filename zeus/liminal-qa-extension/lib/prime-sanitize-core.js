// Original, dependency-free Prime ad metadata sanitizer.
// Classic script by design: it is injected before content/prime-main.js in MAIN world.
(()=>{
 "use strict";
 if(globalThis.__LiminalPrimeSanitizerCore)return;

 const own=(obj,key)=>Object.prototype.hasOwnProperty.call(obj,key);
 const isObject=value=>value!==null&&typeof value==="object";
 const nativeJsonParse=JSON.parse.bind(JSON);
 const nativeJsonStringify=JSON.stringify.bind(JSON);

 function pruneJson(root){
  if(!isObject(root))return false;
  let changed=false;
  if(own(root,"cuepointPlaylist")){delete root.cuepointPlaylist;changed=true;}
  if(own(root,"ads")){delete root.ads;changed=true;}

  const vod=root?.vodPlaybackUrls?.result?.playbackUrls;
  if(isObject(vod)&&own(vod,"cuepoints")){delete vod.cuepoints;changed=true;}

  const listed=root?.vodPlaylistedPlaybackUrls?.result?.playbackUrls;
  if(isObject(listed)){
   for(const key of ["pauseBehavior","pauseAdsResolution"]){
    if(own(listed,key)){delete listed[key];changed=true;}
   }
   if(Array.isArray(listed.intraTitlePlaylist)){
    const before=listed.intraTitlePlaylist.length;
    listed.intraTitlePlaylist=listed.intraTitlePlaylist.filter(item=>!(isObject(item)&&own(item,"shouldShowOnScrubBar")));
    if(listed.intraTitlePlaylist.length!==before)changed=true;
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
  return true;
 }

 function sanitizeText(text){
  if(typeof text!=="string"||text.length<16)return {text,changed:false,kind:null};
  const trimmed=text.trimStart();
  if(trimmed.startsWith("{")||trimmed.startsWith("[")){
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

 Object.defineProperty(globalThis,"__LiminalPrimeSanitizerCore",{
  value:Object.freeze({pruneJson,pruneXmlDocument,sanitizeText}),
  configurable:false,writable:false
 });
})();
