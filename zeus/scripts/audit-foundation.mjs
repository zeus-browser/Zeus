// Read-only Zeus foundation check with optional Liminal provenance.
// This never copies Liminal code, private research, credentials or user files.
import assert from "node:assert/strict";
import {readFileSync,statSync,existsSync,mkdirSync,writeFileSync,realpathSync} from "node:fs";
import {createHash} from "node:crypto";
import {execFileSync} from "node:child_process";
import path from "node:path";
import {fileURLToPath} from "node:url";

export const zeusRoot=path.resolve(path.dirname(fileURLToPath(import.meta.url)),"../..");
const parent=path.resolve(zeusRoot,"..");
export const liminalRoot=process.env.ZEUS_LIMINAL_ROOT
 ? path.resolve(process.env.ZEUS_LIMINAL_ROOT)
 : existsSync(path.join(parent,"extension","manifest.json")) ? parent : null;
const readJson=file=>JSON.parse(readFileSync(file,"utf8"));
const git=(root,...args)=>execFileSync("git",["-C",root,...args],{encoding:"utf8"}).trim();
const digest=bytes=>createHash("sha256").update(bytes).digest("hex");
const requireInside=(root,rel)=>{
 assert.equal(typeof rel,"string");
 assert.ok(/^extension\/(?:content|lib|rules|vendor)\/[A-Za-z0-9._/-]+$/.test(rel)
  || rel==="extension/manifest.json" || rel==="extension/background.js",
  "only audited Liminal extension source files are allowed: "+rel);
 assert.ok(!rel.split("/").includes(".."),"directory traversal denied");
 const full=path.resolve(root,...rel.split("/"));
 assert.ok(path.relative(root,full)!==""&&!path.relative(root,full).startsWith(".."),
  "file must stay under the Liminal source checkout");
 const physical=realpathSync(full);
 assert.ok(!path.relative(realpathSync(root),physical).startsWith(".."),
  "source symlink cannot escape the Liminal checkout");
 assert.ok(statSync(physical).isFile(),"expected source file");
 return physical;
};

export function checkFoundation(){
 const product=readJson(path.join(zeusRoot,"zeus","product.json"));
 const assets=readJson(path.join(zeusRoot,"zeus","liminal-assets.json"));
 assert.equal(product.name,"Zeus");
 assert.equal(product.releaseEnabled,false);
 assert.equal(assets.mode,"read-only-inventory-no-source-copy");
 assert.equal(readJson(path.join(zeusRoot,"package.json")).private,true);
 assert.ok(readFileSync(path.join(zeusRoot,"LICENSE"),"utf8").includes("Mozilla Public License Version 2.0"));
 const normalize=root=>root.toLowerCase().replaceAll("\\","/");
 assert.equal(normalize(git(zeusRoot,"rev-parse","--show-toplevel")),
  normalize(realpathSync(zeusRoot)),"Zeus must have independent .git");
 const branch=git(zeusRoot,"branch","--show-current");
 assert.match(branch,/^(?:zeus\/main|feat\/zeus-[a-z0-9-]+)$/,
  "only Zeus main and scoped Zeus feature branches qualify");
 assert.equal(git(zeusRoot,"remote","get-url","upstream"),
  "https://github.com/zephium-browser/Zephium.git");
 assert.equal(git(zeusRoot,"remote","get-url","--push","upstream"),
  "zeus-upstream-push-disabled","direct push to upstream must stay disabled");
 assert.equal(git(zeusRoot,"cat-file","-t",product.upstreamBaseCommit),"commit");
 const ids=new Set(),paths=new Map();
 for(const site of assets.sites){
  assert.ok(/^[a-z0-9-]+$/.test(site.id));
  assert.ok(!ids.has(site.id),"duplicate site id");
  ids.add(site.id);
  assert.ok(site.sources?.length>0);
  for(const rel of site.sources){
   assert.ok(!paths.has(rel),"source assigned twice: "+rel);
   paths.set(rel,site.id);
  }
 }
 const expected=["prime-video","twitch","zeta","abema","tver","youtube","spotify","shared-infrastructure"];
 assert.deepEqual([...ids],expected);
 const standalone=liminalRoot===null;
 const notes=["READ_ONLY_SOURCE_CHECK","NO_PRIVATE_LOGS","NOT_A_CHROME_COMPATIBILITY_TEST"];
 const reports=[];
 let liminalGitHead=null;
 if(standalone){
  notes.push("LIMINAL_SOURCE_UNSET_STANDALONE");
 }else{
  assert.ok(readFileSync(path.join(liminalRoot,"LICENSE"),"utf8").includes("MIT License"));
  assert.equal(normalize(git(liminalRoot,"rev-parse","--show-toplevel")),
   normalize(realpathSync(liminalRoot)),"Liminal must remain independent");
  for(const [rel,site] of paths){
   const bytes=readFileSync(requireInside(liminalRoot,rel));
   reports.push({site,path:rel,sizeBytes:bytes.byteLength,sha256:digest(bytes)});
  }
  reports.sort((a,b)=>a.path.localeCompare(b.path,"en"));
  liminalGitHead=git(liminalRoot,"rev-parse","HEAD");
 }
 return {
  project:"Zeus",
  zeusGitHead:git(zeusRoot,"rev-parse","HEAD"),
  liminalGitHead,
  upstreamBase:product.upstreamBaseCommit,
  files:reports,
  summary:{siteGroups:ids.size,sourceFiles:reports.length,standalone},
  notes
 };
}

const isDirect=process.argv[1]&&path.resolve(process.argv[1])===fileURLToPath(import.meta.url);
if(isDirect){
 const mode=process.argv[2]??"--check";
 assert.ok(["--check","--snapshot"].includes(mode),"expected --check or --snapshot");
 const report=checkFoundation();
 if(mode==="--snapshot"){
  const out=path.join(zeusRoot,"zeus","reports","liminal-source-audit.json");
  mkdirSync(path.dirname(out),{recursive:true});
  writeFileSync(out,JSON.stringify(report,null,2)+"\n","utf8");
  console.log("ZEUS_LIMINAL_SOURCE_SNAPSHOT",out);
 }
 const node=process.versions.node.split(".").map(Number);
 const nodeOK=node[0]===24&&(node[1]>18||(node[1]===18&&node[2]>=0));
 console.log("ZEUS_SOURCE_AUDIT_OK",report.summary.sourceFiles,"files across",
  report.summary.siteGroups,"groups;",
  report.summary.standalone?"standalone Zeus repository":"both Git roots independent");
 console.log("TOOLCHAIN_NODE",process.version,nodeOK?"meets >=24.18":"UPGRADE_REQUIRED");
 console.log("BROWSER_BUILD_NOT_ATTESTED; NO_WINDOWS_BROWSER_OPERATION_PERFORMED");
}
