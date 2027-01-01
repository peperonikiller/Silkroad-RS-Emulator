import {cart} from "./cart.mjs";
import {randomBytes,randomUUID} from "node:crypto";
import {InputError,requireThat} from "./accounts.mjs";

const secret=()=>randomBytes(32).toString("hex");
const esc=v=>String(v).replace(/[&<>"']/g,c=>"&#"+c.charCodeAt(0)+";");
import {categoryName as label} from "./mall.mjs";
const icon=(o,size=32)=>o.icon?`<img class="ico" width="${size}" height="${size}" alt="" src="/community/mall-icon?id=${o.id}">`:`<span class="ico ph" style="width:${size}px;height:${size}px"></span>`;
function page(res,content,status=200){
    res.writeHead(status,{"Cache-Control":"no-store, private","Pragma":"no-cache","X-Frame-Options":"DENY",
        "Content-Type":"text/html; charset=utf-8","X-UA-Compatible":"IE=edge","Referrer-Policy":"no-referrer",
        "Content-Security-Policy":"default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'",
        "X-Content-Type-Options":"nosniff"});
    res.end(`<!doctype html><html lang="en"><head><meta http-equiv="X-UA-Compatible" content="IE=edge">
    <meta charset="utf-8"><title>RustyRoad Item Mall</title><style>
    *{box-sizing:border-box}
    body{background:#080807;color:#efe6d2;margin:0;padding:10px;font:12px/1.4 Tahoma,Arial,sans-serif}
    .head{display:table;width:100%;border-bottom:2px solid #997436;padding-bottom:7px;margin-bottom:8px}
    .brand{display:table-cell;vertical-align:middle;font:19px Georgia,serif;color:#ffca58;letter-spacing:.3px}
    .brand small{display:block;font:11px Tahoma,Arial,sans-serif;color:#b8a786;margin-top:1px}
    .wallet{display:table-cell;vertical-align:middle;text-align:right;font-size:12px;white-space:nowrap}
    .bal{display:inline-block;background:#171410;border:1px solid #4d3e24;padding:3px 7px;margin-left:5px}
    .bal b{color:#ffda86}.bal.prem b{color:#ffeaac}
    b,strong{color:#ffda86}p{margin:6px 0}a,input,select{font:12px Tahoma,Arial,sans-serif}
    a,input.btn{display:inline-block;color:#ffdc90;background:#1f1912;padding:4px 8px;border:1px solid #6b5126;text-decoration:none;cursor:pointer}
    a:hover,a.on,input.btn:hover,input.btn.primary{background:#e2b562;color:#140e04;border-color:#ffca58}
    input.btn.primary{font-weight:bold}
    input,select{background:#12100d;color:#fff;border:1px solid #6e593c;padding:4px 6px}
    .bar{margin-bottom:8px;overflow:hidden}
    .bar .tabs{float:left}.bar .tabs a{margin-right:4px}
    .bar .basket{float:right}
    .toolbar{background:#14110d;border:1px solid #3f331f;padding:6px 8px;margin-bottom:8px}
    .toolbar .cnt{float:right;color:#b8a786;line-height:24px}
    .shell{display:table;width:100%;table-layout:fixed}
    .side{display:table-cell;width:154px;vertical-align:top;padding-right:8px}
    .cats{background:#120f0c;border:1px solid #3f331f}
    .cats a{display:block;border:0;border-bottom:1px solid #262017;background:none;color:#dfd2b5;padding:5px 7px;overflow:hidden}
    .cats a:last-child{border-bottom:0}
    .cats a:hover,.cats a.on{background:#2d2314;color:#ffeaac}
    .cats a.on{border-left:3px solid #ffca58;padding-left:4px;font-weight:bold}
    .cats .n{float:right;color:#a89674;font-weight:normal}
    .cats a.on .n{color:#ffda86}
    .main{display:table-cell;vertical-align:top}
    .grid{margin:0 -4px;overflow:hidden}
    .card-wrap{float:left;width:50%;padding:0 4px 8px}
    .card{background:#17130e;border:1px solid #443721;padding:7px;min-height:84px}
    .card:hover{border-color:#997436}
    .card-top{display:table;width:100%;margin-bottom:6px}
    .card-ico{display:table-cell;width:40px;vertical-align:top}
    .ico{vertical-align:middle;border:1px solid #4a3b22;background:#0d0b09}
    .ph{display:inline-block}
    .card-info{display:table-cell;vertical-align:top;overflow:hidden}
    .card-title{color:#ffdf98;font-weight:bold;display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
    .card-meta{color:#b09f7f;font-size:11px;display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
    .card-foot{border-top:1px solid #2d2518;padding-top:5px;overflow:hidden}
    .price{float:left;color:#ffca58;font-weight:bold;line-height:22px}
    .price.prem{color:#ffeaac}
    .actions{float:right}.actions form{display:inline}.actions input.btn,.actions a{padding:3px 7px;margin-left:3px}
    .box{background:#17130e;padding:10px;border:1px solid #554325;margin:8px 0}
    .detail{display:table;width:100%}
    .detail-ico{display:table-cell;width:62px;vertical-align:top}
    .detail-body{display:table-cell;vertical-align:top}
    .tip{background:#100e0b;border:1px solid #352c1c;padding:7px;margin:8px 0;color:#dfd4be}
    .warn{color:#ff9b7a;font-weight:bold}
    .pager{clear:both;padding:6px 0;text-align:center;border-top:1px solid #2e2619;margin-top:2px;color:#c7b695}
    .pager a{margin:0 6px}
    table{width:100%;border-collapse:collapse;margin:6px 0}
    td{border-bottom:1px solid #352d22;padding:6px 4px;vertical-align:middle}
    small{color:#b8a786}form{margin:0}strong{font-size:16px}
    </style></head><body>${content}</body></html>`);
}
async function fields(req){
    requireThat(req.headers["content-type"]?.split(";")[0]==="application/x-www-form-urlencoded");
    let text="";
    for await(const chunk of req){text+=chunk;requireThat(text.length<=1024)}
    return new URLSearchParams(text);
}
function sortOffers(list,sort){
    const copy=[...list];
    if(sort==="price-asc")copy.sort((a,b)=>a.price-b.price||a.title.localeCompare(b.title)||a.id-b.id);
    else if(sort==="price-desc")copy.sort((a,b)=>b.price-a.price||a.title.localeCompare(b.title)||a.id-b.id);
    else copy.sort((a,b)=>a.title.localeCompare(b.title)||a.id-b.id);
    return copy;
}

// WinINet can share a cookie jar across multiple clients. The route selects
// a window, never an account. A separate HTTPS-only cookie proves possession.
export function gameShop(host,limit){
    const sessions=new Map();
    const route=id=>"/community/game-shop/"+id;
    const key=id=>"__Secure-rr-game-"+id+"=";
    function prune(){
        for(const [id,s] of sessions)if(s.until<=Date.now())sessions.delete(id);
    }
    function open(id,player,handle,res){
        prune();
        for(const [slot,s] of sessions)if(s.id===id)sessions.delete(slot);
        requireThat(sessions.size<3000,"Please retry later.",503);
        const slot=randomBytes(16).toString("hex"),token=secret(),path=route(slot);
        sessions.set(slot,{id,player,handle,token,cart:cart(),until:Date.now()+600000});
        res.writeHead(303,{"Set-Cookie":key(slot)+token+"; Path="+path+"; Max-Age=600; HttpOnly; Secure; SameSite=Lax",
            "Location":path,"Cache-Control":"no-store","Referrer-Policy":"no-referrer"});
        res.end();
    }
    async function handle(req,res,q,mall,slot){
        const path=route(slot);
        const link=(title,params={},active=false)=>`<a class="${active?"on":"tab"}" href="${path}?${esc(new URLSearchParams(params))}">${esc(title)}</a>`;
        const catLink=(title,count,params={},active=false)=>`<a class="${active?"on":""}" href="${path}?${esc(new URLSearchParams(params))}"><span class="n">${count}</span>${esc(title)}</a>`;
        try{
            prune();
            const s=sessions.get(slot);
            const cookies=(req.headers.cookie||"").split(/;\s*/);
            requireThat(s&&cookies.includes(key(slot)+s.token),"Reopen F10 to start a new shop session. Cookies must be enabled.",403);
            limit("game-read:"+s.id,140);
            const active=()=>sessions.get(slot)===s&&s.until>Date.now();
            requireThat(await mall.live(s.id,s.handle)&&active(),"Your game session ended. Reopen F10.",403);
            if(req.method==="POST"){
                requireThat(!req.headers.origin||req.headers.origin==="https://"+host,"Check your shop window.",403);
                requireThat(!req.headers["sec-fetch-site"]||req.headers["sec-fetch-site"]==="same-origin","Check your shop window.",403);
                const data=await fields(req);
                if(data.has("cart")){
                    limit(data.get("action")==="checkout"?"silk:"+s.id:"basket:"+s.id,60);
                    const count=await s.cart.change(data,s,mall,active);
                    if(count)return page(res,`<div class="head"><div class="brand">RustyRoad Item Mall</div></div>
                        <div class="box"><strong>Purchase complete</strong><p>Collect ${count===1?"one pack":"all "+count+" packs"} from your Item Chest.</p></div>${link("Continue shopping")}`);
                    const dest=new URLSearchParams();
                    for(const [k,v] of Object.entries(s.browse||{}))dest.set(k,v);
                    if(data.has("basket"))dest.set("basket","1");
                    res.writeHead(303,{"Location":path+"?"+(dest.toString()||"page=1"),"Cache-Control":"no-store"});
                    return res.end();
                }
                const order=s.pending;
                requireThat(active()&&order&&order.csrf===data.get("csrf"),"Review the item again.",403);
                delete s.pending;
                limit("silk:"+s.id,30);
                if(order.op==="convert"){
                    const {op,request,units,premium}=order;
                    await mall.apply({id:s.id},{op,request,units,premium},false,s.handle);
                    return page(res,`<div class="box"><strong>Exchange complete</strong>
                        <p>Converted ${units} Premium Silk to ${units} Normal Silk.</p></div>${link("Continue shopping")}`);
                }
                await mall.apply({id:s.id},order,false,s.handle);
                return page(res,`<div class="head"><div class="brand">RustyRoad Item Mall</div></div>
                    <div class="box"><strong>Purchase complete</strong><p>Collect ${esc(order.title)} from your Item Chest.</p></div>${link("Continue shopping",{kind:order.premium?"premium":"normal"})}`);
            }
            requireThat(req.method==="GET","Use the shop links.",405);
            const w=await mall.view({id:s.id},false);
            const premium=q.get("kind")==="premium",kind=premium?"premium":"normal",name=premium?"Premium Silk":"Normal Silk";
            const sort=["name","price-asc","price-desc"].includes(q.get("sort"))?q.get("sort"):"name";
            const items=w.offers.filter(o=>o.premium===premium);
            const counts=new Map();
            for(const o of items)counts.set(o.tab,(counts.get(o.tab)||0)+1);
            const tabs=[...counts.keys()];
            const tab=tabs.includes(q.get("tab"))?q.get("tab"):"";
            const search=(q.get("search")||"").trim().slice(0,60);
            const needle=search.toLowerCase();
            const filtered=sortOffers(items.filter(o=>(!tab||tab===o.tab)&&(o.title+" "+o.code).toLowerCase().includes(needle)),sort);
            const size=8,last=Math.max(1,Math.ceil(filtered.length/size));
            const n=Math.max(1,Math.min(last,parseInt(q.get("page"),10)||1));
            const params={kind,tab,search,sort,page:n};
            requireThat(active(),"Reopen F10 to keep shopping.",403);
            const header=`<div class="head"><div class="brand">RustyRoad Item Mall<small>${esc(s.player)} &middot; Delivered to your Item Chest</small></div>
                <div class="wallet"><span class="bal">Normal <b>${w.normal}</b></span><span class="bal prem">Premium <b>${w.premium}</b></span></div></div>`;
            const basket=link("Cart ("+s.cart.size+")",{...params,basket:1},q.has("basket"));
            const nav=`<div class="bar"><div class="tabs">${link("Normal Silk",{kind:"normal",sort},!premium)}${link("Premium Silk",{kind:"premium",sort},premium)}${link("Convert Silk",{convert:1})}</div><div class="basket">${basket}</div></div>`;
            if(q.has("convert")){
                delete s.pending;
                const max=Math.min(w.premium,2147483647-w.normal);
                const info=header+`<div class="box"><strong>Premium Silk &rarr; Normal Silk</strong>
                    <p>1 Premium Silk gives you 1 Normal Silk. This exchange is permanent.</p>`;
                if(!max)return page(res,info+"<p>No Premium Silk available or Normal Silk balance full.</p></div>"+link("Back to shop"));
                if(!q.has("units"))return page(res,info+`<form method="get" action="${path}">
                    <input type="hidden" name="convert" value="1"><label>Amount (1 to ${max})
                    <input type="text" name="units" maxlength="10" value="1"></label>
                    <input class="btn primary" type="submit" value="Review exchange"></form></div>${link("Cancel")}`);
                const raw=q.get("units"),units=Number(raw);
                requireThat(/^[1-9][0-9]{0,9}$/.test(raw)&&units<=max,"Enter a whole amount from 1 to "+max+".");
                const csrf=secret();
                s.pending={op:"convert",request:randomUUID(),premium:true,units,csrf};
                return page(res,info+`<p>Convert <b>${units} Premium Silk</b> to <b>${units} Normal Silk</b>?</p>
                    <p>After exchange: ${w.premium-units} Premium Silk &middot; ${w.normal+units} Normal Silk</p>
                    <form method="post" action="${path}"><input type="hidden" name="csrf" value="${csrf}">
                    <input class="btn primary" type="submit" value="Confirm exchange"></form></div>${link("Cancel")}`);
            }
            if(!q.has("basket"))s.browse=params;
            if(q.has("basket")){
                return page(res,header+`<div class="bar"><div class="tabs">${link("Continue shopping",params)}</div><div class="basket">${basket}</div></div>`+
                    s.cart.review(w,path,esc,icon)+
                    "<small>Your cart expires with this F10 session. Each pack uses one Item Chest entry.</small>");
            }
            const pick=filtered.find(o=>o.id===Number(q.get("review")));
            if(pick){
                const csrf=secret();
                const balance=premium?w.premium:w.normal;
                const after=balance-pick.price;
                s.pending={op:"purchase",request:randomUUID(),id:pick.id,ref:pick.ref,premium,units:pick.price,csrf,title:pick.title};
                return page(res,header+nav+`<div class="box"><div class="detail">
                    <div class="detail-ico">${icon(pick,48)}</div>
                    <div class="detail-body"><strong>${esc(pick.title)} &times; ${pick.amount}</strong>
                    <p><small>${esc(label(pick.tab))} &middot; ${esc(pick.code)}</small></p>
                    <div class="tip">${esc(pick.tooltip||"No description available.")}</div>
                    <p>Cost: <b>${pick.price} ${name}</b> &middot; Balance: ${balance} &rarr; ${after>=0?`<b>${after} ${name}</b>`:`<span class="warn">Insufficient ${name} (need ${-after} more)</span>`}</p>
                    <form style="display:inline" action="${path}" method="post"><input type="hidden" name="csrf" value="${csrf}">
                    <input class="btn primary" type="submit" value="Confirm purchase"></form> ${s.cart.form(path,"add",pick.id,"Add to cart")} ${link("Cancel",params)}</div></div></div>`);
            }
            const sidebar=`<div class="side"><div class="cats">${catLink("All categories",items.length,{kind,search,sort,page:1},!tab)}${tabs.map(t=>catLink(label(t),counts.get(t),{kind,tab:t,search,sort,page:1},t===tab)).join("")}</div></div>`;
            const cards=filtered.slice((n-1)*size,n*size).map(o=>`<div class="card-wrap"><div class="card" title="${esc(o.tooltip||o.title)}">
                <div class="card-top"><div class="card-ico">${icon(o,32)}</div>
                <div class="card-info"><span class="card-title">${esc(o.title)} &times; ${o.amount}</span>
                <span class="card-meta">${esc(label(o.tab))}</span></div></div>
                <div class="card-foot"><span class="price${o.premium?" prem":""}">${o.price} ${o.premium?"P-Silk":"Silk"}</span>
                <span class="actions">${s.cart.form(path,"add",o.id,"Add")} ${link("Review",{...params,review:o.id})}</span></div></div></div>`).join("");
            const toolbar=`<form class="toolbar" method="get" action="${path}"><span class="cnt">${filtered.length} ${filtered.length===1?"offer":"offers"}</span>
                <input type="hidden" name="kind" value="${kind}"><input type="hidden" name="tab" value="${esc(tab)}">
                <input name="search" size="22" maxlength="60" placeholder="Search items..." value="${esc(search)}">
                <select name="sort"><option value="name"${sort==="name"?" selected":""}>Name A-Z</option>
                <option value="price-asc"${sort==="price-asc"?" selected":""}>Price: Low-High</option>
                <option value="price-desc"${sort==="price-desc"?" selected":""}>Price: High-Low</option></select>
                <input class="btn" type="submit" value="Apply"></form>`;
            page(res,header+nav+toolbar+`<div class="shell">${sidebar}<div class="main">
                <div class="grid">${cards||'<div class="box">No matching offers.</div>'}</div>
                <div class="pager">${n>1?link("Previous",{...params,page:n-1}):""}Page ${n} of ${last}${n<last?link("Next",{...params,page:n+1}):""}</div></div></div>`);
        }catch(e){
            if(!(e instanceof InputError))throw e;
            page(res,`<div class="head"><div class="brand">RustyRoad Item Mall</div></div><div class="box"><p>${esc(e.message)}</p></div>${link("Back to shop")} ${link("Cart",{basket:1})}`,e.status);
        }
    }
    return {open,handle};
}
