// No names, account IDs or individual balances are stored. The private series
// covers character purses only. Transfers to and from storage change this total.
import {readFile,rename,writeFile} from "node:fs/promises";
import {join} from "node:path";

const interval=10*60_000, week=7*86_400_000;
export function economyMonitor(pool,server,dir){
    const file=join(dir,"gold-"+server+".json");
    let series=[], loaded=false, busy=false, failed=false;
    async function sample(now=Date.now()){
        if(busy)return;
        busy=true;
        try{
            if(!loaded){
                try {
                    const raw=JSON.parse(await readFile(file,"utf8"));
                    if(!Array.isArray(raw)||!raw.every(p=>Number.isSafeInteger(p?.at)&&
                        Number.isSafeInteger(p.count)&&p.count>=0&&/^\d{1,40}$/.test(p.total)))throw Error("Invalid series");
                    series=raw.filter(p=>p.at>=now-week&&p.at<=now).map(({at,count,total})=>({at,count,total}));
                } catch(e){if(e.code!=="ENOENT")throw e}
                loaded=true;
            }
            if(now-(series.at(-1)?.at||0)<interval)return;
            const {rows:[p]}=await pool.query(
                "SELECT count(*)::int AS count, coalesce(sum(gold),0)::text AS total FROM characters WHERE server_id=$1 AND deletion_end IS NULL",
                [server]);
            if(!Number.isSafeInteger(p.count)||p.count<0||!/^\d{1,40}$/.test(p.total))throw Error("Invalid total");
            const next=[...series.filter(p=>p.at>=now-week),{at:now,count:p.count,total:p.total}];
            await writeFile(file+".tmp",JSON.stringify(next),{mode:0o600});
            await rename(file+".tmp",file);
            series=next;
            failed=false;
        }catch{failed=true}
        finally{busy=false}
    }
    function view(now=Date.now()){
        const last=series.at(-1);
        if(!last)return {failed,series:[]};
        const hour=series.findLast(s=>last.at-s.at>=3600000);
        const change=hour&&last.at-hour.at<=4500000&&BigInt(hour.total)>0n?
            Number((BigInt(last.total)-BigInt(hour.total))*10000n/BigInt(hour.total))/100:null;
        const stale=failed||now-last.at>2*interval;
        return {series,stale,change,review:!stale&&change>=5&&hour.count===last.count};
    }
    return {sample,view};
}
