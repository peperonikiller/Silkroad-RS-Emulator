import test from "node:test";
import assert from "node:assert/strict";
import {mkdtemp,mkdir,writeFile,unlink,rm} from "node:fs/promises";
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
