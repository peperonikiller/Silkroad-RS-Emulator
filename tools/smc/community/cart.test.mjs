import test from "node:test";
import assert from "node:assert/strict";
import {gameShop} from "./game-shop.mjs";

test("F10 forms stay on the native route, require review, and spend both balances just once",async()=>{
    const shop=gameShop("example.org",()=>{});
    let path,cookie,body,status,location;
    shop.open(2,"Player","session",{writeHead(_,h){path=h.Location;cookie=h["Set-Cookie"].split(";")[0]},end(){}});
    const offers=[false,true].map((premium,i)=>({id:i+1,ref:i+10,premium,title:"Potion",code:"HP",tab:"MALL_POTION",amount:5,price:10}));
    let purchases=0;
    const mall={live:async()=>true,view:async()=>({offers,normal:50,premium:30}),
        checkout:async(id,handle,orders)=>{
            assert.equal(id,2);assert.equal(handle,"session");
            assert.deepEqual(orders.map(o=>o.units),[10,10]);
            assert.deepEqual(orders.map(o=>o.premium),[false,true]);purchases++;
        }};
    async function visit(query="",post){
        const request={headers:{cookie,"content-type":"application/x-www-form-urlencoded"},method:post?"POST":"GET",
            async *[Symbol.asyncIterator](){yield post.toString()}};
        await shop.handle(request,{writeHead(n,h){status=n;location=h.Location},end(html){body=html}},new URLSearchParams(query),mall,path.split("/").at(-1));
        return status;
    }
    function form(op){
        const html=body.match(/<form[^>]+method="post"[^>]*>[\s\S]*?<\/form>/g).find(v=>v.includes('value="'+op+'"'));
        assert.ok(html.includes('action="'+path+'"'));
        return new URLSearchParams([...html.matchAll(/name="(\w+)" value="([^"]+)"/g)].map(m=>[m[1],m[2]]));
    }
    await visit();
    const add=form("add");
    assert.equal(await visit("",add),303);
    assert.ok(location.startsWith(path+"?"));
    assert.equal(await visit("",add),409);
    await visit("kind=premium");
    const plus=form("add");
    assert.equal(await visit("",new URLSearchParams({action:"checkout",cart:plus.get("cart")})),409);
    assert.equal(await visit("",plus),303);
    await visit("basket=1");
    assert.match(body,/10 Normal Silk .* 10 Premium Silk/);
    const old=form("checkout");
    assert.equal(await visit("",form("add")),303);
    assert.match(location,/basket=1/);
    assert.equal(await visit("",old),409);
    await visit("basket=1");
    await visit("",form("less"));
    await visit("basket=1");
    const submit=form("checkout");
    assert.equal(await visit("",submit),200);
    assert.match(body,/Purchase complete/);
    assert.equal(await visit("",submit),409);
    assert.equal(purchases,1);
    await visit("basket=1");
    assert.match(body,/empty/);
});
