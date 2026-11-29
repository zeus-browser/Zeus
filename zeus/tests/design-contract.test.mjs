import test from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {createHash} from "node:crypto";
import {fileURLToPath} from "node:url";
import path from "node:path";

const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),"../..");
const read=rel=>readFileSync(path.join(root,rel));
const txt=rel=>read(rel).toString("utf8");
const product=JSON.parse(txt("zeus/product.json"));

test("Zeus owner-approved visual reference is the exact full-resolution image recorded in product authority",()=>{
 const {design}=product;
 assert.equal(design.ownerApprovalRequiredToChange,true);
 assert.equal(design.visualDirection,"Geometric Soft Futurism");
 const data=read(design.referenceImage);
 assert.equal(data.subarray(0,8).toString("hex"),"89504e470d0a1a0a");
 assert.equal(data.readUInt32BE(16),1672);
 assert.equal(data.readUInt32BE(20),941);
 assert.equal(createHash("sha256").update(data).digest("hex"),design.referenceImageSha256);
 const canonical=txt(design.canonical);
 assert.ok(canonical.includes("![Zeus Browser"));
 assert.ok(canonical.includes("ten visual anchors"));
 assert.ok(canonical.includes("explicit approval"));
});

test("Zeus design and product North Star are discoverable by every implementation agent",()=>{
 const design=product.design.canonical;
 const north=product.productNorthStar.canonical;
 for(const file of ["AGENTS.md","README.md","ZEUS.md"]){
  const content=txt(file);
  assert.ok(content.includes(design),file+" missing design canonical");
  assert.ok(content.includes(north),file+" missing product canonical");
 }
 assert.match(txt("AGENTS.md"),/Before changing UX, UI, theme or chrome/i);
 assert.match(txt("AGENTS.md"),/Before changing features, compatibility or native core/i);
});

test("Browser goal is Chrome practical compatibility with Rust core and WebView2, not Chrome engine rewrite",()=>{
 const p=product.productNorthStar;
 assert.equal(p.coreLanguage,"rust");
 assert.equal(p.windowsRenderer,"edge-webview2-chromium-family");
 assert.equal(p.browsingCompatibilityTarget,"chrome-like-behavior");
 assert.equal(p.extensionCompatibilityTarget,"mv3-evidence-gated");
 assert.equal(p.youtubeBaseline,"unmodified-zephium-native-stack");
 assert.equal(p.youtubeCurrentQaTreatment,"zephium-native-plus-zeus-guarded-midroll-skip-fallback");
 const native=txt("crates/zephium-engine/src/host/scriptlet_source.rs");
 assert.ok(native.includes('include_str!("native_site_adapters/youtube-midroll.js")'));
 assert.ok(native.includes('feature = "zeus"'));
 assert.equal(p.groundUpChromiumRewrite,false);
 assert.equal(product.releaseEnabled,false);
 const spec=txt(p.canonical);
 assert.match(spec,/Chromium-family engine/);
 assert.match(spec,/not a ground-up Rust rewrite/i);
 assert.match(spec,/Liminal Shield/);
 assert.match(spec,/Google account sync/);
});
