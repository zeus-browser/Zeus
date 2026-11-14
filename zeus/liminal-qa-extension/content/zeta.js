(()=>{"use strict";
const AD_FRAME_SELECTOR=[
 'iframe[src*="googlesyndication.com"]',
 'iframe[src*="doubleclick.net"]',
 'iframe[id^="google_ads_iframe_"]',
 'ins.adsbygoogle'
].join(",");
const REWARDED_TEXT=/(広告を(?:見て|視聴|見る)|watch\s+(?:an?\s+)?ad|광고\s*(?:보고|보기|시청))/i;
const TIMER_TEXT=/(?:広告[^\n]{0,30}(?:あと\s*)?\d+\s*秒|あと\s*\d+\s*秒[^\n]{0,30}広告|ad[^\n]{0,30}\d+\s*(?:sec|second)s?|\d+\s*(?:sec|second)s?[^\n]{0,30}ad|광고[^\n]{0,30}\d+\s*초)/i;
const ZETA_PASS_TEXT=/zeta\s*pass/i;
const ZETA_PASS_AD_TEXT=/(広告(?:除去|開始|再生|表示|を(?:視聴|見る|撃退|ブロック)|なし|非表示)|ad[- ]?free|remove\s+ads|watch\s+(?:an?\s+)?ad|광고\s*(?:제거|시청|보기|시작))/i;
const ZETA_PASS_CONTINUE_TEXT=/(このまま広告を視聴|continue[^\n]{0,24}(?:watch|view)[^\n]{0,12}ad|watch[^\n]{0,18}ad[^\n]{0,18}continue|광고[^\n]{0,18}(?:계속|시청))/i;
const SHORT_TIMER_TEXT=/(?:^|\s)\d{1,3}\s*(?:s|秒|초)(?:\s|$)/i;
const AD_COUNTDOWN_TEXT=/(?:広告[^\n]{0,32}(?:開始|再生|表示)?[^\d\n]{0,16}\d{1,3}\s*秒(?:前|後)?|\d{1,3}\s*秒(?:前|後)?[^\n]{0,32}広告|ad[^\n]{0,32}\d{1,3}\s*(?:s|sec|second)s?|광고[^\n]{0,32}\d{1,3}\s*초)/i;
const PASS_GATE_CANDIDATE_SELECTOR="div,section,aside,[role='dialog'],[aria-modal='true'],[role='presentation']";
const MAX_PASS_GATE_CANDIDATES=700;
let observer=null,sessionLogged=false;

function diag(event){
 // Diagnostics are optional; native extension APIs may be callback-only.
 try{chrome.runtime?.sendMessage?.({type:"SERVICE_DIAG_EVENT",service:"zeta",event})?.catch?.(()=>{});}catch{}
}
function rectLarge(el){
 const r=el?.getBoundingClientRect?.();
 return !!r&&r.width>=Math.min(320,innerWidth*0.35)&&r.height>=Math.min(240,innerHeight*0.35);
}
function looksFixed(el){
 if(!el||el===document.body||el===document.documentElement)return false;
 const classText=String(el.className||"");
 if(/(?:^|\s)(?:fixed|absolute|inset-0|z-\[?\d+)/.test(classText)&&rectLarge(el))return true;
 try{return /^(?:fixed|absolute)$/.test(getComputedStyle(el).position)&&rectLarge(el);}catch{return false;}
}
function textOf(el){return String(el?.textContent||"").replace(/\s+/g," ").trim().slice(0,3200);}
function looksLikeZetaPassInterstitialText(text){
 return ZETA_PASS_TEXT.test(text)&&ZETA_PASS_AD_TEXT.test(text)&&(SHORT_TIMER_TEXT.test(text)||AD_COUNTDOWN_TEXT.test(text)||ZETA_PASS_CONTINUE_TEXT.test(text));
}
function rewardContainer(el){
 const text=textOf(el);
 if(looksLikeZetaPassInterstitialText(text))return false;
 return REWARDED_TEXT.test(text);
}
function overlayFor(node){
 let current=node,best=node;
 for(let i=0;i<8&&current?.parentElement;i++){
  current=current.parentElement;
  if(current===document.body||current===document.documentElement)break;
  if(rewardContainer(current))return null;
  if(looksFixed(current))return current;
  if(rectLarge(current))best=current;
 }
 return best;
}
function suppress(target){
 if(!target||target.dataset?.liminalZetaSuppressed==="1"||rewardContainer(target))return false;
 if(target.dataset)target.dataset.liminalZetaSuppressed="1";
 try{target.style.setProperty("display","none","important");}catch{}
 try{target.style.setProperty("pointer-events","none","important");}catch{}
 diag("zeta_interstitial_suppressed");
 return true;
}
function scan(){
 let detected=false;
 for(const frame of document.querySelectorAll(AD_FRAME_SELECTOR)){
  if(rewardContainer(frame.parentElement))continue;
  const overlay=overlayFor(frame);
  if(!overlay)continue;
  detected=true;
  if(overlay.dataset?.liminalZetaSuppressed!=="1"){
   LiminalShared.report("zeta_interstitial");
   diag("zeta_interstitial_detected");
   suppress(overlay);
  }
 }
 for(const node of document.querySelectorAll("div[role='dialog'],[aria-modal='true'],div.fixed,[role='presentation']")){
  if(node.dataset?.liminalZetaSuppressed==="1")continue;
  if(!looksLikeZetaPassInterstitialText(textOf(node)))continue;
  const overlay=looksFixed(node)?node:overlayFor(node);
  if(!overlay||rewardContainer(overlay))continue;
  detected=true;LiminalShared.report("zeta_interstitial");diag("zeta_interstitial_detected");suppress(overlay);
 }
 for(const control of document.querySelectorAll("button,[role='button']")){
  if(!ZETA_PASS_CONTINUE_TEXT.test(textOf(control)))continue;
  const overlay=overlayFor(control);
  if(!overlay||!looksLikeZetaPassInterstitialText(textOf(overlay))||overlay.dataset?.liminalZetaSuppressed==="1")continue;
  detected=true;LiminalShared.report("zeta_interstitial");diag("zeta_interstitial_detected");suppress(overlay);
 }
 // Zeta also renders first-party ad gates without stable dialog/fixed selectors.
 // Search recent structural containers only when their aggregated text carries
 // the full semantic evidence: zeta Pass + ad context + countdown/continue.
 const candidates=document.querySelectorAll(PASS_GATE_CANDIDATE_SELECTOR);
 for(let i=candidates.length-1,checked=0;i>=0&&checked<MAX_PASS_GATE_CANDIDATES;i--,checked++){
  const node=candidates[i];
  if(node.dataset?.liminalZetaSuppressed==="1")continue;
  const text=textOf(node);
  if(!looksLikeZetaPassInterstitialText(text))continue;
  const overlay=looksFixed(node)?node:overlayFor(node);
  if(!overlay||rewardContainer(overlay))continue;
  detected=true;LiminalShared.report("zeta_interstitial");diag("zeta_interstitial_detected");suppress(overlay);
  break;
 }
 // Fallback for zeta-owned countdown shells where the Google frame was already detached.
 for(const node of document.querySelectorAll("div[role='dialog'],[aria-modal='true'],div.fixed")){
  if(node.dataset?.liminalZetaSuppressed==="1"||rewardContainer(node))continue;
  const text=String(node.textContent||"").slice(0,1600);
  if(!TIMER_TEXT.test(text))continue;
  detected=true;LiminalShared.report("zeta_interstitial");diag("zeta_interstitial_detected");suppress(node);
 }
 return detected;
}
LiminalShared.subscribe(settings=>{
 if(!LiminalShared.enabled(settings,"zeta")){
  observer?.disconnect();observer=null;sessionLogged=false;return;
 }
 if(!sessionLogged){diag("zeta_session");sessionLogged=true;}
 scan();
 if(!observer){
  observer=new MutationObserver(()=>scan());
  observer.observe(document.documentElement||document,{subtree:true,childList:true});
 }
});
window.addEventListener("pagehide",()=>observer?.disconnect(),{once:true});
})();
