import test from "node:test";
import assert from "node:assert/strict";
import {syncRoles} from "./discord-roles.mjs";

const ids={members:"1",player:"2",gm:"3",staff:"4"};
const roles=["Members","Player","[GM]","Staff"].map((name,i)=>({id:String(i+1),name,permissions:i===3?"8192":"0"}));
const member=(id,...roles)=>({user:{id},roles});
test("existing and joining members, linked players and staff get distinct labels",async()=>{
    const plain=member("10","supporter"),staff=member("11",ids.staff,"developer"),player=member("12");
    const people=[plain,staff,player,{user:{id:"13",bot:true}},{...member("14"),pending:true}];
    const linked=new Set(["12"]),updates=[];
    const sync=()=>syncRoles({ids,roles,list:async()=>people,linked:async users=>{
        assert.deepEqual(users,["10","11","12"]);return linked;
    },set:async(id,role,wanted)=>{
        updates.push([id,role,wanted]);
        const m=people.find(p=>p.user.id===id);
        m.roles=wanted?[...m.roles,role]:m.roles.filter(r=>r!==role);
    }});
    await sync();
    assert.deepEqual(plain.roles,["supporter",ids.members]);
    assert.deepEqual(staff.roles,[ids.staff,"developer",ids.gm,ids.members]);
    assert.deepEqual(player.roles,[ids.player,ids.members]);
    updates.length=0;
    await sync();
    assert.equal(updates.length,0);
    linked.clear();
    staff.roles.shift();
    await sync();
    assert.deepEqual(updates,[["11",ids.gm,false],["12",ids.player,false]]);
});
test("a privileged or renamed label, duplicate IDs or failed lookup never grants access",async()=>{
    const opts={ids,roles,list:async()=>[member("10")],linked:async()=>{throw Error("offline")},set:assert.fail};
    for(const change of [{permissions:"8"},{managed:true},{name:"Admin"}])
        await assert.rejects(syncRoles({...opts,roles:[{...roles[0],...change},...roles.slice(1)]}),/configured/);
    await assert.rejects(syncRoles({...opts,ids:{...ids,gm:ids.staff}}),/Duplicate/);
    await assert.rejects(syncRoles(opts),/offline/);
});
test("page through full lists and ignore a member who leaves during assignment",async()=>{
    const page=Array.from({length:1000},(_,i)=>member(String(i+1),ids.members));
    const seen=[];
    await syncRoles({ids,roles,list:async after=>after==="0"?page:[member("1001"),member("1002")],
        linked:async()=>new Set(),set:async id=>{
            seen.push(id);
            if(id==="1001")throw Object.assign(Error(),{code:10007});
        }});
    assert.deepEqual(seen,["1001","1002"]);
});
