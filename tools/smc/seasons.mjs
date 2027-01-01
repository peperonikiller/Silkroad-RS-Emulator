import {readFileSync,writeFileSync,renameSync,existsSync} from "node:fs";
import {join} from "node:path";
import {randomBytes} from "node:crypto";

export const defaults=JSON.parse(readFileSync(new URL("seasons.json",import.meta.url),"utf8"));
const fields=Object.keys(defaults.events);
function check(ok,message){if(!ok)throw new RangeError(message)}
function integer(n,min,max,label){
    check(Number.isSafeInteger(n)&&n>=min&&n<=max,`${label} must be a whole number from ${min} to ${max}.`);
    return n;
}
export function validate(plan){
    check(plan?.events && plan.winter,"Incomplete event settings.");
    const events={};
    for(const kind of fields){
        const row=plan.events[kind];
        check(typeof row?.enabled==="boolean" && row.weights,"Choose the event and rewards.");
        const {enabled,start,end,chance,gap}=row;
        integer(start,0,4102444800000,"Start");
        integer(end,0,4102444800000,"End");
        check(!enabled && !start && !end || start>0 && end>start,"Enter both dates with the end after the start.");
        check(Number.isFinite(chance)&&chance>0&&chance<=100,"Enter a drop percentage above 0 and up to 100.");
        integer(gap,0,140,"Level gap");
        const weights={};
        for(const id of Object.keys(defaults.events[kind].weights))
            weights[id]=integer(row.weights[id],0,10000,"Prize weight");
        check(Object.keys(row.weights).length===Object.keys(weights).length && Object.values(weights).some(Boolean),"Choose at least one listed prize.");
        events[kind]={enabled,start,end,chance,gap,weights};
    }
    const winter={};
    winter.snowflakeGoal=integer(plan.winter.snowflakeGoal===undefined?0:plan.winter.snowflakeGoal,0,2147483640,"Snowflake goal");
    check(winter.snowflakeGoal%10===0,"Choose a multiple of 10 Snowflakes, or 0 for automatic.");
    for(const [key,min,max] of [["percent",20,20],["minutes",60,60],["interval",10,3600],["cap",1,500]])
        winter[key]=integer(plan.winter[key],min,max,key);
    check([110,120,130,140].includes(plan.winter.level),"Choose a supported winter boss level.");
    winter.level=plan.winter.level;
    const boxes=integer(plan.boxes,1,10,"Boxes per roll");
    check(/^[THANKS]{1,12}$/.test(plan.word)&&typeof plan.word==="string","Only T, H, A, N, K and S have item IDs in this client.");
    // A missing window means the installation still uses its legacy game schedule.
    // Keep Carnival separate from the three So-Ok drop and prize tables.
    let carnival=null;
    if(plan.carnival!=null){
        const {enabled,start,end}=plan.carnival;
        check(typeof enabled==="boolean","Choose whether to run Balloon Carnival.");
        integer(start,0,4102444800000,"Carnival start");
        integer(end,0,4102444800000,"Carnival end");
        check((!enabled&&!start&&!end)||(start>0&&end>start),"Enter both Carnival dates with the end after the start.");
        carnival={enabled,start,end};
    }
    return {events,winter,boxes,word:plan.word,carnival};
}
export function manager(dir,agent){
    const path=join(dir,"seasonal.json");
    function read(){
        if(!existsSync(path))return {...validate(defaults),revision:"initial"};
        const config=JSON.parse(readFileSync(path,"utf8"));
        return {...validate(config),revision:config.revision};
    }
    return {
        async view(){
            const config=read();
            let report=null;
            try{
                const [status,r]=await agent.call("world-report",{});
                if(status===200&&Math.abs(Date.now()-r.sampled)<30000)report=r.seasonal;
            }catch{}
            return {...config,names:defaults.names,report};
        },
        save(body,now=Date.now()){
            const previous=read();
            if(!body||body.revision!==previous.revision)return [409,{error:"Settings changed. Reload before saving."}];
            let plan;
            try{
                plan=validate(body);
                check(!previous.carnival || plan.carnival,"Reload to include the current Carnival schedule.");
                if(plan.carnival){
                    const row=plan.carnival,old=previous.carnival;
                    check(!row.enabled || row.end>now || (old?.enabled&&old.end===row.end&&old.start===row.start),
                        "Choose a future Carnival end time.");
                    if(old?.enabled && old.start<=now && now<old.end)
                        check(!row.enabled || row.start===old.start,"Pause Carnival before changing its start.");
                }
                for(const k of fields){
                    const row=plan.events[k],old=previous.events[k];
                    check(!row.enabled || row.end>now || (old.enabled&&row.end===old.end),"Choose a future end time.");
                    if(old.enabled && old.start<=now && now<old.end){
                        check(old.start===row.start,"Pause the event before changing its start.");
                        if(k==="letters")check(plan.word===previous.word,"Pause letters before changing the word.");
                    }
                }
            }catch(error){return [400,{error:error instanceof RangeError?error.message:"Invalid seasonal settings."}]}
            plan.revision=randomBytes(12).toString("hex");
            const temp=path+"."+process.pid+".tmp";
            writeFileSync(temp,JSON.stringify(plan)+"\n",{mode:0o600});
            renameSync(temp,path);
            return [200,plan];
        }
    };
}
