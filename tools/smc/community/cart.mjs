import {randomUUID,randomBytes} from "node:crypto";
import {requireThat} from "./accounts.mjs";

const nonce=()=>randomBytes(32).toString("hex");
export function cart(){
    let packs=[],key=nonce(),confirmation=null,busy=false;
    const order=o=>({op:"purchase",request:randomUUID(),id:o.id,ref:o.ref,premium:o.premium,
        units:o.price,title:o.title,amount:o.amount,code:o.code});
    function form(path,op,id,text,inside=false){
        return `<form method="post" action="${path}" style="display:inline">
        ${inside?'<input type="hidden" name="basket" value="1">':""}
        <input type="hidden" name="cart" value="${op==="checkout"?confirmation:key}"><input type="hidden" name="action" value="${op}">
        <input type="hidden" name="listing" value="${id}"><input class="btn" type="submit" value="${text}"></form>`;
    }
    async function change(data,s,mall,active){
        const expected=data.get("action")==="checkout"?confirmation:key;
        requireThat(!busy&&active()&&expected&&expected===data.get("cart"),"Cart updated. Open it again to review.",409);
        busy=true;
        key=nonce(); confirmation=null;
        delete s.pending;
        try{
            const op=data.get("action"),id=Number(data.get("listing"));
            if(op==="checkout"){
                requireThat(packs.length>0,"Cart is empty.");
                await mall.checkout(s.id,s.handle,packs);
                const count=packs.length;
                packs=[];
                return count;
            }
            if(op==="clear")packs=[];
            else if(op==="remove")packs=packs.filter(o=>o.id!==id);
            else if(op==="less"){
                const i=packs.findLastIndex(o=>o.id===id);
                if(i>=0)packs.splice(i,1);
            }else{
                requireThat(op==="add"&&packs.length<30,"The cart holds 30 packs.");
                const {offers}=await mall.view({id:s.id},false);
                const item=offers.find(o=>o.id===id);
                requireThat(active()&&item,"Offer unavailable. Please refresh.",409);
                const prior=packs.find(o=>o.id===id);
                requireThat(!prior||matches(prior,item),"Offer changed. Remove it before adding again.",409);
                packs.push(order(item));
            }
            return 0;
        }finally{busy=false}
    }
    function matches(o,item){
        return item&&item.price===o.units&&item.premium===o.premium&&o.ref===item.ref&&
            o.amount===item.amount&&o.code===item.code&&o.title===item.title;
    }
    function review(w,path,esc,icon){
        if(busy)return "<p>Updating your cart. Please refresh.</p>";
        if(!packs.length)return '<p>Your cart is empty.</p>';
        let normal=0,premium=0,changed=false;
        const control=(op,id,text)=>form(path,op,id,text,true);
        const rows=Array.from(new Set(packs.map(o=>o.id)),id=>{
            const items=packs.filter(o=>o.id===id),o=items[0],qty=items.length;
            const offer=w.offers.find(x=>x.id===id),cost=o.units*qty;
            const stale=!matches(o,offer);
            changed ||= stale;
            if(o.premium)premium+=cost;else normal+=cost;
            return `<tr><td>${offer?icon(offer):""}<b>${esc(o.title)}</b> &times; ${o.amount*qty}
                ${stale?"<br>Offer changed. Please remove.":""}</td>
                <td>${control("less",id,"-")} ${qty} ${qty===1?"pack":"packs"} ${control("add",id,"+")}</td>
                <td>${cost} ${o.premium?"Premium":"Normal"} Silk</td><td>${control("remove",id,"Remove")}</td></tr>`;
        }).join("");
        const short=normal>w.normal||premium>w.premium;
        if(!changed&&!short&&!busy)confirmation=nonce();
        return `<table>${rows}</table><div class="box">${control("clear",0,"Clear cart")}
            &nbsp; Total &nbsp; <b>${normal} Normal Silk &middot; ${premium} Premium Silk</b>
            <p>${packs.length} ${packs.length===1?"pack":"packs"} will go to your Item Chest together. This purchase is final.</p>
            ${changed?"Review changed offers.":short?"Insufficient Silk.":control("checkout",0,"Confirm entire purchase")}</div>`;
    }
    return {form,review,change,get size(){return packs.length}};
}
