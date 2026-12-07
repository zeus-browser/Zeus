import test from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import path from "node:path";
import {checkFoundation,zeusRoot,liminalRoot} from "../scripts/audit-foundation.mjs";

test("Zeus has an independent Git root and audits Liminal when available",()=>{
 const r=checkFoundation();
 assert.equal(r.project,"Zeus");
 assert.equal(r.summary.siteGroups,8);
 if(liminalRoot===null){
  assert.equal(r.summary.standalone,true);
  assert.equal(r.liminalGitHead,null);
  assert.ok(r.notes.includes("LIMINAL_SOURCE_UNSET_STANDALONE"));
 }else{
  assert.equal(r.summary.standalone,false);
  assert.notEqual(zeusRoot,liminalRoot);
  assert.ok(r.summary.sourceFiles>=25);
  assert.ok(r.files.every(f=>/^[a-f0-9]{64}$/.test(f.sha256)));
 }
});

test("Zeus source inventory never reads private FULL gzip, sessions or external credentials",()=>{
 const r=checkFoundation();
 if(liminalRoot===null){
  assert.equal(r.summary.sourceFiles,0);
  assert.deepEqual(r.files,[]);
  return;
 }
 for(const file of r.files){
  assert.match(file.path,/^extension\//);
  assert.doesNotMatch(file.path,/JSON|research|\.json\.gz|\.env|\.git/);
 }
 assert.equal(new Set(r.files.map(f=>f.path)).size,r.files.length);
});

test("Zeus product is named but not falsely declared tested or ready to distribute",()=>{
 const product=JSON.parse(readFileSync(path.join(zeusRoot,"zeus/product.json"),"utf8"));
 assert.equal(product.name,"Zeus");
 assert.equal(product.releaseEnabled,false);
 assert.equal(product.stage,"windows-native-qa-partial-ui-migration-not-for-distribution");
});
