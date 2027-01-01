import test from "node:test";
import assert from "node:assert/strict";
import {mkdtemp,mkdir,writeFile,unlink,rm,readdir} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {extras} from "./extras.mjs";

const admin={admin:true};
const launcher="RustyRoad-Launcher";
const older=launcher+"-3.2.zip",latest=launcher+"-3.10.zip";
test("standalone launcher handlers do not require a downloads folder",async()=>{
    const api=extras({pool:{query:async()=>({rows:[]})}});
    await assert.rejects(api.notices({admin:false}),{status:403});
});
async function fixture(t,...names){
    const dir=await mkdtemp(join(tmpdir(),"road-releases-"));
    t.after(()=>rm(dir,{recursive:true,force:true}));
    const folder=join(dir,"downloads");
    await mkdir(folder);
    for(const name of names)await writeFile(join(folder,name),name);
    const api=extras({dir});
    async function edit(product,changes={}){
        const {revision,rows}=await api.manageDownloads(admin);
        return {revision,...rows.find(r=>r.product===product),...changes};
    }
    return {api,dir,folder,edit};
}

test("numeric latest, pin, restart, missing version and hidden direct link",async t=>{
    const {api,dir,folder,edit}=await fixture(t,older,latest,"bad.zip","Rusty-Multi-client-2.0.zip");
    assert.deepEqual((await api.releases()).map(f=>f.name),[latest]);
    await api.manageDownloads(admin,await edit(launcher,{title:"  Launcher  ",description:"A & B",pin:older}));
    const [published]=await extras({dir}).releases();
    assert.equal(published.title,"Launcher");
    assert.equal(published.description,"A & B");
    assert.equal(published.name,older);
    await assert.rejects(api.send(latest,{}),{status:404});
    await unlink(join(folder,older));
    assert.deepEqual(await api.releases(),[]);
    await assert.rejects(api.manageDownloads(admin,await edit(launcher)),{status:409});
    await api.manageDownloads(admin,await edit(launcher,{pin:"",hidden:true}));
    await assert.rejects(api.send(latest,{},admin),{status:404});
    await api.manageDownloads(admin,await edit(launcher,{title:"",description:"",hidden:false}));
    assert.equal((await api.releases())[0].title,undefined);
});

test("admin only, approved products and exact versioned ZIPs",async t=>{
    const {api,edit}=await fixture(t,older,latest);
    const form=await edit(launcher);
    for(const user of [null,{publisher:true},{admin:"true"}]){
        await assert.rejects(api.manageDownloads(user),{status:403});
        await assert.rejects(api.manageDownloads(user,form),{status:403});
    }
    for(const invalid of [{product:"__proto__"},{pin:"../"+older},{pin:"RustyRoad-3.2.zip"},
        {pin:"https://example.org/"},{hidden:"true"},{title:"x".repeat(81)},{description:"x".repeat(801)}]){
        await assert.rejects(api.manageDownloads(admin,{...form,...invalid}),{status:400});
    }
    assert.equal((await api.manageDownloads(admin)).revision,form.revision);
});

test("simultaneous saves reject stale edits and subsequent edits can proceed",async t=>{
    const {api,edit}=await fixture(t,older,latest);
    const form=await edit(launcher);
    const results=await Promise.allSettled([api.manageDownloads(admin,{...form,pin:older}),api.manageDownloads(admin,form)]);
    assert.equal(results[0].status,"fulfilled");
    assert.equal(results[1].reason.status,409);
    assert.equal((await api.releases())[0].name,older);
    await api.manageDownloads(admin,await edit(launcher,{pin:""}));
    assert.equal((await api.releases())[0].name,latest);
});

test("bot source follows the pinned binary, bridge remains private",async t=>{
    const bot="RustyRoadBot",bridge="Rusty-Development-Bridge-2.0.zip";
    const {api,edit}=await fixture(t,bridge,bot+"-2.0.zip",bot+"-1.0.zip",bot+"-Source-1.0.zip");
    assert.deepEqual((await api.releases()).map(f=>f.name),[bot+"-2.0.zip"]);
    await api.manageDownloads(admin,await edit(bot,{pin:bot+"-1.0.zip"}));
    const [player,staff]=await Promise.all([api.releases(),api.releases(admin)]);
    assert.deepEqual(player.map(f=>f.name),[bot+"-1.0.zip",bot+"-Source-1.0.zip"]);
    assert.ok(staff.some(f=>f.name===bridge));
    await assert.rejects(api.send(bridge,{}),{status:404});
    await api.manageDownloads(admin,await edit(bot,{hidden:true}));
    assert.deepEqual(await api.releases(),[]);
    await assert.rejects(api.send(bot+"-Source-1.0.zip",{}),{status:404});
});

// One small deflated readme, and a second archive containing ../oops.txt.
const archive=Buffer.from("UEsDBBQAAAAIACWEIV7mUVrzCwAAAAkAAAAKAAAAcmVhZG1lLnR4dAsqLS6pDMpPTAEAUEsBAhQAFAAAAAgAJYQhXuZRWvMLAAAACQAAAAoAAAAAAAAAAAAAAIABAAAAAHJlYWRtZS50eHRQSwUGAAAAAAEAAQA4AAAAMwAAAAAA","base64");
const unsafe=Buffer.from("UEsDBBQAAAAIACWEIV7mUVrzCwAAAAkAAAALAAAALi4vb29wcy50eHQLKi0uqQzKT0wBAFBLAQIUABQAAAAIACWEIV7mUVrzCwAAAAkAAAALAAAAAAAAAAAAAACAAQAAAAAuLi9vb3BzLnR4dFBLBQYAAAAAAQABADkAAAA0AAAAAAA=","base64");
const actor={admin:true,id:123};
function releaseMeta(changes={}){
    return {product:"RustyRoadBot",revision:"initial",version:"1.0.2",offset:0,size:archive.length,...changes};
}

test("upload with source pins the exact version, keeps the old ZIP and supports rollback",async t=>{
    const previous="RustyRoadBot-2.10.1.zip";
    const {api,edit}=await fixture(t,previous);
    const src=await api.uploadDownload(actor,releaseMeta({product:"RustyRoadBot-Source"}),[archive]);
    assert.equal(src.uploaded,"RustyRoadBot-Source-1.0.2.zip");
    assert.deepEqual((await api.releases()).map(x=>x.name),[previous]);
    const meta=releaseMeta({revision:(await edit("RustyRoadBot")).revision});
    await api.uploadDownload(actor,meta,[archive]);
    const files=await api.releases();
    assert.deepEqual(files.map(x=>x.name),["RustyRoadBot-1.0.2.zip",src.uploaded]);
    assert.equal(files[0].size,archive.length);
    await assert.rejects(api.uploadDownload(actor,meta,[archive]),{status:409});
    await assert.rejects(api.uploadDownload(actor,{...meta,revision:(await edit("RustyRoadBot")).revision},[archive]),{status:409});
    await api.manageDownloads(admin,await edit("RustyRoadBot",{pin:previous}));
    assert.deepEqual((await api.releases()).map(x=>x.name),[previous]);
});

test("rejects non-admin writes, unsafe names, bad data, oversize and damaged ZIPs",async t=>{
    const {api,folder}=await fixture(t);
    for(const user of [null,{id:2,admin:false},{id:2,admin:"true"}])
        await assert.rejects(api.uploadDownload(user,releaseMeta(),[archive]),{status:403});
    for(const changes of [{product:"../outside"},{version:"../a"},{version:"01.2.zip"}])
        await assert.rejects(api.uploadDownload(actor,releaseMeta(changes),[archive]),{status:400});
    const corrupt=Buffer.from(archive);
    corrupt[44]^=1;
    for(const data of [archive.subarray(0,100),unsafe,corrupt,Buffer.from("PK")])
        await assert.rejects(api.uploadDownload(actor,releaseMeta({size:data.length}),[data]),{status:400});
    await assert.rejects(api.uploadDownload(actor,releaseMeta({size:129*1024*1024}),[]),{status:413});
    await assert.rejects(api.uploadDownload(actor,releaseMeta(),[archive,archive]),{status:413});
    assert.deepEqual(await readdir(folder),[]);
});

test("chunks are private to the uploading admin, ordered, and never unhide a listing",async t=>{
    const {api,edit}=await fixture(t);
    await api.manageDownloads(admin,await edit("RustyRoadBot",{hidden:true}));
    const size=224*1024,part=Buffer.alloc(size);
    const meta=releaseMeta({revision:(await edit("RustyRoadBot")).revision,size:size+archive.length});
    // Prefix a ZIP and update the two absolute offsets.
    const tail=Buffer.from(archive);
    tail.writeUInt32LE(size,tail.indexOf("PK\x01\x02")+42);
    tail.writeUInt32LE(size+51,tail.length-6);
    const start=await api.uploadDownload(actor,meta,[part]);
    assert.equal(start.next,size);
    assert.deepEqual(await api.releases(),[]);
    const finish={...meta,offset:size,token:start.token};
    await assert.rejects(api.uploadDownload({...actor,id:2},finish,[tail]),{status:409});
    await assert.rejects(api.uploadDownload(actor,{...finish,offset:1},[tail]),{status:409});
    const done=await api.uploadDownload(actor,finish,[tail]);
    assert.equal(done.hidden,true);
    assert.deepEqual(await api.releases(),[]);
    assert.equal((await edit("RustyRoadBot")).pin,done.uploaded);
});
