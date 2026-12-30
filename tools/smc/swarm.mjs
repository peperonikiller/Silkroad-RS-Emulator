import { spawn } from "node:child_process";
import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const defaults = { enabled:false, scenario:"crowd", players:4, seconds:60, rate:1, interval:2000 };
const scenarios = ["crowd","score","flag","capture","apply","siege"];
const between = (n,min,max) => Number.isSafeInteger(n) && n>=min && n<=max;
function valid(s) {
    return s && typeof s.enabled==="boolean" && scenarios.includes(s.scenario)
        && between(s.players,1,64) && between(s.seconds,10,10800) && between(s.rate,1,4)
        && between(s.interval,1000,10000) && s.players <= (s.seconds-5)*s.rate
        && (!["apply","siege"].includes(s.scenario) || s.players%2===0);
}
export function swarmManager(dir,root,exe,audit,launch=spawn) {
    const file=join(dir,"swarm.json");
    let revision=0, settings={...defaults}, child, watchdog, force, run=null;
    const fields=s=>Object.fromEntries(Object.keys(defaults).map(k=>[k,s[k]]));
    if(existsSync(file)){
        try {
            const saved=JSON.parse(readFileSync(file,"utf8"));
            if(!valid(saved.settings)||!between(saved.revision,0,Number.MAX_SAFE_INTEGER)) throw Error();
            settings=fields(saved.settings);
            revision=saved.revision;
        } catch { audit("swarm-invalid-settings",{}); }
    }
    const view=()=>({revision,settings,run,active:!!child,installed:existsSync(exe)});
    const fail=(error,status=409)=>[status,{error}];
    function stop(reason){
        if(!child||force)return;
        run.stage="stopping";
        run.reason=reason;
        child.stdin.end();
        force=setTimeout(()=>child?.kill(),5000);
        force.unref();
    }
    function change(body){
        if(body?.action==="stop"){stop("Stopped by admin");return [200,view()];}
        if(body?.revision!==revision)return fail("Settings changed. Reload Swarm.");
        if(body.action==="save"){
            if(!valid(body.settings))return fail("Check the limits and allow at least five seconds after sign-in. Fortress runs need an even player count.",400);
            const next=fields(body.settings);
            if(child && next.enabled)return fail("Stop this run before editing it.");
            writeFileSync(file+".tmp",JSON.stringify({settings:next,revision:revision+1}),{mode:0o600});
            renameSync(file+".tmp",file);
            revision++;
            settings=next;
            if(!settings.enabled)stop("Disabled by admin");
            return [200,view()];
        }
        if(body.action!=="start"||body.confirm!==settings.scenario)return fail("Confirm the selected live scenario.",400);
        if(!settings.enabled||child||!existsSync(exe))return fail("Swarm is disabled, running, or missing its runner.");
        const {scenario,players,seconds,rate,interval}=settings;
        child=launch(exe,[scenario,players,seconds,rate,interval].map(String),{
            cwd:root,windowsHide:true,stdio:["pipe","pipe","ignore"]
        });
        run={scenario,players,seconds,started:Date.now(),stage:"preparing"};
        let buffer="";
        child.stdin.on("error",()=>{});
        child.stdout.setEncoding("utf8");
        child.stdout.on("data",chunk=>{
            buffer+=chunk;
            if(buffer.length>65536){buffer="";stop("Invalid runner output");return;}
            const lines=buffer.split("\n");
            buffer=lines.pop();
            for(const line of lines){
                let stat;
                try{stat=JSON.parse(line);}catch{continue;}
                if(!["preparing","running","finished"].includes(stat?.stage))continue;
                if(!force)run.stage=stat.stage;
                if(stat.stage==="running"&&!run.runningAt)run.runningAt=Date.now();
                for(const k of ["online","joined","failed","accepted","rejected","actions","transfers","moves","attempts","loginMs"]){
                    if(Number.isSafeInteger(stat[k]))run[k]=stat[k];
                }
            }
        });
        child.on("error",()=>{run.reason="Could not run Swarm. Check the local installation.";});
        child.once("close",code=>{
            clearTimeout(watchdog);
            clearTimeout(force);
            child=force=null;
            run.online=0;
            run.ended=Date.now();
            if(run.stage==="stopping")run.stage="stopped";
            else if(code!==0||run.stage!=="finished"){
                run.stage="failed";
                run.reason??="Check the local agent, test accounts, settings and game files.";
            }
            audit("swarm-result",{...run});
        });
        watchdog=setTimeout(()=>stop("Runner time limit"),(seconds+60)*1000);
        watchdog.unref();
        return [200,view()];
    }
    return {view,change};
}
