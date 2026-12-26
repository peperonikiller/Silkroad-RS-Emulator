import {open,readFile,realpath} from "node:fs/promises";
import {join,resolve} from "node:path";
import {pipeline} from "node:stream/promises";

// A URL can only name a published archive entry, never a local loose file or index.
export async function download(root,path,res){
    const [,version,wirePath]=/^\/community\/patch\/([1-9]\d{0,9})\/((?:media|data|map|music|particles)(?:\.pk2)?(?:\/[A-Za-z0-9_-][A-Za-z0-9_.-]*)+)$/.exec(path)||[];
    // The native CDN sends logical mount names, the immutable index uses disk names.
    const name=wirePath?.replace(/^([a-z]+)\//,"$1.pk2/");
    if(!version || name.length>180 || name.split("/").some(p=>p.endsWith(".")))return false;
    const dir=resolve(root,"launcher-patches",version);
    let handle;
    try{
        if(await realpath(dir)!==dir)return false;
        const manifest=await readFile(join(dir,"index.txt"),"ascii");
        const line=manifest.split(/\r?\n/).find(s=>s.split(" ")[1]===name);
        if(!line)return false;
        const file=join(dir,name);
        if(await realpath(file)!==file)return false;
        handle=await open(file,"r");
        const stat=await handle.stat();
        if(!stat.isFile()||stat.size<19||stat.size>70000000||line!==stat.size+" "+name)return false;
        res.writeHead(200,{"Content-Type":"application/octet-stream","Content-Length":stat.size,
            "Cache-Control":"public, max-age=86400, immutable","X-Content-Type-Options":"nosniff",
            "Content-Security-Policy":"default-src 'none'; sandbox","Content-Disposition":"attachment"});
        await pipeline(handle.createReadStream(),res);
        console.info("Native archive entry served",version,name,stat.size);
        return true;
    }catch{
        return res.headersSent;
    }finally{await handle?.close()}
}
