import {randomUUID} from "node:crypto";
import {appendFile,link,mkdir,unlink,writeFile} from "node:fs/promises";
import {join} from "node:path";
import zlib from "node:zlib";
import {openPromise} from "yauzl";
import {InputError,requireThat} from "./accounts.mjs";

const chunkSize=224*1024, maxSize=128*1024*1024;
async function verifyZip(path){
    let zip;
    try{
        zip=await openPromise(path,{autoClose:false});
        requireThat(zip.entryCount<=15000);
        let total=0,files=0;
        for await(const entry of zip.eachEntry()){
            requireThat(!entry.isEncrypted() && [0,8].includes(entry.compressionMethod));
            requireThat(!/[\x00-\x1f:]/.test(entry.fileName) && (entry.externalFileAttributes>>>28)!==10);
            if(entry.fileName.endsWith("/"))continue;
            files++;
            total+=entry.uncompressedSize;
            requireThat(total<=512*1024*1024);
            const stream=await zip.openReadStreamPromise(entry);
            let crc=0;
            for await(const bytes of stream)crc=zlib.crc32(bytes,crc);
            requireThat(crc===entry.crc32);
        }
        requireThat(files>0);
    }catch{
        throw new InputError(400,"Use a valid, unencrypted ZIP with files, up to 512 MiB unpacked.");
    }finally{zip?.close()}
}

// One unfinished upload per admin. Only complete, validated archives acquire a
// catalog name. Do not hold the settings queue while receiving or checking data.
export function uploads(dir,publish){
    const folder=join(dir,"downloads"),active=new Map();
    async function discard(id,session){
        clearTimeout(session.timer);
        if(active.get(id)===session)active.delete(id);
        await unlink(session.path).catch(()=>{});
    }
    return async function upload(user,meta,body){
        requireThat(user?.admin===true && user.id!=null,"Administrator required.",403);
        const {product,version,revision,token}=meta;
        const size=Number(meta.size),offset=Number(meta.offset);
        requireThat(typeof version==="string" && /^\d{1,8}(?:\.\d{1,8}){1,3}$/.test(version),"Enter a version such as 1.0.2.");
        requireThat(Number.isSafeInteger(size)&&size>0&&size<=maxSize,"ZIPs must be 128 MiB or smaller.",413);
        requireThat(Number.isSafeInteger(offset)&&offset>=0&&offset<size);
        const id=user.id;
        let s=active.get(id);
        requireThat(!s?.busy,"An upload is already running.",409);
        if(offset===0){
            requireThat(!token);
            const old=s;
            s={token:randomUUID(),product,version,revision,size,next:0,path:join(folder,"."+randomUUID()+".part")};
            active.set(id,s);
            if(old)void discard(id,old);
        }
        requireThat(s && s.next===offset && s.product===product && s.size===size && s.version===version
            && s.revision===revision && (!offset||s.token===token),"Upload expired or out of order. Start again.",409);
        s.busy=true;
        clearTimeout(s.timer);
        s.timer=null;
        try{
            const expected=Math.min(chunkSize,size-offset);
            const parts=[];
            let received=0;
            for await(const bytes of body){
                received+=bytes.length;
                requireThat(received<=expected,"Chunk exceeds the limit.",413);
                parts.push(bytes);
            }
            requireThat(received===expected,"Incomplete upload.");
            if(offset===0){
                await mkdir(folder,{recursive:true});
                await writeFile(s.path,Buffer.concat(parts),{flag:"wx",mode:0o600});
            }else await appendFile(s.path,Buffer.concat(parts));
            s.next+=received;
            if(s.next<size){
                s.timer=setTimeout(()=>void discard(id,s),15*60*1000);
                s.timer.unref();
                return {token:s.token,next:s.next};
            }
            await verifyZip(s.path);
            const pin=product+"-"+version+".zip";
            return await publish(s,async save=>{
                const path=join(folder,pin);
                try{await link(s.path,path)}
                catch(e){
                    if(e.code==="EEXIST")throw new InputError(409,"That version already exists. Choose a new version.");
                    throw e;
                }
                try{return await save(pin)}
                catch(e){await unlink(path);throw e}
            });
        }finally{
            s.busy=false;
            if(!s.timer||s.next===size)await discard(id,s);
        }
    };
}
