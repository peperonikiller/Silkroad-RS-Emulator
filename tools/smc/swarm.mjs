import { spawn } from "node:child_process";
import { freemem } from "node:os";
import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const defaults = { enabled:false, mcp:false, scenario:"crowd", players:4, seconds:60, rate:1, interval:2000 };
const scenarios = ["population","crowd","score","flag","capture","apply","siege"];
const between = (n,min,max) => Number.isSafeInteger(n) && n>=min && n<=max;
function valid(s) {
    return s && typeof s.enabled==="boolean" && typeof (s.mcp??false)==="boolean" && scenarios.includes(s.scenario)
        && between(s.players,1,s.scenario==="population"?975:64) && between(s.seconds,10,10800) && between(s.rate,1,8)
        && between(s.interval,1000,10000) && s.players <= (s.seconds-5)*s.rate
        && (!["apply","siege"].includes(s.scenario) || s.players%2===0);
}
export function swarmManager(dir,root,exe,audit,launch=spawn) {
    const file=join(dir,"swarm.json");
    let revision=0, settings={...defaults}, child, watchdog, force, run=null;
    const fields=s=>Object.fromEntries(Object.keys(defaults).map(k=>[k,s[k]??defaults[k]]));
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
    function order(body) {
        if(!child||run.stage!=="running"||force)return fail("No running Swarm.");
        const {order,first,last,target}=body;
        const cmd={order};
        if(!["pause","resume"].includes(order)){
            if(!["hold","normal","patrol","leave","focus"].includes(order)
                ||!between(first,1,run.players)||!between(last,first,run.players))return fail("Invalid roster range or order.",400);
            if(order==="patrol"&&(!["crowd","population"].includes(run.scenario)||last-first>=64))return fail("Patrol up to 64 crowd or population players at a time.",400);
            if(order==="focus"){
                if(["population","crowd","apply"].includes(run.scenario)||!between(target,1,run.players))return fail("Choose a roster opponent during a battle.",400);
                cmd.target=target;
            }
            Object.assign(cmd,{first,last});
        }
        if(!child.stdin.writable||child.stdin.writableNeedDrain)return fail("Runner busy.");
        child.stdin.write(JSON.stringify(cmd)+"\n");
        run.lastOrder=cmd;
        return [200,view()];
    }
    function change(body){
        if(body?.action==="stop"){stop("Stopped by admin");return [200,view()];}
        if(body?.revision!==revision)return fail("Settings changed. Reload Swarm.");
        if(body.action==="order")return order(body);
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
        if(freemem()<2*1024**3)return fail("Less than 2 GiB of available memory.");
        child=launch(exe,[scenario,players,seconds,rate,interval].map(String),{
            cwd:root,windowsHide:true,stdio:["pipe","pipe","ignore"]
        });
        run={scenario,players,seconds,started:Date.now(),stage:"preparing"};
        let buffer="", previous;
        const safety=setInterval(()=>{
            if(freemem()<2*1024**3)stop("Available memory below 2 GiB");
            else if(run.runningAt && Date.now()-run.updated>15000)stop("No runner heartbeat");
        },2000);
        safety.unref();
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
                if(!["preparing","running","draining","finished"].includes(stat?.stage))continue;
                if(!force)run.stage=stat.stage;
                if(stat.stage==="running"&&!run.runningAt)run.runningAt=Date.now();
                run.updated=Date.now();
                run.paused=stat.paused===true;
                run.capacityHold=stat.capacityHold===true;
                if(previous && stat.frames>=previous.frames && run.updated>previous.at)
                    run.framesPerSecond=Math.round((stat.frames-previous.frames)*1000/(run.updated-previous.at));
                previous={frames:stat.frames,at:run.updated};
                for(const k of ["peak","p95","frames","left","sessions","reservations","online","joined","failed","accepted","rejected","actions","transfers","moves","attempts","loginMs"]){
                    if(Number.isSafeInteger(stat[k]))run[k]=stat[k];
                }
            }
        });
        child.on("error",()=>{run.reason="Could not run Swarm. Check the local installation.";});
        child.once("close",code=>{
            clearInterval(safety);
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
        watchdog=setTimeout(()=>stop("Runner time limit"),(seconds+110)*1000);
        watchdog.unref();
        return [200,view()];
    }
    function mcp(name,args){
        if(name==="swarm_status")return [200,view()];
        if(!settings.mcp||!settings.enabled)return fail("Enable Swarm and local MCP in the admin portal first.");
        const action=({swarm_start:"start",swarm_stop:"stop",swarm_order:"order"})[name];
        if(!["start","stop","order"].includes(action))return fail("Unknown Swarm tool.",400);
        const [code,data]=change({...args,action,revision:action==="start"?args.revision:revision});
        if(code===200)audit("swarm-mcp-"+action,{scenario:settings.scenario,players:settings.players,order:run?.lastOrder});
        return [code,data];
    }
    return {view,change,mcp};
}
