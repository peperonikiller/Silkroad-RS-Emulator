// Rebuild the review inventory from a pinned Git tree, never from private host data.
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import assert from "node:assert/strict";
import { baseline, milestone, rows, statuses, phases } from "./smc/parity-catalog.mjs";

const git = (...args) => execFileSync("git", args, {encoding:"utf8",maxBuffer:32*1024*1024}).trimEnd();
const files = new Set(git("ls-tree","-r","--name-only",baseline).split("\n"));
const groups = new Map();
function group(file) {
    const [root,sub,part] = file.split("/");
    const area = root === "crates" ? sub : root === "tools" ? "tools/" + (part ? sub : "scripts")
        : root === "silkroad-agent" && sub === "src" ? "agent/" + (part.includes(".") ? "root" : part)
        : sub ? root : "Repository root";
    if (!groups.has(area)) groups.set(area,{files:0,tests:0,flags:0});
    return groups.get(area);
}
for(const file of files) group(file).files++;
const ids = new Set();
for(const row of rows){
    assert(/^[a-z0-9-]+$/.test(row.id) && !ids.has(row.id), row.id);
    ids.add(row.id);
    assert(phases[row.phase-1] && statuses.includes(row.status) && row.next.trim(),row.id);
    for(const file of [row.path,row.ref,row.note].filter(Boolean))assert(files.has(file),file);
    if(row.status==="Verified")assert(row.evidence && row.revision && row.test);
}
const flags = [];
// These are review leads. A test declaration doesn't establish a pass.
for(const [kind,pattern,paths] of [
    ["tests",String.raw`^[[:space:]]*(#\[(tokio::|async_std::)?test(\(|\])|test\()`,["*.rs","*.mjs","*.js"]],
    ["flags",String.raw`(TODO|FIXME|unimplemented!\(|todo!\(|^##+ (Not built|Unknown|Local choices|Unverified))`,["*.rs","*.mjs","*.js","*.py","*.sql","docs/*.md"]]
]){
    for(const match of git("grep","-n","-I","-E",pattern,baseline,"--",...paths).split("\n")){
        const [,file,line] = match.split(":");
        assert(files.has(file),file);
        group(file)[kind]++;
        if(kind==="flags") flags.push([file,line]);
    }
}
const quest = git("show",baseline+":docs/quest-coverage.tsv").split("\n").slice(1);
const cap = git("show",baseline+":silkroad-agent/conf/default.toml").match(/^max-level = (\d+)$/m)?.[1];
assert.equal(milestone,"Level "+cap,"Update the milestone and inventory snapshot together");
const available = quest.filter(line=>line.split("\t")[4]==="AVAILABLE").length;
const root="https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/"+baseline+"/";
const lines = [
    "# Server parity inventory", "",
    "Source snapshot ["+baseline.slice(0,8)+"]("+root+"ROADMAP.md). The scan counts all "+files.size+" tracked files, including migrations, data and notes. It found "+flags.length+" review markers. The "+rows.length+" scenarios below are a first manual selection. File counts, keyword hits and test declarations do not establish gameplay coverage.", "",
    "At level "+cap+", the quest index marks "+available+" of "+quest.length+" records available. Live completion, rewards and eligibility still require comparison.", "",
    "Rebuild with `node tools/parity-audit.mjs` after advancing the baseline in `tools/smc/parity-catalog.mjs`. Use `--check` to check this report. Saved admin reviews stay on the host.", "",
    "## Scenarios", "", "Source links point to the nearest service even for missing actions. The admin panel tracks subsequent tests, evidence and assignments.", ""
];
for(const [index,phase] of phases.entries()){
    lines.push("### "+(index+1)+" · "+phase,"","| Check | Scope | Baseline | Next comparison |","| --- | --- | --- | --- |");
    for(const row of rows.filter(r=>r.phase===index+1)){
        lines.push("| ["+row.name+"]("+root+row.path+") | "+row.scope+" | ["+row.status+"]("+root+row.ref+") | "+row.next+" |");
    }
    lines.push("");
}
lines.push("## Initial comparison notes", "", "These observations narrow the next test. They do not verify the full interaction.", "");
for(const row of rows.filter(r=>r.evidence || r.test)){
    const note=row.note?" [Local test note]("+root+row.note+")":"";
    lines.push("- **"+row.name+"** · "+(row.evidence || row.test)+note);
}
lines.push("","## Inventory by component","","| Component | Files | Test declarations | Review markers |","| --- | ---: | ---: | ---: |");
for (const [name,g] of [...groups].sort(([a],[b])=>a<b?-1:1)) lines.push("| "+name+" | "+g.files+" | "+g.tests+" | "+g.flags+" |");
lines.push("","## Review markers","","Inspect TODOs, unfinished code and documentation headings for local choices or open questions. Recheck current main before treating a marker as an open defect.","");
for (const [file,line] of flags) lines.push("- ["+file+" line "+line+"]("+root+file+"#L"+line+")");
const output=lines.join("\n")+"\n";
const target="docs/parity-audit.md";
if(process.argv.includes("--check")) assert(readFileSync(target,"utf8").replaceAll("\r\n","\n")===output,"Rebuild "+target);
else writeFileSync(target,output);
console.log(files.size,"files,",groups.size,"components,",rows.length,"scenarios,",flags.length,"markers");
