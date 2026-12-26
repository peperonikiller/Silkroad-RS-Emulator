import {randomBytes,randomInt,randomUUID} from "node:crypto";
import {InputError,requireThat} from "./accounts.mjs";

const path="/community/game-shop";
const key="__Host-rr-game=";
const secret=()=>randomBytes(32).toString("hex");
const esc=v=>String(v).replace(/[&<>"']/g,c=>"&#"+c.charCodeAt(0)+";");
const cookie=req=>(req.headers.cookie||"").split(/;\s*/).find(t=>t.startsWith(key))?.slice(key.length);
import {categoryName as label} from "./mall.mjs";
const icon=o=>o.icon?`<img width="32" height="32" style="vertical-align:middle;margin-right:6px" alt="" src="/community/mall-icon?id=${o.id}">`:"";
const link=(title,params={},active=false)=>`<a class="${active?"on":"tab"}" href="${path}?${esc(new URLSearchParams(params))}">${esc(title)}</a>`;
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

// A ticket arrives over a legacy HTTP hop. It may open the catalogue but
// cannot authorize spending. Pair a separate HTTPS cookie from the portal.
export function gameShop(host,limit){
    const sessions=new Map();
    function prune(){
        for(const [token,s] of sessions)if(s.until<=Date.now())sessions.delete(token);
    }
    function open(id,res){
        prune();
        for(const [token,s] of sessions)if(s.id===id)sessions.delete(token);
        requireThat(sessions.size<3000,"Please retry later.",503);
        const token=secret();
        sessions.set(token,{id,code:String(randomInt(10000000,100000000)),until:Date.now()+10*60000});
        res.writeHead(303,{"Set-Cookie":key+token+"; Path=/; HttpOnly; Secure; SameSite=Lax",
            "Location":path,"Cache-Control":"no-store","Referrer-Policy":"no-referrer"});
        res.end();
    }
    function pair(u,code,valid){
        prune();
        requireThat(u,"Sign in first.",401);
        limit("game-link:"+u.id,5,600000);
        const s=[...sessions.values()].find(s=>s.id===u.id&&s.code===code);
        requireThat(s&&/^\d{8}$/.test(code),"Reopen F10 and check your account and code.",403);
        delete s.code;
        s.valid=valid;
        s.until=Date.now()+10*60000;
        return {ok:true};
    }
    async function handle(req,res,q,mall){
        try{
            prune();
            const token=cookie(req),s=sessions.get(token);
            requireThat(s,"Reopen F10 to start a new shop session. Cookies must be enabled.",403);
            limit("game-read:"+s.id,140);
            const paired=s.valid&&await s.valid();
            requireThat(!s.valid||paired,"Your website session ended. Reopen F10.",403);
            if(req.method==="POST"){
                const data=await fields(req);
                const order=s.pending;
                requireThat(paired&&sessions.get(token)===s&&order&&order.csrf===data.get("csrf"),"Review the item again.",403);
                delete s.pending;
                limit("silk:"+s.id,30);
                await mall.apply({id:s.id},order,false);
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
            const banner=paired?`<div class="box">Balance &nbsp; <b>${w.normal} Normal Silk</b> &nbsp; &middot; &nbsp; <b>${w.premium} Premium Silk</b> &nbsp; &middot; &nbsp; Purchases go to your Item Chest.</div>`:
                `<div class="box"><div class="right">${link("Refresh",params)}</div>To buy, sign in at <b>${esc(host)}/#mall</b> in your browser.<br>Approve code &nbsp;<strong>${s.code}</strong>&nbsp; on the same account, then refresh here. Keep this code private.</div>`;
            const pick=filtered.find(o=>o.id===Number(q.get("review")));
            if(paired&&pick){
                const csrf=secret();
                s.pending={op:"purchase",request:randomUUID(),id:pick.id,ref:pick.ref,premium,units:pick.price,csrf,title:pick.title};
                return page(res,banner+`<div class="box">${icon(pick)}<strong>${esc(pick.title)} &times; ${pick.amount}</strong>
                <p>${esc(pick.tooltip||"")}</p><p>Spend <b>${pick.price} ${name}</b> from your account?</p>
                <form action="${path}" method="post"><input type="hidden" name="csrf" value="${csrf}">
                <input class="btn" type="submit" value="Confirm purchase"> ${link("Cancel",params)}</form></div>`);
            }
            const rows=filtered.slice((n-1)*size,n*size).map(o=>`<tr><td width="52%" title="${esc(o.tooltip||o.title)}">${icon(o)}<b>${esc(o.title)}</b> &times; ${o.amount}</td>
                <td>${esc(label(o.tab))}</td><td align="right">${o.price} Silk</td>
                <td align="right">${paired?link("Review",{...params,review:o.id}):""}</td></tr>`).join("");
            page(res,banner+link("Normal Silk",{kind:"normal"},!premium)+" "+link("Premium Silk",{kind:"premium"},premium)+
                `<form class="box" method="get" action="${path}"><input type="hidden" name="kind" value="${kind}">
                <select name="tab"><option value="">All categories</option>${tabs.map(t=>`<option value="${esc(t)}"${t===tab?" selected":""}>${esc(label(t))}</option>`).join("")}</select>
                <input name="search" size="20" maxlength="60" value="${esc(search)}"> <input class="btn" type="submit" value="Search"> &nbsp; ${filtered.length} offers</form>
                <table>${rows||'<tr><td>No matching offers.</td></tr>'}</table>
                ${n>1?link("Previous",{...params,page:n-1}):""} &nbsp; Page ${n} of ${last} &nbsp; ${n<last?link("Next",{...params,page:n+1}):""}`);
        }catch(e){
            if(!(e instanceof InputError))throw e;
            page(res,`<p>${esc(e.message)}</p>${link("Back to shop")}`,e.status);
        }
    }
    return {open,pair,handle};
}
