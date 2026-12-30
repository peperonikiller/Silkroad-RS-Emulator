import {readFileSync, renameSync, writeFileSync} from "node:fs";
import {join} from "node:path";
import {randomUUID} from "node:crypto";
import {baseline, milestone, phases, rows, statuses} from "./parity-catalog.mjs";
import {RequestError} from "./request.mjs";

// One operator process per settings directory, like the scheduler. Keep reviews
// outside the release tree. Stable IDs survive changes to the source inventory.
const limits = {owner:64, next:600, revision:40, test:800, evidence:1000};
function validate(row, value) {
    const fail = message => {throw new RequestError(400,message)};
    if (!value || !statuses.includes(value.status) ||
        (row.scope==="Custom") !== (value.status==="Custom")) fail("Choose a valid status for this scope.");
    const edit={status:value.status};
    for(const [key,max] of Object.entries(limits)) {
        const v=value[key] ?? "";
        if(typeof v!=="string" || v.length>max || /[\x00-\x08\x0b-\x1f\x7f]/.test(v))fail("Check "+key+" and its length.");
        edit[key]=v.trim();
    }
    if(value.pr!==null && value.pr!==undefined && (!Number.isSafeInteger(value.pr)||value.pr<1))fail("Enter a positive PR number.");
    edit.pr=value.pr??null;
    if(edit.revision && !/^[a-f0-9]{7,40}$/i.test(edit.revision))fail("Use a Git commit hash for the tested revision.");
    if(["Tested","Verified"].includes(edit.status) && !(edit.test && edit.revision))fail("Record the server revision and test result first.");
    if(edit.status==="Verified"){
        if(!edit.evidence || value.compared!==true)fail("Record the official comparison and confirm the match.");
        edit.compared=true;
    } else if(!edit.next)fail("Record the next check.");
    return edit;
}

export function parityTracker(dir){
    const file=join(dir,"parity-reviews.json");
    function read(){
        let saved;
        try {saved=JSON.parse(readFileSync(file,"utf8"))}
        catch(e){
            if(e.code==="ENOENT")return {version:"initial",edits:{}};
            throw new RequestError(503,"Cannot read parity reviews. Check the saved file before retrying.");
        }
        if(typeof saved?.version!=="string" || !saved.edits || typeof saved.edits!=="object" || Array.isArray(saved.edits))
            throw new RequestError(503,"Invalid review file. Restore the last backup.");
        for(const row of rows){
            if(Object.hasOwn(saved.edits,row.id)){
                const savedRow=saved.edits[row.id];
                saved.edits[row.id]={...validate(row,savedRow),updated:savedRow.updated};
            }
        }
        return saved;
    }
    function view(state=read()){
        return {version:baseline+"-"+state.version,baseline,milestone,phases,statuses,rows:rows.map(row=>({
            ...row,...state.edits[row.id],original:row.status
        }))};
    }
    function save(body){
        const row=rows.find(item=>item.id===body?.id);
        if(!row)throw new RequestError(400,"Unknown parity check.");
        const state=read();
        if(body.version!==baseline+"-"+state.version)
            throw new RequestError(409,"A review changed. Copy your notes, reload and compare before saving.");
        state.edits[row.id]={...validate(row,body),updated:new Date().toISOString()};
        state.version=randomUUID();
        try{
            writeFileSync(file+".tmp",JSON.stringify(state,null,2)+"\n",{mode:0o600});
            renameSync(file+".tmp",file);
        }catch{throw new RequestError(503,"Reviews could not be saved. Check the settings directory.")}
        return view(state);
    }
    return {view,save};
}
