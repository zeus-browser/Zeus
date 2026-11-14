// Prime v0.4 correction: MAIN-world hooks modeled on the behavior needed by
// contemporary community filters, but implemented locally and independently.
(()=>{
 "use strict";
 if(globalThis.__LiminalPrimeMainV040)return;
 const core=globalThis.__LiminalPrimeSanitizerCore;
 if(!core)return;
 Object.defineProperty(globalThis,"__LiminalPrimeMainV040",{value:true});

 const emit=kind=>{
  try{window.dispatchEvent(new CustomEvent("liminal-prime-sanitized",{detail:{kind}}));}catch{}
 };

 const nativeParse=JSON.parse;
 JSON.parse=new Proxy(nativeParse,{
  apply(target,thisArg,args){
   const value=Reflect.apply(target,thisArg,args);
   if(core.pruneJson(value))emit("json");
   return value;
  }
 });

 if(typeof Response==="function"){
  const nativeJson=Response.prototype.json;
  const nativeText=Response.prototype.text;
  if(typeof nativeJson==="function"){
   Response.prototype.json=async function(...args){
    const value=await Reflect.apply(nativeJson,this,args);
    if(core.pruneJson(value))emit("json");
    return value;
   };
  }
  if(typeof nativeText==="function"){
   Response.prototype.text=async function(...args){
    const text=await Reflect.apply(nativeText,this,args);
    const out=core.sanitizeText(text);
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
    if(core.pruneXmlDocument(doc))emit("mpd");
    return doc;
   }
  };
 }

 if(typeof XMLHttpRequest==="function"){
  const NativeXHR=XMLHttpRequest;
  globalThis.XMLHttpRequest=class extends NativeXHR{
   get response(){
    const value=super.response;
    if(isPrimeJsonResponse(this,value)&&core.pruneJson(value))emit("json");
    if(value&&typeof value==="object"&&value.documentElement&&core.pruneXmlDocument(value))emit("mpd");
    if(typeof value==="string"){
     const out=core.sanitizeText(value);
     if(out.changed){emit(out.kind);return out.text;}
    }
    return value;
   }
   get responseText(){
    const value=super.responseText;
    const out=core.sanitizeText(value);
    if(out.changed)emit(out.kind);
    return out.text;
   }
  };
 }

 function isPrimeJsonResponse(xhr,value){
  return xhr?.responseType==="json"&&value!==null&&typeof value==="object";
 }
})();
