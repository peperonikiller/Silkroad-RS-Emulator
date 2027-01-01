import {randomUUID} from "node:crypto";
import {readFile,readdir,writeFile,rename,unlink} from "node:fs/promises";
import {join} from "node:path";
import {requireThat} from "./accounts.mjs";
import {uploads} from "./upload.mjs";

const bot="RustyRoadBot", source=bot+"-Source", launcher="RustyRoad-Launcher";
const legacy=[launcher+"-Patcher","Rusty-Multi-client"];
const products=["RustyRoad-Global",launcher,bot,...legacy,"RustyRoad-Press-Kit","RustyRoad","Rusty-Development-Bridge"];
const matches=(product,name)=>new RegExp("^"+product+"-[0-9]+(?:[.][0-9]+)+[.]zip$").test(name);

function text(value,max){
    requireThat(typeof value==="string"&&value.length<=max&&!/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/.test(value),"Invalid download text.",400);
    return value.trim();
}
function validate(product,input){
    requireThat(products.includes(product)&&typeof input?.hidden==="boolean","Unknown download or visibility.",400);
    const {hidden,pin}=input;
    requireThat(typeof pin==="string"&&(!pin||matches(product,pin)),"Select a listed ZIP.",400);
    return {hidden,pin,title:text(input.title,80),description:text(input.description,800)};
}

// One portal process owns the protected profile. Serialize saves and reject stale forms.
export function downloadManager(dir){
    const file=join(dir,"download-settings.json");
    let pending=Promise.resolve();
    async function read(){
        const content=await readFile(file,"utf8").catch(e=>{if(e.code!=="ENOENT")throw e});
        if(content===undefined)return {revision:"initial",items:{}};
        const {revision,items}=JSON.parse(content);
        requireThat(typeof revision==="string"&&items&&typeof items==="object"&&!Array.isArray(items),"Invalid download settings.",503);
        return {revision,items:Object.fromEntries(Object.entries(items).map(([p,v])=>[p,validate(p,v)]))};
    }
    async function scan(){
        const entries=await readdir(join(dir,"downloads"),{withFileTypes:true}).catch(e=>{
            if(e.code==="ENOENT")return [];
            throw e;
        });
        return entries.filter(f=>f.isFile()).map(f=>f.name).sort((a,b)=>b.localeCompare(a,"en",{numeric:true}));
    }
    async function snapshot(){
        await pending;
        const [{revision,items},files]=await Promise.all([read(),scan()]);
        const rows=[],selected=[];
        const hasLauncher=files.some(f=>matches(launcher,f));
        for(const product of products){
            const settings=items[product]??{hidden:false,pin:"",title:"",description:""};
            const choices=files.filter(name=>matches(product,name));
            const name=settings.pin||choices[0];
            const replaced=hasLauncher&&legacy.includes(product);
            const active=!settings.hidden&&!replaced&&choices.includes(name);
            const paired=product===bot&&name?name.replace(bot,source):null;
            const pairedSource=paired&&files.includes(paired)?paired:null;
            rows.push({product,...settings,choices,replaced,active,pairedSource});
            if(!active)continue;
            const entry={product,name};
            if(settings.title)entry.title=settings.title;
            if(settings.description)entry.description=settings.description;
            selected.push(entry);
            if(pairedSource)selected.push({product:source,name:pairedSource});
        }
        return {revision,rows,selected};
    }
    async function save(body){
        const product=body?.product;
        const value=validate(product,body);
        const current=await read();
        requireThat(body.revision===current.revision,"Another admin saved changes. Reload Downloads before editing.",409);
        if(value.pin&&!value.hidden)requireThat((await scan()).includes(value.pin),"That version is missing. Refresh the list.",409);
        current.items[product]=value;
        current.revision=randomUUID();
        const temp=file+"."+current.revision+".tmp";
        try{
            await writeFile(temp,JSON.stringify(current),{flag:"wx",mode:0o600});
            await rename(temp,file);
        }finally{await unlink(temp).catch(()=>{})}
        return {product,hidden:value.hidden,pin:value.pin};
    }
    function enqueue(task){
        const run=pending.then(task);
        pending=run.catch(()=>{});
        return run;
    }
    const receive=uploads(dir,(session,install)=>enqueue(async()=>{
        const current=await read();
        const {product,revision}=session;
        requireThat(current.revision===revision,"Another admin saved changes. Refresh before uploading.",409);
        const key=product===source?bot:product;
        const settings=current.items[key]??{hidden:false,pin:"",title:"",description:""};
        return install(async name=>{
            const result=await save({...settings,revision,product:key,pin:product===source?settings.pin:name});
            return {...result,uploaded:name};
        });
    }));
    async function upload(user,meta,body){
        requireThat(user?.admin===true,"Administrator required.",403);
        requireThat(products.includes(meta.product)||meta.product===source,"Unknown product.");
        if(Number(meta.offset)===0){
            requireThat((await read()).revision===meta.revision,"Refresh Downloads before uploading.",409);
        }
        return receive(user,meta,body);
    }
    async function manage(user,body){
        requireThat(user?.admin===true,"Administrator required.",403);
        if(body===undefined){
            const {revision,rows}=await snapshot();
            return {revision,rows};
        }
        return enqueue(()=>save(body));
    }
    return {snapshot,manage,upload};
}
