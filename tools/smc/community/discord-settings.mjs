import {readFileSync,statSync,writeFileSync,renameSync,rmSync} from "node:fs";
import {randomUUID} from "node:crypto";
import {join} from "node:path";
import {InputError,requireThat} from "./accounts.mjs";
import {protect} from "./mail.mjs";
import {validateRoles} from "./discord-roles.mjs";

const channels={stats:"Private stats",status:"Server status",globals:"Globals"};
const labels={app:"Application",guild:"Server",...channels};
const roleNames={members:"Members",player:"Player",gm:"[GM]",staff:"Staff"};
const valid=value=>typeof value==="string"&&/^[1-9]\d{16,19}$/.test(value);
const stamp=file=>statSync(file,{throwIfNoEntry:false,bigint:true})?.mtimeNs.toString()??"new";

export function roleMapping(dir,config){
    if(Object.hasOwn(config,"roles"))return config.roles;
    const file=join(dir,"discord-roles-"+config.guild+".json");
    return statSync(file,{throwIfNoEntry:false})?JSON.parse(readFileSync(file,"utf8")):null;
}

function ids(fields,source){
    return Object.fromEntries(Object.entries(fields).map(([key,name])=>{
        requireThat(valid(source?.[key]),name+" ID must contain 17 to 20 digits.");
        return [key,source[key]];
    }));
}

function candidate(body,old){
    const next=ids(labels,body);
    for(const key of ["token","secret"]){
        const raw=body[key]??"";
        requireThat(typeof raw==="string","Check the credentials.");
        const value=raw.trim()||(old?.app===next.app&&old[key]);
        requireThat(typeof value==="string"&&/^[!-~]{16,512}$/.test(value),
            key==="token"?"Enter the raw bot token without a Bot prefix.":"Enter the OAuth2 client secret.");
        next[key]=value;
    }
    requireThat(typeof body.subscriptions==="boolean"&&typeof body.syncRoles==="boolean","Check sync options.");
    requireThat(body.worldAlerts===undefined||typeof body.worldAlerts==="boolean","Check world alerts.");
    next.worldAlerts=body.worldAlerts??old?.worldAlerts??false;
    next.subscriptions=body.subscriptions;
    next.roles=body.syncRoles?ids(roleNames,body.roles):null;
    if(next.roles)requireThat(new Set(Object.values(next.roles)).size===4,"Choose four distinct roles.");
    return next;
}

// Read-only preflight. Never follow redirects, echo Discord errors or publish a test message.
async function check(config,request,host){
    const signal=AbortSignal.timeout(12000);
    async function get(path,message){
        try{
            const res=await request("https://discord.com/api/v10/"+path,{
                headers:{authorization:"Bot "+config.token,"User-Agent":"DiscordBot (https://"+host+", 1.0)"},redirect:"error",signal});
            if(res.ok)return await res.json();
            if(res.status===429)throw new InputError(429,"Discord is busy. Wait a minute and retry.");
        }catch(error){
            if(error instanceof InputError)throw error;
            throw new InputError(503,"Could not reach Discord. Retry shortly.");
        }
        throw new InputError(400,message);
    }
    const me=await get("users/@me","Discord rejected the bot token.");
    requireThat(me?.bot&&me.id===config.app,"The bot does not match this application ID.");
    await Promise.all(Object.entries(channels).map(async ([key,label])=>{
        const channel=await get("channels/"+config[key],"Check bot access to the "+label+" channel.");
        requireThat(channel?.guild_id===config.guild&&[0,5].includes(channel.type),
            label+" must be a text or announcement channel on this server.");
    }));
    if(config.roles){
        const roles=await get("guilds/"+config.guild+"/roles","Check the bot installation and server ID.");
        try{validateRoles(config.roles,roles)}
        catch{throw new InputError(400,"Check the four role names and IDs. Automatic roles need zero server permissions.")}
    }
    if(config.roles||config.subscriptions)
        await get("guilds/"+config.guild+"/members?limit=1","Enable Server Members Intent in the Discord Developer Portal.");
}

export function discordSettings({dir,host,state,seal=protect,request=fetch}){
    const file=join(dir,"discord.protected");
    async function load(revision){
        if(revision==="new")return null;
        try{
            const config=JSON.parse(await seal(readFileSync(file,"utf8").trim(),true));
            ids(labels,config);
            if(!config.secret||!config.token)throw Error();
            return config;
        }catch{throw new InputError(503,"Cannot read the protected Discord settings. Check the Windows service account.")}
    }
    function unchanged(revision){
        requireThat(revision===stamp(file),"Discord settings changed. Reload before saving.",409);
    }
    return {
        async view(){
            const revision=stamp(file),config=await load(revision);
            let roles=null,roleError=false;
            if(config){
                try{
                    const mapping=roleMapping(dir,config);
                    if(mapping)roles=ids(roleNames,mapping);
                }catch{roleError=true}
            }
            unchanged(revision);
            return {revision,host,configured:!!config,paused:!!config?.paused,
                connected:!!config&&!config.paused&&state(revision),subscriptions:!!config&&config.subscriptions!==false,
                worldAlerts:config?.worldAlerts===true,roles,roleError,...(config?ids(labels,config):{})};
        },
        async update(body){
            const {revision,action}=body;
            requireThat(["save","check","pause"].includes(action),"Invalid settings operation.");
            unchanged(revision);
            const old=await load(revision);
            let next;
            if(action==="pause"){
                requireThat(old&&!old.paused,"Discord is not enabled.");
                next={...old,paused:true};
            }else{
                next=candidate(body,old);
                await check(next,request,host);
                if(action==="check")return {ok:true};
            }
            const encrypted=await seal(JSON.stringify(next));
            unchanged(revision);
            const temp=file+"."+randomUUID()+".tmp";
            try{
                writeFileSync(temp,encrypted,{mode:0o600,flag:"wx"});
                renameSync(temp,file);
            }finally{rmSync(temp,{force:true})}
            return {ok:true};
        }
    };
}
