import {createHash} from "node:crypto";
import {execFile} from "node:child_process";
import {promisify} from "node:util";
import {readFile, mkdtemp, rm, readdir,open} from "node:fs/promises";
import {join} from "node:path";
import {tmpdir} from "node:os";
import {pipeline} from "node:stream/promises";
import {PNG} from "pngjs";
import MarkdownIt from "markdown-it";
import {requireThat,transaction,field} from "./accounts.mjs";

// Only embed curated public assets. No trackers, arbitrary local API calls or data URLs.
export const guideImages=["start","training","field","protection"].map(id=>"/community/guides/bot-"+id+".png");
const md=MarkdownIt({html:false,linkify:false,maxNesting:12});
const validate=md.validateLink,renderImage=md.renderer.rules.image;
md.validateLink=url=>(guideImages.includes(url)||/^(?:https:\/\/|#)/i.test(url))&&validate(url);
md.renderer.rules.image=(tokens,i,...args)=>{
    const token=tokens[i],src=token.attrGet("src");
    if(!guideImages.includes(src))return md.utils.escapeHtml(token.content);
    token.attrSet("loading","lazy");
    return `<a href="${src}" target="_blank" rel="noopener noreferrer">${renderImage(tokens,i,...args)}</a>`;
};
export const markdown=text=>md.render(text);

function picture(value){
    requireThat(typeof value==="string"&&value.length===640000&&/^[A-Za-z0-9+/]+$/.test(value),"Invalid crop.");
    const data=Buffer.from(value,"base64");
    requireThat(data.length===480000);
    return PNG.sync.write({width:400,height:300,data});
}
export function extras({pool,server,dir,root,agent}){
    const results=new Map(),active=new Map();
    let queue=Promise.resolve(),files;
    function cached(key,create){
        if(results.has(key))return results.get(key);
        if(active.has(key))return active.get(key);
        requireThat(active.size<24,"Preview service busy.",503);
        const task=create().then(data=>{
            if(results.size>=100)results.delete(results.keys().next().value);
            results.set(key,data);
            return data;
        }).finally(()=>active.delete(key));
        active.set(key,task);return task;
    }
    async function gear(path,u,n){
        requireThat(u,"Sign in first.",401);
        requireThat(Number.isSafeInteger(n)&&n>0);
        if(path==="item"){
            const valid=await pool.query(`SELECT 1 FROM characters c JOIN character_items i ON c.id=i.character_id
               WHERE c.user_id=$1 AND c.server_id=$2 AND c.deletion_end IS NULL AND i.item_obj_id=$3 AND i.slot BETWEEN 0 AND 16 LIMIT 1`,[u.id,server,n]);
            requireThat(valid.rowCount,"Item unavailable.",404);
            return cached("item"+n,async()=>{
                const [status,items]=await agent.call("items",{term:String(n)});
                const item=status===200&&items.find(i=>i.id===n);
                requireThat(item?.icon,"Icon unavailable.",404);
                return Buffer.from(item.icon,"base64");
            });
        }
        const {rows}=await pool.query(`SELECT c.character_type model,c.scale,i.slot,i.item_obj_id item FROM characters c
            LEFT JOIN character_items i ON i.character_id=c.id AND i.slot BETWEEN 0 AND 7
            WHERE c.user_id=$1 AND c.id=$2 AND c.server_id=$3 AND c.deletion_end IS NULL ORDER BY i.slot`,[u.id,n,server]);
        requireThat(rows.length,"Character unavailable.",404);
        const args=[String(rows[0].model),String(rows[0].scale??0),...rows.filter(i=>i.item).map(i=>i.slot+":"+i.item)];
        return cached("look"+args.join(","),async()=>{
            const run=queue.then(async()=>{
                const temp=await mkdtemp(join(tmpdir(),"wardrobe-")),out=join(temp,"look.png");
                try{
                    await promisify(execFile)(join(dir,"wardrobe.exe"),[join(root,"Silkroad"),out,...args],{windowsHide:true,timeout:35000});
                    const strip=PNG.sync.read(await readFile(out));
                    if(strip.width===240)return PNG.sync.write(strip);
                    requireThat(strip.width===240*16 && strip.height===310,"Portrait unavailable.",503);
                    const pose=new PNG({width:240,height:strip.height});
                    PNG.bitblt(strip,pose,0,0,pose.width,pose.height,0,0);
                    return PNG.sync.write(pose);
                }finally{await rm(temp,{recursive:true,force:true})}
            });
            queue=run.catch(()=>{});
            return run;
        });
    }
    const hashes=new Map();
    const identity=st=>[st.dev,st.ino,st.size,st.mtimeNs,st.ctimeNs].join(":");
    async function catalog(user){
        if(!files)files=(async()=>{
            const folder=join(dir,"downloads"),out=[];
            const entries=await readdir(folder,{withFileTypes:true}).catch(e=>{if(e.code==="ENOENT")return [];throw e});
            for(const product of ["RustyRoad-Global","RustyRoad-Launcher","RustyRoadBot","RustyRoadBot-Source","RustyRoad-Launcher-Patcher","Rusty-Multi-client","RustyRoad-Press-Kit","RustyRoad","Rusty-Development-Bridge"]){
                if(out.some(f=>f.product==="RustyRoad-Launcher") && ["RustyRoad-Launcher-Patcher","Rusty-Multi-client"].includes(product))continue;
                const versioned=new RegExp("^"+product+"-[0-9]+(?:[.][0-9]+)+[.]zip$");
                // Only offer the source archive matching the currently published bot.
                const source=product==="RustyRoadBot-Source";
                const paired=source&&out.find(f=>f.product==="RustyRoadBot")?.name.replace("RustyRoadBot-", "RustyRoadBot-Source-");
                const name=entries.filter(f=>f.isFile()&&versioned.test(f.name)&&(!source||f.name===paired))
                    .map(f=>f.name).sort((a,b)=>b.localeCompare(a,"en",{numeric:true}))[0];
                if(!name)continue;
                const handle=await open(join(folder,name),"r");
                try{
                    const before=await handle.stat({bigint:true}),key=identity(before);
                    if(!before.isFile())continue;
                    let entry=hashes.get(product);
                    if(entry?.key!==key||entry.name!==name){
                        const hash=createHash("sha256");
                        for await(const block of handle.createReadStream({autoClose:false}))hash.update(block);
                        requireThat(identity(await handle.stat({bigint:true}))===key,"Download updating. Try again.",503);
                        entry={product,name,size:Number(before.size),hash:hash.digest("hex"),key};
                        hashes.set(product,entry);
                    }
                    out.push(entry);
                }finally{await handle.close()}
            }
            return out;
        })().finally(()=>{files=null});
        // Share hashes across requests, never share an authorization decision.
        return (await files).filter(f=>f.product!=="Rusty-Development-Bridge"||user?.admin===true);
    }
    async function releases(user){
        return (await catalog(user)).map(({key,...file})=>file);
    }
    async function send(name,res,user){
        const f=(await catalog(user)).find(v=>v.name===name);
        requireThat(f,"File unavailable.",404);
        const headers={"Cache-Control":"private, no-store","Vary":"Cookie","Content-Type":"application/zip","Content-Disposition":'attachment; filename="'+f.name+'"',"Content-Length":f.size,"X-Content-Type-Options":"nosniff"};
        // Resume the large game ZIP only after checking visibility and file identity.
        let range;
        if(f.product==="RustyRoad-Global"){
            headers["Accept-Ranges"]="bytes";
            headers.ETag='"'+f.hash+'"';
            const request=res.req?.headers;
            const match=/^bytes=(\d*)-(\d*)$/.exec(request?.range||"");
            if(match && (!request["if-range"] || request["if-range"]===headers.ETag)){
                const start=match[1]?Number(match[1]):Math.max(0,f.size-Number(match[2]));
                const end=match[1]&&match[2]?Math.min(f.size-1,Number(match[2])):f.size-1;
                if(start>end || start>=f.size){
                    res.writeHead(416,{...headers,"Content-Range":"bytes */"+f.size,"Content-Length":0});
                    res.end();
                    return;
                }
                range={start,end};
                headers["Content-Range"]=`bytes ${start}-${end}/${f.size}`;
                headers["Content-Length"]=end-start+1;
            }
        }
        const handle=await open(join(dir,"downloads",f.name),"r");
        try{
            requireThat(identity(await handle.stat({bigint:true}))===f.key,"Download updated. Refresh and retry.",409);
            res.writeHead(range?206:200,headers);
            await pipeline(handle.createReadStream({...range,autoClose:false}),res).catch(()=>res.destroy());
        }finally{await handle.close()}
    }
    async function cover(u,b){
        if(b){
            requireThat(u?.admin,"Administrator required.",403);
            if(b.remove===true)await pool.query("DELETE FROM road_launcher_cover WHERE singleton");
            else await pool.query("INSERT INTO road_launcher_cover(png) VALUES($1) ON CONFLICT(singleton) DO UPDATE SET png=excluded.png",[picture(b.crop)]);
            return {ok:true};
        }
        const {rows:[row]}=await pool.query("SELECT png FROM road_launcher_cover WHERE singleton");
        return row?.png;
    }
    async function art(id,all=false){
        const {rows}=await pool.query("SELECT a.png FROM road_launcher_art a JOIN news n ON a.id=n.id WHERE n.id=$1 AND ($2 OR n.visible)",[id,all]);
        requireThat(rows.length,"Image unavailable.",404);
        return rows[0].png;
    }
    async function notices(u,b){
        requireThat(u?.admin,"Administrator required.",403);
        if(!b)return (await pool.query("SELECT n.id,title,body,date,visible,category,(a.id IS NOT NULL) art FROM news n LEFT JOIN road_launcher_art a ON n.id=a.id ORDER BY date DESC,n.id DESC")).rows;
        requireThat(Number.isSafeInteger(b.id)&&b.id>=0);
        return transaction(pool,async db=>{
            if(b.remove===true){
                requireThat((await db.query("DELETE FROM news WHERE id=$1",[b.id])).rowCount,"Notice missing.",404);
                return {ok:true};
            }
            requireThat(typeof b.visible==="boolean"&&["Notice","Updates","Event"].includes(b.category));
            const params=[field(b.title,1,90),field(b.body,1,2000),b.visible,b.category];
            if(b.visible){
                await db.query("SELECT pg_advisory_xact_lock(19843271)");
                const {rows:[capacity]}=await db.query("SELECT count(*)::int n,coalesce(sum(octet_length(title)+octet_length(body)),0)::int bytes FROM news WHERE visible AND id<>$1",[b.id]);
                requireThat(capacity.n<8 && capacity.bytes+Buffer.byteLength(params[0]+params[1])<=5600,
                    "Hide an older notice first. The launcher feed can display 8 notices and 5,600 bytes in total.");
            }
            const png=b.crop?picture(b.crop):null;
            const {rows:[row]}=b.id?await db.query("UPDATE news SET title=$1,body=$2,visible=$3,category=$4,date=now() WHERE id=$5 RETURNING id",[...params,b.id]):
                await db.query("INSERT INTO news(title,body,visible,category) VALUES($1,$2,$3,$4) RETURNING id",params);
            requireThat(row,"Notice missing.",404);
            if(png)await db.query("INSERT INTO road_launcher_art(id,png) VALUES($1,$2) ON CONFLICT(id) DO UPDATE SET png=excluded.png",[row.id,png]);
            else if(b.clear===true)await db.query("DELETE FROM road_launcher_art WHERE id=$1",[row.id]);
            return row;
        });
    }
    return {gear,releases,send,art,notices,cover};
}
