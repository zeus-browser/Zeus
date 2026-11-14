(()=>{"use strict";
// Prime Video DOM fallback: request-level ad-cue suppression lives in lib/prime-dnr.js.
// This adapter still touches only explicit skip UI. No encrypted stream access,
// no guessing movie time ranges, no broad acceleration through the DRM player.
const BUTTONS=[
 'button[data-testid="skip-ad-button"]',
 'button[aria-label="Skip Ad"]',
 'button[aria-label="Skip Ads"]',
 'button[aria-label="広告をスキップ"]'
];
let timer=null,lastSkip=0;
function tick(){
 const now=Date.now();if(now-lastSkip<1800)return;
 const button=BUTTONS.map(s=>document.querySelector(s)).find(Boolean)
   ||[...document.querySelectorAll("button")].find(b=>
      /^(広告をスキップ|skip\s+ads?)$/i.test((b.getAttribute("aria-label")||b.textContent||"").trim()));
 if(button&&button.getClientRects?.().length>0){
  button.click();lastSkip=now;LiminalShared.report("prime_skip");
 }
}
LiminalShared.subscribe(s=>{
 const enable=LiminalShared.enabled(s,"prime");
 if(!enable){if(timer){clearInterval(timer);timer=null;}return;}
 if(!timer)timer=setInterval(tick,1100);
});
window.addEventListener("pagehide",()=>{if(timer)clearInterval(timer);},{once:true});
})();
