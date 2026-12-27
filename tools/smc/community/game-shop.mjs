import {cart} from "./cart.mjs";
import {randomBytes,randomUUID} from "node:crypto";
import {InputError,requireThat} from "./accounts.mjs";

const secret=()=>randomBytes(32).toString("hex");
const esc=v=>String(v).replace(/[&<>"']/g,c=>"&#"+c.charCodeAt(0)+";");
import {categoryName as label} from "./mall.mjs";
const icon=o=>o.icon?`<img width="32" height="32" style="vertical-align:middle;margin-right:6px" alt="" src="/community/mall-icon?id=${o.id}">`:"";
function page(res,content,status=200){
    res.writeHead(status,{"Cache-Control":"no-store, private","Pragma":"no-cache","X-Frame-Options":"DENY",
        "Content-Type":"text/html; charset=utf-8","X-UA-Compatible":"IE=edge","Referrer-Policy":"no-referrer",
        "Content-Security-Policy":"default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'",
        "X-Content-Type-Options":"nosniff"});
    res.end(`<!doctype html><html lang="en"><head><meta http-equiv="X-UA-Compatible" content="IE=edge">
    <meta charset="utf-8"><title>RustyRoad Item Mall</title><style>
    body{background:#0d0c0b;color:#ede2ca;margin:12px;font:13px/1.45 Tahoma,Arial,sans-serif}
    .head{border-bottom:2px solid #997436;padding-bottom:8px;margin-bottom:10px;font:22px Georgia;color:#ffc961}
    b,strong{color:#ffda86}p{margin:8px 0}a,input,select{font:13px Tahoma}
    a,input.btn{display:inline-block;color:#ffdc90;background:#2a2318;padding:5px 8px;border:1px solid #735527;text-decoration:none;cursor:pointer}
    a:hover,a.on,input.btn{background:#e2b562;color:#191105}input,select{background:#171514;color:#fff;border:1px solid #806847;padding:4px}
    .box{background:#1f1912;padding:9px;border:1px solid #554325;margin:8px 0}
    .right{float:right}table{width:100%;border-collapse:collapse;margin:6px 0}
    td{border-bottom:1px solid #40372d;padding:6px 4px}small{color:#c7b695}form{margin:0}strong{font-size:17px}
    </style></head><body><div class="head">RustyRoad &nbsp; / &nbsp; Item Mall</div>${content}</body></html>`);
}
async function fields(req){
    requireThat(req.headers["content-type"]?.split(";")[0]==="application/x-www-form-urlencoded");
    let text="";
    for await(const chunk of req){text+=chunk;requireThat(text.length<=1024)}
    return new URLSearchParams(text);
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
                    if(count)return page(res,`<div class="box"><strong>Purchase complete</strong><p>Collect ${count===1?"one pack":"all "+count+" packs"} from your Item Chest.</p></div>${link("Continue shopping")}`);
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
                await mall.apply({id:s.id},order,false,s.handle);
                return page(res,`<div class="box"><strong>Purchase complete</strong><p>Collect ${esc(order.title)} from your Item Chest.</p></div>${link("Continue shopping",{kind:order.premium?"premium":"normal"})}`);
            }
            requireThat(req.method==="GET","Use the shop links.",405);
            const w=await mall.view({id:s.id},false);
            const premium=q.get("kind")==="premium",kind=premium?"premium":"normal",name=premium?"Premium Silk":"Normal Silk";
            const items=w.offers.filter(o=>o.premium===premium);
            const tabs=[...new Set(items.map(o=>o.tab))];
            const tab=tabs.includes(q.get("tab"))?q.get("tab"):"";
            const search=(q.get("search")||"").trim().slice(0,60);
            const filtered=items.filter(o=>(!tab||tab===o.tab)&&(o.title+" "+o.code).toLowerCase().includes(search.toLowerCase()));
            const size=6,last=Math.max(1,Math.ceil(filtered.length/size));
            const n=Math.max(1,Math.min(last,parseInt(q.get("page"),10)||1));
            const params={kind,tab,search,page:n};
            requireThat(active(),"Reopen F10 to keep shopping.",403);
            const banner=`<div class="box"><b>${esc(s.player)}</b> &nbsp; &middot; &nbsp; <b>${w.normal} Normal Silk</b> &nbsp; &middot; &nbsp; <b>${w.premium} Premium Silk</b> &nbsp; &middot; &nbsp; Delivery to your Item Chest.</div>`;
            const basket=link("Cart ("+s.cart.size+")",{...params,basket:1},q.has("basket"));
            if(!q.has("basket"))s.browse=params;
            if(q.has("basket")){
                return page(res,banner+link("Continue shopping",params)+" "+basket+
                    s.cart.review(w,path,esc,icon)+
                    "<small>Your cart expires with this F10 session. Each pack uses one chest entry.</small>");
            }
            const pick=filtered.find(o=>o.id===Number(q.get("review")));
            if(pick){
                const csrf=secret();
                s.pending={op:"purchase",request:randomUUID(),id:pick.id,ref:pick.ref,premium,units:pick.price,csrf,title:pick.title};
                return page(res,banner+`<div class="box">${icon(pick)}<strong>${esc(pick.title)} &times; ${pick.amount}</strong>
                <p>${esc(pick.tooltip||"")}</p><p>Spend <b>${pick.price} ${name}</b> from your account?</p>
                <form style="display:inline" action="${path}" method="post"><input type="hidden" name="csrf" value="${csrf}">
                <input class="btn" type="submit" value="Confirm purchase"> ${link("Cancel",params)}</form> ${s.cart.form(path,"add",pick.id,"Add to cart")}</div>`);
            }
            const rows=filtered.slice((n-1)*size,n*size).map(o=>`<tr><td width="39%" title="${esc(o.tooltip||o.title)}">${icon(o)}<b>${esc(o.title)}</b> &times; ${o.amount}</td>
                <td>${esc(label(o.tab))}</td><td align="right">${o.price} Silk</td>
                <td align="right">${s.cart.form(path,"add",o.id,"Add")} ${link("Review",{...params,review:o.id})}</td></tr>`).join("");
            page(res,banner+link("Normal Silk",{kind:"normal"},!premium)+" "+link("Premium Silk",{kind:"premium"},premium)+" "+basket+
                `<form class="box" method="get" action="${path}"><input type="hidden" name="kind" value="${kind}">
                <select name="tab"><option value="">All categories</option>${tabs.map(t=>`<option value="${esc(t)}"${t===tab?" selected":""}>${esc(label(t))}</option>`).join("")}</select>
                <input name="search" size="20" maxlength="60" value="${esc(search)}"> <input class="btn" type="submit" value="Search"> &nbsp; ${filtered.length} offers</form>
                <table>${rows||'<tr><td>No matching offers.</td></tr>'}</table>
                ${n>1?link("Previous",{...params,page:n-1}):""} &nbsp; Page ${n} of ${last} &nbsp; ${n<last?link("Next",{...params,page:n+1}):""}`);
        }catch(e){
            if(!(e instanceof InputError))throw e;
            page(res,`<p>${esc(e.message)}</p>${link("Back to shop")} ${link("Cart",{basket:1})}`,e.status);
        }
    }
    return {open,handle};
}
