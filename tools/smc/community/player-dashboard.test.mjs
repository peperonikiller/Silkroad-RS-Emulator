import {test} from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const site=readFileSync(new URL("./site.js",import.meta.url),"utf8");
function portal(){
    const location={hash:"#account"},requests=[],mounted=[];
    const main={addEventListener(){},querySelector(){},querySelectorAll:()=>[]};
    const nodes={main,access:{},navToggle:{setAttribute(){}}};
    const document={getElementById:key=>nodes[key],documentElement:{classList:{toggle(){}}},
        addEventListener(){},querySelectorAll:()=>[]};
    const data={me:{user:{username:"Test <account>",verified:true}},
        characters:[{id:11,name:"One"},{id:22,name:"Two <name>"}],
        mall:{offers:[],normal:10,premium:20}};
    const events={};
    runInNewContext(site,{
        location,document,crypto,AbortSignal,window:{scrollTo(){}},setInterval(){},filterBosses(){},
        addEventListener(type,fn){events[type]=fn},
        roadLanguage:{locale:"en",t:s=>s,apply(){}},
        roadBot:{view:async id=>"<h1>Botting "+id+"</h1>",mount:el=>mounted.push(el.innerHTML)},
        fetch:async path=>{
            requests.push(path);
            return {ok:true,json:async()=>data[path.slice("/community/".length)]};
        }
    });
    return {data,requests,mounted,open:async key=>{
        location.hash="#"+key;
        await events.hashchange();
        return main.innerHTML;
    }};
}

test("account navigation follows the selected section and only mounts bot controls for a character",async()=>{
    const {open,mounted}=portal();
    const account=await open("account/22");
    assert.match(account,/Two &lt;name&gt;/);
    assert.match(account,/Test &lt;account&gt;/);
    assert.match(account,/href="#botting\/22"/);
    assert.doesNotMatch(account,/href="#botting\/11"/);
    const picker=await open("botting");
    assert.match(picker,/href="#botting\/11"/);
    assert.match(picker,/href="#botting\/22"/);
    assert.equal(mounted.length,0);
    for(const key of ["account","security","botting/11","mall/premium"]){
        const view=await open(key);
        assert.match(view,new RegExp('href="#'+key.split("/")[0]+'" aria-current="page"'));
        assert.equal((view.match(/aria-current="page"/g)||[]).length,1);
        assert.doesNotMatch(view,/Couldn’t open/);
    }
    assert.equal(mounted.length,1);
    assert.match(mounted[0],/Botting 11/);
});

test("empty rosters and signed-out deep links never select or start a bot",async()=>{
    const {data,open,requests,mounted}=portal();
    data.characters=[];
    for(const key of ["account","botting"])assert.match(await open(key),/Your first character/);
    data.me.user=null;
    requests.length=0;
    for(const key of ["account/22","security","botting/11","mall/premium"]){
        const html=await open(key);
        assert.match(html,/data-action="login"/);
        assert.doesNotMatch(html,/playerWorkspace/);
    }
    assert.ok(requests.every(p=>p==="/community/me"));
    assert.equal(mounted.length,0);
});

test("both mall tabs offer only Premium to Normal conversion within the wallet limit",async()=>{
    const {open,data}=portal();
    for(const key of ["mall/normal","mall/premium"]){
        const view=await open(key);
        assert.match(view,/Convert Premium Silk → Normal Silk/);
        assert.match(view,/id="convertUnits" min="1" max="20"/);
        assert.match(view,/19 Premium Silk · 11 Normal Silk/);
    }
    data.mall.normal=2147483645;
    assert.match(await open("mall"),/id="convertUnits" min="1" max="2"/);
    data.mall.premium=0;
    assert.doesNotMatch(await open("mall"),/data-action="convert"/);
});
