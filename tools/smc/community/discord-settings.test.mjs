import {test} from "node:test";
import assert from "node:assert/strict";
import {mkdtempSync,readFileSync,rmSync,writeFileSync} from "node:fs";
import {join} from "node:path";
import {tmpdir} from "node:os";
import {discordSettings,roleMapping} from "./discord-settings.mjs";

const id=n=>"10000000000000000"+n;
const settings={app:id(1),guild:id(2),stats:id(3),status:id(4),globals:id(5),
    token:"sample-token-not-valid",secret:"sample-secret-not-valid"};
const roles={members:id(6),player:id(7),gm:id(8),staff:id(9)};
const body={...settings,revision:"new",action:"save",syncRoles:true,subscriptions:true,roles};
const seal=(value,open)=>open?Buffer.from(value,"base64").toString():Buffer.from(value).toString("base64");
function fixture(t,override={}){
    const dir=mkdtempSync(join(tmpdir(),"rr-discord-"));
    t.after(()=>rmSync(dir,{recursive:true,force:true}));
    const calls=[];
    const request=async(url,options)=>{
        calls.push({url,options});
        if(url.endsWith("/users/@me"))return Response.json({id:settings.app,bot:true});
        if(url.endsWith("/roles"))return Response.json(["Members","Player","[GM]","Staff"].map((name,i)=>
            ({name,id:id(6+i),permissions:"0",managed:false})));
        if(url.includes("/members?"))return Response.json([]);
        return Response.json({guild_id:settings.guild,type:0});
    };
    const store=discordSettings({dir,seal,host:"example.test",state:()=>true,request,...override});
    return {store,dir,calls,file:join(dir,"discord.protected")};
}

test("preflight is read only, checks requested features and keeps credentials private",async t=>{
    const {store,calls}=fixture(t);
    assert.equal((await store.view()).configured,false);
    await store.update({...body,action:"check"});
    assert.equal((await store.view()).configured,false);
    assert.equal(calls.length,6);
    for(const {url,options} of calls){
        assert.ok(url.startsWith("https://discord.com/api/v10/"));
        assert.equal(options.redirect,"error");
        assert.equal(options.method,undefined);
        assert.equal(options.headers.authorization,"Bot "+settings.token);
        assert.ok(!JSON.stringify({url,options}).includes(settings.secret));
    }
    await store.update({...body,current:"admin-password"});
    const view=await store.view();
    assert.equal(view.connected,true);
    assert.deepEqual(view.roles,roles);
    assert.doesNotMatch(JSON.stringify(view),/sample-|password|token|secret/);
    await assert.rejects(store.update(body),{status:409});
    await store.update({revision:view.revision,action:"pause"});
    const paused=await store.view();
    assert.equal(paused.connected,false);
    assert.equal(paused.paused,true);
    await store.update({...body,revision:paused.revision,token:"",secret:"",syncRoles:false,subscriptions:false});
    const resumed=await store.view();
    assert.equal(resumed.paused,false);
    assert.equal(resumed.roles,null);
    assert.equal(resumed.subscriptions,false);
});

test("legacy protected credentials and guild JSON migrate only after an explicit save",async t=>{
    const {store,file,dir}=fixture(t);
    writeFileSync(file,seal(JSON.stringify(settings)));
    writeFileSync(join(dir,"discord-roles-"+settings.guild+".json"),JSON.stringify(roles));
    const {revision,roles:before,subscriptions}=await store.view();
    assert.deepEqual(before,roles);
    assert.equal(subscriptions,true);
    assert.equal(readFileSync(file,"utf8"),seal(JSON.stringify(settings)));
    const edit={...body,token:"",secret:"",revision};
    await assert.rejects(store.update({...edit,app:id(3)}),{status:400});
    await store.update({...edit,syncRoles:false,current:"not-stored"});
    const saved=JSON.parse(seal(readFileSync(file,"utf8"),true));
    assert.equal(saved.token,settings.token);
    assert.equal(saved.current,undefined);
    assert.equal(roleMapping(dir,saved),null);
});

test("invalid IDs, wrong guild, invalid roles and unavailable Discord never install a configuration",async t=>{
    const {store}=fixture(t);
    for(const invalid of [{token:""},{secret:""},{stats:123},{status:"x/1"},{app:id(7)},{guild:id(7)},
        {roles:{...roles,gm:id(6)}},{roles:{...roles,staff:id(5)}}])
        await assert.rejects(store.update({...body,...invalid}),{status:400});
    assert.equal((await store.view()).configured,false);
    const failed=fixture(t,{request:async()=>{throw Error(settings.token)}});
    await assert.rejects(failed.store.update(body),err=>err.status===503&&!err.message.includes(settings.token));
    writeFileSync(failed.file,"broken");
    await assert.rejects(failed.store.view(),{status:503});
});

test("current Windows user can reload protected settings",{skip:process.platform!=="win32"},async t=>{
    const {store,file}=fixture(t,{seal:undefined});
    await store.update(body);
    assert.doesNotMatch(readFileSync(file,"utf8"),/sample-|secret|token/);
    assert.equal((await store.view()).guild,settings.guild);
});
