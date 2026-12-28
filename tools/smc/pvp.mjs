import {readFileSync, writeFileSync, renameSync, existsSync} from "node:fs";
import {join} from "node:path";
import {randomBytes} from "node:crypto";

// Order is part of the on-disk contract with arena/scheduler.rs.
const modes = [
    ["random","Battle Arena · Random",32, 0, 1],
    ["party","Battle Arena · Party",32, 30, 4],
    ["guild","Battle Arena · Guild",16, 60, 9],
    ["job","Battle Arena · Job",32, 90, 1],
    ["styria","Styria Clash",100, -120, 10],
    ["capture","Capture the Flag",8, -1140, 1],
    ["solo","Survival · Solo",32, 60, 2],
    ["survival","Survival · Party",16, 0, 1]
].map(([id,name,cap,offset,min],i)=>({id,name,cap,min,start:1140+offset,desk:i<5?0:i===5?1:2}));
export function defaults(){
    return {revision:"",events:modes.map(({cap,min,start},i)=>({
        source:"server",days:127,start,every:i===5?120:180,runs:i===5?12:1,
        signup:i===4||i>=6?60:10,minutes:i===4||i===5?20:i>=6?5:10,
        min,max:cap,level:i===4?70:20,group:i===1?4:i===2?9:1,wait:120,rules:3
    }))};
}
export function validate(body){
    if(!Array.isArray(body?.events)||body.events.length!==modes.length)throw Error("All eight event settings are required.");
    const busy=[new Map(),new Map(),new Map()];
    return body.events.map((row,i)=>{
        const {name,cap,desk}=modes[i];
        const check=(ok,msg)=>{if(!ok)throw Error(name+" · "+msg)};
        check(["server","off","custom"].includes(row?.source),"Choose a schedule.");
        const clean={source:row.source};
        function field(key,min,max){
            check(Number.isInteger(row[key])&&row[key]>=min&&row[key]<=max,key+" must be "+min+"–"+max+".");
            clean[key]=row[key];
        }
        field("days",1,127);field("start",0,1439);field("every",1,1440);field("runs",1,48);
        field("signup",1,180);field("minutes",1,i===5?20:i>=6?30:60);
        field("min",i===6?2:1,cap);field("max",row.min,cap);
        field("level",i===4?70:1,140);field("group",1,i===2?16:8);field("wait",0,1800);field("rules",1,3);
        check(![1,2,7].includes(i)||row.group<=row.max,"Group size exceeds team capacity.");
        check(row.start+(row.runs-1)*row.every<1440,"The last start must fall before midnight.");
        if(row.source==="custom"){
            const duration=row.signup+(i<6?row.minutes+2:0);
            for(let d=0;d<7;d++)if(row.days&(1<<d)){
                for(let r=0;r<row.runs;r++)for(let m=0;m<duration;m++){
                    const minute=(d*1440+row.start+r*row.every+m)%10080;
                    const other=busy[desk].get(minute);
                    check(!other,"Overlaps "+other+". Allow registration and, for battles, play time plus two minutes.");
                    busy[desk].set(minute,name);
                }
            }
        }
        return clean;
    });
}

export function pvpManager(dir){
    const path=join(dir,"pvp.json");
    function read(){
        if(!existsSync(path))return defaults();
        const saved=JSON.parse(readFileSync(path,"utf8"));
        if(!/^[\da-f]{24}$/.test(saved.revision))throw Error("Invalid PvP revision");
        return {revision:saved.revision,events:validate(saved)};
    }
    return {
        view(){
            let report=null;
            try{
                const data=JSON.parse(readFileSync(join(dir,"pvp-status.json"),"utf8"));
                if(Math.abs(Date.now()-data.at)<18000 && data.rows?.length===8)report=data;
            }catch{}
            return {...read(),modes,report};
        },
        save(body){
            const prior=read();
            if(body?.revision!==prior.revision)return [409,{error:"Another administrator saved changes. Reload before saving."}];
            let events;
            try{events=validate(body)}catch(e){return [400,{error:e.message}]}
            const revision=randomBytes(12).toString("hex");
            const temp=path+"."+revision+".tmp";
            writeFileSync(temp,JSON.stringify({revision,events})+"\n",{flag:"wx",mode:0o600});
            renameSync(temp,path);
            const old=validate(prior);
            const updates=modes.flatMap(({name},i)=>{
                const p=events[i];
                if(JSON.stringify(p)===JSON.stringify(old[i]))return [];
                return [name+" "+p.source+(p.source==="custom"?" · "+p.min+"–"+p.max+" players · "+p.runs+" window(s)":"")];
            });
            return [200,{revision,events,updates}];
        }
    };
}
