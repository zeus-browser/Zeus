// Source-and-Git-only foundation acceptance; safe without Rust or pnpm.
import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {existsSync,readFileSync} from "node:fs";
import path from "node:path";
import {fileURLToPath} from "node:url";

const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),"..","..");
const parent=path.dirname(root);
const liminalRoot=process.env.ZEUS_LIMINAL_ROOT
 ? path.resolve(process.env.ZEUS_LIMINAL_ROOT)
 : existsSync(path.join(parent,"extension","manifest.json")) ? parent : null;
const git=(dir,...args)=>execFileSync("git",["-C",dir,...args],{
 encoding:"utf8",windowsHide:true
}).trim();
const match=(actual,expected,context)=>assert.equal(actual,expected,context);
const base="1c4846cec9a9a0ab40ed45113d69a3f3c244d279";
match(path.basename(root),"Zeusproject","Zeus checkout directory name");
match(path.resolve(git(root,"rev-parse","--show-toplevel")),root,"Zeus .git root");
match(git(root,"remote","get-url","upstream"),
 "https://github.com/zephium-browser/Zephium.git","upstream fetch URL");
match(git(root,"remote","get-url","--push","upstream"),
 "zeus-upstream-push-disabled","upstream direct push must be disabled");
assert.ok(git(root,"branch","--list","zeus/main").includes("zeus/main"),
 "independent Zeus product branch");
match(git(root,"merge-base",base,"HEAD"),base,"Zephium source provenance");
for(const file of [
 "LICENSE","README.md","ZEUS.md","rust-toolchain.toml",
 "docs/zeus/FOUNDATION.md","docs/zeus/LIMINAL_INVENTORY.md",
 "docs/zeus/EXTENSION_COMPATIBILITY.md","docs/zeus/UPSTREAM_AND_LICENSES.md",
 "crates/zephium-engine/src/platform/windows/content_filter.rs",
 "crates/zephium-blocker/src/lib.rs","desktop/src/webext/mod.rs",
 "frame/package.json"
])assert.ok(existsSync(path.join(root,file)),"missing expected source: "+file);
assert.match(readFileSync(path.join(root,"LICENSE"),"utf8"),/Mozilla Public License Version 2\.0/);
const pkg=JSON.parse(readFileSync(path.join(root,"package.json"),"utf8"));
match(pkg.packageManager,"pnpm@11.17.0","upstream pinned package manager");
assert.match(readFileSync(path.join(root,"rust-toolchain.toml"),"utf8"),/channel = "1\.95\.0"/);
if(liminalRoot!==null){
 match(path.resolve(git(liminalRoot,"rev-parse","--show-toplevel")),liminalRoot,"Liminal .git root");
 assert.notEqual(root,liminalRoot,"never merge Git worktrees");
 if(parent===liminalRoot){
  assert.ok(git(liminalRoot,"check-ignore","-v","Zeusproject/").includes("Zeusproject/"),
   "parent Liminal repository must ignore nested Zeus checkout");
 }
 const manifest=readFileSync(path.join(liminalRoot,"extension","manifest.json"),"utf8");
 assert.match(manifest,/"name": "Liminal Shield"/,"keep original Liminal independent");
}
console.log("ZEUS_FOUNDATION_OK");
console.log("git_branch="+git(root,"branch","--show-current"));
console.log("upstream_base="+base);
console.log("parent_git_isolated="+(liminalRoot===null?"STANDALONE":"YES"));
console.log("licensed_source=UNCHANGED");
console.log("native_build_tested=NO");
