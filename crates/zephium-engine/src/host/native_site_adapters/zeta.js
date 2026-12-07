// Zeus native adaptation of reviewed Liminal content/zeta.js; MIT, see LICENSE.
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
const MODAL_SELECTOR="div[role='dialog'],[aria-modal='true'],div.fixed";
const DIALOG_SELECTOR=MODAL_SELECTOR+",[role='presentation']";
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
 return true;
}
function scan(){
 for(const frame of document.querySelectorAll(AD_FRAME_SELECTOR)){
  if(rewardContainer(frame.parentElement))continue;
  const overlay=overlayFor(frame);
  suppress(overlay);
 }
 const countdowns=[];
 for(const node of document.querySelectorAll(DIALOG_SELECTOR)){
  if(node.dataset?.liminalZetaSuppressed==="1")continue;
  if(looksLikeZetaPassInterstitialText(textOf(node))){
   const overlay=looksFixed(node)?node:overlayFor(node);
   suppress(overlay);
  }
  if(node.matches?.(MODAL_SELECTOR))countdowns.push(node);
 }
 for(const control of document.querySelectorAll("button,[role='button']")){
  if(!ZETA_PASS_CONTINUE_TEXT.test(textOf(control)))continue;
  const overlay=overlayFor(control);
  if(!overlay||!looksLikeZetaPassInterstitialText(textOf(overlay))||overlay.dataset?.liminalZetaSuppressed==="1")continue;
  suppress(overlay);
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
  suppress(overlay);
  break;
 }
 // Fallback for zeta-owned countdown shells where the Google frame was already detached.
 for(const node of countdowns){
  if(node.dataset?.liminalZetaSuppressed==="1"||rewardContainer(node))continue;
  const text=String(node.textContent||"").slice(0,1600);
  if(TIMER_TEXT.test(text))suppress(node);
 }
}

let scheduled=false,hidden=false;
function runScheduledScan(){
 scheduled=false;
 if(!hidden)scan();
}
scan();
const observer=new MutationObserver(records=>{
 if(hidden||scheduled||!records.some(record=>
  record.type==="attributes"
   ? record.target.dataset?.liminalZetaSuppressed!=="1"&&
     (record.attributeName==="role"||record.attributeName==="aria-modal"||record.target.matches?.(DIALOG_SELECTOR))
   : Array.from(record.addedNodes).some(node=>node.nodeType===1)
 ))return;
 scheduled=true;
 if(typeof requestAnimationFrame==="function")requestAnimationFrame(runScheduledScan);
 else if(typeof queueMicrotask==="function")queueMicrotask(runScheduledScan);
 else Promise.resolve().then(runScheduledScan);
});
observer.observe(document.documentElement||document,{
 subtree:true,childList:true,attributes:true,attributeFilter:["role","aria-modal","class","style"]
});
window.addEventListener("pagehide",()=>{hidden=true;observer.disconnect();},{once:true});
})();
